use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io;
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error};

//use tracing_attributes::instrument;

use super::handler;
use crate::memcache::store as storage;
use crate::protocol::binary::connection::MemcacheBinaryConnection;
use crate::protocol::binary::decoder::BinaryRequest;
use crate::protocol::binary::encoder::BinaryResponse;

pub struct ClientConfig {
    pub(crate) item_memory_limit: u32,
    pub(crate) rx_timeout_secs: u32,
    pub(crate) wx_timeout_secs: u32,
}
pub struct Client {
    stream: MemcacheBinaryConnection,
    addr: SocketAddr,
    config: ClientConfig,
    handler: handler::BinaryHandler,
    /// Max connection permit.
    ///
    /// When the handler is dropped, a permit is returned to this semaphore. If
    /// the listener is waiting for connections to close, it will be notified of
    /// the newly available permit and resume accepting connections.
    _permit: OwnedSemaphorePermit,
    cancellation_token: CancellationToken,
}

impl Client {
    pub fn new(
        store: Arc<storage::MemcStore>,
        socket: TcpStream,
        addr: SocketAddr,
        config: ClientConfig,
        _permit: OwnedSemaphorePermit,
        cancellation_token: CancellationToken,
    ) -> Self {
        Client {
            stream: MemcacheBinaryConnection::new(socket, config.item_memory_limit),
            addr,
            config,
            handler: handler::BinaryHandler::new(store),
            _permit,
            cancellation_token,
        }
    }

    pub async fn handle(&mut self) {
        debug!("New client connected: {}", self.addr);

        // Here for every packet we get back from the `Framed` decoder,
        // we parse the request, and if it's valid we generate a response
        // based on the values in the storage.
        loop {
            tokio::select! {
                    _ = self.cancellation_token.cancelled() => {
                        info!("Cancelling client loop for {}", self.addr);
                        if let Err(_e) = self.stream.shutdown().await.map_err(log_error) {}
                        return;
                }
                req_or_none = timeout(
                Duration::from_secs(self.config.rx_timeout_secs as u64),
                self.stream.read_frame()) => {

                    match req_or_none {
                        Ok(req_or_none) => {
                            let client_close = self.handle_frame(req_or_none).await;
                            if client_close {
                                return;
                            }
                        }
                        Err(err) => {
                            debug!(
                                "Timeout {}s elapsed, disconecting client: {}, error: {}",
                                self.config.rx_timeout_secs, self.addr, err
                            );
                            return;
                        }
                    }
                }
            }
        }
    }

    async fn handle_frame(&mut self, req: Result<Option<BinaryRequest>, io::Error>) -> bool {
        match req {
            Ok(re) => {
                match re {
                    Some(request) => self.handle_request(request).await,
                    None => {
                        // The connection will be closed at this point as `lines.next()` has returned `None`.
                        debug!("Connection closed: {}", self.addr);
                        true
                    }
                }
            }
            Err(err) => {
                error!("Error when reading frame; error = {:?}", err);
                true
            }
        }
    }

    /// Handles single memcached binary request
    /// Returns true if we should leave client receive loop
    async fn handle_request(&mut self, request: BinaryRequest) -> bool {
        trace!(
            "Got request {:?} {:?}",
            request.get_header(),
            request.get_key()
        );

        if let BinaryRequest::QuitQuietly(_req) = request {
            debug!("Closing client socket quit quietly: {}", self.addr);
            if let Err(_e) = self.stream.shutdown().await.map_err(log_error) {}
            return true;
        }

        let Some(response) = self.handler.handle_request(request) else {
            return false; // quiet command, nothing to send
        };

        let close_after = matches!(response, BinaryResponse::Quit(_));

        trace!("Sending response {:?}", response);
        if !self.send_response(&response).await {
            return true;
        }

        if close_after {
            debug!("Closing client socket quit command");
            if let Err(_e) = self.stream.shutdown().await.map_err(log_error) {}
            return true;
        }
        false
    }

    /// Writes one response. Returns `false` when the connection must be closed.
    async fn send_response(&mut self, response: &BinaryResponse) -> bool {
        let limit = Duration::from_secs(self.config.wx_timeout_secs as u64);
        tokio::select! {
            res = timeout(limit, self.stream.write(response)) => match res {
                Ok(Ok(())) => true,
                Ok(Err(e)) => {
                    error!("error on sending response; error = {:?}", e);
                    false
                }
                Err(_elapsed) => {
                    debug!(
                        "Write timeout {}s elapsed, disconnecting client: {}",
                        self.config.wx_timeout_secs, self.addr
                    );
                    false
                }
            },
            _ = self.cancellation_token.cancelled() => {
                debug!("Shutdown while writing to {}", self.addr);
                false
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        debug!("Dropping client: {}", self.addr);
    }
}

fn log_error(e: io::Error) {
    // in most cases its not an error
    // client may just drop connection i.e. like
    // php client does
    if e.kind() == io::ErrorKind::NotConnected {
        info!("Error: {}", e);
    } else {
        error!("Error: {}", e);
    }
}

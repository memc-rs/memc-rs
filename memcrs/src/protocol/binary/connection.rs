use crate::protocol::binary::decoder::{BinaryRequest, MemcacheBinaryDecoder};
use crate::protocol::binary::encoder::{BinaryResponse, MemcacheBinaryEncoder, ResponseMessage};
use bytes::{Buf, BytesMut};
use std::io;
use std::io::{Error, ErrorKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_util::codec::Decoder;

const MAX_RETAINED_BUFFER: usize = 64 * 1024;
const DEFAULT_BUFFER_SIZE: usize = 2048;

pub struct MemcacheBinaryConnection {
    stream: TcpStream,
    decoder: MemcacheBinaryDecoder,
    encoder: MemcacheBinaryEncoder,
    buffer: BytesMut,
}

impl MemcacheBinaryConnection {
    pub fn new(socket: TcpStream, item_size_limit: u32) -> Self {
        MemcacheBinaryConnection {
            stream: socket,
            decoder: MemcacheBinaryDecoder::new(item_size_limit),
            encoder: MemcacheBinaryEncoder::new(),
            buffer: BytesMut::with_capacity(MemcacheBinaryConnection::get_default_buffer_size(
                item_size_limit,
            )),
        }
    }

    fn get_default_buffer_size(_item_size_limit: u32) -> usize {
        DEFAULT_BUFFER_SIZE
    }

    pub async fn read_frame(&mut self) -> Result<Option<BinaryRequest>, io::Error> {
        let _extras_length: u32 = 8;
        loop {
            let parse_result = self.decoder.decode(&mut self.buffer);

            match parse_result {
                Ok(frame) => match frame {
                    Some(frame) => {
                        return self.handle_frame(frame).await;
                    }
                    None => {
                        log::trace!("Not enough data buffered {}", self.buffer.len());
                    }
                },
                Err(err) => {
                    log::error!("Cannot decode buffer {:?}", err);
                    return Err(err);
                }
            }

            // There is not enough buffered data to read a frame. Attempt to
            // read more data from the socket.
            //
            // On success, the number of bytes is returned. `0` indicates "end
            // of stream".
            if 0 == self.stream.read_buf(&mut self.buffer).await? {
                // The remote closed the connection. For this to be a clean
                // shutdown, there should be no data in the read buffer. If
                // there is, this means that the peer closed the socket while
                // sending a frame.
                if self.buffer.is_empty() {
                    return Ok(None);
                } else {
                    return Err(Error::new(
                        ErrorKind::ConnectionReset,
                        "Buffer not empty but connection closed by peer",
                    ));
                }
            }
        }
    }

    pub async fn handle_frame(
        &mut self,
        frame: BinaryRequest,
    ) -> Result<Option<BinaryRequest>, io::Error> {
        // Attempt to parse a frame from the buffered data. If enough data
        // has been buffered, the frame is returned.
        match frame {
            BinaryRequest::ItemTooLarge(request) => {
                log::debug!(
                    "Body len {:?} buffer len {:?}",
                    request.header.body_length,
                    self.buffer.len()
                );
                let body_len = request.header.body_length as usize;
                // Body bytes we already have; anything after them is the next request(s).
                let buffered = body_len.min(self.buffer.len());
                self.buffer.advance(buffered); // bytes::Buf
                let remaining = (body_len - buffered) as u64; // cannot underflow
                self.skip_bytes(remaining).await?;
                Ok(Some(BinaryRequest::ItemTooLarge(request)))
            }
            _ => {
                if self.buffer.is_empty()
                    && frame.get_header().body_length as usize > MAX_RETAINED_BUFFER
                {
                    self.buffer = BytesMut::with_capacity(DEFAULT_BUFFER_SIZE);
                } else if !self.buffer.is_empty() {
                    log::debug!("Buffer not empty not clearing {}", self.buffer.len());
                }
                Ok(Some(frame))
            }
        }
    }

    pub async fn skip_bytes(&mut self, n: u64) -> io::Result<()> {
        if n == 0 {
            return Ok(());
        }
        let copied =
            tokio::io::copy(&mut (&mut self.stream).take(n), &mut tokio::io::sink()).await?;
        if copied < n {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "peer closed while sending oversized item",
            ));
        }
        Ok(())
    }

    pub async fn write(&mut self, msg: &BinaryResponse) -> io::Result<()> {
        let message = self.encoder.encode_message(msg);
        self.write_data_to_stream(message).await?;
        Ok(())
    }

    async fn write_data_to_stream(&mut self, msg: ResponseMessage) -> io::Result<()> {
        self.stream.write_all(&msg.data[..]).await?;
        Ok(())
    }

    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.stream.shutdown().await?;
        Ok(())
    }
}

impl Drop for MemcacheBinaryConnection {
    fn drop(&mut self) {
        // Add a permit back to the semaphore.
        //
        // Doing so unblocks the listener if the max number of
        // connections has been reached.
        //
        // This is done in a `Drop` implementation in order to guarantee that
        // the permit is added even if the task handling the connection panics.
        // If `add_permit` was called at the end of the `run` function and some
        // bug causes a panic. The permit would never be returned to the
        // semaphore.
        if self.buffer.len() > 0 {
            info!(
                "Dropping connection, buffer not empty: {}",
                self.buffer.len()
            );
        } else {
            info!("Dropping connection, buffer empty: {}", self.buffer.len());
        }
        self.buffer.clear();
    }
}

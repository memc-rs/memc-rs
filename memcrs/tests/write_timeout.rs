mod common;
use common::raw_client::*;
use std::io::{ErrorKind, Read, Write};
use std::time::Duration;

// The write timeout does not depend on the storage engine, so these tests run
// against the default (moka) engine only.

const WRITE_TIMEOUT_SECS: u32 = 1;
const VALUE_LEN: usize = 512 * 1024;
const KEY: &[u8] = b"value";

fn spawn_server_with_write_timeout() -> common::MemcrsdMultiThreadTestServer {
    let mut params_builder = common::MemcrsdServerParamsBuilder::new(common::create_moka_engine());
    params_builder.with_write_timeout(WRITE_TIMEOUT_SECS);
    common::spawn_server(params_builder)
}

fn store_value(port: u16) {
    let mut stream = connect(port);
    stream
        .write_all(&raw_set(1, KEY, &vec![b'x'; VALUE_LEN]))
        .unwrap();
    let resp = read_response(&mut stream);
    assert_eq!(resp.status, STATUS_OK);
}

/// A client that sends requests but never reads the responses must be
/// disconnected once a response cannot be written within the write timeout,
/// and other clients must keep being served meanwhile.
#[test]
fn client_that_stops_reading_is_disconnected() {
    let server_handle = spawn_server_with_write_timeout();
    let port = server_handle.get_port();
    store_value(port);

    // 200 GETs of a 512 KiB value are about 100 MB of responses, far more than
    // the client and server socket buffers can hold, so the server's write
    // blocks while the client does not read.
    const REQUESTS: usize = 200;
    let mut stalled = connect(port);
    let mut batch = Vec::new();
    for i in 0..REQUESTS {
        batch.extend(raw_get(i as u32, KEY));
    }
    stalled.write_all(&batch).unwrap();

    // While that write is blocked, another client is still served.
    let mut other = connect(port);
    other.write_all(&raw_noop(7)).unwrap();
    let noop_resp = read_response(&mut other);
    assert_eq!(noop_resp.opcode, OPCODE_NOOP);
    assert_eq!(noop_resp.status, STATUS_OK);

    // Wait well past the write timeout without reading.
    std::thread::sleep(Duration::from_secs(3));

    // The server must have closed the connection: draining it ends in a reset
    // or EOF before all responses arrive. If the server kept the connection
    // open, the client would receive every response or hit its read timeout.
    let full_len = REQUESTS * (HEADER_LEN + GET_RESPONSE_EXTRAS_LEN + VALUE_LEN);
    let mut received = 0usize;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match stalled.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => received += n,
            Err(e) if e.kind() == ErrorKind::ConnectionReset => break,
            Err(e) if e.kind() == ErrorKind::ConnectionAborted => break,
            Err(e) => panic!(
                "connection still open after the write timeout \
                 ({received} of {full_len} bytes read): {e}"
            ),
        }
    }
    assert!(
        received < full_len,
        "server sent every response ({received} bytes) instead of disconnecting"
    );
}

/// The deadline applies to each response, not to the whole connection. A
/// client that reads every response promptly stays connected even when the
/// connection lasts much longer than the write timeout.
#[test]
fn client_that_reads_promptly_is_not_disconnected() {
    let server_handle = spawn_server_with_write_timeout();
    let port = server_handle.get_port();
    store_value(port);

    let mut stream = connect(port);
    // 6 x 400 ms = 2.4 s, more than twice the 1 s write timeout.
    for i in 0..6u32 {
        stream.write_all(&raw_get(i, KEY)).unwrap();
        let resp = read_response(&mut stream);
        assert_eq!(resp.opcode, OPCODE_GET);
        assert_eq!(resp.opaque, i);
        assert_eq!(resp.status, STATUS_OK);
        assert_eq!(resp.value.len(), VALUE_LEN);
        std::thread::sleep(Duration::from_millis(400));
    }
}

//procspawn::enable_test_support!();
use common::create_value_with_size;
mod common;
use common::raw_client::*;
use memcrs::memory_store::StoreEngine;
use std::io::Write;
use std::time::Duration;
use test_case::test_case;

#[test_case(common::create_moka_engine() ; "moka_backend")]
#[test_case(common::create_dashmap_engine() ; "dash_map_backend")]
fn set_item_too_large(engine: StoreEngine) {
    let params_builder: common::MemcrsdServerParamsBuilder =
        common::MemcrsdServerParamsBuilder::new(engine);
    let server_handle = common::spawn_server(params_builder);
    let client = memcache::connect(server_handle.get_connection_string()).unwrap();

    // flush the database
    client.flush().unwrap();

    let item_size = 1048565; // 3 characters reserved for key "foo" and binary protocol data
    let value = create_value_with_size(item_size);

    // set a string value
    client.set("foo", &value, 0).unwrap();

    // retrieve from memcached:
    let server_value: Option<String> = client.get("foo").unwrap();

    assert_eq!(server_value.unwrap(), value.clone());

    let item_size_too_large = 1024 + (1024 * 1024);
    let value_too_large = create_value_with_size(item_size_too_large);

    // set a string value
    let result = client.set("foo", &value_too_large, 0);
    match result {
        Ok(_res) => {
            unreachable!();
        }
        Err(err) => match err {
            memcache::MemcacheError::CommandError(cmd) => {
                assert_eq!(cmd, memcache::CommandError::ValueTooLarge);
            }
            _ => {
                assert_eq!(true, false);
            }
        },
    }

    // retrieve from memcached:
    let server_value: Option<String> = client.get("foo").unwrap();
    assert_eq!(server_value.unwrap(), value.clone());
}

// ---------------------------------------------------------------------------
// Raw binary-protocol tests for oversized items.
//
// These use a plain TcpStream because the regressions they cover only show up
// when an oversized request and the requests after it arrive in the same TCP
// read, which the memcache client crate cannot produce.
// ---------------------------------------------------------------------------

const SMALL_ITEM_LIMIT: &str = "1KiB";
const OVERSIZED_BODY_LEN: usize = 1500;

fn spawn_small_limit_server(engine: StoreEngine) -> common::MemcrsdMultiThreadTestServer {
    let mut params_builder = common::MemcrsdServerParamsBuilder::new(engine);
    params_builder.with_item_size_limit(SMALL_ITEM_LIMIT);
    common::spawn_server(params_builder)
}

fn assert_too_large(resp: &RawResponse, opaque: u32) {
    assert_eq!(resp.opcode, OPCODE_SET);
    assert_eq!(resp.opaque, opaque);
    assert_eq!(resp.status, STATUS_VALUE_TOO_LARGE);
}

/// The whole oversized body and the requests after it arrive in one write, so
/// the body is already buffered when the server rejects it. The server must
/// drop exactly the body and still answer the pipelined requests.
#[test_case(common::create_moka_engine() ; "moka_backend")]
#[test_case(common::create_dashmap_engine() ; "dash_map_backend")]
fn set_item_too_large_followed_by_pipelined_requests(engine: StoreEngine) {
    let server_handle = spawn_small_limit_server(engine);
    let mut stream = connect(server_handle.get_port());

    let mut batch = raw_set(1, b"big", &vec![b'x'; OVERSIZED_BODY_LEN]);
    batch.extend(raw_set(2, b"small", b"value"));
    batch.extend(raw_get(3, b"small"));
    stream.write_all(&batch).unwrap();

    assert_too_large(&read_response(&mut stream), 1);

    let set_resp = read_response(&mut stream);
    assert_eq!(set_resp.opcode, OPCODE_SET);
    assert_eq!(set_resp.opaque, 2);
    assert_eq!(set_resp.status, STATUS_OK);

    let get_resp = read_response(&mut stream);
    assert_eq!(get_resp.opcode, OPCODE_GET);
    assert_eq!(get_resp.opaque, 3);
    assert_eq!(get_resp.status, STATUS_OK);
    assert_eq!(get_resp.value, b"value");
}

/// Most of the oversized body is still in the socket when the server rejects
/// it, so it has to be read and thrown away before the next request.
#[test_case(common::create_moka_engine() ; "moka_backend")]
#[test_case(common::create_dashmap_engine() ; "dash_map_backend")]
fn set_item_too_large_body_sent_in_pieces(engine: StoreEngine) {
    let server_handle = spawn_small_limit_server(engine);
    let mut stream = connect(server_handle.get_port());

    let request = raw_set(1, b"big", &vec![b'x'; 200 * 1024]);
    stream.write_all(&request[..100]).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    for chunk in request[100..].chunks(7000) {
        stream.write_all(chunk).unwrap();
    }
    stream.write_all(&raw_noop(2)).unwrap();

    assert_too_large(&read_response(&mut stream), 1);

    let noop_resp = read_response(&mut stream);
    assert_eq!(noop_resp.opcode, OPCODE_NOOP);
    assert_eq!(noop_resp.opaque, 2);
    assert_eq!(noop_resp.status, STATUS_OK);
}

/// The client disconnects partway through an oversized body. The server must
/// close that connection cleanly and keep serving new ones.
#[test_case(common::create_moka_engine() ; "moka_backend")]
#[test_case(common::create_dashmap_engine() ; "dash_map_backend")]
fn set_item_too_large_client_disconnects_mid_body(engine: StoreEngine) {
    let server_handle = spawn_small_limit_server(engine);

    {
        let mut stream = connect(server_handle.get_port());
        let request = raw_set(1, b"big", &vec![b'x'; 200 * 1024]);
        stream.write_all(&request[..5000]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    } // dropped: connection closed mid-body

    std::thread::sleep(Duration::from_millis(100));
    let mut stream = connect(server_handle.get_port());
    stream.write_all(&raw_noop(7)).unwrap();
    let noop_resp = read_response(&mut stream);
    assert_eq!(noop_resp.opcode, OPCODE_NOOP);
    assert_eq!(noop_resp.opaque, 7);
    assert_eq!(noop_resp.status, STATUS_OK);
}

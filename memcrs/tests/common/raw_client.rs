//! Minimal binary-protocol client on a plain `TcpStream`.
//!
//! The `memcache` client crate always waits for each response and cannot put
//! several requests into one TCP write or leave responses unread. Tests that
//! need that level of control use these helpers instead.
#![allow(dead_code)]

use std::io::Read;
use std::net::TcpStream;
use std::time::Duration;

pub const OPCODE_GET: u8 = 0x00;
pub const OPCODE_SET: u8 = 0x01;
pub const OPCODE_NOOP: u8 = 0x0a;
pub const STATUS_OK: u16 = 0x00;
pub const STATUS_VALUE_TOO_LARGE: u16 = 0x03;
pub const HEADER_LEN: usize = 24;
/// Extras of a GET response: flags (u32).
pub const GET_RESPONSE_EXTRAS_LEN: usize = 4;

pub struct RawResponse {
    pub opcode: u8,
    pub status: u16,
    pub opaque: u32,
    pub value: Vec<u8>,
}

pub fn raw_request(opcode: u8, opaque: u32, extras: &[u8], key: &[u8], value: &[u8]) -> Vec<u8> {
    let body_len = extras.len() + key.len() + value.len();
    let mut req = Vec::with_capacity(HEADER_LEN + body_len);
    req.push(0x80); // magic: request
    req.push(opcode);
    req.extend_from_slice(&(key.len() as u16).to_be_bytes());
    req.push(extras.len() as u8);
    req.push(0x00); // data type
    req.extend_from_slice(&0u16.to_be_bytes()); // vbucket
    req.extend_from_slice(&(body_len as u32).to_be_bytes());
    req.extend_from_slice(&opaque.to_be_bytes());
    req.extend_from_slice(&0u64.to_be_bytes()); // cas
    req.extend_from_slice(extras);
    req.extend_from_slice(key);
    req.extend_from_slice(value);
    req
}

pub fn raw_set(opaque: u32, key: &[u8], value: &[u8]) -> Vec<u8> {
    // extras: flags (u32) + expiration (u32)
    raw_request(OPCODE_SET, opaque, &[0u8; 8], key, value)
}

pub fn raw_get(opaque: u32, key: &[u8]) -> Vec<u8> {
    raw_request(OPCODE_GET, opaque, &[], key, &[])
}

pub fn raw_noop(opaque: u32) -> Vec<u8> {
    raw_request(OPCODE_NOOP, opaque, &[], &[], &[])
}

pub fn read_response(stream: &mut TcpStream) -> RawResponse {
    let mut header = [0u8; HEADER_LEN];
    stream
        .read_exact(&mut header)
        .expect("server did not answer (connection hung or closed)");
    assert_eq!(header[0], 0x81, "response magic");
    let key_len = u16::from_be_bytes([header[2], header[3]]) as usize;
    let extras_len = header[4] as usize;
    let body_len = u32::from_be_bytes(header[8..12].try_into().unwrap()) as usize;
    let mut body = vec![0u8; body_len];
    stream
        .read_exact(&mut body)
        .expect("truncated response body");
    RawResponse {
        opcode: header[1],
        status: u16::from_be_bytes([header[6], header[7]]),
        opaque: u32::from_be_bytes(header[12..16].try_into().unwrap()),
        value: body[extras_len + key_len..].to_vec(),
    }
}

pub fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_nodelay(true).unwrap();
    // Turn a hang into a test failure instead of a stuck test run.
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

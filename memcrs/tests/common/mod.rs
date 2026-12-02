use memcrs::memory_store::StoreEngine;
use rand::RngExt;

mod multi_thread_server;
mod params_builder;
mod process_server;
mod random_port;
pub mod raw_client;

pub use multi_thread_server::spawn_server;
#[allow(unused_imports)]
pub use multi_thread_server::MemcrsdMultiThreadTestServer;
pub use params_builder::MemcrsdServerParamsBuilder;

pub fn create_moka_engine() -> StoreEngine {
    return StoreEngine::Moka;
}

#[allow(dead_code)]
pub fn create_dashmap_engine() -> StoreEngine {
    return StoreEngine::DashMap;
}

#[allow(dead_code)]
pub fn create_value_with_size(size: usize) -> String {
    let mut rng = rand::rng();
    let mut value = String::with_capacity(size);
    for _ in 0..size {
        let random_char = rng.random_range(b'a'..=b'z') as char;
        value.push(random_char);
    }
    value
}

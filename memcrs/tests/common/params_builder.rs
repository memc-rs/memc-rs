use memcrs::{memcache::cli::parser::RuntimeType, memory_store::StoreEngine};

pub struct MemcrsdServerParamsBuilder {
    engine: StoreEngine,
    runtime: RuntimeType,
    port: u16,
    item_size_limit: Option<String>,
    write_timeout: Option<u32>,
}

impl MemcrsdServerParamsBuilder {
    pub fn new(engine: StoreEngine) -> MemcrsdServerParamsBuilder {
        MemcrsdServerParamsBuilder {
            engine: engine,
            runtime: RuntimeType::CurrentThread,
            port: 11211,
            item_size_limit: None,
            write_timeout: None,
        }
    }

    /// Sets `--item-size-limit`, e.g. "1KiB" or "1MiB".
    #[allow(dead_code)]
    pub fn with_item_size_limit(&mut self, limit: &str) -> &mut Self {
        self.item_size_limit = Some(String::from(limit));
        self
    }

    /// Sets `--write-timeout` in seconds.
    #[allow(dead_code)]
    pub fn with_write_timeout(&mut self, secs: u32) -> &mut Self {
        self.write_timeout = Some(secs);
        self
    }

    #[allow(dead_code)]
    pub fn with_engine(&mut self, engine: StoreEngine) -> &mut Self {
        self.engine = engine;
        self
    }

    pub fn with_port(&mut self, port: u16) -> &mut Self {
        self.port = port;
        self
    }

    pub fn build(&self) -> Vec<String> {
        let mut result: Vec<String> = Vec::new();
        result.push(String::from("./target/debug/memcrsd"));
        match self.engine {
            StoreEngine::DashMap => {
                result.push(String::from("--store-engine"));
                result.push(String::from("dash-map"));
            }
            StoreEngine::Moka => {
                result.push(String::from("--store-engine"));
                result.push(String::from("moka"));
            }
        }

        match self.runtime {
            RuntimeType::CurrentThread => {
                result.push(String::from("--runtime-type"));
                result.push(String::from("current-thread"));
            }
            RuntimeType::MultiThread => {
                result.push(String::from("--runtime-type"));
                result.push(String::from("multi-thread"));
            }
        }

        result.push(String::from("--port"));
        result.push(self.port.to_string());

        if let Some(limit) = &self.item_size_limit {
            result.push(String::from("--item-size-limit"));
            result.push(limit.clone());
        }

        if let Some(secs) = self.write_timeout {
            result.push(String::from("--write-timeout"));
            result.push(secs.to_string());
        }
        // result.push(String::from("-vvv"));
        result
    }
}

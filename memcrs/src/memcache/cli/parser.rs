use crate::cache::eviction_policy::EvictionPolicy;
use crate::memory_store::StoreEngine;
use byte_unit::Byte;
use clap::{Args, Parser, ValueEnum};
use core::result::Result;
use git_version::git_version;
use std::{fmt::Debug, net::IpAddr, ops::RangeInclusive};

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Debug)]
pub enum RuntimeType {
    /// every thread will create its own runtime which will handle work without thread switching
    CurrentThread,
    /// work stealing threadpool runtime
    MultiThread,
}

impl RuntimeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeType::CurrentThread => "Work handled withing current thread runtime",
            RuntimeType::MultiThread => "Work stealing threadpool runtime",
        }
    }
}

const GIT_VERSION: &str = git_version!();
const DEFAULT_PORT: i32 = 11211;
const DEFAULT_ADDRESS: &str = "127.0.0.1";
const CONNECTION_LIMIT: u32 = 1024;
const LISTEN_BACKLOG: u32 = 1024;
const MEMORY_LIMIT: &str = "64MiB";
const MAX_ITEM_SIZE: &str = "1MiB";
const READ_TIMEOUT_SECS: u32 = 60;
const WRITE_TIMEOUT_SECS: u32 = 60;

fn get_default_threads_number() -> usize {
    num_cpus::get_physical().to_string().parse().unwrap()
}

#[derive(Parser, Debug, Clone, Copy)]
#[command(author, version, about, long_about = None, after_help = format!("Git version: {GIT_VERSION}"))]
/// memcached compatible server implementation in Rust
pub struct MemcrsdConfig {
    #[arg(short, long, value_name = "PORT", value_parser = port_in_range, default_value_t = DEFAULT_PORT, allow_negative_numbers=true)]
    /// TCP port the server will bind to for incoming connections
    pub port: i32,

    #[arg(short, long, value_name = "CONNECTION-LIMIT", default_value_t = CONNECTION_LIMIT)]
    /// maximum number of simultaneous client connections allowed
    pub connection_limit: u32,

    #[arg(short, long, value_name = "LISTEN-BACKLOG", default_value_t = LISTEN_BACKLOG)]
    /// backlog queue size for pending TCP connections
    pub backlog_limit: u32,

    #[arg(short, long, value_name = "MAX-ITEM-SIZE", value_parser = parse_memory_mb, default_value = MAX_ITEM_SIZE)]
    /// maximum allowed size for a single item (between 1KiB and 1024MiB)
    pub item_size_limit: u64,

    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u32).range(1..), default_value_t = READ_TIMEOUT_SECS)]
    /// disconnect a client that sends no complete request within this many seconds
    pub read_timeout: u32,

    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u32).range(1..), default_value_t = WRITE_TIMEOUT_SECS)]
    /// disconnect a client that does not accept a response within this many seconds
    pub write_timeout: u32,

    #[arg(short, long, value_name = "THREADS", default_value_t = get_default_threads_number())]
    /// number of worker threads (defaults to number of CPU cores)
    pub threads: usize,

    #[arg(short, long, action = clap::ArgAction::Count, default_value_t = 1)]
    /// increase log verbosity (can be repeated)
    pub verbose: u8,

    #[arg(short, long, value_name = "LISTEN-ADDRESS", default_value_t = String::from(DEFAULT_ADDRESS).parse::<IpAddr>().unwrap())]
    /// IP address or interface the server will bind to
    pub listen_address: IpAddr,

    #[arg(short, long, value_name = "RUNTIME-TYPE", default_value_t = RuntimeType::CurrentThread, value_enum)]
    /// execution runtime: current-thread or multi-threaded
    pub runtime_type: RuntimeType,

    #[arg(long, value_name = "NO-PIN", default_value_t = false)]
    /// do not pin worker threads to cores (only for current-thread runtime)
    pub cpu_no_pin: bool,

    #[arg(short, long, value_name = "STORE-ENGINE",  verbatim_doc_comment, value_parser = parse_store_engine, default_value_t = StoreEngine::Moka, value_enum)]
    /// which underlying storage engine to use
    ///
    /// available options:
    /// dash-map – use the DashMap-based memory store
    /// moka     – use the Moka-based memory store (default)
    pub store_engine: StoreEngine,

    #[command(flatten)]
    pub moka: Option<MokaConfig>,

    #[command(flatten)]
    pub dash_map: Option<DashMapConfig>,
}

#[derive(Args, Debug, Clone, Copy)]
#[group(multiple = true)]
pub struct DashMapConfig {
    #[arg(long, value_name = "MEMORY-LIMIT", value_parser = parse_memory_mb, default_value = MEMORY_LIMIT)]
    /// memory limit in megabytes
    pub memory_limit: u64,
}

impl DashMapConfig {
    pub fn get_default_memory_limit() -> &'static str {
        MEMORY_LIMIT
    }
}

impl Default for DashMapConfig {
    fn default() -> Self {
        let value: Result<u64, String> = parse_memory_mb(DashMapConfig::get_default_memory_limit());
        let memory_limit = match value {
            Result::Ok(value) => value,
            Result::Err(err) => {
                error!("{}", err);
                1024 * 1024 * 54
            }
        };
        DashMapConfig { memory_limit }
    }
}

#[derive(Args, Debug, Clone, Copy)]
pub struct MokaConfig {
    #[arg(long, value_name = "CAPACITY", default_value_t = MokaConfig::get_max_capacity_default())]
    /// maximum Moka cache capacity (key->value pairs)
    pub max_capacity: u64,

    #[arg(long, value_name = "EVICTION-POLICY", verbatim_doc_comment, value_parser = parse_eviction_policy, default_value_t = MokaConfig::get_eviction_policy_default(), value_enum)]
    /// eviction policy to use
    ///
    /// Possible values
    /// - tiny-lfu: tiny LFU,
    /// - lru: least recently used (default).
    pub eviction_policy: EvictionPolicy,
}

impl MokaConfig {
    pub fn get_max_capacity_default() -> u64 {
        1024 * 1024
    }

    pub fn get_eviction_policy_default() -> EvictionPolicy {
        EvictionPolicy::LeastRecentlyUsed
    }
}

impl Default for MokaConfig {
    fn default() -> Self {
        MokaConfig {
            max_capacity: MokaConfig::get_max_capacity_default(),
            eviction_policy: MokaConfig::get_eviction_policy_default(),
        }
    }
}

const PORT_RANGE: RangeInclusive<i32> = -1..=65535;

fn port_in_range(s: &str) -> Result<i32, String> {
    let port: i32 = s
        .parse()
        .map_err(|_| format!("`{s}` isn't a port number"))?;
    if PORT_RANGE.contains(&port) && port != 0 {
        Ok(port)
    } else {
        Err(format!(
            "port not in range {}-{}",
            PORT_RANGE.start(),
            PORT_RANGE.end()
        ))
    }
}

fn parse_memory_mb(s: &str) -> Result<u64, String> {
    match Byte::parse_str(s, true) {
        Ok(bytes) => Ok(bytes.as_u64()),
        Err(byte_error) => Err(format!("{}", byte_error)),
    }
}

fn parse_eviction_policy(s: &str) -> Result<EvictionPolicy, String> {
    match s {
        "tiny-lfu" => Ok(EvictionPolicy::TinyLeastFrequentlyUsed),
        "tiny-least-frequently-used" => Ok(EvictionPolicy::TinyLeastFrequentlyUsed),
        "lru" => Ok(EvictionPolicy::LeastRecentlyUsed),
        "least-recently-used" => Ok(EvictionPolicy::LeastRecentlyUsed),
        "none" => Ok(EvictionPolicy::None),
        _ => Err(format!("Invalid eviction policy: {}", s)),
    }
}

fn parse_store_engine(s: &str) -> Result<StoreEngine, String> {
    match s {
        "moka" => Ok(StoreEngine::Moka),
        "dash-map" => Ok(StoreEngine::DashMap),
        _ => Err(format!("Invalid store engine selected: {}", s)),
    }
}

impl MemcrsdConfig {
    fn from_args(args: Vec<String>) -> Result<MemcrsdConfig, String> {
        let mut memcrs_args = MemcrsdConfig::parse_from(args.iter());
        match memcrs_args.store_engine {
            StoreEngine::DashMap => {
                let config = memcrs_args.dash_map.or(Some(DashMapConfig::default()));
                memcrs_args.dash_map = config;
                if memcrs_args.moka.is_some() {
                    return Result::Err(
                        "--store-engine 'dash-map' does not accept options from 'moka'; only dashmap-specific flags are allowed. See --help".to_string()
                    );
                }
            }
            StoreEngine::Moka => {
                let config = memcrs_args.moka.or(Some(MokaConfig::default()));
                memcrs_args.moka = config;
                if memcrs_args.dash_map.is_some() {
                    return Result::Err(
                        "--store-engine 'moka' does not accept options from 'dash-map'; only moka-specific flags are allowed. See: --help".to_string()
                    );
                }
            }
        }
        Ok(memcrs_args)
    }
}

pub fn parse(args: Vec<String>) -> Result<MemcrsdConfig, String> {
    MemcrsdConfig::from_args(args)
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use super::*;
    use clap::CommandFactory;
    #[test]
    fn verify_cli() {
        MemcrsdConfig::command().debug_assert()
    }

    #[test]
    fn test_runtime_type_as_str() {
        assert_eq!(
            RuntimeType::CurrentThread.as_str(),
            "Work handled withing current thread runtime"
        );
        assert_eq!(
            RuntimeType::MultiThread.as_str(),
            "Work stealing threadpool runtime"
        );
    }

    #[test]
    fn test_runtime_type_value_enum() {
        let current = RuntimeType::from_str("current-thread", true).unwrap();
        let multi = RuntimeType::from_str("multi-thread", true).unwrap();

        assert_eq!(current, RuntimeType::CurrentThread);
        assert_eq!(multi, RuntimeType::MultiThread);
    }

    #[test]
    fn test_default_config() {
        // Test if the default values are parsed correctly
        let args: Vec<String> = vec![];
        let config = parse(args).unwrap();

        // Assert default values
        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.connection_limit, CONNECTION_LIMIT);
        assert_eq!(config.backlog_limit, LISTEN_BACKLOG);
        assert_eq!(
            config.item_size_limit,
            parse_memory_mb(MAX_ITEM_SIZE).unwrap()
        );
        assert_eq!(config.read_timeout, READ_TIMEOUT_SECS);
        assert_eq!(config.write_timeout, WRITE_TIMEOUT_SECS);
        assert_eq!(config.threads, get_default_threads_number());
        assert_eq!(config.verbose, 1);
        assert_eq!(
            config.listen_address,
            DEFAULT_ADDRESS.parse::<IpAddr>().unwrap()
        );
        assert_eq!(config.cpu_no_pin, false);
        assert_eq!(config.runtime_type, RuntimeType::CurrentThread);
        assert_eq!(config.store_engine, StoreEngine::Moka);
        assert_eq!(
            config.moka.unwrap().eviction_policy,
            EvictionPolicy::LeastRecentlyUsed
        );
    }

    #[test]
    fn test_timeouts() {
        let args = vec![
            "memcrsd".to_string(),
            "--read-timeout".to_string(),
            "5".to_string(),
            "--write-timeout".to_string(),
            "2".to_string(),
        ];
        let config = parse(args).unwrap();
        assert_eq!(config.read_timeout, 5);
        assert_eq!(config.write_timeout, 2);

        let zero = MemcrsdConfig::try_parse_from(["memcrsd", "--write-timeout", "0"]);
        assert!(zero.is_err());
    }

    #[test]
    fn test_custom_port() {
        // Test if a custom port value is parsed correctly
        let args = vec!["".to_string(), "--port".to_string(), "8080".to_string()];
        let config = parse(args).unwrap();

        assert_eq!(config.port, 8080);
    }

    #[test]
    fn test_negative_port() {
        // Test if a custom port value is parsed correctly
        let args = vec!["".to_string(), "--port".to_string(), "-1".to_string()];
        let config = parse(args).unwrap();

        assert_eq!(config.port, -1);
    }

    #[test]
    fn test_negative_incorrect_port() {
        // Test if a custom port value is parsed correctly
        let args = vec!["".to_string(), "--port".to_string(), "-2".to_string()];
        let result = MemcrsdConfig::try_parse_from(args);

        assert!(result.is_err());
    }

    #[test]
    fn test_zero_port() {
        // Test if a custom port value is parsed correctly
        let args = vec!["".to_string(), "--port".to_string(), "0".to_string()];
        let result = MemcrsdConfig::try_parse_from(args);

        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_port() {
        // Test if an invalid port gives an error
        let args = vec!["".to_string(), "--port".to_string(), "70000".to_string()];
        let result = MemcrsdConfig::try_parse_from(args);
        assert!(result.is_err());

        let error = result.unwrap_err();
        let source = error.source().unwrap();
        assert_eq!(source.to_string(), "port not in range -1-65535");
    }

    #[test]
    fn test_memory_limit_parsing() {
        // Test if the memory limit is parsed correctly
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "dash-map".to_string(),
            "--memory-limit".to_string(),
            "128MiB".to_string(),
        ];
        let config = parse(args).unwrap();

        assert_eq!(
            config.dash_map.unwrap().memory_limit,
            parse_memory_mb("128MiB").unwrap()
        );
    }

    #[test]
    fn test_invalid_memory_limit() {
        // Test if an invalid memory limit results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "dash-map".to_string(),
            "--memory-limit".to_string(),
            "invalid".to_string(),
        ];
        let result = MemcrsdConfig::try_parse_from(args);

        assert!(result.is_err());
    }

    #[test]
    fn test_runtime_type() {
        // Test if the runtime type is parsed correctly
        let args = vec![
            "".to_string(),
            "--runtime-type".to_string(),
            "multi-thread".to_string(),
        ];
        let config = MemcrsdConfig::try_parse_from(args).unwrap();

        assert_eq!(config.runtime_type, RuntimeType::MultiThread);
    }

    #[test]
    fn test_eviction_policy() {
        let policy = vec!["tiny-lfu", "lru", "none"];
        let policies = vec![
            EvictionPolicy::TinyLeastFrequentlyUsed,
            EvictionPolicy::LeastRecentlyUsed,
            EvictionPolicy::None,
        ];

        let policy_iter = policy.iter().zip(policies.iter());
        for (p, policy) in policy_iter {
            // Test if the eviction policy is parsed correctly
            let args = vec![
                "".to_string(),
                "--eviction-policy".to_string(),
                p.to_string(),
            ];
            let config = MemcrsdConfig::try_parse_from(args).unwrap();

            assert_eq!(config.moka.unwrap().eviction_policy, *policy);
        }
    }

    #[test]
    fn test_invalid_eviction_policy() {
        // Test if an invalid eviction policy results in an error
        let args = vec![
            "".to_string(),
            "--eviction-policy".to_string(),
            "invalid-policy".to_string(),
        ];
        let result = MemcrsdConfig::try_parse_from(args);

        assert!(result.is_err());
        let error = result.unwrap_err();
        let source = error.source().unwrap();
        assert_eq!(
            source.to_string(),
            "Invalid eviction policy: invalid-policy"
        );
    }

    #[test]
    fn test_store_engine() {
        // Test if the store engine is parsed correctly
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "moka".to_string(),
        ];
        let config = parse(args).unwrap();

        assert_eq!(config.store_engine, StoreEngine::Moka);
    }

    #[test]
    fn test_invalid_store_engine() {
        // Test if an invalid store engine results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "invalid-store".to_string(),
        ];
        let result = MemcrsdConfig::try_parse_from(args);

        assert!(result.is_err());
        let error = result.unwrap_err();
        let source = error.source().unwrap();
        assert_eq!(
            source.to_string(),
            "Invalid store engine selected: invalid-store"
        );
    }

    #[test]
    fn test_moka_flags() {
        // Test if an invalid store engine results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "moka".to_string(),
            "--max-capacity".to_string(),
            "1024".to_string(),
            "--eviction-policy".to_string(),
            "lru".to_string(),
        ];
        let result = MemcrsdConfig::from_args(args);
        assert_eq!(result.is_err(), false);
        let config = result.unwrap();
        assert_eq!(config.store_engine, StoreEngine::Moka);
        let moka_config = config.moka.unwrap();
        assert_eq!(
            moka_config.eviction_policy,
            EvictionPolicy::LeastRecentlyUsed
        );
        assert_eq!(moka_config.max_capacity, 1024);
    }

    #[test]
    fn test_dashmap_flags() {
        // Test if an invalid store engine results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "dash-map".to_string(),
            "--memory-limit".to_string(),
            "1024M".to_string(),
        ];
        let result = MemcrsdConfig::from_args(args);

        assert_eq!(result.is_err(), false);
        let config = result.unwrap();
        assert_eq!(config.store_engine, StoreEngine::DashMap);
        let dashmap_config = config.dash_map.unwrap();
        assert_eq!(dashmap_config.memory_limit, 1024000000);
    }

    #[test]
    fn test_invalid_dashmap_flags() {
        // Test if an invalid store engine results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "dash-map".to_string(),
            "--max-capacity".to_string(),
            "1024".to_string(),
            "--eviction-policy".to_string(),
            "lru".to_string(),
        ];
        let result = MemcrsdConfig::from_args(args);

        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_moka_flags() {
        // Test if an invalid store engine results in an error
        let args = vec![
            "".to_string(),
            "--store-engine".to_string(),
            "moka".to_string(),
            "--memory-limit".to_string(),
            "1024M".to_string(),
        ];
        let result = MemcrsdConfig::from_args(args);

        assert!(result.is_err());
    }

    #[test]
    fn cpu_no_pin_flag_requested() {
        // Test if an invalid store engine results in an error
        let args = vec!["".to_string(), "--cpu-no-pin".to_string()];
        let result = MemcrsdConfig::try_parse_from(args);

        assert_eq!(result.is_err(), false);
        let config = result.unwrap();
        assert_eq!(config.cpu_no_pin, true);
    }

    #[test]
    fn test_verbose_flag() {
        // Test if the verbose flag is parsed correctly
        let args = vec![
            "".to_string(),
            "--verbose".to_string(),
            "--verbose".to_string(),
        ];
        let config = parse(args).unwrap();

        assert_eq!(config.verbose, 2);
    }
}

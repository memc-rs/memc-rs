use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EvictionPolicy {
    None,
    TinyLeastFrequentlyUsed,
    LeastRecentlyUsed,
}

impl EvictionPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            EvictionPolicy::None => "None",
            EvictionPolicy::TinyLeastFrequentlyUsed => "Tiny LFU",
            EvictionPolicy::LeastRecentlyUsed => "LRU",
        }
    }
}

impl Display for EvictionPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvictionPolicy::None => write!(f, "none"),
            EvictionPolicy::TinyLeastFrequentlyUsed => write!(f, "tiny-lfu"),
            EvictionPolicy::LeastRecentlyUsed => write!(f, "lru"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseEvictionPolicyError {
    s: String,
}

impl ParseEvictionPolicyError {
    pub fn new(s: &str) -> Self {
        ParseEvictionPolicyError { s: String::from(s) }
    }
}

impl Display for ParseEvictionPolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unknown policy `{}`, expected lru, tiny-lfu or none",
            self.s
        )
    }
}

impl Error for ParseEvictionPolicyError {}

impl FromStr for EvictionPolicy {
    type Err = ParseEvictionPolicyError;

    fn from_str(s: &str) -> Result<EvictionPolicy, Self::Err> {
        match s {
            "none" => Ok(EvictionPolicy::None),
            "LFU" | "tiny-lfu" | "tiny-least-frequently-used" => {
                Ok(EvictionPolicy::TinyLeastFrequentlyUsed)
            }
            "LRU" | "lru" | "least-recently-used" => Ok(EvictionPolicy::LeastRecentlyUsed),
            _ => Err(ParseEvictionPolicyError::new(s)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eviction_policy_as_str() {
        assert_eq!(EvictionPolicy::None.as_str(), "None");
        assert_eq!(EvictionPolicy::TinyLeastFrequentlyUsed.as_str(), "Tiny LFU");
        assert_eq!(EvictionPolicy::LeastRecentlyUsed.as_str(), "LRU");
    }

    #[test]
    fn test_eviction_policy_from_str() {
        let none = EvictionPolicy::from_str("none").unwrap();
        let tiny_lfu = EvictionPolicy::from_str("tiny-least-frequently-used").unwrap();
        let lru = EvictionPolicy::from_str("least-recently-used").unwrap();

        assert_eq!(none, EvictionPolicy::None);
        assert_eq!(tiny_lfu, EvictionPolicy::TinyLeastFrequentlyUsed);
        assert_eq!(lru, EvictionPolicy::LeastRecentlyUsed);
    }
}

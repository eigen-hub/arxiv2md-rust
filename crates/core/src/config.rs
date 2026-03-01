//! Environment-based configuration with sensible defaults.
//!
//! Port of Python `config.py`.

use std::env;
use std::path::PathBuf;

/// Resolved configuration for arxiv2md.
#[derive(Debug, Clone)]
pub struct Config {
    pub cache_path: PathBuf,
    pub cache_ttl_seconds: i64,
    pub fetch_timeout_secs: f64,
    pub fetch_max_retries: u32,
    pub fetch_backoff_secs: f64,
    pub user_agent: String,
}

impl Config {
    /// Load configuration from environment variables, falling back to defaults.
    pub fn from_env() -> Self {
        Self {
            cache_path: env_path("ARXIV2MD_CACHE_PATH", ".arxiv2md_cache"),
            cache_ttl_seconds: env_parse("ARXIV2MD_CACHE_TTL_SECONDS", 86400),
            fetch_timeout_secs: env_parse("ARXIV2MD_FETCH_TIMEOUT_S", 10.0),
            fetch_max_retries: env_parse("ARXIV2MD_FETCH_MAX_RETRIES", 2),
            fetch_backoff_secs: env_parse("ARXIV2MD_FETCH_BACKOFF_S", 0.5),
            user_agent: env::var("ARXIV2MD_USER_AGENT")
                .unwrap_or_else(|_| "arxiv2md/0.1 (+https://github.com/arxiv2md/arxiv2md)".into()),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::from_env()
    }
}

fn env_path(key: &str, default: &str) -> PathBuf {
    let raw = env::var(key).unwrap_or_else(|_| default.into());
    let path = PathBuf::from(shellexpand::tilde(&raw).into_owned());
    if path.is_relative() {
        std::env::current_dir()
            .unwrap_or_default()
            .join(path)
    } else {
        path
    }
}

fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

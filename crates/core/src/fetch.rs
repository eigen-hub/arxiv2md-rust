//! Fetch and cache arXiv HTML pages.
//!
//! Port of Python `fetch.py`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reqwest::Client;

use crate::config::Config;

const RETRY_STATUS: &[u16] = &[429, 500, 502, 503, 504];

/// Fetch arXiv HTML, with local caching and retry logic.
///
/// Tries `html_url` first, then falls back to `ar5iv_url` on 404.
pub async fn fetch_arxiv_html(
    html_url: &str,
    arxiv_id: &str,
    version: Option<&str>,
    use_cache: bool,
    ar5iv_url: Option<&str>,
    config: &Config,
) -> Result<String, FetchError> {
    let cache_dir = cache_dir_for(arxiv_id, version, config);
    let html_path = cache_dir.join("source.html");

    if use_cache && is_cache_fresh(&html_path, config) {
        return fs::read_to_string(&html_path).map_err(|e| FetchError::Io(e.to_string()));
    }

    // Try primary URL
    match fetch_with_retries(html_url, config).await {
        Ok(html_text) => {
            fs::create_dir_all(&cache_dir).ok();
            fs::write(&html_path, &html_text).ok();
            return Ok(html_text);
        }
        Err(primary_error) => {
            // On 404, try ar5iv fallback
            if let Some(ar5iv) = ar5iv_url {
                if matches!(&primary_error, FetchError::NoHtmlVersion) {
                    if let Ok(html_text) = fetch_with_retries(ar5iv, config).await {
                        fs::create_dir_all(&cache_dir).ok();
                        fs::write(&html_path, &html_text).ok();
                        return Ok(html_text);
                    }
                }
            }
            return Err(primary_error);
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("this paper does not have an HTML version available on arXiv")]
    NoHtmlVersion,
    #[error("HTTP {0} from arXiv")]
    HttpStatus(u16),
    #[error("request error: {0}")]
    Request(String),
    #[error("unexpected content-type: {0}")]
    UnexpectedContentType(String),
    #[error("failed to fetch HTML from {url}: {reason}")]
    Failed { url: String, reason: String },
    #[error("I/O error: {0}")]
    Io(String),
}

async fn fetch_with_retries(url: &str, config: &Config) -> Result<String, FetchError> {
    let client = Client::builder()
        .timeout(Duration::from_secs_f64(config.fetch_timeout_secs))
        .user_agent(&config.user_agent)
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| FetchError::Request(e.to_string()))?;

    let mut last_err: Option<FetchError> = None;

    for attempt in 0..=config.fetch_max_retries {
        match client.get(url).send().await {
            Ok(response) => {
                let status = response.status().as_u16();

                if status == 404 {
                    return Err(FetchError::NoHtmlVersion);
                }

                if RETRY_STATUS.contains(&status) {
                    last_err = Some(FetchError::HttpStatus(status));
                } else if !response.status().is_success() {
                    return Err(FetchError::HttpStatus(status));
                } else {
                    // Check content-type
                    let content_type = response
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");

                    if !content_type.contains("text/html") {
                        return Err(FetchError::UnexpectedContentType(
                            content_type.to_string(),
                        ));
                    }

                    return response
                        .text()
                        .await
                        .map_err(|e| FetchError::Request(e.to_string()));
                }
            }
            Err(e) => {
                last_err = Some(FetchError::Request(e.to_string()));
            }
        }

        if attempt < config.fetch_max_retries {
            let backoff =
                Duration::from_secs_f64(config.fetch_backoff_secs * (2u64.pow(attempt) as f64));
            tokio::time::sleep(backoff).await;
        }
    }

    Err(FetchError::Failed {
        url: url.to_string(),
        reason: last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown".into()),
    })
}

fn is_cache_fresh(html_path: &Path, config: &Config) -> bool {
    if !html_path.exists() {
        return false;
    }
    if config.cache_ttl_seconds <= 0 {
        return true;
    }
    let Ok(metadata) = fs::metadata(html_path) else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    let Ok(age) = SystemTime::now().duration_since(modified) else {
        return false;
    };
    age.as_secs() <= config.cache_ttl_seconds as u64
}

fn cache_dir_for(arxiv_id: &str, version: Option<&str>, config: &Config) -> PathBuf {
    let mut base = arxiv_id.to_string();
    if let Some(v) = version {
        if base.ends_with(v) {
            base = base[..base.len() - v.len()].to_string();
        }
    }
    let version_tag = version.unwrap_or("latest");
    let key = format!("{base}__{version_tag}").replace('/', "_");
    config.cache_path.join(key)
}

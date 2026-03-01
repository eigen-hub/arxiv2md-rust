//! Parse and normalize arXiv inputs.
//!
//! Port of Python `query_parser.py`.

use regex::Regex;
use std::sync::LazyLock;
use uuid::Uuid;

use crate::config::Config;
use crate::schemas::{ArxivQuery, SectionFilterMode};

const ARXIV_HOST: &str = "arxiv.org";
const ARXIV_PATH_KINDS: &[&str] = &["abs", "pdf", "html"];

static ARXIV_ID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<base>(\d{4}\.\d{4,5}|[a-zA-Z\-]+/\d{7}))(v(?P<version>\d+))?$").unwrap()
});

/// Parse a raw arXiv ID or URL into a normalized query object.
pub fn parse_arxiv_input(input_text: &str, config: &Config) -> Result<ArxivQuery, QueryError> {
    let raw = input_text.trim();
    if raw.is_empty() {
        return Err(QueryError::EmptyInput);
    }

    let (normalized_id, version) = extract_arxiv_id(raw)?;
    let html_url = format!("https://{ARXIV_HOST}/html/{normalized_id}");
    let ar5iv_url = format!("https://ar5iv.labs.arxiv.org/html/{normalized_id}");
    let abs_url = format!("https://{ARXIV_HOST}/abs/{normalized_id}");
    let id = Uuid::new_v4();

    Ok(ArxivQuery {
        input_text: raw.to_string(),
        arxiv_id: normalized_id,
        version,
        html_url,
        ar5iv_url,
        abs_url,
        cache_dir: config.cache_path.join(id.to_string()),
        id,
        remove_refs: false,
        remove_toc: false,
        remove_inline_citations: false,
        section_filter_mode: SectionFilterMode::default(),
        sections: Vec::new(),
    })
}

#[derive(Debug, thiserror::Error)]
pub enum QueryError {
    #[error("input_text cannot be empty")]
    EmptyInput,
    #[error("unrecognized arXiv identifier: {0}")]
    UnrecognizedId(String),
    #[error("unsupported host: {0}")]
    UnsupportedHost(String),
    #[error("invalid arXiv URL: missing path")]
    MissingPath,
}

fn extract_arxiv_id(raw: &str) -> Result<(String, Option<String>), QueryError> {
    let cleaned = strip_arxiv_prefix(raw);
    if looks_like_url(&cleaned) {
        extract_from_url(&cleaned)
    } else {
        normalize_id(&cleaned)
    }
}

fn strip_arxiv_prefix(value: &str) -> String {
    if value.to_ascii_lowercase().starts_with("arxiv:") {
        value.splitn(2, ':').nth(1).unwrap_or("").trim().to_string()
    } else {
        value.to_string()
    }
}

fn looks_like_url(value: &str) -> bool {
    if value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("arxiv.org/")
    {
        return true;
    }
    if let Some(first) = value.split('/').next() {
        if ARXIV_PATH_KINDS.contains(&first) {
            return true;
        }
    }
    false
}

fn extract_from_url(url: &str) -> Result<(String, Option<String>), QueryError> {
    let mut url = url.to_string();

    // Handle path-style inputs like "html/2501.11120v1"
    if !url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with("arxiv.org/")
    {
        if let Some(first) = url.split('/').next() {
            if ARXIV_PATH_KINDS.contains(&first) {
                url = format!("https://arxiv.org/{url}");
            }
        }
    }

    if url.starts_with("arxiv.org/") {
        url = format!("https://{url}");
    }

    let parsed = url::Url::parse(&url).map_err(|_| QueryError::MissingPath)?;

    if let Some(host) = parsed.host_str() {
        if !host.contains(ARXIV_HOST) {
            return Err(QueryError::UnsupportedHost(host.to_string()));
        }
    }

    let path_parts: Vec<&str> = parsed.path().split('/').filter(|p| !p.is_empty()).collect();
    if path_parts.is_empty() {
        return Err(QueryError::MissingPath);
    }

    if ARXIV_PATH_KINDS.contains(&path_parts[0]) && path_parts.len() >= 2 {
        let mut arxiv_part = path_parts[1].to_string();
        if path_parts[0] == "pdf" && arxiv_part.ends_with(".pdf") {
            arxiv_part = arxiv_part[..arxiv_part.len() - 4].to_string();
        }
        return normalize_id(&arxiv_part);
    }

    normalize_id(path_parts[0])
}

fn normalize_id(value: &str) -> Result<(String, Option<String>), QueryError> {
    let caps = ARXIV_ID_RE
        .captures(value)
        .ok_or_else(|| QueryError::UnrecognizedId(value.to_string()))?;

    let base = caps.name("base").ok_or_else(|| QueryError::UnrecognizedId(value.to_string()))?.as_str();
    let version = caps.name("version").map(|v| format!("v{}", v.as_str()));
    let normalized = match &version {
        Some(v) => format!("{base}{v}"),
        None => base.to_string(),
    };

    Ok((normalized, version))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config::from_env()
    }

    #[test]
    fn test_bare_id() {
        let q = parse_arxiv_input("2301.12345", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345");
        assert_eq!(q.version, None);
    }

    #[test]
    fn test_versioned_id() {
        let q = parse_arxiv_input("2301.12345v2", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345v2");
        assert_eq!(q.version, Some("v2".into()));
    }

    #[test]
    fn test_url() {
        let q = parse_arxiv_input("https://arxiv.org/abs/2301.12345v1", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345v1");
        assert_eq!(q.version, Some("v1".into()));
    }

    #[test]
    fn test_arxiv_prefix() {
        let q = parse_arxiv_input("arXiv:2301.12345", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345");
    }

    #[test]
    fn test_path_style() {
        let q = parse_arxiv_input("html/2301.12345v1", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345v1");
    }

    #[test]
    fn test_empty() {
        assert!(parse_arxiv_input("", &cfg()).is_err());
    }

    #[test]
    fn test_pdf_url() {
        let q = parse_arxiv_input("https://arxiv.org/pdf/2301.12345.pdf", &cfg()).unwrap();
        assert_eq!(q.arxiv_id, "2301.12345");
    }
}

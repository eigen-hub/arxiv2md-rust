//! Shared data types for arxiv2md.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// A hierarchical section node extracted from arXiv HTML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionNode {
    pub title: String,
    pub level: u8, // 1..=6
    pub anchor: Option<String>,
    pub html: Option<String>,
    pub markdown: Option<String>,
    pub children: Vec<SectionNode>,
}

/// Final ingestion output — summary, tree, and content.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestionResult {
    pub summary: String,
    pub sections_tree: String,
    pub content: String,
}

/// Parsed arXiv query details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArxivQuery {
    pub input_text: String,
    pub arxiv_id: String,
    pub version: Option<String>,
    pub html_url: String,
    pub ar5iv_url: String,
    pub abs_url: String,
    pub id: Uuid,
    pub cache_dir: PathBuf,
    pub remove_refs: bool,
    pub remove_toc: bool,
    pub remove_inline_citations: bool,
    pub section_filter_mode: SectionFilterMode,
    pub sections: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionFilterMode {
    Include,
    Exclude,
}

impl Default for SectionFilterMode {
    fn default() -> Self {
        Self::Exclude
    }
}

/// Metadata extracted during ingestion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperMetadata {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub r#abstract: Option<String>,
}

/// Parsed HTML content before markdown conversion.
#[derive(Debug, Clone)]
pub struct ParsedArxivHtml {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub r#abstract: Option<String>,
    pub sections: Vec<SectionNode>,
}

//! Ingestion pipeline for arXiv HTML → Markdown.
//!
//! Port of Python `ingestion.py`.

use crate::config::Config;
use crate::fetch::{fetch_arxiv_html, FetchError};
use crate::html_parser::parse_arxiv_html;
use crate::markdown::convert_fragment_to_markdown;
use crate::output::format_paper;
use crate::schemas::{IngestionResult, PaperMetadata, SectionFilterMode, SectionNode};
use crate::sections::{filter_sections, FilterMode};

const REFERENCE_TITLES: &[&str] = &["references", "bibliography"];
const ABSTRACT_TITLE: &str = "abstract";

/// Fetch, parse, and serialize an arXiv paper into Markdown.
pub async fn ingest_paper(
    arxiv_id: &str,
    version: Option<&str>,
    html_url: &str,
    ar5iv_url: Option<&str>,
    remove_refs: bool,
    remove_toc: bool,
    remove_inline_citations: bool,
    section_filter_mode: SectionFilterMode,
    sections: &[String],
    config: &Config,
) -> Result<(IngestionResult, PaperMetadata), FetchError> {
    let html = fetch_arxiv_html(html_url, arxiv_id, version, true, ar5iv_url, config).await?;
    let parsed = parse_arxiv_html(&html);

    let filter_mode = match section_filter_mode {
        SectionFilterMode::Include => FilterMode::Include,
        SectionFilterMode::Exclude => FilterMode::Exclude,
    };

    let mut filtered = filter_sections(&parsed.sections, filter_mode, &sections.to_vec());
    if remove_refs {
        let ref_titles: Vec<String> = REFERENCE_TITLES.iter().map(|s| s.to_string()).collect();
        filtered = filter_sections(&filtered, FilterMode::Exclude, &ref_titles);
    }

    // Determine if abstract should be included
    let selected_lower: Vec<String> = sections.iter().map(|s| s.to_lowercase()).collect();
    let include_abstract = match section_filter_mode {
        SectionFilterMode::Exclude => !selected_lower.contains(&ABSTRACT_TITLE.to_string()),
        SectionFilterMode::Include => {
            sections.is_empty() || selected_lower.contains(&ABSTRACT_TITLE.to_string())
        }
    };

    // Convert each section's HTML to Markdown
    for section in &mut filtered {
        populate_section_markdown(section, remove_inline_citations);
    }

    let abstract_text = if include_abstract {
        parsed.r#abstract.as_deref()
    } else {
        None
    };

    let result = format_paper(
        arxiv_id,
        version,
        parsed.title.as_deref(),
        &parsed.authors,
        abstract_text,
        &filtered,
        !remove_toc,
        parsed.r#abstract.is_some(),
    );

    let metadata = PaperMetadata {
        title: parsed.title,
        authors: parsed.authors,
        r#abstract: parsed.r#abstract,
    };

    Ok((result, metadata))
}

fn populate_section_markdown(section: &mut SectionNode, remove_inline_citations: bool) {
    if let Some(html) = &section.html {
        section.markdown = Some(convert_fragment_to_markdown(html, remove_inline_citations));
    }
    for child in &mut section.children {
        populate_section_markdown(child, remove_inline_citations);
    }
}

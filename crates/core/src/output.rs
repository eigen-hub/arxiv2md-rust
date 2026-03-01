//! Format arXiv sections into summary, tree, and content outputs.
//!
//! Port of Python `output_formatter.py`.

use crate::schemas::{IngestionResult, SectionNode};

/// Create summary, section tree, and content from parsed paper data.
pub fn format_paper(
    arxiv_id: &str,
    version: Option<&str>,
    title: Option<&str>,
    authors: &[String],
    r#abstract: Option<&str>,
    sections: &[SectionNode],
    include_toc: bool,
    include_abstract_in_tree: bool,
) -> IngestionResult {
    // Build section tree
    let mut tree_lines = vec!["Sections:".to_string()];
    if include_abstract_in_tree {
        tree_lines.push("Abstract".to_string());
    }
    tree_lines.push(create_sections_tree(sections, 0));
    let tree = tree_lines.join("\n");

    // Build content
    let content = render_content(r#abstract, sections, include_toc);

    // Build summary
    let mut summary_lines = Vec::new();
    if let Some(t) = title {
        summary_lines.push(format!("Title: {t}"));
    }
    summary_lines.push(format!("ArXiv: {arxiv_id}"));
    if let Some(v) = version {
        summary_lines.push(format!("Version: {v}"));
    }
    if !authors.is_empty() {
        summary_lines.push(format!("Authors: {}", authors.join(", ")));
    }
    summary_lines.push(format!("Sections: {}", count_sections(sections)));

    let summary = summary_lines.join("\n");

    IngestionResult {
        summary,
        sections_tree: tree,
        content,
    }
}

fn count_sections(sections: &[SectionNode]) -> usize {
    let mut total = 0;
    for section in sections {
        total += 1;
        total += count_sections(&section.children);
    }
    total
}

fn render_content(
    r#abstract: Option<&str>,
    sections: &[SectionNode],
    include_toc: bool,
) -> String {
    let mut blocks: Vec<String> = Vec::new();

    if include_toc {
        let toc = render_toc(sections, 0);
        if !toc.is_empty() {
            blocks.push(format!("## Contents\n{toc}"));
        }
    }

    if let Some(abs) = r#abstract {
        blocks.push("## Abstract".to_string());
        blocks.push(abs.trim().to_string());
    }

    for section in sections {
        render_section(section, &mut blocks);
    }

    blocks
        .into_iter()
        .filter(|b| !b.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string()
}

fn render_section(section: &SectionNode, blocks: &mut Vec<String>) {
    let level = section.level.min(6) as usize;
    blocks.push(format!("{} {}", "#".repeat(level), section.title));
    if let Some(md) = &section.markdown {
        blocks.push(md.clone());
    }
    for child in &section.children {
        render_section(child, blocks);
    }
}

fn render_toc(sections: &[SectionNode], indent: usize) -> String {
    let mut lines = Vec::new();
    for section in sections {
        let prefix = format!("{}- ", "  ".repeat(indent));
        lines.push(format!("{prefix}{}", section.title));
        if !section.children.is_empty() {
            lines.push(render_toc(&section.children, indent + 1));
        }
    }
    lines.join("\n")
}

fn create_sections_tree(sections: &[SectionNode], indent: usize) -> String {
    let mut lines = Vec::new();
    for section in sections {
        lines.push(format!("{}{}", " ".repeat(indent * 4), section.title));
        if !section.children.is_empty() {
            lines.push(create_sections_tree(&section.children, indent + 1));
        }
    }
    lines.join("\n")
}

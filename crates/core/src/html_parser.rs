//! Parse arXiv HTML into metadata and section structure.
//!
//! Port of Python `html_parser.py`.

use regex::Regex;
use scraper::{Html, Selector, ElementRef};
use std::sync::LazyLock;

use crate::schemas::{ParsedArxivHtml, SectionNode};

// Compile selectors once
static SEL_ARTICLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("article.ltx_document").unwrap());
static SEL_ARTICLE_ANY: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("article").unwrap());
static SEL_TITLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1.ltx_title").unwrap());
static SEL_TITLE_TAG: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").unwrap());
static SEL_AUTHORS_DIV: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("div.ltx_authors").unwrap());
static SEL_AUTHOR_BOLD: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("span.ltx_text.ltx_font_bold").unwrap());
static SEL_AUTHOR_NAME: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse(".ltx_personname").unwrap());
static SEL_ABSTRACT: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse(".ltx_abstract").unwrap());
static SEL_HEADING: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1, h2, h3, h4, h5, h6").unwrap());
static SEL_SUP: LazyLock<Selector> = LazyLock::new(|| Selector::parse("sup").unwrap());
static SEL_NOTE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse(".ltx_note, .ltx_role_footnote").unwrap());
static SEL_SECTION: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("section").unwrap());

static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w.+\-]+@[\w.\-]+\.\w+$").unwrap());
static MULTI_SPACE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").unwrap());

const SKIP_KEYWORDS: &[&str] = &[
    "footnotemark:",
    "equal contribution",
    "work performed",
    "listing order",
];
const MAX_AUTHOR_PART_LENGTH: usize = 80;

/// Extract title, authors, abstract, and section tree from arXiv HTML.
pub fn parse_arxiv_html(html: &str) -> ParsedArxivHtml {
    let document = Html::parse_document(html);

    let title = extract_title(&document);
    let authors = extract_authors(&document);
    let r#abstract = extract_abstract(&document);
    let sections = extract_sections(&document);

    ParsedArxivHtml {
        title,
        authors,
        r#abstract,
        sections,
    }
}

fn find_document_root<'a>(doc: &'a Html) -> Option<ElementRef<'a>> {
    doc.select(&SEL_ARTICLE)
        .next()
        .or_else(|| doc.select(&SEL_ARTICLE_ANY).next())
}

fn extract_title(doc: &Html) -> Option<String> {
    doc.select(&SEL_TITLE)
        .next()
        .map(|el| clean_text(&el.text().collect::<Vec<_>>().join(" ")))
        .or_else(|| {
            doc.select(&SEL_TITLE_TAG)
                .next()
                .map(|el| clean_text(&el.text().collect::<Vec<_>>().join(" ")))
        })
}

fn extract_authors(doc: &Html) -> Vec<String> {
    let container = match doc.select(&SEL_AUTHORS_DIV).next() {
        Some(c) => c,
        None => return Vec::new(),
    };

    // Try bold spans first (most common), then personname spans
    let mut author_nodes: Vec<ElementRef> = container.select(&SEL_AUTHOR_BOLD).collect();
    if author_nodes.is_empty() {
        author_nodes = container.select(&SEL_AUTHOR_NAME).collect();
    }

    let mut authors = Vec::new();
    for node in author_nodes {
        for name in clean_author_text(node) {
            if !name.is_empty() && !authors.contains(&name) {
                authors.push(name);
            }
        }
    }
    authors
}

fn clean_author_text(node: ElementRef) -> Vec<String> {
    // Get text, skipping sup elements and note elements
    let mut parts = Vec::new();
    collect_author_text(node, &mut parts);

    let full = parts.join(" ");
    let mut cleaned = Vec::new();

    for line in full.lines() {
        let part = clean_text(line).trim_start_matches('&').trim().to_string();
        if part.is_empty() {
            continue;
        }
        if EMAIL_RE.is_match(&part) {
            continue;
        }
        if part.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let part_lower = part.to_lowercase();
        if SKIP_KEYWORDS.iter().any(|kw| part_lower.contains(kw)) {
            continue;
        }
        if part.len() > MAX_AUTHOR_PART_LENGTH {
            continue;
        }
        if part.matches('.').count() > 1 || (part.ends_with('.') && part.len() > 40) {
            continue;
        }
        cleaned.push(part);
    }

    cleaned
}

fn collect_author_text(el: ElementRef, out: &mut Vec<String>) {
    for child in el.children() {
        if let Some(text) = child.value().as_text() {
            out.push(text.to_string());
        } else if let Some(elem) = child.value().as_element() {
            let tag = elem.name();
            // Skip sup and note elements
            if tag == "sup" {
                continue;
            }
            let classes: Vec<&str> = elem
                .attr("class")
                .unwrap_or("")
                .split_whitespace()
                .collect();
            if classes.iter().any(|c| c.starts_with("ltx_note") || c.starts_with("ltx_role_footnote")) {
                continue;
            }
            // Recurse into child element
            if let Some(child_ref) = ElementRef::wrap(child) {
                collect_author_text(child_ref, out);
            }
        }
    }
}

fn extract_abstract(doc: &Html) -> Option<String> {
    doc.select(&SEL_ABSTRACT)
        .next()
        .map(|el| clean_text(&el.text().collect::<Vec<_>>().join(" ")))
}

fn extract_sections(doc: &Html) -> Vec<SectionNode> {
    let root = match find_document_root(doc) {
        Some(r) => r,
        None => return Vec::new(),
    };

    // Gather all headings that are not the document title, not inside nav or abstract
    let mut headings: Vec<ElementRef> = Vec::new();
    for heading in root.select(&SEL_HEADING) {
        // Skip title headings
        let classes = heading.value().attr("class").unwrap_or("");
        if classes.contains("ltx_title_document") {
            continue;
        }
        // Skip headings inside nav
        if has_ancestor_tag(heading, "nav") {
            continue;
        }
        // Skip headings inside abstract
        if has_ancestor_class(heading, "ltx_abstract") {
            continue;
        }
        headings.push(heading);
    }

    // Build section tree from headings
    let mut sections: Vec<SectionNode> = Vec::new();
    let mut stack: Vec<SectionNode> = Vec::new();

    for heading in &headings {
        let tag_name = heading.value().name();
        let level: u8 = tag_name[1..].parse().unwrap_or(2);
        let title = clean_text(&heading.text().collect::<Vec<_>>().join(" "));
        let anchor = heading
            .value()
            .attr("id")
            .map(String::from)
            .or_else(|| {
                heading
                    .parent()
                    .and_then(|p| ElementRef::wrap(p))
                    .and_then(|p| p.value().attr("id").map(String::from))
            });

        let html = collect_section_html(*heading);

        let node = SectionNode {
            title,
            level,
            anchor,
            html,
            markdown: None,
            children: Vec::new(),
        };

        // Pop stack until parent level
        while let Some(top) = stack.last() {
            if top.level >= level {
                let Some(popped) = stack.pop() else { break; };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(popped);
                } else {
                    sections.push(popped);
                }
            } else {
                break;
            }
        }

        stack.push(node);
    }

    // Flush remaining stack
    while let Some(popped) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(popped);
        } else {
            sections.push(popped);
        }
    }

    sections
}

fn collect_section_html(heading: ElementRef) -> Option<String> {
    // Find the parent <section> element
    let section = {
        let mut current = heading.parent();
        loop {
            match current {
                Some(node) => {
                    if let Some(el) = node.value().as_element() {
                        if el.name() == "section" {
                            break ElementRef::wrap(node);
                        }
                    }
                    current = node.parent();
                }
                None => break None,
            }
        }
    };

    let section = section?;

    let mut parts: Vec<String> = Vec::new();
    let mut started = false;

    for child in section.children() {
        if !started {
            // Check if this child is the heading itself
            if let Some(el) = ElementRef::wrap(child) {
                if el == heading {
                    started = true;
                }
            }
            continue;
        }

        // Skip nested section elements
        if let Some(el) = child.value().as_element() {
            if el.name() == "section" {
                continue;
            }
            let classes = el.attr("class").unwrap_or("");
            if classes.contains("ltx_section")
                || classes.contains("ltx_subsection")
                || classes.contains("ltx_subsubsection")
            {
                continue;
            }
        }

        if let Some(text) = child.value().as_text() {
            let s = text.to_string();
            if !s.trim().is_empty() {
                parts.push(s);
            }
        } else if let Some(el_ref) = ElementRef::wrap(child) {
            parts.push(el_ref.html());
        }
    }

    let html = parts.join("").trim().to_string();
    if html.is_empty() {
        None
    } else {
        Some(html)
    }
}

fn has_ancestor_tag(el: ElementRef, tag: &str) -> bool {
    let mut current = el.parent();
    while let Some(node) = current {
        if let Some(elem) = node.value().as_element() {
            if elem.name() == tag {
                return true;
            }
        }
        current = node.parent();
    }
    false
}

fn has_ancestor_class(el: ElementRef, class: &str) -> bool {
    let mut current = el.parent();
    while let Some(node) = current {
        if let Some(elem) = node.value().as_element() {
            if elem.attr("class").unwrap_or("").contains(class) {
                return true;
            }
        }
        current = node.parent();
    }
    false
}

fn clean_text(s: &str) -> String {
    MULTI_SPACE_RE.replace_all(s.trim(), " ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extracts_metadata_and_sections() {
        let html = r#"
        <html>
          <body>
            <article class="ltx_document">
              <h1 class="ltx_title ltx_title_document">Sample Title</h1>
              <div class="ltx_authors">
                <span class="ltx_text ltx_font_bold">Alice<sup>1</sup></span>
                <span class="ltx_text ltx_font_bold">Bob<sup>2</sup></span>
              </div>
              <div class="ltx_abstract">
                <p>Abstract text.</p>
              </div>
              <section class="ltx_section" id="S1">
                <h2 class="ltx_title ltx_title_section">1 Intro</h2>
                <div class="ltx_para"><p>Intro text.</p></div>
              </section>
            </article>
          </body>
        </html>
        "#;

        let parsed = parse_arxiv_html(html);

        assert_eq!(parsed.title.as_deref(), Some("Sample Title"));
        assert_eq!(parsed.authors, vec!["Alice", "Bob"]);
        assert_eq!(parsed.r#abstract.as_deref(), Some("Abstract text."));
        assert_eq!(parsed.sections.len(), 1);
        assert_eq!(parsed.sections[0].title, "1 Intro");
        assert!(
            parsed.sections[0].html.as_ref().is_some_and(|h| h.contains("Intro text.")),
            "should contain Intro text: {:?}",
            parsed.sections[0].html
        );
    }
}

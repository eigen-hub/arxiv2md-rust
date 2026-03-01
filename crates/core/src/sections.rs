//! Section filtering and utilities.
//!
//! Port of Python `sections.py`.

use regex::Regex;
use std::sync::LazyLock;

use crate::schemas::SectionNode;

static LEADING_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\dA-Za-z.\-]+\s+").unwrap());
static MULTI_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Normalize section titles for comparison — strips leading numbering and excess whitespace.
pub fn normalize_section_title(title: &str) -> String {
    let t = title.trim().to_lowercase();
    let t = LEADING_NUMBER_RE.replace(&t, "");
    MULTI_SPACE_RE.replace_all(&t, " ").trim().to_string()
}

/// Filter sections by title using include or exclude mode.
pub fn filter_sections(
    sections: &[SectionNode],
    mode: FilterMode,
    selected: &[String],
) -> Vec<SectionNode> {
    let selected_titles: std::collections::HashSet<String> = selected
        .iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| normalize_section_title(s))
        .collect();

    if selected_titles.is_empty() {
        return sections.to_vec();
    }

    filter_recursive(sections, mode, &selected_titles)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Include,
    Exclude,
}

fn filter_recursive(
    nodes: &[SectionNode],
    mode: FilterMode,
    selected: &std::collections::HashSet<String>,
) -> Vec<SectionNode> {
    let mut result = Vec::new();

    for node in nodes {
        let normalized = normalize_section_title(&node.title);
        let in_selected = selected.contains(&normalized);

        match mode {
            FilterMode::Include => {
                if in_selected {
                    result.push(node.clone());
                } else {
                    let children = filter_recursive(&node.children, mode, selected);
                    if !children.is_empty() {
                        let mut cloned = node.clone();
                        cloned.children = children;
                        result.push(cloned);
                    }
                }
            }
            FilterMode::Exclude => {
                if in_selected {
                    continue;
                }
                let mut cloned = node.clone();
                cloned.children = filter_recursive(&node.children, mode, selected);
                result.push(cloned);
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_section(title: &str, level: u8) -> SectionNode {
        SectionNode {
            title: title.to_string(),
            level,
            anchor: None,
            html: None,
            markdown: None,
            children: Vec::new(),
        }
    }

    #[test]
    fn test_normalize_title() {
        assert_eq!(normalize_section_title("1 Introduction"), "introduction");
        assert_eq!(normalize_section_title("A.1  Appendix Details  "), "appendix details");
        assert_eq!(normalize_section_title("References"), "references");
    }

    #[test]
    fn test_exclude_mode() {
        let secs = vec![
            make_section("1 Introduction", 2),
            make_section("References", 2),
            make_section("2 Methods", 2),
        ];
        let result = filter_sections(&secs, FilterMode::Exclude, &["references".into()]);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "1 Introduction");
        assert_eq!(result[1].title, "2 Methods");
    }

    #[test]
    fn test_include_mode() {
        let secs = vec![
            make_section("1 Introduction", 2),
            make_section("References", 2),
            make_section("2 Methods", 2),
        ];
        let result = filter_sections(&secs, FilterMode::Include, &["introduction".into()]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "1 Introduction");
    }

    #[test]
    fn test_empty_selected_returns_all() {
        let secs = vec![
            make_section("1 Introduction", 2),
            make_section("References", 2),
        ];
        let result = filter_sections(&secs, FilterMode::Exclude, &[]);
        assert_eq!(result.len(), 2);
    }
}

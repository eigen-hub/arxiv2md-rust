//! Convert arXiv HTML to Markdown with a custom serializer.
//!
//! Port of Python `markdown.py`.

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::sync::LazyLock;

// ── Selectors ──────────────────────────────────────────────────────────────────
static SEL_SCRIPT: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script, style, noscript, link, meta").unwrap());
static SEL_NAV_STRIP: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("nav.ltx_page_navbar, nav.ltx_TOC").unwrap());
static SEL_MISC_STRIP: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("button.sr-only, div.package-alerts, div.ltx_pagination, footer").unwrap()
});
static SEL_MATH: LazyLock<Selector> = LazyLock::new(|| Selector::parse("math").unwrap());
static SEL_ANNOTATION: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("annotation[encoding='application/x-tex']").unwrap());
static SEL_TABLE_TABULAR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("table.ltx_tabular").unwrap());
static SEL_TR: LazyLock<Selector> = LazyLock::new(|| Selector::parse("tr").unwrap());
static SEL_TD_TH: LazyLock<Selector> = LazyLock::new(|| Selector::parse("td, th").unwrap());
static SEL_TBODY: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("tbody, thead, tfoot").unwrap());
static SEL_TABLE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("table").unwrap());
static SEL_LI: LazyLock<Selector> = LazyLock::new(|| Selector::parse("li").unwrap());
static SEL_P: LazyLock<Selector> = LazyLock::new(|| Selector::parse("p").unwrap());
static SEL_IMG: LazyLock<Selector> = LazyLock::new(|| Selector::parse("img").unwrap());
static SEL_FIGCAPTION: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("figcaption").unwrap());

static EQUATION_TABLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"ltx_equationgroup|ltx_eqn_align|ltx_eqn_table").unwrap());
static MULTI_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());
static NEWLINE_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*").unwrap());
static NORMALIZE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
fn clean_latex(latex: &str) -> String {
    // Step 1: Remove unescaped % (i.e. % not preceded by \)
    let mut result = String::with_capacity(latex.len());
    let chars: Vec<char> = latex.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            // Check if preceded by backslash
            if i > 0 && chars[i - 1] == '\\' {
                result.push('%');
            }
            // else: skip unescaped %
        } else {
            result.push(chars[i]);
        }
        i += 1;
    }

    // Step 2: Replace \_ with _ and \^ with ^
    let mut out = String::with_capacity(result.len());
    let chars: Vec<char> = result.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '_' || chars[i + 1] == '^')
        {
            out.push(chars[i + 1]);
            i += 2;
        } else if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '[' || chars[i + 1] == ']') {
            // Step 3: Remove \ before [ or ]
            out.push(chars[i + 1]);
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    out
}

/// Convert an HTML fragment into Markdown without title/author/abstract handling.
pub fn convert_fragment_to_markdown(html: &str, remove_inline_citations: bool) -> String {
    let document = Html::parse_fragment(html);
    let blocks = serialize_children_from_html(&document, remove_inline_citations);
    blocks
        .into_iter()
        .filter(|b| !b.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string()
}

// ── Block-level serialization ──────────────────────────────────────────────────

fn serialize_children_from_html(doc: &Html, remove_citations: bool) -> Vec<String> {
    let root = doc.root_element();
    let mut blocks = Vec::new();
    for child in root.children() {
        if let Some(el) = ElementRef::wrap(child) {
            blocks.extend(serialize_block(el, remove_citations));
        }
    }
    blocks
}

fn serialize_children(container: ElementRef, remove_citations: bool) -> Vec<String> {
    let mut blocks = Vec::new();
    for child in container.children() {
        if let Some(el) = ElementRef::wrap(child) {
            blocks.extend(serialize_block(el, remove_citations));
        }
    }
    blocks
}

fn serialize_block(el: ElementRef, remove_citations: bool) -> Vec<String> {
    let tag = el.value().name();
    let _classes = el.value().attr("class").unwrap_or("");

    match tag {
        "section" | "article" | "div" | "span" => serialize_children(el, remove_citations),

        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level: usize = tag[1..].parse().unwrap_or(2);
            let heading = normalize_text(&el.text().collect::<Vec<_>>().join(" "));
            if heading.is_empty() {
                return Vec::new();
            }
            vec![format!("{} {heading}", "#".repeat(level))]
        }

        "p" => {
            let paragraph = serialize_paragraph(el, remove_citations);
            if paragraph.is_empty() {
                Vec::new()
            } else {
                vec![paragraph]
            }
        }

        "ul" | "ol" => {
            let lines = serialize_list(el, 0, remove_citations);
            if lines.is_empty() {
                Vec::new()
            } else {
                vec![lines.join("\n")]
            }
        }

        "figure" => {
            let fig = serialize_figure(el, remove_citations);
            if fig.is_empty() {
                Vec::new()
            } else {
                vec![fig]
            }
        }

        "table" => {
            let table_md = serialize_table(el, remove_citations);
            if table_md.is_empty() {
                Vec::new()
            } else {
                vec![table_md]
            }
        }

        "blockquote" => {
            let content = normalize_text(&serialize_inline(el, remove_citations));
            if content.is_empty() {
                Vec::new()
            } else {
                vec![format!("> {content}")]
            }
        }

        "br" => Vec::new(),

        _ => serialize_children(el, remove_citations),
    }
}

// ── Paragraph / inline ─────────────────────────────────────────────────────────

fn serialize_paragraph(el: ElementRef, remove_citations: bool) -> String {
    let content = serialize_inline(el, remove_citations);
    cleanup_inline_text(&content)
}

fn serialize_inline(el: ElementRef, remove_citations: bool) -> String {
    let tag = el.value().name();
    let classes = el.value().attr("class").unwrap_or("");

    match tag {
        "br" => "\n".to_string(),

        "em" | "i" => {
            let inner = serialize_children_inline(el, remove_citations);
            format!("*{inner}*")
        }

        "strong" | "b" => {
            let inner = serialize_children_inline(el, remove_citations);
            format!("**{inner}**")
        }

        "a" => {
            let text = serialize_children_inline(el, remove_citations)
                .trim()
                .to_string();
            let href = el.value().attr("href");

            if is_citation_link(href) {
                if remove_citations {
                    return String::new();
                }
                return text;
            }
            if remove_citations && is_internal_paper_link(href) {
                return text;
            }
            match href {
                Some(h) => {
                    let label = if text.is_empty() {
                        h.to_string()
                    } else {
                        text
                    };
                    format!("[{label}]({h})")
                }
                None => text,
            }
        }

        "sup" => {
            let text = serialize_children_inline(el, remove_citations)
                .trim()
                .to_string();
            if text.is_empty() {
                String::new()
            } else {
                format!("^{text}")
            }
        }

        "cite" => serialize_children_inline(el, remove_citations),

        "math" => {
            // MathML → LaTeX: extract annotation if available
            if let Some(ann) = el.select(&SEL_ANNOTATION).next() {
                let latex = ann.text().collect::<Vec<_>>().join("").trim().to_string();
                if !latex.is_empty() {
                    let latex = clean_latex(&latex);
                    return format!("${latex}$");
                }
            }
            let text = el.text().collect::<Vec<_>>().join(" ").trim().to_string();
            if text.is_empty() {
                String::new()
            } else {
                format!("${text}$")
            }
        }

        _ => {
            // ltx_note
            if classes.contains("ltx_note") {
                let text =
                    normalize_text(&serialize_children_inline(el, remove_citations));
                if text.is_empty() {
                    return String::new();
                }
                return format!("({text})");
            }
            serialize_children_inline(el, remove_citations)
        }
    }
}

fn serialize_children_inline(container: ElementRef, remove_citations: bool) -> String {
    let mut out = String::new();
    for child in container.children() {
        if let Some(text) = child.value().as_text() {
            out.push_str(text);
        } else if let Some(el) = ElementRef::wrap(child) {
            out.push_str(&serialize_inline(el, remove_citations));
        }
    }
    out
}

// ── Lists ──────────────────────────────────────────────────────────────────────

fn serialize_list(list_el: ElementRef, indent: usize, remove_citations: bool) -> Vec<String> {
    let mut lines = Vec::new();

    for item in list_el.children() {
        let Some(item_el) = ElementRef::wrap(item) else {
            continue;
        };
        if item_el.value().name() != "li" {
            continue;
        }

        let mut text_parts = Vec::new();
        let mut nested_lists: Vec<ElementRef> = Vec::new();

        for child in item_el.children() {
            if let Some(child_el) = ElementRef::wrap(child) {
                if child_el.value().name() == "ul" || child_el.value().name() == "ol" {
                    nested_lists.push(child_el);
                    continue;
                }
                text_parts.push(serialize_inline(child_el, remove_citations));
            } else if let Some(text) = child.value().as_text() {
                text_parts.push(text.to_string());
            }
        }

        let item_text = cleanup_inline_text(&text_parts.join(""));
        let prefix = format!("{}- ", "  ".repeat(indent));
        if item_text.is_empty() {
            lines.push(prefix.trim_end().to_string());
        } else {
            lines.push(format!("{prefix}{item_text}"));
        }

        for nested in nested_lists {
            lines.extend(serialize_list(nested, indent + 1, remove_citations));
        }
    }
    lines
}

// ── Tables ─────────────────────────────────────────────────────────────────────

fn serialize_table(table_el: ElementRef, remove_citations: bool) -> String {
    let classes = table_el.value().attr("class").unwrap_or("");

    // Check for equation tables
    if EQUATION_TABLE_RE.is_match(classes) {
        let eqn_text = normalize_text(&table_el.text().collect::<Vec<_>>().join(" "));
        if eqn_text.is_empty() {
            return String::new();
        }
        return format!("$$ {eqn_text} $$");
    }

    let mut rows: Vec<Vec<String>> = Vec::new();

    // Try tbody/thead/tfoot first, then direct rows
    let tbody_elements: Vec<ElementRef> = table_el.select(&SEL_TBODY).collect();

    if !tbody_elements.is_empty() {
        for tbody in tbody_elements {
            for row in tbody.children() {
                let Some(row_el) = ElementRef::wrap(row) else {
                    continue;
                };
                if row_el.value().name() != "tr" {
                    continue;
                }
                if let Some(cells) = extract_row_cells(row_el, remove_citations) {
                    rows.push(cells);
                }
            }
        }
    } else {
        for row in table_el.children() {
            let Some(row_el) = ElementRef::wrap(row) else {
                continue;
            };
            if row_el.value().name() != "tr" {
                continue;
            }
            if let Some(cells) = extract_row_cells(row_el, remove_citations) {
                rows.push(cells);
            }
        }
    }

    if rows.is_empty() {
        return String::new();
    }

    let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    // Normalize column count
    for row in &mut rows {
        while row.len() < max_cols {
            row.push(String::new());
        }
    }

    let header = &rows[0];
    let mut lines = vec![
        format!("| {} |", header.join(" | ")),
        format!("| {} |", vec!["---"; max_cols].join(" | ")),
    ];
    for row in &rows[1..] {
        lines.push(format!("| {} |", row.join(" | ")));
    }

    lines.join("\n")
}

fn extract_row_cells(row: ElementRef, remove_citations: bool) -> Option<Vec<String>> {
    let mut cells = Vec::new();
    for child in row.children() {
        let Some(cell) = ElementRef::wrap(child) else {
            continue;
        };
        let name = cell.value().name();
        if name != "td" && name != "th" {
            continue;
        }
        let text = cleanup_inline_text(&serialize_inline(cell, remove_citations))
            .replace('\n', "<br>");
        cells.push(text);
    }
    if cells.is_empty() {
        None
    } else {
        Some(cells)
    }
}

// ── Figures ────────────────────────────────────────────────────────────────────

fn serialize_figure(figure: ElementRef, remove_citations: bool) -> String {
    let classes = figure.value().attr("class").unwrap_or("");
    let is_table_figure = classes.contains("ltx_table");

    let caption = figure
        .select(&SEL_FIGCAPTION)
        .next()
        .map(|cap| normalize_text(&serialize_inline(cap, remove_citations)))
        .unwrap_or_default();

    let mut lines = Vec::new();

    if is_table_figure {
        if let Some(table) = figure.select(&SEL_TABLE).next() {
            let table_md = serialize_table(table, remove_citations);
            if !caption.is_empty() {
                lines.push(format!("**{caption}**"));
            }
            if !table_md.is_empty() {
                lines.push(table_md);
            }
        } else if !caption.is_empty() {
            lines.push(format!("Table: {caption}"));
        }
    } else {
        let img = figure.select(&SEL_IMG).next();
        let src = img.and_then(|i| i.value().attr("src"));
        let alt = img.and_then(|i| i.value().attr("alt"));

        if !caption.is_empty() {
            lines.push(format!("Figure: {caption}"));
        }
        if let Some(s) = src {
            let label = alt.unwrap_or("Image");
            lines.push(format!("{label}: {s}"));
        }
    }

    lines.join("\n").trim().to_string()
}


fn is_citation_link(href: Option<&str>) -> bool {
    match href {
        Some(h) => h.contains("#bib.") || h.starts_with("#bib"),
        None => false,
    }
}

fn is_internal_paper_link(href: Option<&str>) -> bool {
    match href {
        Some(h) => h.contains("arxiv.org/html/") && h.contains('#') && !h.contains("#bib"),
        None => false,
    }
}

fn cleanup_inline_text(text: &str) -> String {
    let s = MULTI_SPACE_RE.replace_all(text, " ");
    let s = NEWLINE_SPACE_RE.replace_all(&s, "\n");
    s.trim().to_string()
}

fn normalize_text(text: &str) -> String {
    NORMALIZE_RE.replace_all(text.trim(), " ").to_string()
}

// ── Tests ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_math_and_tables_render() {
        let html = r#"
        <div class="ltx_para"><p>Equation <math>
            <annotation encoding="application/x-tex">x+y</annotation>
        </math></p></div>
        <table class="ltx_tabular">
            <tr><th>A</th><th>B</th></tr>
            <tr><td>1</td><td>2</td></tr>
        </table>
        <table class="ltx_equationgroup">
            <tr><td>E = mc^2 (1)</td></tr>
        </table>
        "#;

        let md = convert_fragment_to_markdown(html, false);

        assert!(md.contains("$x+y$"), "should contain math: {md}");
        assert!(md.contains("| A | B |"), "should contain table header: {md}");
        assert!(md.contains("| 1 | 2 |"), "should contain table row: {md}");
        assert!(md.contains("$$"), "should contain equation block: {md}");
        assert!(md.contains("E = mc^2"), "should contain equation: {md}");
    }

    #[test]
    fn test_table_with_tbody() {
        let html = r#"
        <table class="ltx_tabular">
            <tbody>
                <tr><th>Model</th><th>Accuracy</th></tr>
                <tr><td>Llama-7B</td><td>70.12</td></tr>
                <tr><td>Llama-13B</td><td>72.39</td></tr>
            </tbody>
        </table>
        "#;

        let md = convert_fragment_to_markdown(html, false);

        assert!(md.contains("| Model | Accuracy |"));
        assert!(md.contains("| --- | --- |"));
        assert!(md.contains("| Llama-7B | 70.12 |"));
        assert!(md.contains("| Llama-13B | 72.39 |"));
    }

    #[test]
    fn test_table_inside_figure() {
        let html = r#"
        <figure class="ltx_table" id="S3.T1">
            <table class="ltx_tabular ltx_centering ltx_guessed_headers ltx_align_middle">
                <thead class="ltx_thead">
                    <tr class="ltx_tr">
                        <th class="ltx_td ltx_align_left ltx_th ltx_th_column">Model</th>
                        <th class="ltx_td ltx_align_center ltx_th ltx_th_column">Arc-c</th>
                        <th class="ltx_td ltx_align_center ltx_th ltx_th_column">Arc-e</th>
                    </tr>
                </thead>
                <tbody class="ltx_tbody">
                    <tr class="ltx_tr">
                        <td class="ltx_td ltx_align_left">Original</td>
                        <td class="ltx_td ltx_align_center">41.81</td>
                        <td class="ltx_td ltx_align_center">75.29</td>
                    </tr>
                    <tr class="ltx_tr">
                        <td class="ltx_td ltx_align_left">Prune SW</td>
                        <td class="ltx_td ltx_align_center">19.80</td>
                        <td class="ltx_td ltx_align_center">39.60</td>
                    </tr>
                </tbody>
            </table>
            <figcaption class="ltx_caption ltx_centering">
                <span class="ltx_tag ltx_tag_table">Table 1: </span>
                <span class="ltx_text ltx_font_bold">Super Weight Importance</span>.
                Pruning the super weight significantly impairs quality.
            </figcaption>
        </figure>
        "#;

        let md = convert_fragment_to_markdown(html, false);

        assert!(md.contains("Table 1:"), "should contain caption tag: {md}");
        assert!(
            md.contains("Super Weight Importance"),
            "should contain caption: {md}"
        );
        assert!(
            md.contains("| Model | Arc-c | Arc-e |"),
            "should contain header: {md}"
        );
        assert!(
            md.contains("| Original | 41.81 | 75.29 |"),
            "should contain row: {md}"
        );
        assert!(
            md.contains("| Prune SW | 19.80 | 39.60 |"),
            "should contain row: {md}"
        );
    }
}

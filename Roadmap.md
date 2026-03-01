# arxiv2md Rust Port — Roadmap

> **Purpose of this document:** Provide full context for continuing the Rust port of
> `arxiv2md` in a fresh conversation. Covers what's done, what remains, coding
> conventions, architecture decisions, and the Python reference code layout.

---

## Current State (Completed)

### What exists in `rust/`

```
rust/
├── Cargo.toml                        # Workspace: members = [core, cli]
├── crates/
│   ├── core/                         # arxiv2md-core (library crate)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                # pub mod {config, fetch, html_parser, ingest, markdown, output, query, schemas, sections}
│   │       ├── schemas.rs            # SectionNode, IngestionResult, ArxivQuery, PaperMetadata, ParsedArxivHtml, SectionFilterMode
│   │       ├── config.rs             # Config::from_env() — env vars with defaults
│   │       ├── query.rs              # parse_arxiv_input() — arXiv ID/URL normalization (7 tests)
│   │       ├── sections.rs           # filter_sections() — include/exclude modes (4 tests)
│   │       ├── fetch.rs              # fetch_arxiv_html() — reqwest + retry + cache + ar5iv fallback
│   │       ├── html_parser.rs        # parse_arxiv_html() — scraper CSS selectors for title/authors/abstract/sections (1 test)
│   │       ├── markdown.rs           # convert_fragment_to_markdown() — MathML→LaTeX, tables, figures, citations, inline (3 tests)
│   │       ├── output.rs             # format_paper() — TOC, section tree, summary assembly
│   │       └── ingest.rs             # ingest_paper() — pipeline: fetch → parse → filter → convert → format
│   └── cli/                          # arxiv2md binary
│       ├── Cargo.toml
│       └── src/main.rs               # clap CLI: --remove-refs, --remove-toc, --remove-citations, --format json/summary/content
```

### Dependencies (workspace-level)

| Crate | Version | Purpose |
|---|---|---|
| `scraper` | 0.22 | HTML DOM parsing (on `html5ever`) |
| `tokio` | 1 (full) | Async runtime |
| `reqwest` | 0.12 (rustls-tls) | HTTP client |
| `serde` / `serde_json` | 1 | Serialization |
| `regex` | 1 | Pattern matching |
| `uuid` | 1 (v4, serde) | Query IDs |
| `clap` | 4 (derive) | CLI |
| `dotenvy` | 0.15 | .env loading |
| `thiserror` / `anyhow` | 2 / 1 | Error handling |
| `url` | 2 | URL parsing |
| `shellexpand` | 3 | Tilde expansion in paths |

### Build & test status

- `cargo check` ✅ — compiles cleanly (some unused variable warnings)
- `cargo test` ✅ — **15/15 tests pass**

### Key design decisions already made

1. **`scraper` for DOM parsing** — `lol_html` (streaming) cannot traverse parent/child relationships needed by section extraction; `tl`/`soupy`/`soup` are stale/abandoned.
2. **No regex lookbehind** — Rust's `regex` crate doesn't support look-around. `clean_latex()` in `markdown.rs` uses a procedural char-by-char approach instead.
3. **Workspace layout** — `core` (library) + `cli` (binary) + future `server` crate.

---

## Remaining Work

### Phase 1f: Golden-File Differential Testing

**Goal:** Prove byte-level functional parity between the Python and Rust implementations.

#### Steps

1. **Create test fixtures** in `rust/tests/fixtures/`:
   - Fetch and save ~10-15 real arXiv HTML files covering edge cases:
     - Heavy MathML (e.g. `2301.12345`)
     - Complex nested tables with `<thead>/<tbody>`
     - Figures with `<figcaption>`
     - Inline citations (`#bib.*` links)
     - Author blocks with footnotes, emails, superscripts
     - Papers requiring ar5iv fallback
   - Commit the raw HTML files to the repo.

2. **Generate golden Markdown files** by running the Python version on each fixture:

   ```bash
   python -m arxiv2md <fixture_id> > rust/tests/fixtures/<fixture_id>.golden.md
   ```

3. **Rust golden-file tests** in `rust/crates/core/tests/golden.rs`:

   ```rust
   #[test]
   fn test_golden_2301_12345() {
       let html = include_str!("fixtures/2301.12345.html");
       let parsed = parse_arxiv_html(html);
       // ... run full pipeline on parsed data ...
       let expected = include_str!("fixtures/2301.12345.golden.md");
       assert_eq!(output.content.trim(), expected.trim());
   }
   ```

4. **Cross-process pytest** in `tests/test_differential.py`:

   ```python
   @pytest.mark.parametrize("paper_id", PAPERS)
   def test_rust_matches_python(paper_id, tmp_path):
       py = subprocess.run(["python", "-m", "arxiv2md", paper_id], capture_output=True)
       rs = subprocess.run(["./rust/target/release/arxiv2md", paper_id], capture_output=True)
       assert normalize(py.stdout) == normalize(rs.stdout)
   ```

---

### Phase 2: Web Server (axum)

**Goal:** Port the FastAPI server to `axum` with full API + UI parity.

#### Python server reference layout

```
src/server/
├── main.py              # FastAPI app, rate limiter (slowapi), static files, health/robots/llms.txt
├── server_config.py     # Server-specific config (host, port, max file size)
├── models.py            # Pydantic models: IngestRequest, IngestSuccessResponse, IngestErrorResponse,
│                        #   MarkdownJsonResponse, QueryForm, SectionFilterMode
├── form_types.py        # Type aliases for FastAPI form fields
├── query_processor.py   # Orchestration: parse query → ingest → build response
├── routers_utils.py     # Shared router helpers
├── routers/
│   ├── __init__.py      # Exports: index, ingest, markdown_api, dynamic
│   ├── index.py         # GET / — renders the HTML index page (Jinja2)
│   ├── ingest.py        # POST /api/ingest — JSON API for paper ingestion
│   ├── markdown_api.py  # GET/POST /api/json — simplified Markdown JSON API
│   └── dynamic.py       # GET /{arxiv_id} — dynamic route for paper URLs
└── templates/
    ├── base_arxiv.jinja # Base HTML template (head, nav, footer, scripts)
    ├── arxiv.jinja      # Main content template extending base
    └── components/      # 5 partial templates (result cards, forms, etc.)
```

#### Rust server architecture

Add a new crate: `rust/crates/server/`

```toml
# rust/crates/server/Cargo.toml
[dependencies]
arxiv2md-core = { path = "../core" }
axum = "0.8"
tower = "0.5"
tower-http = { version = "0.6", features = ["fs", "cors"] }
askama = "0.12"           # Compile-time Jinja-like templates
askama_axum = "0.4"       # Askama integration for axum
moka = { version = "0.12", features = ["future"] }  # Async TTL cache
tokio.workspace = true
serde.workspace = true
serde_json.workspace = true
```

#### Module mapping

| Rust module | Python equivalent | Notes |
|---|---|---|
| `server/src/main.rs` | `main.py` | `axum::Router`, static file serving via `tower-http::services::ServeDir`, app state |
| `server/src/config.rs` | `server_config.py` | Host, port, rate limits |
| `server/src/models.rs` | `models.py` | Request/response structs with `serde` (replace Pydantic) |
| `server/src/routes/health.rs` | `main.py::health_check` | `GET /health` → JSON `{"status": "healthy"}` |
| `server/src/routes/ingest.rs` | `routers/ingest.py` | `POST /api/ingest` — JSON body → `ingest_paper()` → `IngestSuccessResponse` |
| `server/src/routes/markdown_api.rs` | `routers/markdown_api.py` | `GET/POST /api/json` — simplified endpoint |
| `server/src/routes/index.rs` | `routers/index.py` | `GET /` — `askama` HTML template rendering |
| `server/src/routes/dynamic.rs` | `routers/dynamic.py` | `GET /{arxiv_id}` — dynamic paper route |
| `server/src/templates/` | `templates/` | `.html` files with askama `{% %}` syntax (very close to Jinja2) |

#### Key concerns

- **Rate limiting**: Use `tower::limit::RateLimitLayer` or `governor` crate (equivalent to `slowapi`)
- **Form parsing**: `axum::extract::Form<T>` for the `QueryForm` equivalent
- **Caching**: `moka` async cache keyed by `(arxiv_id, version, options_hash)` with TTL
- **Static files**: `tower-http::services::ServeDir` mounted at `/static`
- **Templates**: Convert `.jinja` → `.html` files with askama syntax (nearly 1:1, minor syntax diffs: `{{ var }}` → `{{ self.var }}`)

---

### Phase 3: Docker & CI

1. **Multi-stage Dockerfile**:

   ```dockerfile
   FROM rust:1.85-alpine AS builder
   RUN apk add musl-dev
   WORKDIR /app
   COPY rust/ .
   RUN cargo build --release --target x86_64-unknown-linux-musl

   FROM alpine:3.20
   COPY --from=builder /app/target/x86_64-unknown-linux-musl/release/arxiv2md-server /usr/local/bin/
   COPY src/static /app/static
   EXPOSE 8080
   CMD ["arxiv2md-server"]
   ```

   Expected image size: **~15-20 MB** (vs Python's 100+ MB).

2. **GitHub Actions CI** (`.github/workflows/rust.yml`):
   - `cargo check`, `cargo clippy -- -D warnings`, `cargo test`
   - Build release binary
   - Run differential tests (Python vs Rust)
   - Build Docker image

---

## Coding Patterns & Style Guide

### Error handling

- **Library code** (`core`): Use `thiserror` with dedicated error enums per module.

  ```rust
  #[derive(Debug, thiserror::Error)]
  pub enum FetchError {
      #[error("this paper does not have an HTML version")]
      NoHtmlVersion,
      #[error("HTTP {0} from arXiv")]
      HttpStatus(u16),
  }
  ```

- **Binary code** (`cli`, `server`): Use `anyhow::Result` for top-level error propagation.

### Static selectors & regex

Compile CSS selectors and regex patterns **once** using `LazyLock`:

```rust
use std::sync::LazyLock;

static SEL_TITLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1.ltx_title").unwrap());
static MULTI_SPACE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());
```

> ⚠️ **No regex lookbehind/lookahead** — Rust's `regex` crate doesn't support them. Use procedural char iteration for patterns like "match X not preceded by Y".

### DOM traversal

Use `scraper` CSS selectors for querying, manual `.children()` / `.parent()` iteration for structural traversal:

```rust
let document = Html::parse_document(&html);
for el in document.select(&SEL_TITLE) {
    let text = el.text().collect::<Vec<_>>().join(" ");
}
```

Parent/ancestor walking pattern (used in `html_parser.rs`):

```rust
fn has_ancestor_tag(el: ElementRef, tag: &str) -> bool {
    let mut current = el.parent();
    while let Some(node) = current {
        if let Some(elem) = node.value().as_element() {
            if elem.name() == tag { return true; }
        }
        current = node.parent();
    }
    false
}
```

### String building

For Markdown output, use `Vec<String>` block buffers joined with `"\n\n"`:

```rust
let mut blocks: Vec<String> = Vec::new();
blocks.push(format!("## {heading}"));
blocks.push(paragraph_text);
blocks.into_iter().filter(|b| !b.is_empty()).collect::<Vec<_>>().join("\n\n")
```

### Configuration

All config comes from environment variables with sensible defaults via `Config::from_env()`. Pattern:

```rust
fn env_parse<T: FromStr>(key: &str, default: T) -> T {
    env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}
```

### Testing

- **Unit tests** live in `#[cfg(test)] mod tests` at the bottom of each module
- **Integration tests** go in `rust/crates/core/tests/` as separate files
- **Golden-file tests**: Load HTML with `include_str!()`, run pipeline, compare to `.golden.md`
- **Differential tests**: Python pytest harness calling both CLIs via `subprocess`
- All test assertions should include the actual output in the failure message:

  ```rust
  assert!(md.contains("expected"), "should contain expected: {md}");
  ```

### Naming conventions

| Item | Convention | Example |
|---|---|---|
| Modules | `snake_case.rs` | `html_parser.rs` |
| Types | `PascalCase` | `SectionNode`, `ParsedArxivHtml` |
| Functions | `snake_case` | `parse_arxiv_html()`, `convert_fragment_to_markdown()` |
| Constants | `SCREAMING_SNAKE` | `RETRY_STATUS`, `ARXIV_HOST` |
| Static selectors | `SEL_UPPERCASE` | `SEL_TITLE`, `SEL_ABSTRACT` |
| Static regex | `UPPERCASE_RE` | `MULTI_SPACE_RE`, `EQUATION_TABLE_RE` |

### Project-wide principles

1. **Zero `unwrap()` in library code** (except `LazyLock` initializers for infallible selectors/regex)
2. **All public functions documented** with `///` doc comments
3. **No allocations in hot paths** where avoidable — prefer `&str` over `String`, `Cow` where useful
4. **Exhaustive matching** — avoid `_ =>` catch-all in tag dispatch when possible
5. **Feature parity with Python** — if the Python code handles an edge case, the Rust code must too

---

## Python → Rust Cheat Sheet (for porting remaining code)

| Python | Rust |
|---|---|
| `BeautifulSoup(html, "html.parser")` | `Html::parse_document(&html)` |
| `soup.find("div", class_="ltx_abstract")` | `doc.select(&Selector::parse(".ltx_abstract").unwrap())` |
| `tag.get_text(" ", strip=True)` | `el.text().collect::<Vec<_>>().join(" ").trim()` |
| `tag.get("class", [])` | `el.value().attr("class").unwrap_or("")` |
| `tag.decompose()` | N/A — `scraper` DOM is immutable; skip elements during traversal instead |
| `isinstance(child, Tag)` | `ElementRef::wrap(child).is_some()` |
| `isinstance(child, NavigableString)` | `child.value().as_text().is_some()` |
| `tag.find_parent("section")` | manual `.parent()` loop (see `has_ancestor_tag()`) |
| `str(child)` (HTML serialization) | `el_ref.html()` |
| `re.sub(r"(?<!\\)%", "", s)` | Procedural char loop (no lookbehind in Rust regex) |
| `httpx.AsyncClient` | `reqwest::Client` |
| `asyncio.sleep(backoff)` | `tokio::time::sleep(Duration)` |
| `FastAPI(...)` | `axum::Router::new()` |
| `Jinja2Templates` | `askama` compile-time templates |
| `Pydantic BaseModel` | `#[derive(Serialize, Deserialize)] struct` |
| `slowapi.Limiter` | `tower::limit::RateLimitLayer` or `governor` |

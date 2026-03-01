//! CLI entry point for arxiv2md.

use anyhow::Result;
use clap::Parser;

use arxiv2md_core::config::Config;
use arxiv2md_core::ingest::ingest_paper;
use arxiv2md_core::query::parse_arxiv_input;
use arxiv2md_core::schemas::SectionFilterMode;

#[derive(Parser, Debug)]
#[command(
    name = "arxiv2md",
    about = "Convert arXiv papers to clean Markdown. Extremely fast Rust implementation."
)]
struct Cli {
    /// arXiv paper ID or URL (e.g., 2301.12345 or https://arxiv.org/abs/2301.12345)
    paper: String,

    /// Remove the references/bibliography section
    #[arg(long, default_value_t = false)]
    remove_refs: bool,

    /// Remove the table of contents
    #[arg(long, default_value_t = false)]
    remove_toc: bool,

    /// Remove inline citation links
    #[arg(long, default_value_t = false)]
    remove_citations: bool,

    /// Section filter mode: "include" or "exclude"
    #[arg(long, default_value = "exclude")]
    section_mode: String,

    /// Sections to include/exclude (comma-separated)
    #[arg(long, default_value = "")]
    sections: String,

    /// Output format: "content" (default), "json", or "summary"
    #[arg(long, default_value = "content")]
    format: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = Config::from_env();
    let query = parse_arxiv_input(&cli.paper, &config)?;

    let section_filter_mode = match cli.section_mode.as_str() {
        "include" => SectionFilterMode::Include,
        _ => SectionFilterMode::Exclude,
    };

    let sections: Vec<String> = cli
        .sections
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let (result, _metadata) = ingest_paper(
        &query.arxiv_id,
        query.version.as_deref(),
        &query.html_url,
        Some(&query.ar5iv_url),
        cli.remove_refs,
        cli.remove_toc,
        cli.remove_citations,
        section_filter_mode,
        &sections,
        &config,
    )
    .await?;

    match cli.format.as_str() {
        "json" => {
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        "summary" => {
            println!("{}", result.summary);
            println!();
            println!("{}", result.sections_tree);
        }
        _ => {
            println!("{}", result.content);
        }
    }

    Ok(())
}

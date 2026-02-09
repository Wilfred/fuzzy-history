mod history;
mod ui;

use anyhow::Result;
use clap::Parser;

/// Fuzzy search your Chrome browser history, ranked by frecency.
///
/// Frecency combines visit frequency with recency — pages you visit often and
/// recently appear first, similar to Firefox's Awesome Bar. Type a query to
/// filter by substring match on both the page title and URL.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Path to Chrome's History SQLite database.
    /// Overrides automatic detection.
    #[arg(long)]
    history_path: Option<String>,

    /// Chrome profile name (default: "Default").
    /// Ignored if --history-path is set.
    #[arg(long)]
    profile: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let history_path = history::resolve_history_path(
        cli.history_path.as_deref(),
        cli.profile.as_deref(),
    )?;

    let mut entries = history::load_chrome_history(&history_path)?;

    if entries.is_empty() {
        eprintln!("No history entries found.");
        return Ok(());
    }

    // Pre-sort by frecency so the default (empty query) view is ranked.
    entries.sort_by(|a, b| {
        b.frecency
            .partial_cmp(&a.frecency)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    match ui::run_selector(&entries)? {
        ui::Selection::Url(url) => {
            println!("Opening: {}", url);
            open::that(&url)?;
        }
        ui::Selection::Cancelled => {}
    }

    Ok(())
}

use anyhow::{Context, Result};
use std::path::PathBuf;

/// A single history entry from Chrome, enriched with a frecency score.
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub frecency: f64,
    pub last_visit_time: i64, // Unix timestamp
}

/// Seconds between 1601-01-01 (Chrome/Windows epoch) and 1970-01-01 (Unix epoch).
const CHROME_EPOCH_OFFSET: i64 = 11_644_473_600;

/// Decay constant for recency weighting.
/// Chosen so that a page visited 30 days ago retains ~40% of its recency weight:
///   exp(-0.031 * 30) ≈ 0.40
const RECENCY_DECAY: f64 = 0.031;

fn chrome_time_to_unix_secs(chrome_time: i64) -> i64 {
    (chrome_time / 1_000_000) - CHROME_EPOCH_OFFSET
}

/// Return the platform-specific path to Chrome's default profile History DB.
fn default_history_path() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        dirs::config_dir().map(|p| p.join("google-chrome/Default/History"))
    }
    #[cfg(target_os = "macos")]
    {
        dirs::data_dir().map(|p| p.join("Google/Chrome/Default/History"))
    }
    #[cfg(target_os = "windows")]
    {
        dirs::data_local_dir().map(|p| p.join(r"Google\Chrome\User Data\Default\History"))
    }
}

/// Build the history path, optionally overridden by a user-supplied path or profile name.
pub fn resolve_history_path(
    custom_path: Option<&str>,
    profile: Option<&str>,
) -> Result<PathBuf> {
    if let Some(path) = custom_path {
        return Ok(PathBuf::from(path));
    }

    if let Some(profile_name) = profile {
        // Replace "Default" with the specified profile in the default path.
        let base = default_history_path()
            .context("Could not determine Chrome config directory")?;
        let parent = base
            .parent()
            .and_then(|p| p.parent())
            .context("Unexpected Chrome history path structure")?;
        return Ok(parent.join(profile_name).join("History"));
    }

    default_history_path().context("Could not determine Chrome history path")
}

/// Load history entries from Chrome's SQLite database.
///
/// The database is copied to a temp file first to avoid locking issues when
/// Chrome is running.
///
/// Frecency is computed per entry as:
///   frecency = ln(1 + visit_count) * exp(-decay * days_since_last_visit) * typed_boost
///
/// This mirrors the spirit of Firefox's frecency: pages that are both frequently
/// and recently visited score highest, with a bonus for URLs the user has typed
/// directly into the address bar.
pub fn load_chrome_history(history_path: &PathBuf) -> Result<Vec<HistoryEntry>> {
    if !history_path.exists() {
        anyhow::bail!(
            "Chrome history not found at: {}\n\
             Is Chrome installed? You can specify a custom path with --history-path.",
            history_path.display()
        );
    }

    // Copy to a temp file so we don't fight Chrome's WAL lock.
    let temp_dir = tempfile::tempdir()?;
    let temp_path = temp_dir.path().join("History");
    std::fs::copy(history_path, &temp_path).with_context(|| {
        format!(
            "Failed to copy Chrome history database from {}",
            history_path.display()
        )
    })?;

    let conn = rusqlite::Connection::open_with_flags(
        &temp_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;

    let now_unix = chrono::Utc::now().timestamp();

    let mut stmt = conn.prepare(
        "SELECT url, title, visit_count, typed_count, last_visit_time \
         FROM urls \
         WHERE hidden = 0",
    )?;

    let entries: Vec<HistoryEntry> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?
        .filter_map(|r| r.ok())
        .map(|(url, title, visit_count, typed_count, last_visit_time)| {
            let last_visit_unix = chrome_time_to_unix_secs(last_visit_time);
            let days_since = ((now_unix - last_visit_unix) as f64 / 86400.0).max(0.0);

            let frequency = (1.0 + visit_count as f64).ln();
            let recency = (-RECENCY_DECAY * days_since).exp();
            let typed_boost = if typed_count > 0 { 1.5 } else { 1.0 };
            let frecency = frequency * recency * typed_boost;

            HistoryEntry {
                url,
                title,
                frecency,
                last_visit_time: last_visit_unix,
            }
        })
        .collect();

    Ok(entries)
}

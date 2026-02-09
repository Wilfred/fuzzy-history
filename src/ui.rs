use crate::history::HistoryEntry;
use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    style::{self, Stylize},
    terminal::{self, ClearType},
};
use std::io::{self, Write};

/// Result of the interactive selector: either a URL was chosen, or the user cancelled.
pub enum Selection {
    Url(String),
    Cancelled,
}

/// Run an interactive terminal UI that lets the user type a query to filter
/// Chrome history entries, navigate with arrow keys, and press Enter to select.
///
/// Entries are ranked by a combined score of substring match quality and frecency.
pub fn run_selector(entries: &[HistoryEntry]) -> Result<Selection> {
    let mut query = String::new();
    let mut selected: usize = 0;
    let mut scroll_offset: usize = 0;

    terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;

    let result = run_event_loop(
        &mut stdout,
        entries,
        &mut query,
        &mut selected,
        &mut scroll_offset,
    );

    // Always clean up terminal state, even on error.
    execute!(stdout, terminal::LeaveAlternateScreen, cursor::Show)?;
    terminal::disable_raw_mode()?;

    result
}

fn run_event_loop(
    stdout: &mut io::Stdout,
    entries: &[HistoryEntry],
    query: &mut String,
    selected: &mut usize,
    scroll_offset: &mut usize,
) -> Result<Selection> {
    loop {
        let filtered = filter_and_rank(entries, query);

        // Clamp selection.
        if filtered.is_empty() {
            *selected = 0;
        } else if *selected >= filtered.len() {
            *selected = filtered.len() - 1;
        }

        draw(stdout, &filtered, query, *selected, scroll_offset)?;

        if let Event::Key(KeyEvent {
            code, modifiers, ..
        }) = event::read()?
        {
            match code {
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(Selection::Cancelled);
                }
                KeyCode::Esc => {
                    return Ok(Selection::Cancelled);
                }
                KeyCode::Enter => {
                    if !filtered.is_empty() {
                        return Ok(Selection::Url(filtered[*selected].url.clone()));
                    }
                }
                KeyCode::Char(c) => {
                    query.push(c);
                    *selected = 0;
                    *scroll_offset = 0;
                }
                KeyCode::Backspace => {
                    query.pop();
                    *selected = 0;
                    *scroll_offset = 0;
                }
                KeyCode::Up => {
                    *selected = selected.saturating_sub(1);
                }
                KeyCode::Down => {
                    if !filtered.is_empty() {
                        *selected = (*selected + 1).min(filtered.len() - 1);
                    }
                }
                _ => {}
            }
        }
    }
}

fn draw(
    stdout: &mut io::Stdout,
    filtered: &[&HistoryEntry],
    query: &str,
    selected: usize,
    scroll_offset: &mut usize,
) -> Result<()> {
    let (_cols, rows) = terminal::size()?;
    let cols = _cols as usize;
    let rows = rows as usize;

    // Each result occupies 2 lines (title + URL). Reserve 2 lines for the
    // query prompt and the status bar.
    let max_visible = rows.saturating_sub(2) / 2;

    // Adjust scroll so the selected item is always visible.
    if selected < *scroll_offset {
        *scroll_offset = selected;
    }
    if selected >= *scroll_offset + max_visible {
        *scroll_offset = selected - max_visible + 1;
    }

    execute!(
        stdout,
        cursor::MoveTo(0, 0),
        terminal::Clear(ClearType::All)
    )?;

    // ── Query prompt ──
    execute!(stdout, style::Print(format!("> {}", query)))?;
    execute!(stdout, cursor::MoveToNextLine(1))?;

    // ── Status bar ──
    let status = format!("  {}/{}", filtered.len(), filtered.len());
    execute!(
        stdout,
        style::PrintStyledContent(status.dark_grey()),
        cursor::MoveToNextLine(1),
    )?;

    // ── Results ──
    for (i, entry) in filtered
        .iter()
        .skip(*scroll_offset)
        .take(max_visible)
        .enumerate()
    {
        let is_selected = *scroll_offset + i == selected;
        let marker = if is_selected { "▸ " } else { "  " };

        let title = if entry.title.is_empty() {
            "(no title)"
        } else {
            &entry.title
        };

        let title_max = cols.saturating_sub(3);
        let display_title = truncate(title, title_max);

        let url_max = cols.saturating_sub(4);
        let display_url = truncate(&entry.url, url_max);

        if is_selected {
            execute!(
                stdout,
                style::PrintStyledContent(format!("{}{}", marker, display_title).white().bold()),
            )?;
        } else {
            execute!(
                stdout,
                style::PrintStyledContent(format!("{}{}", marker, display_title).white()),
            )?;
        }
        execute!(stdout, cursor::MoveToNextLine(1))?;

        if is_selected {
            execute!(
                stdout,
                style::PrintStyledContent(format!("    {}", display_url).cyan()),
            )?;
        } else {
            execute!(
                stdout,
                style::PrintStyledContent(format!("    {}", display_url).dark_grey()),
            )?;
        }
        execute!(stdout, cursor::MoveToNextLine(1))?;
    }

    // Put the cursor at the end of the query so the user sees a blinking cursor.
    let cursor_col = 2 + query.len();
    execute!(
        stdout,
        cursor::MoveTo(cursor_col as u16, 0),
        cursor::Show
    )?;
    stdout.flush()?;

    Ok(())
}

/// Filter entries by the query (all whitespace-separated terms must match in
/// either the title or URL, case-insensitively) and rank by combined match
/// quality × frecency.
fn filter_and_rank<'a>(entries: &'a [HistoryEntry], query: &str) -> Vec<&'a HistoryEntry> {
    if query.trim().is_empty() {
        // No query: return all entries sorted by frecency alone.
        let mut all: Vec<&HistoryEntry> = entries.iter().collect();
        all.sort_by(|a, b| b.frecency.partial_cmp(&a.frecency).unwrap_or(std::cmp::Ordering::Equal));
        return all;
    }

    let query_lower = query.to_lowercase();
    let terms: Vec<&str> = query_lower.split_whitespace().collect();
    if terms.is_empty() {
        let mut all: Vec<&HistoryEntry> = entries.iter().collect();
        all.sort_by(|a, b| b.frecency.partial_cmp(&a.frecency).unwrap_or(std::cmp::Ordering::Equal));
        return all;
    }

    let mut scored: Vec<(&HistoryEntry, f64)> = entries
        .iter()
        .filter_map(|entry| {
            let match_score = match_score(&entry.title, &entry.url, &terms);
            if match_score > 0.0 {
                // Final score is the product of match quality and frecency.
                // Add a small epsilon to frecency so that entries with zero
                // frecency still get ordered by match quality.
                Some((entry, match_score * (entry.frecency + 1e-9)))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().map(|(e, _)| e).collect()
}

/// Score how well a (title, url) pair matches a set of query terms.
///
/// Returns 0.0 if any term fails to match either field.
/// Otherwise returns a positive score with bonuses for:
///   - Title matches (weighted 2×)
///   - Prefix/word-boundary matches
fn match_score(title: &str, url: &str, terms: &[&str]) -> f64 {
    let title_lower = title.to_lowercase();
    let url_lower = url.to_lowercase();
    let mut total = 0.0;

    for term in terms {
        let mut term_score = 0.0;

        // Title match (worth more).
        if let Some(pos) = title_lower.find(term) {
            term_score += 2.0;
            if pos == 0 {
                term_score += 1.0; // prefix bonus
            }
        }

        // URL match.
        if let Some(pos) = url_lower.find(term) {
            term_score += 1.0;
            // Bonus if the match is at a path/domain boundary.
            if pos == 0
                || matches!(
                    url_lower.as_bytes().get(pos - 1),
                    Some(b'/' | b'.' | b'-' | b'_' | b'=' | b'?')
                )
            {
                term_score += 0.5;
            }
        }

        if term_score == 0.0 {
            return 0.0; // ALL terms must match somewhere.
        }
        total += term_score;
    }

    total / terms.len() as f64
}

fn truncate(s: &str, max_len: usize) -> &str {
    if s.len() <= max_len {
        return s;
    }
    // Find a valid char boundary.
    let mut end = max_len;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

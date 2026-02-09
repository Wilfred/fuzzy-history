# fuzzy-history

A terminal tool for searching your Google Chrome browser history with fuzzy
matching, ranked by **frecency** (frequency + recency) -- similar to Firefox's
Awesome Bar.

Type a few characters and instantly find that page you visited last week but
can't quite remember the URL for. Results are ranked so pages you visit often
and recently appear first.

## Features

- **Frecency ranking** -- pages you visit often and recently appear first,
  using an exponential-decay model inspired by Firefox's Places frecency
  algorithm.
- **Fuzzy substring search** -- type multiple terms and results are filtered to
  entries whose title or URL contains every term (case-insensitive). Matches in
  the title are weighted more heavily, and word-boundary matches in URLs get a
  bonus.
- **Interactive TUI** -- navigate results with arrow keys, press Enter to open
  the selected URL in your default browser, Esc or Ctrl-C to cancel.
- **Cross-platform** -- automatically locates Chrome's History database on
  Linux, macOS, and Windows.
- **Safe read-only access** -- copies the database to a temp file before
  reading, so Chrome's write-ahead log is never disturbed.

## Requirements

- [Rust](https://www.rust-lang.org/tools/install) (1.56+ for edition 2021)
- Google Chrome installed with browsing history

## Install

```
cargo install --path .
```

## Usage

```
fuzzy-history [OPTIONS]
```

### Options

| Flag | Description |
|------|-------------|
| `--history-path <PATH>` | Path to Chrome's History SQLite file (overrides auto-detection) |
| `--profile <NAME>` | Chrome profile name (default: `Default`) |
| `-h, --help` | Print help |
| `-V, --version` | Print version |

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| Type any text | Filter results by substring match |
| `↑` / `↓` | Move selection |
| `Enter` | Open selected URL in default browser |
| `Esc` / `Ctrl-C` | Quit without opening |

## How it works

### Chrome history access

Chrome stores browsing history in a SQLite database. Because Chrome holds a
write-ahead log (WAL) lock on this file while running, fuzzy-history copies the
database to a temporary file before querying it. This means you can search your
history while Chrome is open, and the database is never modified.

The tool auto-detects the History file location per platform:

| OS | Default path |
|----|-------------|
| Linux | `~/.config/google-chrome/Default/History` |
| macOS | `~/Library/Application Support/Google/Chrome/Default/History` |
| Windows | `%LOCALAPPDATA%\Google\Chrome\User Data\Default\History` |

Use `--profile <NAME>` to select a different Chrome profile, or
`--history-path` to point at any compatible SQLite database.

### Frecency scoring

Each history entry is scored as:

```
frecency = ln(1 + visit_count) × exp(-0.031 × days_since_last_visit) × typed_boost
```

- **Frequency** -- logarithmic scaling of visit count (diminishing returns for
  very high counts).
- **Recency** -- exponential decay. A page visited 30 days ago retains ~40% of
  its recency weight; 90 days ago ~6%.
- **Typed boost** -- 1.5× multiplier for URLs the user has typed directly into
  Chrome's address bar.

### Search ranking

When you type a query, results are ranked by `match_quality × frecency`:

- All whitespace-separated terms must match in either the title or URL
- Title matches are weighted 2× compared to URL matches
- Prefix matches get a bonus
- URL matches at path/domain boundaries (after `/`, `.`, `-`, `_`, `=`, `?`)
  get a bonus

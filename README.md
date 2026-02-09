# fuzzy-history

A Rust CLI that searches your Google Chrome browser history with fuzzy
substring matching, ranked by **frecency** (frequency + recency) — similar to
Firefox's Awesome Bar.

## Features

- **Frecency ranking** — pages you visit often and recently appear first,
  using an exponential-decay model inspired by Firefox's Places frecency
  algorithm.
- **Fuzzy substring search** — type multiple terms and results are filtered to
  entries whose title or URL contains every term (case-insensitive). Matches in
  the title are weighted more heavily, and word-boundary matches in URLs get a
  bonus.
- **Interactive TUI** — navigate results with arrow keys, press Enter to open
  the selected URL in your default browser, Esc or Ctrl-C to cancel.
- **Cross-platform** — automatically locates Chrome's History database on
  Linux, macOS, and Windows.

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

## How frecency works

Each history entry is scored as:

```
frecency = ln(1 + visit_count) × exp(-0.031 × days_since_last_visit) × typed_boost
```

- **Frequency**: logarithmic scaling of visit count (diminishing returns for
  very high counts).
- **Recency**: exponential decay — a page visited 30 days ago retains ~40% of
  its recency weight; 90 days → ~6%.
- **Typed boost**: 1.5× multiplier for URLs the user has typed directly into
  Chrome's address bar.

When you type a query, results are ranked by `match_quality × frecency`, so
frequently/recently visited pages that match well appear first.

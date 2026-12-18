# `agyr` — Repo-Scoped Resume for Antigravity CLI (`agy`)

By default, `/resume` inside Google Antigravity CLI (`agy`) lists **all** conversations across every workspace in a single flat list.

**`agyr`** is a fast, zero-runtime-dependency Rust CLI (plus optional Antigravity plugin) that lets you browse, search, and resume **only the conversations belonging to your current repository/directory**.

![agyr demo](assets/demo.gif)

## Features

- **Repo/directory scoped by default**: Only shows sessions for your current directory (and its subdirectories). When run in `$HOME`, defaults to exact match so it doesn't pull in every repo under `~/`.
- **Single static binary (bundled SQLite)**: No Python, no `libsqlite3` dependency, works on **Linux, macOS, and Windows**.
- **Works with or without `fzf`**: Uses `fzf` with a rich preview pane if installed, and automatically falls back to a **built-in cross-platform interactive TUI picker** (`--tui` to force it).
- **Read-only & safe**: Opens `conversation_summaries.db` in strict read-only mode, excludes hidden subagents (`parent_conversation_id != ''`) and archived sessions, and decodes Unicode / spaces / Windows `file:///C:/...` URIs cleanly.
- **Includes Antigravity Plugin (`/repo-resume`)**: Optional skill to list current-repo sessions and `/resume <id>` commands directly inside `agy`.

## Installation

### 1. From GitHub Releases (recommended for end users)

**Linux / macOS:**
```bash
curl -fsSL https://raw.githubusercontent.com/ThaiG2Pro/agyr/main/install.sh | bash
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/ThaiG2Pro/agyr/main/install.ps1 | iex
```

### 2. Via Cargo (from source)
```bash
cargo install --git https://github.com/ThaiG2Pro/agyr.git
```

### 3. Local clone
```bash
git clone https://github.com/ThaiG2Pro/agyr.git
cd agyr
./install.sh        # Linux / macOS
# or .\install.ps1  # Windows
```

### 4. Optional: Install the Antigravity Plugin (`/repo-resume` inside `agy`)
```bash
agy plugin install /path/to/agyr
```

## Usage

```bash
agyr                  # Interactive picker scoped to current directory (+ subdirs)
agyr -g               # Scope to the enclosing Git repository root
agyr --exact          # Match exact directory only (exclude subdirs)
agyr -a               # Show conversations across all workspaces
agyr -l               # Print matching conversations without opening picker
agyr --json           # Print matching conversations as JSON
agyr --tui            # Force built-in TUI picker even if fzf is installed
agyr -- --mode plan   # Pass extra flags through to `agy` when resuming
```

### Environment Variables

- `AGY_DB_PATH`: Override full path to `conversation_summaries.db`.
- `ANTIGRAVITY_CLI_DIR`: Override Antigravity CLI data directory (defaults to `~/.gemini/antigravity-cli`).

## Publishing a New Release

1. Push to GitHub and tag a release:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
2. GitHub Actions (`.github/workflows/release.yml`) automatically runs tests and publishes prebuilt binaries for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`).

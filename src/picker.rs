use crate::db::Conversation;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Attribute, Color, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{self, ClearType},
};
use std::io::{self, Write};
use std::process::{Command, Stdio};

pub fn has_fzf() -> bool {
    Command::new("fzf")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn pick_with_fzf(
    conversations: &[Conversation],
    scope_label: &str,
    target_dir: &str,
    show_all: bool,
) -> Result<Option<String>, String> {
    let mut input = String::new();
    for c in conversations {
        let ws_part = if show_all || c.workspace_abs != target_dir {
            format!("  [{}]", c.workspace)
        } else {
            String::new()
        };
        let display = format!(
            "{:>10} | {:>4} st | {} | {}{}",
            c.rel_time, c.steps, c.short_id, c.title, ws_part
        );
        let sanitize = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        input.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            sanitize(&c.id),
            sanitize(&display),
            sanitize(&c.workspace),
            sanitize(&c.full_time),
            c.steps,
            sanitize(&c.title),
            sanitize(&c.preview),
        ));
    }

    let preview_cmd = if cfg!(windows) {
        "echo ID: {1} & echo Workspace: {3} & echo Updated: {4} & echo Steps: {5} & echo. & echo Title: {6} & echo. & echo Preview: {7}"
    } else {
        "printf 'ID:        %s\\nWorkspace: %s\\nUpdated:   %s\\nSteps:     %s\\n\\nTitle:\\n%s\\n\\nPreview:\\n%s\\n' {1} {3} {4} {5} {6} {7}"
    };

    let header = format!(
        "Scope: {} ({} sessions) | Enter: resume | Esc: cancel",
        scope_label,
        conversations.len()
    );

    let mut child = Command::new("fzf")
        .args([
            "--delimiter=\t",
            "--with-nth=2",
            "--no-sort",
            "--layout=reverse",
            "--height=85%",
            "--border",
            &format!("--header={header}"),
            "--prompt=Resume > ",
            &format!("--preview={preview_cmd}"),
            "--preview-window=down:40%:wrap",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to launch fzf: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for fzf: {e}"))?;

    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let selected = stdout.trim();
    if selected.is_empty() {
        return Ok(None);
    }
    let id = selected.split('\t').next().unwrap_or("").to_string();
    if id.is_empty() {
        Ok(None)
    } else {
        Ok(Some(id))
    }
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stderr = io::stderr();
        execute!(stderr, terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stderr = io::stderr();
        let _ = execute!(stderr, cursor::Show, terminal::LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars <= 1 {
        "…".to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

fn filter_indices(conversations: &[Conversation], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..conversations.len()).collect();
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    conversations
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let haystack = format!(
                "{} {} {} {}",
                c.title.to_lowercase(),
                c.preview.to_lowercase(),
                c.id.to_lowercase(),
                c.workspace.to_lowercase()
            );
            terms.iter().all(|t| haystack.contains(t))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Zero-dependency cross-platform interactive TUI picker (fallback when fzf is unavailable or --tui is used).
pub fn pick_with_builtin_tui(
    conversations: &[Conversation],
    scope_label: &str,
    target_dir: &str,
    show_all: bool,
) -> Result<Option<String>, String> {
    let _guard = TerminalGuard::enter().map_err(|e| format!("Failed to initialize TUI: {e}"))?;
    let mut stderr = io::stderr();

    let mut query = String::new();
    let mut selected: usize = 0;
    let mut scroll: usize = 0;

    loop {
        let filtered = filter_indices(conversations, &query);
        if filtered.is_empty() {
            selected = 0;
            scroll = 0;
        } else if selected >= filtered.len() {
            selected = filtered.len() - 1;
        }

        let (cols, rows) = terminal::size().unwrap_or((80, 24));
        let cols = cols as usize;
        let rows = rows as usize;

        // Layout:
        // Row 0: Header
        // Row 1: Search prompt
        // Row 2: Separator
        // Rows 3..(rows - preview_height): List
        // Bottom preview_height rows: Preview box
        let preview_height: usize = if rows >= 14 { 6 } else { 0 };
        let list_top: usize = 3;
        let list_height = rows.saturating_sub(list_top + preview_height).max(1);

        if selected < scroll {
            scroll = selected;
        } else if selected >= scroll + list_height {
            scroll = selected + 1 - list_height;
        }

        queue!(
            stderr,
            cursor::MoveTo(0, 0),
            terminal::Clear(ClearType::All)
        )
        .map_err(|e| e.to_string())?;

        // Header
        let header = format!(
            " agyr | Scope: {} ({}/{}) | ↑↓: move | Enter: resume | Esc: quit",
            scope_label,
            filtered.len(),
            conversations.len()
        );
        queue!(
            stderr,
            cursor::MoveTo(0, 0),
            SetForegroundColor(Color::Cyan),
            SetAttribute(Attribute::Bold),
            Print(truncate_str(&header, cols)),
            SetAttribute(Attribute::Reset),
            ResetColor
        )
        .map_err(|e| e.to_string())?;

        // Prompt
        let prompt_line = format!(" Search > {query}_");
        queue!(
            stderr,
            cursor::MoveTo(0, 1),
            SetForegroundColor(Color::Yellow),
            Print(truncate_str(&prompt_line, cols)),
            ResetColor
        )
        .map_err(|e| e.to_string())?;

        // Divider
        queue!(
            stderr,
            cursor::MoveTo(0, 2),
            SetForegroundColor(Color::DarkGrey),
            Print("─".repeat(cols)),
            ResetColor
        )
        .map_err(|e| e.to_string())?;

        // List items
        if filtered.is_empty() {
            queue!(
                stderr,
                cursor::MoveTo(0, list_top as u16),
                SetForegroundColor(Color::DarkGrey),
                Print("  (no matching conversations)"),
                ResetColor
            )
            .map_err(|e| e.to_string())?;
        } else {
            for (row_offset, &conv_idx) in filtered
                .iter()
                .skip(scroll)
                .take(list_height)
                .enumerate()
            {
                let c = &conversations[conv_idx];
                let is_sel = scroll + row_offset == selected;
                let ws_part = if show_all || c.workspace_abs != target_dir {
                    format!("  [{}]", c.workspace)
                } else {
                    String::new()
                };
                let prefix = if is_sel { "> " } else { "  " };
                let line = format!(
                    "{}{:>10} | {:>4} st | {} | {}{}",
                    prefix, c.rel_time, c.steps, c.short_id, c.title, ws_part
                );
                let y = (list_top + row_offset) as u16;
                if is_sel {
                    queue!(
                        stderr,
                        cursor::MoveTo(0, y),
                        SetBackgroundColor(Color::DarkBlue),
                        SetForegroundColor(Color::White),
                        SetAttribute(Attribute::Bold),
                        Print(format!("{:<width$}", truncate_str(&line, cols), width = cols)),
                        SetAttribute(Attribute::Reset),
                        ResetColor
                    )
                    .map_err(|e| e.to_string())?;
                } else {
                    queue!(
                        stderr,
                        cursor::MoveTo(0, y),
                        Print(truncate_str(&line, cols))
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        // Preview pane
        if preview_height > 0 {
            let py = (rows - preview_height) as u16;
            queue!(
                stderr,
                cursor::MoveTo(0, py),
                SetForegroundColor(Color::DarkGrey),
                Print("─".repeat(cols)),
                ResetColor
            )
            .map_err(|e| e.to_string())?;

            if let Some(&conv_idx) = filtered.get(selected) {
                let c = &conversations[conv_idx];
                let p_lines = [
                    format!(" ID: {}  |  Updated: {}  |  Steps: {}", c.id, c.full_time, c.steps),
                    format!(" Workspace: {}", c.workspace),
                    format!(" Title:     {}", c.title),
                    format!(" Preview:   {}", c.preview),
                ];
                for (i, line) in p_lines.iter().enumerate() {
                    if i + 1 >= preview_height {
                        break;
                    }
                    queue!(
                        stderr,
                        cursor::MoveTo(0, py + 1 + i as u16),
                        SetForegroundColor(if i < 2 { Color::DarkGrey } else { Color::White }),
                        Print(truncate_str(line, cols)),
                        ResetColor
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        stderr.flush().map_err(|e| e.to_string())?;

        // Input handling
        let ev = event::read().map_err(|e| format!("Failed reading terminal event: {e}"))?;
        if let Event::Key(key) = ev {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match (key.code, key.modifiers) {
                (KeyCode::Esc, _) => {
                    if !query.is_empty() {
                        query.clear();
                        selected = 0;
                        scroll = 0;
                    } else {
                        return Ok(None);
                    }
                }
                (KeyCode::Char('c'), KeyModifiers::CONTROL) => return Ok(None),
                (KeyCode::Enter, _) => {
                    if let Some(&conv_idx) = filtered.get(selected) {
                        return Ok(Some(conversations[conv_idx].id.clone()));
                    }
                }
                (KeyCode::Up, _) | (KeyCode::Char('p'), KeyModifiers::CONTROL) => {
                    selected = selected.saturating_sub(1);
                }
                (KeyCode::Down, _) | (KeyCode::Char('n'), KeyModifiers::CONTROL) => {
                    if !filtered.is_empty() && selected + 1 < filtered.len() {
                        selected += 1;
                    }
                }
                (KeyCode::PageUp, _) => {
                    selected = selected.saturating_sub(list_height);
                }
                (KeyCode::PageDown, _) => {
                    if !filtered.is_empty() {
                        selected = (selected + list_height).min(filtered.len() - 1);
                    }
                }
                (KeyCode::Home, _) => {
                    selected = 0;
                }
                (KeyCode::End, _) => {
                    if !filtered.is_empty() {
                        selected = filtered.len() - 1;
                    }
                }
                (KeyCode::Backspace, _) => {
                    query.pop();
                    selected = 0;
                    scroll = 0;
                }
                (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
                    query.clear();
                    selected = 0;
                    scroll = 0;
                }
                (KeyCode::Char(ch), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
                    query.push(ch);
                    selected = 0;
                    scroll = 0;
                }
                _ => {}
            }
        }
    }
}

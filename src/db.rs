use chrono::{DateTime, Local, Utc};
use percent_encoding::percent_decode_str;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct Conversation {
    pub id: String,
    pub short_id: String,
    pub title: String,
    pub preview: String,
    pub steps: i64,
    pub rel_time: String,
    pub full_time: String,
    pub workspace: String,
    pub workspace_abs: String,
}

/// Resolve the Antigravity CLI SQLite summary database path.
/// Priority: AGY_DB_PATH > ANTIGRAVITY_CLI_DIR/conversation_summaries.db > ~/.gemini/antigravity-cli/conversation_summaries.db
pub fn resolve_db_path() -> Result<PathBuf, String> {
    if let Ok(explicit) = env::var("AGY_DB_PATH") {
        if !explicit.trim().is_empty() {
            return Ok(PathBuf::from(explicit));
        }
    }
    if let Ok(cli_dir) = env::var("ANTIGRAVITY_CLI_DIR") {
        if !cli_dir.trim().is_empty() {
            return Ok(PathBuf::from(cli_dir).join("conversation_summaries.db"));
        }
    }
    let home = dirs::home_dir().ok_or_else(|| "Could not determine home directory".to_string())?;
    Ok(home
        .join(".gemini")
        .join("antigravity-cli")
        .join("conversation_summaries.db"))
}

/// Decode a single file:// URI (or raw path) into a normalized platform path string.
pub fn decode_uri_to_path(uri: &str, windows_mode: bool) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return None;
    }

    let raw_path = if let Some(rest) = trimmed.strip_prefix("file://") {
        // file:///path/to/dir (local) vs file://server/share/dir (UNC)
        if let Some(after_slash) = rest.strip_prefix('/') {
            let decoded = percent_decode_str(after_slash).decode_utf8_lossy().into_owned();
            // Windows drive URI: file:///C:/Users/... -> C:/Users/...
            if is_windows_drive_path(&decoded) {
                if windows_mode {
                    decoded.replace('/', "\\")
                } else {
                    decoded
                }
            } else {
                format!("/{decoded}")
            }
        } else {
            // UNC or host-prefixed URI: file://server/share/path
            let decoded = percent_decode_str(rest).decode_utf8_lossy().into_owned();
            if windows_mode {
                format!("\\\\{}", decoded.replace('/', "\\"))
            } else {
                format!("//{decoded}")
            }
        }
    } else {
        trimmed.to_string()
    };

    if raw_path.is_empty() {
        return None;
    }

    // Canonicalize if it exists on the local filesystem so symlinks match
    let path = Path::new(&raw_path);
    if let Ok(canon) = std::fs::canonicalize(path) {
        return Some(strip_windows_verbatim(canon.to_string_lossy().as_ref()));
    }

    Some(normalize_lexical(&raw_path, windows_mode))
}

fn is_windows_drive_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn strip_windows_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

fn normalize_lexical(path: &str, windows_mode: bool) -> String {
    if windows_mode {
        let s = path.replace('/', "\\");
        let trimmed = s.trim_end_matches('\\');
        if trimmed.len() == 2 && is_windows_drive_path(trimmed) {
            format!("{trimmed}\\")
        } else if trimmed.is_empty() {
            s
        } else {
            trimmed.to_string()
        }
    } else {
        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() {
            "/".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

pub fn decode_workspace_uris(raw: &str) -> Vec<String> {
    let windows_mode = cfg!(windows);
    let Ok(uris) = serde_json::from_str::<Vec<String>>(raw) else {
        return Vec::new();
    };
    uris.into_iter()
        .filter_map(|u| decode_uri_to_path(&u, windows_mode))
        .collect()
}

pub fn matches_scope(
    paths: &[String],
    target_dir: &str,
    exact: bool,
    case_insensitive: bool,
) -> bool {
    let norm = |s: &str| -> String {
        let cleaned = s.replace('\\', "/");
        let trimmed = if cleaned.len() > 1 {
            cleaned.trim_end_matches('/')
        } else {
            cleaned.as_str()
        };
        if case_insensitive {
            trimmed.to_lowercase()
        } else {
            trimmed.to_string()
        }
    };

    let target = norm(target_dir);
    let prefix = if target == "/" {
        "/".to_string()
    } else {
        format!("{target}/")
    };

    for p in paths {
        let candidate = norm(p);
        if candidate == target {
            return true;
        }
        if !exact && candidate.starts_with(&prefix) {
            return true;
        }
    }
    false
}

pub fn format_time(iso_str: &str) -> (String, String) {
    let trimmed = iso_str.trim();
    if trimmed.is_empty() {
        return ("unknown".to_string(), String::new());
    }

    // Normalize Go-style space separator "2026-12-18 08:16:49.230465837+00:00" to RFC3339
    let rfc3339 = if trimmed.len() > 10 && trimmed.as_bytes()[10] == b' ' {
        let mut s = trimmed.to_string();
        s.replace_range(10..11, "T");
        s
    } else {
        trimmed.to_string()
    };

    if let Ok(dt) = DateTime::parse_from_rfc3339(&rfc3339) {
        let utc_dt = dt.with_timezone(&Utc);
        let local_dt = dt.with_timezone(&Local);
        let now = Utc::now();
        let secs = (now - utc_dt).num_seconds().max(0);
        let rel = if secs < 60 {
            format!("{secs}s ago")
        } else if secs < 3600 {
            format!("{}m ago", secs / 60)
        } else if secs < 86400 {
            format!("{}h ago", secs / 3600)
        } else if secs < 86400 * 14 {
            format!("{}d ago", secs / 86400)
        } else {
            local_dt.format("%Y-%m-%d").to_string()
        };
        let full = local_dt.format("%Y-%m-%d %H:%M:%S").to_string();
        return (rel, full);
    }

    let short: String = trimmed.chars().take(10).collect();
    (short, trimmed.to_string())
}

fn shorten_home(path: &str, home: Option<&str>) -> String {
    if let Some(h) = home {
        let h_trimmed = h.trim_end_matches(['/', '\\']);
        if path == h_trimmed {
            return "~".to_string();
        }
        if let Some(rest) = path.strip_prefix(h_trimmed) {
            if rest.starts_with('/') || rest.starts_with('\\') {
                return format!("~{rest}");
            }
        }
    }
    path.to_string()
}

fn collapse_whitespace(s: &str, max_chars: usize) -> String {
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        collapsed.chars().take(max_chars).collect()
    }
}

pub fn load_conversations_from_db(
    db_path: &Path,
    target_dir: &str,
    exact: bool,
    show_all: bool,
) -> Result<Vec<Conversation>, String> {
    if !db_path.exists() {
        return Err(format!(
            "Antigravity database not found at {}\nMake sure you have run `agy` at least once, or set AGY_DB_PATH.",
            db_path.display()
        ));
    }

    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Failed to open {}: {e}", db_path.display()))?;

    let _ = conn.busy_timeout(Duration::from_secs(2));

    // Gracefully check archived conversations in FTS table if present
    let mut archived_ids: HashSet<String> = HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT conversation_id FROM conversations_fts WHERE archived = 1",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for cid in rows.flatten() {
                archived_ids.insert(cid);
            }
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT conversation_id, title, preview, step_count, last_modified_time, workspace_uris
             FROM conversation_summaries
             WHERE parent_conversation_id = '' AND nesting_depth = 0
             ORDER BY last_modified_time DESC",
        )
        .map_err(|e| {
            format!(
                "Failed to query conversation_summaries (schema may have changed): {e}"
            )
        })?;

    let home_str = dirs::home_dir().map(|p| strip_windows_verbatim(&p.to_string_lossy()));
    let case_insensitive = cfg!(windows);

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, String>(2).unwrap_or_default(),
                row.get::<_, i64>(3).unwrap_or(0),
                row.get::<_, String>(4).unwrap_or_default(),
                row.get::<_, String>(5).unwrap_or_default(),
            ))
        })
        .map_err(|e| format!("Failed to read conversation rows: {e}"))?;

    let mut results = Vec::new();
    for item in rows {
        let (id, title_raw, preview_raw, steps, last_mod, ws_raw) = match item {
            Ok(v) => v,
            Err(_) => continue,
        };

        if archived_ids.contains(&id) {
            continue;
        }

        let paths = decode_workspace_uris(&ws_raw);
        if !show_all && !matches_scope(&paths, target_dir, exact, case_insensitive) {
            continue;
        }

        let title_clean = collapse_whitespace(&title_raw, 200);
        let preview_clean = collapse_whitespace(&preview_raw, 400);
        let display_title = if !title_clean.is_empty() {
            title_clean
        } else if !preview_clean.is_empty() {
            collapse_whitespace(&preview_clean, 90)
        } else {
            "(untitled)".to_string()
        };

        let (rel_time, full_time) = format_time(&last_mod);
        let ws_abs = paths
            .first()
            .cloned()
            .unwrap_or_else(|| "(no workspace)".to_string());
        let ws_short = shorten_home(&ws_abs, home_str.as_deref());
        let short_id: String = id.chars().take(8).collect();

        results.push(Conversation {
            id,
            short_id,
            title: display_title,
            preview: preview_clean,
            steps,
            rel_time,
            full_time,
            workspace: ws_short,
            workspace_abs: ws_abs,
        });
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn test_decode_uri_posix_and_unicode() {
        assert_eq!(
            decode_uri_to_path("file:///home/thai/my-project/mental-g%E1%BB%B5m", false),
            Some("/home/thai/my-project/mental-gỵm".to_string())
        );
        assert_eq!(
            decode_uri_to_path("file:///home/thai/Game/Hollow%20Knight", false),
            Some("/home/thai/Game/Hollow Knight".to_string())
        );
    }

    #[test]
    fn test_decode_uri_windows_drive_and_unc() {
        assert_eq!(
            decode_uri_to_path("file:///C:/Users/Alice/my%20repo", true),
            Some(r"C:\Users\Alice\my repo".to_string())
        );
        assert_eq!(
            decode_uri_to_path("file://fileserver/share/repo", true),
            Some(r"\\fileserver\share\repo".to_string())
        );
    }

    #[test]
    fn test_matches_scope_exact_and_subdirs() {
        let paths = vec!["/home/thai/manim-story/projects/perceptron".to_string()];
        assert!(matches_scope(&paths, "/home/thai/manim-story", false, false));
        assert!(!matches_scope(&paths, "/home/thai/manim-story", true, false));
        // Must not match sibling prefix "/home/thai/manim"
        assert!(!matches_scope(&paths, "/home/thai/manim", false, false));
    }

    #[test]
    fn test_matches_scope_windows_case_insensitive() {
        let paths = vec![r"C:\Users\Alice\Projects\App\sub".to_string()];
        assert!(matches_scope(&paths, r"c:\users\alice\projects\app", false, true));
        assert!(!matches_scope(&paths, r"c:\users\alice\projects\app", true, true));
    }

    #[test]
    fn test_load_conversations_filters_subagents_and_archived() {
        let tmp = NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                preview TEXT NOT NULL DEFAULT '',
                step_count INTEGER NOT NULL DEFAULT 0,
                last_modified_time DATETIME NOT NULL,
                workspace_uris TEXT NOT NULL,
                parent_conversation_id TEXT NOT NULL DEFAULT '',
                nesting_depth INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE conversations_fts (
                conversation_id TEXT,
                archived INTEGER
            );
            INSERT INTO conversation_summaries VALUES
                ('aaaa1111-0000', 'Main Repo Session', 'hello world', 12, '2026-12-18 08:00:00+00:00', '[\"file:///repo/a\"]', '', 0),
                ('bbbb2222-0000', '', 'Fallback preview text', 4, '2026-12-18 07:00:00+00:00', '[\"file:///repo/a/sub\"]', '', 0),
                ('cccc3333-0000', 'Subagent Session', 'subagent', 3, '2026-12-18 09:00:00+00:00', '[\"file:///repo/a\"]', 'aaaa1111-0000', 1),
                ('dddd4444-0000', 'Archived Session', 'old', 5, '2026-12-18 06:00:00+00:00', '[\"file:///repo/a\"]', '', 0),
                ('eeee5555-0000', 'Other Repo', 'other', 8, '2026-12-18 09:30:00+00:00', '[\"file:///repo/b\"]', '', 0);
            INSERT INTO conversations_fts VALUES ('dddd4444-0000', 1);",
        )
        .unwrap();
        drop(conn);

        let list = load_conversations_from_db(tmp.path(), "/repo/a", false, false).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "aaaa1111-0000");
        assert_eq!(list[0].title, "Main Repo Session");
        assert_eq!(list[1].id, "bbbb2222-0000");
        assert_eq!(list[1].title, "Fallback preview text");

        let exact_list = load_conversations_from_db(tmp.path(), "/repo/a", true, false).unwrap();
        assert_eq!(exact_list.len(), 1);
        assert_eq!(exact_list[0].id, "aaaa1111-0000");

        let all_list = load_conversations_from_db(tmp.path(), "/repo/a", false, true).unwrap();
        assert_eq!(all_list.len(), 3);
    }
}

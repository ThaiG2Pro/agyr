mod db;
mod picker;

use clap::Parser;
use std::env;
use std::path::PathBuf;
use std::process::{self, Command};

#[derive(Parser, Debug)]
#[command(
    name = "agyr",
    version,
    about = "Resume Antigravity CLI (agy) conversations scoped to the current repository"
)]
struct Args {
    /// Scope to the enclosing Git repository root instead of the current directory
    #[arg(short = 'g', long = "git")]
    git: bool,

    /// Match only the exact directory (exclude subdirectories)
    #[arg(long = "exact")]
    exact: bool,

    /// Show conversations from all workspaces
    #[arg(short = 'a', long = "all")]
    all: bool,

    /// Print matching conversations and exit without launching a picker
    #[arg(short = 'l', long = "list")]
    list: bool,

    /// Print matching conversations as JSON and exit
    #[arg(long = "json")]
    json: bool,

    /// Force the built-in interactive TUI picker instead of fzf
    #[arg(long = "tui")]
    tui: bool,

    /// Override path to conversation_summaries.db (or set AGY_DB_PATH)
    #[arg(long = "db")]
    db: Option<PathBuf>,

    /// Extra arguments forwarded directly to `agy` (after `--`)
    #[arg(last = true)]
    agy_args: Vec<String>,
}

fn get_target_dir(use_git: bool) -> Result<(String, bool), String> {
    let cwd = env::current_dir().map_err(|e| format!("Failed to read current directory: {e}"))?;
    let cwd_canon = std::fs::canonicalize(&cwd).unwrap_or(cwd);
    let cwd_str = db::strip_windows_verbatim(&cwd_canon.to_string_lossy());

    if !use_git {
        return Ok((cwd_str, false));
    }

    if let Ok(output) = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
    {
        if output.status.success() {
            let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !root.is_empty() {
                let root_path = PathBuf::from(&root);
                let canon = std::fs::canonicalize(&root_path).unwrap_or(root_path);
                return Ok((db::strip_windows_verbatim(&canon.to_string_lossy()), true));
            }
        }
    }

    Ok((cwd_str, false))
}

fn launch_agy(conversation_id: &str, extra_args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new("agy");
    cmd.arg("--conversation").arg(conversation_id);
    cmd.args(extra_args);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        Err(format!("Failed to execute `agy`: {err}"))
    }

    #[cfg(not(unix))]
    {
        let status = cmd
            .status()
            .map_err(|e| format!("Failed to execute `agy`: {e}"))?;
        process::exit(status.code().unwrap_or(1));
    }
}

fn main() {
    let args = Args::parse();

    let db_path = match args.db {
        Some(p) => p,
        None => match db::resolve_db_path() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Error: {e}");
                process::exit(1);
            }
        },
    };

    let (target_dir, is_git) = match get_target_dir(args.git) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Error: {e}");
            process::exit(1);
        }
    };

    // If running directly from $HOME, default to exact match so we don't pull in every repo under ~/
    let is_home = dirs::home_dir()
        .map(|h| {
            let canon = std::fs::canonicalize(&h).unwrap_or(h);
            let h_str = db::strip_windows_verbatim(&canon.to_string_lossy());
            if cfg!(windows) {
                h_str.eq_ignore_ascii_case(&target_dir)
            } else {
                h_str == target_dir
            }
        })
        .unwrap_or(false);

    let exact = args.exact || (!args.all && !is_git && is_home);

    let conversations =
        match db::load_conversations_from_db(&db_path, &target_dir, exact, args.all) {
            Ok(list) => list,
            Err(e) => {
                eprintln!("Error: {e}");
                process::exit(1);
            }
        };

    let scope_label = if args.all {
        "ALL workspaces".to_string()
    } else {
        target_dir.clone()
    };

    if args.json {
        match serde_json::to_string_pretty(&conversations) {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("Error serializing JSON: {e}");
                process::exit(1);
            }
        }
        return;
    }

    if conversations.is_empty() {
        eprintln!("No Antigravity conversations found for: {scope_label}");
        process::exit(1);
    }

    if args.list {
        for c in &conversations {
            let ws_part = if args.all {
                format!("  [{}]", c.workspace)
            } else {
                String::new()
            };
            println!(
                "{}  {:>10}  {:>4} steps  {}{}",
                c.short_id, c.rel_time, c.steps, c.title, ws_part
            );
        }
        return;
    }

    let chosen = if !args.tui && picker::has_fzf() {
        picker::pick_with_fzf(&conversations, &scope_label, &target_dir, args.all)
    } else {
        picker::pick_with_builtin_tui(&conversations, &scope_label, &target_dir, args.all)
    };

    match chosen {
        Ok(Some(conv_id)) => {
            if let Err(e) = launch_agy(&conv_id, &args.agy_args) {
                eprintln!("Error: {e}");
                process::exit(1);
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("Error: {e}");
            process::exit(1);
        }
    }
}

---
name: repo-resume
description: "List Antigravity CLI conversations scoped to the current repository and print ready-to-run /resume <id> commands."
---

# Repo Resume (`/repo-resume`)

List past Antigravity CLI (`agy`) conversations belonging only to the current workspace/repository so the user can jump directly to one with `/resume <short-id>`.

## Procedure

1. Run `agyr --list` in the current working directory using the shell tool.
   - If the user passed a keyword or filter (e.g. `/repo-resume auth`), filter the returned list to matching entries.
   - If the user asked for the enclosing Git root, run `agyr --git --list`.
   - If `agyr` is not installed on `PATH`, fall back to querying `~/.gemini/antigravity-cli/conversation_summaries.db` read-only with `sqlite3` or `python3`, filtering `parent_conversation_id = ''` and `workspace_uris` matching the current directory.
2. Present a concise Markdown table with columns:
   - **Command**: `` `/resume <short-id>` ``
   - **Updated**: relative time
   - **Steps**: step count
   - **Title**: conversation title
3. Remind the user they can copy/run `/resume <short-id>` inside this TUI, or run `agyr` in their terminal for an instant interactive picker.

# Changelog

## 0.1.11

- `in_config_folder` judges what is in a worktree under `.claude/worktrees/<name>/` from that root: its files are no configuration, its own `.claude`, `.gemini` or `.mcp.json` are (ESC-896).
- `in_config_folder` tells the short names Windows gives these folders and files too (`CLAUDE~1`, `HUSKY~1`, `GITHOO~1`, `MCP~1.JSO`…, the hashed ones included), whatever their case (ESC-896).

## 0.1.10

- `in_config_folder`: whether a path is in a folder of an agent's own configuration (`.claude`, `.gemini`, `.vibe`, `.husky`, `.mcp.json`…), which a client asks about before any write (PR #71 by @OshOEz).

## 0.1.9

- The extension `grok` (Grok Build 2.0.13, ESC-92): its questions (`_x.ai/ask_user_question`, the client saying it takes them by `clientCapabilities._meta["x.ai/ask_user_question"]`) are a question's item whose answer goes back as Grok reads it, and the end of its mode plan (`_x.ai/exit_plan_mode`) a permission `ExitPlanMode` to approve or send back with what the user said. A manifest may keep `questionsInText` beside it, for a client that does not know it.
- A mode of the harness that several of Escouade's go on no longer replaces Escouade's own when the harness tells it (`current_mode_update`).
- The view of Grok Build's interface reads its HTTP hooks (GB-4).

## 0.1.8

- Takes base64 0.23 (ESC-45). Its API and its `rust-version` (1.88) do not change.

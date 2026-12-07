# Changelog

## 0.1.9

- The extension `grok` (Grok Build 2.0.13, ESC-92): its questions (`_x.ai/ask_user_question`, the client saying it takes them by `clientCapabilities._meta["x.ai/ask_user_question"]`) are a question's item whose answer goes back as Grok reads it, and the end of its mode plan (`_x.ai/exit_plan_mode`) a permission `ExitPlanMode` to approve or send back with what the user said. A manifest may keep `questionsInText` beside it, for a client that does not know it.
- A mode of the harness that several of Escouade's go on no longer replaces Escouade's own when the harness tells it (`current_mode_update`).
- The view of Grok Build's interface reads its HTTP hooks (GB-4).

## 0.1.8

- Takes base64 0.23 (ESC-45). Its API and its `rust-version` (1.88) do not change.

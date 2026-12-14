# Changelog

## 2.3.6

- It always asks before writing into a folder of an agent's own settings (`.vibe`, `.gemini`, `.claude`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`), even in « Édits auto »: an agent would run what is written there at its next start (escouade-acp 0.1.10, PR #71 by @OshOEz).

## 2.3.5

- A mode that changes Grok’s launch options (to or from « Édits auto » and Bypass) on a running agent starts `grok` again with the options of the new mode, on its session (`session/load`): at once towards fewer rights (a turn under way stopped), at the end of the turn towards more; a relaunch that fails stops the agent, said. « Demander » to Plan starts nothing again (ESC-96).

## 2.3.4

- An agent’s context is told before the end of its turn, not just after it: the turn that ends no longer shows, saves and keeps in its cache’s temperature the context of the turn before (ESC-100).

## 2.3.3

- Grok’s questions (`_x.ai/ask_user_question`) are a question card whose answer goes back to it, and its plan in mode Plan (`_x.ai/exit_plan_mode`) the card « Plan à approuver », approved or sent back with what you said (ESC-92).

## 2.3.2

- Grok’s Auto turned off (`GROK_AUTO_PERMISSION_MODE=0`; otherwise Grok seeds it from Claude Code’s `permissions.defaultMode` and asks nothing): « Ask » (Demander) is « Agent » asking each write and each command that does more than read; « Accept edits » launches `grok --permission-mode acceptEdits agent stdio` (writes in the repository unasked, the rest asked); Plan on `plan`, Bypass with `--always-approve` as before. Its docs say what each mode does on Grok 2.0.13, and their launch lines are the code’s: `grok --no-auto-update [--sandbox escouade-…] agent stdio` (ESC-95, after ESC-92).
- An account’s gauge: its plan’s usage limit read by `grok usage --json` (the share used, its reset), a gauge of the month in the place of the link to grok.com; an agent’s context fill and window, and its turn’s tokens, read from what Grok tells beside ACP (ESC-93).

## 2.3.1

- Starts on the real Grok Build 2.0.13: `--no-auto-update` and `--sandbox` go before `agent stdio`, which refuses them after; its real modes (Agent, Plan, Ask: no question mode, so « Bypass » launches `--always-approve`), its one model `grok-4.7` with no effort, `grok models` read as it prints; parity bench recorded on its real flows (ESC-27).

## 2.3.0

- Coming from Cursor: its README and its page Use say how each Cursor account is connected anew here and each agent moved by a handover (ESC-26).
- Private projects: on macOS and Linux, a fenced agent runs in Grok’s sandbox, a profile of Escouade’s in `<GROK_HOME>/sandbox.toml` that extends `workspace` and denies the fence (`--sandbox`); on Windows it does not start, the reason said (ESC-25).
- First version: Grok Build (`grok agent stdio`) as a harness over ACP, signed in by `authenticate` (the account’s `GROK_HOME`, or its `XAI_API_KEY`), Escouade’s MCP server given to its session, its four modes, its model and effort, and the texts it writes by `grok -p --output-format json`; its own update and the MCP servers and hooks of Claude Code and Cursor turned off (ESC-22).
- Grok Build’s view: `grok --resume` in the agent’s `GROK_HOME`, followed by HTTP hooks written there (never in the project, never `--trust`), in a private project in the same sandbox as its process; an account’s models by `grok models` (ESC-24).

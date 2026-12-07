# Changelog

## 2.3.2

- An account’s gauge: its plan’s usage limit read by `grok usage --json` (the share used, its reset), a gauge of the month in the place of the link to grok.com; an agent’s context fill and window, and its turn’s tokens, read from what Grok tells beside ACP (ESC-93).

## 2.3.1

- Starts on the real Grok Build 2.0.13: `--no-auto-update` and `--sandbox` go before `agent stdio`, which refuses them after; its real modes (Agent, Plan, Ask: no question mode, so « Bypass » launches `--always-approve`), its one model `grok-4.7` with no effort, `grok models` read as it prints; parity bench recorded on its real flows (ESC-27).

## 2.3.0

- Coming from Cursor: its README and its page Use say how each Cursor account is connected anew here and each agent moved by a handover (ESC-26).
- Private projects: on macOS and Linux, a fenced agent runs in Grok’s sandbox, a profile of Escouade’s in `<GROK_HOME>/sandbox.toml` that extends `workspace` and denies the fence (`--sandbox`); on Windows it does not start, the reason said (ESC-25).
- First version: Grok Build (`grok agent stdio`) as a harness over ACP, signed in by `authenticate` (the account’s `GROK_HOME`, or its `XAI_API_KEY`), Escouade’s MCP server given to its session, its four modes, its model and effort, and the texts it writes by `grok -p --output-format json`; its own update and the MCP servers and hooks of Claude Code and Cursor turned off (ESC-22).
- Grok Build’s view: `grok --resume` in the agent’s `GROK_HOME`, followed by HTTP hooks written there (never in the project, never `--trust`), in a private project in the same sandbox as its process; an account’s models by `grok models` (ESC-24).

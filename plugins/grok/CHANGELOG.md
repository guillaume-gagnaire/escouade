# Changelog

## 2.3.0

- Coming from Cursor: its README and its page Use say how each Cursor account is connected anew here and each agent moved by a handover (ESC-26).
- Private projects: on macOS and Linux, a fenced agent runs in Grok’s sandbox, a profile of Escouade’s in `<GROK_HOME>/sandbox.toml` that extends `workspace` and denies the fence (`--sandbox`); on Windows it does not start, the reason said (ESC-25).
- First version: Grok Build (`grok agent stdio`) as a harness over ACP, signed in by `authenticate` (the account’s `GROK_HOME`, or its `XAI_API_KEY`), Escouade’s MCP server given to its session, its four modes, its model and effort, and the texts it writes by `grok -p --output-format json`; its own update and the MCP servers and hooks of Claude Code and Cursor turned off (ESC-22). Waits for escouade-acp 0.1.8 on crates.io.
- Grok Build’s view: `grok --resume` in the agent’s `GROK_HOME`, followed by HTTP hooks written there (never in the project, never `--trust`), in a private project in the same sandbox as its process; an account’s models by `grok models` (ESC-24).

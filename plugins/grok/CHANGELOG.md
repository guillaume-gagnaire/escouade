# Changelog

## 2.3.0

- First version: Grok Build (`grok agent stdio`) as a harness over ACP, signed in by `authenticate` (the account’s `GROK_HOME`, or its `XAI_API_KEY`), Escouade’s MCP server given to its session, its four modes, its model and effort, and the texts it writes by `grok -p --output-format json`; its own update and the MCP servers and hooks of Claude Code and Cursor turned off (ESC-22). Waits for escouade-acp 0.1.8 on crates.io.

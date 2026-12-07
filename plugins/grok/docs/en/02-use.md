# Use

## Start an agent

Choose “Grok Build” in the “Harness” menu of “New agent”, or make it a project’s default harness (Settings › Projects › Project, “Default harness”). Each agent has its own `grok agent stdio`, in its account’s folder.

Its instructions (Escouade’s, the ticket’s, the project’s) go with its first message. Escouade’s MCP server is given to its session: the agent has Escouade’s tools there (Kanban, memory, requests to the user…). The MCP servers and hooks written for Claude Code (`~/.claude.json`, `.mcp.json`, `.claude/settings.json`) and for Cursor (`.cursor/mcp.json`, `.cursor/hooks.json`), which `grok` usually reads, are turned off for its agents.

The “Model” menu offers your account’s models: those Grok tells when a session opens (ACP), and, before the first agent, those `grok models` lists in the account’s folder, read as soon as it is signed in. Grok Build (`grok-build`) is the default one. The effort (Low, Medium, High) sets its level of reasoning, when the model has one. The model, the effort and the mode change at once.

A stopped agent takes its session back (`session/load`) with its context. If Grok no longer finds it, a new session opens, Escouade says so and gives its instructions again with a summary of what was done.

An agent’s context fill is what Grok tells at the end of each turn (the turn’s tokens), over its model’s window as Grok gives it (256,000 tokens for Grok 4.7); the turn’s tokens count in its statistics.

Grok has no tool to ask a question: when it needs your choice, it ends its turn on a question card, and your answer goes with the next message.

## Coming from Cursor

A Cursor account isn’t copied: in the Cursor CLI card, “Connect in Grok Build” makes a new Grok Build account for each one, of the same name, with its own `GROK_HOME` (its Cursor key isn’t carried over; Grok takes an xAI sign-in or an `xai-` key). A Cursor agent moves here with “Continue on Grok Build”, one at a time, its instructions given again; nothing is removed on Cursor’s side.

## The modes

Escouade gives its four modes to Grok, each on one of its own:

| Mode | In Grok Build |
|---|---|
| Ask | Its Ask mode: each request of Grok (a command, an MCP tool, a write it submits) is a card. |
| Auto edits | Its `acceptEdits` mode: it edits files without asking; the rest is a card. |
| Plan | Its Plan mode: it studies and writes its plan; its tasks show in the “Plan” banner. |
| Bypass | Its Always-approve mode: it asks nothing. “Allow Bypass mode” must be on in the settings. |

Grok has no mode that changes nothing: it holds no discussion of the Docs tab.

## Grok Build’s view

An agent’s view button (or “Terminal view” by default in Settings › Agents) opens `grok`’s interface in a terminal of the window, on the same session:

- `grok --resume <session> --no-auto-update` in the `GROK_HOME` of the agent’s account; a new agent starts its session there under the id Escouade gives it (`--session-id`). The model, the effort and the mode go with it (`-m`, `--effort`, `--plan`, `--permission-mode acceptEdits`, and `--always-approve` in Bypass only when it is allowed).
- Escouade follows the agent by **HTTP hooks**: the file `hooks/escouade.json` of the account’s `GROK_HOME` (personal hooks, which `grok` runs without asking for trust), never in the project, never with `--trust`. They post `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Notification`, `Stop` and `SessionEnd` to Escouade’s local address, with a token read from the variable `ESCOUADE_HOOK_TOKEN` of that process alone: the token is never written. The card says when it works, waits for a permission or is done, and the conversation fills in.
- When the view closes, the file is taken away, and `grok agent stdio` resumes the same session in Escouade.
- In a private project, the interface runs in the same sandbox as its process (`--sandbox escouade-<fingerprint>`, see Permissions › Private projects); on Windows it doesn’t open, as the agent doesn’t start there.

In the view, the agent doesn’t have Escouade’s MCP tools: the window says so at the launch.

## Written texts

Choose Grok Build in Settings › Agents › Written texts for it to write the agents’ names, the commit messages, a pull request’s description. Each text is a question to `grok -p --output-format json`, in the account’s folder, the question on its input (never on the command line), with no tool (`--permission-mode dontAsk`); a question that reads the folder has `Read`, nothing else.

## What is not there yet

- Escouade’s MCP tools in Grok Build’s view.
- Private projects on Windows: Grok has no sandbox there, a Grok agent does not start there (on macOS and Linux, see Permissions › Private projects).

Escouade never turns on Grok Build’s Remote Control (following from Grok’s iOS app): it would be another door than its own to your agents.

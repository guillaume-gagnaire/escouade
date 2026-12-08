# Use

## Start an agent

Choose “Grok Build” in the “Harness” menu of “New agent”, or make it a project’s default harness (Settings › Projects › Project, “Default harness”). Each agent has its own `grok agent stdio`, in its account’s folder.

Its instructions (Escouade’s, the ticket’s, the project’s) go with its first message. Escouade’s MCP server is given to its session: the agent has Escouade’s tools there (Kanban, memory, requests to the user…). The MCP servers and hooks written for Claude Code (`~/.claude.json`, `.mcp.json`, `.claude/settings.json`) and for Cursor (`.cursor/mcp.json`, `.cursor/hooks.json`), which `grok` usually reads, are turned off for its agents.

The “Model” menu offers your account’s models: those Grok tells when a session opens (ACP), and, before the first agent, those `grok models` lists in the account’s folder, read as soon as it is signed in. In 2.0.13, Grok 4.7 (`grok-4.7`) is the only one, with no effort level: Escouade offers none. The model and the mode change at once.

A stopped agent takes its session back (`session/load`) with its context. If Grok no longer finds it, a new session opens, Escouade says so and gives its instructions again with a summary of what was done.

An agent’s context fill is what Grok tells at the end of each turn (the turn’s tokens), over its model’s window as Grok gives it (256,000 tokens for Grok 4.7); the turn’s tokens count in its statistics.

Grok has no tool to ask a question: when it needs your choice, it ends its turn on a question card, and your answer goes with the next message.

## Coming from Cursor

A Cursor account isn’t copied: in the Cursor CLI card, “Connect in Grok Build” makes a new Grok Build account for each one, of the same name, with its own `GROK_HOME` (its Cursor key isn’t carried over; Grok takes an xAI sign-in or an `xai-` key). A Cursor agent moves here with “Continue on Grok Build”, one at a time, its instructions given again; nothing is removed on Cursor’s side.

## The modes

Grok Build 2.0.13 has three session modes over ACP: “Agent”, “Plan” and “Ask” (read only). Left alone, it would take the `permissions.defaultMode` of Claude Code’s settings (`~/.claude/settings.json`) and go into its Auto mode, which approves in your place; Escouade turns that Auto off for its agents (`GROK_AUTO_PERMISSION_MODE=0`). What each mode does:

| Mode | In Grok Build 2.0.13 |
|---|---|
| Ask | Its Agent mode. Each write, in the repository or outside it, and each command that does more than read is a card. A command that only reads (`git status`) goes without a card. |
| Accept edits | Its Agent mode, launched with `--permission-mode acceptEdits`: it writes in the repository without asking; a write outside the repository and each command that does more than read stay cards. |
| Plan | Its Plan mode: it studies and writes its plan; its tasks show in the “Plan” banner. |
| Bypass | Its Agent mode, launched with `--always-approve`: it asks nothing. “Allow Bypass mode” must be on in the settings, otherwise the option is taken out. |

Accept edits and Bypass go by an option set when `grok` is launched. Changing the mode of a running agent to or from one of them therefore starts `grok` again with the options of the new mode, on its session (`session/load`): the conversation goes on, a line says so. Towards a mode that allows less (from Bypass or Accept edits to Ask or Plan, from Bypass to Accept edits), it happens at once: a turn under way is stopped, never waited for. Towards a mode that allows more, it happens at the end of the turn under way; until then Grok asks as before. A message sent meanwhile goes to the new `grok`. If it cannot start again, the agent stops and says so, never going on with the rights of its former mode; your next message starts it again in the new mode. Between Ask and Plan nothing starts again: only its session’s mode changes.

An agent that must stay read only is put on Ask: it reads and answers, it changes nothing.

## Grok Build’s view

An agent’s view button (or “Terminal view” by default in Settings › Agents) opens `grok`’s interface in a terminal of the window, on the same session:

- `grok --resume <session> --no-auto-update` in the `GROK_HOME` of the agent’s account; a new agent starts its session there under the id Escouade gives it (`--session-id`). The model and the mode go with it (`-m`, `--plan`, `--permission-mode acceptEdits`, and `--always-approve` in Bypass only when it is allowed).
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

# Use

## Start an agent

Choose “Grok Build” in the “Harness” menu of “New agent”, or make it a project’s default harness (Settings › Projects › Project, “Default harness”). Each agent has its own `grok agent stdio`, in its account’s folder.

Its instructions (Escouade’s, the ticket’s, the project’s) go with its first message. Escouade’s MCP server is given to its session: the agent has Escouade’s tools there (Kanban, memory, requests to the user…). The MCP servers and hooks written for Claude Code (`~/.claude.json`, `.mcp.json`, `.claude/settings.json`) and for Cursor (`.cursor/mcp.json`, `.cursor/hooks.json`), which `grok` usually reads, are turned off for its agents.

The “Model” menu offers Grok Build (`grok-build`), Grok’s default model; the list of your plan’s models will come with the management of accounts. The effort (Low, Medium, High) sets its level of reasoning, when the model has one. The model, the effort and the mode change at once.

A stopped agent takes its session back (`session/load`) with its context. If Grok no longer finds it, a new session opens, Escouade says so and gives its instructions again with a summary of what was done.

Grok has no tool to ask a question: when it needs your choice, it ends its turn on a question card, and your answer goes with the next message.

## The modes

Escouade gives its four modes to Grok, each on one of its own:

| Mode | In Grok Build |
|---|---|
| Ask | Its Ask mode: each request of Grok (a command, an MCP tool, a write it submits) is a card. |
| Auto edits | Its `acceptEdits` mode: it edits files without asking; the rest is a card. |
| Plan | Its Plan mode: it studies and writes its plan; its tasks show in the “Plan” banner. |
| Bypass | Its Always-approve mode: it asks nothing. “Allow Bypass mode” must be on in the settings. |

Grok has no mode that changes nothing: it holds no discussion of the Docs tab.

## Written texts

Choose Grok Build in Settings › Agents › Written texts for it to write the agents’ names, the commit messages, a pull request’s description. Each text is a question to `grok -p --output-format json`, in the account’s folder, the question on its input (never on the command line), with no tool (`--permission-mode dontAsk`); a question that reads the folder has `Read`, nothing else.

## What is not there yet

- The terminal view (`grok`’s interface in a terminal of the window) and an account’s sign-in from Escouade.
- Private projects on Windows: Grok has no sandbox there, a Grok agent does not start there (on macOS and Linux, see Permissions › Private projects).
- The usage gauge: Grok gives none to read.

Escouade never turns on Grok Build’s Remote Control (following from Grok’s iOS app): it would be another door than its own to your agents.

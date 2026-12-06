# Cursor CLI (legacy)

Cursor became Grok Build (announced on 30 November 2026): Grok Build’s CLI (`grok`) is served by the Grok Build plugin. This plugin keeps the legacy Cursor CLI (`agent`), still published, with no end date announced.

This plugin makes the legacy Cursor CLI a harness of Escouade, over ACP. Your agents run on your machine’s `agent`, with your Cursor account, and their conversation shows in Escouade: replies and reasoning live, tools with their diffs, permission, question and plan cards, tasks and subagents.

It is for anyone with a Cursor account, Free included.

## Moving to Grok Build

Nothing moves by itself: your agents, accounts and projects stay on Cursor until you move them.

1. In Settings › Accounts and harnesses, the Cursor CLI card says “Cursor CLI is now Grok Build.”. “Switch to Grok Build” opens the install window of the Grok Build plugin: nothing is installed before “Install”.
2. Each Cursor account then offers “Connect in Grok Build”: a new Grok Build account, of the same name, with its own `GROK_HOME`, signed in by `grok login` or an `xai-` key. A Cursor account’s key isn’t carried over, and nothing is removed on Cursor’s side.
3. An agent moves to Grok Build with “Continue on Grok Build” in its menu: a handover, its instructions given again, its handover file as its first message. One at a time; the others stay on Cursor, and a project with Cursor as its default keeps it.

## What it needs

- Cursor CLI installed on the machine (tried with 2026.10.22), signed in by `agent login`.
- A Cursor CLI account added in Settings › Accounts and harnesses: this machine’s account, or another one by its API key.
- An `agent` still Cursor CLI. Once passed to Grok Build (`cursor-agent update --channel grok`), it is said “Not supported” and never started: install the Grok Build plugin, or go back to Cursor CLI with `cursor-agent update --channel cursor`.

## What it can do

- It runs inside Escouade, isolated: a WASM module, with no network, no file and no command.
- It tells Escouade how to launch `agent acp`, then translates what Cursor writes. Escouade launches the program, never the plugin.
- It accepts on its own, in Accept edits, the writes Cursor submits in the agent’s folder (outside `.git`), and everything in Bypass.
- It refuses at once a request that names a path of another project when one of the two is private.
- It is given the token of Escouade’s MCP server for each agent it describes, to hand it to Cursor’s session, never among the arguments.

Cursor reads and writes files by itself, without passing them through Escouade: what it doesn’t ask, Escouade cannot stop.

## The tabs

- **Install**: Cursor CLI, the plugin, an account.
- **Use**: the modes, the Cursor CLI view, private projects.
- **Permissions**: what the plugin reads, gets and decides, mode by mode.
- **Troubleshooting**: the messages and what to do.
- **Develop**: the folder, the tests, running it alone.

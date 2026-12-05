# Permissions

This page says what the plugin does on your machine, and what it cannot do.

## What it launches

Nothing. The plugin is a WASM module Escouade runs in its host: it has no process, no command, no network, no access to the disk. Its manifest declares no permission of file or network.

Escouade’s core finds `grok` and launches `grok agent stdio --no-auto-update`, with your rights: that is what the installation window shows. The plugin describes the launch, and the core checks that description before launching anything: Escouade’s token never in the arguments, each variable set declared by the manifest. A description that does not hold is refused and the agent does not start.

## The variables it declares

Its manifest names the variables its launches set (`permissions.env`), and no other:

| Variable | Value | Why |
|---|---|---|
| `GROK_HOME` | the account’s folder | set by the core: the account’s sign-in, sessions and configuration |
| `XAI_API_KEY` | the account’s key | set by the core, for an account by key |
| `GROK_DISABLE_AUTOUPDATER` | `1` | no update in the middle of a turn; `grok update` stays your gesture |
| `GROK_CLAUDE_MCPS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED` | `0` | the MCP servers written for Claude Code and Cursor do not go with Grok |
| `GROK_CLAUDE_HOOKS_ENABLED`, `GROK_CURSOR_HOOKS_ENABLED` | `0` | an Escouade hook written for Claude Code does not run twice |
| `GROK_SANDBOX` | (not set) | kept for the sandbox of private projects |

## What it reads

Only what Escouade passes it: the ACP messages Grok writes, and the output of `grok -p` for a written text. It reads no file: Grok reads and writes its own itself (`"fs": false`).

## The secrets it receives

- **The agent’s MCP token.** At each launch, Escouade gives it the address and the token of its MCP server for that agent. The plugin gives them to Grok’s session (`session/new`, the token in a header), on Grok’s input: never in the arguments. It has no network to send it elsewhere.
- **No account key.** An account’s key is given to Grok by the core (`XAI_API_KEY`). The plugin only knows that the account goes by a key, to choose the sign-in method (`xai.api_key`, else `cached_token`) and say the right message when Grok refuses it.

## What it accepts alone, and what goes to a card

What Grok asks (`session/request_permission`) is a card, with “Allow”, “Always” and “Deny”, except in Bypass, where Grok asks nothing. What Grok does without asking (its reads, and its writes in Auto edits) escapes Escouade.

## Private projects

The manifest does not say that Grok holds a private project’s fence: a Grok agent does not start in a private project, nor beside a fenced folder.

## What it cannot do

- launch `grok` or any other program;
- read or write a file, open a network connection;
- see an account’s API key or sign-in;
- put Escouade’s token in the arguments: the core refuses the launch;
- turn on Grok’s Remote Control, or give its trust to a folder (`--trust`);
- go to Always-approve without you choosing the Bypass mode.

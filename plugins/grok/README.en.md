# Grok Build

This plugin makes Grok Build, SpaceXAI’s `grok` CLI (which follows Cursor CLI), a harness of Escouade, over ACP. Your agents run on the `grok` of your machine, with your account, and their conversation shows in Escouade: answers and reasoning live, tools, permission and question cards, the plan.

It is for whoever has a Grok Build account or an xAI API key.

## What it needs

- Grok Build installed on the machine (tried on Grok Build 2.0.13, on a real account; the tests go through a fake `grok` set on its real flows), found under the name `grok`.
- A Grok Build account added in Settings › Accounts and harnesses: a folder signed in by `grok login`, or an xAI API key.

## What it can do

- It runs in Escouade, isolated: it is a WASM module, with no network, no file and no command.
- It tells Escouade how to launch `grok --no-auto-update agent stdio`, then translates what Grok writes. Escouade launches the program, never the plugin.
- It turns off what `grok` takes from other tools: the MCP servers and hooks of Claude Code and Cursor, and its own update.
- It receives the token of Escouade’s MCP server for each agent, to give it to Grok’s session, never in the arguments.
- It has texts written (an agent’s name, a commit message…) by `grok -p`, with no tool that writes.
- It describes Grok Build’s view: `grok`’s interface resuming the agent’s session, followed by HTTP hooks written in the account’s `GROK_HOME`, never in the project.
- It reads an account’s models by `grok models`.

Grok reads and writes files itself, without going through Escouade: what it does not ask, Escouade cannot prevent. In a private project, on macOS and Linux, its own sandbox holds the fence (a profile of Escouade’s, `--sandbox`); on Windows, where it has none, a Grok agent does not start there.

## Coming from Cursor

A Cursor account isn’t copied: in the Cursor CLI card, “Connect in Grok Build” makes a new Grok Build account for each one, of the same name, with its own `GROK_HOME` (its Cursor key isn’t carried over; Grok takes an xAI sign-in or an `xai-` key). A Cursor agent moves here with “Continue on Grok Build”, one at a time, its instructions given again; nothing is removed on Cursor’s side.

## The tabs

- **Install**: Grok Build, the plugin, an account.
- **Use**: what each mode does on Grok, Grok Build’s view, the written texts.
- **Permissions**: what the plugin reads, receives and decides.
- **Troubleshooting**: the messages and what to do.
- **Develop**: the folder, the fake `grok`, the tests.

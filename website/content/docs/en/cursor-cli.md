# Cursor CLI (legacy)

Cursor is now Grok Build. The legacy Cursor CLI still works in Escouade: this page tells what changes, the trap of the channel switch, and how to move your accounts and your agents to Grok Build without losing anything.

## What changes

On November 30, 2026, SpaceXAI announced that Cursor becomes Grok Build: the terminal product is now `grok`, served in Escouade by the [Grok Build](grok-build) plugin. Cursor’s legacy CLI, `agent`, still exists and its install script still publishes versions; no end date is announced.

In Escouade, its plugin is now called “Cursor CLI (legacy)” (`dev.escouade.cursor-cli`). It runs your agents as before (see [the harnesses](harness#cursor-cli-legacy)), with two differences:

- “Usage on grok.com” opens grok.com/dashboard/usage, where Cursor’s dashboard now leads.
- An `agent` switched to Grok’s channel is no longer started (see below).

Nothing forces you to move: your agents stay on Cursor until you move them.

## The channel switch

`cursor-agent update --channel grok` makes your `agent` command run Grok’s CLI. Escouade recognizes it, by the version `agent` gives or by the `grok-switch.json` file this switch leaves in Cursor’s configuration folder (Escouade only looks at whether it exists, never at what it holds). Cursor CLI then says in Settings › Accounts and harnesses:

> Your `agent` now runs Grok Build. Install the Grok Build plugin, or go back to Cursor CLI: `cursor-agent update --channel cursor`.

That `agent` is never started for your Cursor agents: Grok’s CLI doesn’t read each Cursor account’s configuration folder, and the accounts would mix. Escouade doesn’t call it “too old” and doesn’t offer `agent update`, which wouldn’t bring Cursor back.

Two ways out:

- **Go back to Cursor CLI**: `cursor-agent update --channel cursor`, then start the agent again.
- **Move to Grok Build**: install Grok Build and its plugin, then move your accounts and your agents as below.

## Move to Grok Build

The move loses nothing: nothing is erased on Cursor’s side, and you move each agent when you want.

### Install Grok Build

In Settings › Accounts and harnesses, the Cursor CLI card says “Cursor CLI is now Grok Build.” and “Your agents stay on Cursor: you move each one when you want.” Click “Switch to Grok Build”: the Grok Build plugin’s install window opens. Also install `grok` itself if it isn’t on your machine (see [Grok Build](grok-build#install)).

### The accounts

A Cursor account isn’t copied: the two CLIs don’t keep their sign-ins in the same place. Each account of the Cursor CLI card has “Connect in Grok Build”, which creates a new Grok Build account, with the same name and its own folder. Its Cursor key isn’t taken over: sign it in to your xAI account or give it an `xai-…` key (see [connect an account](grok-build#connect-an-account)). The Cursor account stays.

### The agents

An agent moves to Grok Build by “Continue on Grok Build”, in its menu, one at a time. It’s a handover: a new session on Grok Build, with its instructions given again and a file of what was done (see [continue on another harness](accounts#continue-on-another-harness)). The agent keeps its conversation, its folder and its branch; its Cursor session stays, and “Go back to Cursor CLI (legacy)” brings it back.

> [!TIP]
> The modes don’t do quite the same thing with Grok Build: in “Ask”, each write and each command that doesn’t only read is a card; in “Accept edits”, it writes in the repository without asking, and its commands are cards. See [Grok Build’s modes](grok-build#the-modes-and-permissions).

## When it goes

SpaceXAI calls the legacy Cursor CLI “legacy”, with no end date. Escouade keeps its plugin as long as it works; when an end is announced, this page will say when it goes.

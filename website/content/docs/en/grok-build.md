# Grok Build

Grok Build, SpaceXAI’s CLI that follows Cursor CLI, runs your agents in Escouade. This page tells how to install it and sign it in, what its modes and its sandbox do, and what Escouade never does with it.

> [!NOTE]
> Grok Build is there since Escouade 2.3, through the “Grok Build” plugin (`dev.escouade.grok`). It was tried with `grok` 2.0.13. Coming from Cursor? See [Cursor CLI (legacy)](cursor-cli).

## Install

Install Grok Build with its script:

- Windows (PowerShell): `irm https://x.ai/cli/install.ps1 | iex`
- macOS and Linux: `curl -fsSL https://x.ai/cli/install.sh | bash`

Escouade finds it on the `PATH` under the name `grok`. Settings › Accounts and harnesses shows the executable found and its version.

Then install the plugin: open the Plugins view, look for “Grok Build” in the store and click “Install”. The install window tells what it will be able to do, and the command Escouade will run for its agents: `grok --no-auto-update agent stdio`. The plugin is a WASM module, with no network and no files: Escouade starts `grok`, never the plugin.

Escouade turns off `grok`’s automatic update (`--no-auto-update`), so that it doesn’t change version in the middle of a turn: `grok update` updates it when you decide.

## Connect an account

No account exists at first: an agent only starts on an account you added. In Settings › Accounts and harnesses, click “Add an account…” and pick Grok Build:

- **The machine’s account**: `~/.grok`, as `grok` already has it.
- **A new account**, with its own folder (`GROK_HOME`), where `grok` keeps its sign-in, its sessions and its configuration. Its sign-in is your choice:
  - **xAI account**: “Create and sign in” runs `grok login` in a terminal of the window, which opens your browser. On an Escouade server, it’s `grok login --device-auth`: a code to type on another device.
  - **API key**: an xAI key (`xai-…`, made on console.x.ai). It’s kept in the system keychain and given to its agents by `XAI_API_KEY`, never in a file nor on a command line.

Escouade never reads your sign-in or your credentials. At launch, it tells `grok` how to sign in: by the key for an account by key, by its folder’s sign-in otherwise. If neither works, the agent says “Connect this account”.

## The models

The “Model” menu offers your account’s models: those Grok announces when a session opens, or, before the first agent, those `grok models` lists in the account’s folder. With `grok` 2.0.13, that’s `grok-4.7`, which has no effort level: the “Effort” menu doesn’t show for Grok Build. The models of other plans depend on your subscription.

## The modes and permissions

What Grok asks is a card, with “Allow”, “Always allow” and “Deny”. The mode sets what it asks:

| Mode | With Grok Build |
|---|---|
| Ask | Its Agent mode, without its Auto mode: each write (in the repository or outside it) and each command that doesn’t only read is a card. |
| Accept edits | `--permission-mode acceptEdits`: it writes in the repository without asking; a write outside the repository and its commands are cards. |
| Plan | Its Plan mode: it studies and writes its plan, its tasks in the “Plan” band. |
| Bypass | `--always-approve`: it asks nothing. It needs “Allow Bypass mode” in the settings. |

Escouade doesn’t offer its Auto mode for Grok: Grok’s own is turned off, so that its requests come to you. Nor does Grok have a tool to ask a question: when it needs your choice, it ends its turn on a question card, and your answer goes with the next message.

> [!NOTE]
> In every mode, Grok does without asking its reads, as well as `git status` and the other commands that only read.

Escouade’s MCP server is given to its session: its agents have Escouade’s tools (board, memory, requests…). The MCP servers and hooks written for Claude Code and for Cursor, which `grok` usually reads, are turned off for its agents.

## The sandbox

In a [private project](mcp#private-projects), the fence holds by Grok’s own sandbox:

- **On macOS and Linux** (WSL included), Escouade writes a profile of its own, `escouade-<fingerprint>`, in the `sandbox.toml` of the account’s folder, and starts `grok` with `--sandbox`. The profile denies, for reading as for writing, the folders of the other projects, and lets it write in the agent’s folder and its repository’s `.git`. Your own profiles are kept. On Linux, a read denial needs `bubblewrap` installed.
- **On Windows**, Grok has no sandbox: a Grok agent doesn’t start in a private project, and the conversation says why. Pick another harness for that project.

Outside a private project, Grok runs with no sandbox, as in your terminal.

## The Grok Build view

An agent’s view button opens `grok`’s interface in a terminal of the window, on the same session, in the folder of the agent’s account. Escouade follows it through HTTP hooks written in that folder, never in the project, and removed when it closes: the card tells when the agent works or is done, and the conversation fills in. Escouade never trusts a folder in your place (`--trust`). In the view, the agent doesn’t have Escouade’s MCP tools: the window says so at launch.

## Cost and quota

Grok doesn’t give its usage to Escouade: no gauge in the status bar, but “Usage on grok.com” in Settings › Accounts and harnesses, which opens grok.com/dashboard/usage, for a subscription as for an API key. A limit reached stops the turn on a card that says so, with, when there is one, the account or harness to go on with.

## Remote Control

Grok Build has a Remote Control, to follow its agents from Grok’s app on your phone. Escouade never turns it on: it would be another door than its own to your agents. To follow your agents from afar, use Escouade’s [mobile app](mobile-app).

## What isn’t there yet

- The usage gauge: Grok gives none that Escouade reads.
- Private projects on Windows.
- Escouade’s MCP tools in the Grok Build view.
- Attached PDFs, `/` commands and background tasks.

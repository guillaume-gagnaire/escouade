# Settings: Agents

The “Agents” page sets what holds for every agent: the new agents’ view, their task list, the delay before sending during a turn, the written texts, remote control, and the MCP server that lets Claude drive Escouade; in its “Advanced”, stopping idle processes and the MCP activity.

The harnesses themselves (their state, executable, version, update) are on the [“Accounts and harnesses”](settings-accounts) page, and attachments in “Advanced”: this page describes them too, in their place.

What happens when a quota runs out is on [“Accounts and harnesses”](settings-accounts), “When a quota runs out” group.

## Each harness

One group per harness, under its name, with its state and version beside it: “Ready · 2.1.301” in green; “No account · …” in amber when no account of this harness is signed in; “Too old · …” or “Not supported · …” in red; “Not found” in red. Then:

| Line | What it says |
|---|---|
| “Executable path” | The harness’s program (see below for Claude Code). |
| Under the path | The version found is alone: one older than the tested ones is refused, with its reason and the command that updates it; a newer one is used, without a warning. When no account of this harness is signed in, a line says “No account signed in: add or sign in an account of this harness in the Accounts tab.” |
| “Models” (OpenCode) | The models of the providers connected to OpenCode, with a search: the favorites first, then one group per provider. A model’s star makes it a favorite, which comes first in its agents’ model menu. |
| “Installation” | For a harness that isn’t found: the command that installs it (Claude Code: `irm https://claude.ai/install.ps1 \| iex` on Windows, `curl -fsSL https://claude.ai/install.sh \| bash` on macOS and Linux). For Claude Code, the line also says whether an npm installation was interrupted, with the command that repairs it (see [Troubleshooting](troubleshooting)). |

A harness’s accounts sign in on the same page, [“Accounts and harnesses”](settings-accounts): each has its state and its “Sign in…” button there. A harness that isn’t found shows only on this page. At the [first launch](first-steps), if none is found, its first stop gives the command that installs each one (and the welcome screen says “No harness found”); Escouade works as soon as one harness is found.

As soon as two harnesses are installed, the project has its “Default harness” (Settings › Projects › Project), the “▾” button beside “New agent” offers “New agent on …” for each one, and a ticket’s window has its “Harness” field (the project’s by default), which the autopilot follows. As soon as agents run on two harnesses, each one’s harness is named beside it: on its card, in the overview, in its header, and on its ticket’s card. The composer’s menus (models, effort, modes, / commands) are those of the agent’s harness.

## Claude Code’s executable

The “Claude Code” group starts with one field.

| Setting | Effect | Default |
|---|---|---|
| “Executable path” (blank = detect automatically) | The `claude` Escouade runs for agents. An account with its own executable, on the [“Accounts and harnesses”](settings-accounts) page, runs its own. | Blank |

### Where Escouade looks

With the field blank, Escouade looks for `claude` in the `PATH`, then in the installers’ usual locations:

- on Windows: `~\.local\bin\claude.exe`, `~\.claude\local\claude.exe`, and `~\AppData\Roaming\npm\claude.cmd`;
- on macOS and Linux: `~/.local/bin/claude`, `~/.claude/local/claude`, `/opt/homebrew/bin/claude`, and `/usr/local/bin/claude`.

On Windows, if it finds none, Escouade looks for a Claude Code installed in WSL, in the distribution named by “WSL distribution” in [“Advanced › Terminals”](settings-terminals) (blank = the default distribution).

With the field filled in, you can write:

- a full path;
- a path starting with `~`, the home folder (Windows, macOS, and Linux);
- on Windows, a path without its `.exe` or `.cmd`;
- on Windows, a Claude Code installed in WSL: `~/.local/bin/claude`, `/home/<user>/.local/bin/claude`, or `\\wsl.localhost\<distribution>\home\<user>\.local\bin\claude` (`\\wsl$\<distribution>\…` works too).

### The line under the field

A quarter of a second after you stop typing, Escouade looks for the `claude` in the field and says what it found under the field:

- “Found: ” followed by the path;
- “Found in WSL (Ubuntu): ” followed by the Linux path, for a Claude Code in WSL;
- “Not found.”: on Windows the line then recalls the accepted path forms, WSL’s included; elsewhere it says “Not found. Give the path to claude.”.

With the field blank, the placeholder already says whether `claude` is found: “claude (found in PATH)” or “not found — enter the path to claude.exe”. Once you leave the field, a new path or a new WSL distribution triggers another search, to update the banner on the [Kanban](board) and the text of the field.

> [!WARNING]
> If the `claude` found is in WSL and WSL’s network is NAT, a warning is added: Escouade’s MCP server and the tracking of the [Claude Code view](claude-code-view) can’t reach the app. Switch WSL to mirrored mode (`networkingMode=mirrored` under `[wsl2]` in `%UserProfile%\.wslconfig`), then run `wsl --shutdown`.

## Claude Code updates

The `claude` processes Escouade launches don’t update themselves: Escouade stops its processes along with everything they started, and a stop could cut an update of Claude Code halfway, to the point of removing the `claude` command (see [Troubleshooting](troubleshooting)). Escouade updates it instead.

| Setting | Effect | Default |
|---|---|---|
| “Update Claude Code automatically” | Escouade runs `claude update` a few seconds after it starts, then once a day while it’s open, apart from its agents: neither stopping an agent nor closing Escouade interrupts it. | On |

The line under the switch says where the last update stands: “Up to date (2.1.302).”, “Updated to 2.1.302 (from 2.1.301).”, “Updating…” or “The update failed:” followed by the error. The [app’s log](troubleshooting) records it too.

Turned off, nothing updates Claude Code any more: run `claude update` yourself from time to time. If you turned updates off in Claude Code itself (`DISABLE_AUTOUPDATER` or `DISABLE_UPDATES` in your environment or in the `env` of its `settings.json`, or `autoUpdates: false`), Escouade leaves them off, and the line says so: “Turned off in Claude Code itself (DISABLE_AUTOUPDATER): Escouade doesn’t update it either.”

## New agents

The model, effort and mode new [agents](managing-agents) start with are set account by account, on its card in [Settings › Accounts and harnesses](settings-accounts), among its harness’s: there is no setting shared here any more. In an agent’s message field you can change them for that agent alone. Kanban tickets take the ticket’s, else the project’s [“Kanban”](settings-board) tab’s, else those of the account that takes them.

### Permissions

| Setting | Effect | Default |
|---|---|---|
| “Default mode of agents” | The mode of the new agents of an account that sets none: “Accept edits”, “Ask”, “Plan” or “Auto”. Running agents and tickets keep theirs. | Chosen at the first launch (“Accept edits” recommended); “Auto” for an installation from before 2.2 |
| “Allow Bypass mode” | Opens “Bypass” mode to the agents. Off, no agent starts in or goes into Bypass, the menus don’t offer it, and Claude Code is launched without `--allow-dangerously-skip-permissions`. | Off; on for an installation that already used Bypass |

At the [first launch](first-steps), the starting settings stop asks for this mode. “Accept edits” is recommended: it’s the most careful choice that lets a ticket move forward. Edits in the agent’s folder go through without asking (they stay in its worktree, visible in its diff) and every command asks for your approval: a booby-trapped content would do harm through a command. “Ask” stops a ticket at every file; “Auto” lets a classifier run commands without showing them to you.

> [!WARNING]
> In Bypass mode, the harness waits for no permission: it reads, writes and runs commands without showing you anything, including what a booby-trapped content would make it do. Keep it for a throwaway machine or container.

### Effort levels

| Level | Meaning |
|---|---|
| “Low” | Quick answers, little thinking |
| “Medium” | Balanced |
| “High” | Deep thinking |
| “Very high” | Very deep thinking |
| “Max” | Maximum thinking, uses more tokens |

### Permission modes

| Mode | Meaning |
|---|---|
| “Auto” | A classifier approves safe actions and asks about the rest |
| “Ask” | Claude asks for your approval before each sensitive action |
| “Plan” | Claude analyzes and proposes a plan without changing anything |
| “Accept edits” | File edits are accepted without asking |
| “Bypass” | No permission requests (only for safe environments). Offered only with “Allow Bypass mode” |

Permission requests and how to answer them are described in [the conversation](chat), and “Plan” mode in [the plan](plan).

> [!NOTE]
> With Haiku, the effort choice is grayed out in the agent’s message field (“Haiku doesn’t support effort”), and so is “Auto” mode (“unavailable with this model”) when the Claude Code of the agent’s account says its Haiku lacks it: that’s Haiku 4.5, which Claude Code runs up to 2.1.292; from 2.1.293 on, it’s Haiku 5.5, which has it.

## All harnesses

New agents’ model, effort and mode are set account by account, on the [“Accounts and harnesses”](settings-accounts) page.

| Setting | Effect | Default |
|---|---|---|
| “Auto-resume after the usage limit” | “continue” is sent to the agent once the quota has reset. | On |
| “New agents’ view” | “Escouade”: a new agent runs in Escouade’s conversation. “Harness terminal”: it runs in its harness’s own interface, in a terminal (the Claude Code view). Shown while a harness has a terminal view; the agents of a harness with none stay in Escouade’s view. | Escouade |
| “Resume agents cut off by an abrupt stop” | After a crash, a power cut or a forced stop of Escouade, each agent that was working goes on by itself at launch, one at a time. Off, the notice offers “Resume”. | On |
| “Agents keep a task list” | Agents get Claude Code’s task list tool. | On |
| “Stop idle agent processes after” (minutes, 0 = never) | The Claude process of an idle agent is stopped after this delay, remote control from a setting included (not one turned on by hand). | 30 |
| “Agents’ MCP servers” | “Escouade only”: Claude Code loads Escouade’s server alone (`--strict-mcp-config`), not those of your configuration, nor the project’s `.mcp.json`. | All of mine |

### Auto-resume

When an agent stops on the usage limit, Escouade plans to write “continue” to it when the quota resets. Turning the setting off also cancels the resumes already planned. The limit and the quotas are explained in [usage](usage).

### Resume on another account

The “Resume a ticket’s agent stopped by the usage limit on another account” setting is on the [“Accounts and harnesses”](settings-accounts) page, “When a quota runs out” group, with “Continue on the next harness…”, the harness order and the handover models. With several accounts, a ticket’s agent stopped by the limit goes on by itself, with its session, on the account Escouade would pick, when another one is usable, instead of waiting for its own account to reset. See [accounts](accounts) and the [“Accounts and harnesses”](settings-accounts) page.

### Abrupt stop

See [Escouade stopped abruptly](troubleshooting#escouade-stopped-abruptly): what goes on, in what order, and what the notice says.

### Claude Code view

Each agent switches views from its header, and this setting only picks the starting view. Ticket agents stay in Escouade’s view. See [the Claude Code view](claude-code-view).

### Task list

If the agent keeps a list, Escouade shows its progress in the “Plan” banner; the model doesn’t have to use it. The setting applies to agents started afterward. See [the plan](plan).

### Idle processes

The field is a number of minutes; 0 means never, and an empty field counts as 0. The session of an agent whose process was stopped stays resumable. An agent whose remote control is turned on by hand is never stopped this way, so that it stays reachable from claude.ai; one linked by a setting is, and its session comes back at its next message.

## Attachments

This group decides what happens to attached files sent by path (see [attachments](chat#attachments)). It doesn’t touch what Claude reads in the message: images, PDFs, and text files within their limits.

| Setting | Effect | Default |
|---|---|---|
| “Largest attached file” (MB, 0 = no limit) | Past it, the file is rejected. | 0 |
| “Warn above” (MB, 0 = never) | Past it, the file’s chip carries a warning; the file is attached all the same. | 200 |
| “Attach the original file” | On: a file you drop is attached where it is, without a copy: Claude reads it at its location, when Escouade knows its path (on Windows only: on Linux and macOS, files are always copied). Off: Escouade always keeps a copy. Tickets and the Claude Code view copy in every case. | On |
| “Text over 256 KB” | “Attached by its path”, like the other files, or “Refused”, as before. | “Attached by its path” |
| “Purge copies after” (days, 0 = as long as their owner exists) | Copies older than this many days are deleted, along with their empty folders, at startup and then every hour. 0 = they stay as long as their agent, project, or ticket exists. | 0 |

An emptied number field counts as 0. The largest size applies to every file sent by path: in the chat, in the Claude Code view, and in tickets. The warning only shows on a chip (chat and tickets). The purge never deletes an original file. A message’s copies are in `attachments/<agent>/`, a ticket’s in `tickets/<ticket>/files/`, under the [data folder](data).

## Remote control

This setting, in Claude Code’s group (“Claude Code only: the other harnesses have no remote control.”), makes the agents of every project reachable from claude.ai and the Claude app, without turning on [remote control](remote-control) agent by agent.

### Remote control for all agents

The switch is off by default. When on, every agent of every project, existing or new (ticket agents included), is reachable from claude.ai and the Claude app. Escouade starts the `claude` process of the active agents, at most 3 at a time; a done or idle agent keeps its remote session, which it gets back with its next message. “Processes kept at most” (8 by default) caps the processes of agents that are not active the remote control keeps running. The session appears on claude.ai as “project · agent” (for a ticket agent, the name comes from the ticket). In Claude Code view, an interface that is already open only picks it up at its next launch. To set an agent apart, right-click its card, then “Turn off remote control”.

The setting saves as you set it, like the others. When off, it takes remote control away from the agents that had it from this setting, without touching those you turned on by hand or those their project’s setting still covers.

While it is on, the “Remote control for this project’s agents” switch of each project, on its [“Privacy” page](settings-projects), shows on and grayed out: “On for all projects in Settings › Agents”. Each project’s own choice is kept, and comes back when this one is off.

For an agent in the [Claude Code view](claude-code-view), the change takes effect the next time its interface starts. The page on [remote control](remote-control) gives the detail: where it comes from, how to set an agent apart, and what happens at restart.

## MCP server

The “Drive Escouade” group of the “Agents” page lets Escouade’s agents, and every harness installed started outside Escouade (Claude Code, Codex, OpenCode, Copilot CLI, in a terminal or their app), read your projects, agents and tickets, and create tickets or start agents, through Escouade’s [MCP server](mcp).

### Agents can drive Escouade

The switch is off by default; it is the only one, for every harness. It gives the server to each Escouade agent, in every project, with a token of its own: there is nothing to allow in a project’s settings. It also declares it in the config of each active account added of each harness installed (a harness without one has it declared nowhere): `~/.claude.json` (Claude Code, through `claude mcp add`), `~/.codex/config.toml` (Codex), `~/.config/opencode/opencode.json` (OpenCode), `~/.copilot/mcp-config.json` (Copilot CLI) for the Main account, the rest of the file and its comments kept. A harness installed or an account added later is declared at once. It saves right away, like every setting: turning it on writes into these files, which nothing could undo. Turning it off changes the token, takes the entry out everywhere (each file back to what it was, byte for byte) and keeps the server away from the agents: those already running lose the tools at once.

An agent already running gets the tools the next time its process starts: its conversation then shows “Escouade’s tools at the next start” with “Restart”, which resumes its session in a new process, and a line under the switch says how many agents are in that case (“1 agent already running gets the tools the next time its process starts: “Restart” on its conversation.”). See [Escouade’s agents and the server](mcp#escouade-s-agents-and-the-server).

With the switch on, the list below gives each declaration:

- “Declaring in the harnesses installed…” while Escouade writes the entries;
- then one line per account of each harness, “Codex · Main account” for example, with its file and its state, “Declared” or “Not declared”;
- for an account where it failed, “Not declared for the Pro account:” followed by the reason, and what to do by hand: for Claude Code the command to run (“Run it by hand in PowerShell:”, or “… in sh:” on macOS) and “Copy the command” (“Command copied”); for the others the entry to add to the file (“Add it by hand to …:”) and “Copy the entry” (“Entry copied”). The token is masked on screen; the button copies the real one. A file that is not valid TOML or JSON is left alone;
- “The server did not start:” followed by the reason, in place of the list.

> [!WARNING]
> The token is written in plain text in each of these files. Turning it off changes the token.

### Agents can answer the other agents’ requests

“Drive Escouade” does not give the agents `answer_permission` nor `answer_question`, which answer another agent’s request: this choice does, in three values. “Nobody” (the default, for a new installation as after an update): only you and Claude outside Escouade answer. “Only the squad lead”: the agent chosen for each project in Settings › Projects › Team › “Squad lead” (no tool of the server names it). “Every agent”, with a warning: it takes the human out of the loop. See [the MCP server](mcp).

## MCP activity

“MCP activity”, in the “Advanced” of the “Agents” page, lists what the server received and answered, the most recent calls first. Each line gives the time, who called (an agent’s name, “Claude (outside Escouade)”, or, for a request refused before it is known who sent it, “Unknown client”), the tool, the result (“Done”, “Refused”, or “Error”), then what was asked and, for a refusal or an error, why. For a `set_board` that succeeded, the line also says what changed, field by field, before and after (“model: opus → sonnet · effort: (default) → medium”), or “No change”. The last 200 calls are kept in memory, not saved. The “Clear” button empties the list; with no calls, it says “No calls yet.”.

# Settings: a project’s pages

Each project has its settings pages, unfolded under its name in the bar, and “All projects” sets what holds for new projects and the closed ones.

A project’s pages: “Project” (its name, color, tile, harness and account), [“Project parts”](#project-parts) (its Docs, shared memory, Kanban, launch and browsers), “Git and worktrees” (its worktrees, branches, commits, setup and teardown commands, repositories), “Launch” (its launch commands), [“Kanban”](settings-board), [“Imported tickets”](settings-integrations), “Team” (the shared Kanban, the shared settings of `.escouade.yml`, the shared memory) and “Privacy” (private project, remote control, plugins in this project). “All projects”, under the list, sets what a new project starts with and keeps the closed projects.

## Choosing the project

The project chosen unfolds under its name in the [settings](settings-application) bar; another project opens on the same page. Everything saves as you set it. An amber dot on a project says no active account of its harness serves it.

## Proposed plugins

When the project’s `.escouade.yml` proposes plugins (`plugins.recommended`) not installed on your machine, a band at the head of its “Project” page names them, each with what it asks for. “See in the store” opens its page in the view Plugins, from where you install it after reading its permissions: the band installs and switches on nothing. “Not for this project” silences it on this machine. In a private project, it reminds you that an installed plugin is on in it only once switched on for it. See [.escouade.yml](escouade-yml#plugins).

## Identity

| Setting | Effect | Default |
|---|---|---|
| “Name” | The project’s name, as the title bar, its tile’s tooltip and the project picker show it. It can’t be left empty: the name from before stays until it has one. | The name given at creation, the folder’s name if you gave none |
| “Folder” | The project’s folder, shown but not editable. The “Open” button opens it with the system’s file manager. | — |
| “Color” | One swatch out of 14 (13 hues and a neutral tone). The color identifies the project and tints the interface while it is shown. | The first color no project has taken, at creation |
| “Tile letters” | What the project’s tile says in the projects’ rail: one to three letters or digits (“API”, “v2”), or a single emoji. The rest of what you type (spaces, signs, a fourth letter) isn’t written. The tile is shown beside the field, as the rail will draw it. | Empty: the initials of the name (`demo-api` → “DA”, `infra` → “In”), shown as a hint in the field |
| “Logo” | An image in place of the letters: “Choose an image…” takes it (PNG, JPEG, WebP, SVG or ICO, 1 MB at most), “Remove” goes back to the letters. It takes the tile’s shape, whole, on the project’s color where it is transparent; the agents waiting, those at work, a private project’s lock and the alert stay drawn over it. | None |
| “Label under the tile” | A label under the project’s tile, in the projects’ rail, on one line and cut with “…” when too long (its whole name stays in the tooltip). The switch turns it on; the field gives a text shorter than the name, 12 characters at most. Widened past 160 px, the rail shows this text (or the name) on the right of every tile, on or not. | Off; empty, the text is the project’s name |
| “Preferred account” | The account new agents and tickets of the project start on. Only visible with several accounts. Choices: “Automatic” (the first “good” active account, in the order of the accounts: 5 hours under the threshold, week on pace) or one of the active accounts that serve this project. | “Automatic” |

The logo is recognized by its content, whatever its extension. An image that is too heavy, unreadable or of another format is refused with a message that says why, for example: “big.png” weighs 3 MB: a logo weighs 1 MB at most., and the tile stays as it was. Escouade keeps a copy of it in its data folder, under the project: moving or deleting the original file changes nothing. An SVG is shown as an image: nothing it holds runs. The letters and the logo stay on this machine, like the name and the color: they don’t go into `.escouade.yml`. A project closed then reopened finds them again; closed with its history erased (or its history erased later), it erases its copy of the logo. The same fields are in the “New project” assistant, under the name and the color.

The label stays on this machine too: it doesn’t go into `.escouade.yml`. Until you drag the edge of the projects’ rail, it goes from 52 to 72 px as soon as a project has its label on; see [the projects rail](interface#its-width). The same setting is in the “New project” assistant, under the letters and the logo.

Accounts are described in [accounts](accounts) and set on the [“Accounts and harnesses”](settings-accounts) page. An account switched off after it was chosen stays shown with “(inactive)” as long as it is chosen, and is ignored in the meantime.

## Project parts

The “Project parts” page turns on or off, for this project alone, each of the parts of Escouade it takes. A part turned off disappears from this project: its views, its MCP tools, what its agents are told of it and its background work. **Nothing is deleted**: its files, its tickets and its memories stay, and turning it on again finds them as they were.

| Part | Off, for this project |
|---|---|
| “Docs” | The Docs tab (specification, decisions, documents, discussions) and “Docs branch” disappear; the Docs tools are refused; its agents are no longer told of the spec nor the documents; the comparison to the code, “Plan tickets” and the discussions no longer start. |
| “Shared memory” | The “Shared memory” section of the Team page disappears; `search_memory`, `read_memory`, `write_memory` and `forget_memory` are refused for this project; its agents are no longer told of the memory. The memories stay in `.escouade/memory/`. |
| “Kanban” | The project has agents alone: the Kanban tab, the “Kanban” and “Imported tickets” pages, the scheduled tasks and the tickets’ tools disappear; none of its tickets starts, by the autopilot or by hand; its workflows are no longer followed; a brainstorm no longer proposes tickets. |
| “Launch and browsers” | The “Launch” section, the “Launch” page, “Test” and “Prepare launch”, the launches’ pages and their probes disappear; its agents’ test launches stop; its tickets’ agents are no longer asked for their launch recipe. |

Each row says what the part does, what turning it off changes, and who decides:

- **This device**: your choice, kept on this machine, never in a file (“Chosen on this device”). “Back to the default” forgets it.
- **The repository**: the project’s `.escouade.yml` may propose a default per part (`parts.docs`, `parts.memory`, `parts.kanban`, `parts.launch`, see [.escouade.yml](escouade-yml#parts)). It holds only while this device chose nothing, and the row says so: “Proposed by the repository (.escouade.yml): your choice here goes first.” Your choice holds even when the file changes later.
- **Nobody**: everything is on, as before.
- **The team**, for a team’s project: what it imposes (`enforced`) goes before your choice and greys the switch (“Imposed by the team Acme”); what it recommends (`defaults`) comes after the repository.

A part turned off in [Settings › Features](settings-application) (the Kanban, the Docs space) is off in every project: its row is greyed and says so.

> [!NOTE]
> Turning a part on starts nothing by itself: its background work follows its own settings (the autopilot, the trust given to the commands of `.escouade.yml`…). A cloned repository therefore cannot, through this default, run anything more than what you already allowed, nor lift a protection: it can only propose to turn something off.

## Remote control

| Setting | Effect | Default |
|---|---|---|
| “Remote control for this project’s agents” | Every agent of this project, existing or new (ticket agents included), is reachable from claude.ai and the Claude app. Escouade starts the `claude` process of the active agents, at most 3 at a time; a done or idle agent keeps its remote session, which it gets back with its next message. The session appears on claude.ai as “project · agent” (for a ticket agent, the name comes from the ticket). In Claude Code view, an interface that is already open only picks it up at its next launch. | Off |

To set an agent apart, right-click its card, then “Turn off remote control”. When off, the setting takes remote control away from the agents that had it from this setting, without touching those you turned on by hand or those the global setting still covers.

When “Remote control for all agents” is on on the [“Agents”](settings-claude-code) page, the project’s switch shows on and grayed out, with “On for all projects in Settings › Agents”. The project’s own choice is kept: once the global setting is off, the switch goes back to its state. See [remote control](remote-control).

## Privacy

| Setting | Effect | Default |
|---|---|---|
| “Private project” | The agents of the other projects don’t see it through Escouade’s MCP server: not in the lists, nor by its name, its tickets or its agents. Its own agents see it alone. You, Claude outside Escouade and the app’s views see everything. A lock marks it, on its tile, beside its name in the title bar and in the “Project” row. | Off, or “New projects are private” for a project added |

| “Accounts” (private project) | The accounts of its default harness its agents go to: reserved to it alone (“Stop reserving it”), or shared with other projects, its sessions staying its own (what stays common is said). “Add a reserved account…” and “Reserve Pro to this project” keep everything apart, on top; a reservation that would leave other projects without an account asks first. | — |
| “Shared accounts at the limit” (private project) | When its reserved accounts reach the usage limit, its agents may go on on a shared account (a switch of account, a handover to another harness). Off, they wait for the reset. | Off |

See [private projects](mcp#private-projects) and [an account for a private project](accounts#an-account-for-a-private-project).

### Its files

For a private project, the agents of the other projects neither read nor write its folder, its worktrees, its data in Escouade’s folder (tickets, attached files, conversations) or its harness sessions. Its own agents read none of these for the other projects, nor the rest of Escouade’s folder. Escouade gives these rules to each harness when an agent starts, and the “Privacy” page says, under “Private project”, what each one guarantees:

| Harness | Protection | What is not guaranteed |
|---|---|---|
| Claude Code | Guard: its rules refuse these paths to its file tools and to the commands it recognizes (`cat`, `sed`, `Get-Content`…), even in Bypass mode. | A script that opens a file itself. With its sandbox turned on (macOS, Linux), all its commands are held too; on Windows, [the barrier](#on-windows-the-barrier) holds them. |
| Claude Code (WSL) | Barrier: for a fenced agent, Escouade turns its sandbox on, with no fallback outside it: all its commands are refused these paths, and the interop to `cmd.exe` and `powershell.exe` is closed. | A command your Claude Code settings take out of the sandbox (`excludedCommands`). For its commands, it also cuts the network outside the allowed domains, Unix sockets (Docker, `ssh-agent`), a server it starts (reachable from the sandbox alone) and writing outside the agent’s folder and its repository’s `.git`. Escouade’s MCP server stays reachable, in mirrored networking. It needs `bubblewrap` and `socat` in the distribution: without them, Claude Code doesn’t start. |
| Codex | Barrier: its sandbox refuses these paths to all its commands. | Bypass mode, which has no sandbox. |
| OpenCode | Guard: its rules refuse these paths to its tools and to the commands that name them. | A command that reaches them without naming them: it has no sandbox. |
| Copilot CLI | Guard: Escouade refuses what it asks about these paths right away, without offering it to you. | Bypass mode, where it asks nothing, and the Copilot CLI view, where its requests don’t go through Escouade. |

A guard is a rule of the harness, which a command can get around; a barrier holds for all its commands. On macOS and Linux, a barrier for every harness would take a system account per project: Escouade doesn’t offer it, as the harnesses and their accounts wouldn’t follow; on Windows, [the barrier](#on-windows-the-barrier) holds for Escouade’s harnesses. When you change “Private project”, an agent already running takes its new rules before its next turn: its process starts again, its conversation stays. An agent open in a terminal view takes them at its next launch.

On Windows, a private project’s barrier removes itself: when the project is no longer private, when you remove it from Escouade, when no project is private any more, and at the next start for what changed while Escouade was closed. Escouade removes only what its register says it set: a rule or a label set by you or another program stays. A folder gone or moved is skipped. A file moved into a refused folder from the same drive keeps its former rights: Escouade sets the rule again on the top of each refused folder when an agent starts, and “Repair the barrier”, under “Its files”, sets it again on every refused folder, whole, with its progress.

A harness from a third-party plugin (one whose id doesn’t start with `dev.escouade.`, whether it serves or describes it) can’t guarantee the fence of a private project: while a private project exists on your machine, it isn’t launched in any project, even turned on. The “Harness” menu says so, an agent on one doesn’t start, and making a project private stops the third-party agents of all your projects, at once at rest, at the end of their turn at work. It comes back once no project is private. Escouade’s own harnesses ask you first in a private project (“Turn on”), then keep their fence.

### On Windows: the barrier

On Windows (outside WSL), each fenced agent of an Escouade harness runs behind a barrier of the system, with all it starts (its commands, its tools, its background tasks): a restricted token of your account, at low integrity, that carries the mark of its project. Escouade doesn’t start the agent without it. The “Privacy” page says “Barrier” for a harness only once Escouade has checked that it holds for this project:

| Harness | Under the barrier | What stays a guard or open |
|---|---|---|
| Claude Code (Windows) | Barrier: Windows refuses these paths to all its commands, and it writes only in the agent’s folder, its temporary folder and its account’s folder. | What it keeps itself for every project in its account’s folder (`.claude.json`, `history.jsonl`, `file-history`, `todos`…), refused to its tools only. |
| Codex | Barrier, as Claude Code. It runs without its own sandbox, which Windows doesn’t let it create under the barrier. | On an account shared with other projects, its sessions and its history. A [reserved account](accounts#an-account-for-a-private-project) keeps them apart. |
| OpenCode | Barrier, as Claude Code. | What it keeps itself for every project (`storage`, `log`, `snapshot`, its databases), refused to its tools only. |
| Cursor CLI, Mistral Vibe, Antigravity CLI, Gemini CLI | Barrier, as Claude Code. | Nothing shared by the projects: its configuration folder is the agent’s own. |
| Copilot CLI | Not started: behind the barrier, Windows refuses its network. While a private project exists, a Copilot CLI agent doesn’t start in any project, and says so. | — |

**What it closes.** The other projects’ folders (the project, its worktrees, its agents’ folders), their data in Escouade’s folder, Escouade’s own files (`state.json`, the conversations, the logs): refused to read and to write to all the agent’s commands, even a script that opens a file itself. The processes of the other projects and yours don’t open. Its writes go only where Escouade set a low integrity label: the agent’s folder, its temporary folder (with its npm cache) and its account’s folder. Elsewhere, Windows answers “Access is denied” and the conversation says it is the barrier, and where the agent can write.

**What it leaves.** The clipboard, the network and the windows of your Windows account stay shared; so does what the table calls a guard. The terminals you open yourself in the project stay outside the barrier. A hard link to a refused file (pnpm’s store) keeps its own rights, and a junction points outside the rule. To keep two clients apart, one Windows account (or one computer) per client is still one more separation.

**When “Private project” is turned on.** The page says it once, without a consent of its own: “On Windows, Escouade sets on the projects’ folders a deny rule for the other projects’ agents, and a low integrity label where its agents write.” On a big folder (a repository and its `node_modules`), setting it takes a moment: the page shows its progress. The rest is set when each agent starts.

**When it can’t hold**, the agent isn’t started: on a volume that keeps no access rights (FAT32, exFAT), a network share, a folder of another account, without the launcher `escouade-fence-run.exe` beside Escouade, or for an agent on its harness’s Principal account (your own harness’s folder never gets the low label). The conversation and the page say why, with the gesture: move the project to an NTFS volume, take ownership of it, give the agent an Escouade account, or turn “Private project” off. “Open “Private project””, under the message, leads there.

**A project created as administrator.** A folder created from a window run as administrator belongs to the Administrators group, not to your account. When Escouade itself runs as administrator, the barrier holds there, if an Escouade started normally can still take its rule off. Otherwise, the page says so (“its owner is the Administrators group…”) and offers “Take ownership”: once you agree, your account becomes the folder’s owner; its access rights and what it holds don’t change.

**In a folder’s Security tab.** The properties of a project folder (Security, Advanced) show a denied “Unknown account (S-1-9-…)” entry: it is Escouade’s rule. `S-1-9-…` is the SID of no account: it only exists in the tokens of a project’s agents, derived from its id (`S-1-9-1163084612-0` for the projects that aren’t private). An “OWNER RIGHTS” entry comes with it, which keeps you full control of the folder: the rule never closes your own folder to you, and Escouade checks before setting it that you keep reading, writing and the right to change its permissions.

**Removing it.** Escouade notes each rule and each label it sets in its data folder (`barrier/posed.json`), to remove them when the project is no longer private or is removed, and when Escouade is uninstalled. To remove one by hand: the folder’s Properties, Security, Advanced, the “Unknown account (S-1-9-…)” entry, Remove.

> [!NOTE]
> Follow-up of the 2.2.0 audit: point 1 of SEC-02 (“on Windows, a private project’s fence is an instruction to the harness, which a command gets around”) is closed for Escouade’s harnesses on native Windows, by this barrier. It stays true for what is called a guard above.

In WSL, a fenced Claude Code has its own sandbox, which Escouade turns on (the “Claude Code (WSL)” row above).

## Workflow

Escouade reads the project’s workflow in your harnesses’ files: their commands, skills, subagents and prompts, `PROMPT.md`, the state files and the instructions, with what they include by `@`. On your machine, at no cost.

- **Read by the rules at 10:12**: when it was read, and the files read, folder by folder. **Read again** reads them again.
- **Refine with an agent**: a short agent will read again what the rules found. The button comes in a next version.
- **Read again when files change**: when the window comes back to the front, if a file read changed. Off, only “Read again” reads again.
- **Project workflows**: “Read the workflows” (by default) or “No workflow for this project”, which stops their reading and writing while it is chosen; the section says so, with how to undo it. Shared by the `workflows.enabled` key of `.escouade.yml`. See [having none](workflows#deleting-a-workflow-or-having-none).
- **Found**: the project’s workflows (their number of steps, entries and subagents), the board’s loop of tickets, and the commands alone, which are no workflows. A click chooses the one whose steps you correct.
- **Steps**: rename a step, merge it with the next, remove it, move it (drag its number, or Alt+↑ and Alt+↓ in its name), add the one the reading missed with what tells it (a command, a subagent, a file written). A guessed step, dotted, waits for “Keep” or “Remove”. “This is not a workflow” sets it apart, “Restore” brings it back. Your corrections go before a new reading; one that matches nothing any more is said.
- **Where to keep the workflows’ configuration**: “In the repository” (by default) or “On this machine”, for the workflows of the repository’s configuration. Each workflow says where it is kept: “in the repository” or “on this machine (outside the repository)”; those of your own folders (`~/.claude`, GSD…) always stay on this machine. See [where it is kept](workflows#where-it-is-kept).
- **Delete this workflow**: its file is deleted at once, and reading again does not make it again (a file erased by hand neither). **Deleted** lists them, with “Restore”; one whose source changed is proposed again (“Take back” or “Keep deleted”).
- **Updated by the reading**: a reading found the workflow changed and updated its file (the tooltip says what changed); your corrections stay.
- **From the repository**: a workflow this machine does not read itself, from a teammate’s file; it is shown and followed all the same. “Remove from the repository” deletes its file.
- A file that can’t be read is said under the reading, with its path and the reason.

## Git

| Setting | Effect | Default |
|---|---|---|
| “One worktree per agent” | Keeps each new agent’s changes in its own branch. | Chosen when the project is created (off until you tick it) |
| “Create the worktree at the first message, under the agent’s name” | The first message names the agent, then its branch and its folder take that name before the setup (see [at the first message](worktrees#at-the-first-message)). Off, the worktree is created at once, as agent-N. | On |
| “Starting branch of new worktrees” | The branch a new agent’s worktree starts from, which is also its base (merge, “Integrate”, pull request): “Current branch of the folder”, “Board’s target branch”, or a branch chosen in the picker, local or remote (see [the starting branch](worktrees#the-starting-branch)). “New agent from another branch…” chooses another one for a single agent. | “Current branch of the folder” |
| “Worktrees folder” | Where the project’s agent worktrees go. | Blank: `.claude/worktrees` |
| “Agents’ branch prefix” | The start of a new agent’s branch name: the prefix followed by the agent’s name. Blank, the branch takes the agent’s name alone. | `escouade/` |
| “Tickets’ branch prefix” | The start of a ticket’s branch name, the one its pull request comes from: the prefix followed by the ticket’s key. Blank, the branch takes the key alone. | `ticket/` |
| “Files copied into worktrees” | The project files copied into each new worktree, one pattern per line. | `.env*` |
| “Commit” | Who writes the commits asked for from the files panel. | “Written by the agent” |

Worktrees are explained in [worktrees](worktrees).

### Worktrees folder

You can write a path relative to the project’s folder (`../app-worktrees`, `.worktrees`), a path relative to your home folder (`~/worktrees/app`), or a full path. The quotes that “Copy as path” adds are removed. Left blank, the field means `.claude/worktrees`, as `claude --worktree` does.

Under the field, a line says where the next worktree will go (“The next one:” followed by the path, with `<name>` standing for the agent’s name). Worktrees already created stay where they are. Outside the project, the Claude Code view first asks you to trust each of them.

A folder that is refused replaces that line with a red message, and the folder from before stays:

- the project’s own folder;
- a folder that holds the project’s: pick one beside it (`../app-worktrees`) or in it (`.worktrees`);
- a folder inside a `.git` folder;
- on Windows, a path that is neither relative nor full, such as `D:wt` or `\wt`.

### Branch prefixes

The branch names of agents and tickets are the ones that go to the remote repository with a pull request: the prefixes let you follow a repository’s convention. [Branches](branches) are described separately. Under each field, a line shows the resulting form.

A prefix that wouldn’t give a valid branch name is refused as you type, and the prefix from before stays. These are refused: a space, `..`, `~`, `^`, `:`, `?`, `*`, `[`, `\`, and `@{`; a `-` or a `/` at the start; `//`; a part of the name that starts with `.` or ends with `.lock`.

### Files copied into worktrees

The field is a text area, one pattern per line: `.env*` copies the `.env` files at the root, `**/.env*` those in every folder. Only files git ignores are copied, and they are never committed. Empty lines are ignored.

### Commit

This choice concerns the “Commit…” and “Commit all…” buttons of the files panel, described in [Git](git).

- “Written by the agent”: the agent is asked to commit its changes.
- “Direct, with a suggested message”: Escouade suggests a message, you review it, and you commit yourself.

### Fetch automatically (git fetch)

This project’s background fetch (see [Branches](branches)), for a heavy repository or one behind a VPN:

- “As the general setting” (the default) follows [Every project](#every-project); the general setting is recalled under it, with “General setting…” to open it.
- “Always” fetches it even when the general setting is off; “Never” never fetches it in the background (“Fetch” stays by hand).
- “The project’s own interval” and “The project’s own time limit”: empty, the general setting’s; the same bounds and offered values as it.

These three settings are shared in [.escouade.yml](escouade-yml) (`git.auto_fetch`, `git.fetch_every`, `git.fetch_timeout`). A repository of several projects is fetched as soon as one of them wants it, at the shortest of their intervals and the longest of their time limits.

## Worktrees

This group sets the commands Escouade runs when a project worktree opens, and before it is removed. No command is defined at first.

| Setting | Effect |
|---|---|
| “When a worktree opens” | The setup. The commands run in order, before the agent’s first message: dependencies, generated code… Messages wait for them to finish. |
| “Before a worktree is removed” | The teardown. What the setup created outside the worktree (database, containers…); often nothing. |
| “Leftover worktrees” | “Clean up” deletes the worktrees of archived agents, after their teardown commands, except those holding uncommitted changes or commits neither merged nor pushed, and says what it did. See [worktrees](worktrees#leftover-worktrees). |

Each command is a numbered line.

| Field | Effect |
|---|---|
| “Shell” | The shell that runs it, among those the app detects. A new command takes the first one found. A shell the machine doesn’t have shows with “(not found)”. |
| “Command” | The command line, such as `npm ci`. |
| “Subfolder” | The worktree folder it runs in. Blank: its root. |
| ↑ and ↓ | Move the command up or down. `Alt+↑` and `Alt+↓` (`⌥↑` and `⌥↓` on macOS) do the same from any field of the line. |
| × | Deletes the command. |

“+ Add a command” adds a line to the list. A command whose command line is empty is not saved.

These variables are available: `ESCOUADE_PROJECT_DIR` (the project), `ESCOUADE_WORKTREE_DIR`, `ESCOUADE_BRANCH`, and the ports reserved for a ticket (`ESCOUADE_PORT_BASE`, `ESCOUADE_PORT_END`). A failure is reported in the agent’s conversation.

### Fill in automatically

The “✦ Fill in automatically” button (“Claude is reading the project…” while it works) asks Claude to suggest the commands. It reads the project (manifests, lockfiles, README…) with read-only tools: it changes nothing and runs nothing. Its commands are written for the first shell detected.

The suggestion is shown in full, with each command’s shell and folder, under “Suggested worktree commands”. Read each command in full: once saved, they run on their own, the setup when each new worktree opens and the teardown before it is removed.

- “Replace the commands” puts the suggestion in place of the draft’s two lists.
- “Ignore” throws it away.

Nothing is taken before “Replace”. A message says how many commands are suggested, and how many Claude left out (invisible characters or a line that is too long). When it finds none, it says “Claude found no command to run for this project.”.

## Launch

Launch commands start the project’s servers, watchers, and services. Each one runs in its own terminal, read-only, started from the Launch section of the sidebar. That section’s gear (“Launch commands…”) opens the project’s “Launch” page. When the section is empty, its “Configure” and “✦ Suggest commands” links open it too, the second one also starting the fill-in. See [launch](launch) and [terminals](terminals).

“Open the launches’ pages” says where the page of a ready test or of a launch command opens (see [Browsers](browser)): “In Escouade”, its row of the “Browsers” section (default), or “In the system browser”. A project set before to “In a separate window” opens the browser’s row: the “Pages” window is gone. This choice stays on your machine.

With no command, the group says “No commands yet.”. Each command has four fields.

| Field | Effect |
|---|---|
| “Name” | The name shown in the Launch section, such as “Front”. Required. |
| “Shell” | The shell that runs it. A new command takes the first shell found. |
| “Command” | The command line, such as `npm run dev`. Required. |
| “Subfolder” (blank = project folder) | The folder, under the project’s, it runs in, such as `apps/web`. |

The cross on the right deletes the command, and “+ Add a command” adds one. A command with no name or no command line says so on its row, and the commands from before stay saved.

“✦ Fill in automatically” works as it does for worktrees. Claude reads the project (manifests, scripts, docker-compose, README…) and suggests the commands to run under “Suggested launch commands”, which “Replace the commands” puts in place of the list.

## Setup assistant

“Open the assistant…” replaces the settings with the assistant of the “New project” window, on this project (“Set up <project>”), to review its settings step by step: “Keep the current setup” (the default), “Copy a project’s setup”, “Recommended setup” or “Start from scratch”, then the same steps and checks as when creating a project (see [Add a project](quick-start#add-a-project)). “Save”, in the summary, saves what the assistant set; the rest of the settings’ draft, if there was one, is not saved. Its linked sources and tickets stay its own.

## Danger zone

| Setting | Effect |
|---|---|
| “Close the project” | The “Close the project…” button asks for confirmation, then removes the project from the app: its agents, terminals, and launches stop. Its history (conversations, tickets, settings) is kept: adding a project in the same folder brings it back (see [Closed projects](#closed-projects)). The files and worktrees on disk are not touched. |

The confirmation window has a box “Also erase its history (conversations, tickets, settings)”, unticked by default. Ticked, nothing is kept: the project’s conversations, tickets, and settings are erased for good, and the same folder, added again, starts from scratch.

Closing the project acts right away and takes you back to the settings with the draft as it was.

Closing is refused while an approval of one of the project’s tickets is running (“The ticket DEM-3 is being approved: wait for the end of its approval to close the project.”). Once it has finished, close the project.

## Every project

| Setting | Effect | Default |
| --- | --- | --- |
| “Fetch automatically (git fetch)” | In the background, Escouade fetches every repository that has a remote, one at a time, never asking for credentials: the commits to pull show up by themselves. Each project may say its own. | On |
| “Interval” | Between two fetches of a repository. A free value in minutes, 1 min to 24 h, or an offered one (2, 5, 15, 30 min, 1 h). Out of its bounds, it is brought back to the nearest, and the window says so. | 5 min |
| “Time limit” | Past it, the background fetch is given up, and tried again at the next interval. In seconds, 30 s to 30 min. A “Fetch” by hand keeps its 3 min. | 5 min |
| “Search by meaning” | Downloads the vectors’ model, one for every project of this machine: the [shared memory](shared-memory) and the [docs](docs-space) are then searched by meaning besides the words. Its progress shows, **Cancel** keeps what came (**Resume** goes on), **Delete** removes it. Nothing leaves the machine. | Not downloaded |

## New projects

This group applies to every project: it is there even with no project open.

| Setting | Effect | Default |
|---|---|---|
| “New projects are private” | Each project added is private from the start. Existing ones keep their setting, and a project reopened with its history keeps its own. | Off |

## Closed projects

Until a project has been closed with its history kept, this group doesn’t exist. After that, “Closed projects” lists those projects, from the most recently closed to the oldest, under the note “Their history is kept: adding a project in their folder brings it back.”. Each line gives the project’s color, its name, its folder, the space its history takes on disk (its conversations, its tickets’ images and files, and the files attached to its agents included), and its last activity (“last activity on …”), with two buttons: “Reopen” and “Erase history…”.

“Reopen” opens the “New project” window already on that project’s folder, read right away, with the history found. The history of that line is the one that comes back, even when several closed projects were in the same folder (without “Reopen”, it is the most recently closed one). If you change the path in the window, that history is dropped: the new folder has its own, or none. “Cancel” closes the window without reopening or erasing anything.

A file the app can’t read (damaged, or renamed by hand) still appears in the list, under “Unreadable history”, with its file name (`….json`) and its size. It has no “Reopen”: only “Erase” is offered. After confirmation (“This file, which the app cannot read, is erased for good. The other histories, and the files and worktrees on disk, are not touched.”), it deletes that file, and only that file.

Without going through the list, simply add the project again (the `+` button of the projects rail), in the same folder. It doesn’t matter how you write the path: upper or lower case (on Windows), `/` or `\`, a trailing separator, a short name, a WSL share… all are recognized as the same folder. The “New project” window then says what it found, for example “History found: 12 agents, 34 tickets, last activity on Oct 14, 2026”, fills in the closed project’s name, color, and “One git worktree per agent”, and its button becomes “Reopen project”.

The project comes back as it was:

- its settings, its Kanban, and its commands;
- its agents, with their conversations. No process runs yet: they pick up again at your next message, as after a restart of Escouade. An agent whose worktree has disappeared in the meantime is treated the same way;
- its tickets. A ticket that was “In progress” when you closed the project comes back blocked, with the reason “Project closed during the ticket”: “Resume” restarts it;
- what was waiting in the sync queue with Jira, Trello, GitHub Issues, Linear, ClickUp, GitLab Issues, or Azure Boards: the queue of its tickets is kept while it is closed and goes out again when it is reopened (it is forgotten if the history is erased);
- its [statistics](stats), which get its name back.

The accounts that were reserved to it (“Reserved to projects”) didn’t move while it was closed: see [the Claude accounts](accounts#reserved-to-projects). The project’s “Preferred account” goes back to “Automatic” if its account no longer exists.

Reopening is not creating a project: the window doesn’t offer a first agent, since the project’s own come back.

The “Start from a blank project” switch (“The history stays in Settings › All projects, where you can erase it.”) creates a new project in that folder instead, without the earlier agents and tickets. The old history stays under “Closed projects”: nothing is erased unless you ask.

“Erase history…” asks for confirmation (“Its conversations, tickets, and settings are erased for good. The files and worktrees on disk are not touched.”), then deletes the kept conversations, tickets, and settings of that project. The same folder, added afterwards, has no history to find.

> [!NOTE]
> A project closed before this version has already lost its history: there is nothing to get back for it.

## Shared memory

The “Shared memory” group lists what the project’s agents noted in its [shared memory](shared-memory): each memory, its kind and its description; a click shows its text. “Forget”, then “Confirm forgetting”, deletes its file from `.escouade/memory/`.

## The project’s other settings

A project’s links to Jira, Trello, GitHub Issues, Linear, ClickUp, GitLab Issues, and Azure Boards are set on its [“Imported tickets”](settings-integrations) page. Its Kanban (autopilot, agents, approval) is set on its [“Kanban”](settings-board) page.

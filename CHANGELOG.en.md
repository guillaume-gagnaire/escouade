# Changelog

Escouade's visible changes, version by version, in English. The notes of each GitHub release and the English Discord channel take the section of its version; the French notes, those of the in-app update included, are in [CHANGELOG.md](CHANGELOG.md), which also holds the versions before 1.8.2.

To write an entry: one or two short sentences, for a human reader. What they can now see or do, and why it helps; the details (edge cases, settings, file names, tools, ticket numbers) go in the documentation, not here. Each entry of CHANGELOG.md has its English one here, under the same version and the same heading (`## [Unreleased]` for `## [Non publié]`). A beta has its own section, made when it goes out by `scripts/version.mjs`, with what came since the one before; the final version gathers them into one.

## [Unreleased]

## [2.3.0-beta.33] — 2026-12-28

- Voices: the French voice Fuze is no longer offered, as its model declares no license. If you had chosen it, the conversation goes back to Siwis, the default voice; Settings › Voice offers others.
- Voices: eight English voices (Alan, Amy, Jenny, Arctic, Danny and Kusal) are no longer offered, as the license of their recordings is not clear. If you had chosen one, the conversation goes back to LJSpeech, the default voice.
- Voices: Escouade only offers the voices of a list kept by hand, which each one enters once checked; the automatic survey of a catalog is removed from the repository. The Fortune voices, never offered, are gone with it, at the request of the person whose voice it is.
- Linux: zbus 5.19.1 fixes the advisory RUSTSEC-2026-0724: an unexpected D-Bus message from another program could cut Escouade’s notifications off.

## [2.3.0-beta.32] — 2026-12-24

- macOS: when the graphics card hangs, Escouade draws its window again, which could stay partly blank on an Intel Mac. “Redraw Window”, in the View menu and the palette (Cmd+K), does it by hand too. Its effect on the Macs concerned is still to be confirmed: tell us if your window still goes blank.
- Android Auto: calling an agent no longer crashes the app when the microphone isn’t allowed. Turning on Car mode asks for it, and both the app and the car say what to do when it’s missing.
- Android Auto: until the car’s Bluetooth is connected, the call plays on the phone’s speaker, then moves to the car. The grid also says who the lead is: “Lead · working”.
- In the car, a short sound tells you your sentence was heard as soon as you stop speaking, then a very soft one comes back while the agent thinks; the voice no longer says “On it”.

## [2.3.0-beta.31] — 2026-12-22

- A project whose second git repository was deleted is a project of one repository again: it can be sent to a server again, instead of being refused as a project of several repositories. Thanks to @OshOEz (#81).

## [2.3.0-beta.30] — 2026-12-22

- Keeping the cache warm: each harness’s plugin says whether it can and how; the settings are in that harness’s card, and “Don’t keep warm” only shows in an agent’s menu when it is on for it. Codex does not offer it: a copy of its conversation does not read the agent’s cache.
- With several accounts, an account that just hit its usage limit no longer becomes the status bar’s current account again because of a quota reading taken just before: new agents no longer go back to it.

## [2.3.0-beta.29] — 2026-12-21

- Escouade can keep the cache of resting Claude Code agents warm: a little before it expires, it reads their context again in a throwaway copy of the conversation, and their next message costs far less. Off by default, it is turned on in Settings › Accounts and harnesses › Claude Code, with a duration and a quota ceiling; the thermometer says when the agent was warmed up.

## [2.3.0-beta.28] — 2026-12-21

- Polish: drop-down menus now look like the app’s fields everywhere, with a chevron in the theme’s colours, in dark and light alike. In Settings › Servers, the “Connected” pill no longer has a yellow background, and the line of a server whose version is unknown no longer says “Escouade ?”.
- On store.escouade.dev, a plugin in Rust compiles again after Debian’s security update of bubblewrap, and its sandbox still has no `/proc`.

## [2.3.0-beta.27] — 2026-12-20

- Servers: a new server, team or run, can be claimed with its setup key, a UUID set in ESCOUADE_SETUP_KEY when deploying; Escouade asks for it when the server waits for its setup, and proves it without ever sending it.
- Claiming a server: the claim code’s help no longer assumes the server runs on Coolify; it says to open its log where it runs, with Coolify, Docker and systemd as examples.

## [2.3.0-beta.26] — 2026-12-19

- Private project, on Windows: what the app runs with git in a fenced agent’s folder (its files’ state, its commits, the validation of its ticket) runs behind its barrier, and a push or a fetch runs nothing its repository asks for.
- Security, Claude Code: in Plan and Auto, every Escouade tool that acts (approve, delete, start, stop, answer for you…) waits for your answer on a card, except for the squad lead you chose for the project; reads still go through without one.
- Security, team server: on a new server, a stranger’s wrong tries no longer block the owner’s claim code.
- Security, servers: when a device leaves of itself, the other computers are told, with the devices paired from it that remain and the gesture to remove them.
- Security and dependencies: wasmtime 51.0.2, which runs the plugins, fixes a flaw through which a plugin could bring the app down; and the fixes of rmcp (Escouade’s MCP server), tokio, serde, hyper and others, in the app as in the plugins.
- Security: before trusting a repository’s agent settings, you see harness by harness what would start under your account (hooks, MCP servers, variables), and you’re asked again when a `git pull` changes these files.
- Plugins: compiling a plugin in Rust now takes its own package alone. A plugin that declares a workspace with other packages is refused, and every package compiled goes through the reviewed list of native code.
- Security: a server serving its own https certificate, and the connectors' entry, stay reachable when open connections say nothing: the oldest one waiting is closed for the newest, and one address only holds a small share.
- Security, browsers: a click, text, choice or key an agent makes in a browser happens only if the page is still on the origin that was checked, and “Take over” also stops a gesture whose cursor is already gliding; a page that went elsewhere in between gets none of it.
- Security, OpenCode: in Ask, Accept edits and Plan, every Escouade tool an OpenCode agent calls waits for your answer on a card that names it with its arguments; until now, they all went through without asking.
- Security, Codex: in Ask, Accept edits and Plan, every Escouade tool a Codex agent calls waits for your answer on a card that names it with its arguments; until now, most went through without asking.
- Security: a cloned or opened repository with its own agent settings (hooks, MCP servers, variables) no longer runs them without your trust; Claude Code and Vibe agents start without them, the other harnesses wait for it, a band says so, and the choice stays in Settings › Projects › Team. The mode and harness of its .escouade.yml wait for the same trust, and the API address is never taken from a repository.
- Security: the app installs an update only if its signature names the version announced and the file downloaded; another program signed by Escouade, such as a server or the connector, is never taken for it any more.
- Security: an image an agent’s message shows by a path to another machine (a network share) stays text, and a file sent by such a path is not read. Windows would have reached that machine with your identity, without a click.
- Plugins: starting a plugin gets the same time as one of its turns, and its tables and memories are bounded along with its memory; past them, it is stopped without holding on to a processor or the app’s memory.
- Security: only the squad lead chosen for a project approves, sends back, resumes, unblocks or deletes its tickets and sets its Kanban; any other agent is refused and the gesture stays yours. An agent no longer pauses or deletes a scheduled task outside its own project.
- Security, under Windows: a program placed at the root of a project can no longer stand in for the system’s one that an agent, a terminal or a tool started by Escouade calls by its name (`node`, for instance). Escouade only takes those of the `PATH`.
- Security, servers: a device that leaves of itself stays in Settings › Devices as long as devices paired from it remain, and removing it removes them; a new server’s claim code is no longer blocked by someone else’s tries, the page served over https asks for https on the next visits, and a phone only browses its home folder and the projects.
- Security: an agent now writes only in its own project; in another one it reads but makes, starts, writes and stops nothing, unless it is the squad lead you chose for that project. The lead of a project may only write a message, signed with its project, to the lead of another project.
- Security: only Escouade’s windows, on its own pages, reach its commands; an agent’s or a browser’s page is refused on two independent grounds, on macOS and Linux too, and can no longer tell which editor extensions are installed.
- Claude Code, an agent’s terminal view: a finished command no longer shows as “interrupted” when the end of the turn arrived before its result.

## [2.3.0-beta.25] — 2026-12-17

- Breaking, for whoever hosts a team server installed before 2.3.0-beta.23: the app no longer opens it. Before updating the app, use “Bring back home” on each shared project, then install the server again on an empty volume, claim it from Settings › Servers and share again.
- Breaking, for a team created with 2.3.0-beta.24 or earlier: it keeps its members and its invitation links, but nobody joins it with a code any more. To have one, create a new team; update all its devices together.
- Team: a project proposed by a member stays in “Your turn” while the team is being read, and “Accept” no longer answers “It was already settled elsewhere” when the server is slow.
- Team: a team server open to the Internet bounds the accounts, requests to join and teams a stranger can create, and the app says when to try again. Its host can raise these bounds, for instance for an office behind a single address.
- Team: with the team code, you see the team, give your name and a word, and ask to enter. An administrator lets you in with one click from “Your turn” or Members; the server reads neither the name nor the word, and cannot forge a request.
- Team: if “Verify each arrival” is on, the newcomer sends six words that the administrator finds among three suites. You can also refuse, block an account, or refuse at once every request made with the old code; the phone can only refuse.
- Servers: “Install a server”, in Settings › Servers, deploys a team server or an execution server on your Coolify, shows each step and claims it for you, without a console. Coolify’s token stays in the keychain and is forgotten in one click.
- Security: before a `git add` or `git commit` accepted on its own, a new or changed git hook (husky, pre-commit, `core.fsmonitor`…) asks once, then goes until it next changes. A repository slipped into the worktree asks too. Thanks to @OshOEz (#71).
- Security: Gemini CLI, Vibe, Grok Build, Cursor and ACP agents always ask before writing into an agent’s settings folder (`.gemini`, `.vibe`, `.claude`, `.husky`…), even in “Auto edits”. Thanks to @OshOEz (#71).
- Security: Copilot CLI and Antigravity CLI also ask before writing into an agent’s settings folder, even in “Auto edits” and, for Copilot, after “For this session”.
- Security: Claude Code and OpenCode ask before writing into any agent’s settings folder, even in “Auto edits”, and so does Copilot for a command already allowed “For this session”.
- Security: a ticket that came through a file of the repository, or whose text changed outside Escouade, waits for “Accept” before the autopilot starts it. Thanks to @OshOEz (#71).
- Security: an agent on a fork’s PR starts without its setup nor `.env` files. “Run the setup (code by …)” runs them when you decide. Thanks to @OshOEz (#71).
- Private project on Windows: Codex no longer asks for every command. Those of the project’s list (tests, build, git readings) go through, and “Always allow” adds the start of another one to it. Thanks to @OshOEz (#71).
- Servers: a server once taken stays taken, even with no device left. Its owner takes it back by setting another `ESCOUADE_OWNER` key. Thanks to @OshOEz (#71).
- Team: a snapshot carries each device’s signed operations, and a snapshot from before is put aside for the journal. A project whose journal was already pruned can therefore no longer be read on a new device. Thanks to @OshOEz (#71).
- Security: about ten more hardenings with no change in use: the app’s git, the Windows barrier, driven browsers, servers, the team and the build of plugins. Thanks to @OshOEz (#71).
- Team: a team is created from Settings › Servers in three steps: its name, its recovery key, its code. The server no longer has to hand out a token: its owner chooses who may create teams, and how many.
- Team: in Members, “Leave” takes all your devices out of a team, and an administrator can erase it from the server by typing its name. The copies stay on each computer until you remove them.
- Codex: the cache temperature now also prices the savings and a cold message on GPT-6.3 Astra, GPT-6.2 Sol, GPT-6.2 Astra and GPT-6.1 Terra; GPT-5.6 Sol is back at its listed price.
- Team server: “Manage the server”, in Settings › Servers, replaces the console. The owner and the operators set the quotas, follow the teams, update the server and renew its certificate, which each device follows without a question.
- Team server: the owner backs the server up into a file on their computer and restores it on a new server. Members find it again on their own, once an administrator of their team is back on it.
- Team: a team is recovered without a token to copy. The request reaches the operator’s “Your turn”, who grants it after comparing a code; the 24 words stay the only key.
- Team: when a team’s space is full, an administrator can still take someone out of it.
- Team: the invitations of an administrator who was removed, made a member again or left stop working at once. Those from before this version still waiting stop with them: just make them again.
- Team server: a device’s sign-in no longer depends on what others ask of the server.
- Team server: slow or silent connections no longer use up its memory, and a device that falls behind reads again what it missed, without losing anything.
- Team: when an entry blocks the team, an administrator asks the operator to remove it from the alert, and the server’s audit key is recorded from Administration › Journal.
- Team: a message or a change sent just as a teammate reconnects reaches them at once, instead of waiting for the next reading. Letting someone in, passing an agent to a teammate, cancelling that passage or taking it no longer fails when the server asks the device to wait a moment.
- Team: joining with a code checks that the administrator who lets you in was appointed, signature after signature, from the founder on, and the six words are always asked when the code gives the administrator role. Think of “New code” when an administrator leaves.
- Team: the code’s link says which team it is for, and the app refuses any other before sending anything. If you type the code, it asks you to compare the team’s six words; a link copied from an earlier beta must be asked for again.
- Team: an administrator can remove someone from Members, with all their devices and nobody else’s. The removal only shows as done once the server’s list has been read again, and the team code is replaced in the same gesture unless you untick it. A code that gives the administrator role now always expires.
- Team: a team server’s metrics stay bounded in size, even when a stranger sends requests with made-up methods. Before, each one added a line.
- Accounts: the “Account” chip changes an agent’s account in the middle of a conversation, at once when it is at rest, else at the end of its turn. An account chosen by hand is no longer left by “Change accounts at” before its 5-hour window resets, and an agent can do it with the `switch_agent_account` tool. Thanks to @OshOEz (#72).
- Team: recovering a team first shows the date of the state found, its members and their devices. Those you remove leave before anything new is written, and those this computer knew had left are already ticked; canceling writes nothing.
- Team: when a server goes back to an older state, the alert asks whether it was restored and leads to the recovery, without removing the team from the computer.
- Security: a team server keeps its memory and its speed when a team has written a lot. Reading a long journal no longer slows down the server’s other teams.
- Teams: “Add a device to my account” gives no right before the six words are compared. A device refused, given up or out of time leaves the account at once; if the server does not answer, Escouade says so and tries again, even after a restart. The team server and the app must both be updated to add a device.
- Teams: “Join my account with a code” is also there on a computer that has no server yet.
- Servers: Escouade no longer follows a server’s redirects. “Add a server” says where the address sends, so that you give the server’s own.
- Servers: if the file of fingerprints cannot be read, Escouade no longer connects to servers without a proof and offers to prove them again, in Settings › Servers or “Add a server”.
- Security: “Install a server” draws a claim key for each installation, and the answers of a server not known yet are bounded. Recovering a team and making its recovery key again are done on the desktop only.
- Startup: if an antivirus or a backup holds your settings or your projects for a moment, Escouade waits instead of starting from scratch. If they stay unreadable, it does not start, writes nothing over them, and tells you which files to free.
- Team: a cut connection or a proxy that loses an answer at the wrong moment no longer cuts your computer off from the team, nor stops the team. A removal, a role or an entry left without an answer finishes on its own, even after the app restarts.

## [2.3.0-beta.24] — 2026-12-13

- Servers: Settings › Servers shows the team servers, each with its teams, your pending requests, “Create a team” and “Join with a code”, then the execution servers. The “Teams” window moved there, and creating a team no longer asks for a token.
- Team: an administrator creates a sixteen-character team code in Members, to copy as an invitation or a link, renew, disable or let expire; the server only sees a fingerprint of it, and the code alone lets nobody in. “Verify each arrival”, off by default, is set in Settings.
- Team: “Add a device to my account”, in Settings › Servers, brings a new device into all your teams on the server with one code and six words, and hands it your servers’ fingerprints. Removing a device from the account takes it out of all your teams.

## [2.3.0-beta.23] — 2026-12-13

- Servers: the screen of a server to add again or out of reach is in the language chosen on this computer, even on a system in another language.
- Team server: a new server is taken from Escouade, in “Add a server”, without a console: by the key set in its configuration (`ESCOUADE_OWNER`) or by the code in its log, the claim bound to its certificate. Its owner names operators, who decide who creates teams and the quotas, and can suspend or erase a team without ever reading its content.
- Servers: SSH is no longer supported to reach a server. A server known by SSH says so and is added again by its https address in one click; the SSH keys for Git do not change.
- Team server: one server now holds several teams, each closed to the others. This breaks compatibility for whoever hosts a team server: it refuses earlier versions of Escouade and does not take its old database back, so export your teams first and start from an empty volume; the `init` command is gone.
- Team: a device joins several teams of the same server with one account and one connection, each team keeping its own keys, tile and projects. An earlier team server is refused with a note that its administrator must reinstall it, and an earlier team left on the computer only offers to remove it.
- Team settings: a version typed before the screen finished loading is no longer erased.
- Servers: removing a space, or “Forget this server”, now revokes this computer alone; the devices paired from it stay paired, and the confirmation names them. Moving from an old connection to a server to a new one no longer locks you out.

## [2.3.0-beta.22] — 2026-12-12

- Servers: a server’s Private network settings show the `extra_hosts` lines to paste into its Compose for the names on the loopback, and say whether they are on; no need for Coolify’s terminal to get them.

## [2.3.0-beta.21] — 2026-12-12

- Servers: an execution server now opens by its https address, with no SSH account on its machine: this computer shows itself by its key, and no token crosses the network. A server taken already pairs with its owner’s code, and “Renew the certificate” is in the space’s settings; the servers known by SSH work as before.

## [2.3.0-beta.20] — 2026-12-11

- Agents: right-click an agent to make it squad lead, or to remove that role, without going through the project’s settings.
- Servers: a new execution server is now taken without a console. “Add a server” gives the line that names this computer in its configuration, or takes the code its log shows; the pairing code and the phone’s QR code carry its certificate’s fingerprint, checked before anything is sent.

## [2.3.0-beta.19] — 2026-12-11

- Servers: “Add a server” now has a single field, the server’s address. Escouade tells on its own whether it is a team server or an execution server, without sending anything secret, and says clearly what is wrong and what to do. Servers are no longer added over SSH; those already known that way work as before.
- Team: “Bring back home” puts a shared project back in its folder, tickets, spec, decisions, documents and memory included, and makes its Kanban local again, without changing anything on the team server. Do it before moving to a new team server.
- Servers: both kinds of servers now speak https by default, with a certificate of their own when nothing holds TLS in front of them. Escouade trusts it only after a proof of its fingerprint, follows on its own a certificate the server renewed, and refuses an http address other than this computer's.
- Team: a new version of Escouade still works with an older team server as long as they share the protocol; otherwise the window says which one to update, and a feature the server doesn't have yet says it waits for its update instead of failing with an error.
- Servers: with a server that predates compatibility by protocol, Escouade now clearly says the server needs updating, once and for all, never this computer.
- Servers: on an older server, a ticket’s “What changes” no longer shows an error for the spec that server cannot read.

## [2.3.0-beta.18] — 2026-12-11

- Kanban: a ticket whose agent finished normally is no longer blocked with “Error:” followed by its own reply when Claude Code flags the turn an error with no cause. A real error still blocks, with its cause as the reason, such as actions auto mode could not check and that did not run.
- On Windows, a PowerShell terminal opened while the machine is busy no longer stays blank for good: its prompt always shows.

## [2.3.0-beta.17] — 2026-12-10

- Data: 2.3.0-beta.16 couldn't read the state written by the betas before it and took back an old copy (often the one from November 28): your projects, tickets and agents seemed to go back in time. Your state set aside takes back its place at startup, and what you did since is kept beside it.

## [2.3.0-beta.16] — 2026-12-10

- Docs: the Docs tab is gone. The spec and decisions stay files of the repository’s `.escouade/`, kept up to date by the agents: find them with `Ctrl+K`, and read why a ticket changed things in “What changes”, when you approve it. On first launch, the spec of a docs branch or of the team server is copied once into the repository, overwriting and committing nothing.
- Plugins: the first call to a plugin that is starting, on a slow machine or right after an update, no longer fails for want of an answer in time (opening Grok's view, reading its models): its delay no longer counts the start.

## [2.3.0-beta.15] — 2026-12-09

- Mobile app: the app takes on the style of the desktop app. What waits for you comes first, on amber, with its counts under the title; agents are sorted into three groups; a conversation reads like a log; the Kanban shows its columns as a board. A conversation and the Kanban take their project's colour.
- Mobile app: the screens of the “+” (new project, agent, ticket), Settings and a space's screen take on that style too, with one filled button per screen.
- Mobile app: pairing, the screen of a revoked space, the sheets (renders, PDF, command, projects), the turn review and the band of a cut space take the desktop app’s style. A space that is unreachable, refused or revoked reads at a glance, its state written in colour.
- Under Android Auto, the list looks like Escouade: the Overseer and the squad leads in large circles on top, then each agent with its ticket's title, the ticket's number in its project's colour, and an amber dot when it waits for you, a green one when it works. That face is the call's too.
- In the car: while the agent works, you can keep talking to it. Each sentence is added to its messages, a short sound tells you it was taken, and the voice tells you when it goes on with what you added.

## [2.3.0-beta.14] — 2026-12-08

- Mobile app: the phone's settings have their own tab, “Settings”: your spaces and their state, each one's Car mode, pairing another computer, and the version. The “+” is now only for creating.
- Escouade in the car, on Android: under Android Auto, the car's screen lists your agents as contacts, in your spaces with car mode on: the Overseer, the squad leads, then those waiting for you, at work or at rest. Tap one to call it: a real call, hung up from the car or the phone, one at a time. It ships on the Play Store's closed testing track, until Google opens calling to everyone.
- The mobile app and a remote client are no longer refused at each update of the computer: only an incompatible version of their protocol is, and what the computer cannot do yet is hidden instead of failing.

## [2.3.0-beta.13] — 2026-12-08

- Grok Build: moving a running agent from Bypass or Accept edits to Ask now starts it again at once without the rights of its former mode, on the same conversation; before, it went on asking nothing until its next start.
- Grok Build: once its plugin is turned off from the phone or the remote API, it is no longer offered nor started by the autopilot, even before the window refreshes.
- On Windows, a secret Escouade keeps in the Credential Manager is no longer lost when two of its processes write to it at the same time.

## [2.3.0-beta.12] — 2026-12-07

- With many agents and long conversations, the window no longer lags and uses almost no CPU at rest, and the state is no longer rewritten to disk for nothing. On Linux without a usable graphics card (WSL in particular), it uses far less.
- On Linux and macOS, each notification sound left a dead (zombie) process behind until Escouade closed: it is now reaped as soon as the sound ends.
- Grok Build: when a turn ends, the agent’s context fill and its cache’s temperature are those of that turn, no longer those of the turn before.
- First launch: your first agent’s answer shows live in the frame again. Its work under way stays open there, while it is folded by default in conversations.
- Mobile app: a long conversation finally opens on the phone. It only receives what it shows, the latest messages first, and “Read earlier ones” loads the rest; before, the computer sent it tens of megabytes at once and the connection dropped over and over.
- Mobile app: the pairing QR code’s text, which carries the phone’s private key, no longer shows in the system’s logs, even in a development build of the app. Calls between the interface and the native side are never logged any more.
- Grok Build: its questions show as a question card and your answer goes back to it; in Plan mode, its plan shows as the « Plan à approuver » card, which you accept or send back with your note.
- Phone access: pairing failed at once with beta 11, on Wi-Fi as on 4G. The computer now takes the phone as it is already installed, and the next mobile app names the computer by its own address.
- Docs turned off: no agent, even one made before the switch, is told any more to follow the spec through tools it no longer has. Its instructions are worked out again at each start.
- Grok Build: “Ask” now shows a card for each write and each command of Grok, and “Accept edits” lets only its writes in the repository through without asking. Grok no longer takes the Auto mode of Claude Code’s settings, which approved in your place.
- Grok Build: an account’s card shows its plan’s gauge for the month (the share used, when it resets) instead of a link to grok.com, and each agent tells how full its context is.
- Vibe view: a new agent’s first message is no longer lost when Mistral Vibe opens the rest of its journal before Escouade has read the end of the turn; the conversation shows it and the agent goes to “Done”.
- A plugin's journal: a line read while it is written no longer shows empty, and a webhook's or a command's line is no longer lost when the plugin changes during the call (an update, a permission, its development folder read again).

## [2.3.0-beta.11] — 2026-12-07

- Phone access: the box is found by UPnP even on a PC with several network cards (WSL, Hyper-V), and NAT-PMP talks to the real gateway. When nothing answers, the error says which address the search left from, and Settings › Phone shows each phone’s last contact.
- Server mode: with no terminal, a server joins a team as a machine, with an administrator’s code and the six words to compare. Its team’s Overseer turns on, off or stops from its space’s Settings.
- Conversation: "Work" blocks stay folded by default, even while the agent works; folded under way, their line says what it is doing right now. A block you open or fold stays as you left it.
- For contributors: the code is reformatted by Prettier 3.10.1. A branch opened before this change must be reformatted before it is merged.
- Live review: the eye of a conversation opens the editor beside it, which follows the agent and shows each file it writes as a diff. You keep or refuse each block there, before or after it is written; a refused block is undone on the disk and the agent reads why, without stopping its turn.
- Escouade in the car, on iPhone: under CarPlay, the car's screen lists your running agents, the Overseer first, with no message text. Tap one to call it and talk to it; "Stop" cuts its answer short, "Hang up" goes back to the list. It waits for Apple's approval and the app's "Car mode" switch.
- Security: serde_json 1.0.157 fixes two flaws published on December 7 (RUSTSEC-2026-0649, RUSTSEC-2026-0650): a malicious JSON could go through unchecked, or overflow the stack while being read.

## [2.3.0-beta.10] — 2026-12-06

- Team server: a member proposes their project to the team from the “Share” bubble (“Propose to” and the team’s name); the bubble then says whether the proposal waits, was accepted or refused, with the reason.
- The team’s documentation follows the 2.3 journey: share, propose, the team’s window and its tile, invite, with screenshots of the app in light and dark.
- After a crash, a power cut or a forced stop of Escouade, each agent that was working goes on by itself at launch, one at a time, on its session, the Overseer included: it’s told what ran in the background and the lost question. A notice tells of the stop and who went on, with “Resume” when nothing went on by itself (setting off, crash loop); a server does the same.
- Server mode: a backup is restored from your computer, without a terminal, on a new server. Settings › General of the space › “Restore a backup…”: the server checks the archive, writes it apart, then restarts on it, keeping its state of before until it has started well.
- Private project, on Windows: the barrier now also holds for a file hard-linked between two projects (a pnpm store, for example); before, one project’s rule could erase the other’s on that file. An attack bench checks it on every Windows CI run. A file moved into a private project from a folder with “old-style” permissions (the root of a drive) takes the rule again too.
- Developing Escouade on Windows: the tests and dev builds listen on the loopback alone, and Windows Firewall no longer asks to “Allow access” for every test binary. The installed app asks only for what you turn on: the phone’s private network, or server mode open to the network.
- Gitea and Forgejo (Codeberg included): a PR’s view shows its description, commits, files and threads; you comment on a line, reopen a thread and publish your review as one review of Gitea, remarks on their lines and verdict included. What an instance can’t do, Escouade says, with the version it would take.
- Removing a Claude Code account can also send its folder to the Trash and remove its sign-in from the keychain (ticked by default): no more forgotten folders on the disk. The machine’s account is never touched. Thanks to @OshOEz (#69).
- Private project, on Windows: Settings › Privacy says “Barrier” for each Escouade harness once the barrier holds for the project, with what stays a guard, and shows its progress when you turn “Private project” on. A conversation says, with the gesture, why an agent isn’t started or that a tool wrote outside its folders.
- Team server: the team’s texts are shorter, in the “Share” bubble, the team’s window and its lines in “Your turn”. Each says the gesture and what follows.
- Escouade in the car: your computer or your server now runs a call's voice itself, with no window open. It hears you through Whisper or your online service, passes it to the agent, and speaks its answer through Piper or your online voice. On a server, Settings › Voice sets a service's key there, never on the phone; the sound is kept nowhere.
- Private project, on Windows: the barrier removes itself when a project is no longer private or is removed, and at uninstall, without touching what Escouade didn’t set. A file moved into a refused folder takes its rule again when an agent starts, and “Repair the barrier” sets it again on every folder.
- Server mode: the server is backed up from your computer, without stopping it or opening a terminal. Settings › General of the server’s space › “Back up…”: the archive reaches your computer, encrypted with a passphrase that never leaves it, and nothing of it stays on the server. “Open a backup…” opens it again to restore it.
- Security, browser client: the pairing screen, `install.sh` and the docs say what the page's local port risks: another program served on that port, before or after, acts as this browser as long as one of its pages stays open or cached. `install.sh` proposes an uncommon port, to keep to Escouade alone; after lending it, “Forget this server”, then pair again.
- Bitbucket: a PR’s view shows its description, commits, files and threads; you comment on a line, reopen a thread and publish your review or an agent’s, remarks on their lines.
- Security: `install.sh --system` no longer does anything as root in the service account’s folder: it copies the program there as that account, asks a local archive its version as `nobody`, and `/usr/local/bin/escouade-server` refuses root and says `sudo -u escouade -H escouade-server …`.
- Kanban: cards are folded by default. A thin bar tells the criteria met (“3/5”) in place of their list, the agent’s line stays, and a chevron unfolds a card; the “Cards” menu unfolds or folds them all, and turns this default off.
- Security: a page of another site open in the same browser can no longer hold up the browser client’s pairing by opening refused connections to your server. Only wrong codes, proofs and tokens still count as tries, which stay bounded.
- Documentation: the site’s “The browser client” page tells everything about Escouade in a browser: turning it on, opening it through the SSH tunnel or behind an HTTPS proxy (with a Caddy example and its risks), pairing it, forgetting it, what works differently than in the app, and troubleshooting.
- Team server: “Invite” opens from the “Share” bubble and the Members tab. You choose the role, the projects and the expiry (72 h by default), copy the link, and the team’s six words show large, to say aloud. The request to join waits in Members and in “Your turn”: “Let in” or “Refuse”. Once in, the guest can reach the chosen projects.
- Team server: the team has its own window, opened from its tile in the rail, whose badge counts the requests to join. Its tabs show the members and their devices (an administrator changes a role there), the projects, the settings in words with their reason and author, and, to administrators alone, the costs, the log and the circuit breaker. “Advanced” no longer speaks of the team.
- Team server: the app knows each member of the team, their name, their role and their devices (desktop, phone or server) with the day each was last seen, and an administrator changes a role. The last administrator keeps theirs, and the app says why.
- Security: running `install.sh --system` again never runs the installed program as root: it belongs to the service’s account, and its version is now asked as that account, like its other commands.
- Security: a computer that reaches its server through its socket keeps it while the server restarts or updates, instead of moving to its port, which another account of the machine could hold; it moves to the port only when the server says it runs there.
- Team server: a “Share” button in the title bar, for the open project. Its bubble says what goes and what stays, shows the detail (the four steps, the repository’s address, what is poured, who has access), ticks them off one by one and resumes a share that stopped. Then the button shows the team and its members’ faces, the project’s tile its plate, and the bubble what is left to you: commit `.escouade.yml`, take `.escouade/tickets/` out of the repository, invite someone.
- Buttons now follow one scale across the app: the same height, font and corners for a button, an icon button and a segmented choice side by side. In a conversation’s header, “Open a PR” is no longer bigger than “Escouade | terminal”.
- Team server: your own Overseer lives alongside the team’s. It sees « Taken by the team’s Overseer (machine build-1) », acts on your tickets alone and writes nothing in the thread. When another machine takes over the lease, it reads the thread from the last message handled, launches nothing that runs elsewhere and offers an interrupted ticket to whoever held it.
- The app’s and the plugins’ Rust dependencies are updated (notify, rusqlite, tokenizers, espeak-ng, sha2, base64, parking_lot, dirs), with nothing to see.
- Grok Build, SpaceXAI’s `grok` CLI that follows Cursor CLI, becomes a harness of Escouade through its plugin: its agents sign in with the chosen account, get Escouade’s MCP server, follow the four modes and the effort, and Grok can write the texts. Its agents carry neither its automatic update nor the MCP servers and hooks written for Claude Code and Cursor.
- Grok Build has its terminal view: its interface resumes the agent’s session, and Escouade follows it as its conversation. Its accounts are added from Settings › Accounts and harnesses, signed in by `grok login` or by an xAI API key, with each account’s models and a link to its usage on grok.com.
- Server mode: no more terminal after the setup. From your computer, the server space’s Settings show its state and log, create a code for a new device and remove a device, each gesture confirmed and logged. When a new image is out, Escouade gives the gesture that takes it: Coolify’s button, or `docker compose pull && docker compose up -d`.
- Plugins run on wasmtime 51.0.1, with its security fixes, those published on December 4 included; their limits and sandbox are unchanged, and their precompiled modules are made again once after the update.
- The app moves to Tauri 2.13 and its updater to 2.14, which checks an update’s signature again right before installing it. On Linux, it follows Tauri’s new GTK stack, and the browsers’ pages are placed there by Tauri itself.
- GitLab: an MR’s view shows its description, commits, files and threads; you comment on a line, reopen a thread and publish your review or an agent’s, remarks on their lines, then your approval.
- Dependencies up to date: ONNX Runtime for Rust (ort 2.0.0-rc.15), which gives the local voice its speech and computes the memory’s vectors, and the fixes of rmcp, hyper, zip and others. On Linux and Intel Macs, the local voice still loads the ONNX Runtime 1.23.2 shipped with the app.
- Team server: sharing a project with the team takes one gesture in the core. A preview gives the address read from the remotes, what goes, how many members there are and what stops it; then the four steps run one after the other and resume where they stopped. The window’s “Share” button follows.
- Team server: a member proposes a whole project to the team, and nothing goes before it is accepted. The proposal reaches the administrators’ “Your turn” box with its preview: “Accept”, “Restrict access…” or “Refuse”, with a reason. Accepted, the member’s device shares the project on its own; refused, they read why.
- Harness plugins: a harness described by ACP that asks for a sign-in (as Grok Build does) signs in with the account’s API key or the sign-in kept on the machine; otherwise the agent says “Connect this account” instead of failing without a reason.
- The texts of servers, spaces, the phone, the team and the private network are rewritten, shorter and more concrete: each error says what to do, each button says what it does.
- The Escouade server holds too when the machine runs short of memory: it tries again, and a panic or a lack of memory is written to its log. The clones of the team’s projects and the private network’s settings start again a git the system could not start.
- Conversation: the agent’s work between two messages (thinking, tools, interim texts) goes into a “Work” block above its answer. Folded, it shows its steps, its files with their `+ / −`, its commands and how long it took, and each file opens as a diff in the editor; a question, a permission, an error or the plan never fold. `Ctrl+Shift+E` folds or unfolds them all. Thanks to Metalzoid for the idea.
- Browser client: an HTML page or an SVG an agent sent says on its line that it never opens from here, even before it is downloaded.
- Server mode, in the browser: you attach a file with the picker, drag and drop or paste, and an agent’s files download without ever opening in the page; a program, a script or a page only has “Download”, with a warning. Browser notifications arrive while the tab isn’t being looked at, links open in a new tab, and what’s missing (voice, the server’s ports, updates) is said, with the `ssh -L` tunnel line to copy.
- Server mode: the phone’s app installed from your server (PWA) has its notifications. “Turn on notifications” in the sheet of the “+”: your server sends them itself, encrypted for your browser, the only one that reads them; they say an agent waits, never what it asks. On an iPhone, once the app is installed on the Home Screen (iOS 16.4 or later).
- Each beta now announces only what is new since the previous one, in the update, on GitHub and on Discord; the final version gathers everything it brings. The changelog has a section for each beta of 2.3.
- Publishing: the release pipeline moves to tauri-action 1.0 and keeps the usual download links in the in-app update; the Macs’ update file now carries the version in its name.
- Team server: the “Team’s Overseer” screen opens the team’s thread. Anyone writes to the team’s Overseer there; it answers in the thread and shows its actions with “Undo”. Only an administrator gives it a durable instruction, and switches it on on a machine of the team from this screen. The thread can also be read from the phone.
- Team server: the app asks the team server far less often and respects its “too many requests” refusals. A team behind the same Internet connection is no longer blocked, and taking a ticket or writing to the thread waits a moment instead of failing.
- Settings › Servers now looks like the other pages: “Connect to a server” on the right of the list’s title, the keychain said under that title, and with no server, a few words on what a server is with the button right beside them. Removing a server is confirmed under its row. And every page of the settings starts at the same distance under its title.
- Private project, on Windows: Escouade can now set a fenced agent’s system barrier, a Windows deny rule on the other projects and on its own data, and a low integrity label where the agent writes, never locking you out of your folders.
- Private project, on Windows: each fenced agent of an Escouade harness now runs behind this barrier, with everything it starts (its commands, its background tasks, its terminal view, its launch commands). When the barrier can’t hold, the agent isn’t started and its conversation says why; Copilot CLI, which has no network behind it, stays refused there.
- The app’s and the store’s dependencies are updated (Svelte, Vite, Vitest, jsdom, PDF.js, marked and the rest of the tooling), with nothing to see; Dependabot no longer proposes TypeScript 7 or windows-core 0.63 while the tools that rely on them do not take them.
- End-to-end tests no longer take your keyboard: no window of the app they open (a space, a page’s window, a notification) comes in front of you or onto your screen, and their child processes no longer open a console.
- The harness, the model and the effort a supervisor chooses through the MCP follow the policies of the device and of the team, and a private project’s accounts: what is forbidden is refused with who imposes it, as in the window.

## [2.3.0-beta.9] — 2026-12-03

- Azure DevOps: a PR’s view shows its description, commits, files and threads; you comment on a line, reopen a thread and publish your review or an agent’s, remarks on their lines. On GitLab, Bitbucket and Gitea, kept remarks go out together in one comment on the PR, each with its file and line.
- The mobile app creates a ticket by voice: dictate it, and its title and criteria (“criterion: …”) are written live; read them over, correct them, then “Create in To do” or “Create and start” behind the phone’s lock.
- Team server: the website’s documentation connects the audit to Splunk, Elastic, Microsoft Sentinel or Datadog, gives the rules that cross-check the server and the audit machine and how to verify an export, and the GDPR record of processing to copy with how to inform the works council. Splunk and Elastic are tried; Sentinel and Datadog remain to be tried.
- Browser client: the view Plugins is on the rail of the server’s page. You install from the store, a git repository or a folder of the server there; the developer mode stays on your computer, and the page says so.
- Server mode: “Send to a server…”, in the project’s menu, moves a project of your computer and its Kanban to your server. The server clones the repository with its own keys (a refused access is fixed on the same screen), the tickets arrive with their criteria, dependencies and attached files, moved or copied, and the project’s settings follow.
- On the phone, an agent no longer vanishes from the Agents tab: one whose account must sign in again waits for you, with where to do it on the computer, and those stopped or created within the hour stay “Resting”. Creating an agent opens its conversation at once.
- Private project under Windows: the app ships, signed, `escouade-fence-run.exe`, the launcher that will run a fenced agent and all it starts under a restricted, low-integrity token, the other projects’ folders refused by Windows itself. It is not wired to the agents yet.
- Server SSH keys: the first key generated is named `id_ed25519`, the one ssh offers by itself. A key of another name is linked to github.com or another host in one click (“Use for…”), and “Test” says why a key is refused: no key offered, or a key offered and refused, with its fingerprint. A refused clone gives the same diagnosis.

## [2.3.0-beta.8] — 2026-11-30

- Title bar: “Editor” and “Workspace” are two buttons, like the Overseer’s. One click opens the view, a second closes it; no menu to open first.

## [2.3.0-beta.7] — 2026-11-29

- Team server: the team’s Overseer has its bounds. The team’s budgets stop it as they stop the autopilot, its costs show under “Team’s machine” and “Team’s Overseer”, and the team’s file bounds its projects, its agents at once, its budget, its models and whether it may approve. The circuit breaker can stop it alone, without touching the members’ agents, and `escouade-server team overseer stop` stops it on the machine.

## [2.3.0-beta.6] — 2026-11-29

- Server mode: `escouade-server --browser` also serves the phone’s app at `/m/`, to install without a store (PWA) from your server’s domain. It pairs by a key of the browser, opens offline on its last state and asks for the phone’s lock before each answer that makes an agent act; notifications stay with the store app.
- Server mode: a Settings › SSH keys page manages the server’s keys without a terminal. You generate or import a key, copy its public key for GitHub or GitLab, add a host after seeing its fingerprint, write the config by host (jump host, private network) in a form, then test the connection.
- Server mode and team server: the site’s documentation deploys them on Coolify step by step, from the SSH account reserved for the tunnel on the host to the token that creates the team, with the pairing from the container’s terminal, the harnesses installed from Escouade, what survives a restart and the common errors.
- Private network: in the server’s Docker image, Maven, Gradle and the programs that ignore proxies reach the hosts of the company’s network too, by their name, the certificate checked end to end (`ESCOUADE_SERVER_GATE_LOOPBACK`). `escouade-server gate-hosts` gives the `extra_hosts` lines to paste in the Compose.
- Server mode: the page `escouade-server --browser` serves now connects. You pair it with the code of `escouade-server pair`; your browser keeps a key no page can read or carry away, never a token, and signs a challenge at each connection. It resumes after a cut, goes back to pairing if you revoke this browser, and Settings › Servers offers “Forget this server”. Keep that page’s port to Escouade alone.
- Spaces: this computer or a server is chosen at the top of the window. The machine, first word of the title bar, opens the switcher (`Ctrl+²`): each space, what waits there, `Enter` to go, `Ctrl+Enter` to open it in its own window. The projects bar now only shows the projects of the open space, every tile on the same axis; “Everywhere” stays.
- Team server: the audit machine sends the team’s security tool (a file, syslog over TLS) what happens in the team, named: members and their devices, enforced settings, circuit breakers, the private store, ticket claims, the stations’ facts; never a title nor a text. Turn it on with `escouade-server team audit` on the machine, or in an administrator’s Settings › Team › Audit; every member sees there that it is on and what goes out, and `escouade-audit verify` cross-checks its export with the server’s.
- Server mode: a server that cannot start (another one already holds its data folder or its socket, wrong arguments) exits with a code of its own (3, 2), and `install.sh`’s service no longer starts it again in a loop. `install.sh --browser` turns the browser client on (`--no-browser` turns it off) and says which address to open; `install.sh --archive` installs a local archive, its SHA-256 and signature checked.

## [2.3.0-beta.5] — 2026-11-29

No visible change since the previous version.

## [2.3.0-beta.4] — 2026-11-29

- Server mode: in a server’s space, Settings › Accounts and harnesses gives the install command of the server’s system, no longer your computer’s (a Windows computer no longer offers `irm … | iex` to a Linux server). The “Install” button runs it on the server after a confirmation that shows the command and its plugin; its output scrolls, the harness is read again, a failure shows its output. A harness put in `~/.local/bin` or `~/.npm-global/bin` on the server is found with no setting.
- From the mobile app, the “+” makes a project on a server, by cloning a repository (its progress followed, the app tells you when it is ready) or from one of its folders, and starts an agent with its first message, typed or dictated, and a file attached; never in Bypass mode.
- Team server: the team’s Overseer runs on a machine of the team (`escouade-server team overseer`), on its own accounts and Haiku by default. It launches what you entrust to the machine from a ticket’s card, and proposes the rest in your “Your turn” box; it approves or pushes nothing without an administrator’s instruction, and never a ticket a member holds.
- Private project: a fenced agent whose Claude Code runs in WSL works in Claude Code’s sandbox, which Escouade turns on and closes for it: its commands no longer read the other projects, not even through `cmd.exe`. Its conversation and “Its files” say what the sandbox cuts.
- Private network: a company’s connector ships with each version, for Linux (x64, arm64), Windows and as a Docker image, signed. A script sets up its locked-down systemd service on Linux, `escouade-connector install` its Windows service; `escouade-connector update` updates it after checking its signature, or it does so by itself once a day when asked, never during an open connection.
- Reaching a private network from a server: Space settings › Private network shows the connectors (connected or cut, version, ceiling), adds one with a 10-minute code and the command to give the IT department, removes them, and keeps the journal of the agents’ connections; Project settings › Private network picks each project’s hosts within that ceiling, and accepts the list the `.escouade.yml` proposes. A connector cut for 10 minutes that a project needs says so in “Your turn”.
- Team server: when the team turns its audit on, your device tells it what happens on it alone (a locked setting refused, a permission given to an agent, a command approved, a plugin installed, a ticket approved, an Overseer instruction, the circuit breaker applied), sealed for the audit machine only, and for the team’s projects alone. Settings › Team of a team project shows exactly what went; a command goes by its program and fingerprint, never its text.
- Private network: the site’s documentation says how agents on a server reach a company’s git, registry or API behind its VPN: the four ways and how to choose, Escouade in the company’s network, the connector step by step, a sheet for its IT department and a recipe for a server as a VPN client.
- Server mode: installed by `install.sh`, your server listens on a Unix socket that is its user’s alone, no longer on a port every account of the machine reaches. Escouade finds it over SSH and opens its tunnel there; if the SSH server refuses forwards to a socket, it says so and offers the fallback to a port (`install.sh --port`).
- Server mode: `escouade-server --browser` (or `ESCOUADE_SERVER_BROWSER=1`) serves Escouade’s interface to a browser, on the API’s port, through your SSH tunnel or behind a proxy in https. Off by default; the page is inside the program, with the window’s security policy. Signing in from that page comes next.
- On the phone, “Your turn” shows everything waiting for you in your spaces, ordered as the desktop’s box, and you answer on the spot: the whole command before “Allow” and the phone’s lock, a question, a plan, a choice and its renders, a PDF. You read a conversation there and send a message, dictated or with a photo; cut off, the phone keeps what it knew, dated, and never answers from a stale screen.

## [2.3.0-beta.3] — 2026-11-28

No visible change since the previous version.

## [2.3.0-beta.2] — 2026-11-28

No visible change since the previous version.

## [2.3.0-beta.1] — 2026-11-28

- Settings › Phone: a UDP port typed and not applied yet is no longer wiped when you switch another setting of the page (STUN, Tailscale) meanwhile.
- The 2.2’s browsers driven by agents, their pages, the Workspace and the window of what’s new come into 2.3. On a server without a window, an agent is told there is no browser nor page; the menu’s “Editor” entry and the Workspace’s workflows follow their switches in Settings › Features.
- Private network: `escouade-server` opens, when you ask it to (`--connector-listen`), an entry apart for a company’s connectors, which speaks their protocol alone and never the remote API. `escouade-server connector pair NAME` gives the 8-letter code (10 minutes, once) the IT department types on its machine, `connectors` shows their state and version, `connectors remove` removes one and closes its channel; the policy `servers.privateNetwork` denies it.
- Server mode: your server updates itself. It looks for a version of its channel (stable, or beta when installed as a beta), checks its signature, puts it in place and restarts at rest only, never to an older one; in the Docker image, it only says that a new image exists. On a server of another version, “Update the server” asks it in one click, and its Settings › General show its version and its two settings (`escouade-server config` on the server).
- The mobile app shows a project’s Kanban, one column at a time: swipe a ticket to test to approve it (behind the phone’s lock) or send it back to its agent with a word, start a ticket to do, let the agent resolve a conflict. Tapped, a ticket offers the same gestures as buttons.
- Team server: the server can send its own audit log to the team’s security tool (a file, the standard output or syslog over TLS, CEF as an option), signed by a key drawn at `init`, with opaque ids and never any content or secret. Off by default: `escouade-team-server serve --audit-file`, `--audit-stdout` or `--audit-syslog`, the IP address set by `--audit-ip`.
- Security: a paired phone now has only what it needs: your “Your turn” box, your answers, your conversations and the Kanban. The terminal, the files, the secrets, the plugins, the devices and the network stay with the computers; Space settings › Devices shows what each device is.
- Pairing your phone is done with a 10-minute QR code, in Settings › Phone, in a server’s settings or with `escouade-server pair --qr`. Its key and token stay in the phone’s vault (Keystore, Keychain), which must have a screen lock; once revoked, it tells you, and you can remove a space from the phone.
- Team server: a Claude Code agent passed to a teammate who takes it with Claude Code resumes its own session, its paths rewritten to their worktree; if their `claude` is older, a path of before is left or the first turn fails, it starts again from the handover file, as before (ESC-607).
- Security: a task an agent schedules launches nothing until you accept it, in the “Your turn” box or on its row, which names the agent that set it. An agent schedules in its own project only, never more than once every quarter of an hour, and no longer erases a team memory a human approved: it proposes its removal, which you settle in Shared memory.
- Security: on the team server, a member can no longer grow the base without end outside their team’s quota: everything they write counts in its projects or its quota. The `init` token expires after 24 hours, a revoked device no longer takes a place among the team’s 500, the last administrator can no longer be revoked, and the server’s logs no longer carry a team or file id.
- Security: on the team server, a file (a document, an image, a past conversation) can now only be read by the devices that have access to its project, and only its author or an administrator can delete it. Files put before stay their author’s and the administrators’ until one of them opens them again in their project.
- Security: behind a proxy, your server refuses a request that comes under two names at once (two `Host` or `Origin` headers, or an address that names another), so that the proxy and the server always read the same one.
- Team server: a machine of the team, in server mode, enrolls under a role of service, neither a member nor an administrator. An administrator shows a code in “Machines of the team”, the machine types it (`escouade-server team pair`); it reads and writes the projects opened to it and takes tickets, and can never sign a member, a role, a setting, a circuit breaker or a private plugin.
- Security: on the team server, a member can no longer skew the team’s costs or put their spending in someone else’s name, nor give your agents an instruction through the memory: a teammate’s memory kept by them alone comes as data, with its author. The team’s machine takes on its own only the agents an administrator passes, without overwriting one of your branches, and the “auto” mode a team imposes waits for your consent in “Your turn”.
- Security: trusting a project for its language servers no longer covers what its agent writes. In an agent’s worktree, a program of that worktree or a server that runs code (rust-analyzer, TypeScript, gopls) asks for your trust again for that worktree, with the program’s path.
- Security: an editor extension that is turned off, or that the allowed list refuses, is no longer served at all. The list your team imposes holds in all your views, and Open VSX’s signing key is now written into Escouade instead of being read from it; its redirects stay on its side.
- Security: a branch or repository name made of dots (`..`) can no longer turn a request to the code hosts toward another route of their API. And signing a team plugin first says that your device is about to compile your teammate’s plugin.
- Security: phone access no longer takes an operator’s address (a 4G key, a shared connection) for Tailscale’s, and serves on Tailscale only if you turn it on. Settings › Phone says whom your computer asks for its public address (STUN, at Cloudflare and Google) and lets you turn it off; on the phone, another app can no longer shut Escouade out by opening silent connections.
- Security: on the team server, a team can no longer stop the others from signing in, nor a stranger hold connections open by trickling their requests; connections are capped, and a new device’s short code grows to 10 characters, much harder to find. Keep the server behind its proxy (Caddy, Traefik) if it can be reached from the Internet.
- Security: `escouade-server update` never goes back to an older version unless you name it (`--to X.Y.Z --downgrade`), takes the newest of the channels with `--beta`, and refuses a signed archive served under another version’s name. The server started by hand keeps its data folder and its log to its own user, and the Docker image stands on pinned bases.
- Security: on the team server, a member or a hijacked agent can no longer freeze the team or a project with an invalid commit. Every device passes it, an administrator voids it and sees who posted it on the team’s card, then removes the member and changes the keys as usual; only administrators commit, but for a member’s own devices.
- Security: the Overseer now grants an agent nothing but reading files of its project or its worktree. A command, a write, the network stay yours: it leaves the request in “Your turn” with what it recommends. And it reads only its own folder, the projects and their spec, never a harness’s credentials nor a key.
- Security: a device no longer joins a team on its invitation link alone. The guest and whoever invites them see six words, which they compare out loud before “The words are the same”; different words refuse the request, cancel the invitation and warn the administrators: a leaked link no longer lets in whoever found it.
- Security: behind a TLS proxy, each client of your server counts its failed tries apart (`--trust-proxy`), and wrong pairing codes from elsewhere never block the one you type on the machine or through SSH. Through Tailscale, only the phone app opens the API, no longer a web page of another machine.
- Security: a ticket of a team Kanban that a teammate wrote and that is assigned to you waits for your go-ahead: neither the autopilot, the Overseer nor your agents start it before you accept it, on its card or in the “Your turn” box. The card says who wrote its text and who assigned it, and a text a teammate changes after your go-ahead asks again.
- Security: whoever hosts a team server can unfreeze a team or a project blocked by an unreadable entry, with `escouade-team-server drop-entry`. They see the entry, confirm, and the database keeps who removed it, when and its digest, never its content; the devices read on instead of taking it for a rollback, and the administrators see it on the team’s card.
- Each project picks its parts in Settings › Projects › Project parts: turn off its Docs, its shared memory, its Kanban or its launch and browsers, and they disappear from that project, its agents’ tools included, deleting nothing. Its .escouade.yml can propose a default, but your choice always goes first.
- The “Offline mode” of 2.2.6 can be imposed by a team’s policies too, and a managed device finds it in its list of policies; on a server, nothing outside its folders is shown to the computer.
- Security: whoever reaches a server can no longer block the pairing of a new device by typing wrong codes, nor shut your devices out with failed or silent connections; a device not connected yet always has room to revoke another, and a device revoked or disconnected loses its calls under way and waiting. Thanks to OshOEz, whose audit of their own server showed these flaws.
- Security: on the team server, a member can no longer erase a project’s history or the administrators’ entries with a snapshot. The team’s own streams take none any more, and the operations a snapshot covers stay 30 days. A snapshot that does not open is put aside on the computer, which reads the journal instead, and the administrators see who posted it and remove it in one click.
- Security: recovering a team by its 24 words now joins only the team itself. The rescue sheet also carries the team’s six words, which the “Recover a team” screen asks for, and only an envelope signed by an administrator of the team is followed; the escrow key likewise. A sheet without these six words is to be made again from an administrator device.
- Security: a page or a decision from the team is now written only in the project’s docs folder. One whose path or id would lead elsewhere on your disk is set aside before anything is written, the others are read all the same, and a band at the top of the Docs tab says so to the administrators and to the machine that wrote it.
- Security: a team invitation link now starts with escouade:// and opens straight in Escouade, without going through a page of the team server, which could read its secret. Links from before (https://…/join/…) no longer work: ask for a new one.
- Security: removing a phone in Settings › Phone also revokes its access, and removing a device also removes the devices paired from it, which the Devices screen says beforehand. A pairing code can no longer be created from a paired device, and each removal keeps the true name of who made it.
- Team server: an administrator can cut a harness, a model or a plugin in an emergency for the whole team or one project, or stop all its agents. It is signed, applied within the second on each device online (on their return for the others), told by a band with who asked and why, and lifted in one click. Personal projects are never touched.
- Security: a file a server sends you opens on a click only when it is an image, a PDF or a text (Markdown, CSV and JSON included, read in Escouade’s editor). Anything else is only downloaded and shown in its folder, and the window says why; under macOS, the copy is put in quarantine like a download of the web.
- Escouade’s mobile app takes shape, not published yet: on Android and iPhone, three tabs (Your turn, Agents, Kanban) and a chip per space show what waits on your computer and your servers, each followed by its own connection, in the phone’s theme and language.
- Security: a managed device or a team can forbid reserving an account to a project, or require a private project to go only on an account reserved to it alone. The refused gesture is greyed under a padlock, in the window as from a remote client, and an agent on a shared account stops between two turns. A managed device can also impose a plugin’s simple setting in each project, never a secret nor a profile.
- Kanban: “In parallel” now goes up to 16 tickets at once on your computer, and up to 64 on a server. Beyond 6, a warning says what your machine holds and that the quota goes faster, refusing nothing; a managed device or a team can set a ceiling.
- Choose your features, one per screen, with a screenshot of the app and a big “Turn on” switch: at the first launch right after your first agent, and at the update, where what you already use stays on. “Skip” keeps only the essentials, and Settings › Features shows them again.
- Team server: the team’s private store of plugins. An administrator makes the team’s key and its namespace on their computer, each version is checked on the computer of who proposes it and again on that of who signs it, and each member installs it themselves from the Plugins view, “Acme · private”; the team can also withdraw a version.
- Team server: every version publishes it, signed archives for Linux x64 and arm64 and a Docker image, with a compose file for Caddy and a Coolify recipe; a beta takes the “beta” tag, never “latest”.
- A beta says it is one everywhere: on GitHub, on Discord and in the “What’s new” window, with how to go back to the stable version. Going back to 2.2 keeps your projects, tickets and settings.
- An agent that moves to another account past the threshold now waits for the turn Claude Code starts on a background task that just ended: that turn is no longer lost. The “to discover” dot on the Help tile has its color back, and a Discover bubble no longer shows over an open window, whose Escape it took. “Delete agent” no longer calls the worktree unknown for good when git is slow: its answer replaces the unknown state as soon as it comes. The Git panel keeps up with a repository that changes all the time: the history no longer stays on “Loading…”, and a deleted file leaves the list.
- A feature you turned off that would help you is suggested at the right moment, in a small window at the bottom right: what Escouade noticed, what it would do, and “Turn on”, “Not now” or “Don’t suggest again”. One at a time, one a day at most, never while you type; nothing Escouade notices leaves your machine.
- “Your turn” box: a request still due no longer disappears when its agent’s ticket is approved, or the agent is archived or deleted. It goes to the project’s squad lead, who gets your answer; with no lead, it stays until there is one, and the box quietly says it changed hands.
- Settings › Phone: turn on the access from your phone. Escouade carries its own WireGuard tunnel, with no VPN nor administrator rights, and opens a single UDP port: in the box by UPnP or NAT-PMP when it allows it, else it tells you what to do there, and it spots a CGNAT, your public address when it changes, and Tailscale when it is there. The mobile app will pair with it; a managed device can forbid it.
- Team server: the team’s file can recommend or impose a plugin’s simple setting on its projects (never a secret nor a profile). In the project’s Plugins page, an imposed setting is greyed with “Imposed by the team …”, a recommended one says where it comes from, and what the plugin refuses is said with why.
- Private projects: an agent that runs when its project becomes private now stops if its harness isn’t turned on there yet, at once when at rest or at the end of its turn when at work, and its conversation says why, with “Turn on” to start it again. Before, its process could go on with that harness without your consent.
- Team server: pass a ticket’s agent to a teammate or to the team’s machine in server mode, from its card. Its branch is pushed at your gesture, its work in progress and its conversation go encrypted; whoever takes it goes on on their own harness and account, with a handover file.
- Settings › Features: turn off with one switch what you don’t use (Kanban, Docs, editor, cost, statistics, workflows, scheduled tasks, Overseer, voice). It really disappears, its MCP tools and what it did in the background included, and its data come back when you turn it on again; after the update everything stays on, and a managed device or a team can impose one.
- Team server: the team’s costs and quotas, totals by day encrypted for its administrators alone (never a prompt or a turn), by project by default or by member if the team chooses it and tells you. The month’s budgets are weighed before each start, a warning reaches the administrator’s “Your turn” box, and beyond a budget the autopilot can stop.
- A ticket can aim at its own target branch, other than the Kanban’s (a 2.2 fix while the Kanban aims at 2.3): chosen in its window, shown on its card and in the “Your turn” box, followed up to the merge or the pull request. And an approval whose branch started from another line than its target stops before any merge, says why and lets you choose the target, handing nothing to the agent.
- “Your review” in a pull request’s view: your remarks wait under their line, on your machine and even after a restart, then go with your text and your verdict (comment, approve, request changes) in one review on the host, on your click. The changes requested on a ticket’s pull request can go straight back to its agent.
- Compiling a plugin in Rust no longer fills your disk: the compilation copies unused for 7 days go, the cache stays under 5 GB, and `escouade-plugin cache` says where it is and what it weighs (`cache clear` empties it).
- Server mode: several servers in one Escouade, each its own space as a pile in the projects bar, all kept connected. The “Everywhere” view shows what waits on each machine and answers it without changing space, the machine written on each request; `Alt+1`…`Alt+9` go from one space to another, and a managed computer can leave only numbers there.
- Server mode: on a server, what belongs on your computer stays there. “New project” clones a repository or browses the server’s folders; a file an agent sends is downloaded when you open it into Downloads/Escouade (a script is never opened); a test server opens on your computer; notifications and voice are your computer’s; an account signs in from your browser.
- Server mode, ready to deploy: a Docker image (amd64 and arm64) that runs without root and keeps everything in its volume, a Compose example and a Coolify recipe, or `install.sh`, which sets up a systemd service once the signature is checked. `escouade-server update` updates the server, its signature checked, once the agents’ turns are over.
- Server mode: from a window connected to a server, a plugin’s profiles and its settings for each project are set as on your computer.
- A first launch that guides you, one question at a time and from the keyboard too: the harness found on your machine (or its install command), its account, your agents’ mode, what to plug in (tickets, voice, code host), a first project (your folder, a clone or a throwaway demo) and a first agent that answers a message you send yourself. You can skip anything and come back, Help › First launch goes through it again without resetting anything, and the documentation’s “First steps” page describes it.
- Server mode: “Connect to a server” drives from here an Escouade running on your server, through an SSH tunnel the app opens with your config, your agent and your known hosts, never accepting a key for you. A pairing code (or running it from here over SSH) is enough the first time; the machine shows in the title bar, the status bar and the rail, and a cut resumes by itself, sending paused and your draft kept. The tunnel stops with the app, even when it quits for an update.
- Security: a managed device or a team can deny the file that keeps the plugins’ secrets where there is no system keychain, and their policies also judge the model and the effort an agent gives the agent it creates. The file denied is no longer offered nor read, and Settings › Plugins shows it under a padlock.
- Team server: a team project’s shared memory goes to the server with its docs, each memory signed by whoever wrote it. A memory an agent writes waits for a human to keep it before the team reads it, the agents read what is not validated as data, an administrator can take everything back after an incident, and a secret is refused.
- Server mode, a first step: `escouade-server` runs Escouade without a window on a Linux server (x64 or arm64) with no desktop, its API on 127.0.0.1 for a client that comes through a tunnel. A device pairs with a one-time code (`escouade-server pair`), and the server keeps its secrets in a file only you can read.
- The VS Code editor takes extensions from Open VSX: search them, install a theme, a grammar or snippets, update them, turn them off or remove them from its “Extensions” panel. Escouade checks each one’s signature and runs no extension code; a list of allowed extensions is set on the device, in `.escouade.yml` and by the policies.
- Help › Discover: the map of what Escouade can do (voice, the board and its autopilot, Docs, PRs, terminals, the editor, plugins, the MCP server, your team), each thing leading to the real gesture and ticked once you have really done it. A bubble at the right moment, never while you type, nothing installed or sent without your click; what you dismiss never comes back, and “Hide all” quiets the rest.
- Control a pull request from its view: mark it ready from a draft, request a review, put a label, update its branch or run a check again, in one click. The “Ready to merge?” box says what is missing with the gesture that unblocks it, and merges after a confirmation with the method chosen, the branch deleted and the ticket moved to Done.
- Team server: a project cloned or attached from “Team projects” joins the team’s Kanban with no id to copy, and “Pour into the team” puts the tickets and docs of before on it, after a preview (the tickets of the `.escouade/tickets` files keep their id, never doubled); nothing leaves without that gesture. The repository names its team in its `.escouade.yml`: whoever opens it without being in it sees an invitation to ask for, and Escouade never contacts that server by itself.
- Team server: a team project’s spec, decisions and documents live on the server, encrypted, and are read and written offline on each machine. A page written on both sides merges by itself or shows its conflict, two decisions accepted at the same time never share a number, and a project can keep its docs in its repository.
- The reviewer agent now comments like a human, next to the code: its remarks are threads under their line, marked « agent, not published », with their severity, their code suggestions and a summary in the Conversation. Drop one, or publish it under your account in one click, one by one or all those kept; run again after a commit, the review keeps what still holds and says what is stale.
- Team server: `init --help`, `serve --help` and `recovery-token --help` print the command’s help instead of running it, and an unknown option is refused instead of ignored.
- Security: the policies imposed by the device or by a team (Bypass mode, allowed modes, default mode) judge the mode the harness really runs the agent in, not only the one it is asked for. An agent they do not allow is not made, and the reason says so; an agent running in a mode they, or “Allow Bypass mode”, no longer allow stops, and says why.
- Team server: a project’s Kanban is shared with the team, live. A ticket is taken through the server, once, and each card says who holds it and since when; two changes of the same field at the same time show to the one who lost, and a description changed on both sides merges by itself.
- Settings › Advanced › “Copies of the data” shows the copies of your data with what they hold, compares a copy to today and takes it back if needed, the file from before set aside; the closed projects’ histories now have copies, and a lost closed project is found again in one click.
- A pull request’s threads under their line in the Files tab, resolved ones folded and outdated ones apart, with “Next” (N) from one open thread to the next. Comment on a line or the pull request, reply, resolve and reopen a thread on the code host under your account, in one click: your draft stays until it is sent.
- Team server: “Team projects” lists your team’s projects, encrypted so that the server reads none of it. “Clone” opens the “New project” wizard with the repository filled in and goes through your own git accounts; a project already cloned is known by the address of its repository and attached without a new clone.
- In the VS Code editor, images, PDFs (pages, zoom, search), Word documents and Markdown open in a preview, Markdown also beside its source. No script of a file runs there, and an image from the web loads only when you click it.
- Team server: a team imposes or recommends settings to its projects through its team `.escouade.yml`, signed by its administrators (two for a proxy or a certificate); a band tells each change and who signed it, and nothing that touches the network or runs a command applies without your consent on this device.
- A pull request’s Files tab: each file’s colored diff, from git, a filterable tree that follows the scrolling, “Viewed” per file that comes back when a commit changes it, generated, large or binary files folded, one commit at a time, and opening a file at its line in the editor.
- The Overseer, an agent that drives all your projects (but the private ones): turn it on in Settings › Overseer and talk to it from its button in the title bar. It merges, pushes and publishes only on an instruction given in one of your messages, removed by a word or a click, and what it does can be undone while it still can.
- The Overseer has its screen: the tasks of all your projects orbiting around it, and beside them your discussion, where its news comes as cards with ready answers. Talk to it by holding Space and it answers aloud; a global shortcut opens it from anywhere, and a denied sentence such as “don’t merge it” never gives it an instruction.
- Team server: a team’s projects are now shared, end-to-end encrypted and readable offline, each device keeping its own copy; a project can be kept to a few members, and a server that replays, drops or tampers with a change is caught. The team Kanban will build on it soon.
- Team server: create a team on the server your team hosts, with a 24-word recovery key, invite by a single-use link and add your other devices by a QR code or a short code. Everything stays end-to-end encrypted: the server never sees an invitation’s secret.
- A pull request can now be read in Escouade, in place of the list of pull requests: its description, its commits, its reviews and threads with their state, its checks and their logs. Open it from the list, the “In review” card, the “PR and CI” tab or an agent’s pull request; it reads itself again when it changes.
- A project’s editor is VS Code’s, with its file tree and its tabs, in a column like the agents. It reads and writes files through Escouade, reloads a file an agent changed, and shows the conflict when you had changed it too.
- In the VS Code editor, Escouade’s shortcuts and VS Code’s no longer step on each other, `Ctrl+P` opens a file in an instant, a file an agent mentions opens at its line in its worktree, and nothing closes without offering to save your changes.
- The VS Code editor takes Escouade’s theme at once, light or dark, in the project’s or a plugin’s colour, with its fonts and its text size, and speaks French when Escouade does. After a change of language it offers to reload the window, asking to save first and opening its tabs again.
- The VS Code editor marks again the lines changed from the base and says how many there are, compares a file with its base or with the disk, and shows the changed files in its tree, including those an agent deleted. Commits and pushes stay Escouade’s own.
- Scheduled tasks: an agent’s ticket that comes back at fixed times (every day, every week, every month or in cron), project by project, from the new “Scheduled” section of the sidebar. Escouade makes and launches it at its due time, never two at once, once at its return if it was closed.
- A device managed by an IT department can impose settings through its policies (registry, MDM profile, `/etc`): telemetry, the beta channel, Bypass mode, the modes and harnesses allowed, Remote Control. An imposed setting is greyed with a padlock that says who imposes it, and Escouade refuses it everywhere, the window, the agents and `.escouade.yml` included.
- Device policies now cover everything an IT department can impose (proxy and certificates, plugins, private projects, voice, updates, models and effort, servers, outside MCP clients), and apply without a restart when it changes them. Escouade comes with its ADMX, an example MDM profile and a documentation page on how to deploy them.
- An agent that reads a GitHub pull request now gets all of it: its description, its commits, its files and its discussion threads with their answers and their state. It is the first stone of the pull request view in Escouade.
- Security: seven low findings of the 2.2.0 audit fixed. A harness’s plugin no longer writes through a link out of the agent’s folder nor a script beside its settings, a harness can no longer stop the app with an absurd message length, a plugin’s output is capped at its memory per turn, the tests’ variables are no longer read by the published app, the local servers cut a silent connection sooner, and the window and the website have stricter security policies.

## [2.2.30] — 2026-12-18

- Security: plugins run on wasmtime 50.0.5, which fixes the advisories published on December 17 (RUSTSEC-2026-0691, 0692 and 0693); their precompiled modules are made again once.
- Plugins: compiling a plugin in Rust now takes its own package alone. A plugin that declares a workspace with other packages is refused, and every package compiled goes through the reviewed list of native code.
- Plugins: starting a plugin gets the same time as one of its turns, and its tables and memories are bounded along with its memory; past them, it is stopped without holding on to a processor or the app’s memory.
- Security: the app installs an update only if its signature names the version announced and the file downloaded; a file signed for another version or under another name is refused.
- Security: an image an agent’s message shows by a path to another machine (a network share) stays text, and a file sent by such a path is not read. Windows would have reached that machine with your identity, without a click.

## [2.2.29] — 2026-12-17

- Claude Code: a turn that ends normally is no longer taken for an error, with the agent’s reply as its cause, in a conversation or in a ticket. If some actions couldn’t be checked and didn’t run, an amber notice says how many and “Resume” asks for them again; a ticket is blocked with that reason. Thanks to @OshOEz.
- Settings › All projects: from six closed projects on, a search field finds the one to reopen by its name or folder. Thanks to @mpweb01 (#70).

## [2.2.28] — 2026-12-11

- Plugins: without a system keychain (WSL in particular), a profile’s secrets (a password, an .ovpn configuration) can now also be kept in a file only you can read, chosen under each field, like a plugin’s other secrets. Thanks for the report (#37).

## [2.2.26] — 2026-12-08

- With many agents and long conversations, the window no longer lags and uses almost no CPU at rest, and the state is no longer rewritten to disk for nothing. On Linux without a usable graphics card (WSL in particular), it uses far less.
- On Linux and macOS, each notification sound left a dead (zombie) process behind until Escouade closed: it is now reaped as soon as the sound ends.

## [2.2.25] — 2026-12-07

- Removing a Claude Code account can also send its folder to the Trash and remove its sign-in from the keychain (ticked by default): no more forgotten folders on the disk. The machine’s account is never touched. Thanks to @OshOEz (#69).
- Security: serde_json 1.0.157 fixes two flaws published on December 7 (RUSTSEC-2026-0649, RUSTSEC-2026-0650): a malicious JSON could go through unchecked, or overflow the stack while being read.

## [2.2.24] — 2026-12-05

- Security: plugins run on wasmtime 50.0.4, which fixes the advisories published on December 4 (RUSTSEC-2026-0633 to 0642: memory, compiler, Spectre, stack); their precompiled modules are made again once after the update.

## [2.2.23] — 2026-12-04

- Approving a ticket whose work is already in its target branch, merged by hand, now moves it to Done with “Already in …”, with no empty commit, no block, and without sending its agent back to work, even when its branch is behind.

## [2.2.22] — 2026-12-04

- Security: DOMPurify, which sanitises the HTML of messages, moves to 3.5.1, fixing a high-severity flaw in its `SAFE_FOR_TEMPLATES` option (which Escouade does not use).
- Site and repository: a “Contributors” page and a README section thank the people who helped Escouade, with their photo, their GitHub profile and what they brought.
- On Windows, when the machine runs short of memory, Escouade no longer stops at once: it waits a moment and tries again, and a panic or a lack of memory is written to its log. A git the system refuses to start no longer shows an “Application Error” window: the error is said, and the background reads run fewer git at once, without a console.

## [2.2.21] — 2026-12-03

- A supervisor can hand its tickets and agents to several harnesses through the MCP server: it picks Claude Code, Codex or another one per ticket, reads the choice back, and knows what each project allows, models, efforts and accounts included. Accounts on auto keep switching at the quota limit. Thanks to @yusufm99 (#49).

## [2.2.20] — 2026-11-28

- On the Workspace canvas, “Hide idle” keeps only the agents that work, wait or failed, and the zoom bar stays above the cards. Thanks to @OshOEz (#48).
- A link `escouade://agent/<id>`, opened from another app, brings the window to that agent's conversation, its composer ready to type in; it only navigates. Thanks to @OshOEz (#47).
- Escouade's MCP server also gives an agent's plan (its tasks and how many are done) in `list_background_work`. Thanks to @OshOEz (#46).

## [2.2.19] — 2026-11-27

- Plugins can update by themselves: a setting beside “Install verified versions only”, off by default, allows it for Escouade’s plugins or for every verified plugin. Only verified versions that ask for nothing more go, never in the middle of an agent’s turn; the Updates page says what went.

## [2.2.18] — 2026-11-27

- Outside the project's launch, an agent that scrolls or highlights no longer learns the page's title or full address without your leave, only its site. When it stops driving its launch, the band goes at once and the row is an ordinary one again.
- The window of what’s new now speaks English too, and after skipped versions it shows only the latest.

## [2.2.17] — 2026-11-27

- After an update, a window shows you its news once, in a few screens taken from the real interface (for an interface in French, for now). Thanks to @OshOEz (#51).
- An agent never takes your screen: what it wants to show you opens beside its conversation only if you are looking at it, otherwise its row waits in “Browsers” and opens when you come back. It has one pane at a time, and a pane you closed does not come back until you have left its conversation and returned. “Let drive…”, in the menu of a browser you opened, hands it to an agent of the project.
- An update of a third-party plugin that changes its harness’s command always asks for your agreement again, even for an agent that was starting at that moment: the old command no longer launches after the update.
- Under Windows, when an agent looks at what it just highlighted, its capture now shows the element lit up, not only its cursor.

## [2.2.16] — 2026-11-27

- You sign in to a site in an Escouade tab, its sign-in window included (Google, OAuth, a link from an email pasted in the bar): it all happens in Escouade, and the session stays the project’s.
- An agent now drives what it opens for you, gesture by gesture, to show you its work: it scrolls, highlights, switches to the phone width, and on the project’s launch it clicks, types and chooses; elsewhere, acting waits for your permission. Your first gesture in the page takes the hand back until you give it back; it never types a secret, never downloads or sends a file, and fills a password only with your permission.
- You watch the agent drive before your eyes: a band above the page says who is driving and its last gesture, a cursor in the project’s colour goes where it acts and what it highlights lights up, without the page being able to read or erase them. Each gesture is a numbered row in the conversation and, on an agent’s page, a mark on the rail that takes you back there; “Take over” stops it at once, “Hand it back” lets it go on.
- A Claude Code agent opens its artifact for you beside its conversation, and the tab reloads at each new version it publishes, except while you have the hand. Only artifacts it published itself open this way; on claude.ai it shows without reading anything of your session without your permission.
- An agent can now show you a passage of its Claude artifact, inside its frame: under Windows it scrolls the page there to the element and outlines it; under macOS and Linux, it highlights the whole frame. It still reads nothing of what the frame holds.

## [2.2.15] — 2026-11-27

- An agent’s page opens beside its conversation when you’re looking at it, otherwise it waits for you in “Browsers”; its card in the conversation shows it or opens it again, and its bar goes back to an earlier version or shows it at tablet or mobile width. A band above it says who wrote it and that it has no network nor access to Escouade or your files.
- An agent’s page can carry a question: you choose in the page, and a band of Escouade under it repeats your choice in the request’s own words, then sends it when you click “Send”. The page alone can send nothing nor answer a go-ahead; the request is also in “Your turn”, with “Open the page”.

## [2.2.14] — 2026-11-27

- An agent opens a real tab next to its conversation to show you its work: the project’s launch, an address, or the Claude artifact it just published. It opens only while you look at its conversation; otherwise its row in “Browsers” waits for you. An address outside the project is asked once in its conversation; Escouade’s own addresses and your machine’s other ports never open.
- Agents can show you a page: a review, a diagram, options to compare or their own HTML, copied apart and served without network or access to Escouade or your files; a new version updates the page. The “Agents’ pages” switch in Settings › Agents turns them off, erasing nothing.
- Your own page for the agents: an HTML document chosen in Settings › Projects › Launch, or proposed by the repository in `.escouade.yml` (once you trust it), that your agents fill with their data. Your machine’s comes before the repository’s.
- Your project’s workflows move to the Workspace: each agent’s card says its step (and in red why it was sent back), and a click opens the workflow’s diagram with its path; “Workflows”, at the top right of the canvas, lists the project’s workflows and their agents. The right-hand panel keeps three tabs.
- The commands an agent ran, kept for the Workspace, no longer keep any password, token or key in the clear: they are masked before being saved.
- Stats: what a subagent of Copilot CLI, Codex or OpenCode spends counts only once, on the model it really ran on (at the right price for Codex); that of a Copilot subagent its plugin had lost sight of is no longer forgotten.
- On macOS, the console of a browser the agents read now also keeps the page’s errors and its failed requests; on Linux, it also keeps what comes after the page has loaded.
- On Windows, your data files (the state, the settings) are no longer lost when two writes cross; and on a loaded machine, a plugin is no longer stopped during a big build beside it, and an agent of the Claude Code view that finished its turn no longer stays shown at work.
- On a busy machine, the “New project” assistant no longer says “The repository has no commit” of a repository that has some: it reads the folder faster, says “Reading the repository…” while it does, and if git fails it shows its error with “Try again” instead of offering a first commit.

## [2.2.13] — 2026-11-26

- The voice conversation’s microphone sensitivity can be set in Settings › Voice, with a tester that shows your voice’s level, the threshold and when your voice is detected, live.
- Agents read the browsers of their project: they list them, read the HTML or the text of a page on screen, passwords and tokens masked, capture it as an image (the view, an element or the whole page, at a tablet’s or a phone’s width) and read its console with its failed requests, to see what you see and what breaks. The page of their launch is read and captured without asking; another origin (an artifact, a site you’re signed in to) waits for your permission in the browser’s band, which you revoke with “Revoke the permissions”. The “Agents and browsers” switch in Settings › Agents turns them off.
- The Workspace, a canvas of all your agents, opened from the “Editor” button or the Overview: each with its plan, its skills and plugins, its subagents, its tests and what it delivered (artifacts, CI, deployments). You answer a question and write to an agent there without opening its conversation. Thanks to @OshOEz (#45).

## [2.2.12] — 2026-11-26

- The conversation’s voices download again: they are taken at a fixed version of their repository, which its updates no longer break (a voice retrained upstream made its download fail). The models of the dictation and of the search by meaning are fixed the same way.
- When a published file no longer matches the one Escouade expects, the message says so plainly and that Escouade has to be updated, instead of “6369 bytes and more, 4875 expected”.
- While dictating, the band says to click the mic again (or the shortcut) to type what you said.

## [2.2.11] — 2026-11-25

- Browsers in the sidebar, like terminals: one row per tab under “Terminals”, opened full screen or next to an agent, with tablet and mobile widths and the developer tools next to the address. You open one from “+”, and an agent’s test or a launch command opens its own; the “Pages” window is gone.

## [2.2.10] — 2026-11-24

- Security: the `cookie` crate moves to 0.18.3 (RUSTSEC-2026-0594, private cookie nonces could repeat in a process that forks).
- The right panel (files, history, workflow, PR and CI) is widened by its left edge like the other columns, with the mouse, the keyboard or a double click, and keeps its width, beside the conversation and side by side alike.

## [2.2.9] — 2026-11-23

- The “Pages” window of a launch command shows its icons again (back, forward, reload, widths, devtools, browser): its buttons were empty.
- On macOS and Linux, an agent’s memory and CPU also count what it starts apart (in a session of its own), and stopping it stops that too; on macOS, its memory is the one the Activity Monitor shows.

## [2.2.8] — 2026-11-23

- Security: a cloned or pulled repository can no longer use a link or a booby-trapped file to make the app read, write or copy a file outside the project, nor freeze or flood it; the proxy password kept outside the keychain no longer reaches the window. Thanks to OshOEz, who had the code audited and offered these fixes.

## [2.2.7] — 2026-11-22

- Plugins: “From a folder…” now copies the plugin alone, without `target/`, `node_modules/` or what Git ignores, and installs a Rust plugin on the module `escouade-plugin build` put in `packs/`; without a module, the refusal says what to do, and the journal names the file really loaded.

## [2.2.6] — 2026-11-22

- Security: the spec, the decisions and the documents can no longer be written or read outside the project’s `.escouade` folder, even through a path a caller did not check or towards a folder not created yet; such a path is refused with its reason.
- Security: a crafted address (nested `blob:`) can no longer crash the app, through a link or a plugin.
- Security: an “Offline mode” (Settings › Advanced › Network) stops in one gesture the updates, the store, the revocation list and the statistics, and a managed device can impose it; the revocation list, attested every week, is flagged when it is more than 7 days old. A plugin can no longer declare a whole domain such as `com`, nor reach the local network through a proxy, nor create a `NUL` or `CON` file, and an image of the local network is no longer shown.
- Security: the MCP server’s token no longer goes on a command line: Escouade writes its declaration in Claude Code’s `.claude.json` itself, as for the other harnesses.
- Security: the proxy’s password goes to the system keychain, no longer in the settings (it is moved there at start); on Linux, the desktop’s secret service keeps the secrets when it is there, and the data folder is readable by you alone.
- Security: “Never go out without the proxy”, on as soon as a proxy is set: when the proxy doesn’t answer, an update fails and says why, instead of going out directly.
- Downloads: each release gives the SHA-256 of its installers (`SHA256SUMS.txt`), and the site’s Installation page tells how to compare your file’s before you open it.
- Private projects: a harness from a third-party plugin is no longer launched there, as nothing proves it holds their fence; the conversation, the “Harness” menu and the project’s settings say so. A third-party agent already there stops, at once at rest, at the end of its turn at work. Escouade’s own harnesses keep their fence.
- Private projects: while a private project exists on the machine, a harness from a third-party plugin isn’t launched in any project, and making a project private stops its agents everywhere; it comes back once no project is private.
- Security: “Install verified versions only” now holds for folders and git repositories too, which are accepted only when they are a verified version of the store; development mode stays a gesture of its own. It turns on with this update when you have no third-party plugin installed.
- Security: a harness described by a third-party plugin asks for your agreement at its first launch, its whole command said, and again when an update changes it; refused, its agent does not start. Settings › Plugins can refuse them all.
- Security: the “Verified by Escouade” seal says the key that signed it, on the plugin’s page in the store and in the Plugins view, and that an agent made the review. The key of Escouade’s plugins seals nothing else any more, and a third-party plugin or the revocation list needs a key behind a password; the seals already published stay valid.
- Security: Escouade now has the system open only what is in your projects, their worktrees and its data folder, where a link or a `..` really leads; elsewhere, a toast says why it is refused. The window no longer applies a style tag it did not create itself: injected text could no longer redraw the interface.
- Security: “Open” no longer has the system launch files that run code, install an application, mount a disk or reach another computer when opened, on Windows, macOS and Linux; the refusal says why and offers “Show in folder”. On macOS, a file Escouade copies or receives from an agent is put in quarantine, so that Gatekeeper judges it when it is opened.
- “Your turn” box: a filter by type at the top of the list (permissions, questions, go-aheads, tickets, decisions…), each with its number; choose several at once, your choice is kept, and “Clear” brings everything back. What it hides is said in a quiet line, and the tile’s count still says all that waits for you.
- Going back from the 2.3 beta to 2.2 keeps your data: a state where a review remark was published on its own reads whole, instead of being set aside at start with the app starting empty.
- Git: the automatic fetch can be set, for every project or for one: on or not, its interval and its time limit. The Git panel says when the repository was fetched and, without alerting, why the last automatic fetch failed; it now goes through on a big repository, also with the stalling ssh of Git for Windows 2.47.0.
- An agent whose plugin started again without it (the plugin updated, the language changed) goes on with its turn and loses nothing, instead of filling its conversation with warnings. If the plugin refuses to take it back, a single line says so, with what to do, and a message starts it again.
- Claude Code: the plugin has an “Experimental features” setting, for every project then by project, that turns on Code Mode, Agent Teams or other `CLAUDE_CODE_EXPERIMENTAL_*` flags in the terminal view. An agent in Code Mode says so and stays in its terminal, the only place Claude Code resumes it.
- A launch command can open the app it launches as soon as it answers, in a launch page of Escouade or in the browser; in an agent’s worktree, the address follows its ports. A command that crashes first opens nothing, and its log says so.
- An image attached to a message, or to a ticket’s form, now opens full size with a click on its thumbnail before it is sent: it shows in the conversation’s viewer, with the message’s other images.
- Private projects: reserving an account that would leave your other projects without one asks first, naming them, and offers to add a reserved account instead; “Share again” gives it back to them in one click. A shared account is no longer shown as a warning: the private project’s sessions stay refused there to the other projects’ agents, and what stays common is said.
- “Your turn” box: what your squad lead is checking no longer counts as waiting for you and reads apart, in “The lead is on it”, with its note; what it settled another way, such as a ticket merged by hand, goes to the “Settled by…” trace, whence you can put it back. A request its agent withdraws says why.

## [2.2.5] — 2026-11-20

- Plugin authors: the SDK and the Rust kit read profiles, a project’s settings and the pid of a program they run, and refuse clearly on an Escouade too old for them; the conformance bench also judges profiles, multi-line secrets, jokers and the program limit, and the documentation gains a “Credentials per project” guide.
- A code host or ticket source that can’t be reached (no network, DNS, proxy) says so with what to check: the connection, the account’s address or the proxy. Escouade takes it for a passing outage and tries again later. Gitea, GitHub, GitLab, Bitbucket, Azure DevOps, Trello, Jira, Linear and ClickUp plugins.
- Docs: what is left to share shows as a badge on the “Docs” tab, no longer in the status bar, and a conflict stands out there. “Sync”, in the Docs space, shares your changes or, when there are none, brings in the others’.
- Plugin authors: the manifest now takes profiles, settings by project, groups, fields on several lines, importing a file, typed jokers in commands and a limit of programs, and refuses what falls outside their grammar. A plugin that asks for one the app does not serve yet stays disabled, the reason said.
- Plugins: a plugin’s page puts its settings and secrets in the groups it declares, describes each secret and takes a text on several lines, such as an OpenVPN configuration, pasted or imported from a file. Such a secret, once kept, is never read back: it shows its size and is replaced.
- Plugins: a command a plugin runs can now hold jokers (a number, a port, a name, a program it started, a file of its folder), each one word the app checks before running anything, never an option. The install window and the Permissions tab show them as pills of words.
- Plugins: a plugin can ask for up to 16 programs at once instead of 4; the install window and the Permissions tab say so with its author’s reason, and an update that asks for more asks for your consent again.
- A long secret (a VPN configuration with its certificates, up to 64 KiB) can now be kept in the Windows keychain, which refused more than 1,280 characters: it is cut into pieces there and checked at each read.
- Plugins: a plugin can have profiles (a server and its credentials, say) that you make on its page and that each project chooses, and settings of each project, gathered on a new Plugins page of the project’s settings. A .escouade.yml can propose a profile there, never choose it, and a setting is written into the file key by key.
- Security: plugins run on wasmtime 50.0.3 (RUSTSEC-2026-0566, RUSTSEC-2026-0567 and RUSTSEC-2026-0587, an escape from the files sandbox on Windows), their modules precompiled by the previous version are made again, and a plugin that writes more than 256 MiB on its output in one turn is stopped instead of filling the machine’s memory.
- Remote control: an agent whose remote control you turned on by hand stays reachable from claude.ai, even idle, and starts again with the app. An agent with no process says so, “Asleep: resumes at the next message”, and “Wake up” links it at once.

## [2.2.4] — 2026-11-18

- Windows: an update installs even when Escouade takes a while to close, instead of vanishing with nothing installed; should it still fail, Escouade comes back and offers to try again.
- Plugins: the window no longer announces the menus, status bar items, badges and project templates a manifest declares while Escouade does not use them yet, and `escouade-plugin validate` says they are reserved, without refusing the plugin. The description, default value, choices and order of a plugin’s settings are documented.
- Security: an agent running in Bypass mode stops when that mode is no longer allowed, at the end of its turn if it is working, and its conversation says why.
- Your agents can leave you what they wait for from you without stopping (a choice between their renders, a go-ahead, an answer, a test to run), with their images and PDFs, through the MCP server: your answer comes back to them as a message, and a ticket can wait for it. The screen of the “Your turn” box follows.
- The “Your turn” box opens from the projects’ bar (`Ctrl+Shift+J`) while the MCP server is on: what waits for you, every project, one request at a time, its renders compared full size and its PDFs read in place, answered from the keyboard, put off or taken back.
- Quitting Escouade for an update no longer loses your latest changes: two saves at the same moment no longer get in each other’s way, and a last save that fails is tried again before the app closes.
- The box also gathers what already waits for you elsewhere (your agents’ permissions and questions, tickets to approve or blocked, proposed decisions, docs to share, reviews), settled in place. A summary tells you when requests come in, never one alert per request (Settings › Notifications).

## [2.2.3] — 2026-11-17

- Plugins in development: “Load a folder” takes a Rust plugin’s module where `escouade-plugin build` writes it, with no file to copy, and loads it again at each new build. A folder not built yet says the command to run instead of a path that cannot be found.
- On a machine without a system keychain (WSL, Linux), “Keep” on a plugin’s secret says why it was not kept, beside the field, and offers to keep it in a file only you can read. Settings › Plugins shows that choice and takes it back.
- After a restart, an agent whose harness doesn’t resume its session says so, and its new session gets its instructions again (its ticket’s) with a summary of what it did. Unharnessed now resumes its own.
- A turn a harness begins by itself shows as a turn: the agent goes to work then back to rest, and that text no longer mixes with the next answer. The effort sets Prime Agent’s reasoning too, and the whole code of a long tool call can be read, folded, in its detail.
- An agent chooses the account and the effort of the agents it creates, and can ask for their deletion: the agent’s card says so, and you confirm, seeing what would be lost. Thanks to @Metalzoid (#44).
- A folder’s “running” counter no longer looks like an alert. Thanks to @Metalzoid (#44).

## [2.2.2] — 2026-11-16

- Security: a harness that only runs in Bypass, or whose plugin declares no mode, no longer starts without “Allow Bypass mode”. An agent shows the mode its harness really runs in, and a mode that harness lacks never silently becomes a more permissive one.
- In Settings › Accounts and harnesses, two choices made in a row for the same account (a model, then an effort) no longer write over each other.

## [2.2.1] — 2026-11-15

- A power cut no longer loses Escouade’s state: its files are written all the way to the disk and copies of them are kept. A file unreadable at startup is replaced by its last good copy, and a notice says so.
- When an agent revises a decision proposal, what it does not give again is kept instead of being emptied.

## [2.2.0] — 2026-11-14

- Security: installing a plugin also shows the commands that install and update its harness, and the variables it takes off its launch. Those of a third-party plugin are said to come from it wherever Escouade shows them, and it can no longer take off the proxy or the certificates you set.
- Two readings of a project’s workflows at the same time no longer leave the window with no workflow. A ticket blocked because its harness is cut for the project keeps that reason when its agent’s turn ends afterwards.
- Security: in “Update all”, a version nobody reviewed, or a plugin from a repository or a folder, gets its own window, with its warning; the shared window holds only verified versions that add nothing.
- Security: a plugin loaded in development, from a folder or from a repository never has the rights of Escouade’s own plugins, whatever its id. The “Skip verification” box now holds only for a connection that really goes through the proxy, even when its exclusions are written as a range of addresses.
- Plugins: “Update all” is on the updates page too, and an update leaves you on the page you were on. Those that ask for nothing more are confirmed together in one window; the others keep their own, with what they add marked.
- Azure DevOps: each pull request has its link again, even when Azure does not give its repository’s web address.
- At launch, the Remote Control’s places under its cap always go to the most recently active agents: the newest is no longer sometimes left out in favour of an older one.
- The Copilot CLI view no longer writes without asking you, even in “Accept edits” and “Auto”, never writes in `.git` nor in its settings, keeps a discussion read-only and does not open for an agent of a private project. On Windows, the harnesses’ hooks call escouade-hook by its whole path: a file of the same name in the agent’s folder no longer runs.
- A plugin now sets only the environment variables its manifest declares, shown at the install, and never those that would change the program it runs. A third-party plugin’s harness can no longer be a shell or an interpreter, and its version is read only after a first gesture of yours. “Install verified versions only” is on for a new installation.
- Security: an agent no longer answers another agent’s permissions or questions, even with “Agents can drive Escouade”. Settings › Agents says who may: nobody (the default), the squad lead you choose for each project in Settings › Projects › Team, or every agent.
- Behind Zscaler or a corporate proxy, choose its root certificate in Settings › Advanced › Network: the app, its plugins and its agents trust it, without turning certificate checking off. The “Skip verification” box now holds only through the configured proxy, and a band reminds you while it is ticked.
- At the first start, Escouade asks how your agents ask for permission (“Accept edits” recommended). Bypass mode opens only through a setting in Settings › Agents, off by default; an existing installation keeps its modes.
- On Windows, a private project’s page says its agents’ fence is an instruction given to the harness, not a partition of the system. A harness from a third-party plugin runs there only once you turn it on for that project.
- The status bar no longer shows by default what the cache saved today: the “Cache savings in the status bar” setting, in Accounts and harnesses › Advanced, brings it back. The agents’ cache temperature stays shown.
- In an agents’ folder, the “waiting” pill goes once the waiting agent is opened, as its card stops blinking; it stays yellow on top of its folder. Thanks to @Metalzoid (#27).
- A launch’s page opens beside the conversation, or below it, as a terminal does: from its bar’s “…” menu, the agent’s menu, or by dragging the “Page” button. It is resized and closed as a pane, keeping its address and width. Its buttons, address and menu are now those of the rest of the app.
- Remote control for all agents no longer starts a process for each agent: only the active ones start, and a done agent can be reached from claude.ai only after its next message, which takes its session back. The remote control keeps at most 8 processes of agents that are not active (adjustable), and Escouade no longer starts anything for a harness or an account that cannot be linked. Thanks to @Chapercher (#26).
- On macOS and Linux, agents left running after the app was killed are stopped at its next launch. A new setting, “Agents’ MCP servers: Escouade only”, spares each Claude Code agent the MCP servers of your configuration.
- When an Anthropic safeguard refuses a Claude Code turn, the agent no longer loops on the refusal: its next message starts from the end of the turn before, the refused turn left out of its history but still shown, marked as such. A refused ticket is blocked with that reason instead of being sent again.
- Each harness’s terminal view is launched by its plugin: a fix to its launch published on the store is enough, with no new Escouade version. If the plugin is off or uninstalled, the interface doesn’t open and the window says why.
- The presentation video and the website’s screenshots show the 2.2 app: the projects’ rail, the agent card and its cache temperature, a workflow’s diagram, the plugins and their store, the settings. The website’s demo also shows each agent’s cache temperature.
- The settings now show only what your installed plugins bring: harnesses, ticket sources, code hosts and voice services. No more “Not installed” offers in the middle of the pages: plugins install in Settings › Plugins or from the home screen, and what an uninstalled plugin had set comes back with it.
- The image viewer fits in the window, even with a large photo, and follows its size. It zooms with a click on the image, a pinch, Ctrl or ⌘ + wheel, its buttons or + − 0, and a zoomed image moves by hand. It goes from one image to the next across the whole conversation, with a strip of thumbnails, and copies, saves, opens the image or shows it in its folder. Thanks to @Metalzoid (#25).
- Menus no longer give way to another one: “Run” and “Continue on another harness” in an agent’s menu, and “In an agent’s worktree” in the terminals’ “+” menu, open their list beside them, on hover or on a click. A menu taller than the window stops before its edge and scrolls, a chevron telling there is more to see. Thanks to @Metalzoid (#24).
- Every plugin now runs inside Escouade, in WASM: the separate program that served Escouade’s own is gone, and the installer is lighter for it. A plugin that asks to start a native program (`run.command`) no longer starts, wherever it comes from, and its page says why.
- The plugin documentation now says how it really is: every plugin runs in WASM, Escouade’s own install from the installer with no network, and the protocol page no longer talks about processes. The integration pages list the services a plugin serves.
- A workflow’s diagram starts from the door the agent came in by and only shows what it reaches: the possible in a light dashed line, its real path in a full one, each stay numbered in order, the ways back with their reason. Without an agent, you choose the door; the rest folds into “steps off this path”.
- Plugins: “Look now” reads the store again before looking, so a version published since the start is offered. The page says when the store was read; when it does not answer, it says so and looks in the offers already read.
- A harness turned off for a project in its plugin’s settings now really is: it is no longer offered there, and its agents of that project no longer start or get anything. In a private project, the first agent on a harness first asks you to turn it on, saying what its plugin will get. On update, a private project keeps on the harnesses it already used.
- Split screen: archiving or deleting an agent no longer undoes the layout. Another agent takes its place, and the terminal you put beside or below stays where it was.
- A button that opens a pull request in the browser now says why it did not open, with the reason, instead of doing nothing: the PR list, the review, the ticket card, the status bar, the agent’s header and menu, and the PR and CI tab.
- Claude Code’s interactive commands work from an agent’s field: `/login` signs in the agent’s account, which picks up its conversation, and screen commands like `/permissions` or `/hooks` open in its terminal view. The “/” menu says where each one opens.
- Several Jira, Trello, Linear or ClickUp accounts connect side by side, and each project chooses the one that serves its source: a different Jira per client. An account disconnects alone; the projects that used it say so and keep their settings. Existing accounts stay as they are, but going back to 2.1 only sees the first account of each service.
- The PR tab shows a badge as soon as a new PR arrives on the project on screen, with how many; opening the tab clears it and marks the new ones “New” in the list. Those Escouade opened don’t count.
- Each agent shows the temperature of its cache, from 100 °C when it just served to 0 °C when it expires: a message sent warm costs far less. Hovering the header details the last turn and what a cold start would cost, and the status bar says what the cache saved today.
- The plugins Escouade installs by itself from the installer now count in the store’s number of installs, if you accepted the statistics, even when installed offline or before you answered; those of the 2.2 betas count once.
- Launch commands and the steps of “▶ Test” are interactive while they run: you answer their prompts, use a dev server's keys and stop them with Ctrl+C in their view, as in a terminal. Once ended, their log is read-only again.
- The “Harness” menus now offer only the harnesses you can use: program installed, plugin on and at least one account. The one already chosen stays listed with the reason, and Settings › Accounts and harnesses still shows those without an account yet.
- The Kanban header now has two rows where nothing overlaps, and the Environments view shows only the environments you pick, leaving out those never deployed; the PR and Environments tabs only appear with a code host. In a narrow window, a screen reader still finds “After approval” there.
- OpenCode: `git commit` and `git add` are accepted at once only in their plain form, and a write to `.git`, `.opencode` or `opencode.json` always asks: these rules are all that protects it.
- OpenCode: a private project holds better. Its rules are set before a session opens, and “Always” is no longer offered under a fence.
- Claude Code: an agent creates artifacts as in a terminal, instead of saying “unknown skill artifact-design”. The link of the published page shows on the tool’s row and opens in your browser with a click.
- Claude Code: a discussion also refuses PowerShell commands, instead of showing them on a card.
- Antigravity CLI: its terminal view follows its plugin’s rules. It no longer allows writes in the agent’s folder or git add and git commit at once, asks for a private project’s commands, and forgets the “Always” kept by 2.2.0.
- Antigravity CLI: its terminal view has its own temporary folder, as its plugin does, instead of yours, where it wrote without asking.

### New

- Agents can be sorted into folders in the sidebar: drag a card into a folder, fold it without losing sight of what waits for an answer, and an agent that creates others puts them with itself. The MCP server reads and sets these folders. Thanks to @Metalzoid (#23).
- Split screen: drag an agent, a terminal, a launch or the editor from the sidebar onto the work area to open it beside, above or below, up to four panes. The ringed pane takes your typing, your voice and your answers; Ctrl+ splits or goes back to one pane, and the layout comes back at the next start.
- Settings are rebuilt: a bar on the left with Escouade’s pages (General, Agents, Accounts and harnesses, Connected services, Voice, Notifications, Plugins, Advanced), then each project’s pages, and everything applies as soon as you change it, with no “Save”. A search (Ctrl+F) finds a setting by its name, in English or French, and opens its page; an amber dot marks the page that needs you, such as a harness without an account or an expired token.
- Escouade's plugins come in the installer: at the first start, even offline, Escouade installs those your configuration uses, and the Plugins view offers the others, installed in one click with no download.
- On store.escouade.dev, a plugin's documentation can have its pages in French and in English: each visitor reads those of their language, else those of the other, and a link from one page to another stays on the store.
- A plugin no longer keeps what Escouade lent it: the host of a failed connection attempt closes at once, and a removed account takes back its host and its token. An address that only looks local, such as `http://localhost:1@exemple.dev`, is refused right in the form.
- The documentation has a page on code hosts: what Escouade does on GitHub, GitLab, Bitbucket, Gitea, Forgejo and Azure DevOps, its limits, and what has really been tried. The Privacy page says your tokens stay with you and nothing goes through an Escouade server.
- If you accepted the usage statistics, they also count PRs opened and merged, CI fixes and reviews by an agent, without a name or an address.
- The overview has a “Pull requests” group: what to fix, what to merge and the reviews asked of you, across every project. Each piece of news from a code host (CI failed, changes requested, PR approved or merged, conflict, review requested, deployment) has its own switch in Settings › Notifications, and agents can read pull requests through the MCP server.
- On store.escouade.dev, Escouade's own plugins become plugins like any other, with their versions and their seal, under the « Escouade » mark: they appear as they are published.
- The terminal views of the harnesses go through their plugin too: a fix published on the store fixes the view, without waiting for an Escouade release. With the plugin off the terminal works, but the conversation says it no longer follows it.
- “Get a review” in the Pull requests view: an agent reads a PR's diff and writes its comments by file and by line. You keep, edit or drop each one, then publish it all at once; nothing leaves without you.
- Claude Code and the harnesses described over ACP, Goose included, now run as sandboxed WASM plugins, with no process of their own: they converse as before. Through Escouade, an ACP agent reads in its folder and its repository and writes in its folder, nothing else.
- Linear, Trello, Jira and ClickUp now run as sandboxed WASM plugins, with no process of their own: they answer as before.
- So do GitHub, GitLab, Bitbucket, Gitea and Azure DevOps: your pull requests, CI, reviews and deployments work as before, with no process of their own. A CI log over 8 MiB now says it is too long instead of showing.
- The Codex, Copilot CLI, Cursor CLI and Gemini CLI plugins now run in WASM too: your agents talk as before, and their page says what they read.
- OpenCode too: its agents converse as before, and its sandboxed plugin reaches only the local server Escouade started for them.
- So do online voice and Mistral Vibe: OpenAI, Groq, Mistral, ElevenLabs and Deepgram dictate, transcribe live and read as before, and each starts only when you use it. If a service's plugin does not answer, Escouade says so, with no hidden fallback.
- The documentation says how to write a plugin in TypeScript or in Rust, from `npm create escouade-plugin -- --kind rust` to publishing on the store: what each capability allows, each call with an example in both languages, and the Rust kit.
- isola now runs as an isolated WASM plugin: Escouade runs `isola ls`, `down` and `destroy` for it, and nothing else. In a private project it now has to be turned on, like any plugin.
- The Antigravity CLI plugin now runs in WASM too, with no process of its own: its agents behave as before, and `agy` being slow to write its transcript no longer holds other agents back.
- `escouade-plugin build` compiles a plugin in Rust to WASM, the same to the byte on Windows and on Linux, with a compiler it downloads itself; `test` and `dev` compile it too before playing it.
- A sandboxed plugin can reach the instance you give it (your own GitLab, your local network), follow the proxy and the certificates of Settings › Network, and receive live data; the install window says so, and its journal keeps each connection.
- Escouade’s plugins shipped with the installer install only if you use them: your accounts, your projects and your voice settings say so, and what worked keeps working. The others install with no network when you need them, or in one click in the Plugins view.
- Escouade's own plugins can soon be switched off and uninstalled like any other: they come with the installer, install with no network, and a new version is offered, never installed without you. The Plugins view offers again what you uninstalled.
- A sandboxed plugin can read and write in your agents’ folders and run commands on your computer, but only what it declares: the install window says so, Escouade enforces it, and the plugin’s journal keeps each write, each command and each refusal.
- A plugin can be written in Rust and run sandboxed inside Escouade, compiled to WASM, on the same host as a JS/TS plugin. A plugin waiting for a slow network answer keeps answering everything else.
- OpenCode is a plugin shipped with Escouade: its agents talk as before, on the same server per account, but through a program of its own that Escouade starts and watches. If it crashes, the server and the turn go on; turned off, an OpenCode agent says it needs turning back on, and its session is kept.
- Copilot CLI is a plugin shipped with Escouade: its agents talk through a program of its own, with nothing changed in how you use them, and an agent says at its start if the plugin is off. It shows in the Plugins view and turns off like the others.
- Codex is a plugin shipped with Escouade: its agents talk through a program of its own, with nothing changed in how you use them, and an agent says at its start if the plugin is off. It shows in the Plugins view, and turns off like the others.
- Antigravity CLI is a plugin shipped with Escouade: its agents talk through a program of its own, with nothing changed in how you use them, and an agent says at its start if the plugin is off. It shows in the Plugins view, and turns off like the others.
- Claude Code is a plugin shipped with Escouade: its agents talk through a program of its own, with their accounts, quota, handover and terminal view unchanged, and an agent says at its start if the plugin is off. It shows in the Plugins view, and turns off like the others.
- Mistral Vibe and the Mistral voice are now one plugin, “Mistral”, on a shared account: a key given in Settings › Voice also serves the Vibe accounts without one, and the voice without a key takes your Vibe account’s. Your keys stay yours, and you have nothing to type again.
- “Approve + PR” opens the ticket's pull request through its host's API (GitHub, GitLab, Bitbucket, Gitea, Azure DevOps), without `gh`, as a draft if you like and with your reviewers and labels. The ticket then waits in the new “In review” column, which shows the pull request's state, CI, approvals and conflicts, and moves to “Done” as soon as it's merged.
- Merge an “In review” ticket's pull request from its card once it's approved and green, with a strategy the repository allows. While the CI runs, “Merge when green” turns on the host's auto-merge; without one (Bitbucket, say), Escouade waits for the end of the CI and merges itself.
- When the CI of an in-review ticket's pull request fails, “Agent fixes it” sends its agent the failed jobs and the end of their logs; it fixes them, Escouade pushes, and the ticket is back “In review”. With the autopilot, it goes by itself, within the ticket's loops.
- A “Pull requests” view beside the Kanban lists the repository’s open PRs (“MR” on GitLab) with their CI, reviews, a conflict and their age, filtered to yours, those awaiting your review, or all. “Start an agent” puts an agent in a worktree on the PR’s branch, even one from a fork; nothing is published on your behalf.
- The target branch's CI shows in the Kanban's header (“main ✗ for 2 h”), and that of a branch pushed without a pull request on its ticket's or agent's card. A click shows the jobs: a failed job's log reads in Escouade and can be sent to an agent, and “Re-run failed jobs” runs them again where the code host allows it. A Kanban setting, off by default, pauses the autopilot while the target is red.
- Review comments on a ticket’s pull request in review are counted on its card, with a notification; “Agent addresses the feedback” hands them to its agent, on a click only, and nothing is posted under the threads without your say. A pull request in conflict with its target is brought up to date with “Agent updates the branch”.
- The High contrast, Discord, Slack and Team rules plugins are Escouade’s own, on the store as `dev.escouade.*` and kept in the app’s repository; only that repository can publish these ids. A version installed under the old `dev.exemple.*` id is replaced from the Plugins view.
- Slack and Team rules now run without Node, isolated inside Escouade (version 2.0.0, for Escouade 2.2 and later); Slack reaches slack.com only.
- The page of the app the agent has just built opens by itself inside Escouade when “▶ Test” is ready, in the agent’s “Page” view or in a separate “Pages” window, with its developer tools (F12) and three widths: full, tablet and mobile. It runs apart, with no access to Escouade or to your cookies; Settings › Projects keeps the system browser if you prefer.
- Plugins have their own view, opened by the icon of the projects’ rail: install from a folder or a git repository after seeing where the plugin comes from, its fingerprint, what it adds and what it will be able to do, the strongest permission first; switch it on for the app or project by project, a private project staying off by default; take a permission back, set its secrets, read its journal, uninstall it.
- A new version of a plugin is offered, never installed by itself, and asks for your consent again if it asks for more than the installed version.
- A plugin can have its logo: a square PNG of 256 px at least, declared in its manifest, which the store shows in place of its two letters and Escouade reads from the installed plugin. The plugins shipped with Escouade show their brand’s logo where the brand allows it, else their category’s.
- A plugin’s program runs apart, started only when it is needed, and Escouade keeps it in check: a plugin that does not answer in time is no longer waited for, one that crashes restarts (three times, then stops), one that takes too much memory is stopped, and each gets only its own secrets. Its journal keeps what it did and said, and the protocol is described in the plugins’ documentation.
- Plugin authors get a command that ships with Escouade, `escouade-plugin`: `test` puts a plugin through the conformance bench and says what it lacks, `dev` sends it facts and requests by hand, without the app.
- A plugin can react to what happens in Escouade: an agent waiting, a turn over, a ticket to test or merged, a launch ready… It receives these events in its program, or sends them to an address (a webhook to Discord, Slack or n8n) or runs a command without a line of code; a private project tells it nothing until it is turned on there.
- A plugin follows your agents in their workflow: it receives each step entered, each step left with its time and cost, each way back with its reason, and it can teach Escouade a workflow it does not read by itself.
- A plugin written in JavaScript or TypeScript runs inside Escouade, isolated, without Node: it reaches only the hosts it declares, over https, and never your machine or your local network.
- The same plugin written with `@escouade-dev/plugin` runs inside Escouade without Node or under Node, without changing a line; `npm create escouade-plugin` makes one that runs inside Escouade, and the plugin can read the files of its own folder (`p.file()`), never those elsewhere.
- `escouade-plugin` tests and compiles a JavaScript or TypeScript plugin without Node, as Escouade runs it: `test` and `dev` play it isolated, and `build` writes its module and its fingerprint, the same on Windows, macOS and Linux.
- The store compiles each JavaScript or TypeScript plugin submitted to WASM itself, twice, and refuses a compilation that does not give the same module both times; Escouade installs that module once its fingerprint checks. A third-party plugin that runs Node or a script is refused, with the way to publish it.
- The “Verified by Escouade” badge of a JavaScript or TypeScript plugin is only given when the review compiled its code again to the same module as the store’s; it plays it on the bench inside Escouade itself, without network.
- A plugin can be written in TypeScript with `@escouade-dev/plugin`: `npm create escouade-plugin` gives a first plugin with its tests, the SDK brings the protocol’s types and helpers to receive facts and decide permissions, and `escouade-plugin pack` makes its archive. Whoever installs it needs no Node: Escouade runs it inside the app.
- A plugin can bring a theme: other colors for the window, the terminals and the editor, light and dark, and its palette of project colors. It is picked in Settings › Application › Colors and applies at once; what it leaves out keeps Escouade’s color, and its values are filtered so it loads nothing and hides nothing.
- A plugin can decide your agents’ permissions before they reach you: allow a safe command, deny a dangerous one with its reason, and leave you the rest. A denial wins, the card says which plugin answered (“Allowed by Team rules via Escouade”), and without an answer within half a second the request comes to you as before.
- The store is in the app: the Plugins view reads the catalog of store.escouade.dev, searches it on your machine, suggests plugins for the open project from what it sees there, and installs the last compatible version after checking its archive and its “Verified by Escouade” seal with the app’s keys. A version withdrawn by Escouade is stopped and says so, and “Install verified versions only” refuses the others.
- Four example plugins, complete and tested, to copy when you write yours: a “High contrast” theme, a Discord webhook with no code, Slack in each project’s channel and a team’s rules in TypeScript. The documentation shows their whole code.
- The plugins documentation on escouade.dev reads end to end: what a plugin can do, a first plugin in ten minutes, permissions, versions, an FAQ, and the plugins shipped with Escouade, what they serve and how to switch them off. Every code example is that of a plugin that passes the bench.
- “Open in Escouade” on a store page opens the plugin’s page in the app, running or not: a link only shows the plugin, installing it stays your gesture.
- A repository can hold several plugins, one per folder: the store lists its folders at submission, each plugin has its own tags (`plugins/slack/v1.2.3`) and its page leads to its folder. A plugin can also move to another repository or folder; the next version goes back to the review.
- The documentation says how to publish a plugin on the store and prepare its review, and a new page, “Plugin security”, says what the app checks, what the “Verified by Escouade” seal covers and what the review refuses.
- A project can propose plugins in its `.escouade.yml`: when it opens, a band of Settings › Projects names those missing, with their store page, installing nothing by itself; “Not for this project” silences it. The file can also set a plugin up for that project, never with a secret.
- A plugin can serve an account in place of Escouade’s integration (a company GitLab, an in-house Jira): when several offer it, “Connect…” asks which one serves it, and that account serves every use of the plugin, its tickets and its PRs alike. Accounts already connected stay as they are.
- The five online voice services (OpenAI, Groq, Mistral, ElevenLabs, Deepgram) are plugins shipped with Escouade: each can be turned off in the Plugins view, and your key stays in the keychain. Dictation, live transcription and the agent’s voice behave as before.
- isola is a plugin shipped with Escouade, the first “launch environment”: it runs each worktree’s services on its own ports and addresses. You can turn it off in Settings › Plugins, for the whole app or one project; without it, a ticket starts as before, with a recipe.
- GitHub is a plugin shipped with Escouade, listed under “Shipped with Escouade”: its issues in the Kanban, its pull requests, CI, reviews and deployments run apart, on the same account, and nothing changes in use. Switched off or stopped, it says so on the agent’s card and in Settings › Integrations, and the pull requests read last stay.
- Escouade can read and drive GitLab merge requests, on gitlab.com or your own instance, and GitLab Issues, the Kanban’s source, on the same account: open, merge or merge when the pipeline passes, jobs, logs, retries, approvals, discussions and deployments, sparing the API’s limits. It is the “GitLab” plugin, shipped with Escouade.
- Bitbucket Cloud has a plugin shipped with Escouade: pull requests and drafts, merge, statuses, pipelines and their logs, comments, threads and deployments, on an Atlassian API token. It has no auto-merge: the app waits for the checks and merges itself, and says so. Turned off or stopped, it says so on the agent’s card.
- Gitea, Forgejo and Codeberg have a plugin shipped with Escouade: draft pull requests, merge, auto-merge on a protected branch, statuses, Actions logs, reviews and threads. They have no deployments, and the Actions logs and reruns depend on the instance’s version: the app says so instead of failing.
- Trello is a plugin shipped with Escouade: it shows in the Plugins view under “Shipped with Escouade”, can be turned off for the app or for a project, and the sync says when it is not answering. Your Trello account and linked projects stay as they are.
- Azure DevOps and Azure Boards are one plugin shipped with Escouade, listed under “Shipped with Escouade”: your Azure Repos pull requests, their policies and pipelines, and the Azure Boards work items run apart, on the same account; the `az` tool’s token still works, and nothing changes in use.
- An agent that speaks ACP, such as Goose, becomes a harness of Escouade through a plugin without code: its manifest describes it, and Escouade launches it, speaks to it and shows its conversation, its permissions with their diff and the end of its turns. The Goose plugin is the first; its agents stay, “harness missing”, when its plugin is turned off.
- Linear is a plugin shipped with Escouade, like Trello: it shows in the Plugins view, can be turned off for the app or for a project, and the sync says when it is not answering. Your Linear key and linked projects stay as they are.
- Jira is a plugin shipped with Escouade, like Trello and Linear: it shows in the Plugins view, can be turned off for the app or for a project, and the sync says when it is not answering. Your Jira account and linked projects stay as they are.
- Cursor CLI is a plugin shipped with Escouade: its agents talk as before, but through a program of its own that Escouade starts and watches. It shows in the Plugins view under “Shipped with Escouade”; turned off, a Cursor agent says at its start that it needs turning back on, and its session is kept.
- Mistral Vibe is now a plugin shipped with Escouade too: its agents talk as before, through a program of its own that Escouade starts and watches. Turned off in the Plugins view, a Vibe agent says at its start that it needs turning back on, and keeps its session.
- Gemini CLI is a plugin shipped with Escouade too: its agents talk as before, through a program of its own that Escouade starts and watches. Turned off in the Plugins view, a Gemini agent says at its start that it needs turning back on, and keeps its session.
- ClickUp is a plugin shipped with Escouade, like Trello, Linear and Jira: it shows in the Plugins view, can be turned off for the app or for a project, and the sync says when it does not answer. Your ClickUp token, your linked lists and each list’s statuses stay as they are.
- After the merge, a done ticket’s card says where it runs (“staging ✓ · production ⏳”), and the board’s “Environments” view shows what is deployed where, the tickets waiting for production and a failed deployment with its job. On a card “In review”, “Open preview” opens the pull request’s Vercel, Netlify or Cloudflare Pages preview.
- `escouade-plugin test`, `validate` and `dev` play a plugin as the version of Escouade you choose (`--escouade 2.2.0`), to write for a version to come.

### Changes

- The “Harness” menu beside “New agent” only lists the harnesses ready to serve: installed, with an account. Those missing or without an account are set up in Settings › Harness and Settings › Accounts. Thanks to @Metalzoid (#21).

### Removed

- The code index is removed: measured with real agents on changes in several places, it saved neither tokens nor oversights, and each harness finds the code with its own tools. Its databases are erased from your machine at the update, and the search by meaning of the memory and the docs is now set in Settings › Projects › Every project.

### Fixes

- An agent’s estimated cost follows Anthropic’s current price list: Claude Fable 5.2, Sonnet 5.5 and Haiku 5.5 were counted at older models’ prices, and Haiku 5.5 takes its higher prices past 100,000 prompt tokens.
- Settings: opening a project that has a logo no longer spreads the logo over the whole window. It stays in its tile, at the top of the page.
- macOS: 2.2.0-beta.3 closed a few seconds after it started as soon as a WASM plugin started (Claude Code first of all). The app may now run the code the plugins’ engine compiles.
- Remote Control: an agent created just as you turn the setting on for all agents now keeps its Remote Control. It could lose it silently until the setting next changed.
- Copilot CLI reads a command the way its shell does: `git add x; node evil.js` and any chained, redirected or out-of-worktree command now gets a card, and so does a write in `.git`. That write gets a card on Cursor, Gemini, Mistral Vibe and the ACP harnesses too.
- A private project's fence and read-only mode now hold when a harness plugin restarts, for instance after a language or network change. A fenced agent no longer gets "For this session" on Copilot CLI, and a `git commit` that reads its message from a file gets a card. A Cursor, Gemini or Mistral Vibe agent also keeps its session: its messages no longer stay waiting after a restart.
- A harness described by a third-party plugin no longer gets the trust of Escouade’s own plugins: it can’t claim a fence to enter a private project, nor set variables like `NODE_OPTIONS` or `LD_PRELOAD`, and the install window shows all it will run.
- Gemini CLI: what the model writes can no longer raise an agent's mode. Writing “[MODE_UPDATE] yolo” was enough to remove its permission requests; only you can raise a mode.
- ACP agents and Copilot: a path with `..` no longer counts as inside the agent's folder, so a write outside it asks you first.
- GitHub and GitLab no longer follow a next page outside their API: the token only goes to them.
- Trello, ClickUp, Linear and Jira read large answers as the code hosts do, without hitting the 1 MB limit.
- Turning the autopilot off or the pause on a red CI also holds back the tickets a start pass under way had not launched yet.
- A plugin that decides permissions starts as soon as it is installed, updated or switched back on: its rule applies to the very first request.
- Fable’s quota bar is named “Fable 7d”, like the other windows, by its length.
- An agent saved on a harness this version doesn’t have (a later version’s, or a removed plugin’s) is read and kept with its conversation, marked “harness missing”; it doesn’t start, and no agent is created on that harness.
- The install window of a plugin with no program no longer says Escouade does not filter its network: its webhooks go to the declared host only. It also says what sets off each webhook, and names the store once.
- Two tickets approved at the same moment no longer get the same decision number. A duplicate already there no longer crashes the Decisions view: it shows both.

## [2.1.5] — 2026-11-08

### Fixes

- **Antigravity CLI is turned off:** with agy 1.5, its agents could run a command or write a file without asking you, even in “Ask”. Escouade no longer starts it and says so in Settings › Harness; it comes back with a fix.

## [2.1.4] — 2026-11-07

### New

- **Beta versions:** the “Receive beta versions” option (Settings › About, unticked by default) lets you try the next versions before everyone else. Unticked, Escouade ignores the betas; an app on a beta says so beside its version.

## [2.1.3] — 2026-11-06

### Fixes

- **Quotas that stayed frozen:** an account could show 37% over 5 h while at 100%. When the quota server stopped answering, Escouade took the last value known to an idle agent for a fresh reading. It no longer lets it overwrite a newer value, asks the server less often, and the quota panel says how long ago a value was read.

## [2.1.2] — 2026-10-31

### New

- In Settings › Accounts, the small square of each “Reserved for projects” chip lights up in the project’s colour when the account serves it, and turns grey otherwise. Thanks to @Metalzoid (#19).
- A message posted while an agent works can still be edited or cancelled before it reaches it: it waits a few seconds, or until the end of the turn with Cursor and OpenCode, and can also go at once. Thanks to @Metalzoid (#18).
- The “PR and CI” tab of the right panel shows the pull request of the agent’s branch: its CI check by check, the log of a failure, “Re-run failed jobs” in one click, its reviews and its deployments. Without an agent it lists the project’s open pull requests, and an agent’s card tells the state of its CI beside “#41 → main”.
- The automatic choice of the account judges each window by its length: a full 5 hours puts an account on hold until it starts again without weighing on what follows, and the week (or the month’s credits) is judged by its pace — a week at 88% that starts again in 3 hours is still a good choice, one at 60% on its second day goes behind the others. An account at 95% or more always goes behind the others. The order of the accounts stays the priority, and the messages say when it is the pace that decides. Thanks to @Metalzoid (#20).

### Fixes

- Starting branch `origin/x`: a new agent starts from the local `x`, moved forward if needed, no longer from another agent’s branch that tracked `origin/x`; agents’ branches no longer track their base. Thanks to @Metalzoid.
- Fable’s own quota has its bar, “Fable · week”, and now holds back Fable’s tickets and agents alone: at the threshold they change accounts or wait, the other models go on. A Max plan without a 5-hour window no longer shows a 5-hour bar stuck on an old value.
- Uncommitted files no longer blink at each refresh: “No file changed by this agent” and the list stay shown as long as nothing changes.
- A workflow you delete, in Settings › Projects › Workflow or by erasing its file, no longer comes back at every reading or restart: the “Deleted” list keeps it, with “Restore”. And “No workflow for this project”, in the assistant or the settings (and in `.escouade.yml`), stops their reading and writing.
- Two tickets worked on at once no longer propose a decision under the same number: a proposed decision has no number and gets the register’s next one when it is accepted, and the pages and tickets that cite it follow.
- Approving a ticket is no longer refused for “uncommitted changes” after the spec was compared to the code: its gaps and date stay on this computer instead of being written in the pages, and the Docs tab still shows them.
- “Write a first spec from the code”, and every new discussion, closes its window and opens the discussion with its first message even when new agents open in the harness terminal: a discussion always stays in its conversation, where Escouade refuses its writes.
- The card of the tickets “Plan tickets” made now matches the subjects’ cards in the Docs tab: nothing spills out of it, it says how many tickets have started, “Undo” only shows for those not started yet, and it folds once all have started or closes.
- A discussion that can’t start no longer leaves an agent behind: the window says why and keeps your choices, to start again or switch accounts.
- On Linux, Escouade no longer reads every project’s git in a loop while nothing changes, which could keep the window busy and freeze it; a line of several megabytes in a diff is now only partly shown.
- The interface no longer freezes during a long operation (a big folder, git, a lock): it stays responsive while the command works, and the log notes slow commands and window pauses to diagnose them.
- When the interface’s page stops dead, Escouade reloads it without reopening the project it showed and offers to reopen it: a project that brings the page down no longer freezes the whole app.
- The output of a tool that read a binary file is shown cleaned (control characters made visible, terminal colours removed) instead of being lost, and a very long output is shown in parts.

## [2.1.1] — 2026-10-29

### Fixes

- On Linux, opening some projects crashed Escouade’s page, which looked frozen: a flaw of the AppImage’s web engine in laying out some paragraphs, which the app no longer uses on Linux or macOS.

## [2.1.0] — 2026-10-29

### New

- A spec imported into the Docs tab becomes the only one agents follow: they are told the old file is no longer the spec, and nothing touches it.
- Gemini CLI becomes an eighth harness: its agents converse in Escouade over ACP, with its models, its modes, its plan to approve and its questions, each in its own configuration folder; not yet tried with a real account.
- Gemini CLI has its accounts, each signed in to Google by gemini in a terminal of the window or by its API key, writes its texts with gemini -p, goes on by itself after its usage limit, and its “Gemini CLI view” opens its interface on the agent’s session.
- Antigravity CLI, Google’s agent, becomes a seventh harness: its agents converse in Escouade with its models, its efforts and its Plan mode, and what it refuses during a turn is asked of you at the end of the turn, then taken up again.
- Antigravity CLI has its accounts: the machine’s, added and signed in by agy in a terminal of the window, and others by their Gemini API key; when its quota is spent, the agent waits and goes on by itself, or moves to another account.
- The “Antigravity CLI view” opens Antigravity’s interface in a terminal, on the agent’s conversation: Escouade follows its messages, tools and turn ends, gives it its MCP server, and going back to the conversation resumes the same conversation.
- Mistral Vibe becomes a sixth harness: its agents converse, ask their permissions and their questions in Escouade, with its models, its modes and a Plan mode played by Escouade.
- Mistral Vibe has several accounts, each by its Mistral API key, and shows what each turn costs, in the conversation, the status bar and the statistics; at its rate limit, the agent goes on by itself a minute later.
- The “Mistral Vibe view” opens Vibe’s interface in a terminal, on the agent’s session: Escouade follows its messages, tools and turn ends, gives it its MCP server, and going back to the conversation resumes the same session.
- A code index, offered when a project is added and in its settings, lets agents find code faster and for fewer tokens, with nothing leaving the machine; the statistics show what it saved, in tokens and dollars.
- A project’s agents share a working memory, whatever their harness: they note in it the project’s ways of doing and its pitfalls, and Escouade offers once to bring in what Claude Code had remembered.
- The project’s documents have their drive in the Docs tab: folders, drag and drop and a search; a file dropped (PDF, Word, Markdown, text) is read on your machine and filed in the right folder by itself, and each one says whether the agents read it and how many times it is cited.
- A Docs tab joins Agents and Kanban: the product’s specification, by subject on a map that shows where each subject stands against the code, its pages in a tree, to read, edit and share with the team in one click; a spec the project already has is imported, cut by its titles.
- The decisions on the product have their register, numbered and dated: where each comes from, what it changed in the spec, and “Accept” in one click; an accepted decision is no longer rewritten, a new one replaces it, and the one a ticket’s agent left is accepted when you approve the ticket.
- “New discussion” in the Docs tab: discuss the spec with a spec writer agent, or brainstorm with a product agent that thinks about uses, GDPR and what other trades do; what they propose shows page by page and is poured into the spec in one click, without them ever touching the code.
- The spec follows the code: a ticket’s agent updates the pages it touches and leaves a decision, then, once the ticket is approved, an agent compares those pages to the code and shows the gaps on the map of the subjects and at the top of the page, to settle in one click; “Compare to the code” does it again on demand.
- “Plan tickets” turns the changes of the spec into tickets: a planner reads what changed, the code and the board, then makes the tickets needed in “To do”, without duplicates and without starting them, linked to the pages they implement; “Undo” removes them.

### Fixes

- A new agent of a harness without an Auto mode (Cursor CLI, Mistral Vibe, Antigravity CLI, Gemini CLI, OpenCode) starts in “Ask”, no longer in an Auto it doesn’t have.
- “Approve the plan” resumes in the mode the agent was in before Plan, Auto for instance, instead of “Ask”, with every harness; the button says which mode.
- A ticket launched by hand starts even past “Pause above quota”: that threshold now holds back the autopilot alone.
- A ticket launched by hand that can’t start says so, with the reason, instead of staying in “To do” without a word.
- Under WSLg, links, files and folders open in Windows, instead of doing nothing.

## [2.0.5] — 2026-10-27

### Fixes

- An update found, by “Check for updates” or by the automatic check, also shows in Settings › About: downloading, then ready with “Restart now” and what’s new.

## [2.0.4] — 2026-10-27

### New

- Azure DevOps becomes a code host, on dev.azure.com as on Azure DevOps Server: connect your organization with a token or through `az`, then open an agent’s pull request, follow its builds and reviews on its card, and hand it a failed build or the feedback to fix.
- Azure Boards becomes a Kanban source, on the same Azure DevOps account: import a project’s work items with their acceptance criteria; their state and comments follow their ticket, and its agent’s pull request is linked to them.
- The agent and branch of an imported ticket carry the original ticket’s key and its title (`proj-123-fix-the-login`, `45-…`), as its pull request does: your tool links them to the ticket.
- The Workflow tab shows where each agent is: its steps done ticked, the one it is on, and the next marked “Next”, with both ends of a choice; its line and its card’s tooltip say “Next: …” too.
- The Workflow tab can also be read as a diagram, which brings out the loops, the ways back and the choices, and where each agent is; it enlarges over the whole work area, and “Copy as Mermaid” gives the workflow to paste into a doc or a pull request.

### Fixes

- Through the MCP server, an agent’s or a ticket’s model and effort are checked against its harness (Codex, Copilot CLI…), not Claude Code’s: a Codex project accepts GPT-6-Luna, and `list_projects` gives each project’s models.
- In the widened projects rail, a click on a project’s name opens it, as a click on its tile does.
- The name on your shared tickets is taken from git when you gave none: “Share” no longer asks for it, and Settings › Application shows it filled in.
- A setting with wide choices, like “When I approve a ticket” in the “New project” assistant, no longer has its label squeezed word by word: its choices go under it when they do not fit beside it.
- The card of an agent asking a question fits in the agents’ sidebar at any width: a long choice wraps, and its status, its question and its branch are no longer cut at the edge.

## [2.0.3] — 2026-10-27

### New

- Escouade reads your project’s workflow from the skills, commands and sub-agents of your harnesses (`.claude`, `.agents`, GSD, Superpowers, a `PROMPT.md` loop…), at no cost, and follows each agent through it in real time, with its history.
- The Workflow tab of the right panel shows its steps, their ways back and each agent on its own. An agent’s card says its step, its conversation marks each entry in a step, and the loop of the tickets is followed there as a “Tickets” workflow.
- In Settings › Projects › Workflow, you correct the steps, and “Refine…” has a short agent make them more precise, on request and with its cost said first. The configuration is kept in the repository’s `.escouade/workflows/`: commit it for the whole team to see the same.
- The MCP server reads the workflows: `get_workflow`, and `workflow` in `list_agents` and `get_agent_summary`.
- A ticket of the Kanban can be shared with the team: Escouade writes a file of it in the repository, keeps its status up to date, and you commit it with your work. For your teammates, it lands in “To do” with your name; their autopilot never starts it, but they can start it by hand.
- GitLab Issues becomes a source of the Kanban, on gitlab.com as on your own instance, with the GitLab account already connected as a code host.
- ClickUp joins Jira, Trello, GitHub Issues and Linear: a list linked to each project, its tasks imported with their checklist as criteria, then their status and a comment as the ticket moves on.
- The status bar shows the branch of the agent open and the state of its pull request, which a click opens. Its picker moves the agent’s worktree to an existing branch, and the agent learns it with your next message.
- An agent’s pull requests are found on the branch it really is on, whoever opened them, from a fork included. Thanks to @Metalzoid (#17).
- The quota projection now has three settings in Settings › Accounts: “Above 80%” (the default), “Always” and “Never”. Each meter’s tooltip always gives it. Thanks to @epommereuil (#16).
- The sidebar of the agents and the Kanban widens by dragging its right edge, and the side panel closes by its × button.

### Fixes

- `/compact` now really compacts the context of a Codex, Copilot CLI or OpenCode agent, instead of reaching the model as a message.
- The commands menu also opens on a `/` typed in the middle of a message, after a space.
- Settings › Integrations sets the code hosts (PRs, CI) apart from the Kanban’s ticket sources, and the import window offers to link your GitHub repository or GitLab project in one click.
- On Linux, Escouade’s window has its own icon under Wayland (WSLg, GNOME, KDE), no longer Tux’s.
- Pasting on Linux no longer holds the window: the image is read only when the clipboard has one, and a clipboard that does not answer is said within three seconds.

## [2.0.2] — 2026-10-26

### Fixes

- A very long description no longer hides the fields of a ticket’s form: the window scrolls down to the criteria, the account, the model and the other fields, and its buttons always stay in view.
- The branch picker no longer flickers on hover: its list no longer scrolls under the mouse and the branch’s description keeps its height, as “Open a file”, the search through conversations and the editor’s definitions no longer scroll on hover.
- The “PR and CI” tab of the Git panel announces the code hosts for 2.1, no longer “after 2.0”.

## [2.0.1] — 2026-10-25

### New

- A project’s tile in the projects’ rail can say something other than its initials: up to three letters or an emoji, or the logo of your choice in their place, in Settings › Projects or in the “New project” assistant. The agents waiting and those at work stay readable over it.
- Cursor CLI becomes the fifth harness: a Cursor agent converses in Escouade, asks its questions and permissions there, proposes its plan to approve and keeps its tasks and subagents in the Plan banner. Its “Always” becomes “For this agent”: the rule holds for that agent alone, never for your Cursor config.
- Cursor CLI takes several accounts: another Cursor account is added by its API key, kept in the system keychain. Its usage of the month opens in one click on Cursor’s dashboard, and a turn stopped by its usage limit says so on a card, with where to go on.
- Written texts (an agent’s name, a commit message…) can go through Cursor CLI, and a Cursor write refused by a hook shows as failed in the conversation instead of passing for done.
- A project can show a label under its tile, its name or a shorter text, and the projects’ rail widens by dragging its right edge: wide enough, it shows each project’s name beside its tile, as a list. The width chosen is kept for the whole app.
- Settings › About offers to buy a coffee to support Escouade, as do the site, the documentation and the repository’s GitHub page.
- The Cursor CLI view opens Cursor’s interface on the agent, in a terminal: Escouade follows its messages and the end of each turn there, and its band says what it doesn’t see (permissions waiting, results, tokens). Cursor keeps a conversation of its own there, which Escouade links to the agent’s both ways.
- A project can be a folder that holds several git repositories, one per subfolder (front, api, infra…): Escouade finds them, shows each one’s branch and changes, and gives every agent a worktree of each repository on one branch. Merge, pull requests and a ticket’s approval happen in each repository changed, and nothing is merged while one of them can’t be.

### Fixes

- The images and files an agent sends you now show in its conversation: its caption, the images as thumbnails to see full size in a click, the other files to open or find in their folder. The images stay visible even once their folder is gone, and those of a message in Markdown show too.
- The models menu of a Codex, Copilot CLI, Cursor CLI or OpenCode agent offers every model of its account from the start, no longer a stand-in model alone: they are read as soon as the account is added and at startup, without starting an agent, kept from one start to the next and read again every day. Until they are read, the menu says so.
- The model a Codex account’s `config.toml` picks shows in its menu, marked “from config.toml”, even when Codex doesn’t list it.
- A harness installed while Escouade runs (`npm install -g @openai/codex`…) is found without restarting it: when the window comes back to the front, when the “Harness” menu opens or with “Search again”.

## [2.0.0] — 2026-10-24

### New

- Escouade has a light theme: Settings › Application › Display › “Theme” offers System, Light or Dark, applied at once, title bar included. By default, it follows the one of Windows, macOS or Linux.
- Projects move to a rail on the left, like Slack’s workspaces: a tile per project, with its agents waiting and at work, dragged or moved by Alt+↑ and Alt+↓. The title bar keeps the name of the project on screen and the search; the status bar shows the quotas of each harness at work.
- The list of agents is redrawn: the agent waiting goes first with its question, which you answer in a click or with 1, 2… without leaving the conversation open (several questions and permissions too; Ctrl+J puts the focus on its card), and each card says what the agent is doing (“Editing src/auth.ts”), whatever its harness, what it changed, or what still runs once its turn is over. The arrow of “New agent”, or Ctrl+Shift+N, opens the menu of the harnesses, numbered.
- The conversation is redrawn: a header with the status in a pill and the agent’s figures, its actions under “…”, the tool calls of a turn in a single thread, and a floating message field where dictation and dropped files happen. A message refused for want of an account says so in the conversation, with “Add an account…” a click away.
- The “Plan” banner is redrawn in the conversation’s column: a segment per task, then each task with its state, the subagent working on it and the model it really runs on, whatever its harness, what it is doing and what it waits for.
- The Kanban is redrawn: columns without frames, cards that show their criteria checked, the loop in squares, what the agent is doing and what it costs, and the ticket to review in amber with “Approve” and “Test”. In a ticket’s form, every field has its label, the description takes all the free room and “After” opens as a menu.
- Git is redrawn beside the conversation: “Uncommitted” and “History” tabs, the files with their letter and their counts, the diff in a frame, “Commit…” and the merge at hand. The history draws each agent’s branch joining the main one, and tells which agent made each commit.
- Terminals and launches are redrawn: a command’s log tells its state, since when it runs, its command, its folder and the worktree it runs in, and the notification of a command that crashed has “View the log”. Terminals follow the light or dark theme at once, and the “Test” window tells who wrote the commands before they run, then each step with its time. In a short window, Launch and Terminals fold to their title, which unfolds them with a click.
- The editor is redrawn: folders holding changes are marked with a dot, lines added or modified with a green or amber mark in the margin, and the search in the file floats over the text with its count (“1 of 3”). It follows the light or dark theme at once, and “Open a file” and the search through the conversations get the same look.
- The overview and the statistics are redrawn: the agents waiting for your answer first, answered on the spot, then each project’s, and “Awaiting” for an agent whose turn is over but not its work. The statistics show four figures, each day’s tokens in columns with their detail on hover, and the cost by project, by model and by harness, readable in both themes.
- In the Codex or Copilot CLI view, an amber band tells when the harness asks whether it may trust the agent’s folder; the OpenCode view reminds that Escouade keeps the conversation’s thread.
- Windows are redrawn: the “New project” assistant and its rail of steps, “Add an account” with the harnesses in segments and the sign-in in a frame, “Open a PR” telling which uncommitted files are left out, and the notes of an update. Buttons draw their icon, and menus have the preview’s entries.
- The settings are redrawn: their tabs in three groups, a new “MCP server” tab among them, each harness with its state and version, each account on a card with its quota and its new agents’ settings, and all that happens at a quota’s limit gathered in Accounts. An update that does not download stays told in About, with “Download in the browser”.

### Fixes

- A message sent right after the one before, before that one is taken, is no longer lost: it leaves the field and goes right after it.
- An agent’s header no longer overflows when the files and history panel is open or the window is narrow: it puts away its figures, then the words of its buttons, and moves the layout into “…”, always keeping the agent’s name and status.

## [1.8.14] — 2026-10-24

### New

- On Windows, the installer and the app are signed by GAGNAIRE DEVELOPPEMENT: Windows says who publishes them, and the SmartScreen warning fades as this signature builds its reputation.

## [1.8.13] — 2026-10-24

### Fixes

- The “New project” assistant now sets everything a project has at its creation: default harness, “Private project” with the accounts to reserve to it, and the whole Kanban. .escouade.yml also shares “Private project” and the model, effort and mode of the ticket agents; what belongs to each person (accounts, remote control, tickets in parallel, autopilot) stays on their machine.

## [1.8.12] — 2026-10-23

### New

- Each project chooses the branch its new agents’ worktrees start from: the folder’s, the board’s target branch or a branch of your choice, which becomes their base and that of their PR. “+ New agent” can choose another one for an agent, including for a branch you create. Thanks to Metalzoid on Discord.

### Fixes

- Settings › Harness no longer talks about the tested versions: a newer version of a harness shows like the others, with no warning. Only what keeps it from starting is told, like a version too old and the command that updates it.
- An agent without an Escouade worktree that works in a worktree of its own (made by Claude Code, or one it went into with a `cd`) now follows the pull requests of that branch: its header shows its branch and “Open a PR” starts from there, never from the branch of the project’s folder nor from another agent’s. Thanks to Metalzoid on Discord.
- An agent stopped by “OAuth session expired and could not be refreshed” while its account is signed in goes on by itself. If the account really must sign in again, its card says so and the agent goes on once signed in.

## [1.8.11] — 2026-10-23

### New

- A new agent’s worktree is created at its first message: the agent is named first, then its branch and its folder take that name, and its setup runs in that folder. A setup script that uses it for its local address or its database gets the right name. A per-project setting, on everywhere, gives back the old behavior. Thanks to MrKayJayDee on Discord.

## [1.8.10] — 2026-10-23

### New

- A ticket has “Account”, “Model” and “Effort” next to “Harness”: its agent always starts on what you choose, and a ticket set on an account stays there, waiting for its reset rather than switching accounts. By default, “Auto” says what it will give: the current account, the Kanban’s model and effort.
- “New agent on a branch…” also creates the branch you type, from where a new agent starts, and the worktree’s folder is named after the branch (`feat/signup` gives `signup`): a setup script can use it for its local address or its database. Renaming an agent renames its branch too, unless it is pushed already, has a pull request or was there before the agent. Thanks to MrKayJayDee on Discord.
- Through the MCP server, an agent now acts on every project that is not private, not only its own: your back end’s agent can create, edit and start your front end’s tickets, and write to its agents. A private project stays reserved to its own agents. Thanks to Cédric on Discord.

### Fixes

- The `.escouade.yml` Escouade writes passes Prettier: its lists are indented the same way at the root as in a group, and its values take quotes only where YAML requires them.
- Claude Code’s commands (`/compact`, `/cost`, `/context`, `! git status`…) and the wake-up of a `/loop` no longer show with their tags in the conversation: the command as typed, its output under it, its error in red, in conversations saved before too.

## [1.8.9] — 2026-10-22

### New

- The status bar tells where each quota will end at its reset if you keep your pace (“→ 64 %”), and OpenCode’s day cost at midnight: you see in time when to slow down. A setting in Settings › Accounts turns it off. Thanks to @epommereuil (#12).
- A subagent shows the model it really runs on, even when its call names none, with every harness. Thanks to @epommereuil (#14).
- Agents can start from the Kanban’s target branch rather than the folder’s (a box in Settings › Kanban), and the menu next to “New agent” makes one without a worktree, or in a worktree. Thanks to @Metalzoid, whose PR #6 started the idea.
- Settings › Integrations has a “Code hosts” section: connect GitHub, GitLab, Bitbucket or Gitea / Forgejo, several instances each, and see whether a token has expired or which permissions it lacks. Each project finds its account there through its remote, and the github.com account is GitHub Issues’ one too.
- Escouade can read and drive GitHub pull requests (github.com, GHE.com or your company server): open, merge, checks, logs, reruns, reviews and deployments, while sparing your API quota.
- An agent opens its pull request in one click, from its conversation’s header, its card’s menu or the branch picker: its branch is pushed, and a title and description are proposed for you to review. Its card then follows the pull request and its CI, and “Agent fixes it” or “Agent addresses the feedback” sends it the failed checks or the comments, only when you click. Thanks to @Metalzoid, whose PR #7 started the idea.
- An agent whose turn is over but that is still waiting on something no longer says “Done”: its card says “Awaiting”, or the time Claude Code will wake it up, and its tooltip lists what goes on. The agents it drives through the MCP server are listed under its card while they work.
- A project can be private (Settings › Projects): the agents of the other projects no longer see it through the MCP server, and its own see it alone. You and Claude outside Escouade still see everything; a setting makes every new project private.
- Agents no longer read a private project’s files either (folder, worktrees, Escouade’s data, harness sessions), nor its own agents those of the others. The project’s settings say, harness by harness, whether it is a guard or a real barrier.
- The worktree of a done ticket, whatever the approval, or of a deleted one goes on its own, without ever losing work: if it holds uncommitted changes or commits neither merged nor pushed, it stays, and you’re told. “Clean up” in Settings › Projects tidies up those of archived agents.
- Nothing of a private project goes to another through Escouade either: the “New project” assistant doesn’t offer to copy its setup, and says so, and what Escouade writes to the agents never names another project.
- A private project offers to reserve it an account, so that the harness’s sessions, memory and history are shared with no other project, and flags an account still shared. Its agents no longer switch to a shared account by themselves at the usage limit, unless you allow it.
- A `.escouade.yml` in the repository shares the project’s settings with your team (worktrees, launch, Git, Kanban): Escouade uses it as soon as the project opens and reads it again when it changes, but runs none of its commands without your approval. “Export to .escouade.yml” writes it from a project that is already set up.
- “Switch accounts at” (Settings › Accounts) moves an agent to another account when its own reaches 80, 90 or 95% of its quota, at the end of its turn, never in the middle of its work; the conversation and a notification say so. By default, “At the limit”: nothing changes.

### Fixes

- An agent archived right after it was created no longer leaves a process running that held its folder: the worktree of a deleted or validated ticket goes instead of staying, sometimes minutes later.
- A second Claude Code account no longer runs as the first one’s identity when your environment sets `ANTHROPIC_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN` or `ANTHROPIC_AUTH_TOKEN`: its quota finally moves on claude.ai.
- When an account goes on in extra usage at 100 % of its quota, the status bar says so: its running agents stay on it, only new ones go to the other account.
- With live transcription on Deepgram, a sentence whose stream breaks is no longer lost: it goes whole, as without live transcription.
- Local dictation and voice conversation (Whisper) are much faster, above all on Windows: a sentence is transcribed there in 2.5 s with large-v3-turbo instead of over a minute, and in a quarter of a second with base.
- An agent that scheduled a turn for later (`/loop`, a scheduled task) is no longer stopped for being idle before that time: its wake-up happened in the stopped process, so never.

## [1.8.8] — 2026-10-20

### Fixes

- With live transcription, the voice conversation no longer cuts the starts and ends of your sentences, nor the words said more softly after a pause: the whole sentence goes to the service, and its text comes a moment later.

## [1.8.7] — 2026-10-20

### New

- With online transcription, the text writes itself as you speak, in dictation as in the voice conversation, and the sentence is ready a moment after your last word. A box in Settings › Voice turns it off for each service.

## [1.8.6] — 2026-10-20

### Fixes

- With online transcription, the voice conversation also sends what you say to the chosen service (ElevenLabs…), as dictation does: on Windows, each sentence no longer takes tens of seconds to be understood.

## [1.8.5] — 2026-10-19

### Fixes

- Stopping an agent can no longer cut an update of Claude Code half-way, which could make the `claude` command disappear: Escouade updates it itself, every day (a switch in Settings › Harness). A Claude Code that cannot be found is reported with the command that reinstalls it.

## [1.8.4] — 2026-10-19

### Fixes

- With an online voice, Settings › Voice no longer shows Piper's settings: a single line says which local voice takes over if the service does not answer.

## [1.8.3] — 2026-10-19

### New

- The voice conversation can be read by an online service (OpenAI, ElevenLabs, Mistral, Deepgram, Groq), with the same key as its dictation, and the voice of your choice, your account's own included. For dictation as for the voice, you also choose each service's model.

## [1.8.2] — 2026-10-19

### New

- In a voice conversation, the agent asks its questions aloud, one at a time, even when it has several. The choices show on screen: you answer by saying the choice, its number or your own answer.

### Changes

- Settings › Harness no longer has a "Sign in…" button: each account signs in from Settings › Accounts.

# Installing a plugin

A plugin adds a theme, a harness, a Kanban source, a webhook or tools to Escouade. This page tells how to install one, switch it on project by project, take a permission back, read its journal, update it and uninstall it.

## The view Plugins

The puzzle-piece icon of the projects’ rail, under the statistics, opens the view Plugins full screen; a second click goes back to the project. Settings › Plugins leads to the same place.

Its sidebar:

- **Store**: the catalog of store.escouade.dev, kept on your machine and searched there (see below).
- **Installed**: every plugin installed, Escouade’s like the others, under “Added”. A line per plugin: its version, “Not verified” or “In development”, the update found, where it comes from, the projects where it is on (a pill per project, a lock for a private project) and its switch for the whole app.
- **Updates**: the newer versions found, their count in amber.
- **In development**: the folders loaded in place.
- **The categories**: Harnesses, Kanban sources, Code hosts, Themes, Notifications, Permissions, Tools, Languages, drawn from what each plugin adds.

## Installing

Two buttons at the top of the view:

- **From a folder…**: the plugin’s folder, the one of its `escouade-plugin.json`. Escouade copies the plugin alone into its data (`~/.escouade/plugins/<id>`): neither its git history, nor `target/`, nor `node_modules/`, nor what Git ignores when the folder is in a repository, and of `packs/` only the module of the manifest’s version (`packs/<id>-<version>.wasm`), the one a plugin in Rust runs on, else its `plugin.wasm`. A link is never followed. The copy is pinned by the SHA-256 fingerprint of its files, its module included, which the install window shows: a copy changed afterwards loads disabled, and says so. A plugin in Rust without a built module is refused, and the refusal says what to do.
- **From a git repository…**: the repository’s address and a tag (`v1.2.0`). Escouade clones it at that tag alone and pins it by its commit.

Nothing is installed at once: the plugin is read, set aside, and the install window opens.

## From the store

**Store**, in the sidebar, shows the catalog of [store.escouade.dev](https://store.escouade.dev). Escouade reads it at the start then every 6 hours and keeps it on your machine: the header says when (“catalog read at 10:42”) and, when the store does not answer, shows the catalog kept and says so.

- **The search** runs on your machine, nothing sent: the name, the description, the keywords, the author and the id, case and accents ignored. **Verified only** keeps the plugins with the “Verified by Escouade” seal; the chips and the sidebar filter by category.
- **For <project>**, at the top: up to three plugins Escouade suggests from what it sees on this machine and in the open project, each with its reason (“vibe is installed on this machine”, “DEM-… keys in this repository’s commits”). Nothing of it is sent. “Not now” puts a suggestion away for a week, “Don’t suggest again” for good.
- **Each line** says the seal of the version offered or “Not verified”, the author, the installs and what the plugin asks for in one line (“Runs a program”, the hosts, “A secret”, or “No program”).
- **A store plugin’s page**: its description, its permissions, its versions (each verified or not, taken back by its author), the review’s summary, where it comes from, and “Report on the store”.

Escouade offers **the last version it can run**: a version written for a newer Escouade is skipped, and so is one its author took back.

**Install** downloads the version, then checks everything before the install window opens: `version.json` against the catalog’s fingerprint, the signature against the public keys Escouade embeds (the store cannot make a seal: it does not have the key), the archive and its module against `version.json`, the manifest against its fingerprint. A gap stops everything and says so (“The archive received is not the one the store published”): nothing is installed. The catalog, the archives and the revocation list go through **Settings › Advanced › Network** (proxy, the system’s certificates).

The install window then says “Verified by Escouade” and “Signature: checked here, by the app”; for an unverified version, a band: “Nobody has reviewed this version. It comes from the store, its archive is the one its author published, but nothing says what its program does”, and the button “Install anyway”.

**Install verified versions only**, at the top of the installed ones and in Settings › Plugins › Security, refuses any version of the store without a seal, at an install as at an update. It also holds for **folders and git repositories**: one of them is accepted only if it is a verified version of the store, the same id, the same version and the same files; the install window says so (“The same as the verified v… of the store”). Otherwise the refusal says why: turn the setting off to install it anyway. **Development mode** is a gesture of its own, which the setting does not cover, and its window says so. The setting is on for a new installation; the update to 2.2.6 turns it on if no third-party plugin is installed, and keeps your choice otherwise.

**Third-party harnesses**, in Settings › Plugins › Security: a harness a third-party plugin describes runs a program of your machine out of the sandbox. On “Ask” (the default), its first launch opens a window that says its whole command: the program found, its arguments, those of the resume and of the version, the variables it adds and removes. “Allow and launch” keeps your agreement for this exact command; an update of the plugin that changes it asks you again. “Refuse” leaves the agent stopped, and its conversation says so. On “Refuse”, no harness of a third-party plugin is launched. The harnesses of Escouade’s plugins ask nothing.

A plugin installed from a folder or a git repository whose id is on the store says so on its page, with “Move to the store’s v…”: the same window, your choices kept.

**Open in Escouade**, on a plugin’s page of store.escouade.dev, is a link `escouade://plugin/<id>`: it starts Escouade, or brings it to the front if it is open, on the plugin’s page in the view Plugins (its installed page if it already is). **A link never installs anything**: installing stays your gesture, from the page, in the window that shows its permissions. A link Escouade cannot read is said (“Escouade can’t read this link, nothing was done”), and so is a plugin the catalog does not have, and nothing else happens. The installer registers the link with the system (Windows, macOS, the `.deb` on Linux); an AppImage registers it itself when it starts.

> [!NOTE]
> If you accepted the usage statistics, an install from the store is counted on the store (`POST /api/v1/installs`: the id, the version, “install” or “update”, nothing else) and in Escouade’s statistics (“plugin installed from the store”, without its name). Without your consent, nothing is sent.

## In the browser, on a server

Escouade open in a browser (the [browser client](browser-client) of a server started with `--browser`) has the same view Plugins, on the rail: the server’s plugins, their settings, their pages, the store and the updates. Plugins are installed on the server, and the server checks the catalog, the archives and the signatures.

- **From the store** and **from a git repository**: as on the desktop.
- **From a folder…** shows the server’s folders (not your computer’s): choose the plugin’s, or type its path, then “Read the plugin”. To install a plugin that is on your computer, copy it to the server first, or publish it in a git repository.
- **Load a folder…** (the developer mode) is not done in the browser, and says so: a plugin is worked on with Escouade on the computer you write it on.
- **Open in Escouade**, on store.escouade.dev, does not reach the browser: “Copy the identifier”, then search for it in the Store of the view Plugins.
- **Links** (“Report on the store”, the store’s page) open in a new tab, without saying where they come from (`noopener`, `noreferrer`); a link that is not `http` or `https` does not open, and that is said.

Escouade’s window connected to a server does the same for “From a folder…” and “Load a folder…”.

## The install window

It tells, before anything is installed:

- **who made it**: its name, its author, its version, its license and its id;
- **where it comes from**: the folder, or the repository and the tag; its version and its commit; its fingerprint; its signature, “None” outside the store. A plugin from outside the store is **not verified**: nobody has reviewed it, and the window says so first;
- **what it adds**: its themes, its harnesses, its webhooks, its settings…, and where to find them;
- **what it will be able to do**, permission by permission, the strongest first:

| Permission | What the window says |
| --- | --- |
| `run.command` | “Does not start”: Escouade no longer starts a native program, whatever the plugin’s origin |
| `run.js` | “Runs inside Escouade, isolated”: a program in WASM, with no access to the disk outside its folder |
| `permissions.decide` | “Decides your agents’ permissions”, in red |
| `permissions.commands` | “Runs commands”, and which |
| `permissions.events` | “Gets these events”, and which |
| `permissions.network` | “Connects to”, and the host: enforced for a `run.js` or `run.wasm` program and for webhooks, which Escouade only sends to those hosts |
| `permissions.secrets` | “Keeps a secret:”, and its name |

“Install anyway” installs the plugin; “Cancel” erases what was set aside. A manifest that does not hold opens no window: the reason shows at the top of the view, field by field (see [the manifest](plugins/manifest)).

## Escouade’s plugins

Some of Escouade’s integrations are plugins, written by Escouade, reviewed and signed on the store, and in the installer (see below): plugins like the others, with the same page (what they add, their permissions, their journal). They run in WASM inside Escouade, like any plugin. They are on everywhere from the start, but in the private projects.

| Plugin | What it serves |
| --- | --- |
| GitHub | The GitHub code host (PRs, CI, reviews, deployments) and the GitHub Issues source, on one account. See [integrations](integrations). |
| GitLab | The GitLab code host, gitlab.com and your instances (merge requests, pipelines, discussions, deployments). GitLab Issues, on the same account. |
| Bitbucket | The Bitbucket Cloud code host. |
| Gitea / Forgejo | The code host of Gitea, Forgejo and Codeberg. |
| Trello, Linear, Jira, ClickUp | The board’s ticket sources. Azure DevOps serves both the code host and Azure Boards. |
| Claude Code, Codex, Copilot CLI, Cursor CLI, Gemini CLI, Mistral Vibe, OpenCode, Antigravity CLI | The [harnesses](harness): each one has its agents talk through a module. |
| ACP | The [ACP harnesses described](plugins/harnesses) by a plugin, like Goose. |
| isola | The isola launch environment, for [test launches](testing). |
| OpenAI, Groq, Mistral, ElevenLabs, Deepgram | The online voice services (see [Settings › Voice](settings-voice)). |

- **Switching them off**: their switch, for the whole app, or their Projects tab, for one project. Nothing they did is lost, and your choices are kept for when you switch them back on.
- **What shows**: a code host switched off or stopped no longer follows the PRs, and the agent’s card and Settings › Connected services say so; a source switched off stops its sync, which says why; a voice service switched off leaves Settings › Voice, and dictation goes back to local; the agents of an ACP harness stay, marked “Harness missing”.
- **Uninstalling them**: as any plugin. A new version is offered in the Plugins view, never installed by itself. A plugin by another author cannot take their id (`dev.escouade.*` is reserved); it can serve the same service beside them, and the account says which one serves it.

## Escouade’s plugins in the installer

Since 2.2, Escouade’s plugins come with the installer, signed as on the store, and install **with no network**. Escouade installs only those your configuration uses:

- **a harness**: an account of that harness in Settings › Accounts and harnesses, or an agent on it;
- **a ticket source or a code host**: a project that uses it (its source, or the remote of its repository), or an account of that service already connected;
- **a voice service**: chosen “Online” for dictation or the voice, or whose key is kept;
- **isola**: a project with an `.isola.toml`;
- **Discord, Slack, High contrast, Team rules**: only if you have them already.

What Escouade cannot read surely (a damaged settings file, a project on an unplugged disk) installs what could be needed: an update never makes you lose what worked.

- **An update from 2.1** installs what your configuration uses, without a click. The other plugins leave the list, their settings kept.
- **A first installation** installs nothing by itself: “Add an account…” on a harness installs its plugin, then adds the account.
- **Later**, the gesture that needs a missing plugin installs it and says so (“Plugin Codex installed”): adding an account, choosing a source or a harness for a project, adding a project, connecting a code host, choosing a voice service, testing an isola worktree. No extra window: the gesture is your consent.
- **The Plugins view** lists the others under “Offered by Escouade” (“In the app, nothing to download”): “Install” installs them in one click. The lists of choices (harnesses, sources, code hosts, voices) offer them all, installed or not.
- **A plugin you uninstalled** is not put back at the start: only by a gesture that needs it, or by “Install”.

## Switching on for the app or by project

- **For the whole app**: the switch of its line, or “Switch off” on its page. Switched off, nothing of it runs and no project gets it; its instance is stopped.
- **By project**: the Projects tab of its page, a line per open project. An installed plugin is on in every project, **but the private projects**: a private project is off by default, and the line says so (“nothing reaches it”). Switching it on there is a choice made one by one; the line then reminds that Escouade cannot keep a program from reading the disk.
- **A harness plugin** (Claude Code, Codex, Copilot CLI, Cursor CLI, OpenCode, Gemini CLI, Mistral Vibe, Antigravity CLI, or a plugin that describes a harness) follows the same rule, since its plugin gets all the agent does. Off for a project, the harness is no longer offered there, its agents of that project do not start and get nothing, and turning it off stops those that run. In a private project, the first agent on a harness first asks you “Turn on … for this private project?”, with what the plugin will get and its permissions: “Turn on” switches it on for this project alone, “Cancel” starts nothing. An agent or a ticket whose harness is off for its project says so on its card, with “Turn on”. The Kanban, the autopilot and the MCP tools never turn it on in your place: the ticket stays blocked, with the reason.

> [!NOTE]
> A project that recommends a plugin in its `.escouade.yml` never installs or switches it on by itself: it is always the install window, and your consent.

## Taking a permission back

The Permissions tab of its page lists what it can do, with a switch per permission. Taking one back stops its instance; the next one starts without it, and the plugin goes on, or stops if it cannot. A secret taken back is no longer given to it: `secrets/get` answers it an error for that key. The program itself is not taken back: to stop it, switch the plugin off.

## Its settings and secrets

The Settings tab shows the fields it declares (`contributes.settings`, `contributes.secrets`). A setting is kept with the list of the installed plugins and given to it by `settings/get`; in a project whose [`.escouade.yml`](escouade-yml) sets the plugin (`plugins.<id>`), the project’s value goes first. A secret goes to the system’s keychain, under a name of its own (`plugin:<id>:<key>`): the tab only says whether it is kept, and “Forget” erases it.

## The journal

The Journal tab shows where its instance stands (ready, running, restarted after a crash, stopped after three crashes, stopped for its memory…) and the last 500 lines of its journal: its starts, its stops and their reason, its crashes, its standard error, its messages, the calls left unanswered and what it was refused. It is read again every two seconds, filters by kind and copies whole. The secrets it was given are masked there.

- **Start** starts a plugin that has not run yet (it starts by itself at its first activation).
- **Restart** starts a stopped plugin again, its crashes forgotten.

The journal’s file is `~/.escouade/plugin-logs/<id>.log` ([the protocol](plugins/api#the-journal)).

## Updates

When it starts, Escouade looks for a newer version of each plugin: a higher tag of its git repository, a higher version in the folder it was copied from, the last compatible version of the catalog for a plugin of the store (“v1.3.0 · not verified” when it has no seal). What it finds is **offered, never installed by itself**: “v1.3.0 available” on its line, “Update to v1.3.0” on its page, the list in Updates, and “Update all” at the top of the installed ones.

**Update by themselves**, at the top of the installed ones (and in Settings › Plugins › Security), is off by default. On “Escouade’s plugins” or “All verified plugins”, after each search (at start, every 6 hours, “Look now”), the versions of the store verified by Escouade that ask for nothing more than the one installed install by themselves: no new permission, contribution or harness line. The rest stays offered. The plugin of a harness an agent is in the middle of a turn on waits for the turn to end; an error leaves the version installed and is said on the Updates page, which also says what went by itself that day.

An update goes through the install window, from the installed version to the new one. **If it asks for more**, the window says so (“your consent is asked again”) and marks “new” each permission more. Your choices stay: its projects, the permissions taken back, its settings and its secrets. “Update all” first reads each new version: those verified by Escouade that ask for nothing more are agreed to together, in one window. Each of the others gets its own, one after the other: those that ask for more, and those nobody reviewed (a version not verified, or a plugin from a repository or a folder), with their warning.

## Withdrawn by Escouade

Escouade reads the store’s **revocation list** at the start then every 6 hours (or “Read again now”, at the bottom of the installed ones), checks it with its keys and refuses a list older than the last one read; when the store does not answer, it reads its copy on escouade.dev. The last list read applies offline too.

- A **withdrawn** version is stopped and switched off; a red band at the top of the installed ones says which, when and why. Escouade deletes nothing: its settings and secrets stay, and “Uninstall” is on its page.
- A version **whose seal is withdrawn** keeps running; its page says why it is no longer verified.

The seal of an installed plugin is checked again on your machine, with the `version.json` and the signature kept at the install: it holds without the store.

## Uninstalling

“Uninstall”, on its page, stops its instance and erases its folder, its settings, its secrets and its journal. The box “Keep its settings and its secrets for a later install” keeps them: installed again, the plugin finds them. A folder in development stays where it is.

## The developer mode

In development, “Load a folder…” reads a plugin’s folder where it is, without a copy or a fingerprint, and reads it again as soon as a file changes. A plugin in Rust runs there on the last module `escouade-plugin build` wrote for the version of its manifest (`packs/<id>-<version>.wasm`), a plugin in JS/TS on its bundle (`npm run build`); a folder not built yet is refused, and the refusal says what to run. Its journal is read live in the Journal tab, and names the file loaded at each start. That is the difference with “From a folder…”, which installs a frozen copy, pinned by its fingerprint: building the folder again does not change it, it must be installed again. “Load a folder…” follows the folder itself, to write it. See [the manifest](plugins/manifest) and [the protocol](plugins/api) to write one.

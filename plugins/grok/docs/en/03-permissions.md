# Permissions

This page says what the plugin does on your machine, and what it cannot do.

## What it launches

Nothing. The plugin is a WASM module Escouade runs in its host: it has no process, no command, no network. Its manifest declares no permission of network, and only asks to read three folders (see “What it reads”).

Escouade’s core finds `grok` and launches `grok --no-auto-update agent stdio`, with your rights: that is what the installation window shows. When you ask for them, it also launches `grok`’s interface (Grok Build’s view), an account’s `grok login` and `grok models`. The plugin describes the launch, and the core checks that description before launching anything: Escouade’s token never in the arguments, each variable set declared by the manifest. A description that does not hold is refused and the agent does not start.

## The variables it declares

Its manifest names the variables its launches set (`permissions.env`), and no other:

| Variable | Value | Why |
|---|---|---|
| `GROK_HOME` | the account’s folder | set by the core: the account’s sign-in, sessions and configuration |
| `XAI_API_KEY` | the account’s key | set by the core, for an account by key |
| `GROK_DISABLE_AUTOUPDATER` | `1` | no update in the middle of a turn; `grok update` stays your gesture |
| `GROK_CLAUDE_MCPS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED` | `0` | the MCP servers written for Claude Code and Cursor do not go with Grok |
| `GROK_CLAUDE_HOOKS_ENABLED`, `GROK_CURSOR_HOOKS_ENABLED` | `0` | an Escouade hook written for Claude Code does not run twice |
| `GROK_AUTO_PERMISSION_MODE` | `0` | its Auto off: otherwise it takes Claude Code’s `defaultMode` and approves in your place, with no card |
| `GROK_SANDBOX` | (not set) | the sandbox of private projects goes by `--sandbox` |

## The file it has written

For Grok Build’s view, the plugin describes one file: `hooks/escouade.json`, in the `GROK_HOME` of the agent’s account (and, in a private project, the profile of `sandbox.toml`, as for its process: see Private projects). The core refuses any file out of that folder, writes it when the view starts and takes it away when it ends. It holds only Escouade’s local address and the name of the token’s variable, never the token.

## What it reads

What Escouade passes it: the ACP messages Grok writes, what the hooks of Grok Build’s view post, the list of `grok models`, and the output of `grok -p` for a written text. Grok reads and writes its files itself (`"fs": false`).

For the fence of a private project only, it reads three files, read-only (`permissions.files`):

| Folder | File | Why |
|---|---|---|
| `agentHome` (the account’s `GROK_HOME`) | `sandbox.toml` | keep the profiles already there, write again only Escouade’s |
| `agent` (the agent’s folder) | `.git` | find the `.git` of a worktree’s repository |
| `agentRepo` (the repository) | `commondir` | the same, when the `.git` is not laid out as usual |

It writes nothing itself: it describes the file `sandbox.toml`, and the core writes it, after checking that it is under the account’s folder.

## The secrets it receives

- **The agent’s MCP token.** At each launch, Escouade gives it the address and the token of its MCP server for that agent. The plugin gives them to Grok’s session (`session/new`, the token in a header), on Grok’s input: never in the arguments. It has no network to send it elsewhere.
- **No account key.** An account’s key is given to Grok by the core (`XAI_API_KEY`). The plugin only knows that the account goes by a key, to choose the sign-in method (`xai.api_key`, else `cached_token`) and say the right message when Grok refuses it.

## What it accepts alone, and what goes to a card

What Grok asks (`session/request_permission`) is a card, with “Allow”, “Always” and “Deny”. Escouade turns Grok’s Auto off (`GROK_AUTO_PERMISSION_MODE=0`), which it would otherwise take from Claude Code’s settings and which would approve in your place. In Ask, each write and each command that does more than read is a card; in Accept edits, its writes in the repository go without a card; in Bypass, it asks nothing. What Grok does without asking (its reads, a command that only reads such as `git status`, and what the mode allows) escapes Escouade. See Use › The modes.

## Private projects

Grok reads and writes its files itself: its own sandbox holds a private project’s fence (Landlock on Linux, Seatbelt on macOS).

- **On macOS and Linux** (WSL included), for a fenced agent, the plugin describes a profile of its own in `<GROK_HOME>/sandbox.toml`, `escouade-<fingerprint>` (a fingerprint of the fence: two agents of the same account do not overwrite each other’s profile), and launches `grok --no-auto-update --sandbox escouade-<fingerprint> agent stdio` (`grok`’s options before `agent stdio`, which refuses them after). The profile:

  ```toml
  [profiles.escouade-0123456789abcdef]
  extends = "workspace"
  deny = ["/fenced/path", "/fenced/path/**"]
  read_write = ["/path/of/the/repository/.git"]
  ```

  `deny` refuses, in reading as in writing, each path of the fence and what it holds: the same paths refused to Claude Code and Codex. A path holding `*`, `?` or `[` (which Grok would read as a pattern) is added a second time, those characters replaced by `?`: it is refused, it and perhaps a neighbour, never less. The rest of the file (your profiles, the other agents’) is kept.

  The profile extends `workspace`: Grok reads everywhere but the fence and writes in the agent’s folder, `GROK_HOME` and the temporary folder; the `.git` of a worktree’s repository is added in writing, for its commits. The profile `strict` was set aside: it cuts the network of commands on Linux (`npm install`, `git push` would fail) and reads nothing out of the agent’s folder, where a worktree’s `.git` is not. Grok’s fence thus has the same reach as the other harnesses’.
- **Limits said.** On macOS, the network of commands is not cut by Grok’s sandbox (“no-op on macOS”), which the fence does not ask. On Linux, a read refusal needs `bubblewrap` installed, per Grok’s docs; what Grok does without it is to be seen in the real trials (GB-7). An account with no folder of its own (`GROK_HOME`) has nowhere to keep the profile: the agent does not start in a private project, and says so.
- **On Windows**, Grok has no sandbox, and Escouade’s barrier (WB-4) is not wired to the launches yet: a Grok agent does not start in a private project, nor beside a fenced folder, and the conversation says why (“Grok Build has no sandbox on Windows: the fence of private projects wouldn’t hold…”), as for a harness that does not hold the fence.

## What it cannot do

- launch `grok` or any other program;
- write a file itself (the core writes the profile, under the account’s folder), open a network connection;
- see an account’s API key or sign-in;
- put Escouade’s token in the arguments: the core refuses the launch;
- turn on Grok’s Remote Control, or give its trust to a folder (`--trust`);
- go to Always-approve (`--always-approve`) without you choosing the Bypass mode and allowing it in the settings.

# Use

## Start an agent

Choose “Copilot CLI” in the “Harness” menu of “New agent”, or make it a project’s default harness (Settings › Projects › Project, “Default harness”). Each agent has its own `copilot --server --stdio`, without the GitHub MCP server Copilot plugs in by itself, without access to the system’s temporary folder, and without the GitHub tokens in its commands’ environment.

The model menu writes each model’s multiplier (`×3`), or its relative cost on a Free account; `auto` is never offered. Model and mode change at once, even during a turn.

A message sent during a turn goes into it at once. Attached images go through; PDFs don’t. Only the `/compact` command is offered, followed if you like by what to keep. A turn’s cost comes from the AI credits of its calls. A Copilot agent doesn’t resume on another account.

## The modes

Copilot has no sandbox when Escouade drives it: it asks, and the plugin’s rules answer the safe requests without a card. The rest comes as a card.

| Mode | In Copilot CLI |
|---|---|
| Ask | Reads and writes in the agent’s folder go through (but a write in `.git` or in Copilot’s settings: `.copilot`, `.github/copilot`, `.github/hooks`, or another agent’s: `.claude`, `.gemini`, `.husky`, `.mcp.json`…); commands, `git add` and `git commit` included, the web, MCP tools and paths outside the folder ask. |
| Accept edits | The same, and `git add` and `git commit` of the worktree go through when the command is nothing more. |
| Plan | Copilot studies and proposes a plan without changing anything: its reads of the folder go through, a write asks. |
| Auto | Copilot goes on by itself to the end of its task (its autopilot mode), with the rules of Accept edits. |
| Bypass | Copilot asks nothing (its `allow-all` mode). |

A Copilot card has “Allow”, “For this session” and “Deny”; no “Always”, which would write a lasting rule in Copilot’s config. “For this session” on a write or a command is kept by the plugin while it runs, and never covers the folders above: the card doesn’t offer it there. A form of an MCP server becomes a card with fields. A session’s ceiling of credits, once reached, becomes a card that offers to add some, lift it or stop.

## The Copilot CLI view

The “Copilot CLI view” runs the agent in Copilot’s interface, in a terminal of the window, on the same session. Its hooks go through a plugin of the agent’s own, given to that interface alone: nothing is written in your Copilot folder. In this view, its requests are answered in Copilot’s interface, where you see them: the plugin’s rules don’t answer them. So that nothing goes through without you:

- in Accept edits and Auto, every write asks: Copilot cannot allow the folder’s writes without those of its `.git` (a hook, `core.fsmonitor`, then a `git commit` with no question), and nothing proves a refusal by path covers the files under `.git`. In Auto, only `git add` and `git commit` go without a question;
- Copilot’s write tool is refused in `.git`, `.copilot`, `.github/copilot`, `.github/hooks` and in the folder of the joined files, in every mode (`--deny-tool=write(…)`). This refusal holds that tool alone: in Bypass, a command (`--allow-all`) can still write in those folders;
- a discussion is held read-only there: its writes and commands are refused;
- once a private project exists, an agent has a fence and no Copilot CLI view, and the window says so: nothing holds the fence there, it stays in its conversation, which holds it.

## A discussion of the Docs tab

A discussion changes nothing: its reads of the folder go through, and Escouade refuses its writes and commands.

## Private projects

For a private project, the plugin refuses at once, without a card, any request of Copilot that names a path of another project: the path read or written, those its command may touch, the folder it runs in, the command’s text. “For this session” is no longer offered, so that each request goes past that refusal.

Its limits:

- it is a guard, not a barrier: a command that reaches a path without naming it gets through;
- in Bypass, Copilot asks nothing: the fence no longer holds;
- the Copilot CLI view is refused to a fenced agent;
- Copilot’s sessions are the account’s: so that a private project doesn’t share them, give it an account reserved to it alone.

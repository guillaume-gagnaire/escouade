# Changelog

## 2.3.1

- `caps.warm` is no longer `true` but what Escouade needs to warm its agents’ cache, read by the core instead of coded there: the leads (50 min for a cache of an hour, 3 min 30 for one of 5 minutes), the least context worth it (60,000 tokens), the share of the window where Claude Code compacts (85 %) and what a copy leaves under its account’s folder (`file-history/{copy}`, `session-env/{copy}`). The warm-up itself does not change. Escouade 2.3 reads only this form; the form `true` of 2.3.0 warms nothing (ESC-982).

## 2.3.0

- A warm-up of an agent's cache (`caps.warm` in its manifest, docs/AUTOWARM.md): asked by `warm` in the raw parameters of `engine/launch` (the published protocol has not the field), from a copy of the agent's whole session. The agent's arguments as they are, plus `--fork-session --no-session-persistence --max-turns 1`, the message « . », a `PreToolUse` hook of `initialize` on every tool answered `deny`, and every `can_use_tool` refused without a card: nothing is written to any session and no tool runs. Any other start is refused. « Garder le cache chaud » / “Keep the cache warm”, « Pendant au plus » (4 h, 1 to 12) and « Jusqu’à ce que le quota atteigne » (80 %) in its settings, and the same switch by project; Escouade 2.3 reads them, an older one ignores them (ESC-981).

## 2.2.10

- In Plan and Auto, a rule « ask » stands before each tool of Escouade’s server that acts (approve, send back, delete, resolve, settle, start, stop, answer for the user, schedule, cancel: `src/acting.rs`), never before one that reads or only writes: Claude Code otherwise lets a read go in Plan and every tool in Auto without a card. The squad lead the user chose for the project has none (`chef`, read from the raw parameters of `engine/launch`, `agent/attach` and `terminal/launch`: an Escouade of before does not tell it, and its squad lead has the cards too). The rules follow the mode of the session and go away in Bypass; in the terminal view they stand in every mode but Bypass (ESC-962). Tried on Claude Code 2.1.352.

## 2.2.9

- A write in a folder of an agent’s configuration (`.claude`, `.gemini`, `.vibe`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`) always has its card, but in Bypass: it would run at the next start of an agent. A `PreToolUse` hook of the session and rules « ask » do it, the rules alone in the terminal view; nothing is written in the user’s settings nor the project’s. A worktree under `.claude/worktrees/` (a subagent’s in `isolation: worktree`) is judged from its own root (ESC-896).

## 2.2.8

- `escouade.min` 2.2.5: the settings of each project are served from that version on. Its experimental features reach the terminal view from the Escouade that passes the settings to `terminal/launch` (ESC-553); on 2.2.5 they show and pass nothing.
- « Fonctionnalités expérimentales » / “Experimental features”: Code Mode (`CLAUDE_CODE_EXPERIMENTAL_CODE_MODE`), Agent Teams (`CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS`) and other names of `CLAUDE_CODE_EXPERIMENTAL_*`, for every project then by project (`scope: "project"`), never from `.escouade.yml`. They go in the `env` of the private settings of the terminal view alone (`terminal/launch`), never to the stream. Code Mode is not passed, and the warning says why, with Remote Control, an account routed through a gateway or a cloud provider, a version too old or a model that does not take it; a session started in Code Mode (`terminalOnly`) always resumes with it. What the core tells beyond protocol 0.1.2 (`settings`, `version`, `gateway`, `terminalOnly`) is read from the raw parameters: the plugin still builds on the published protocol, and an Escouade of before passes nothing (ESC-553).

## 2.2.7

- The quota of an account without an agent is read by a process of the account given no turn and no session (`account/read` of `quota`: `initialize`, then `get_usage`), its `rate_limits` given as Claude Code tells them. Claude Code reads its own sign-in: Escouade no longer asks Anthropic’s usage endpoint itself, nor reads the token (ESC-441).

## 2.2.6

- Its manifest declares the environment variables its launches set (`permissions.env`: `CLAUDE_CODE_ARTIFACT`), shown before it is installed: from Escouade 2.2, a plugin sets no other (ESC-424).

## 2.2.5

- A turn a safeguard of Anthropic refused (`stop_reason: "refusal"` on Claude Code's synthetic API error, which `error: "invalid_request"` alone does not tell from others) is told as one (`Item::Refused`, protocol 0.1.2), in the stream and in the « Vue Claude Code », and its turn ends on « Refus d'un safeguard d'Anthropic » / « Refused by an Anthropic safeguard » instead of Claude Code's English text. Escouade 2.2.x leaves the item aside; from the next version, the agent's next start leaves the refused turn out of its history (ESC-416).

## 2.2.4

- Its agents create artifacts as in a terminal: each launch sets `CLAUDE_CODE_ARTIFACT=1`, without which Claude Code in stream-json (an Agent SDK session) has no `Artifact` tool and says « Unknown skill: artifact-design » (ESC-400).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Accounts and harnesses and a project’s Project page (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: README.fr.md, README.en.md and five pages in docs/.

## 2.2.1

- A discussion refuses `PowerShell`, `Monitor` and `EnterWorktree`, as it refuses `Bash`, instead of asking on a card.

## 2.2.0

- Its « Vue Claude Code » is read by the module (`view/translate`): the core no longer links this crate.
- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It translates what `claude` says as it did. It has
  its own version, is published on the store and can be uninstalled.
- No more `tokio` nor `signin.rs`: what Claude Code keeps of a sign-in is read by the core alone.
- Moved to `plugins/claude/` of Escouade's repository (it was `plugins/builtin/dev.escouade.claude-code/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id, its code and what it does do not change; its version is still the app's.

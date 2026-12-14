# Changelog

## 2.2.8

- It always asks before writing into a folder of an agent's own settings (`.vibe`, `.gemini`, `.claude`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`), even in « Édits auto »: an agent would run what is written there at its next start (escouade-acp 0.1.10, PR #71 by @OshOEz).

## 2.2.7

- Under Windows, its Gemini CLI view puts the folder of `escouade-hook` first on the `PATH` only when it is whole (a drive and its root, or a share, with no `;` nor `"`): an `escouade-hook` at a drive's root no longer makes it `C:`, the drive's current folder (escouade-acp 0.1.6, ESC-433).

## 2.2.6

- Under Windows, the hooks of its Gemini CLI view call `escouade-hook` by its whole path (with `/`, no quotes), by its name only when a line cannot hold its path, and `NoDefaultCurrentDirectoryInExePath=1` keeps `cmd` from running an `escouade-hook.cmd` of the agent's folder (escouade-acp 0.1.5, ESC-430).

## 2.2.5

- Its manifest declares the environment variables its launches set (`permissions.env`: `GEMINI_CLI_TRUST_WORKSPACE`, `PATH`), shown before it is installed: from Escouade 2.2, a plugin sets no other (ESC-424).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Accounts and harnesses and a project’s Project page (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: README.fr.md, README.en.md and five pages in docs/.

## 2.2.1

- Built on escouade-acp 0.1.3: a path with `..` is no longer taken for one in the agent's folder, and a write in `.git` goes to a card in « Édits auto ».
- Its fence and read-only, given again by Escouade, survive a restart of the plugin (a change of language or network).
- An agent whose plugin started again keeps its session, its turn and the permissions it waits for.
- What the model writes can no longer raise the agent's mode: « [MODE_UPDATE] yolo » in a text is ignored.
- The plan of `exit_plan_mode` is read from a Markdown file of a folder `plans` only.
- Its page says what trusting the agent's folder makes Gemini CLI run.

## 2.2.0

- Its « Vue Gemini » is read by the module (`view/translate`), no longer by a translation of the core's.
- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It translates as it did; the core
  still starts Gemini CLI. It has its own version, is published on the store and can be uninstalled.
- Moved to `plugins/gemini/` of Escouade's repository (it was `plugins/builtin/dev.escouade.gemini-cli/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id does not change.

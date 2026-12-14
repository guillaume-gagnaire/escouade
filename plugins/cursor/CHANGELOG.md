# Changelog

## 2.2.7

- It always asks before writing into a folder of an agent's own settings (`.vibe`, `.gemini`, `.claude`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`), even in « Édits auto »: an agent would run what is written there at its next start (escouade-acp 0.1.10, PR #71 by @OshOEz).

## 2.2.6

- Cursor became Grok Build: the plugin is now “Cursor CLI (legacy)” (« Cursor CLI (ancien) »), and its description sends to the Grok Build plugin.
- Its manifest refuses an `agent` passed to Grok Build (a version before 2026, `unsupported`): said “Not supported”, with the Grok Build plugin and `cursor-agent update --channel cursor` as ways out, never “too old” nor started (Escouade 2.3; an older one ignores it).
- The usage link goes to `grok.com/dashboard/usage` (Escouade 2.3).
- Its README and its page Use say how to move to Grok Build: “Switch to Grok Build” in its card, “Connect in Grok Build” for each account, “Continue on Grok Build” for each agent, nothing removed on Cursor’s side (ESC-26).

## 2.2.5

- Its manifest declares the environment variables its launches set (`permissions.env`: `MSYSTEM`, `EXEPATH`), shown before it is installed: from Escouade 2.2, a plugin sets no other (ESC-424).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Accounts and harnesses and a project’s Project page (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: README.fr.md, README.en.md and five pages in docs/.

## 2.2.1

- Built on escouade-acp 0.1.3: a path with `..` is no longer taken for one in the agent's folder, and a write in `.git` goes to a card in « Édits auto ».
- Its fence and read-only, given again by Escouade, survive a restart of the plugin (a change of language or network).
- An agent whose plugin started again keeps its session, its turn and the permissions it waits for.
- Its page says it is given the MCP token of the launch it describes.

## 2.2.0

- Its « Vue Cursor » is read by the module (`view/translate`), no longer by a translation of the core's.
- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It translates as it did; the core
  still starts Cursor CLI. It has its own version, is published on the store and can be uninstalled.
- Moved to `plugins/cursor/` of Escouade's repository (it was `plugins/builtin/dev.escouade.cursor-cli/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id does not change.

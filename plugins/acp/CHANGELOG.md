# Changelog

## 2.2.6

- It always asks before writing into a folder of an agent's own settings (`.vibe`, `.gemini`, `.claude`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`), even in « Édits auto »: an agent would run what is written there at its next start (escouade-acp 0.1.10, PR #71 by @OshOEz).

## 2.2.5

- After a restart, an agent whose harness does not take its session back (`loadSession: false`, or a session lost) says so, and its new session gets its instructions again with a summary of what it did. A manifest can say how its harness resumes a session (`acp.resume`).
- A turn a harness begins by itself is a turn of the conversation: the agent is at work, then at rest, and its text is no longer the start of the next answer (`acp.turnEnd`).
- The effort goes by the option of reasoning a harness offers (`acp.efforts`, `thought_level`); a model whose value is made of parts (`["ollama","qwen3"]`) is found by its name; what a harness tells of its context is read where its manifest says (`acp.usage`). Built on escouade-acp 0.1.7.

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Accounts and harnesses (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: README.fr.md, README.en.md and five pages in docs/.

## 2.2.1

- Built on escouade-acp 0.1.3: a path with `..` is no longer taken for one in the agent's folder, and a write in `.git` goes to a card in « Édits auto ».
- Its fence and read-only, given again by Escouade, survive a restart of the plugin (a change of language or network).
- An agent whose plugin started again keeps its session, its turn and the permissions it waits for.
- Its page says it is given the MCP token of the launch it describes.

## 2.2.0

- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It translates what an agent says as it did. It has
  its own version, is published on the store and can be uninstalled.
- The files an agent gives it go by the host (`fs/*`): it reads in the agent's folder and its repository and writes in the agent's folder,
  4 MiB a file at most, and a private project's are refused by the host. Before, it reached any path out of the fence.
- Moved to `plugins/acp/` of Escouade's repository (it was `plugins/builtin/dev.escouade.acp/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id, its code and what it does do not change; its version is still the app's.

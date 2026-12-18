# Changelog

## 2.2.10

- Codex’s request to run an MCP server’s tool is a card, which names the tool and its arguments, its answer given back for that call alone (ESC-960).
- In Ask, Accept edits and Plan, Codex is launched so that it asks before every tool of Escouade’s server, not only those annotated destructive; nothing changes in Auto and Bypass. Tried on Codex 0.177.4.

## 2.2.9

- A turn on GPT-6.3 Astra, GPT-6.2 Sol, GPT-6.2 Astra or GPT-6.1 Terra now shows its estimated cost, and GPT-5.6 Sol’s is at its listed price again.
- Tested up to Codex 0.177.4, whose menu lists these models.

## 2.2.8

- Its card for a patch gives every file of it (`changes`), so that Escouade’s editor reads the whole patch before it is written, its files opened together (ESC-55).

## 2.2.7

- The 2.2 and 2.3 lines of Escouade ship the same plugin again: each turn’s spend by model, its subagents’ on the model their start names (`turnModels`, 2.2.6 and ESC-662), still written in JSON on the published protocol crate (ESC-701).

## 2.2.6

- A subagent's tokens now count, and are priced, on the model its start names (`model` of its `subAgentActivity`), not its agent's: each turn tells Escouade its spend by model (`turnModels`, written in JSON on the published protocol crate), once in the agent's totals (ESC-691).

## 2.2.5

- Its manifest declares the environment variables its launches set (`permissions.env`: `ESCOUADE_MCP_TOKEN`), shown before it is installed: from Escouade 2.2, a plugin sets no other (ESC-424).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Accounts and harnesses and a project’s Project page (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: README.fr.md, README.en.md and five pages in docs/.

## 2.2.1

- Its fence and read-only, given again by Escouade, survive a restart of the plugin (a change of language or network).
- A commit that reads a file (`-F`, `--file`) goes to a card for a fenced agent.

## 2.2.0

- Its « Vue Codex » is read by the module (`view/translate`): the core no longer links this crate.
- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It translates as it did; the core
  still starts Codex. It has its own version, is published on the store and can be uninstalled.
- Moved to `plugins/codex/` of Escouade's repository (it was `plugins/builtin/dev.escouade.codex/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id does not change.

# Develop

For whoever wants to read or change the plugin. It lives in `plugins/grok/` of Escouade’s repository, id `dev.escouade.grok`, license GPL-3.0-or-later.

## What it is

A WASM module (`"run": { "wasm": "Cargo.toml" }`), compiled from this folder alone. It serves the harness its manifest describes (`contributes.harnesses[0]`, id `grok`, its `acp` object) by the ACP client of the crate `escouade-acp` (`escouade_acp::plugin::handler`), as the ACP plugin serves the harnesses other plugins describe; but its own module serves it, not the ACP plugin: it adds the written texts.

- The core finds `grok`, asks the plugin how to launch it (`engine/launch`: `grok --no-auto-update agent stdio`, with `--permission-mode acceptEdits` in Accept edits and `--sandbox escouade-<fingerprint>` in a private project before `agent`, `agent --always-approve stdio` in Bypass, and the variables of its `acp.env`, `GROK_AUTO_PERMISSION_MODE=0` among them), checks the description and launches it in the account’s folder (`GROK_HOME`, and `XAI_API_KEY` for an account by key).
- The client answers `initialize` with `authenticate` (`acp.authenticate`: `xai.api_key` for an account by key, `cached_token` otherwise), opens the session (`session/new` with Escouade’s MCP server, or `session/load` to take it back), sets the mode (`acp.modes`: Ask, Accept edits and Bypass on `default`, Plan on `plan`; `acp.readOnlyMode`: `ask`) and the model (the option `model`). Grok 4.7 has no reasoning level to set: nothing else is set.
- What Grok writes comes by `agent/frames` and goes back as items of the conversation: texts, reasoning, tool calls, permissions, plan (`sessionUpdate: plan`), Grok’s own requests served by the client’s extension `grok` (`"extensions": ["grok"]`; `questionsInText` kept beside it, for a client that does not know the extension): its questions (`_x.ai/ask_user_question`, the client saying it takes them by `clientCapabilities._meta["x.ai/ask_user_question"]`) as a question card, and the end of its mode plan (`_x.ai/exit_plan_mode`) as the card « Plan à approuver », the end of each turn.
- A mode that changes the launch options of a running agent (to or from Accept edits and Bypass, `src/relaunch.rs`): the plugin answers `engine/setMode` with `Item::Relaunch` (the launch of the new mode, `start: resume` on its session), then the client’s `initialize` (`Item::Write`); the core stops the former program and starts the new one, checked as the first. Towards fewer rights at once (a turn under way ended interrupted), towards more at the end of the turn (in the answer to the `agent/frames` that ends it). A relaunch the plugin cannot make (started again since the launch, it no longer has Escouade’s token) is an `Item::Stop`; one the core cannot start stops the agent too. Ask and Plan go by `session/set_mode` alone.
- `engine/oneShot` and `engine/oneShotRead` (`src/oneshot.rs`): `grok --no-auto-update --output-format json --permission-mode dontAsk [-m <model>] -p`, the question on its input, the answer read in the `text` field of the JSON object.

## The folder

| File | What it is |
|---|---|
| `escouade-plugin.json` | The manifest: the harness, its modes, its model, its variables, its `acp` object |
| `Cargo.toml` | The crate `escouade-plugin-grok` |
| `src/lib.rs` | Its `run`: the ACP client, and the written texts beside it |
| `src/relaunch.rs` | The relaunch of an agent whose new mode changes its launch options |
| `src/oneshot.rs` | The launch of `grok -p` and the reading of its answer |
| `src/terminal.rs` | `terminal/launch`: `grok`’s interface and its HTTP hooks |
| `src/account.rs` | `account/read`: the models by `grok models` |
| `src/tests.rs` | The tests of the manifest and of the written texts |
| `README.fr.md`, `README.en.md`, `docs/` | Its page and its documentation |

It stands on escouade-acp 0.1.8 and escouade-plugin-protocol 0.1.8 of crates.io (`authenticate`). When a dependency changes, `sh scripts/plugin-lock.sh grok` writes its `Cargo.lock` again.

## The fake `grok`

`tests/fixtures/fake-grok.mjs` (launched by `fake-grok.cmd` under Windows, `fake-grok` elsewhere) plays what the study read of the real one, with no network nor account: `--version` (`2.0.13`, or `$FAKE_GROK_VERSION`), `agent stdio` and `acp` (ACP, `authenticate` required, `session/new` that keeps its `mcpServers`, its modes and options, `session/load`, “commande” and “écris” asked by `session/request_permission` as the real 2.0.13 asks them (its Auto off by `GROK_AUTO_PERMISSION_MODE=0`, the write in the repository free under `--permission-mode acceptEdits`, nothing under `--always-approve`, nothing in Ask), a plan on “plan”), `-p … --output-format json`, `models`, `login` (with or without `--device-auth`) and `logout`. With no command, it plays the interface (`fake-grok-tui.mjs`): `--resume` or `--session-id`, its personal hooks of `GROK_HOME` (the project’s only with `--trust`), posted over HTTP with the variables of their `allowedEnvVars`. It writes what it receives (arguments, `GROK_HOME`, variables, whether a key is given, messages) to `$FAKE_GROK_LOG`.

## Its tests

- `cargo test -p escouade-plugin-grok` in `plugins/`: the manifest, the launch and the reading of `grok -p`;
- `cargo nextest run --lib -E 'test(/plugins_grok_tests/)'` in `src-tauri/`: an agent from end to end on the fake `grok` (launch, sign-in, MCP server, modes, a card for a command and a write in Ask, the write free in Accept edits, nothing asked in Bypass, the relaunch on a change of mode (Bypass or Accept edits to Ask, a long turn stopped, Ask to Bypass at the end of the turn, a failed relaunch, Ask to Plan without a relaunch), plan, resume, account by key, written text), after `sh scripts/plugins-wasm.sh grok`;
- `cargo nextest run --lib -E 'test(/grok/)'` in `src-tauri/`: also Grok Build’s view (`grok_tui_tests`: resume, HTTP hooks, permission, back to Escouade) and the accounts (`grok login`, `--device-auth`, `xai-` key, `grok models`);
- `crates/escouade-acp/src/auth_tests.rs` for `authenticate`.

## Run it alone

From `plugins/`, with the app’s `escouade-plugin` (`cargo build --bin escouade-plugin` in `src-tauri/`):

```sh
escouade-plugin build grok --first-party --out ../packs
escouade-plugin test grok --first-party --wasm ../packs/dev.escouade.grok-<version>.wasm
```

# Développer

Pour qui veut lire ou changer le plugin. Il vit dans `plugins/grok/` du dépôt d’Escouade, id `dev.escouade.grok`, licence GPL-3.0-or-later.

## Ce qu’il est

Un module WASM (`"run": { "wasm": "Cargo.toml" }`), compilé depuis ce dossier seul. Il sert le harness que décrit son manifeste (`contributes.harnesses[0]`, id `grok`, son objet `acp`) par le client ACP du crate `escouade-acp` (`escouade_acp::plugin::handler`), comme le plugin ACP sert les harness que d’autres plugins décrivent ; mais c’est son propre module qui le sert, pas le plugin ACP : il y ajoute les textes rédigés.

- Le cœur trouve `grok`, demande au plugin comment le lancer (`engine/launch` : `grok agent stdio --no-auto-update`, les variables de son `acp.env`), vérifie la description et le lance dans le dossier du compte (`GROK_HOME`, et `XAI_API_KEY` pour un compte par clé).
- Le client répond à `initialize` par `authenticate` (`acp.authenticate` : `xai.api_key` pour un compte par clé, `cached_token` sinon), ouvre la session (`session/new` avec le serveur MCP d’Escouade, ou `session/load` pour la reprendre), règle le mode (`acp.modes`), le modèle (l’option `model`) et l’effort (`acp.efforts`, l’option de catégorie `thought_level`).
- Ce que Grok écrit arrive par `agent/frames` et repart en éléments de la conversation : textes, raisonnements, appels d’outils, permissions, plan (`sessionUpdate: plan`), questions par bloc `<escouade_question>` (`questionsInText`), fin de chaque tour.
- `engine/oneShot` et `engine/oneShotRead` (`src/oneshot.rs`) : `grok --no-auto-update --output-format json --permission-mode dontAsk [-m <modèle>] -p`, la question sur son entrée, la réponse lue dans le champ `text` de l’objet JSON.

## Le dossier

| Fichier | Ce que c’est |
|---|---|
| `escouade-plugin.json` | Le manifeste : le harness, ses modes, modèles, efforts, variables, son objet `acp` |
| `Cargo.toml` | Le crate `escouade-plugin-grok` |
| `src/lib.rs` | Son `run` : le client ACP, et les textes rédigés à côté |
| `src/oneshot.rs` | Le lancement de `grok -p` et la lecture de sa réponse |
| `src/terminal.rs` | `terminal/launch` : l’interface de `grok` et ses hooks HTTP |
| `src/account.rs` | `account/read` : les modèles par `grok models` |
| `src/tests.rs` | Les tests du manifeste et des textes rédigés |
| `README.fr.md`, `README.en.md`, `docs/` | Sa page et sa documentation |

Il attend la publication d’escouade-acp 0.1.8 et d’escouade-plugin-protocol 0.1.8 sur crates.io (`authenticate`) : d’ici là, il n’a pas de `Cargo.lock`, et `plugins/ci.mjs` joue le module de `scripts/plugins-wasm.sh` (`AWAITING_PUBLICATION`). Une fois publiées, `sh scripts/plugin-lock.sh grok` écrit son `Cargo.lock`.

## Le faux `grok`

`tests/fixtures/fake-grok.mjs` (lancé par `fake-grok.cmd` sous Windows, `fake-grok` ailleurs) joue ce que l’étude a lu du vrai, sans réseau ni compte : `--version` (`2.0.6`), `agent stdio` et `acp` (ACP, `authenticate` exigé, `session/new` qui garde ses `mcpServers`, ses modes et ses options, `session/load`, une permission sur « commande », un plan sur « plan »), `-p … --output-format json`, `models`, `login` (avec ou sans `--device-auth`) et `logout`. Sans commande, il joue l’interface (`fake-grok-tui.mjs`) : `--resume` ou `--session-id`, ses hooks personnels du `GROK_HOME` (ceux du projet seulement avec `--trust`), postés en HTTP avec les variables de leur `allowedEnvVars`. Il écrit ce qu’il reçoit (arguments, `GROK_HOME`, variables, présence de la clé, messages) dans `$FAKE_GROK_LOG`.

## Ses tests

- `cargo test -p escouade-plugin-grok` dans `plugins/` : le manifeste, le lancement et la lecture de `grok -p` ;
- `cargo nextest run --lib -E 'test(/plugins_grok_tests/)'` dans `src-tauri/` : un agent de bout en bout sur le faux `grok` (lancement, connexion, serveur MCP, modes, effort, permission, plan, reprise, compte par clé, texte rédigé), après `sh scripts/plugins-wasm.sh grok` ;
- `cargo nextest run --lib -E 'test(/grok/)'` dans `src-tauri/` : en plus, la vue Grok Build (`grok_tui_tests` : reprise, hooks HTTP, permission, retour dans Escouade) et les comptes (`grok login`, `--device-auth`, clé `xai-`, `grok models`) ;
- `crates/escouade-acp/src/auth_tests.rs` pour `authenticate`.

## Le lancer seul

Depuis `plugins/`, avec l’`escouade-plugin` de l’app (`cargo build --bin escouade-plugin` dans `src-tauri/`), une fois les crates publiées :

```sh
escouade-plugin build grok --first-party --out ../packs
escouade-plugin test grok --first-party --wasm ../packs/dev.escouade.grok-<version>.wasm
```

D’ici là : `sh scripts/plugins-wasm.sh grok`, puis `escouade-plugin test grok --first-party --wasm ../src-tauri/target/plugins-wasm/grok/plugin.wasm`.

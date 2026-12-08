# Développer

Pour qui veut lire ou changer le plugin. Il vit dans `plugins/grok/` du dépôt d’Escouade, id `dev.escouade.grok`, licence GPL-3.0-or-later.

## Ce qu’il est

Un module WASM (`"run": { "wasm": "Cargo.toml" }`), compilé depuis ce dossier seul. Il sert le harness que décrit son manifeste (`contributes.harnesses[0]`, id `grok`, son objet `acp`) par le client ACP du crate `escouade-acp` (`escouade_acp::plugin::handler`), comme le plugin ACP sert les harness que d’autres plugins décrivent ; mais c’est son propre module qui le sert, pas le plugin ACP : il y ajoute les textes rédigés.

- Le cœur trouve `grok`, demande au plugin comment le lancer (`engine/launch` : `grok --no-auto-update agent stdio`, avec `--permission-mode acceptEdits` en Édits auto et `--sandbox escouade-<empreinte>` dans un projet privé avant `agent`, `agent --always-approve stdio` en Bypass, et les variables de son `acp.env`, dont `GROK_AUTO_PERMISSION_MODE=0`), vérifie la description et le lance dans le dossier du compte (`GROK_HOME`, et `XAI_API_KEY` pour un compte par clé).
- Le client répond à `initialize` par `authenticate` (`acp.authenticate` : `xai.api_key` pour un compte par clé, `cached_token` sinon), ouvre la session (`session/new` avec le serveur MCP d’Escouade, ou `session/load` pour la reprendre), règle le mode (`acp.modes` : Demander, Édits auto et Bypass sur `default`, Plan sur `plan` ; `acp.readOnlyMode` : `ask`) et le modèle (l’option `model`). Grok 4.7 n’a pas de niveau de raisonnement à régler : rien d’autre n’est réglé.
- Ce que Grok écrit arrive par `agent/frames` et repart en éléments de la conversation : textes, raisonnements, appels d’outils, permissions, plan (`sessionUpdate: plan`), les requêtes propres de Grok servies par l’extension `grok` du client (`"extensions": ["grok"]` ; `questionsInText` gardé à côté, pour un client qui ne connaît pas l’extension) : ses questions (`_x.ai/ask_user_question`, le client disant les prendre par `clientCapabilities._meta["x.ai/ask_user_question"]`) en carte de question, et la fin de son mode Plan (`_x.ai/exit_plan_mode`) en carte « Plan à approuver », fin de chaque tour.
- Un mode qui change les options de lancement d’un agent qui tourne (vers ou depuis Édits auto et Bypass, `src/relaunch.rs`) : le plugin répond à `engine/setMode` par `Item::Relaunch` (le lancement du nouveau mode, `start: resume` sur sa session), puis l’`initialize` du client (`Item::Write`) ; le cœur arrête l’ancien programme et lance le nouveau, vérifié comme le premier. Vers moins de droits tout de suite (un tour en cours fini interrompu), vers plus à la fin du tour (dans la réponse à `agent/frames` qui le finit). Un relancement que le plugin ne peut pas faire (redémarré depuis le lancement, il n’a plus le jeton d’Escouade) est un `Item::Stop` ; un que le cœur ne peut pas lancer arrête l’agent aussi. Demander et Plan passent par `session/set_mode` seul.
- `engine/oneShot` et `engine/oneShotRead` (`src/oneshot.rs`) : `grok --no-auto-update --output-format json --permission-mode dontAsk [-m <modèle>] -p`, la question sur son entrée, la réponse lue dans le champ `text` de l’objet JSON.

## Le dossier

| Fichier | Ce que c’est |
|---|---|
| `escouade-plugin.json` | Le manifeste : le harness, ses modes, son modèle, ses variables, son objet `acp` |
| `Cargo.toml` | Le crate `escouade-plugin-grok` |
| `src/lib.rs` | Son `run` : le client ACP, et les textes rédigés à côté |
| `src/relaunch.rs` | Le relancement d’un agent dont le nouveau mode change les options de lancement |
| `src/oneshot.rs` | Le lancement de `grok -p` et la lecture de sa réponse |
| `src/terminal.rs` | `terminal/launch` : l’interface de `grok` et ses hooks HTTP |
| `src/account.rs` | `account/read` : les modèles par `grok models` |
| `src/tests.rs` | Les tests du manifeste et des textes rédigés |
| `README.fr.md`, `README.en.md`, `docs/` | Sa page et sa documentation |

Il s’appuie sur escouade-acp 0.1.8 et escouade-plugin-protocol 0.1.8 de crates.io (`authenticate`). Quand une dépendance change, `sh scripts/plugin-lock.sh grok` réécrit son `Cargo.lock`.

## Le faux `grok`

`tests/fixtures/fake-grok.mjs` (lancé par `fake-grok.cmd` sous Windows, `fake-grok` ailleurs) joue ce que l’étude a lu du vrai, sans réseau ni compte : `--version` (`2.0.13`, ou `$FAKE_GROK_VERSION`), `agent stdio` et `acp` (ACP, `authenticate` exigé, `session/new` qui garde ses `mcpServers`, ses modes et ses options, `session/load`, « commande » et « écris » demandées par `session/request_permission` comme le vrai 2.0.13 les demande (Auto coupé par `GROK_AUTO_PERMISSION_MODE=0`, l’écriture dans le dépôt libre sous `--permission-mode acceptEdits`, rien sous `--always-approve`, rien en Ask), un plan sur « plan »), `-p … --output-format json`, `models`, `login` (avec ou sans `--device-auth`) et `logout`. Sans commande, il joue l’interface (`fake-grok-tui.mjs`) : `--resume` ou `--session-id`, ses hooks personnels du `GROK_HOME` (ceux du projet seulement avec `--trust`), postés en HTTP avec les variables de leur `allowedEnvVars`. Il écrit ce qu’il reçoit (arguments, `GROK_HOME`, variables, présence de la clé, messages) dans `$FAKE_GROK_LOG`.

## Ses tests

- `cargo test -p escouade-plugin-grok` dans `plugins/` : le manifeste, le lancement et la lecture de `grok -p` ;
- `cargo nextest run --lib -E 'test(/plugins_grok_tests/)'` dans `src-tauri/` : un agent de bout en bout sur le faux `grok` (lancement, connexion, serveur MCP, modes, une carte pour une commande et une écriture en Demander, l’écriture libre en Édits auto, rien de demandé en Bypass, le relancement à un changement de mode (Bypass ou Édits auto vers Demander, un long tour arrêté, Demander vers Bypass à la fin du tour, un relancement raté, Demander vers Plan sans relancement), plan, reprise, compte par clé, texte rédigé), après `sh scripts/plugins-wasm.sh grok` ;
- `cargo nextest run --lib -E 'test(/grok/)'` dans `src-tauri/` : en plus, la vue Grok Build (`grok_tui_tests` : reprise, hooks HTTP, permission, retour dans Escouade) et les comptes (`grok login`, `--device-auth`, clé `xai-`, `grok models`) ;
- `crates/escouade-acp/src/auth_tests.rs` pour `authenticate`.

## Le lancer seul

Depuis `plugins/`, avec l’`escouade-plugin` de l’app (`cargo build --bin escouade-plugin` dans `src-tauri/`) :

```sh
escouade-plugin build grok --first-party --out ../packs
escouade-plugin test grok --first-party --wasm ../packs/dev.escouade.grok-<version>.wasm
```

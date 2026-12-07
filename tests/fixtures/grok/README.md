# Flux réels de Grok Build 2.0.13 (GB-7, ESC-27)

Enregistrés le 2026-12-07 sous Windows 11 par `node scripts/grok-record.mjs`, avec `grok 2.0.13 (c886b8920efa, public 1.0.104) [unified]` installé par `irm https://x.ai/cli/install.ps1 | iex` dans `%USERPROFILE%\.grok\bin\grok.exe`, sur un compte **Free** connecté **par l'utilisateur lui-même** (connexion par Cursor, `GROK_HOME` par défaut). Aucun compte créé, aucun identifiant lu. Lancés comme le plugin les lance : `grok --no-auto-update agent stdio`, avec `GROK_DISABLE_AUTOUPDATER=1` et les quatre `GROK_{CLAUDE,CURSOR}_{MCPS,HOOKS}_ENABLED=0`.

Une ligne par message, `{"dir": "c2s" | "s2c" | "note" | "stderr", "t": <ms depuis le lancement>, "msg": {…}}`, comme ceux de Cursor. Anonymisés : le dossier jetable (`C:\Users\user\AppData\Local\Temp\esc27\repo`), le dossier de l'utilisateur, le nom du poste (`poste`), les e-mails, les valeurs des clés qui ressemblent à un secret.

**Le quota.** Une première passe complète (onze sessions avec de vrais tours, et les sondes en `-p`) a pris environ la moitié du quota du mois du compte Free ; ses flux ont été perdus, écrasés par la seconde passe, faite avec le lancement exact du plugin, où le compte refusait déjà les tours (`rate_limit`). Ce que la première passe a montré est dit dans `docs/GROK-BUILD.md` ; les flux de tours (`turn-*.jsonl`), quand ils existent, viennent d'une troisième passe, limitée à quatre tours courts. Le script n'écrase jamais un flux déjà là.

**L'anonymisation.** Le dossier jetable, le dossier de l'utilisateur, `GROK_HOME`, le nom du poste, les adresses e-mail et les valeurs des clés qui ont l'air secrètes sont remplacés ; des commandes (`availableCommands` d'ACP, `commands` de `streaming-json`), seules restent celles de grok (`builtin:*`, `compact`, `context`, `memory`, `hooks-*`, `plugins`…) : les skills que grok charge depuis le poste sont remplacés par un seul nom, `exemple-skill`. `node scripts/grok-record.mjs --rewrite` applique ce filtre aux flux déjà là sans relancer grok.

| Fichier | Contenu |
|---|---|
| `probes.json` | les sondes (`--version`, aides, `models`, `--effort` faux puis `low` à `minimal`, `-p` en `json`), et ce que la seconde passe a vu : genres de `session/update`, notifications `_x.ai/*`, erreurs |
| `init-session.jsonl` | `initialize` (`loadSession`, `sessionCapabilities` `list`/`resume`/`close`, `_meta` `x.ai/*`, `authMethods` `cached_token` et `grok.com`), `authenticate` `cached_token`, `session/new` (modes `default`/`plan`/`ask`, modèle `grok-4.7` seul, `configOptions` `model` seul), `session/list`, `session/set_model` refusé pour `grok-build` et `grok-4.7-low`/`high`/`xhigh`, accepté pour `grok-4.7-medium` et `grok-4.7` |
| `modes-options.jsonl` | `session/set_mode` sur chaque mode (`current_mode_update`), un mode inconnu refusé, `session/set_config_option` `model`, une valeur inconnue refusée ; puis un tour refusé (`rate_limit`) |
| `load-session.jsonl` | `session/load` d'une session d'un autre process, acceptée (elle n'avait aucun tour : rien n'est rejoué), un tour refusé, puis une session inconnue (« Path not found », `FS_NOT_FOUND`) |
| `cancel.jsonl` | un tour refusé, puis `session/cancel` |
| `mcp-server.jsonl` | `session/new` avec un serveur MCP HTTP et son en-tête `Authorization` : le serveur d'essai reçoit `initialize` (MCP `2025-11-25`) avec l'en-tête |
| `rate-limit.jsonl` | un tour refusé par le quota : `_x.ai/session_notification` `turn_completed` `stop_reason: rate_limit`, puis l'erreur `-32003` « Rate limited » de `session/prompt` |
| `sandbox.jsonl` | `grok --no-auto-update --sandbox read-only agent stdio` sous Windows : « sandbox could not be applied: this build has no sandbox enforcement for this platform » |
| `print-streaming-json.jsonl` | `grok -p … --output-format streaming-json` refusé par le quota : `available_commands` puis `error` |

## Les tours sans quota (GB-8, ESC-92)

Enregistrés le 2026-12-07 par `node scripts/grok-record.mjs --grok <grok.exe> --fake-model` : le même `grok 2.0.13`, mais branché sur **un modèle que joue le script** (un point d'entrée OpenAI `chat/completions` local, nommé par le `config.toml` d'un `GROK_HOME` jetable), avec un dossier utilisateur jetable. Aucun compte ni jeton du forfait. Ce qu'ils montrent est le côté ACP de grok (ses requêtes au client, ses demandes de permission, ce qu'il fait des réponses), pas les choix d'un vrai modèle. Le client annonce `clientCapabilities._meta["x.ai/ask_user_question"]: true`.

| Fichier | Contenu |
|---|---|
| `turn-question.jsonl` | l'outil `AskQuestion` : `_x.ai/ask_user_question` (`questions` avec `id`, `options` avec `id`/`label`/`description`, `multiSelect`, `mode`), la réponse `{"outcome": "accepted", "answers": {"<question>": "<libellé>"}}`, l'outil terminé |
| `turn-plan.jsonl` | en mode `plan`, l'outil `CreatePlan` : `_x.ai/exit_plan_mode` (`planContent` : en-tête YAML `name`/`overview`/`todos`/`isProject`, puis le plan), la réponse `{"outcome": "approved"}`, puis `current_mode_update` → `default` par grok lui-même |
| `turn-plan-revise.jsonl` | le même plan renvoyé : `{"outcome": "revise", "feedback": "…"}`, grok reste en `plan` et le modèle reçoit « The user wants to revise the plan. The user said: … » |
| `turn-permission.jsonl` | `GROK_AUTO_PERMISSION_MODE=0`, mode `default` : une écriture dans le dépôt, `git status`, une écriture hors du dépôt, `git add` ; chaque écriture et `git add` passent par `session/request_permission` (`allow-edits-session`, `allow-once`, `reject-once`), `git status` non |
| `turn-accept-edits.jsonl` | `grok --permission-mode acceptEdits agent stdio` : l'écriture dans le dépôt passe sans demande ; hors du dépôt et `git add` sont demandés |

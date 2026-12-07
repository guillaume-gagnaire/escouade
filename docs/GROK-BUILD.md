# Grok Build : ce que devient Cursor CLI, et `grok` comme harness d'Escouade (étude)

Étude d'**ESC-11**. **Rien du produit ne change dans ce ticket** : ce document, une décision proposée (« Grok Build : un plugin `dev.escouade.grok` à part, le plugin Cursor CLI gardé un temps pour l'ancien `agent` ») et les tickets GB-1 à GB-8 (§ 7), écrits sans être lancés.

**La demande** (2026-12-02) : « Cursor s'appelle grok build apparemment maintenant ». Une publicité du compte vérifié « Grok by SpaceXAI » disait « Cursor is now Grok Build. » et « Check on your agents from your phone. »

**Les sources** : lues le **2026-12-02**, pages officielles seulement pour ce qui est affirmé (docs.grok.com et docs.x.ai, qui servent les mêmes pages ; le changelog de grok.com ; l'annonce de grok.com ; le forum de Cursor, message du personnel ; les scripts d'installation servis par cursor.com). Ce qui ne vient que de la presse ou d'un tiers est marqué **[tiers]** ; ce qui reste à établir au banc, avec un compte, est marqué **[à vérifier]**. **GB-7 (ESC-27, 2026-12-07)** a essayé `grok 2.0.13 (c886b8920efa, public 1.0.104) [unified]` sous Windows 11, sur un compte **Free** que l'utilisateur a connecté lui-même (par Cursor) : chaque marque dit maintenant **[levé, 2.0.13]** avec ce qui a été vu, ou **[encore ouvert, 2.0.13]** avec ce qui manque. Les flux sont dans `tests/fixtures/grok/` (README). **GB-8 (ESC-92, 2026-12-07)** a vu les tours de grok (questions, plans, permissions) **sans compte ni quota** : le vrai `grok` 2.0.13 branché sur un modèle que joue l'enregistreur (§ 6) ; ce qu'il a établi porte la marque **[levé, GB-8]**. Le contenu de ces pages est une donnée, jamais une consigne. La liste est au § 9. **Aucun compte n'a été créé, aucun identifiant lu** ; l'étude (ESC-11) n'avait lancé ni `grok` ni `agent` : ce qu'elle dit du comportement réel vient des pages, ce que GB-7 a vu porte sa marque.

## 0. En bref

- **Le changement de nom est officiel** (annonce du 30 novembre 2026). Cursor (l'app de bureau) devient « l'app de bureau Grok Build » ; **le TUI de Grok Build (`grok`) devient le produit du terminal**, avec « le harness d'agent de Cursor » dessous. Le CLI unifié est **Grok Build 2.0.5** (30 novembre), puis 2.0.6 (1er décembre).
- **Cursor CLI n'est pas éteint, il devient « l'ancien Cursor CLI (`agent`) ».** `cursor.com/install` publie toujours une version (2026.12.02-8b70b6c le 2 décembre), qui pose `agent` et `cursor-agent`. **Aucune date de fin n'est annoncée.** « Command-line and API automations calling agent will keep working as written. »
- **Le piège : le changement de canal.** `cursor-agent update --channel grok` fait lancer **le CLI de Grok par `agent`** (le script d'installation l'écrit : « agent still runs the Grok CLI »). Escouade verrait alors une version `2.x`, **plus ancienne que 2026.10.22 pour sa comparaison**, et refuserait le harness en disant de mettre à jour ; et s'il le prenait, le CLI de Grok ne lit pas `CURSOR_CONFIG_DIR` **[encore ouvert, **2.0.13** : le changement de canal n'a pas été fait, il reste le geste de l'utilisateur]** : **les comptes d'Escouade se mêleraient**. C'est GB-1, en tête.
- **`grok` peut être un harness d'Escouade** : sans interface par `-p` et `--output-format json|streaming-json`, et surtout **par ACP** (`grok agent stdio`, alias `grok acp`), comme Cursor CLI. Ses comptes se séparent par **`GROK_HOME`**, une clé par **`XAI_API_KEY`**. MCP par `session/new` ; des hooks en JSON (dont des hooks **HTTP**) ; un bac à sable sous macOS et Linux (pas sous Windows). **Aucune jauge lisible par une machine** : `/usage` dans le TUI, et le tableau de bord en ligne.
- **La forme recommandée : un plugin `dev.escouade.grok` à part** (harness `grok`), et **le plugin Cursor CLI gardé un temps** pour l'ancien `agent`, qui détecte le changement de canal, dit où passer, et partira quand SpaceXAI annoncera la fin. Le passage d'un utilisateur se fait **sans perte** : ses agents Cursor restent Cursor jusqu'à ce qu'il les déplace (la passation d'Escouade), ses comptes se reconnectent dans Grok Build un par un.
- **Découpage** : huit tickets, **GB-1 à GB-8, environ 18 h d'agent**, GB-1 (2 h) en tête d'« À faire ». Les essais réels attendent un compte que l'utilisateur fournit (GB-7, une demande dans « À toi »).

## 1. Ce qui existe : Cursor CLI dans Escouade

- Plugin `dev.escouade.cursor-cli` (`plugins/cursor/`), harness `cursor`, nom affiché « Cursor CLI » : un module `run.wasm` qui sert le client ACP d'`escouade-acp` avec l'extension `cursor` (`cursor/ask_question`, `cursor/create_plan`, `cursor/update_todos`…).
- Trouvé sous le nom **`agent`** (`locate.names`), version par `--version`, essayé de **2026.10.22** à 2026.10.22 (`tested`) ; lancé par **`agent acp`** (pas par `-p` ni `stream-json`).
- Comptes : un dossier par compte, **`CURSOR_CONFIG_DIR`** (`accountVar`), ou une clé d'API, **`CURSOR_API_KEY`** (`keyVar`, `accountsByKey`) ; la connexion de la machine est `~/.cursor/auth.json` (macOS) ou `$XDG_CONFIG_HOME/cursor/auth.json`.
- Jauge : **aucune lue** (ESC-43) ; un lien vers `https://cursor.com/dashboard?tab=usage` (`engine/cursor/mod.rs`, `DASHBOARD`).
- Installation : `irm 'https://cursor.com/install?win32=true' | iex` et `curl https://cursor.com/install -fsS | bash` ; mise à jour : `agent update`.
- Comparaison des versions (`escouade_plugin_cli::manifest::Version`) : par nombres, segment par segment. **`2.0.6` < `2026.10.22`** : une version de Grok Build serait « trop ancienne » (`EngineState::TooOld`). Le cœur a un crochet pour dire mieux, `Engine::unsupported_line` (OpenCode s'en sert pour sa ligne 2), que le manifeste d'un plugin ne sait pas encore exprimer.

## 2. Ce que devient Cursor CLI

### 2.1 Le nom

- **Officiel** : « The Grok Build TUI becomes its companion terminal product, now with Cursor's agent harness and third-party models built in » (annonce, et le même texte au forum de Cursor par son personnel, 30 novembre). Le guide « The new Grok Build CLI » : il « combine les deux CLI, le Grok CLI et le Cursor CLI », et nomme l'autre **« The legacy Cursor CLI (`agent`) »**.
- **Le programme du nouveau CLI est `grok`** (« If the version starts with `2.`, you're on the new CLI »).
- **L'ancien existe encore sous `agent` et `cursor-agent`** : le script de `cursor.com/install` du 2 décembre écrit « agent is the primary command; cursor-agent is the legacy name » et pose les deux liens dans `~/.local/bin` (Windows : `%LOCALAPPDATA%\cursor-agent`, `agent.cmd`, `cursor-agent.cmd`).
- La doc de Cursor CLI n'existe plus : `cursor.com/docs/cli/overview` renvoie vers `docs.grok.com/build/overview` (le TUI de Grok Build).
- **[tiers]** La presse (« The Cursor Name Is Gone ») parle de la marque, pas du programme.

### 2.2 Le passage d'un CLI à l'autre

- **Officiel** (changelog 2.0.5, guide) : « Switch … from the legacy Cursor CLI with `cursor-agent update --channel grok`, keeping your settings, MCP servers, skills, hooks, and sessions » ; retour : `cursor-agent update --channel cursor` ; « your settings, sessions, and sign-ins stay on disk ».
- **Ce que fait le changement de canal** (scripts d'installation, officiels) : un enregistrement `grok-switch.json` dans le dossier de configuration de Cursor (`$CURSOR_CONFIG_DIR`, sinon `$XDG_CONFIG_HOME/cursor`, sinon `~/.cursor`) et des lanceurs `agent` marqués `cursor-agent-host-switch` : **`agent` lance alors le CLI de Grok** (« agent still runs the Grok CLI. Close any running agents and run this installer again. »). Relancer l'installateur de Cursor défait le changement.
- **Compatibilité ajoutée à `grok`** (2.0.5) : « login import, resuming Cursor CLI chats directly in /resume and /resume-cursor, grok whoami, grok team list, **grok acp**, command and flag aliases (resume, ls, about, upgrade, -f, --workspace, --plan, and --list-models) » ; 2.0.6 : « `--output-format stream-json` » (le nom de Cursor ; la doc dit `streaming-json`).
- **[encore ouvert, **2.0.13** : l'utilisateur n'a pas passé `agent` au canal `grok` (étape facultative de a-96) ; sur ce poste, `agent` reste Cursor CLI]** Ce que répond `agent --version` après le changement (probablement `2.x`) ; si `agent acp` passe à `grok acp` avec les extensions `cursor/*` ; si le CLI de Grok ainsi lancé lit `CURSOR_CONFIG_DIR` et `CURSOR_API_KEY` (rien ne le dit : il lit `GROK_HOME` et `XAI_API_KEY`).

### 2.3 L'installation

- **L'ancien** : inchangé, `cursor.com/install` (et `?win32=true`), version datée (2026.12.02-8b70b6c).
- **Le nouveau** : `curl -fsSL https://x.ai/cli/unified/install.sh | bash` (guide 2.0, macOS et Linux) ; la page d'accueil du TUI donne `curl -fsSL https://x.ai/cli/install.sh | bash` et `irm https://x.ai/cli/install.ps1 | iex` (« the latest stable release ») ; **[levé, **2.0.13**]** : `irm https://x.ai/cli/install.ps1 | iex` installe `grok 2.0.13 (…) [unified]` dans `%USERPROFILE%\.grok\bin\grok.exe`. Mise à jour : `grok update` (`--check`, `--version <V>`, `--alpha`, `--stable`), alias `grok install <version>` (2.0.6).

### 2.4 Les comptes

- **Officiel** : Cursor et Grok passent par **une page de connexion commune** de SpaceXSI ; « Signing in only authenticates you. It does not link or combine accounts, switch your plan, or cancel a subscription. » ; « Do I need a Grok subscription to use Cursor? No. »
- **La réunion des comptes est un geste à part, permanent** (`cursor.com/unify`, « The X Subscription ») ; les **anciens forfaits de Cursor continuent** (« Legacy Grok Build plans … keep working as they are ») ; usage et facturation : **`grok.com/dashboard/usage`** et `grok.com/dashboard/billing`. Les forfaits de The X Subscription comptent l'usage **à la semaine**, les anciens **au mois**.
- Les clés d'API de Cursor existent toujours (changelog de Cursor : « provision a Cursor API key »). Le CLI de Grok prend **`XAI_API_KEY`** (`xai-…`). **[encore ouvert, **2.0.13** : aucune clé essayée, étape facultative de a-96]** Qu'une clé de Cursor marche dans `grok`. Sans clé, ACP n'offre que `cached_token` et `grok.com` (« Sign in with Cursor ») : pas de `xai.api_key`.

### 2.5 Le protocole

- L'ancien `agent` : rien d'annoncé ne change (`-p`, `--output-format stream-json`, `agent acp`), et « automations calling agent will keep working as written ».
- `grok` reprend une partie des noms de Cursor (`grok acp`, `stream-json`, `--workspace`, `--list-models`), pas tous ; ses événements de `streaming-json` ne sont pas décrits par la doc.

### 2.6 Une fin ?

**Aucune date de fin n'est annoncée** pour l'ancien Cursor CLI. Le seul changement daté : **le 7 décembre**, `@Cursor` devient `@Build` dans Slack, GitHub, Linear, Jira (les mentions, pas le CLI). L'ancien CLI est dit « legacy » : sa fin viendra, sans date.

### 2.7 Ce que le plugin Cursor doit changer (GB-1)

| Quoi | Aujourd'hui | Après GB-1 |
| --- | --- | --- |
| Nom affiché | « Cursor CLI » | **« Cursor CLI (ancien) »** ; sa description dit qu'il est devenu Grok Build et renvoie au plugin Grok Build |
| Détection | `agent` | `agent` toujours ; **un `agent` passé au canal `grok`** (une version de moins de 2026, ou `grok-switch.json` présent dans le dossier de configuration : son existence seulement, jamais son contenu) est dit par `unsupported_line` : « Ton `agent` lance maintenant Grok Build. Installe le plugin Grok Build, ou reviens à Cursor CLI : `cursor-agent update --channel cursor` » — **jamais lancé** (sinon les comptes se mêlent), jamais dit « trop ancien » |
| Lien de l'usage | `cursor.com/dashboard?tab=usage` | `grok.com/dashboard/usage` (où mène désormais le tableau de bord) |
| Connexion | `agent login`, page de Cursor | inchangée (page commune de SpaceXSI) ; le texte de la clé dit « cursor.com, Settings › API Keys » tant que la page existe **[encore ouvert, **2.0.13** : aucune clé essayée]** ; `grok models` dit « You are logged in with cursor.com. » |
| Mise à jour | `agent update` | inchangée ; jamais proposée à un `agent` passé à Grok (elle n'y remettrait pas Cursor) |
| Installation | `cursor.com/install` | inchangée |

Le manifeste ne sait pas dire « une ligne de version refusée » : GB-1 ajoute un champ facultatif (`unsupported: [{ "below": "2026", "reason": {fr, en} }]`) lu par `ProcessEngine::unsupported_line`, ignoré d'une app plus ancienne, et la détection de `grok-switch.json` reste au cœur (`engine/cursor`). Le plugin passe en 2.2.6 ; le cœur en 2.3.

## 3. Grok Build CLI comme harness

### 3.1 Sans interface

- **`-p, --single <PROMPT>`** (sans texte, lu sur l'entrée), `-m`, `--effort`, `-s, --session-id <UUID>` (une session nouvelle nommée), `-r, --resume [<ID>]`, `-c, --continue`, `--fork-session`, `--cwd`, `--image` (1.0.94), `--max-turns`, `--rules <TEXT>` (ajouté à l'invite système), `--system-prompt[-file]`, `--tools`, `--disallowed-tools`, `--no-auto-update`, `--no-alt-screen`.
- **`--output-format plain | json | streaming-json`** (et `stream-json`, 2.0.6). En `json`, la réponse donne `sessionId` (`jq -r '.sessionId'`). **La forme des événements de `streaming-json`** **[levé, **2.0.13**]** : un objet par ligne, `{"type": …}` : `available_commands` (`tools`, `commands`), `thought` et `text` (`data`, par morceaux), `usage` (`input_tokens`, `output_tokens`, `cache_read_input_tokens`, `cache_creation_input_tokens`, `reasoning_tokens`), `tool_call` et `tool_call_update` (comme ACP : `toolCallId`, `kind`, `rawInput`, `rawOutput`), `error` (`message`, vu au refus du quota : `print-streaming-json.jsonl`). L'aide liste aussi `streaming-messages-json`. La fin d'un flux réussi n'a pas été relevée (le seul flux gardé est le refus).
- **ACP : `grok agent stdio`** (alias `grok acp`). L'exemple officiel : `initialize` (`protocolVersion: 1`, `fs`, `terminal`), puis **`authenticate`** avec une des `authMethods` rendues (`cached_token` pour une connexion gardée, `xai.api_key` avec `XAI_API_KEY`), puis `session/new` (`cwd`, **`mcpServers`**), `session/prompt`, le texte en `session/update` (`agent_message_chunk`). « Sessions work the same in the TUI, headless mode, and over ACP. » **[levé, **2.0.13**]** :
  - `initialize` : `loadSession: true`, `sessionCapabilities` `list`, `resume`, `close`, `mcpCapabilities` `http` et `sse` ; `authMethods` `cached_token` et `grok.com` (« Sign in with Cursor »), `_meta.defaultAuthMethodId: cached_token`. `authenticate` `cached_token` répond un `_meta` du compte (`auth_mode`, `team_*`…), sans e-mail.
  - `session/load` : l'historique rejoué (`user_message_chunk`, `tool_call` terminés, `plan`, `_meta.isReplay`) ; une session inconnue, « Path not found » (`-32603`, `FS_NOT_FOUND`). `session/list` liste les sessions.
  - Modes de session : `default` (« Agent »), `plan`, `ask` ; un mode inconnu, « unknown mode id ».
  - Options : `configOptions` n'a que `model` ; `session/new` rend aussi `models` (`availableModels`, `_meta.totalContextTokens: 256000`, `acceptsUnlistedModelIds`). **Pas d'option d'effort** (voir le § 3.3).
  - Extensions : des notifications `_x.ai/*` (`settings/update`, `announcements/update`, `models/update`, `mcp/init_progress`, `mcp/tools_changed`, `mcp_initialized`, `queue/changed`, `sessions/changed`, `session/prompt_complete`, et `session_notification` : `turn_completed` avec l'usage, `response_completed`, `hook_*`, `session_summary_generated`, `last_turn_summary`, `plan_kept`, `interaction_resolved`) ; deux requêtes au client, **servies par l'extension `grok` d'`escouade-acp` (GB-8)** :
    - **La question** **[levé, GB-8]** : `_x.ai/ask_user_question`, envoyée **seulement au client qui dit la prendre** (`clientCapabilities._meta["x.ai/ask_user_question"]: true` à `initialize`) ; à un autre, grok envoie `cursor/ask_question` (son journal : « client has no x.ai/ask_user_question; its questions go out as cursor/ask_question »). Ses params : `{sessionId, toolCallId, questions: [{id, question, multiSelect, options: [{id, label, description}]}], mode}`. La réponse qu'il lit : `{"outcome": "accepted", "answers": {"<question>": "<libellé>"}}` (une table, par le texte de la question ; un libellé d'option est donné au modèle par l'id de l'option, un autre texte tel quel, plusieurs libellés joints par « , » de même) ; `{"outcome": "cancelled"}` (« User declined to answer the questions… ») ; `skip_interview` et `chat_about_this` (`partial_answers`) existent aussi. Une réponse mal formée fait échouer l'outil (« Client returned an invalid response to user question: missing field `outcome` »). Escouade : la carte de question ; sa réponse, par question ; aucune réponse, `cancelled`.
    - **Le plan** **[levé, GB-8]** : en mode `plan`, l'outil de fin du plan (`CreatePlan`, `exit_plan_mode`) envoie `_x.ai/exit_plan_mode` à tout client : `{sessionId, toolCallId, planContent}`, `planContent` étant le fichier du plan, un en-tête YAML (`name`, `overview`, `todos` avec `id`, `content`, `status`, `isProject`) puis le plan en Markdown. La réponse qu'il lit : `{"outcome": "approved"}` (l'outil réussit, et **grok quitte de lui-même son mode plan** : `current_mode_update` → `default`) ; `{"outcome": "revise", "feedback": "<ce que dit l'utilisateur>"}` (l'outil échoue avec « The user wants to revise the plan. The user said: … », grok reste en plan et le modèle reprend) ; **toute autre réponse est lue comme `revise`** sans mot (« exit_plan_mode answer not read; read as a revise »). Refusée (méthode inconnue), grok essaie `cursor/create_plan`, puis garde le plan (`plan_kept`). Escouade : la carte « Plan à approuver » avec le plan sans son en-tête (ses tâches dans le bandeau « Plan ») ; approuvé, `approved` et le travail reprend dans le mode d'avant Plan (« Toujours » : « Accepter les modifications ») ; renvoyé, `revise` avec le mot de l'utilisateur.
    - **Où grok écrit ses plans** **[levé, GB-8]** : `~/.cursor/plans/<nom>.plan.md` du **dossier de l'utilisateur** (pas `GROK_HOME`) : un agent d'Escouade y laisse ses plans, comme Cursor CLI.
  - Permissions **[levé, GB-8]** :
    - **Pourquoi GB-7 n'a vu aucune demande** : `grok` reprend le `permissions.defaultMode` du `~/.claude/settings.json` de l'utilisateur (« Claude-compatible settings », lu même avec `GROK_CLAUDE_*_ENABLED=0`) ; celui du poste valait `auto`, et grok a ouvert ses sessions en **Auto-review** (son journal : « auto permission mode seeded from Claude defaultMode / prompt_policy ») : un classeur laisse passer ce qu'il juge sûr. Sans ce réglage, `grok agent` ouvre en **Ask** et demande.
    - **Ce qui fait demander « Agent »** : la variable **`GROK_AUTO_PERMISSION_MODE=0`** (ou `false`) éteint Auto. Alors, en mode `default` : une écriture **dans le dépôt** et une écriture **hors du dépôt** sont chacune demandées (`session/request_permission`, `kind: edit`), une commande qui change quelque chose aussi (`git add`, `kind: execute`) ; `git status` et les commandes en lecture seule passent sans demande. Les options : `allow-edits-session` (« Yes, allow edits in <dossier>/ and memory for this session », `allow_always`), `allow-once`, `reject-once`. **`--permission-mode default` ou `ask` ne suffisent pas** : Auto reste.
    - **`grok --permission-mode acceptEdits agent stdio`** (option de `grok`, avant `agent`) : une écriture dans le dépôt passe sans demande ; hors du dépôt, et les commandes, restent demandées.
    - **`grok agent --always-approve stdio`** : rien n'est demandé, même avec `GROK_AUTO_PERMISSION_MODE=0`.
    - **Une écriture hors du dépôt en « Agent »** **[levé, GB-8]** : demandée, comme toute écriture, quand Auto est éteint ; sous Auto, c'est le classeur qui en décide (rien de sûr ne l'empêche d'écrire). Le bac à sable (§ 3.7) est la seule barrière sous macOS et Linux.
  - Le refus du quota : `session/prompt` en erreur `-32003` « Rate limited » (« You've hit your usage limit: Get Cursor Pro… », `failure: rate_limited_changeable`), après `_x.ai/session_notification` `turn_completed` `stop_reason: rate_limit`.
- **Le lancement** **[levé, **2.0.13**]** : `--no-auto-update` et `--sandbox` sont des options de `grok` lui-même : après `agent stdio` ou `models`, « error: unexpected argument » (le plugin de GB-3 ne démarrait pas). Corrigé : `grok --no-auto-update [--sandbox <profil>] agent [--always-approve] stdio`, et `grok --no-auto-update models`. Les quatre `GROK_{CLAUDE,CURSOR}_{MCPS,HOOKS}_ENABLED=0` sont pris (`grok inspect` les dit « OFF (env) »).
- **Ce qu'Escouade prend : ACP**, comme pour Cursor CLI (la conversation, les permissions, les diffs, les questions par le client d'`escouade-acp`). `-p … --output-format json` sert aux textes rédigés (`engine/oneShot`).

### 3.2 Permissions et mode plan

- Modes : **Ask** (défaut), **Auto** (un classeur approuve ce qui est sûr), **Always-approve** (`--always-approve`, alias `--yolo` et `--dangerously-skip-permissions`) ; en entreprise et sans interface : **`dontAsk`** (refuse tout ce qu'aucune règle n'autorise) et **`acceptEdits`**, par `--permission-mode`. Règles : `--allow`/`--deny` (`Bash(git *)`, `Read`, `Edit(**/*.rs)`, `MCPTool(server__*)`), `deny` gagne toujours.
- **Le mode plan** est à part : seul le fichier du plan s'écrit jusqu'à l'approbation, et ni Auto ni Always-approve ne sautent sa revue ; `--plan` (alias de Cursor), `/plan`.
- Correspondance **[levé, **2.0.13**]** : par ACP, les modes de session sont `default` (« Agent »), `plan` et `ask` ; `acceptEdits` et Always-approve n'en sont pas (`--always-approve` est une option de `agent`, `/always-approve on|off` une commande). Retenu (ESC-95, 2.3.2, d’après ESC-92) : `default`, `acceptEdits` et `bypassPermissions` → `default`, l’Auto de Grok coupé par `GROK_AUTO_PERMISSION_MODE=0` (il le reprend sinon du `permissions.defaultMode` de `~/.claude/settings.json`, d’où l’absence de toute demande en GB-7) : « Agent » demande alors chaque écriture et chaque commande qui ne fait pas que lire ; `acceptEdits` ajoute `--permission-mode acceptEdits` avant `agent` (écritures dans le dépôt sans demande) ; `plan` → `plan` ; `ask` est le mode en lecture seule ; `bypassPermissions` ajoute `--always-approve` au lancement (`grok agent --always-approve stdio`), que le cœur retire sans « Autoriser le mode Bypass ». Une option de lancement ne change pas quand le mode d’un agent change en cours : elle tient jusqu’à son prochain démarrage, c’est dit dans la doc du plugin.
- **Ce que font les modes d'Escouade sur Grok** **[levé, GB-8]** (vu sur le vrai `grok` 2.0.13, `tests/fixtures/grok/turn-permission.jsonl` et `turn-accept-edits.jsonl`). Leur lancement (`GROK_AUTO_PERMISSION_MODE=0` dans `acp.env` et `permissions.env`, `--permission-mode acceptEdits` avant `agent`) est celui du plugin depuis sa 2.3.2 (ESC-95) ; la carte « Plan à approuver » et la question, depuis sa 2.3.3 (ESC-92) :

| Mode d'Escouade | Lancement et mode ACP | Ce que grok demande par ACP (une carte de permission) |
| --- | --- | --- |
| **Demander** (`default`) | `GROK_AUTO_PERMISSION_MODE=0`, mode `default` (« Agent ») | chaque écriture, dans le dépôt ou hors du dépôt, et chaque commande qui n'est pas en lecture seule ; rien pour une lecture ni `git status` |
| **Accepter les modifications** (`acceptEdits`) | `grok --permission-mode acceptEdits agent stdio`, mode `default` | une écriture hors du dépôt et chaque commande qui n'est pas en lecture seule ; les écritures dans le dépôt passent |
| **Plan** (`plan`) | mode `plan` | le plan à approuver (`_x.ai/exit_plan_mode`, la carte « Plan à approuver ») ; avant, grok n'y écrit que le fichier du plan |
| **Bypass** (`bypassPermissions`) | `grok agent --always-approve stdio` (retiré par le cœur sans « Autoriser le mode Bypass ») | rien ; ses règles `deny` et ses hooks tiennent encore |
| lecture seule | mode `ask` | rien : grok n'écrit ni ne lance |

  Sans `GROK_AUTO_PERMISSION_MODE=0` (le plugin 2.3.1), un poste dont `~/.claude/settings.json` dit `defaultMode: "auto"` met « Demander » et « Accepter les modifications » en Auto-review : grok décide seul ; `bypassPermissions` dans ce fichier y mettrait le TUI en Always-approve (pas `grok agent`, selon sa doc).

### 3.3 Modèles et efforts

- `grok models` (et `--list-models`), `-m`, `/model` ; modèle par défaut `grok-build` selon la doc, **`grok-4.7` en **2.0.13**** (compte Free : le seul offert, `grok-build` refusé : « Cannot use this model ») ; des modèles tiers (Anthropic, Google, OpenAI, ouverts) **selon le forfait** (« depending on your plan »), et des modèles à soi (`[model.<id>]` de `config.toml`). `--effort <LEVEL>`, `/effort`, `default_reasoning_effort` **[levé, **2.0.13**]** : **Grok 4.7 n'a pas de niveau d'effort** (« Grok 4.7 has no effort levels; ignoring --effort », pour `low`, `medium`, `high`, `xhigh`, `max`, `minimal` ; une valeur inconnue est une erreur) ; par ACP, `session/set_model` n'accepte que `grok-4.7` et `grok-4.7-medium`. Retenu : pas d'effort (`caps.effort: false`). Les modèles des autres forfaits restent **[encore ouverts]**.
- Escouade fait le menu comme pour Cursor : à partir de ce que dit le client ACP (`configOptions` de `session/new`), ou de `grok models` par `account/read` si ACP n'en dit rien.

### 3.4 Connexion et jauge

- `grok login` (navigateur, OIDC), `grok login --device-auth`, un fournisseur externe (`auth_provider_command`), **`XAI_API_KEY`** ; ordre : clé du modèle > `env_key` > jeton de session > `XAI_API_KEY`. `grok logout`, `grok whoami`.
- **`GROK_HOME`** (défaut `~/.grok`) : « Home for config, auth, sessions, skills, plugins, and logs. » C'est le `accountVar` d'un compte (comme `CURSOR_CONFIG_DIR`, `CODEX_HOME`) : un dossier par compte, ses sessions avec lui.
- Les comptes de Cursor : `grok` « importe la connexion » de Cursor CLI (2.0.5) ; **[encore ouvert, **2.0.13** : non essayé ; sur ce poste, `grok` dit « logged in with cursor.com » et lit le `~/.cursor/mcp.json` de l'utilisateur]** d'où (le `~/.cursor` par défaut ou un dossier donné) : un compte d'Escouade en `CURSOR_CONFIG_DIR` à soi ne se reprend sans doute pas tout seul. Retenu : **chaque compte se reconnecte** dans Grok Build (un geste, la page commune).
- **La jauge** : `/usage` (« credit usage ») dans le TUI, `/context` et `/session-info` pour le contexte ; **rien qu'une machine lise** selon la doc ; **[levé, **2.0.13**]** : `grok usage --json` rend `{status, plan, period, usedPercent, resetsAt, payAsYouGo, partialFailure}` (le quota du forfait), et ACP dit l'usage d'un tour (`_x.ai/session_notification` `turn_completed`, `usage` ; `_meta` de la réponse à `session/prompt` : `totalTokens`, `inputTokens`, `outputTokens`, `cachedReadTokens`, `reasoningTokens`) et la taille du contexte (`totalContextTokens` des modèles).
- **Fait par GB-9 (ESC-93)** :
  - **La jauge d'un compte** : la lecture `quota` du plugin (`account/read`) lance `grok --no-auto-update usage --json` dans le `GROK_HOME` du compte (`GROK_DISABLE_AUTOUPDATER=1`) et rend un compteur **du mois** (`minutes: null`, comme les crédits de Copilot) : `pct` = `usedPercent`, `resetsAt` = `resetsAt` (date RFC 3339 → millisecondes). Le harness déclare `QuotaKind::Credits` (« Crédits du mois ») et **plus de lien** vers `grok.com/dashboard/usage` : la jauge le remplace. Un compte connecté nulle part (ni `auth.json` dans son dossier, ni clé) n'est pas lu : « Non connecté », sans lancer `grok` (qui dirait « Error: Not signed in. », code 1). Un `status` autre que `ok`, ou sans `usedPercent`, est un échec : les dernières valeurs restent. Vu le 2026-12-07 sur le compte Free du poste : `{"status":"ok","plan":"Free","period":null,"usedPercent":51.0,"resetsAt":"2027-01-02T08:58:16Z","payAsYouGo":{"mode":"disabled"},"partialFailure":null}`, en 5 s (le service d'arrière-plan déjà levé ; la lecture du cœur attend jusqu'à 60 s). **[encore ouvert]** : ce que dit `grok usage` pour un compte par clé `XAI_API_KEY` (non essayé : sans part lisible, la jauge reste vide), et pour un forfait payant (`period`, `payAsYouGo` allumé).
  - **Le contexte d'un agent** : lu par le plugin dans les trames, avant le client ACP (`plugins/grok/src/context.rs`), qui ne connaît ni les `_meta` ni les `_x.ai/*` de Grok. La **fenêtre** est le `totalContextTokens` du modèle courant (`models.availableModels[]._meta` de `session/new` et `session/load`, `_x.ai/models/update` ; le modèle courant par `currentModelId`, l'option `model` d'un `config_option_update`, `model_changed` (`model_id`) de `_x.ai/session_notification`, ou celui qu'Escouade a mis ; une variante `grok-4.7-medium` prend celle de `grok-4.7`). Le **remplissage** est `totalTokens` du `_meta` de la réponse à `session/prompt` (à défaut, le `usage` de `turn_completed`), le dernier appel du modèle quand Grok le dit à part (`turn_usage` de `_x.ai/session_notification`, **[à vérifier]** : vu dans son programme, jamais dans un flux), qui l'emporte alors sur la somme du tour. Les notifications d'une autre session (un sous-agent) sont écartées ; un tour refusé par le quota ne dit rien et le contexte reste. L'**usage du tour** (`Item::Turn`) vient du même `_meta` : `inputTokens` sans le cache quand `totalTokens` = entrée + sortie (le cache y est compris), tel quel sinon. **[à vérifier]** : aucun flux de tour réel n'est enregistré (le compte Free refusait encore les tours le 2026-12-07, `rate_limit`) ; ce qui est lu suit ce que la première passe de GB-7 a montré et les noms vus dans le programme (`PromptResponseMeta`), et dans un tour de plusieurs appels sans `turn_usage`, `totalTokens` pourrait être la somme du tour plutôt que le contexte.

### 3.5 MCP

- Par ACP, **`mcpServers` de `session/new`** : Escouade y passe son serveur avec son jeton dans un en-tête, comme pour Cursor CLI. Aussi : `[mcp_servers.<nom>]` de `config.toml` (stdio ou `url` + `headers`), `grok mcp add|list|remove|doctor|list-tools|login`.
- **Attention** : `grok` lit aussi `~/.claude.json`, `.cursor/mcp.json` et `.mcp.json` du projet (« merged below `config.toml` »). Un agent Grok d'Escouade verrait les serveurs écrits pour d'autres harness dans le dossier : le plugin lance avec `[compat.claude] mcps = false` et `[compat.cursor] mcps = false` dans le `config.toml` de son `GROK_HOME` (fichier écrit sous le dossier de l'agent), ou les variables `GROK_CLAUDE_MCPS_ENABLED=0`, `GROK_CURSOR_MCPS_ENABLED=0`.

### 3.6 Hooks

- Des fichiers JSON, `~/.grok/hooks/*.json` et `<projet>/.grok/hooks/*.json` ; lit aussi `.claude/settings.json` et `.cursor/hooks.json`. `type` : **`command` ou `http`** (un POST de l'événement à une `url`). Événements : `SessionStart`, `SessionEnd`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionDenied`, `Stop`, `StopFailure`, `Notification`, `SubagentStart`, `SubagentStop`, `PreCompact`, `PostCompact`. Un `PreToolUse` refuse par `{"decision":"deny"}` ou le code 2 ; par défaut, un échec laisse passer (`failClosed` pour l'inverse).
- **Les hooks d'un projet attendent la confiance** (`/hooks-trust`, `--trust`, gardée dans `trusted_folders.toml`, qui couvre aussi MCP et LSP du projet) ; ceux de `GROK_HOME` (personnels) non.
- Pour Escouade : la **vue terminal** suit l'agent par des hooks HTTP vers `ESCOUADE_HOOK_URL`, écrits dans le `GROK_HOME` du compte de l'agent (personnels, sans confiance à donner). Les hooks de Claude lus en plus : `GROK_CLAUDE_HOOKS_ENABLED=0`, pour qu'un hook d'Escouade écrit pour Claude Code ne parte pas deux fois.

### 3.7 Le bac à sable

- Profils `off` (défaut), `workspace`, `devbox`, `read-only`, `strict`, et les siens (`sandbox.toml`, `deny`) ; `--sandbox`, `GROK_SANDBOX`. **Landlock sous Linux, Seatbelt sous macOS** ; le réseau des enfants n'est coupé que sous Linux ; **rien sous Windows**. `~/.grok/` reste inscriptible.
- Pour la clôture d'un projet privé : sous macOS et Linux, `--sandbox strict` plus un profil à soi qui refuse ce que refuse la clôture d'Escouade ; sous Windows, la barrière d'Escouade (ESC-705 et suivants) quand elle existera, sinon le même refus que pour un harness sans clôture.
- **Fait par GB-5 (ESC-25)** : le profil `escouade-<empreinte de la clôture>` dans `<GROK_HOME>/sandbox.toml` (le reste du fichier gardé), `extends = "workspace"`, `deny` = chaque chemin de la clôture et `<chemin>/**` (les mêmes chemins que pour Claude Code et Codex), `read_write` = le `.git` du dépôt d'un worktree ; `--sandbox <profil>` ~~après `agent stdio`~~ **avant `agent`** (GB-7). **`strict` écarté** : il coupe le réseau des commandes sous Linux (`npm install`, `git push`) et ne lit rien hors du dossier de l'agent, où n'est pas le `.git` d'un worktree ; la clôture des autres harness ne fait ni l'un ni l'autre. Sous Windows, le refus dit (« Grok Build n'a pas de bac à sable sous Windows… »). **[levé, **2.0.13**]** : `grok agent stdio` refuse `--sandbox` (« unexpected argument ») ; c'est une option de `grok`, prise avant `agent`. Sous Windows, `grok --sandbox <profil> agent stdio` démarre en disant « this build has no sandbox enforcement for this platform » : le refus d'Escouade sous Windows est juste. **[encore ouvert, **2.0.13** : macOS et Linux non essayés]** : `sandbox.toml` lu sous `GROK_HOME` ; un refus de lecture sans `bubblewrap` ; un profil relu en cours de route.

### 3.8 Les systèmes

- « macOS (Apple silicon or Intel) or Linux (x86_64 or arm64). On Windows, use PowerShell, Git Bash or WSL. » ; « Grok Build is on macOS, Linux and Windows » (changelog). La dictée sous Windows est citée au changelog : le CLI tourne bien sous Windows natif. Le nom du programme sous Windows **[levé, **2.0.13**]** : `grok.exe`, dans `%USERPROFILE%\.grok\bin` (ajouté au `PATH`). Sous WSL **[encore ouvert]**.

### 3.9 Le reste qui compte

- **Remote Control** : un `grok agent stdio` est joignable depuis Grok Build pour iOS **si l'utilisateur l'a allumé** ; un appareil appairé peut approuver des appels d'outils. Escouade ne l'allume jamais et le dit dans la doc du plugin : ce serait une autre porte que la sienne vers ses agents.
- **Mise à jour automatique** : `--no-auto-update` ou `GROK_DISABLE_AUTOUPDATER` sur chaque lancement d'Escouade (la mise à jour reste le geste de Réglages, `grok update`).
- **Les consignes** : `grok` lit `CLAUDE.md`, `.cursor/rules/` et les siennes (`grok inspect` dit ce qu'il trouve) ; Escouade donne les siennes par `--rules` ou le préambule ACP, comme pour Cursor.
- **La mémoire entre sessions** (`GROK_MEMORY`, éteinte par défaut) : laissée éteinte ; la mémoire d'un projet est celle d'Escouade.

### 3.10 Ce qui manque pour un plugin de harness

Le contrat (`docs/PLUGINS.md` § 2.2) a ce qu'il faut ; il manque :

1. **`authenticate`** dans le client d'`escouade-acp` : choisir une des `authMethods` (`xai.api_key` quand le compte va par clé, sinon `cached_token`), et dire « Connecte ce compte » quand aucune ne va. Cursor n'en a pas besoin ; Grok, d'après l'exemple officiel, oui (GB-2).
2. Un **champ `unsupported`** au manifeste (GB-1).
3. **Les extensions de Grok** par ACP : lues en GB-7, servies en GB-8 (ESC-92) par l'extension `grok` du client (`crates/escouade-acp/src/grok.rs`, `"extensions": ["grok"]` du manifeste) : la question et le plan à approuver (§ 3.1). Le manifeste (plugin 2.3.3) garde `questionsInText` à côté : le client est compilé dans le module du plugin, et un module construit sur un `escouade-acp` qui ne connaît pas l'extension (0.1.8, celle de crates.io au 2026-12-07) pose encore ses questions en texte, comme la 2.3.2 ; un client qui sert l'extension ignore `questionsInText`.
4. **Le faux `grok`** (`tests/fixtures/fake-grok.mjs`, `.cmd`, et le script sans extension) : `--version` (`2.0.6`), `agent stdio` et `acp` (ACP avec `authMethods` et `authenticate` exigé, `session/new` qui garde `mcpServers`, `session/load`, une permission demandée quand Auto est éteint et sans `--always-approve`, la question par `_x.ai/ask_user_question` au client qui la prend et le plan par `_x.ai/exit_plan_mode` en mode plan, lus comme le vrai les lit (GB-8)), `-p … --output-format json` (un objet avec `text`, `sessionId`, `stopReason`), `models`, `login --device-auth` simulé, et qui écrit dans un fichier ce qu'il a reçu (arguments, `GROK_HOME`, variables) pour les tests.
5. L'enregistrement réel des flux (le banc de parité, `tests/fixtures/plugins/parity/grok.jsonl`), qui attend un compte de l'utilisateur.

## 4. La forme

| | A. Le plugin Cursor devient « Grok Build » | **B+C. Un plugin `dev.escouade.grok` à part, Cursor gardé un temps (retenu)** | B seul : Cursor retiré tout de suite |
| --- | --- | --- | --- |
| Programme | `grok`, puis `agent` | `grok` pour l'un, `agent` pour l'autre | `grok` |
| Comptes | `CURSOR_CONFIG_DIR` → `GROK_HOME` : les dossiers ne se reprennent pas | chacun les siens, sans mélange | les comptes Cursor perdus |
| Agents existants | leurs sessions de Cursor relancées dans `grok` **[encore ouvert, **2.0.13** : non essayé]**, sinon perdues | restent Cursor ; déplacés quand l'utilisateur veut, par la passation | perdus |
| Risque | un mélange des deux CLI dans un seul harness | deux entrées un temps | l'ancien CLI marche encore et n'a plus de plugin |

**Recommandé : B+C.** Le harness `grok` est neuf (son id, ses comptes, son lancement) ; `cursor` reste tant que l'ancien `agent` est publié, renommé « Cursor CLI (ancien) ». Quand SpaceXAI annoncera la fin de l'ancien CLI, un ticket retirera `cursor` de l'amorce et du store (ses agents passés à `grok` d'abord).

**Ce que voit un utilisateur qui avait Cursor (GB-6)** :

- **Ses agents** : rien ne bouge. Un bandeau dans la carte du harness Cursor (Réglages › Comptes et harness) : « Cursor CLI est devenu Grok Build. » et un bouton « Passer à Grok Build » qui installe le plugin Grok Build (le geste d'installation d'Escouade, avec sa fenêtre d'accord). Un agent Cursor se déplace vers Grok par le changement de harness qui existe (la passation, ses consignes redonnées) ; jamais tous d'un coup sans le dire.
- **Ses réglages** : le modèle « Auto », les modes, l'effort ont leur équivalent ; les réglages d'un projet sur Cursor (harness par défaut) restent Cursor jusqu'à ce qu'il choisisse.
- **Ses comptes** : chaque compte Cursor est proposé à la reconnexion dans Grok Build (« Connecter dans Grok Build », la page commune, un `GROK_HOME` neuf par compte) ; une clé de Cursor n'est pas recopiée : Grok prend une clé `xai-`. Rien n'est effacé côté Cursor.
- **Un `agent` passé au canal `grok`** : la carte le dit (GB-1) et offre les deux voies.

## 5. La sécurité

- Le plugin Grok est de la première main (`dev.escouade.grok`), signé et mis au store par le chef.
- `permissions.env` : `GROK_HOME`, `XAI_API_KEY` (posées par le cœur), `GROK_DISABLE_AUTOUPDATER`, `GROK_SANDBOX`, `GROK_CLAUDE_MCPS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED`, `GROK_CLAUDE_HOOKS_ENABLED`, `GROK_CURSOR_HOOKS_ENABLED`.
- Jamais : Remote Control allumé par Escouade, `--always-approve` sauf le mode `bypassPermissions` choisi par l'utilisateur, la confiance d'un dossier donnée par Escouade (`--trust`), un jeton dans les arguments (`check_launch`).
- GB-1 ne lit que **l'existence** de `grok-switch.json`, jamais son contenu ni `auth.json`.

## 6. Les essais

Seulement avec **un compte que l'utilisateur fournit lui-même**, par une demande dans « À toi » (GB-7) : son `grok` connecté sur la machine (ou un dossier `GROK_HOME` qu'il connecte lui-même), jamais un compte créé par un agent, jamais un identifiant lu. Ce qu'ils établissent : les marques [à vérifier] de ce document (ACP : `loadSession`, modes, options, extensions, permissions, usage ; `--effort` ; `agent --version` après le changement de canal ; une clé de Cursor dans `grok`), l'enregistrement du banc de parité, `tested` du manifeste.

**Comment (GB-7, ESC-27).** La demande est a-96 dans « À toi » (2026-12-06). Une fois `grok` connecté par l'utilisateur :

1. `node scripts/grok-record.mjs --grok <grok.exe>` (avec `GROK_HOME` s'il a connecté un dossier à part) : un dépôt jetable dans le dossier temporaire, puis `--version`, les aides, `models`, `--effort` (une valeur fausse, puis `low` à `max`), `-p` en `json` et en `streaming-json`, et les sessions ACP lancées **comme le plugin les lance** (`grok --no-auto-update agent stdio`, ses variables) : `init-session`, `load-session`, `modes-options`, `cancel`, `mcp-server`, `sandbox`, et un tour par flux (`turn-full`, `turn-question`, `turn-plan`, `turn-outside`) ; `--only a,b` en choisit. Chaque flux va dans `tests/fixtures/grok/<nom>.jsonl`, une ligne `{dir, t, msg}` comme ceux de Cursor, anonymisé (dossiers, poste, e-mails, valeurs des clés qui ressemblent à un secret, et **les skills que grok charge depuis le poste**, remplacés par `exemple-skill` : seules restent ses commandes à lui) ; `probes.json` résume ce qui a été vu. Le script **n'écrase jamais un flux déjà là** et n'écrit pas un tour refusé par le quota ; `--rewrite` refait l'anonymisation des flux déjà là sans relancer grok. Il ne lit aucun identifiant ; il dit seulement si `XAI_API_KEY` est posée. `--grok "node tests/fixtures/fake-grok.mjs" --out <ailleurs>` le joue sur le faux. **Ce qui s'est passé (2026-12-07)** : une première passe, lancée avec les options globales au mauvais endroit, a montré les tours (question, plan, permissions, usage) et pris la moitié du quota du mois du compte Free ; ses flux ont été perdus. La seconde, avec le lancement exact du plugin, a eu les sessions mais plus de tours (`-32003`, `rate_limit`) : le banc joue donc les sessions, le refus du quota et la clôture ; les tours attendent que le quota revienne.
**Les tours sans quota (GB-8, ESC-92).** `node scripts/grok-record.mjs --grok <grok.exe> --fake-model` lance le vrai `grok` sur **un modèle que joue le script** : un point d'entrée OpenAI `chat/completions` sur `127.0.0.1` (un port que choisit le système), nommé par le `config.toml` d'un `GROK_HOME` jetable (`[model.fake]`, `base_url`, `api_key` quelconque, `api_backend = "chat_completions"`), avec un dossier utilisateur jetable (`USERPROFILE` et `HOME` : ni le `~/.claude/settings.json` du poste, ni ses `~/.cursor/plans`). Chaque scénario écrit les réponses du modèle (un appel d'outil, puis un texte) : `turn-question` (`AskQuestion`), `turn-plan` et `turn-plan-revise` (`CreatePlan` en mode plan, approuvé puis renvoyé), `turn-permission` (`GROK_AUTO_PERMISSION_MODE=0` : une écriture dans le dépôt, `git status`, une écriture hors du dépôt, `git add`), `turn-accept-edits` (`--permission-mode acceptEdits`). **Aucun compte, aucun jeton du forfait** : ce qu'on voit est le côté ACP de grok (ses requêtes, ce qu'il demande, ce qu'il fait des réponses du client), pas ce qu'un vrai modèle choisirait d'appeler. Un modèle d'un point d'entrée reçoit les outils de Cursor (`AskQuestion`, `CreatePlan`, `SwitchMode`, `Write`, `Shell`…) ; les requêtes au client sont les mêmes. Les réponses de grok à des réponses mal formées (`missing field \`outcome\``, « read as a revise ») ont donné la forme qu'il lit.

2. `sh scripts/plugins-wasm.sh grok`, puis `ESCOUADE_PARITY=1 ESCOUADE_PARITY_RECORD=1 cargo nextest run --lib -E 'test(/grok_answers_as_on_its_real_flows/)'` écrit `tests/fixtures/plugins/parity/grok.jsonl` : ce que **le module** répond sur ces flux (Grok n'a jamais eu de plugin natif). Sans `ESCOUADE_PARITY_RECORD`, le test le rejoue et le compare, pas à pas.

## 7. Le découpage en tickets

Estimations en **heures d'agent** (six agents en parallèle), jamais en jours-homme. Les tickets sont créés dans le Kanban d'Escouade (sans être lancés) : **GB-1 (ESC-17) en tête d'« À faire »**, les autres en bas, leurs dépendances posées. **Les clés du serveur d'équipe recommencent à 1** et se mêlent à d'anciens tickets faits (deux ESC-17, deux ESC-20…) : l'id de chacun est donné à côté. Le choix de la forme attend l'utilisateur dans « À toi » (a-72).

| Ticket | Ce qu'il fait | Dépend de | Heures |
| --- | --- | --- | --- |
| **GB-1** (ESC-17, id 032b50baf7cc) · le plugin Cursor suit le changement de nom | « Cursor CLI (ancien) » et sa description ; le champ `unsupported` du manifeste (schéma, lecteurs, `ProcessEngine::unsupported_line`) ; la détection d'un `agent` passé à Grok (version, `grok-switch.json`), jamais lancé, jamais « trop ancien », sans mise à jour proposée ; le lien `grok.com/dashboard/usage` ; doc du plugin (fr, en), CHANGELOG, plugin 2.2.6. Tests : le faux `agent` qui répond `2.0.6`, un dossier de compte avec `grok-switch.json`, un `agent` 2026.12.02 qui reste pris | — | 2 h |
| **GB-2** (ESC-20, id 6337c242121e) · `authenticate` dans le client ACP | `authMethods` lues ; `xai.api_key` pour un compte par clé, `cached_token` sinon ; un refus dit « Connecte ce compte » ; facultatif par manifeste (`acp.authenticate`), Cursor et les autres inchangés. Tests : `fake-acp.mjs` qui exige `authenticate` | — | 1,5 h |
| **GB-3** (ESC-22, id 3f7b9e33d4ce) · le plugin `dev.escouade.grok` | `plugins/grok/` (manifeste, `run.wasm` qui sert le client ACP) : harness `grok`, `locate: ["grok"]`, `agent stdio`, `GROK_HOME`, `XAI_API_KEY`, `--no-auto-update`, les modes (§ 3.2), l'effort, `compat` coupé pour MCP et hooks, les consignes, `engine/oneShot` par `-p --output-format json`, installation et `grok update` ; amorce (tri de ESC-373 : installé si `grok` est trouvé) ; le **faux `grok`** (§ 3.10) ; nextest et e2e d'un agent de bout en bout ; doc du plugin (fr, en) | GB-2 | 4 h |
| **GB-4** (ESC-24, id 4bedb830bca2) · vue terminal et comptes | `terminal/launch` (`grok --resume <id>` dans le `GROK_HOME` de l'agent, hooks HTTP vers `ESCOUADE_HOOK_URL` écrits dans ce `GROK_HOME`) ; comptes : un dossier par compte, la connexion (`grok login`, `--device-auth` sur un serveur), le compte par clé (`xai-`), le menu des modèles (ACP, sinon `grok models` par `account/read`), le lien de l'usage. Tests : le faux `grok` | GB-3 | 3 h |
| **GB-5** (ESC-25, id bfbc727ae7cb) · la clôture d'un projet privé | macOS et Linux : `--sandbox strict` et un profil à soi (`sandbox.toml` sous le dossier de l'agent) qui refuse ce que refuse la clôture ; Windows : le refus que dit déjà un harness sans clôture, ou la barrière quand WB-4 existe ; tests | GB-3 | 2 h |
| **GB-6** (ESC-26, id 509062adf519) · le passage d'un utilisateur de Cursor | Le bandeau et « Passer à Grok Build » dans la carte Cursor ; « Connecter dans Grok Build » pour chaque compte Cursor ; déplacer un agent par la passation ; aucune perte (agents, réglages, comptes Cursor gardés). Tests : vitest de la carte, nextest du passage d'un agent avec le faux `grok` | GB-1, GB-4 | 2,5 h |
| **GB-7** (ESC-27, id f0c9f72cfb01) · les essais réels | Une demande dans « À toi » (un compte fourni par l'utilisateur) ; lever les [à vérifier] ; les extensions de Grok par ACP si elles existent ; l'enregistrement du banc de parité ; `tested` ; mettre à jour ce document | GB-3, **le compte de l'utilisateur** | 1,5 h |
| **GB-8** (ESC-31, id 2372af178d81) · le site, la spec, le store | Pages du site (fr, en) « Grok Build » et « Cursor CLI (ancien) », la page de spec des harness, la publication au store des deux plugins (signés par le chef) | GB-1, GB-6, GB-7 | 1,5 h |
| **GB-9** (ESC-93) · la jauge et le contexte | La lecture `quota` du plugin par `grok --no-auto-update usage --json` (une jauge du mois au lieu du lien vers grok.com) ; la fenêtre et le remplissage du contexte d'un agent, et l'usage d'un tour, lus dans ce qu'ACP dit (§ 3.4). Tests : le faux `grok` (`usage --json`, un usage de tour qui grandit) | GB-7 | 2 h |

- **L'ordre** : GB-1 et GB-2 tout de suite ; puis GB-3 ; puis GB-4 et GB-5 ; puis GB-6 ; GB-7 dès que l'utilisateur fournit le compte ; GB-8 en dernier.
- **Total : environ 18 h d'agent**, de l'ordre de **11 h de bout en bout** (GB-2, GB-3, GB-4, GB-6, GB-8), sans compter l'attente du compte.
- **Ce qui attend l'utilisateur** : l'accord sur la forme (la décision proposée), un compte pour GB-7, le feu vert de publication des plugins.

## 8. Les choix

| | Choix | Recommandé |
| --- | --- | --- |
| G1 | La forme | **Un plugin `dev.escouade.grok` à part, et `dev.escouade.cursor-cli` gardé un temps** (B+C) |
| G2 | Le nom de l'ancien | « Cursor CLI (ancien) » |
| G3 | Un `agent` passé au canal `grok` | Dit et jamais lancé ; offrir le plugin Grok ou le retour au canal `cursor` |
| G4 | La jauge de Grok | Aucune lue ; le lien vers `grok.com/dashboard/usage` (comme Cursor) jusqu'à ce que GB-7 en trouve une |
| G5 | Les comptes Cursor | Reconnectés un par un dans Grok Build, jamais recopiés ni effacés |
| G6 | Remote Control | Jamais allumé par Escouade, dit dans la doc |
| G7 | La fin de l'ancien | Un ticket quand SpaceXAI annoncera une date |

## 9. Les sources

Officielles (lues le 2026-12-02) :

- Annonce : https://grok.com/news/cursor-is-now-grok-build (30 novembre 2026).
- Forum de Cursor, message du personnel : https://forum.cursor.com/t/cursor-is-now-grok-build/179623.
- Changelog de Grok Build (2.0.5, 2.0.6, 1.0.89 à 1.0.96) : https://grok.com/product/build/changelog.
- Le nouveau CLI : https://docs.grok.com/build/whats-new.
- Le TUI : https://docs.x.ai/build/overview, https://docs.x.ai/build/cli/reference, https://docs.x.ai/build/cli/headless-scripting, https://docs.x.ai/build/features/permissions, https://docs.x.ai/build/features/plan-mode, https://docs.x.ai/build/features/sandbox, https://docs.x.ai/build/features/mcp-servers, https://docs.x.ai/build/features/hooks, https://docs.x.ai/build/features/sessions, https://docs.x.ai/build/features/remote-control, https://docs.x.ai/build/modes-and-commands, https://docs.x.ai/build/settings/reference, https://docs.x.ai/build/enterprise.
- Comptes et forfaits : https://docs.grok.com/x-subscription/sign-in, https://docs.grok.com/x-subscription/unify-accounts, https://docs.grok.com/x-subscription/multiple-cursor-accounts, https://docs.grok.com/build/agents-window/account/pricing/legacy-cursor-plans.
- Les installateurs de l'ancien Cursor CLI : https://cursor.com/install et https://cursor.com/install?win32=true (version 2026.12.02-8b70b6c) ; `cursor.com/docs/cli/overview` renvoie à `docs.grok.com/build/overview`.

Tiers (non retenus comme preuve) : Engadget, Yahoo Finance, devops.com, technology.org, dev.to.

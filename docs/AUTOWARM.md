# Garder chaud le cache des agents Claude Code : l'étude (ESC-980), puis la livraison (ESC-981)

Étude du 2026-12-21 sur Claude Code 2.1.353, demandée ainsi : « Crée un plugin autowarm pour Claude Code, pour garder le cache chaud automatiquement (étudie la meilleure façon de le configurer). »

**Conclusion en bref.** Le mécanisme marche, et il est mesuré : une copie jetable de la conversation (`claude --resume <session> --fork-session`) relit tout le contexte de l'agent depuis le cache (49 134 tokens lus, 333 écrits), et la session de l'agent reste intacte au bit près. **Un plugin seul ne peut pas le faire** : les faits ne donnent ni la session, ni le dossier, ni le compte, ni l'état du cache, et `proc/spawn` ne peut pas rejouer le lancement de l'agent (son compte, son serveur MCP, ses variables). Il faut toucher au plugin de harness `claude` et au cœur. La 2.3.0 étant figée, l'étude s'arrêtait là ; l'utilisateur l'a fait entrer dans la 2.3 (« Nan fais le sur la 2.3 », 2026-12-21) : **ESC-981 l'a livré**, ce que dit le §6, avec ses essais au §7.

## 1. Le problème

Un agent Claude Code qui attend (une réponse, une revue, le chef au repos) laisse expirer son cache. Claude Code écrit pour 1 h sur un abonnement (mesuré : `ephemeral_1h_input_tokens`, §2.2). Le message suivant réécrit alors tout le contexte en cache au tarif d'une écriture d'une heure (**2 ×** le prix de l'entrée), au lieu de le relire (**0,025 × à 0,1 ×** selon le modèle, §3.1).

Ce que dit la documentation d'Anthropic (skill `claude-api`, `shared/prompt-caching.md`, « Choosing the TTL ») :

- « A cache read refreshes the entry's timer at no additional cost, on either TTL » : **une lecture repousse l'expiration de toute la durée de l'entrée** (5 min ou 1 h), sans supplément.
- La durée se compte **depuis le début** de la requête qui lit ou écrit, pas depuis sa fin : une longue génération mange le délai.
- Le cache est une correspondance de préfixe, dans l'ordre `tools` → `system` → `messages` : un octet changé invalide tout ce qui suit. Le modèle, la réflexion et l'effort en font partie.
- Prix : lecture 0,1 × l'entrée (0,05 × sur Opus 5.5 et Sonnet 5.5, 0,025 × sur Fable 5.2) ; écriture 1,25 × pour 5 min, 2 × pour 1 h.
- La documentation propose elle-même ce « keep-alive » : une requête à `max_tokens: 0` juste avant l'expiration, qui ne paie qu'une lecture. Claude Code ne permet pas `max_tokens: 0` : on paie en plus quelques tokens de réponse (4 à 100 mesurés).

## 2. Les mécanismes comparés, et la mesure

### 2.1 Les pistes

| Piste | Verdict |
| --- | --- |
| **A. Une copie de la conversation** : `claude -p "." --resume <session> --fork-session --no-session-persistence`, avec les arguments, les variables et le compte de l'agent | **Retenue.** Mesurée au §2.2 : elle relit tout le contexte, n'écrit que quelques centaines de tokens, ne touche pas la session de l'agent et ne laisse aucune conversation sur le disque |
| B. Un message dans la conversation de l'agent | Écartée : il pollue la conversation (chaque réchauffement devient un tour que l'agent relit à jamais et que l'utilisateur voit), il peut faire agir l'agent (un « ok » lu comme une consigne), il allonge le contexte. Rien n'est venu la défendre |
| C. Une requête directe à l'API (`max_tokens: 0`, la méthode d'Anthropic) | Exclue : les jetons de connexion de Claude Code ne servent pas à l'API, et il faudrait reconstruire à l'octet près la requête de Claude Code (outils, consigne, en-têtes) |
| D. `claude --resume <session>` sans `--fork-session` | Écartée : elle écrit dans la session de l'agent |

### 2.2 La mesure (conversation jetable)

Six appels, tous sur **une conversation jetable que j'ai créée** dans un dossier vide du scratchpad (jamais celle d'un autre agent ni de l'utilisateur), avec Claude Haiku 5.5 pour dépenser le moins possible, et `--strict-mcp-config` sans serveur MCP. Le compte est celui de la machine (`~/.claude`). Les variables `CLAUDE*` de ma propre session étaient retirées, `CLAUDE_CODE_ARTIFACT=1` posé comme pour un agent d'Escouade. Les fichiers créés ont été effacés à la fin (§7).

| # | Essai | Lu en cache | Écrit en cache (1 h) | Sortie | Ce qu'il montre |
| --- | --- | ---: | ---: | ---: | --- |
| 1 | Conversation neuve : « Réponds seulement : prêt. » | 30 161 | 18 974 | 5 | Le contexte de départ fait ≈ 49 100 tokens ; Claude Code écrit **pour 1 h** (`ephemeral_1h_input_tokens`, rien en 5 min). Les 30 161 lus viennent d'un préfixe d'outils et de consigne déjà en cache, partagé avec d'autres sessions de même configuration |
| 2 | **Copie** (`--resume 1 --fork-session`, `--max-turns 1`), « . » | **49 134** | **333** | 102 | **Le réchauffement marche** : tout le contexte est relu, seuls la dernière réponse et le nouveau message s'écrivent. La session 1 est **intacte** (même SHA-256 avant et après), la copie a son propre fichier |
| 3 | Copie avec un `--append-system-prompt` différent | 49 139 | 332 | 4 | Une consigne ajoutée différente **ne casse pas** le cache à la reprise : Claude Code 2.1.353 enregistre la consigne système de la conversation à sa première requête et la renvoie telle quelle à chaque reprise (`--system-prompt-snapshot`, `on` par défaut, dans `claude --help`) |
| 4 | Copie avec `--no-session-persistence`, `--permission-mode bypassPermissions`, et le message « lance `echo essai > marker.txt` » | 49 139 | 357 | 88 | **`--max-turns 1` n'empêche pas un outil de tourner** : le fichier a été créé. Et `--no-session-persistence` n'écrit pas de conversation (mais laisse `~/.claude/file-history/<id>` et `session-env/<id>`, vides) |
| 5 | Le même, avec `--settings` d'un crochet `PreToolUse` qui refuse tout (`exit 2`) | 49 139 | 357 | 90 | **Le garde-fou marche** : l'outil est refusé (`permission_denials`), aucun fichier, et le cache est relu pareil (un crochet ne change ni les outils ni la consigne) |
| 6 | Copie avec un outil retiré (`--disallowedTools Bash`) | **0** | **44 137** | 4 | **La liste des outils doit être identique** : un seul outil en moins, et tout est réécrit au tarif d'une heure. C'est le cas qui coûte : un réchauffement raté coûte autant qu'une reprise à froid |

Coût de l'ensemble (`total_cost_usd` de Claude Code, au prix de l'API) : 0,0041 + 0,0047 + 0,0047 + 0,0047 + 0,0047 + 0,0129 ≈ **0,036 $**. Quota de l'abonnement : 64 % de la semaine avant comme après (`get_usage`), donc invisible au pour cent près.

### 2.3 Ce qui doit être identique, ce qui ne l'est pas

- **Doit l'être** : les outils (intégrés, ceux de chaque serveur MCP, dans le même ordre ; donc la même `--mcp-config`, les mêmes `--disallowedTools`, les mêmes variables qui en ajoutent, comme `CLAUDE_CODE_ARTIFACT`, et la même version de `claude`), le modèle, l'effort et la réflexion (la documentation le dit), le compte (`CLAUDE_CONFIG_DIR` : le cache est celui de l'organisation), et le dossier (`--resume` cherche la session sous le dossier de travail).
- **N'a pas à l'être** : la consigne système, enregistrée avec la conversation (essai 3) ; le mode d'autorisation et les crochets (essais 4 et 5).
- **Risque à tenir** : les agents d'Escouade chargent les serveurs MCP de l'utilisateur (pas de `--strict-mcp-config`), dont les connecteurs claude.ai. Si l'un d'eux change ses outils entre le lancement de l'agent et le réchauffement (un connecteur ajouté, une connexion expirée), la copie ne relit rien et réécrit tout (essai 6). D'où la règle du §4 : **un réchauffement qui lit moins de 90 % du contexte arrête les réchauffements de cet agent**.

## 3. L'économie

### 3.1 Le calcul

Soit C le contexte de l'agent, en tokens, et p le prix d'un token d'entrée du modèle. La part de C déjà gardée chaude par d'autres agents (les outils et la consigne communs, 30 161 tokens à l'essai 1) ne se paie pas : seule compte la part propre à l'agent, C′.

- **Reprise à froid** : C′ écrits pour 1 h, soit **2 · C′ · p**.
- **Un réchauffement** : C lus, soit **r · C · p** (r = 0,1, ou 0,05 sur Opus 5.5 et Sonnet 5.5, 0,025 sur Fable 5.2), plus quelques centaines de tokens écrits et une réponse de 4 à 100 tokens, négligeables.
- **Reprise chaude** : la vraie requête suivante relit au lieu d'écrire : elle coûte r · C · p au lieu de 2 · C′ · p.

Garder chaud pendant N réchauffements rapporte, si l'agent reprend : 2 · C′ − (N + 1) · r · C. Si l'agent ne reprend jamais (abandonné, archivé), tout est perdu : N · r · C.

| Modèle | Entrée p | Lecture (r) | Écriture 1 h | Un réchauffement d'un contexte de 150 000 | Une reprise à froid de 150 000 | Réchauffements qui valent une reprise à froid |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Opus 5.5 | 4 $/M | 0,20 $/M (0,05 ×) | 8 $/M | 0,03 $ | 1,20 $ | 39 |
| Sonnet 5.5 | 2 $/M | 0,10 $/M (0,05 ×) | 4 $/M | 0,015 $ | 0,60 $ | 39 |
| Fable 5.2 | 8 $/M | 0,20 $/M (0,025 ×) | 16 $/M | 0,03 $ | 2,40 $ | 79 |
| Haiku 5.5 | 0,10 $/M | 0,01 $/M (0,1 ×) | 0,20 $/M | 0,0015 $ | 0,03 $ | 19 |

(Prix du skill `claude-api`, mis en cache le 2026-11-03 ; la dernière colonne suppose C′ = C, (2 − r) / r.)

**Quand ça cesse de valoir la peine.** Avec un réchauffement toutes les 50 minutes (§4), N réchauffements couvrent N × 50 min d'attente. Sur Opus 5.5, garder chaud 4 h coûte 5 réchauffements, soit 0,25 C, contre 2 C pour une reprise à froid : il suffit que l'agent reprenne dans ces 4 h **une fois sur huit** (p > 0,25 / 1,95 ≈ 13 %). Sur 8 h (10 réchauffements), une fois sur quatre (26 %). Sur Haiku 5.5, 4 h demandent une reprise sur quatre (5 × 0,1 / 1,9 ≈ 26 %). Au-delà d'une nuit, on paie pour des agents qu'on ne reprendra peut-être pas.

**Quand la part propre est petite** (un agent neuf : à l'essai 1, une conversation vide pèse déjà ≈ 49 000 tokens sans serveur MCP, dont 30 161 relus d'un préfixe commun), C′ est petit et le réchauffement lit tout C : il peut coûter plus qu'il ne rapporte. D'où un seuil de contexte (§4).

### 3.2 Sur un abonnement

Sur un abonnement, on ne paie pas en dollars mais en quota (fenêtres de 5 h et de la semaine). Les six essais n'ont pas bougé la jauge (64 % avant et après, au pour cent près) : **ce que coûte une lecture en quota ne se mesure pas à cette finesse**. Anthropic ne publie pas comment une lecture du cache compte dans les limites d'un abonnement. Je ne l'invente pas : le garde-fou de quota du §4 est là pour ça, et la mesure reste à faire sur des journées réelles (comparer la jauge d'un jour avec et sans réchauffement).

## 4. Les réglages par défaut, et pourquoi

| Réglage | Défaut | Pourquoi |
| --- | --- | --- |
| **Allumé** | **Éteint** | Il dépense du quota sans geste de l'utilisateur : on l'allume soi-même |
| Portée | Pour tous les agents Claude Code ; un projet peut l'éteindre ou l'allumer pour lui (réglage de portée `project`) ; un agent peut être exclu depuis son menu | Le cas courant est « tout » ; un projet d'essai ou un agent jetable s'excluent |
| **Agents visés** | Harness Claude Code ; cache chaud (`CacheHeat.ttl` connu, pas `broken`) ; **au repos** (tour fini `done`, jamais lancé `idle`, ou en attente `waiting`) ; ni en cours, ni en erreur, ni archivé, ni dans la vue Claude Code ou le Code Mode ; compte pas à sa limite ; contexte **≥ 60 000 tokens** et **< 85 % de sa fenêtre** | Le reste n'a pas de cache à garder, ou le perd déjà. Au-dessous de 60 000, la part propre de l'agent est faible face aux ≈ 49 000 tokens d'outils, de consigne et de contexte de départ (essai 1, sans serveur MCP ; davantage avec), dont une bonne part est commune et gardée chaude par d'autres agents (§3.1). Au-dessus de 85 %, le message ajouté peut déclencher la compaction automatique dans la copie : une requête de résumé, chère, pour rien. `waiting` (une question ou une autorisation qui attend) est visé depuis l'essai b d'ESC-981 (§7) : la copie d'une session dont le dernier appel d'outil n'a pas de résultat relit 98,8 % et laisse la session intacte |
| **Moment** | Cache d'une heure : **50 min** après la dernière requête qui l'a servi ; cache de 5 min : **3 min 30** après | `CacheHeat::at` est l'heure où l'usage est arrivé, après la génération, alors que la durée court depuis son début (§1) : la marge absorbe une génération de plusieurs minutes, puis le lancement de la copie (1 à 2 s mesurées, plus la connexion des serveurs MCP). Les réchauffements suivants partent 50 min après le début du précédent |
| **Durée maximale** | **4 h** de repos (4 réchauffements, à 50, 100, 150 et 200 min ; le cache tient jusqu'à 260 min), puis on laisse refroidir ; réglable de 1 à 12 h | Couvre un ticket en revue, une réunion, un déjeuner. Sur Opus 5.5, rentable dès qu'un agent sur huit reprend dans la fenêtre (§3.1). Une nuit (8 à 12 h) se choisit, elle ne se subit pas |
| **Garde-fou de quota** | Plus rien dès que la semaine **ou** la fenêtre de 5 h du compte dépasse **80 %**, ni quand le pilote auto est en pause de quota | Le réchauffement est un confort : il cède la place au travail. 80 % laisse un cinquième de la semaine aux vrais tours |
| **Garde-fou d'échec** | Un réchauffement qui lit moins de **90 %** du contexte attendu arrête ceux de cet agent jusqu'à son prochain tour ; deux de suite sur un compte arrêtent ceux du compte pour la journée | Un raté coûte une reprise à froid entière (essai 6) : il ne doit jamais se répéter |
| **App fermée** | Rien | Les minuteurs vivent dans l'app. À la relance, un agent dont le cache est encore chaud (son état est gardé, `AgentMeta::heat`) reprend son calendrier ; un cache expiré ne se rattrape pas |

Le réchauffement lui-même : `--resume <session> --fork-session --no-session-persistence --max-turns 1`, le message « . », le crochet `PreToolUse` qui refuse tout (essai 5) ajouté aux réglages de l'agent (Claude Code ne lit que le dernier `--settings` : le fichier doit les réunir), toute autorisation demandée refusée, la copie tuée à son premier résultat, puis `file-history/<id>` et `session-env/<id>` de la copie effacés.

## 5. Où le mettre

### 5.1 Ce que voit un plugin aujourd'hui

| Il faut | Un plugin à part (`dev.escouade.autowarm`) | Le plugin de harness `claude` | Le cœur |
| --- | --- | --- | --- |
| L'id de session | Non : aucun fait ne le dit (`src-tauri/src/facts.rs` : `agent.created` donne le harness et le modèle, `agent.status` le statut, `turn.ended` la fin du tour, sans usage) | Oui (il traduit le flux de l'agent) | Oui |
| Le dossier de l'agent | Non : `proc/spawn` n'accepte `dir: "agent"` qu'avec la clé d'un agent prêtée au plugin (`agent/attach` d'un harness, ou un environnement de lancement) ; « l'`agent.id` d'un fait n'ouvre rien » (`crates/escouade-plugins/src/procs.rs`, `folder`) | Oui (clé d'`agent/attach`) | Oui |
| Le modèle, l'effort, le mode | Le modèle à la création seulement, ni ses changements ni l'effort | Oui (`LaunchParams`) | Oui |
| Le compte (`CLAUDE_CONFIG_DIR`) | Non : `proc/spawn` donne l'environnement réseau d'un agent, pas la variable de son compte, que le cœur pose lui-même (`accountVar`) | Non pour `engine/launch` (le cœur la pose), le dossier n'est dit qu'à la vue terminal (`TerminalParams::config_dir`) | Oui |
| Le serveur MCP d'Escouade (le fichier qui porte le jeton) et ses variables | Non | Oui, le chemin (`escouade_file`), mais c'est le cœur qui lance | Oui |
| L'usage du tour, avec sa part 1 h | Non | Oui (il le traduit en `TurnUsage`) | Oui (`CacheHeat`) |
| Le quota du compte | Non | Par `account/read`, à part | Oui |
| Lancer `claude` comme l'agent | Non (ni dossier, ni compte, ni MCP) | Seulement par `proc/spawn` : pas la clôture, ni le Job object, ni les variables du compte du lancement d'un agent | Oui : c'est déjà ce qu'il fait pour une copie d'agent (`StartAt::Fork`) |

**Un plugin à part ne peut donc rien réchauffer**, et `engine/oneShot` ne sert pas non plus : il lance « une question, sans session, sans réglages de l'utilisateur, sans serveur MCP » (`OneShotParams`).

### 5.2 Comment le thermomètre voit un réchauffement

Le thermomètre (`crates/escouade-model/src/heat.rs`, `src/lib/heat.svelte.ts`) ne connaît que les requêtes **de l'agent lui-même**, lues dans son flux. La copie est un autre process : sans changement, le thermomètre descend à 0 °C à l'échéance d'origine alors que le cache est chaud, et l'en-tête annonce un prochain message « à froid » qui ne l'est pas. Il faut que le réchauffement passe par le cœur, qui lit l'usage de la copie et, s'il a relu au moins 90 % du contexte, avance `CacheHeat::at` au début du réchauffement (la durée reste celle du cache), sans compter ce tour comme un tour de l'agent. Le détail dit « Réchauffé à 14 h 05 (2 sur 5) », et le coût du réchauffement s'ajoute au coût de l'agent (ce n'est pas une économie : la barre d'état ne le compte pas dans « Cache aujourd'hui »).

### 5.3 Le choix

| Option | Pour | Contre |
| --- | --- | --- |
| Un plugin à part | S'installe à la demande, hors de l'amorce | Impossible sans ouvrir aux plugins la session, le dossier, le compte et le lancement d'un agent : une surface neuve et forte (un plugin tiers pourrait dépenser le quota et parler dans les sessions des agents) |
| Le plugin `claude` seul | Il sait comment il lance `claude` | Il ne lance pas : le cœur le fait. Le thermomètre et le quota restent au cœur |
| **Le cœur, avec le plugin `claude` qui décrit le lancement** | Le cœur a tout : l'état de chaque agent, son cache, le quota, le lancement d'une copie, le thermomètre | Un changement de l'app, donc pas dans la 2.3.0 figée |

**Retenu : le cœur et le plugin `claude`**, derrière un réglage éteint par défaut.

## 6. Ce qui est livré (ESC-981, 2.3)

Prévu pour la 2.4, entré dans la 2.3 à la demande de l'utilisateur. Le protocole n'est pas republié : le plugin lit le champ brut.

1. **Protocole** : `LaunchParams.warm` (un booléen, absent quand faux), demandé seulement au plugin dont le manifeste déclare `caps.warm`. Le cœur lit cette déclaration brute dans le manifeste installé (`plugins::harness::declares_warm`), à chaque synchronisation : un plugin plus ancien n'est jamais lancé pour un réchauffement, `ProcessEngine::spawn` le refuse, et le calendrier dit `NotDeclared`. La déclaration va aussi à la fenêtre (`EngineDecl.warms`) : sans elle, ni réglage ni entrée de menu.
2. **Plugin `claude` 2.3.0** : `warm` lu brut dans les paramètres (il compile et passe ses tests contre le protocole publié, `--offline --locked`). Les arguments de l'agent tels quels, plus `--resume=<of> --fork-session --no-session-persistence --max-turns 1`, puis le message « . ». Il refuse un réchauffement qui ne part pas d'une copie de toute la session (`StartAt::Fork` sans `at`).
   - **Écart avec l'étude** : le crochet `PreToolUse` qui refuse tout n'est pas ajouté au fichier de réglages. Ce fichier est celui du cœur (clôture et refus), et Claude Code ne lit que le dernier `--settings`. Le plugin donne donc le crochet à l'initialisation du flux (`initialize`, `hooks.PreToolUse` sans filtre) et répond lui-même `deny` à chaque `hook_callback`. Il répond aussi `deny` à toute demande `can_use_tool`. La clôture de l'agent reste intacte, et l'essai a montre que le crochet bloque un `Bash` même en `bypassPermissions`.
3. **Cœur** :
   - `autowarm.rs` est le calendrier pur des règles du §4, avec un test sur horloge simulée pour chacune. `autowarm_run.rs` est la boucle, qui tourne toutes les 20 s tant que l'app est ouverte, et le lancement.
   - La copie est lancée comme l'agent : même compte, dossier, serveurs MCP (le jeton de son process vivant, sinon un jeton rendu après), variables, clôture et barrière.
   - Toute demande d'autorisation est refusée, et le process est tué à son premier `result` (au plus 3 min). Seuls `file-history/<id>` et `session-env/<id>` de la copie sont effacés, jamais ceux de l'agent.
   - L'usage de la copie est lu. Si elle relit au moins 90 %, `CacheHeat.at` avance au début du réchauffement et `CacheHeat.warmed` compte « n sur N ». Sinon, `warm_stopped` arrête ceux de l'agent, et deux échecs de suite sur un compte arrêtent ceux du compte pour la journée.
   - Le coût de la copie s'ajoute à celui de l'agent (ses tokens et la statistique du jour), mais pas à « Cache aujourd'hui ».
4. **Réglages** : dans Réglages › Comptes et harness › Claude Code, avec le plugin installé qui le déclare, et sur la page du plugin : « Garder le cache chaud » (éteint), « Pendant au plus » (4 h, de 1 à 12 h) et « Jusqu'à ce que le quota atteigne » (50 à 90 %, 80 % par défaut). L'interrupteur de chaque projet est dans sa page Plugins, et « Ne pas garder chaud » est dans le menu d'un agent Claude Code (`AgentMeta.no_warm`).
5. **Thermomètre et spec** : le détail de l'en-tête dit « Réchauffé à 14 h 05 (2 sur 4) » et n'annonce plus le prochain message à froid tant que le cache est chaud. La page « Température du cache » le dit, comme la page des réglages.

Reste à voir à l'usage : le coût en quota sur une journée réelle, et la réflexion d'un vrai agent Opus. L'essai c n'en a pas montré (5 tokens de sortie à la création).

## 7. Le bilan des essais

- Six appels de `claude` (Haiku 5.5), le 2026-12-21 entre 10 h 56 et 10 h 58 UTC, tous dans un dossier jetable du scratchpad, sur une conversation créée pour l'occasion : 0,036 $ au prix de l'API, rien de visible sur la jauge de l'abonnement (64 % de la semaine avant et après).
- Effacés ensuite : le dossier de projet `~/.claude/projects/<dossier jetable>/` (trois conversations), les `~/.claude/file-history/<id>` et `~/.claude/session-env/<id>` des six sessions, et le dossier jetable. `~/.claude.json` n'a reçu aucune entrée pour ce dossier (54 projets avant et après).
- Aucune conversation ni aucun fichier d'un autre agent ou de l'utilisateur touchés ; rien de publié ; aucun changement de l'app.

### 7.1 Les essais d'ESC-981 (a, b, c)

Le 2026-12-21, sur Claude Code 2.1.353, avec les arguments exacts du plugin 2.3.0, `--strict-mcp-config`, dans un dossier jetable du scratchpad et sur des conversations créées pour l'occasion. get_usage avant : 65 % de la semaine ; après : 65 % (fenêtre de 5 h non dite).

| Essai | Modèle | Lu | Écrit | Coût | Relu |
| --- | --- | --- | --- | --- | --- |
| a, création | Haiku 5.5 | 0 | 50 526 (1 h) | 0,0101 $ | — |
| a, réchauffement | Haiku 5.5 | 50 525 | 332 | 0,00063 $ | 99,3 % |
| a, crochet (`Bash` demandé, `bypassPermissions`) | Haiku 5.5 | 50 530 | 351 | 0,00062 $ | 99,3 % |
| b, réchauffement d'un agent `waiting` | Haiku 5.5 | 50 540 | 604 | 0,00077 $ | 98,8 % |
| b, vraie reprise ensuite | Haiku 5.5 | 50 819 | 38 | 0,00052 $ | 99,9 % |
| c, création | Opus 5.5, effort high | 0 | 49 790 | 0,398 $ | — |
| c, réchauffement | Opus 5.5, effort high | 49 789 | 310 | 0,0135 $ | 99,4 % |

- **a** : la session d'origine a la même empreinte SHA-256 avant et après, et la copie n'a gardé aucun fichier de conversation. Avec un `Bash` demandé (`echo essai > marker.txt`), le crochet de l'initialisation l'a refusé (`permission_denials`, un appel du crochet), aucun fichier n'a été créé, et la copie a fini en `error_max_turns`.
- **b** : l'agent avait demandé un `Bash`, et son process a été tué pendant `can_use_tool`. Sa session finit donc sur un appel d'outil sans résultat. La copie relit 98,8 % ; le modèle retente l'outil, que le crochet refuse (deux tours, `error_max_turns`). La session reste intacte, et la vraie reprise d'après relit 99,9 %. **Décision : `waiting` est visé.**
- **c** : Opus 5.5 avec l'effort d'un agent réel relit 99,4 % pour 0,0135 $, contre 0,398 $ pour réécrire le contexte. La création n'a sorti que 5 tokens : on n'a pas vu de réflexion, ce qui reste à observer sur un vrai agent.
- **Total** : ≈ 0,43 $ au prix de l'API (plus le premier tour de b, non relevé), sans effet visible sur la jauge de l'abonnement.
- **Effacés ensuite** : le dossier de projet de la conversation jetable (trois sessions), les `file-history/<id>` et `session-env/<id>` des sept sessions, le dossier jetable et ses fichiers d'identifiants. Vérifié : il n'en reste rien, et `~/.claude.json` n'en garde aucune mention.

---
title: "Projets privés"
subject: "Projets"
sources: ["docs/SPEC.md","crates/escouade-model/src/fence.rs","binaire de Claude Code 2.1.3xx (nom des dossiers de projects/)","src-tauri/src/harness_scope.rs (settle_harnesses_in)","src-tauri/src/modes.rs (run_refusal)","CI de release/2.3, run 44893172996 (macOS)","src/lib/settings.svelte.ts (#saveProject)","CI de release/2.3, run 44936350320 (Windows)","docs/security/audit-2026-11/rapport.md (SEC-02, test W-04)","src-tauri/src/harness_scope.rs","Choix de l'utilisateur, demande a-4 (2026-11-21)","Choix a-28 (option b), tranché le 2026-11-22 sur délégation de l'utilisateur","docs/WINDOWS-ISOLATION.md (§ 4.6, W6)","src-tauri/src/fence.rs (claude_settings, sandboxed)","src-tauri/src/fencerun.rs (WB-4, ESC-712)","src-tauri/src/barrierview.rs (WB-6, ESC-716)","Essai ESC-710 (2026-11-28) : sandbox-runtime 0.0.83 et claude sandbox status 2.1.332 dans une distribution WSL temporaire"]
tickets: ["ESC-139","ESC-140","ESC-142","ESC-364","ESC-371","ESC-425","ESC-556","ESC-582","ESC-619","ESC-590","ESC-623","ESC-710","ESC-716"]
decisions: [154,257,259,279,298,303,386]
compared: null
---

## Ce que c'est

Un projet peut être déclaré privé. Il est alors cloisonné dans les deux sens : les agents des autres projets ne le voient pas, et ses agents ne voient que lui. Le cloisonnement vaut dans le serveur MCP d'Escouade (voir *Serveur MCP*, « Ce qu'un agent voit et touche »), dans les fichiers que le harness d'un agent peut lire ou écrire, et dans ce qu'Escouade fait passer d'un projet à l'autre.

## Comportement

### Repère

Un cadenas suit le nom du projet, sur son onglet et parmi les projets des réglages (« Projet privé : invisible pour les agents des autres projets »).

### Ses fichiers

À chaque démarrage d'un agent (son process, ou son interface en vue terminal), Escouade calcule les chemins que son harness doit lui refuser, en lecture comme en écriture, seulement s'il existe un projet privé :

- pour un agent d'un projet qui n'est pas privé : le dossier de chaque projet privé, son dossier des worktrees et le dossier de chacun de ses agents, ses données dans le dossier d'Escouade (`attachments/<agent>`, `tickets/<ticket>`) et ses sessions de harness (`projects/<dossier>` de chaque dossier de configuration de Claude Code, ceux de ses worktrees compris ; un nom de plus de 200 caractères, que Claude Code coupe puis suit de son empreinte, est reconnu à son début) ;
- pour un agent d'un projet privé : tout cela pour chaque autre projet, plus les fichiers joints et les dossiers de sessions de Claude Code qui ne sont pas à son projet (lus sur le disque au démarrage) ;
- pour les deux : le reste du dossier d'Escouade (`state.json`, qui tient tous les projets, conversations, journaux, jetons, comptes ; seuls `attachments` et `tickets` restent, par propriétaire), et ce que les harness gardent mêlé de tous les projets (`history.jsonl`, `file-history`, `todos`… de Claude Code et son `.claude.json` ; `sessions`, `history.jsonl` et bases de Codex ; `session-state` de Copilot CLI ; `storage` d'OpenCode), de chaque compte et du dossier par défaut ;
- jamais le dossier de l'agent ni un dossier au-dessus (un projet dans le dossier d'un autre). Un chemin sous un autre de la liste (un worktree sous le dossier de son projet) n'y est pas répété.

Un agent à qui un chemin est refusé est dit **clôturé**.

Par harness (pour Cursor CLI, Mistral Vibe, Antigravity CLI et Gemini CLI : la ligne « Ce qui protège » de la table de *Harness*) :

- **Claude Code** : un fichier de réglages à l'agent (`<données>/fence/<agent>.json`, par `--settings`, qui porte aussi le refus du serveur d'Escouade puisque Claude Code ne lit que le dernier `--settings` ; en vue Claude Code, dans le fichier de ses hooks) : `permissions.deny` avec `Read(//c/…)`, `Read(//c/…/**)`, `Edit(…)` pour chaque chemin (Read, Grep, Glob, les commandes de fichiers que son Bash et son PowerShell reconnaissent, les redirections ; Edit et Write). Refusé en « Demander » comme en Bypass, dans les deux sens. Puis, selon où il tourne :
  - **Windows natif** : l'agent tourne derrière la barrière de Windows (WB-4, ESC-712, voir *Cloisonnement sous Windows natif*, « Le branchement ») : une règle de refus du système sur les autres projets, pour tout ce qu'il lance. **Barrière**. Sur le Principal, il n'est pas lancé (« Donne à l'agent un compte d'Escouade »).
  - **macOS, Linux** : `sandbox.filesystem.denyRead`/`denyWrite`, qui ne valent que si l'utilisateur a activé son bac à sable. **Garde-fou**, tenu par le système avec son bac à sable.
  - **WSL** (ESC-710) : Escouade active lui-même son bac à sable, fermé (voir *Claude Code dans WSL*, « Projet privé : le bac à sable ») : `sandbox.enabled`, `failIfUnavailable`, `allowUnsandboxedCommands: false`, `enableWeakerNestedSandbox: false`, `network.allowAllUnixSockets: false`, `filesystem.denyRead`/`denyWrite` des chemins en Linux, et `filesystem.allowWrite` du `.git` du dépôt pour un worktree. **Barrière** : toutes ses commandes sont tenues par le bac à sable, l'interop vers `cmd.exe` et `powershell.exe` comprise.
- **Codex** : deux profils de permissions déclarés à son processus (`-c`, `default_permissions`) : `escouade-fence-plan` (`:read-only`, chaque chemin `deny`) et `escouade-fence` (le premier, plus son dossier et le dossier temporaire en écriture) ; le fil et chaque tour nomment celui du mode. **Barrière** : son bac à sable refuse ces chemins à toutes ses commandes (« Access to the path … is denied » sous Windows), sauf en Bypass (`danger-full-access`), qui n'en a pas. Sous Windows natif, il tourne sans son bac à sable, que Windows refuse sous le jeton, derrière la barrière de Windows, qui tient la clôture (WB-4).
- **OpenCode** : des règles de session ajoutées après celles du mode (la dernière qui correspond l'emporte) : `read`, `edit`, `list`, `external_directory` à `deny` pour chaque chemin et ce qui est dessous, sous Windows dans les deux écritures, et `bash` à `deny` pour une commande qui le nomme. **Garde-fou** : pas de bac à sable.
- **Copilot CLI** : il demande une permission pour tout chemin hors du dossier de l'agent ; Escouade refuse d'office, sans carte, celle qui en nomme un (`path`, `fileName`, `possiblePaths`, le texte de la commande), avec la raison « Refusé par Escouade : ce chemin est celui d'un autre projet, et l'un des deux est privé. ». **Garde-fou** : rien n'est demandé en Bypass (`allow-all`), ni à Escouade en vue Copilot CLI ; une commande peut atteindre un chemin qu'elle ne nomme pas.

### Sur un compte partagé (ESC-556)

Un projet privé peut partager un compte avec d'autres projets : c'est un choix légitime, pas une faute. La clôture ci-dessus protège quand même ses sessions, compte par compte, sans rien lire des identifiants (seuls les noms des dossiers sont lus, jamais `.credentials.json`, `auth.json` ni une clé) :

- **Claude Code** : ses sessions et sa mémoire de projet sont rangées par projet (`<CLAUDE_CONFIG_DIR>/projects/<chemin encodé>`, `memory/` dedans) : refusées aux agents des autres projets, sur chaque compte. `file-history`, `todos`, `shell-snapshots`, `session-env`, `paste-cache`, `plans`, `tasks` sont rangés par session, pas par projet : refusés entiers à tout agent clôturé. Restent communs : la connexion, les réglages (`settings.json`), la mémoire globale (`CLAUDE.md`), les skills, agents et commandes du compte, et l'historique des prompts (`history.jsonl`), refusé aux outils des agents mais tenu par Claude Code lui-même.
- **Codex** : ses sessions sont rangées par date (`sessions/AAAA/MM/JJ`), pas par projet : refusées entières, avec `history.jsonl`, `memories` et ses bases. Restent communs : la connexion, `config.toml` et les instructions globales (`AGENTS.md`).
- **Copilot CLI** : `session-state` par session, refusé entier. Restent communs : la connexion et la configuration.
- **OpenCode** : un seul compte (celui de la machine) ; son `storage` est refusé entier. Restent communs : sa configuration et ses fournisseurs.
- **Cursor CLI, Mistral Vibe, Antigravity CLI, Gemini CLI** : un dossier par agent (`<données>/agent-homes/<agent>`, dans le dossier d'Escouade, refusé) : rien de ses sessions n'est dans le dossier du compte. Restent communs : la connexion ou la clé, et le quota.

Réserver un compte au projet privé sépare aussi ce qui reste commun : c'est une isolation de plus, facultative (voir *Comptes*, « Un compte réservé au projet privé »).

### Quand le réglage change

Changer « Projet privé » ne coupe aucun tour sur le moment ; le serveur MCP le prend dès l'appel suivant. Un agent dont le process a démarré sur une autre confidentialité (son projet privé ou non, et la liste des projets privés) le relance avant son tour suivant, entre deux tours seulement (ni tour en cours, ni préparation, ni tâche de fond, ni remote control ; session gardée, `--resume`). Une interface de vue terminal garde les siennes jusqu'à son prochain lancement. Un chemin créé depuis (un agent, un ticket, un fichier joint ou une session d'un autre projet) ne relance rien : il attend le prochain démarrage de l'agent.

### Un harness pas encore activé quand le projet devient privé (ESC-582)

Dans un projet privé, chaque harness est coupé d'office tant que l'utilisateur ne l'y active pas (voir *Les plugins : vue d'ensemble*, le bouton projet par projet). Un agent qui tourne déjà quand son projet devient privé, par la fenêtre, par `.escouade.yml` ou par une stratégie qui l'impose, est traité comme s'il démarrait :

- **Au repos**, son process (et son interface de vue terminal ou de remote control) s'arrête aussitôt. Sa conversation le dit : « Claude Code n’est pas activé pour ce projet privé : son plugin n’en reçoit rien tant que tu ne l’y actives pas (« Activer »). L’agent s’arrête. »
- **Au travail**, son tour n'est pas coupé : il le finit (l'utilisateur a rendu le projet privé, il n'a pas coupé le harness). Puis le process s'arrête, et la conversation dit la même raison, suivie de « L’agent s’arrête à la fin de son tour. ».
- **Un process qui tourne est jugé comme un démarrage** : avant de lui donner un message, Escouade vérifie que son harness est allumé pour son projet, comme au lancement d'un process. C'est vrai aussi pour un process lancé pendant le passage en privé (un démarrage anticipé jugé juste avant, son process vivant juste après) : refusé, il s'arrête et c'est dit.
- Ensuite, l'agent ne redémarre pas et ne reçoit rien tant que l'utilisateur n'a pas cliqué « Activer » (*Les plugins : vue d'ensemble*, un agent existant). Un harness déjà allumé pour ce projet ne s'arrête pas : seule la clôture relance son process, entre deux tours.

Seule exception : quand un projet devient privé (par la fenêtre ou par le `.escouade.yml`), ou qu'un projet privé arrive sur le poste (nouveau, rouvert avec son historique), les agents sur le harness d'un plugin tiers s'arrêtent, **dans tous les projets** (voir plus bas, « Les harness des plugins tiers »).

### Ce qu'Escouade fait passer d'un projet à l'autre

- **Copier les réglages** (assistant « Nouveau projet ») : un projet privé n'est jamais proposé comme source, et l'assistant le dit (voir *Nouveau projet*). Copier un projet non privé dans un projet privé reste possible : rien du privé n'en sort.
- **Dupliquer la conversation** : la copie est toujours dans le projet de l'original (même session, même dépôt). Aucune action ne déplace un agent, une conversation ou un ticket vers un autre projet, et un historique rouvert ne revient qu'au projet dont il est (même id).
- **Dépendances** : « Après » et `after` ne prennent que des tickets du projet du ticket. Par le serveur, un ticket d'un autre projet est introuvable comme un ticket inexistant ; `split_ticket` fait des tickets du projet de l'agent, après le sien. Déplacer un ticket avant celui d'un autre projet est refusé : « <clé> est dans un autre projet. »
- **Ce qu'Escouade écrit aux agents** (consignes et protocole d'un ticket, premier message, boucles, relances, retours de tests, conflits, préparation, messages venus du serveur, passation à un autre harness, noms d'agents, branches, messages de commit et textes rédigés) est fait du ticket, du projet et de la conversation de l'agent seuls, jamais du nom ni du contenu d'un autre projet. Les messages venus du serveur sont signés du nom de l'agent appelant, qui ne voit que ce qu'on lui laisse voir. Les textes rédigés sont demandés sans session gardée (Claude Code `--no-session-persistence`, Codex `--ephemeral`, OpenCode et Copilot CLI : session effacée une fois lue) : rien d'une demande ne reste pour la suivante.
- **Ce que l'app envoie par ailleurs** : les notifications (« projet · agent ») et le nom d'une session de remote control (« projet · agent », vu sur claude.ai) ne nomment que le projet de l'agent et vont à l'utilisateur, jamais à un agent. Comptes et fichiers partagés entre projets : voir docs/TODO-2.0.md.

## Réglages

- Réglages › Projets, groupe « Confidentialité » : « Projet privé », éteint par défaut, enregistré avec le projet. Sous le réglage, pour un projet privé, une ligne dit la limite des plugins tiers (voir plus bas), puis « Ses fichiers » dit, harness par harness, « Garde-fou » ou « Barrière », avec ce qui n'est pas garanti. Un projet rouvert avec son historique garde son propre réglage.
- Sous Windows, « Ses fichiers » dit où tourne Claude Code (ESC-710), d'après le programme déjà trouvé de chacun de ses comptes (rien n'est recherché de nouveau) :
  - un Claude Code de WSL a sa ligne « Claude Code (WSL) », **Barrière** : « Escouade active son bac à sable pour un agent clôturé : toutes ses commandes se voient refuser ces chemins, sans repli hors du bac à sable, et l’interop vers cmd.exe et powershell.exe est fermée. Pour ses commandes, il coupe aussi le réseau hors des domaines permis, les sockets Unix (Docker, ssh-agent), un serveur qu’il lance (joignable du bac à sable seul) et l’écriture hors du dossier de l’agent et du .git de son dépôt. Le serveur MCP d’Escouade reste joignable, en réseau miroir de WSL. Il faut bubblewrap et socat dans la distribution : sans eux, Claude Code ne démarre pas. » ;
  - à côté d'un Claude Code de Windows, la ligne « Claude Code » reste **Garde-fou** : « Sous Windows : refusés à ses outils de fichiers et aux commandes qu’il reconnaît (cat, sed…), pas à un script qui ouvre un fichier lui-même. Escouade n’y active pas son bac à sable. » ;
  - sans Claude Code de WSL, la ligne « Claude Code » est celle d'avant (Garde-fou).
- Sous Windows natif, la barrière du système (WB-6, ESC-716, voir *Cloisonnement sous Windows natif*, « Ce que voit l'utilisateur ») : « Ses fichiers » dit **Barrière** pour chaque harness d'Escouade seulement quand le cœur dit qu'elle tient pour ce projet (`barrier_status` : jamais déduit par la fenêtre), avec ce qui reste un garde-fou (Claude Code, OpenCode : ce qu'ils tiennent eux-mêmes pour tous les projets) ou ouvert (Codex sur un compte partagé : ses sessions, sans son bac à sable) ; Copilot CLI y est **Pas lancé**. Quand elle ne peut pas tenir, la page dit pourquoi, avec le geste, et les lignes restent celles d'avant. Sous la liste : « La barrière ne ferme ni le presse-papiers, ni le réseau, ni les fenêtres du même compte Windows », et l'entrée « Compte inconnu (S-1-9-…) » de l'onglet Sécurité.
- À l'allumage de « Projet privé » sous Windows (W8), une ligne dite une fois, sans accord à part : « Sous Windows, Escouade pose sur les dossiers des projets une règle de refus pour les agents des autres projets, et une étiquette d’intégrité basse là où ses agents écrivent. », puis l'avancée de la pose (« Pose de la règle : 1200 sur 48000 éléments », une barre) et « Règle posée. ».
- Groupe « Nouveaux projets » (sous les réglages du projet, même sans projet ouvert) : « Nouveaux projets privés », éteint par défaut.
- La rangée « Comptes » dit, comme une information, ce que ses sessions gardent sur un compte partagé et ce qui reste commun ; un compte réservé sépare tout, en plus (voir *Comptes*, « Un compte réservé au projet privé »).

## Limites

- Le cloisonnement des fichiers est un « garde-fou » ou une « barrière » selon le harness, jamais une vraie barrière pour tous : un compte système par projet n'est pas proposé, les harness, leurs comptes et les outils de l'utilisateur n'y suivraient pas. Sous Windows natif, les harness d'Escouade tournent derrière une barrière du système (voir *Cloisonnement sous Windows natif*) ; Copilot CLI, sans réseau derrière elle, y est refusé tant qu'un projet privé existe. Cette barrière se retire d'elle-même quand le projet n'est plus privé ou est retiré, et à la désinstallation, sans toucher à ce qu'Escouade n'a pas posé (WB-5).
- Entre projets qui ne sont pas privés, rien n'est cloisonné.
- Sur un compte partagé, ce que le harness tient lui-même pour tous les projets (l'historique des prompts que Claude Code rappelle, sa mémoire globale, ses réglages) reste commun : la clôture ne vaut que pour les outils des agents.
- Un projet privé sur le poste prive tous les projets des harness des plugins tiers (voir plus bas) : c'est le prix de la clôture, tant que le contrat des plugins ne permet pas à un tiers de la prouver.

## Sous clôture, sur OpenCode (ESC-364)

- « Toujours » n'est pas offert : OpenCode garde le motif après les `deny` de la clôture, et il l'emporterait sur eux. Une carte ne vaut que pour une fois.
- Les règles `edit` sont écrites depuis le `worktree` d'OpenCode, comme il juge une écriture : c'est ce qui tient une clôture dans le dossier de l'agent, que `external_directory` n'arrête pas. Si le `worktree` ne se lit pas, la session n'ouvre pas.
- `git commit` et `git add` lisent un fichier par eux-mêmes : `-F`, `--file`, `-t`, `--template`, `--pathspec-from-file` sont refusés dans tous les modes, « Sans permissions » compris, et un chemin de la clôture écrit depuis le dossier de l'agent (`../prive`) est refusé à une commande comme le chemin absolu.
- Pour une commande, la clôture reste une garde sur son texte : celle qui atteint un chemin sans le nommer passe.

## Sous clôture, sur Antigravity CLI (ESC-371)

- En « Tout accepter », l'agent n'a ni `command(*)` ni aucune autre règle large : chaque appel qu'`agy` refuse revient au plugin, qui refuse sans carte ce qui nomme un chemin de la clôture et accepte le reste, comme Mistral Vibe.
- Un chemin de la clôture est reconnu à son texte et à son chemin résolu (`..`, chemin relatif joint au dossier de l'agent) ; un nom court ou une jonction ne l'est pas, le `deny` d'`agy` restant la seule garde là.
- « Toujours » n'est pas offert : ce qu'il couvrirait ne serait plus jugé.
- Pour une commande, la clôture reste une garde sur son texte : celle qui atteint un chemin sans le nommer passe.

## Ce que l'interface en dit (SEC-08, ESC-425)

- **Sous Windows natif, où la barrière s'applique** (revu par WB-6, ESC-716), la description de « Projet privé » ajoute : « Sous Windows, les agents des harness d’Escouade tournent derrière une barrière du système : Windows refuse à toutes leurs commandes les dossiers des autres projets. Seul ce qui reste un garde-fou (les fichiers qu’un harness tient lui-même pour tous les projets) est une consigne qu’une commande peut contourner. Pour séparer deux clients, un compte Windows par client reste une séparation de plus : le presse-papiers, le réseau et les fenêtres restent communs à un même compte. » Où elle ne s'applique pas (un build de debug sans elle), le texte d'avant : « Sous Windows, la clôture d’un agent est une consigne donnée à son harness, pas un cloisonnement du système : une commande peut la contourner. Pour séparer deux clients, un compte Windows par client. » La doc du site (Réglages › Projets, « Sous Windows : la barrière ») dit la barrière, ce qu'elle ferme et laisse, l'entrée S-1-9 de l'onglet Sécurité, le retrait, et que le point 1 de SEC-02 est fermé pour les harness d'Escouade sous Windows natif.
- **Les refus de la barrière dans la conversation** (WB-6) : un lancement refusé (W3) est une notice de la barrière, le texte du cœur montré comme du texte, avec « Ouvrir « Projet privé » » ; un outil que Windows refuse sous la barrière (« Access is denied », `EPERM`…) est dit une fois par tour : « Windows a refusé cet accès : c’est la barrière de « Projet privé ». Sous Windows, cet agent n’écrit que dans son dossier (…), son dossier temporaire (…) et le dossier de son compte (…), et ne lit pas les dossiers des autres projets. »

## Les harness des plugins tiers (SEC-02, ESC-590 ; SEC-02b, ESC-623)

Un harness d'un plugin tiers (dont l'id ne commence pas par `dev.escouade.` : le plugin qui le sert, ou celui qui le décrit pour le client ACP) **n'est lancé dans aucun projet tant qu'un projet privé existe sur le poste**, qu'il y soit activé ou non, que le projet de l'agent soit privé ou non. Le cœur ne pouvait vérifier sa clôture qu'en cherchant chaque chemin comme un mot de son lancement : un chemin posé dans une variable que personne ne lit, ou dans un argument qui l'autorise, suffisait (test W-04 de l'audit de la 2.2.0). Or cette clôture est aussi ce qui tient les dossiers d'un projet privé hors de portée d'un agent d'un autre projet : un agent tiers d'un projet public, détourné, aurait pu lire le projet privé. Le contrat des plugins ne permet pas aujourd'hui de prouver la clôture autrement : c'est donc un refus, partout.

Un projet privé « existe » quand il est ouvert dans Escouade (un projet retiré n'en est plus un ; un projet rouvert avec son historique l'est de nouveau s'il était privé).

- **Le refus se dit, avec sa raison et le geste possible** : « Un projet privé existe sur ce poste : un harness d’un plugin tiers ne peut pas garantir sa clôture, <harness> n’est lancé dans aucun projet. Prends un harness d’Escouade, ou retire « Projet privé » de tes projets. » (en anglais : « A private project exists on this machine: a harness from a third-party plugin can’t guarantee its fence, so <harness> isn’t launched in any project. Pick one of Escouade’s harnesses, or turn “Private project” off for your projects. »). C'est la réponse d'un nouvel agent, d'un message, d'une reprise, d'un démarrage anticipé, de la vue terminal, d'un ticket (bloqué par le Kanban avec cette raison, refusé par `start_ticket` du serveur MCP), des commandes de l'API distante, et de « Activer », qui n'allume rien. Le cœur le refuse aussi au lancement même du harness, avant que son programme tourne.
- **La fenêtre** : le menu « Harness » de chaque projet ne le propose plus (celui d'un ticket ou du projet qui l'a déjà le garde, avec « (plugin tiers : un projet privé existe) ») ; la conversation d'un de ses agents le dit dans une bande, sans bouton ; sous « Projet privé », les réglages du projet disent : « Un harness d’un plugin tiers ne peut pas garantir la clôture d’un projet privé : tant qu’il en existe un sur ce poste, il n’est lancé dans aucun projet, et un agent qui en a un s’arrête. » La fenêtre relit ce jugement quand un projet devient privé ou ne l'est plus, quand un projet arrive et quand un projet est retiré.
- **Un agent déjà là** : quand un projet devient privé, ou qu'un projet privé arrive, chaque agent sur un harness tiers, **de tous les projets**, dont le process ou l'interface tourne s'arrête aussitôt s'il est au repos ; au travail, il finit son tour, puis s'arrête. Sa conversation le dit : la raison, puis « L’agent s’arrête. » ou « L’agent s’arrête à la fin de son tour. ». Sa session est gardée ; rien ne le relance tant qu'un projet privé existe.
- **Plus aucun projet privé** (le dernier redevenu public, ou retiré) : les harness tiers retrouvent leur place, dans chaque projet selon son bouton. Rien ne repart tout seul : un message, un ticket ou « Reprendre » les relance.
- **Les harness d'Escouade** (`dev.escouade.*`, signés) gardent leur clôture comme avant : allumés pour le projet privé par l'utilisateur (« Activer »), ils y tournent, chaque chemin refusé dit à leur harness ; dans les autres projets, rien ne change pour eux. La migration unique qui allume, pour un projet privé, les harness que ses agents utilisaient déjà (ESC-404) n'allume que ceux d'Escouade.

## Quand le projet devient privé par la fenêtre (ESC-619)

Ce qui suit complète *Un harness pas encore activé quand le projet devient privé*.

- Dès que Réglages › Confidentialité a enregistré « Projet privé » (allumé ou éteint), la fenêtre relit quels harness y attendent « Activer » : la conversation d'un agent arrêté au passage en privé montre aussitôt la carte « Claude Code n’est pas activé pour ce projet privé : cet agent ne démarre pas et ne reçoit rien. » avec « Activer », sans attendre un autre geste. Le projet redevenu non privé, la carte part. Par `.escouade.yml` ou une stratégie, la fenêtre reçoit le projet changé et relit de même.
- « Activer », puis l'accord, allume le harness pour le projet ; le message suivant relance l'agent (session gardée), avec un nouveau jeton du serveur MCP. L'ancien jeton, oublié avec le process arrêté, est refusé (401, une erreur JSON-RPC : voir *Serveur MCP*).

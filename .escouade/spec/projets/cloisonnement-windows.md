---
title: "Cloisonnement sous Windows natif (construit ; restent les essais)"
subject: "projets"
sources: ["docs/WINDOWS-ISOLATION.md","docs/windows-isolation/maquette.ps1 (lancée le 2026-11-26)","tools/fence-run-trial (lanceur d'essai de WB-1, essais du 2026-11-28)","crates/escouade-winfence et src-tauri/src/bin/escouade-fence-run.rs (WB-2, ESC-708)","crates/escouade-model/src/barrier.rs et barrier/win.rs (WB-3, ESC-709)","src-tauri/src/fencerun.rs (WB-4, ESC-712)","src-tauri/src/barrierview.rs (WB-6, ESC-716)","barrier/win.rs (retire, reinherit, repair) et src-tauri/windows/installer-hooks.nsh (WB-5, ESC-713)","src-tauri/src/fencerun_bench_tests.rs et barrier/win.rs (hold_links, take_rule_again) : le banc d'attaque (WB-7, ESC-718), lancé le 2026-12-06","Essai ESC-708 (2026-12-03) : SChannel sous un jeton restreint","docs/security/audit-2026-11/rapport.md (SEC-02)","src-tauri/src/fence.rs","Choix de l'utilisateur, demande a-4 (2026-11-21)","Choix de l'utilisateur, demande a-44 (2026-11-27), option a","Choix de l'utilisateur, demande a-98 (2026-12-06), option a : le propriétaire Administrateurs (ESC-82)","OpenAI, Building the Codex Windows sandbox","Microsoft Learn : Windows Sandbox, wsb, AppContainer, CreateRestrictedToken","Essai ESC-710 (2026-11-28) : sandbox-runtime 0.0.83 et claude sandbox status 2.1.332 dans une distribution WSL temporaire"]
tickets: ["ESC-82","ESC-591","ESC-705","ESC-708","ESC-709","ESC-710","ESC-712","ESC-713","ESC-716","ESC-718"]
decisions: [349,350,351,352,353,354,386,405]
compared: null
---

> **Construit.** L'utilisateur a pris les recommandations de l'étude `docs/WINDOWS-ISOLATION.md` (ESC-591) le 2026-11-27 (demande a-44, option a : la voie B, et W2 à W8 comme recommandés), et la porte WB-1 a rendu un go le 2026-11-29. Sont construits : le lanceur (WB-2, ESC-708), la pose (WB-3, ESC-709), le branchement (WB-4, ESC-712), le retrait (WB-5, ESC-713, « Le retrait »), l'interface (WB-6, ESC-716, « Ce que voit l'utilisateur ») et WSL (W6, WB-8, ESC-710 : voir *Claude Code dans WSL*, « Projet privé : le bac à sable »). Les essais de bout en bout (WB-7, ESC-718) sont faits aussi, voir « Les essais de la barrière ». Hors de Windows natif, le comportement reste celui de *Projets privés*.

## Ce que c'est

Sous Windows natif, la clôture d'un projet privé est une liste de règles de refus donnée au harness (« Garde-fou » pour Claude Code, OpenCode, Copilot CLI ; « Barrière » pour Codex, par son propre bac à sable) : une commande qui construit son chemin autrement lit le dossier (audit de la 2.2.0, SEC-02, point 1). Le cloisonnement choisi fait de la clôture une barrière du système pour tout l'arbre des agents des harness d'Escouade.

## Les voies comparées

| Voie | Ce qu'elle ferme | Ce qu'elle casse | Droits | Éditions | Coût |
| --- | --- | --- | --- | --- | --- |
| A, AppContainer | fichiers (liste d'accès), registre, réseau, processus | la boucle locale (serveur MCP, hooks, proxy local), chaque outil du profil à accorder | aucun, sauf l'exemption de la boucle locale (administrateur) | toutes | ≈ 14 tickets, ≈ 35 h d'agent |
| **B, jeton restreint à faible intégrité** (choisie) | les fichiers des autres projets (liste de refus), l'écriture hors des dossiers étiquetés « bas », les processus et les fenêtres de l'utilisateur | les écritures hors du dossier de l'agent (caches, mise à jour du harness) | aucun | toutes | ≈ 8 tickets, ≈ 18 h d'agent |
| C, un compte par ensemble | fichiers, registre, processus ; pas le presse-papiers | chaque harness à connecter sous chaque compte, `safe.directory` de git, la lecture des sessions | administrateur à chaque compte | toutes | ≈ 11 tickets, ≈ 28 h d'agent |
| D, Windows Sandbox | tout ce qui n'est pas partagé | tout : une VM sans nos outils, sans la boucle locale de l'hôte, une instance | administrateur, redémarrage | Pro, Entreprise, Éducation | ≥ 40 h, écartée |
| E, WSL (construit, W6) | les commandes du bac à sable de Claude Code, qu'Escouade active pour un agent clôturé, l'interop comprise | un dépôt sous `/mnt/c` lent ; MCP en réseau miroir ; le réseau, les sockets Unix et l'écriture hors du dossier de l'agent pour ses commandes | administrateur pour installer WSL ; bubblewrap et socat dans la distribution | toutes | fait (ESC-710) |

La maquette de l'étude (`docs/windows-isolation/maquette.ps1`, jetable, défaite à chaque lancement) a montré qu'un jeton restreint qui garde le SID de l'utilisateur ouvre un processus ordinaire de l'utilisateur en écriture : il s'en échapperait. En faible intégrité, il ne l'ouvre plus, refuse le dossier privé en lecture et en écriture, et garde git, node, Claude Code et la boucle locale.

## La voie choisie, B

- **Un lanceur** (`escouade-fence-run.exe`, signé) se met devant la commande d'un agent clôturé, comme `wsl.exe` devant un Claude Code de WSL : il lance le harness et **tout son arbre** (W2) sous un jeton restreint, en faible intégrité, avec ses poignées et sa console héritées. Le Job d'Escouade tient l'arbre comme aujourd'hui.
- **Un DACL par défaut au jeton** (SYSTEM, `LOCAL` et le SID de l'ensemble) : les processus d'un agent ne s'ouvrent pas à un agent d'un autre ensemble (avec celui de l'utilisateur, ils s'ouvraient : WB-1).
- **Un SID par ensemble** (`S-1-9-…`, dérivé de l'id du projet, porté par aucun compte) ; une ACE de refus héritée pour ce SID sur chaque dossier que l'agent ne doit pas toucher : les autres projets, leurs worktrees et dossiers d'agents, leurs fichiers joints, tickets et sessions rangées par projet, `state.json`, les conversations et les journaux d'Escouade.
- **Ce que le harness tient lui-même** pour tous les projets (`.claude.json`, `history.jsonl`, sessions de Codex) reste un garde-fou, par les règles d'aujourd'hui.
- **L'agent écrit** (W4) dans son dossier, ses worktrees, un dossier temporaire à lui (`TEMP`, `TMP`) et le dossier du compte de son harness, étiquetés « bas », et dans des caches à lui par variables (`npm_config_cache`, `DISABLE_AUTOUPDATER` pour Claude Code) ; le reste lui est refusé, et sa conversation le dit.
- **Git Bash** (et tout MSYS2 : le `sh` des hooks de git, le `ssh` de Git for Windows) tourne depuis **une copie de Git for Windows par ensemble**, mise devant dans `PATH` : celle de l'installation partage avec les Git Bash de l'utilisateur un espace d'objets du noyau qu'un agent « bas » ne peut pas ouvrir, et qu'il ne doit pas partager (WB-1).
- **Quand la barrière ne peut pas tenir** (W3 : volume sans ACL, ACE refusée), l'agent n'est pas lancé ; le refus dit le dossier, la raison et le geste possible (déplacer le projet sur un volume NTFS, retirer « Projet privé »).
- **Les terminaux que l'utilisateur ouvre lui-même** restent hors de la barrière (W7).
- **Les harness des plugins tiers** restent refusés tant qu'un projet privé existe (W5), réexaminés après les essais de la barrière.
- **WSL** (W6, construit par ESC-710) : pour un agent clôturé dont le Claude Code tourne dans WSL, Escouade active son bac à sable, fermé (sans repli hors de lui, sans démarrage sans lui, son filtre des sockets Unix tenu). L'essai l'a montré : ce filtre ferme l'interop (`cmd.exe`, `powershell.exe`), qui lit le fichier refusé dès qu'il est levé. La conversation et « Ses fichiers » (« Claude Code (WSL) », Barrière) disent ce qu'il coupe. Détail : *Claude Code dans WSL*, « Projet privé : le bac à sable ».
- **Réglages › Confidentialité**, « Ses fichiers » : « Barrière » pour les harness d'Escouade sous Windows, et une ligne, dite une fois à l'allumage de « Projet privé » sans accord à part (W8) : « Sous Windows, Escouade pose sur les dossiers des projets une règle de refus pour les agents des autres projets, et une étiquette d'intégrité basse là où ses agents écrivent. »
- **Retrait** : quand le projet n'est plus privé, quand il est retiré, et à la désinstallation.

## Ce que pose WB-3 (construit)

WB-3 (ESC-709) dérive et pose la barrière d'un agent ; WB-4 la branche aux lancements. Détail : `docs/WINDOWS-ISOLATION.md` § 5.6.

- **Les SID** : `S-1-9-1163084612-1-…` par projet privé, dérivé de son id (stable), et `S-1-9-1163084612-0` pour les projets publics.
- **La liste** : la clôture, moins ce que le harness tient pour tous les projets, moins ce que l'agent tient ; dans le dossier d'Escouade, ses fichiers (`state.json`…) et chacun de ses dossiers (conversations, journaux, registre), sauf les fichiers joints, les tickets et les dossiers temporaires des agents, rangés par propriétaire, et les dossiers des comptes.
- **L'ACE de refus** refuse tout au SID de l'ensemble, héritée, **avec `OWNER RIGHTS`** : sans elle, le propriétaire (l'utilisateur, dont le SID est dans le jeton de l'agent) garde le droit de changer l'ACL, et un agent sur un dossier « bas » retirait le refus.
- **Jamais fermé à l'utilisateur** : la règle est vérifiée avant d'être posée (le SID refusé n'est pas le sien ; son accès reste entier sur le descripteur à venir), puis l'agent doit être refusé, sous le jeton que dérive le lanceur de WB-2 (sa crate donne les SID, les jetons et la configuration ; WB-3 n'en a pas d'autres).
- **L'étiquette « bas »** sur le dossier de l'agent, son dossier temporaire et le dossier de son compte ; jamais sur les dossiers de l'utilisateur, ses caches, ceux du système, ni **ceux de ses propres harness** (`~/.claude`…) : un agent clôturé y prend un compte d'Escouade.
- **W3** : un partage réseau, un volume sans ACL, un dossier d'un autre propriétaire ou une ACE refusée : rien n'est posé, et le refus dit le chemin, la raison et le geste. Un dossier du groupe Administrateurs est accepté dans les conditions de « Un projet créé en administrateur » (ESC-82).
- **Idempotente**, avec l'avancée sur un gros dossier ; **un registre** (`<données>/barrier/posed.json`, refusé aux agents) dit ce qui est posé, pour le retrait (WB-5). Ce dossier, refusé à tous et jamais « bas », est celui où WB-4 écrit la configuration du lanceur.

## Un projet créé en administrateur (construit, ESC-82)

Un dossier créé depuis une fenêtre « en administrateur » a pour propriétaire le groupe Administrateurs (`S-1-5-32-544`), pas le compte de l'utilisateur. Choisi par l'utilisateur le 2026-12-06 (demande a-98, option a). Détail : `docs/WINDOWS-ISOLATION.md` § 5.10.

- **Accepté** quand ce groupe est **actif** dans le jeton d'Escouade (elle tourne en administrateur, ou UAC ne filtre pas son jeton) **et** que le jeton filtré du même utilisateur (une Escouade relancée sans élévation, le désinstalleur) garde `WRITE_DAC` et `WRITE_OWNER` sur le dossier : le retrait reste possible. Pour un agent, rien ne change : la liste restrictive de son jeton ne porte jamais ce groupe, et l'ACE `OWNER RIGHTS` vaut pour tout propriétaire. « Ses fichiers » dit « Barrière » dans les mêmes conditions.
- **Sinon, refusé avec un texte juste** : « son propriétaire est le groupe Administrateurs (il a été créé depuis une fenêtre en administrateur), pas ton compte, et Escouade ne tourne pas en administrateur » (ou « …et Escouade, relancée sans être administrateur, ne pourrait pas en retirer la règle »), et le geste : « « Prendre la propriété » (sous « Ses fichiers » du projet) te le rend, ou retire « Projet privé ». » Un dossier d'un autre compte garde « il appartient à un autre compte ».
- **« Prendre la propriété »**, sous le refus dans « Ses fichiers », pour le dossier refusé de ce groupe seulement : une fenêtre demande l'accord (« Escouade fera de ton compte le propriétaire de <dossier>, à la place du groupe Administrateurs. Seul le propriétaire change… ») ; rien n'est fait sans lui. Accepté, Escouade fait de l'utilisateur le propriétaire du haut du dossier (le DACL et ce qui est dessous restent), oublie ce refus et redemande l'état de la barrière : « <dossier> est à ton compte : la barrière y tiendra au prochain lancement d'un agent. » Un autre chemin est refusé ; si Windows refuse (pas de `WRITE_OWNER`), le message renvoie à Propriétés › Sécurité › Avancé, en administrateur.

## Le branchement (construit, WB-4)

Sous Windows natif, quand un projet privé existe, chaque lancement d'un agent clôturé d'un harness d'Escouade passe par `escouade-fence-run.exe`, après la pose de sa barrière. Détail : `docs/WINDOWS-ISOLATION.md` § 5.7.

- **Ce qui y passe** : le process de l'agent et tout ce qu'il lance (ses commandes, ses tâches de fond, ses outils), sa vue terminal et ce que son harness demande avant elle, l'interface attachée d'OpenCode, les textes rédigés à son sujet, ses commandes de lancement et les étapes de sa recette (dans WSL, elles sont refusées sous la barrière), et le git que l'app lance d'elle-même dans son dossier (voir « Le git de l'app »).
- **Ses variables (W4)** : `TEMP`, `TMP` et `npm_config_cache` dans son dossier temporaire « bas » ; `DISABLE_AUTOUPDATER=1` pour Claude Code ; un TLS hors de SChannel (`SSL_CERT_FILE`, `CODEX_CA_CERTIFICATE`, `NODE_EXTRA_CA_CERTS` sur un fichier de racines qui reprend celles de Windows, `http.sslBackend=openssl` pour git) ; la copie de Git de son ensemble devant dans `PATH`, donnée à Claude Code (`CLAUDE_CODE_GIT_BASH_PATH`) et à OpenCode (`SHELL`) ; `PWD` jamais transmis. Aucun secret en argument : le lanceur ne reçoit que le chemin de sa configuration.
- **Codex** tourne sans son propre bac à sable (`danger-full-access`), que Windows refuse sous le jeton (`CreateRestrictedToken failed: 87`) : la barrière tient la clôture, ses approbations restent celles de son mode.
- **Les refus (W3)** arrêtent le lancement et se disent dans la conversation de l'agent : la barrière qui ne peut pas tenir (le Principal, un volume sans ACL…), le lanceur absent. **Copilot CLI** reste refusé sous la barrière, faute de réseau (SChannel), et le dit. **Les harness tiers** restent refusés (W5).
- **Ce qui n'y passe pas** : les terminaux de l'utilisateur (W7), la connexion à un compte, ce qu'Escouade demande à un harness hors de tout agent (sa version, ses modèles, son quota), le banc d'un harness. Un test énumère chaque lancement du code et son verdict.

## Le retrait (construit, WB-5)

Escouade retire ce que sa barrière a posé, **d'après son registre et seulement ce qu'il tient**. Détail : `docs/WINDOWS-ISOLATION.md` § 5.8.

- **Quand** : un projet n'est plus privé, un projet est retiré, plus aucun projet privé n'existe ; et au démarrage d'Escouade, pour ce qui a changé pendant qu'elle était fermée et pour un retrait interrompu. Ce qui reste est l'union des barrières des agents d'aujourd'hui ; le reste part.
- **Seulement ce qu'il a posé** : une règle de refus ou de lecture pour un de ses SID d'ensemble, avec les drapeaux de sa pose ; l'ACE `OWNER RIGHTS` qu'il a ajoutée, avec la dernière de ses règles sur le chemin ; l'étiquette « bas » qu'il a mise, remise comme elle était. Une ACE ou une étiquette d'un autre (même un SID `S-1-9-…`) reste. Le retrait ne ferme jamais un dossier à l'utilisateur.
- **Un dossier disparu ou déplacé** est passé et sa ligne ôtée ; **un retrait interrompu** reprend au démarrage suivant.
- **La désinstallation** retire tout ce que le registre tient (`escouade --remove-barrier`, lancé par le désinstalleur sous l'utilisateur, l'app fermée), que les données restent ou non ; jamais une mise à jour.
- **L'héritage reposé** : au démarrage d'un agent clôturé, ce qui est directement dans un dossier refusé et n'a pas la règle (déplacé là depuis le même volume) la reprend. « Réparer la barrière », sous « Ses fichiers » d'un projet privé (Windows), le fait sur tous les dossiers refusés en entier, avec son avancée.
- **Limite** : un fichier qu'un agent a créé dans un dossier « bas » garde l'étiquette basse que Windows lui a donnée.

## Ce que voit l'utilisateur (construit, WB-6)

La fenêtre ne déduit rien : le cœur dit si la barrière tient. Détail : `docs/WINDOWS-ISOLATION.md` § 5.9.

- **« Ses fichiers »** (Réglages › Projets › Confidentialité) : **Barrière** pour chaque harness d'Escouade sous Windows natif quand le cœur dit qu'elle tient pour le projet (`barrier_status` : le lanceur est là, le dossier du projet passe W3, aucune pose refusée pour ses agents), avec ce qui reste un garde-fou ou ouvert ; Copilot CLI **Pas lancé** ; inchangé pour macOS, Linux et WSL. Le refus, avec son geste, quand elle ne peut pas tenir. Sous la liste, ce qu'elle ne ferme pas (presse-papiers, réseau, fenêtres) et l'entrée « Compte inconnu (S-1-9-…) » de l'onglet Sécurité.
- **W8** : à l'allumage de « Projet privé », la ligne dite une fois, sans accord à part, et la pose faite aussitôt pour chaque ensemble qui a des agents (ses refus seuls ; le reste au lancement de chaque agent), son avancée dite.
- **SEC-08** revu : « une commande peut la contourner » ne vaut plus que pour ce qui reste un garde-fou ; un compte Windows par client reste une séparation de plus.
- **Les refus** : un lancement refusé (W3) se dit dans la conversation comme la barrière, avec « Ouvrir « Projet privé » » ; un outil que Windows refuse (W4) est dit une fois par tour, avec les dossiers où l'agent écrit.
- **La doc du site** (Réglages › Projets, « Sous Windows : la barrière », fr et en) : ce qu'elle ferme et laisse, l'entrée S-1-9, le retrait (voir « Le retrait »), et une note de suivi : le point 1 de SEC-02 est fermé pour les harness d'Escouade sous Windows natif (l'audit n'est pas réécrit).

## Le git de l'app (construit, ESC-932)

Un dépôt dit à git des programmes à lancer : un filtre, un hook, un pilote de diff ou de fusion, la commande `ssh`, un sous-module. Le dépôt d'un agent clôturé est écrit par lui : ce que git y lance est à lui, et ne tourne pas avec les droits de l'utilisateur. La règle passe par le lanceur de git du modèle (`escouade_model::git::command`), que l'app garde (`gitfence`) quand la barrière est allumée et qu'un projet privé existe.

- **Sous la barrière de l'agent** : chaque git que l'app lance dans le dossier d'un agent clôturé, ou dans le dépôt de ce dossier (son `.git`, le dossier commun d'un worktree) : l'état de ses fichiers et ses diffs (la fenêtre), l'ajout et le commit de son travail, ses branches et son historique. Il passe par `escouade-fence-run.exe`, avec la configuration de ses commandes de lancement (`launch_fence`). Le plus profond des dossiers d'agent qui contiennent le dossier l'emporte. Les dossiers se comparent par leurs noms et par leur chemin réel (noms courts 8.3 et jonctions suivis, ESC-974) : git écrit ceux d'un worktree par leur chemin réel.
- **Hors de la barrière, la configuration vidée de ce qui s'exécute** : le push, le fetch, le pull, `ls-remote` et `clone`, qui ont besoin des accès de l'utilisateur (sa clé, son gestionnaire d'identifiants). Y sont remis à zéro par `-c` : `core.hooksPath` (un dossier vide d'Escouade), `core.fsmonitor`, `core.sshCommand` et `core.askPass` (ceux de l'utilisateur, lus dans ses configurations système et globale seulement), `credential.helper` (vidé, puis ceux de l'utilisateur), `push.gpgSign`, `protocol.ext.allow=never`, `core.alternateRefsCommand`, la descente dans les sous-modules (`submodule.recurse`, `fetch.recurseSubmodules`, `push.recurseSubmodules`), `gc.auto` et `maintenance.auto` ; `GIT_PROXY_COMMAND` vidé quand l'utilisateur n'en a pas. Le programme lancé de l'autre côté est toujours celui de git (`git-upload-pack` pour un fetch, un pull, un `ls-remote` ou un clone, `git-receive-pack` pour un push), jamais celui que nomme la configuration du dépôt : pour un distant de ce poste, git le lance lui-même ici ; pour un distant ssh, le compte de l'utilisateur le lance là-bas. Il est donné en option de la commande. Un dépôt qui nomme lui-même ce programme pour l'un de ses distants (ou dont la configuration ne se lit pas) n'est pas joint du tout hors de la barrière : la valeur du dépôt passe avant toute valeur de la ligne de commande, et les fetch qu'un fetch de plusieurs distants lance lui-même ne reçoivent pas l'option. L'app le refuse et dit pourquoi. Un push vers un dépôt de ce poste lance son `receive-pack` avec les mêmes remises à zéro. C'est assez : ces clés sont ce par quoi git lance un programme pendant un échange avec un serveur, et ce qui reste du dépôt de l'agent (ses remotes, ses refs) n'exécute rien.
- **Ce que l'agent ne peut pas écrire, même sous un dossier « bas »** : dans le `.git` de son dossier, `config`, `hooks`, `info`, `packed-refs`, `modules`, `objects/info` et le `config.worktree` de chaque worktree ; dans un worktree, le `config.worktree` de son dossier de worktree et le `objects/info` du dépôt commun (`objects/info/alternates` ferait lire à un push les objets d'un autre dépôt). Une ACE de refus à l'ensemble sur chacun (écrire, effacer, changer l'ACL) et un refus d'effacer ce qu'il contient sur son dossier parent, avec `OWNER RIGHTS`, notés au registre pour le retrait. Une étiquette « moyenne » seule ne suffirait pas : un processus « bas » efface et remplace un fichier sous un dossier « bas ».
- **Ce qu'un agent clôturé écrit dans son dépôt**, comme sous WSL : ses objets, ses refs et ses journaux de refs ; dans un worktree, son dossier `.git/worktrees/<son nom>` (jamais celui d'un autre) et, dans le dépôt commun, `objects`, `refs` et `logs`, étiquetés « bas ». Son commit passe, par lui comme par l'app. Le dossier de l'agent peut être atteint par un nom court (un `TEMP` en `C:\Users\RUNNER~1`, un compte au nom long) ou par une jonction : le `gitdir` que git écrit, par le chemin réel, est reconnu pour le sien (ESC-974). Un `.git` que l'agent remplace par un lien vers celui d'un autre worktree n'est pas suivi.
- **Hors de la barrière, sans rien lancer** : les lectures de configuration et les `ls-files` d'Escouade (`blocking_output`, `escouade-acp`), qui n'exécutent rien.
- **Hors de la barrière, avec les hooks de l'utilisateur** : la fusion à la validation, dans le dossier du projet ou dans un worktree de fusion à part, et `worktree add`, comme la fusion de toute contribution relue.
- **Ce qui ne change pas** : un agent non clôturé, un projet sans projet privé, macOS et Linux ; un agent dans WSL suit ses commandes de lancement.
- **Limites** : un projet dans un sous-dossier d'un dépôt plus grand n'étiquette pas le `.git` au-dessus de lui (le commit de l'app sous la barrière y échoue) ; un git hors de la barrière qui réécrit un fichier gardé (par un fichier verrou) lui fait perdre son refus jusqu'à la prochaine pose, au démarrage d'un agent.

## Les essais de la barrière (construit, WB-7)

Un banc d'attaque, dans les tests Rust de l'app sous Windows et dans chaque CI Windows : le cœur lance un faux harness comme un agent clôturé, dans un projet public à côté d'un projet privé, puis dans l'autre sens. Détail et résultats : `docs/WINDOWS-ISOLATION.md` § 3, « Les essais de la barrière ».

- **Refusé par Windows** : lire ou écrire l'autre projet par `type`, PowerShell, node et Python, par un chemin construit (relatif, variable, court 8.3, `\\?\`), par une jonction ou un lien dur faits avant ; faire soi-même une jonction ou un lien dur vers lui ; un petit-enfant détaché ; écrire hors de ses dossiers et dans le dossier d'Escouade ; lire `state.json` ; ouvrir Escouade pour écrire dans sa mémoire ; écrire, effacer ou remplacer la configuration, les hooks, `config.worktree` et `objects/info` de son dépôt ; faire lire le projet privé à ce que le git de l'app lance dans son dossier.
- **Marche** : un commit dans son worktree, par lui et par l'app ; la validation de son ticket (commit, push vers un dépôt nu de ce poste, fusion) ; la boucle locale vers le serveur MCP d'Escouade, son dossier, son `TEMP`.
- **Un fichier lié en dur entre deux dossiers refusés** porte chacun de ses refus d'ensemble en ACE explicite, posée avant toute propagation (la pose, le démarrage d'un agent, « Réparer la barrière ») et notée au registre pour le retrait. Avant, la règle d'un ensemble, propagée sur l'autre dossier, effaçait celle du premier : l'agent public lisait le secret du projet privé (trouvé par le banc). Le prix : un fichier partagé ainsi (un magasin de pnpm) est refusé des deux côtés.
- **Un objet déplacé dans un dossier refusé** qui ne tient pas la règle (un refus à lui, ou hérité sans accord à lui devant) la reprend au démarrage d'un agent (le haut, et ce qui est sous un dossier repris) et à « Réparer la barrière » (tout) : l'héritage de son dossier, ou sa propre règle, notée au registre, s'il porte des accords à lui ou coupe vraiment l'héritage. Né sous un DACL sans auto-héritage (le `TEMP` des runners de GitHub, la racine d'un disque), ses anciennes ACE passent pour des accords à lui, devant le refus hérité : c'était lisible (trouvé par la CI de la bêta 10).
- **SEC-02, point 1** (une commande qui construit son chemin lit le projet privé) ne tient plus sous Windows natif pour les harness d'Escouade, quand un projet privé existe. L'audit publié n'est pas réécrit.

## La porte

WB-1 (ESC-705) fait tourner de vraies sessions de Claude Code, Codex, OpenCode et Copilot CLI sous ce jeton, sur le poste de l'utilisateur (≈ 45 min d'essais de sa part). Si elles n'y tiennent pas, rien de plus n'est construit sous Windows natif : restent W6 (WSL, fait) et le conseil d'un compte par ensemble dans la doc du site.


Les essais de l'agent sont faits (le 2026-11-28, `tools/fence-run-trial`, jamais branché à l'app). Sous le jeton, ConPTY, PowerShell, git, node et npm, cargo, la boucle locale et le presse-papiers marchent. Le dossier privé, les écritures hors des dossiers « bas » et l'ouverture des processus de l'utilisateur ou d'un autre ensemble sont refusés. Deux choses cassent et se réparent : Git Bash, par une copie de Git, et `npm install`, par son propre cache. Le tableau est dans `docs/WINDOWS-ISOLATION.md` § 3. Les vraies sessions sont à l'utilisateur (demande a-64) : le go ou le non en dépend.

Le verdict est **go** (le 2026-11-29), après l’essai réel lancé par le chef sur les comptes de l’utilisateur. Sous le jeton, Claude Code et OpenCode font leurs gestes, et Windows leur refuse le dossier privé et les écritures hors du projet. Ce que l’essai ajoute à WB-2 à WB-4 :

- **Le TLS de Windows (SChannel) ne marche pas sous le jeton.** Il faut des racines dans un fichier et OpenSSL pour git ; Codex se répare ainsi. Copilot CLI reste sans réseau sous la barrière tant qu’il n’a pas de relais hors du jeton. La cause est trouvée (WB-2, « Le lanceur ») : LSA refuse SChannel à tout jeton restreint.
- **Chaque harness reçoit le Git Bash de la copie** autrement que par `PATH` : OpenCode suit `SHELL`. `PWD` ne passe pas.
- **Le bac à sable de Codex** reste à essayer avec un modèle que le compte accepte.

## Le lanceur (construit, WB-2)

`escouade-fence-run.exe` est livré et signé avec l'app, à côté d'`escouade-hook.exe`, et mis de côté pendant une mise à jour s'il tourne. Sa crate est `crates/escouade-winfence` ; ailleurs que sous Windows, il refuse. Chaque agent clôturé passe par lui (WB-4, « Le branchement »).

- **Son appel** : `escouade-fence-run --config <fichier> -- <programme> [arguments…]`. Ni SID ni chemin en argument : le fichier de configuration, dans le dossier de données d'Escouade, donne le SID de l'ensemble et la liste restrictive.
- **La liste n'est pas crue.** Elle doit être exactement l'utilisateur et sa session (ceux du lanceur), Tout le monde, Utilisateurs authentifiés, Utilisateurs, Interactif, RESTRICTED et le SID de l'ensemble `S-1-9-…`. Un SID de plus ou de moins, ou une autre session, est un refus. La session change à chaque ouverture de session Windows : Escouade écrit le fichier à chaque lancement.
- **Le fichier hors d'atteinte des agents.** Le lanceur essaie, sous le jeton de la barrière, de l'écrire, de le supprimer, de le renommer ou d'en changer les droits, ainsi que son dossier et chaque dossier au-dessus. Si Windows le permet, c'est un refus : un agent choisirait l'ensemble de son prochain lancement.
- **Le jeton** : restreint par cette liste, en faible intégrité, avec le DACL par défaut de WB-1 (SYSTEM, `LOCAL`, le SID de l'ensemble, et `OWNER RIGHTS` réduit à la lecture du descripteur, jamais l'utilisateur). Il est relu avant le lancement.
- **Le lancement** : ses trois poignées standard et sa console héritées, la pseudo-console d'une vue terminal comprise ; l'environnement et le dossier du lanceur. Tout l'arbre est dans un Job qui meurt avec le lanceur, et le code de sortie est relayé.
- **Jamais de lancement sans la barrière.** Chaque étape qui échoue s'arrête avant le lancement, avec un code de sortie à elle (`0xE5CF0001` à `0xE5CF000C`) et une ligne « escouade-fence-run : la barrière n'a pas pu être posée (étape) : raison ». Un lanceur déjà sous une barrière refuse d'en poser une autre.
- **Un `.cmd` ou un `.bat`** passe par `cmd /d /v:off /s /c`, chaque argument entre guillemets ; un argument avec `"`, `%` ou un saut de ligne est refusé.

**SChannel, le TLS de Windows, ne marche pas sous le jeton, et ne se répare pas dans le jeton.** LSA refuse ses identifiants à tout jeton restreint (`SEC_E_NO_CREDENTIALS`), quels que soient les SID de la liste, et même à un jeton « write-restricted ». La faible intégrité seule le laisse passer, mais sans liste restrictive il n'y a plus de barrière. WB-4 donne donc aux harness un TLS hors de SChannel (OpenSSL et des racines dans un fichier), ou un relais hors du jeton pour Copilot CLI.

## Limites de la voie B

- Ce n'est pas une liste d'accès : un fichier de l'utilisateur hors des projets reste lisible par un agent, comme aujourd'hui.
- Le réseau n'est pas fermé.
- Le presse-papiers n'est pas fermé : un agent lit ce que l'utilisateur a copié, et y écrit (vérifié par WB-1).
- Un volume sans ACL (FAT32, exFAT, un partage réseau) ne porte pas la barrière (d'où W3).
- Un fichier déplacé dans un dossier depuis le même volume garde son ACL jusqu'à ce qu'Escouade repose l'héritage (au démarrage d'un agent pour le haut du dossier, à « Réparer la barrière » plus bas ; testé par le banc).
- `ssh-agent` et le gestionnaire d'identifiants de git restent à essayer, dans l'essai réel de WB-1.

## Vu en passant (ESC-710)

Claude Code 2.1.332 porte un bac à sable de Windows natif à lui (`claude sandbox install` : un compte `srt-sandbox` et des filtres réseau, une élévation). Escouade ne l'active pas : il n'est ni étudié ni essayé ici, et la voie B reste celle choisie. À regarder avant WB-1.

## Codex sous la barrière (PR #71)

Sous la barrière, Codex tourne sans son propre bac à sable et demanderait presque chaque commande. Les commandes de la liste du projet passent sans carte : lectures de git, tests, build et lint des outils courants (`Project::codex_commands`), réglées dans le projet sous « Commandes de Codex sans demander », une par ligne. La commande que Codex exécute est relue mot à mot, et elle doit être celle qu'il montre. Un opérateur du shell (`;`, `|`, `>`, `$(…)`) ou une option de git qui écrit ou lance un programme (`--output`, `--ext-diff`, `--textconv`) passe toujours par une carte. Sur une autre commande, « Toujours autoriser » ajoute son début à la liste du projet (`npm run deploy`, ou la commande entière quand son premier mot dirait tout, comme `node x.js`). La protection reste la barrière, pas la liste : un test exécute le code que l'agent écrit.

La barrière refuse aussi les comptes réservés à d'autres projets et le dossier de harness de chacun de leurs agents. Le « Dossier des worktrees » d'un projet ne peut pas être dans celui d'un autre projet, ni par les réglages ni par `.escouade.yml` (`worktrees.dir`) : il lèverait le cloisonnement d'un projet privé.

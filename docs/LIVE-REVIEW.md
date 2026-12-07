# La relecture en direct : l'éditeur suit l'agent (étude et design, ESC-14)

Étude du 2026-12-03, sur `release/2.3` (294099138). Suggestion de Metalzoid (communauté Discord), reprise par l'utilisateur le 2026-12-02 :

> « avoir l'éditeur à droite, avec chaque fichier modifié qui s'ouvre automatiquement directement sur les lignes en diff, et chaque nouveau fichier ouvre un nouvel onglet dans l'éditeur, et on peut voir en direct et relire en direct les modifications, et même approuver / refuser une modification directement dans l'éditeur et ça remonte à l'agent »

et : « une bonne feature pour éviter de faire un produit trop vibe codeur ».

Les livrables : ce document, la maquette `design/live-review-2-3/` (deux directions, trois écrans, en sombre et en clair, à 1440 × 900 et 1024 × 728 : 24 captures dans `captures/`, refaites par `node design/live-review-2-3/render.mjs`), la page de spec *Relecture en direct* (`.escouade/spec/editeur/relecture-en-direct.md`, à trancher), sept décisions proposées et une demande dans « À toi ». Le découpage en tickets (§ 8) est écrit ici ; les tickets ESC-53 à ESC-59 sont créés depuis le choix de l'utilisateur (direction A, 2026-12-03). Aucun code du produit ne change.

**Comment lire les sources.** **[vérifié]** : lu dans le code de `release/2.3` le 2026-12-03 (chemin donné). **[lu]** : vient de la documentation d'un harness, pas d'un essai. **[à vérifier]** : une hypothèse qu'un essai réel doit confirmer avant d'être promise (§ 9).

## En bref

- **Suivre** : un interrupteur « Relire en direct » dans l'en-tête de l'agent (l'œil) ouvre l'éditeur dans un volet à droite de sa conversation. Chaque fichier que l'agent écrit, ou demande à écrire, s'y ouvre en diff **par rapport au début du tour**, sur ses lignes changées ; un nouveau fichier ouvre un nouvel onglet. Le suivi se met en pause dès que tu prends la main (défiler, cliquer dans le texte, taper, changer d'onglet) et reprend d'un geste (« Reprendre », `Ctrl+Alt+R`). Un agent suivi à la fois, dans sa source (son worktree ou le projet).
- **Avant écriture** (mode Demander) : la demande d'éditer est **la même** dans la carte de la conversation et dans l'éditeur ; on y répond d'un côté ou de l'autre. Dans l'éditeur, chaque bloc peut être **écarté** : Claude Code reçoit l'édition sans ce bloc (`updatedInput`) et une note qui dit pourquoi ; Codex, OpenCode et Copilot CLI, qui ne savent répondre que oui ou non à toute la demande, reçoivent un refus avec un message qui dit quoi garder.
- **Après écriture** (Édits auto, Auto, Bypass…) : « Refuser… » sur un bloc **le défait sur le disque tout de suite**, et la raison part à l'agent comme un message, sans arrêter son tour (lu à sa prochaine étape pour Claude Code, à l'instant pour Codex et Copilot, à la fin du tour pour OpenCode et Cursor). Les blocs voisins ne bougent pas.
- **À la fin du tour** : la liste des fichiers du tour, relus ou non, « Tout garder » ; la conversation dit « 4 sur 6 relus » sous le travail de l'agent (le bloc d'ESC-12) ; la validation d'un ticket « À tester » le rappelle, sans bloquer par défaut.
- **Limites** : les gros fichiers et les fichiers générés ne s'ouvrent pas seuls ; un binaire se refuse en entier ; un bloc changé depuis ta décision redevient « à relire » ; en mode serveur tout passe par le cœur du serveur ; sur le téléphone, la liste et les réponses aux demandes, pas de refus par bloc.
- **Direction choisie par l'utilisateur le 2026-12-03 (a-76) : A « Dans le texte »** (les décisions posées sur chaque bloc, dans l'éditeur de VS Code, la liste du tour en vue de sa barre latérale), plutôt que B « Le banc » (une file des changements à gauche de l'éditeur) : A reste l'éditeur, tient à 1024 px, et ne refait pas la liste du travail que la conversation montre déjà.
- **Coût** : sept tickets, environ 31 h d'agent, 14 à 16 h de bout en bout avec les tickets en parallèle (§ 8). Ce qui t'attend : le choix de la direction et des quatorze points du § 7, puis les essais réels par harness (§ 9), sur tes comptes.

## 1. L'existant

| Pièce | Où | Ce qu'elle donne à la relecture |
| --- | --- | --- |
| La vue VS Code de l'éditeur | `src/components/editor/VscodeView.svelte`, `src/lib/vscode/workbench.ts` | Le plan de travail de VS Code (monaco-vscode-api) : onglets, éditeur de diff, aperçus. Une seule vue par page ; chaque source montrée (le projet, le worktree d'un agent) est un dossier de l'espace de travail **[vérifié]**. |
| Les changements par rapport à la base | `src/lib/vscode/changes.ts`, `scm.ts`, `shown.svelte.ts` (ESC-476) | Les marques du quick diff, les lettres de l'arbre, « Comparer » (base ↔ fichier), le compte des lignes dans la barre de la vue. La base est servie sous `escouade-base:`, en lecture seule ; la page ne lance jamais git **[vérifié]**. |
| L'écran partagé | `src/lib/panes.ts`, `src/components/panes/` ; spec *Écran partagé* | Jusqu'à quatre volets ; l'éditeur en est un (`{ kind: 'editor' }`) ; un volet actif suit la saisie et les raccourcis **[vérifié]**. |
| Les diffs dans la conversation | `src/components/conv/PatchView.svelte` | Les hunks d'un outil (`result.patch`), aussi sur la carte d'une autorisation d'éditer (`PermissionItem.patch`) **[vérifié]**. |
| Les autorisations | `src/components/conv/PermissionCard.svelte` ; `answer_permission` de chaque plugin | Une carte par demande, « Autoriser », « Toujours », « Refuser » avec une raison ; répondue aussi par le serveur MCP **[vérifié]**. |
| Un message pendant un tour | `MidTurn` (`src-tauri/src/engine/registry.rs`), `src/lib/outbox.svelte.ts` | Claude Code : mis en file, lu à l'étape suivante du tour ; Codex et Copilot CLI : lu à l'instant (`turn/steer`, `mode: immediate`) ; OpenCode et Cursor : gardé jusqu'à la fin du tour. La fenêtre garde un message le temps du « Délai avant l'envoi pendant un tour » (5 s par défaut), modifiable et annulable **[vérifié]**. |

Ce que chaque harness dit d'une écriture et ce qu'il accepte en réponse **[vérifié]**, dans le code de son plugin :

| Harness | La demande d'écrire | Ce qu'elle porte | Les réponses possibles | Une raison au refus |
| --- | --- | --- | --- | --- |
| Claude Code | `can_use_tool` (Edit, MultiEdit, Write, NotebookEdit) — `plugins/claude/src/translate.rs` | L'entrée de l'outil : chemin, `old_string`/`new_string`, `edits`, ou le contenu entier | `allow` avec l'entrée, que l'hôte peut **modifier** (`updatedInput`), « toujours » par des règles ; `deny` avec un message — `plugins/claude/src/client.rs` | Oui, dans le refus (`message`) ; rien avec un accord |
| Codex | `item/fileChange/requestApproval` — `plugins/codex/src/translate.rs` | Un patch, **parfois sur plusieurs fichiers** (la carte dit « et N autre(s) fichier(s) ») | `accept`, `acceptForSession`, `decline`, pour tout le patch | Non : Escouade l'envoie à l'agent par `turn/steer` — `plugins/codex/src/client.rs` |
| OpenCode | permission `edit` / `write` — `plugins/opencode/src/translate.rs` | Le chemin et le diff (`filediff`) | `once`, `always`, `reject` | Oui, avec `reject` (`message`) — `plugins/opencode/src/session.rs` |
| Copilot CLI | `permission.requested` de sorte `write` — `plugins/copilot/src/translate.rs` | `fileName` et `diff` | `approve-once`, pour la session, `reject` | Oui, `feedback` avec `reject` — `plugins/copilot/src/client.rs` |
| Cursor et les harness ACP | `session/request_permission` | Le contenu de l'appel (un diff ACP : chemin, ancien et nouveau texte) **[lu]** | `allow_once`, `allow_always`, `reject_once` | Non : un message après, gardé jusqu'à la fin du tour |

Aucun harness ne sait accepter **une partie** d'une demande, sauf Claude Code, par l'entrée modifiée.

## 2. Suivre l'agent

### 2.1 Où, et comment on l'allume (LR1)

**Recommandé : un interrupteur par agent, « Relire en direct »**, l'œil de l'en-tête de sa conversation (et du menu de sa carte). Allumé, il ouvre l'éditeur dans un volet **à droite** de la conversation (40 / 60), ou le réutilise s'il est déjà dans un volet ; éteint, l'éditeur reste où il est. L'état est retenu par agent ; la carte de l'agent dans la barre latérale porte un petit œil tant qu'il est suivi. À l'écran, rien ne s'ouvre jamais sans ce geste.

Écartées : suivre dès que l'éditeur est ouvert (l'éditeur de quelqu'un qui code lui-même lui serait repris) ; un mode du projet pour tous ses agents (voir LR5).

Sous 1100 px de fenêtre (une conversation de 320 px au moins, la règle des volets), l'éditeur garde ~400 px : le diff y est en ligne, la liste du tour se replie (captures `-1024`).

### 2.2 Ce qui s'ouvre, et comment (LR2)

- **Chaque fichier que l'agent écrit** s'ouvre à la fin de son appel d'outil (le résultat de l'outil le dit, pour chaque harness : c'est ce que la conversation montre déjà en « Modifié … +6 −2 ») ; **chaque fichier qu'il demande à écrire** s'ouvre dès sa demande, sur le contenu proposé (§ 3.1).
- **Le diff est celui du tour** : le fichier tel qu'il était **au début du tour** de l'agent, contre le fichier maintenant. Pas la base de la branche (« main ») : elle cumule les tours d'avant, déjà relus ; « Comparer à main » reste dans la barre. Pas le seul dernier appel : trois éditions successives du même fichier se relisent en un diff.
- **Comment le cœur garde « le début du tour »** : la première fois qu'un tour touche un fichier, le cœur en garde le contenu d'avant (l'écriture est vue avant d'être faite chez Claude Code, par la demande ou par le hook `PreToolUse`, et chez Codex par l'item `fileChange` qui précède l'application **[vérifié]**, essais 2 et 3 du § 9) ; sinon, il le reconstitue en défaisant le patch que l'outil rapporte sur le contenu après. Gardé dans `~/.escouade/` par agent, effacé à la fin de la relecture du tour, jamais dans le worktree. Si rien ne se reconstitue (un patch qui ne s'applique pas à l'envers), le fichier s'ouvre contre sa base de branche, et la barre le dit.
- **En ligne par défaut**, côte à côte au choix (le segment de la barre, retenu par projet) : le volet fait 400 à 700 px.
- **Sur ses lignes changées** : le premier bloc du dernier appel est amené au tiers haut de l'éditeur ; les lignes qui viennent d'être écrites s'éclairent un instant (rien avec `prefers-reduced-motion`).
- Les marques du quick diff (par rapport à la base de la branche, ESC-476) restent dans la gouttière quand le diff est fermé.

### 2.3 Les onglets (LR3)

- **Un onglet par fichier du tour**, dans l'ordre où l'agent les a touchés ; **un nouveau fichier ouvre un nouvel onglet** marqué « A » (la lettre de l'arbre) et un point « pas encore vu ».
- Un fichier déjà ouvert ne fait pas un second onglet : son onglet passe devant.
- **Huit onglets ouverts par le suivi au plus** : au-delà, le plus ancien **relu** et non modifié par toi se ferme (un onglet que tu as ouvert toi-même, épinglé, ou avec des modifications non enregistrées n'est jamais fermé par le suivi). Rien ne se perd : la liste du tour (§ 4) a tous les fichiers.
- Écarté : un seul onglet d'aperçu que chaque fichier remplace (on perd la vue d'ensemble du tour, et l'aperçu de VS Code se ferme dès qu'on y tape).

### 2.4 La pause quand tu prends la main (LR4)

- **Prendre la main** : défiler dans l'éditeur (molette, barre, clavier), cliquer ou sélectionner dans le texte, taper, changer d'onglet, ouvrir un fichier (arbre, `Ctrl+P`, un lien de la conversation), ouvrir la recherche ou la palette, commencer une réponse dans l'éditeur (« Refuser… »). **Pas** une prise de main : survoler, déplacer la souris, cliquer dans la conversation, faire défiler la conversation.
- **En pause**, l'éditeur ne bouge plus : les fichiers que l'agent touche ensuite s'ajoutent à la liste du tour et en onglets **sans être affichés** ; la puce de la barre dit « En pause » et le nombre de changements depuis.
- **Reprendre** : le bouton de la puce, ou `Ctrl+Alt+R` quand l'éditeur ou la conversation de l'agent est le volet actif. Le suivi reprend au **dernier** changement (pas au premier manqué : la liste les a tous).
- **Pas de reprise automatique** : un éditeur qui repart pendant qu'on lit, c'est ce qu'on veut éviter. Écartée : la reprise après 10 s sans geste.
- La pause est rendue à la fin du tour (le tour suivant reprend suivi).

### 2.5 Un agent ou plusieurs (LR5)

**Un seul agent suivi par éditeur** : celui dont l'œil est allumé, et s'il y en a plusieurs, celui dont la conversation est dans le volet actif (ou le dernier choisi). La vue VS Code est unique dans la page ; deux agents qui écrivent en même temps dans un même éditeur le feraient sauter d'un fichier à l'autre. Les autres agents suivis gardent leur liste du tour : passer à leur conversation fait suivre leur travail, ouvert à leur dernier changement. Écarté : tous les agents du projet mêlés dans un éditeur.

### 2.6 Le worktree ou le projet (LR6)

L'éditeur suit l'agent **dans sa source** : le dossier de son worktree (ajouté à l'espace de travail de la vue s'il n'y était pas, comme le fait le choix de la source aujourd'hui), ou le dossier du projet pour un agent sans worktree. Dans ce dernier cas, plusieurs agents peuvent écrire au même endroit : ce qui est attribué à l'agent vient de **ses appels d'outils**, jamais du seul observateur de fichiers ; un changement d'un autre (un autre agent, toi, un formateur) dans un fichier de son tour est dit « modifié hors de son tour » dans la liste, sans bloc à refuser.

## 3. Accepter ou refuser un changement

### 3.1 Avant écriture : la demande d'éditer, dans l'éditeur (LR7)

Quand l'agent demande l'autorisation d'éditer (le mode « Demander » de Claude Code et de Copilot CLI ; pour Codex et OpenCode, qui écrivent leur dossier sans demander en mode Demander, ce qu'ils demandent encore : une écriture hors de leur dossier, et pour OpenCode un chemin gardé ; essais du § 9), et que son éditeur le suit :

- Le fichier s'ouvre sur **le contenu proposé**, en diff contre le fichier actuel, avec « Proposé · rien n'est écrit » dans le fil d'Ariane, et en haut du texte la demande : « export-sepa veut modifier ce fichier », « Refuser… », « Accepter » (`Ctrl+Entrée`). Ambre : l'agent attend.
- **La même demande** que la carte de la conversation, qui dit « Ouverte dans l'éditeur, à côté » : répondue d'un côté, elle l'est de l'autre (un seul `request`).
- **Par bloc** : chaque bloc a « Inclus » / « Écarter ». Un bloc écarté est barré ; le bouton devient « Accepter 2 blocs » et le sous-titre dit « le bloc écarté lui sera dit ».
- **Refuser…** ouvre la raison (facultative), comme sur la carte.

Ce que chaque harness reçoit :

| Harness | Tout accepter | Écarter des blocs | Refuser, avec une raison |
| --- | --- | --- | --- |
| Claude Code | `allow`, l'entrée telle quelle | `allow` avec l'entrée **modifiée** : `Write` → le contenu sans les blocs écartés ; `Edit` → `new_string` recalculé ; `MultiEdit` → les `edits` écartés retirés ou recalculés. Puis **une note mise en file** : « J'ai accepté ta modification de `pain008.ts` sans le bloc l. 22-25 (le mandat) : <raison>. » **[vérifié]** (essai 1 du § 9) : Claude Code applique l'entrée modifiée sans relire le fichier, et la note arrive dans le même tour | `deny` + `message` : le modèle lit la raison dans le résultat de l'outil et continue son tour |
| Codex | `accept` | **`decline`** + `turn/steer` : « Refait ce patch sans le bloc l. 22-25 de `pain008.ts` (<raison>), garde le reste. » Un patch sur plusieurs fichiers se relit en entier : la demande dit « 1 demande, 3 fichiers », et ses onglets s'ouvrent ensemble | `decline` + `turn/steer` avec la raison (ce que fait la carte aujourd'hui) |
| OpenCode | `once` | `reject` + `message` qui dit quoi garder (l'agent refait l'édition) | `reject` + `message` |
| Copilot CLI | `approve-once` | `reject` + `feedback` qui dit quoi garder | `reject` + `feedback` |
| Cursor, ACP | `allow_once` | `reject_once`, puis un message à la fin du tour | `reject_once`, puis la raison à la fin du tour |

**Recommandé : par bloc partout**, avec la vérité dite à l'écran : pour Claude Code « Accepter 2 blocs » écrit ces deux blocs ; pour les autres, le bouton dit « Lui demander de refaire sans ce bloc » et la demande est refusée. Écarté : par fichier seulement (simple, mais « relire en direct » sans pouvoir garder la bonne moitié d'un changement ramène au tout ou rien de la carte).

**La vue « Claude Code » (l'interface du moteur dans un terminal)** : ses demandes s'y répondent dans le terminal, pas par le protocole : pas d'avant écriture dans l'éditeur, seulement l'après (§ 3.2), par les hooks d'Escouade. C'est dit sur l'œil.

### 3.2 Après écriture : garder ou refuser un bloc écrit (LR8)

Quand les écritures sont acceptées d'office (Édits auto, Auto, Bypass ; le sandbox d'écriture de Codex ; les modes équivalents des autres) :

- Chaque bloc du diff du tour porte « Garder » et « Refuser… ». « Garder » le marque relu (rien ne change sur le disque).
- **« Refuser… » ouvre la raison sous le bloc** ; l'envoyer (`Ctrl+Entrée`, « Refuser et le lui dire ») :
  1. **défait le bloc sur le disque tout de suite**, par le cœur, si le fichier n'a pas changé depuis ce que montre l'éditeur (empreinte) ; sinon rien n'est touché et le bloc redevient « à relire » : « Le bloc a changé depuis : relis-le » ;
  2. met la note dans **l'outbox de l'agent** (la même que les messages tapés pendant un tour) : modifiable et annulable pendant le « Délai avant l'envoi pendant un tour » ; les refus d'un même fichier dans ce délai partent en une note.
- Sans raison, la note dit seulement ce qui a été défait. Refuser sans le dire à l'agent n'existe pas : il bâtirait sur un fichier qu'il croit autre.
- **« Annuler »** (une notification de 10 s, et `Ctrl+Z` dans l'éditeur tant que la note n'est pas partie) remet le bloc et retire la note.

Écartées : **défaire à l'envoi d'une relecture groupée** (comme une revue de PR) — l'agent bâtirait pendant ce temps sur le bloc refusé ; **ne rien défaire, seulement le dire** — l'agent pourrait l'oublier, et le disque mentirait à l'éditeur.

### 3.3 Comment l'agent le reçoit, sans casser son tour (LR9)

- Jamais d'interruption : la note est un message, envoyé selon ce que son harness sait faire d'un message pendant un tour (`MidTurn`) : **Claude Code** la lit à sa prochaine étape (en file) ; **Codex** et **Copilot CLI** tout de suite (`turn/steer`, `immediate`) ; **OpenCode** et **Cursor** à la fin du tour (elle ouvre le suivant). Un agent au repos la reçoit comme un message, qui ouvre un tour.
- Le texte, dans la langue des textes pour l'agent, nommé comme venant de l'utilisateur :
  > Relecture de <toi> : j'ai défait ton changement de `src/sepa/pain008.ts`, l. 22-25 (`const mandate = …` → `if (!iban(…))`). Raison : « La date de signature est en ISO (AAAA-MM-JJ) dans pain.008, garde isoDate. » Le fichier sur le disque n'a plus ce bloc ; relis-le avant d'y revenir, et n'y remets pas ce bloc sans me le demander.
- Dans la conversation, la note n'est pas une bulle de message : une ligne « Tu as refusé un bloc de `pain008.ts` : « … » · reçu par export-sepa à 14:06 », rangée dans le travail du tour (le bloc d'ESC-12).
- **Ce que l'agent risque** : son édition suivante du même passage échoue (« File has been modified since read » chez Claude Code, un patch qui ne s'applique pas chez Codex et Copilot CLI, « Could not find oldString » chez OpenCode) ; il relit le fichier, ce que la note lui demande. **[vérifié]** sur les quatre harness (essai 5 du § 9) : sans la note, il remettrait le bloc.

### 3.4 Les blocs voisins (LR10)

- **Un bloc** est un hunk du diff du tour (début du tour → maintenant), tel que VS Code le dessine. Refuser un bloc ne touche que ses lignes : les autres restent écrits, et gardent leur état (relu ou non).
- Un bloc **changé après ta décision** (l'agent y revient) redevient « à relire ». Un bloc gardé que l'agent ne touche plus reste gardé.
- Deux blocs que trois lignes inchangées séparent restent deux blocs ; un refus qui les fusionnerait (le bloc défait recolle les deux autres) les laisse séparés à l'écran.
- **« Refuser le fichier… »** (menu de l'onglet et de la liste) : le fichier revient à son contenu du début du tour ; **un nouveau fichier est supprimé**, son contenu gardé pour « Annuler » le temps de la session. La note le dit.

## 4. La relecture à la fin du tour (LR11, LR12)

- **La liste du tour** : chaque fichier touché par l'agent pendant son tour, avec +N −M, et son état : **à relire** (un cercle), **relu** (tous ses blocs gardés), **refusé en partie** (au moins un bloc défait), **généré** (§ 5, relu d'office), **modifié hors de son tour**. Elle vit dans l'éditeur (direction A : une vue « Relecture du tour » de la barre latérale de VS Code ; B : la file à gauche) et dans la conversation, sous le travail de l'agent : « Relecture du tour · 4 sur 6 relus · Relire dans l'éditeur ».
- **Relu** : retenu par agent et par fichier, avec l'empreinte du contenu ; un fichier que l'agent retouche plus tard redevient à relire.
- **« Tout garder »** : marque relus tous les fichiers du tour (rien ne change sur le disque) ; quand des demandes d'écriture attendent encore, il les accepte (le bouton le dit : « Tout accepter (2 demandes) »). Pas de raccourci sans focus dans la liste : un « Tout garder » au clavier par erreur relirait tout.
- **‹ ›** passent au fichier à relire suivant (`Alt+↓`, `Alt+↑` dans l'éditeur).
- **Le lien avec « À tester »** : la fenêtre de validation d'un ticket dit « 4 fichiers sur 6 relus », chaque fichier non relu cliquable (il s'ouvre dans la relecture). Un réglage du projet, **« Relire avant de valider »**, éteint par défaut, ajoute une confirmation (« 2 fichiers ne sont pas relus. Valider quand même ? ») ; il ne bloque jamais. Le pilote auto et le serveur MCP n'en tiennent pas compte (un agent qui valide ne relit pas pour toi) ; l'Overseer le lit dans `get_ticket`.
- **Le lien avec ESC-12** (le travail de l'agent regroupé dans la conversation) : le bloc replié du travail porte « 6 fichiers · 2 à relire » ; un clic sur un fichier de son bloc l'ouvre ici, dans la relecture (et allume le suivi s'il ne l'est pas). Accordé avec l'agent d'ESC-12 le 2026-12-03 (sa demande a-74, maquette `design/conv-work-2-3` sur `ticket/esc-12`) : le modèle de son bloc porte une liste de fichiers (chemin, +/−, nouveau) et un **champ d'état libre** que la relecture remplit, quelle que soit sa direction. **L'utilisateur a choisi sa direction A** (a-74, le 2026-12-03) : un bloc « Travail » par passage de travail, au-dessus de la réponse ; replié, l'en-tête dit « N étapes · K fichiers +a −d · C commandes » et une puce par fichier ouvre son diff dans l'éditeur. La relecture y met « · 2 à relire » dans l'en-tête, l'état de chaque fichier sur sa puce, et la ligne d'un refus dans le fil du bloc, à sa place. Le modèle est `src/lib/workgroups.ts` (ESC-12) : chaque bloc expose `files: { path, add, del, created }[]`, auquel LR-5 ajoute l'état de relecture.

Écartés : bloquer la validation tant que tout n'est pas relu (le travail en équipe et le pilote auto s'arrêteraient sur un oubli) ; ne rien dire à la validation.

## 5. Les limites (LR13)

- **Gros fichiers** : au-delà de **1 Mo ou de 20 000 lignes**, le suivi n'ouvre pas le fichier ; la liste le montre avec « Trop gros pour le suivre en direct · Comparer ». Un bloc de plus de 400 lignes est replié (« 612 lignes ajoutées · Déplier »). Refuser par bloc y reste possible, le diff se calcule dans le cœur, pas dans la page.
- **Fichiers générés** : les verrous (`package-lock.json`, `Cargo.lock`, `pnpm-lock.yaml`…), ce que le `.gitattributes` marque `linguist-generated` ou `-diff`, et un dossier de sortie connu (`dist/`, `build/`, `target/`) : listés, jamais ouverts par le suivi, relus d'office ; refusables seulement en entier.
- **Binaires** : jamais en diff. Une image (les aperçus de l'éditeur, ESC-473) s'ouvre avant / après côte à côte ; les autres se listent avec leur taille. Refusables en entier seulement (la version du début du tour revient).
- **Un agent qui modifie le fichier que tu relis** : le diff se refait sur place, ta position gardée (ancrée sur le texte, pas sur un numéro de ligne) ; tes décisions sur les blocs inchangés restent ; un bloc changé redevient « à relire » ; un refus en cours d'écriture n'est pas perdu, mais l'envoi vérifie l'empreinte et dit « Le bloc a changé depuis : relis-le ». Si **tu** as modifié le fichier sans l'enregistrer, l'écriture de l'agent passe par le conflit que la vue gère déjà (« le fichier a changé sur le disque », `expectedHash`).
- **Mode serveur** (l'app sur le poste, les fichiers et l'agent sur un escouade-server) : rien ne change de forme, parce que tout passe déjà par le cœur : le contenu du début du tour, le diff, le défaire et la note sont faits par le cœur **du serveur** ; la page reçoit les fichiers par l'API distante, comme la vue VS Code aujourd'hui. Le seul coût est le réseau : un gros diff passe par le tunnel, d'où le seuil de 1 Mo. Dans le client navigateur (`docs/BROWSER-CLIENT-STUDY.md`), la relecture vient avec la vue VS Code, quand elle y sera.
- **Téléphone** (l'app et la PWA) : **en lecture**, la liste du tour et le diff d'un fichier (le `PatchView` de la conversation), et **les demandes avant écriture**, acceptées ou refusées en entier avec une raison, comme toute autorisation aujourd'hui. Pas de refus par bloc après écriture, ni d'écarter un bloc : un geste fin sur 390 px, sur un code qu'on ne voit qu'en partie, ferait plus d'erreurs qu'il n'en évite. La liste dit « à relire sur le poste ».
- **Hors d'un dépôt git** : tout marche (le début du tour ne doit rien à git), sauf « Comparer à main ».
- **Fichiers hors de la source** (un agent qui écrit hors de son worktree, avec la permission) : listés, pas ouverts (la vue ne les a pas dans son espace de travail).

## 6. Le design : deux directions

Les deux partagent tout le comportement des § 2 à 5 ; elles diffèrent par **où vivent les décisions et la liste**. Trois écrans chacune : `#suivi` (Claude Code en mode Demander : la demande d'écrire `pain008.ts` relue dans l'éditeur, un bloc écarté), `#refus` (Édits auto : le suivi en pause, un bloc écrit refusé avec sa raison, le test nouveau arrivé dans un nouvel onglet), `#fin` (le tour fini, 4 fichiers sur 6 relus).

### A « Dans le texte » (recommandée)

![A, suivi, sombre](../design/live-review-2-3/captures/a-suivi.png)

- La barre de la vue porte la source et **la puce du suivi** : « Suit export-sepa » (un point vert, ⏸), « En pause · 1 · Reprendre », « Tour fini ».
- Les décisions sont **dans le texte** : au-dessus de chaque bloc, une ligne (une « view zone » de VS Code) « Bloc 3 sur 3 · le mandat » avec « Inclus / Écarter » avant écriture, « Garder / Refuser… » après ; la raison s'ouvre sous le bloc.
- La demande d'écrire est une bande ambre en haut du texte ; la carte de la conversation la répète.
- À la fin du tour, la liste est **une vue de la barre latérale de VS Code**, « Relecture du tour » (avec son badge dans la barre d'activité), et une barre flottante en bas « ‹ 3 sur 6 › · Tout garder ». À 1024 px, la vue se replie derrière son icône, la barre flottante reste.
- Pour : c'est l'éditeur, sans cadre de plus ; ce qu'on fait sur un bloc se fait là où on le lit ; les widgets sont ceux que VS Code sait poser (view zones, content widgets, une vue de la barre latérale) ; le coût de construction est le plus bas. Contre : la liste du tour est à un clic quand elle n'est pas ouverte.

### B « Le banc »

![B, suivi, clair](../design/live-review-2-3/captures/b-suivi-clair.png)

- À gauche de l'éditeur, **la file des changements du tour**, dans l'ordre où l'agent les a faits (heure, fichier, +N −M, état). Le suivi sélectionne le dernier ; en pause, la file le dit en tête.
- Les décisions sont dans **une gouttière** à gauche des numéros (✓ inclus, ✗ écarté ou à refuser) ; la demande d'écrire et la relecture du fichier sont **une barre en pied**.
- Pour : la chronologie se lit d'un coup d'œil, comme une revue. Contre : la file prend 236 px d'un volet de 660 (à 1024 px, elle devient une rangée de puces au-dessus du diff), elle refait la liste du travail que la conversation montre déjà (ESC-12), et la gouttière demande un composant de plus dans l'éditeur de diff de VS Code.

**Recommandation : A.** Les captures, aux deux tailles et dans les deux thèmes : `design/live-review-2-3/captures/{a,b}-{suivi,refus,fin}[-clair][-1024].png`.

## 7. Les choix à trancher

| # | Choix | Options | Recommandé |
| --- | --- | --- | --- |
| LR1 | Allumer le suivi | A : un interrupteur par agent (l'œil), l'éditeur dans un volet à droite · B : dès que l'éditeur est ouvert · C : un mode du projet | **A** |
| LR2 | Le diff montré | A : depuis le début du tour, en ligne par défaut · B : depuis la base de la branche · C : le dernier appel seul | **A** |
| LR3 | Les onglets | A : un par fichier du tour, nouveau fichier = nouvel onglet, 8 au plus ouverts par le suivi · B : un onglet d'aperçu remplacé | **A** |
| LR4 | La pause | A : prise de main = défiler, cliquer, taper, changer d'onglet ; reprise d'un geste seulement · B : reprise après 10 s sans geste | **A** |
| LR5 | Plusieurs agents | A : un agent suivi par éditeur (celui du volet actif) · B : tous mêlés | **A** |
| LR6 | La source | A : celle de l'agent (worktree ou projet), attribution par ses appels d'outils · B : le projet seulement | **A** |
| LR7 | Avant écriture | A : par bloc partout (Claude Code : entrée modifiée + note ; les autres : refus + « refais sans ce bloc ») · B : par fichier seulement | **A** |
| LR8 | Après écriture | A : défaire tout de suite, la note par l'outbox · B : défaire à l'envoi d'une relecture groupée · C : seulement le dire | **A** |
| LR9 | La note à l'agent | A : un message selon `MidTurn`, jamais d'interruption, une ligne dans la conversation · B : interrompre le tour | **A** |
| LR10 | Les blocs voisins | A : un bloc = un hunk du diff du tour ; un bloc changé redevient à relire ; « Annuler » 10 s · B : un refus invalide tout le fichier | **A** |
| LR11 | La fin du tour | A : la liste (éditeur et conversation), relu par empreinte, « Tout garder » · B : rien de plus que les onglets | **A** |
| LR12 | « À tester » | A : la validation dit « 4 sur 6 relus » ; « Relire avant de valider » (éteint par défaut) confirme sans bloquer · B : bloque · C : rien | **A** |
| LR13 | Les limites | Comme le § 5 (1 Mo / 20 000 lignes ; générés et binaires refusés en entier ; serveur par le cœur du serveur ; téléphone en lecture et demandes) | **Comme le § 5** |
| LR14 | La direction visuelle | A « Dans le texte » · B « Le banc » | **A** |

## 8. Le découpage (créé le 2026-12-03, direction A)

**L'utilisateur a choisi le 2026-12-03 la direction A et toutes les recommandations LR1 à LR13 (a-76).** Les tickets sont créés en bas d'« À faire » : LR-1 = ESC-53, LR-2 = ESC-54, LR-3 = ESC-55, LR-4 = ESC-56, LR-5 = ESC-57 (après ESC-12), LR-6 = ESC-58, LR-7 = ESC-59, chacun après ESC-14. Leur texte d'origine, avec les repères de direction, reste dans `design/live-review-2-3/tickets.json`.

Les estimations sont en heures d'agent (Claude Code, Opus), chaque ticket vérifié par ses tests ; les tickets 2 à 4 tournent en parallèle après le premier.

| Ticket | Ce qu'il fait | Tests | Estimation |
| --- | --- | --- | --- |
| **LR-1** (ESC-53) Le tour d'un agent dans le cœur | Le contenu du début du tour par fichier (gardé au premier écrit, sinon reconstitué depuis le patch de l'outil), les blocs (hunks) et leur état (à relire, gardé, refusé), l'empreinte, l'attribution par les appels d'outils ; les commandes `review_turn`, `review_keep`, `review_refuse` (défaire sur le disque, avec l'empreinte), l'événement `review`; effacé à la fin de la relecture | Rust : reconstitution à l'envers, refus d'un bloc entre deux autres, empreinte changée refusée, nouveau fichier supprimé et rendu, fichier modifié hors du tour | 5 h |
| **LR-2** (ESC-54) L'éditeur suit l'agent | L'œil de l'en-tête, l'éditeur ouvert à droite, le diff du tour (`escouade-turn:` à côté d'`escouade-base:`), ouverture au premier bloc, onglets (8 au plus), nouveau fichier en nouvel onglet, pause et reprise (`Ctrl+Alt+R`), un agent suivi | Vitest des règles (prise de main, fermeture des onglets) ; e2e avec le faux Claude Code : trois écritures, un nouveau fichier, une pause par défilement, la reprise | 6 h |
| **LR-3** (ESC-55) Avant écriture dans l'éditeur | La demande ouverte sur le contenu proposé, « Inclus / Écarter », la réponse par harness (Claude Code : `updatedInput` recalculé + note ; Codex : `decline` + `steer` ; OpenCode, Copilot : refus + message ; ACP : refus puis message), la carte et l'éditeur liés | Rust : l'entrée recalculée pour Write, Edit, MultiEdit ; e2e : bloc écarté avec le faux Claude Code et le faux Codex | 6 h |
| **LR-4** (ESC-56) Après écriture : garder ou refuser un bloc | « Garder », « Refuser… » et sa raison, le défaire par LR-1, la note par l'outbox (regroupée par fichier, modifiable, annulable), « Annuler », « Refuser le fichier… », la ligne de la conversation | e2e : refus d'un bloc en Édits auto, la note reçue par le faux harness (en file, immédiate, fin de tour), un bloc changé après décision | 5 h |
| **LR-5** (ESC-57) La relecture du tour | La vue « Relecture du tour » (A) ou la file (B), ‹ ›, « Tout garder », le résumé dans la conversation (avec ESC-12), le compte dans la validation « À tester » et « Relire avant de valider » | Vitest de l'état relu par empreinte ; e2e : fin de tour, Tout garder, validation avec deux fichiers non relus | 4 h |
| **LR-6** (ESC-58) Les limites | Seuils de taille, fichiers générés (`.gitattributes`, verrous, dossiers de sortie), binaires et images avant / après, écritures concurrentes, la relecture en mode serveur (par l'API distante), le téléphone en lecture | Rust et e2e : fichier de 2 Mo, `package-lock.json`, PNG, écriture pendant un refus ; e2e du serveur : un refus par l'API distante | 3 h |
| **LR-7** (ESC-59) Essais réels, spec et site | Les essais du § 9 sur les quatre harness, la page de spec passée de « à trancher » à construite, la page du site (fr, en), le CHANGELOG | Les essais réels (tes comptes) ; captures des pages | 2 h + les essais |

**Total : environ 31 h d'agent** ; de bout en bout 14 à 16 h (LR-1, puis LR-2 à LR-4 ensemble, puis LR-5 et LR-6, puis LR-7). B coûterait 2 à 3 h de plus (la file et la gouttière dans l'éditeur de diff de VS Code). Ce qui t'attend : le choix (§ 7), puis les essais réels de LR-7 sur tes comptes.

### 8.1 Ce que LR-1 a construit (ESC-53, 2026-12-04)

Le cœur, `src-tauri/src/review.rs` (tests : `review_tests.rs`, et `remoteapi_tests.rs` pour l'API distante).

- **Les signaux** : l'agent (`agent/items.rs`, `agent/claude.rs`) met dans `Effects::review` un `Signal::Before` quand une écriture s'annonce (sûr : une demande d'autorisation, `can_use_tool`, une carte de permission avec son diff ; pas sûr : l'appel d'outil `Write`, `Edit`, `MultiEdit`, `NotebookEdit`… dit avant son résultat, qui peut venir après l'écriture) et un `Signal::Wrote` à chaque résultat d'outil qui porte un `filePath` ; `Core::apply` les passe à `Core::review_signals`, avec la fin du tour.
- **Le début du tour** d'un fichier, au premier écrit du tour : lu avant l'écriture si c'était sûr, ou si le contenu lu diffère de celui d'après ; sinon reconstitué en défaisant le `structuredPatch` de l'outil sur le contenu d'après (`review::unapply` : le côté nouveau de chaque hunk cherché au plus près de `newStart`, remplacé par l'ancien, les fins de ligne gardées) ; sinon l'`originalFile` de Claude Code ; sinon la version de HEAD (lue en arrière-plan, `origin: "base"`). Un `type: "create"` n'a pas de début : c'est un nouveau fichier. Gardé dans `~/.escouade/review/<agent>/<n>.start` avec `turn.json`, jamais dans la source ; relu après un redémarrage ; effacé avec l'agent.
- **Les blocs** : le diff début du tour → maintenant, ligne à ligne fins comprises (Myers, borné à 2 000 éditions), chaque suite de lignes changées un bloc (une ligne inchangée les sépare) ; l'id d'un bloc est l'empreinte de ce qu'il change (`~n` pour un jumeau), donc un bloc que l'agent retouche change d'id et redevient « à relire ». L'empreinte d'un fichier est celle de l'éditeur (`fsedit::hash`).
- **« Modifié hors de son tour »** : le cœur retient l'empreinte de ce que l'agent (ou une décision de la relecture) a laissé dans chaque fichier ; un fichier qui ne l'a plus est `outside`, sans bloc, et ne se refuse pas tant que l'agent ne l'a pas réécrit.
- **Les commandes** (fenêtre et API distante, portée `computer`) : `review_turn(agent)` → `{ agent, open, files: [{ path, root, created, deleted, add, del, state, hash, origin, mark, blocks: [{ id, state, oldStart, oldLines, newStart, newLines, lines }] }], reviewed, total }` ; `review_keep(agent, file, block | "all")` ; `review_refuse(agent, file, block | "file", expectedHash)` → `{ undo, until, turn }` ; `review_undo(agent, undo?)`. L'événement `review` (`agentId`, `total`, `reviewed`) part à chaque changement.
- **Les états** d'un fichier : `toReview`, `reviewed`, `partlyRefused`, `refused` (rendu à son début, ou supprimé s'il était nouveau), `generated` (relu d'office), `outside` ; d'un bloc : `toReview`, `kept`, `refused` (les blocs refusés restent listés à leur place).
- **Les marques** (`mark`) : `tooLarge` (1 Mo ou 20 000 lignes, l'une des deux versions), `generated` (verrous, `dist/`, `build/`, `target/`, `.gitattributes` de la racine : `linguist-generated`, `-diff`, `binary`, la dernière ligne qui nomme le fichier l'emporte), `binary`, `deleted` : pas de blocs, `keep … all` retient l'empreinte du fichier entier, `refuse … file` seulement.
- **L'effacement** : à la fin d'un tour dont tout est relu, tout ; au premier écrit d'un nouveau tour, les fichiers entièrement relus (leur début repart du contenu d'alors). « Annuler » garde de quoi tout remettre, même après l'effacement : 10 s, la session pour un nouveau fichier supprimé.
- **Ce que LR-1 laisse** : les fichiers hors de la source (non suivis), le téléphone (les commandes sont de la portée `computer`), la note à l'agent (LR-4).

### 8.2 Ce que LR-2 a construit (ESC-54, 2026-12-05)

L'éditeur suit l'agent. Les règles pures sont dans `src/lib/follow.ts` (tests : `follow.test.ts`), l'état dans `src/lib/follow.svelte.ts`, le workbench dans `src/lib/vscode/turn.ts`, la puce dans `components/editor/FollowChip.svelte`, et l'e2e dans `tests/e2e/live-review.spec.ts`.

- **L'œil** « Relire en direct » est dans l'en-tête de la conversation et dans le menu de la carte, et la carte porte un petit œil tant qu'il est allumé. `app.liveReview(agent)` ouvre l'éditeur à droite de la conversation (40 / 60, `place(…, share)`) ou reprend l'éditeur ouvert, le met sur la source de l'agent (son worktree, sinon le dossier du projet) et laisse le volet de la conversation actif. L'état de l'œil est retenu par agent et le côté à côte par projet, dans le `localStorage` (`escouade.follow`). Rien ne s'ouvre sans ce geste.
- **Un agent suivi par éditeur** : celui du volet actif si son œil est allumé et qu'il est du projet. Sinon, l'éditeur garde le dernier suivi tant que son œil reste allumé.
- **Ce qui s'ouvre** : à chaque événement `review`, la fenêtre relit `review_turn` et en tire la dernière écriture (`lastWrite` : le fichier dont l'empreinte a changé, au premier bloc nouveau). Elle l'ouvre en diff du tour : à gauche `escouade-turn:` (lecture seule, servi par la nouvelle commande `review_start(agent, file)`, vide pour un nouveau fichier), à droite le fichier. Le diff est en ligne par défaut, l'ouverture se fait en haut du bloc (`NearTop`), allumé 1,2 s, sans lumière sous `prefers-reduced-motion`. Les fichiers marqués (`generated`, `tooLarge`, `binary`), supprimés ou hors du tour ne s'ouvrent jamais seuls.
- **Les onglets** : un par fichier du tour, ouvert pour de bon (pas en aperçu). Un fichier pas encore vu porte « ● » à côté du « A » d'un nouveau fichier. Au-delà de huit onglets du suivi, `tabsToClose` ferme d'abord les plus vieux relus, puis vus, puis non vus, jamais un onglet épinglé par l'utilisateur, modifié ou à l'écran. Les onglets de l'utilisateur ne comptent pas.
- **La pause** : une molette sur l'éditeur, un clic, une touche (sauf un modificateur seul et `Ctrl+Alt+R`) ou un fichier demandé par l'app mettent le suivi en pause. Les écritures suivantes s'ouvrent alors en arrière-plan (onglet non vu) et la puce compte « En pause · N changements depuis ». Le survol et la conversation ne comptent pas. « Reprendre » ou `Ctrl+Alt+R` (dans l'éditeur, ou depuis la conversation de l'agent suivi) rouvre le dernier changement. Le suivi ne reprend jamais seul pendant le tour : la pause tombe à la fin du tour (« Tour fini »).
- **Le faux Claude Code** : `{ gate: "nom" }` attend que le fichier `$FAKE_CLAUDE_DEMO.nom` existe, ce qui laisse l'e2e agir au milieu d'un tour. `Write` rend `type: "create"` ou `"update"` avec `originalFile`, comme le vrai.

### 8.3 Ce que LR-3 a construit (ESC-55, 2026-12-05)

Avant écriture, dans l'éditeur. Le cœur est dans `src-tauri/src/proposal.rs` (tests : `proposal_tests.rs`) et `src-tauri/src/agent/edits.rs`, la fenêtre dans `src/lib/follow.svelte.ts` (tests : `follow.proposal.test.ts`) et `src/lib/vscode/proposal.ts`, l'e2e dans `tests/e2e/live-review-ask.spec.ts`.

- **Le contenu proposé**, calculé par le cœur depuis la demande en attente : `Write` (son `content`), `Edit` (`old_string` remplacé dans le fichier), `MultiEdit` (ses `edits` l'un après l'autre) ; un patch de Codex, **tous ses fichiers** (le plugin Codex 2.2.8 donne `changes` avec la carte ; ajout, suppression, hunks appliqués au fichier) ; le diff entier d'un harness ACP ; les hunks d'une carte (Copilot CLI, OpenCode) appliqués au fichier. La demande en attente garde ses hunks et son diff (`PendingReq::asked`). Un fichier de plus de 1 Mo, binaire, ou une demande qui n'écrit pas (une commande, un notebook) reste à la carte.
- **Les commandes** : `review_proposal(agent)` → `{ request, tool, partial, files: [{ path, inside, created, deleted, current, proposed, blocks }] }` (null quand rien n'attend) ; `answer_edit(agent, requestId, dropped: { <fichier>: [ids] }, message)`. Les blocs sont ceux de la relecture (`review::blocks`), leurs ids des empreintes ; un id inconnu (la demande a changé) est refusé.
- **Claude Code** (`partial`) : `allow` avec l'entrée recalculée (`proposal::recalculated`) : `Write` → le contenu sans les blocs écartés ; `Edit` → `new_string` refait entre le même préfixe et le même suffixe du fichier, `old_string` inchangé (un `Edit` en `replace_all` sur plusieurs endroits n'est pas partiel : refus) ; `MultiEdit` → les `edits` dont tous les blocs sont écartés retirés, sinon des `edits` refaits depuis le diff, chacun avec assez de lignes autour pour n'être trouvé qu'une fois. Chaque entrée est vérifiée en la rejouant. Puis **la note** (« Relecture : j'ai accepté ta modification sans le bloc l. 8 (`…`) de `src/…` : ce bloc n'est pas écrit, le reste l'est. Raison : « … ». N'y remets pas ce bloc sans me le demander. ») part comme un message : mise en file pendant le tour, dans la langue des textes pour Claude.
- **Les autres** : `deny` avec « Relecture : refais cette modification sans le bloc l. 10-11 (`…`) de `src/app.ts`, et garde tout le reste tel que tu l'as proposé. Raison : … » : Codex `decline` + `turn/steer`, OpenCode `reject` + `message`, Copilot `reject` + `feedback`, Vibe et Gemini avec la fin du tour coupé ; les autres harness ACP (`reject_once` sans message) reçoivent le message après, gardé jusqu'à la fin du tour.
- **La carte et l'éditeur** : un seul request. La carte dit « Ouverte dans l'éditeur, à côté » tant que l'éditeur la montre ; répondue d'un côté, l'autre la lâche (la fenêtre relit `review_proposal` à chaque `conv` qui touche une permission). Une fois répondue depuis l'éditeur, la carte dit « Autorisé sans 1 bloc » (avec la note) ou « Refusé : à refaire sans 1 bloc » (avec le message).
- **L'éditeur** : chaque fichier de la demande dans le diff de VS Code, le fichier actuel ↔ le contenu proposé (`escouade-proposed:`, lecture seule), la description et la puce « Proposé · rien n'est écrit », un patch sur plusieurs fichiers ouvert ensemble (le premier devant). La bande ambre (une view zone au-dessus de la ligne 1, ses boutons un overlay widget) : « <agent> veut modifier ce fichier », « 1 demande, 3 fichiers », « Refuser… » (la raison, Entrée), « Accepter » (`Ctrl+Entrée`), qui devient « Accepter 1 bloc » ou, pour un harness qui ne répond qu'au tout, « Lui demander de refaire sans ce bloc » ; avec un bloc écarté, un champ « Pourquoi ? » facultatif. Chaque bloc a sa ligne « Bloc 2 sur 3 · Inclus / Écarter » ; un bloc écarté est barré. En pause, la demande s'ouvre derrière.
- **La vue terminal** (Vue Claude Code…) : l'infobulle de l'œil dit que ses demandes se répondent dans le terminal, sans relecture avant écriture.
- **Les faux harness** : le faux Claude Code a l'étape `{ tool: 'Edit' | 'Write' | 'MultiEdit', ask: true }` (la réponse notée dans `$FAKE_CLAUDE_DEMO.answers.jsonl`, l'entrée de la réponse écrite comme le fait Claude Code ; un message pendant le tour est lu à l'étape suivante, « Note reçue en cours de tour : … », comme pour LR-4) ; le faux Codex joue « patch à relire » (trois fichiers, `item/fileChange/requestApproval`, puis attend un `turn/steer`).

### 8.4 Ce que LR-4 a construit (ESC-56, 2026-12-05)

Garder ou refuser un bloc écrit. Les décisions dans l'éditeur sont dans `src/lib/vscode/decisions.ts`, leur logique sans monaco dans `src/lib/reviewing.svelte.ts` (tests : `reviewing.test.ts`), la note dans l'outbox (`outbox.svelte.ts`, tests : `outbox.review.test.ts`), son texte dans le cœur (`src-tauri/src/reviewnote.rs`, tests : `reviewnote_tests.rs`), la ligne de la conversation dans `components/conv/ReviewLine.svelte`, et l'e2e dans `tests/e2e/live-review-refuse.spec.ts`.

- **La ligne de chaque bloc** : une « view zone » posée au-dessus du bloc dans le diff du tour, « Bloc 2 sur 3 », son état (« À relire », « Gardé », « Refusé, défait sur le disque »), « Garder » et « Refuser… » ; un bloc refusé garde sa ligne et « Annuler » tant que le cœur peut le remettre. Côte à côte, des zones de même hauteur sur le côté du début du tour gardent les lignes en face. Un clic dans la ligne prend la main (LR4), le texte de l'éditeur ne reçoit ni le clic ni les touches. Le contenu de chaque zone est un enfant du nœud que VS Code place (il y écrit son `display` et sa hauteur), au-dessus du calque des lignes (`z-index`), qui sinon prendrait ses clics ; ouvrir la raison fait défiler l'éditeur jusqu'à elle, VS Code ne dessinant que les zones dans sa vue.
- **« Refuser… »** ouvre la raison sous le bloc (une seconde zone) ; « Refuser et le lui dire » (`Ctrl+Entrée`, `Échap` la referme) appelle `review_refuse` avec l'empreinte du fichier **au moment où « Refuser… » a été pressé** : si l'agent a écrit le fichier depuis, le refus est refusé (« Le bloc a changé depuis : relis-le »), rien n'est touché, la raison reste, et un second envoi part contre le fichier tel qu'il est. Une notification « Bloc de … défait » porte « Annuler » 10 s.
- **La note** : `review_note(agent, file, parts)` l'écrit dans la langue des textes pour l'agent (§ 3.3 : le fichier, les lignes du bloc dans le fichier que l'agent avait laissé, l'extrait « avant → après », la raison ; plusieurs blocs en liste ; « Refuser le fichier » dit « remis tel qu'il était au début de ton tour » ou « supprimé ») ; l'outbox la garde **même agent au repos** le temps du « Délai avant l'envoi pendant un tour » (sans délai, elle part tout de suite), jusqu'à la fin du tour pour un harness qui ne lit un message qu'alors (OpenCode, Cursor, ou un `MidTurn` refusé). Les refus d'un même fichier s'y ajoutent tant qu'elle attend. « Modifier » la change sur place (jamais rendue au brouillon : refuser sans le dire n'existe pas), l'envoi attendant la fin de la modification ; « Annuler » la note remet ses blocs. Elle part par `review_send` : un message, que le harness lit selon `MidTurn` (en file pour Claude Code, `turn/steer` pour Codex et Copilot), jamais une interruption.
- **« Annuler »** (la notification, ou `Ctrl+Z` dans l'éditeur tant qu'une note attend) : `review_undo`, puis le refus retiré de sa note (la note retirée si c'était le dernier). Si la note est déjà partie, une seconde note dit à l'agent que le bloc est de nouveau sur le disque.
- **« Refuser le fichier… »** : le menu de l'onglet d'un fichier du tour (`resource in escouade.turnFiles`) et la palette ; la raison est demandée par la boîte de saisie de VS Code.
- **La conversation** : l'élément de la note porte `origin: "review"` et `review` (`{ file, kind, count, reasons, created }`) ; `workgroups.folds` le range dans le fil du bloc « Travail » (ESC-12), à sa place, sans compter d'étape ; il se dessine en une ligne « Tu as refusé un bloc de pain008.ts « … » · reçu par export-sepa à 14:06 » (« en file pour … » tant que Claude Code ne l'a pas lu), la note dépliable. Une note qui attend dans l'outbox a la même ligne, avec son délai, « Envoyer maintenant », « Modifier », « Annuler ».
- **Le faux Codex** : « relis en route » écrit la ligne 2 de `src/app.ts`, puis attend un message dirigé dans son tour (`turn/steer`) et le redit.

### 8.5 Ce que LR-5 a construit (ESC-57, 2026-12-06)

La relecture du tour. La vue est dans `src/lib/vscode/turnlist.ts`, la barre flottante dans `components/editor/TurnBar.svelte`, leur logique sans monaco dans `src/lib/turnreview.ts` (tests : `turnreview.test.ts`), « Tout garder » dans le cœur (`src-tauri/src/review_all.rs`, tests : `review_all_tests.rs`), la validation dans `src/lib/review-approve.ts` (tests : `review-approve.test.ts`) et `components/board/ReviewCount.svelte`, et l'e2e dans `tests/e2e/live-review-turn.spec.ts`.

- **La vue « Relecture du tour »** : un conteneur de la barre d'activité (`$(checklist)`, son badge le nombre de fichiers à relire) et une vue arborescente native (`createTreeView`, pas de webview) : chaque fichier du tour de l'agent suivi, son icône et son état, « +N −M » d'abord puis son dossier (une barre latérale étroite coupe le dossier, jamais les comptes), son titre « 4 sur 6 relus · 1 bloc refusé ». Un clic ouvre le fichier dans le diff du tour à son premier bloc à relire (`follow.open`, qui prend la main). À la fin d'un tour qui laisse des fichiers à relire, la vue s'ouvre une fois, sans prendre le clavier, si la fenêtre fait au moins 1100 px ; sinon elle reste derrière son icône.
- **La barre flottante**, en bas à droite de l'éditeur : « ‹ 3 sur 6 › · 2 à relire · Tout garder ». ‹ › (et `Alt+↓`, `Alt+↑` dans un diff du tour, contexte `escouade.turnDiff`) vont au fichier à relire suivant, en boucle, le fichier montré exclu ; quand tout est relu, au fichier suivant.
- **Relu** tient tant que l'empreinte tient : le cœur ne change pas (LR-1) ; une nouvelle écriture de l'agent remet le fichier à relire.
- **« Tout garder »** : `review_keep_all(agent, expected)`, `expected` les empreintes des fichiers que la fenêtre montrait, **prises avant d'accepter les demandes** ; le cœur garde entier chaque fichier dont l'empreinte tient et laisse à relire ceux écrits depuis et ceux modifiés hors du tour (il les rend dans `left`). Les demandes d'écriture qui attendent (une permission dont l'outil écrit : Write, Edit, MultiEdit, NotebookEdit…) sont acceptées d'abord ; le bouton dit alors « Tout accepter (1 demande) » et la notification « 1 fichier gardé · 1 demande acceptée ». LR-3 n'étant pas encore versée, ce sont les permissions de la conversation, acceptées par `answerPermission`.
- **Le bloc « Travail »** (ESC-12) : `turnreview.withReview` pose l'état sur le dernier bloc qui touche chaque fichier ; l'en-tête dit « · 2 à relire », chaque puce son état (une icône et un mot, sauf « relu » : l'icône seule) ; une puce d'un fichier en relecture l'ouvre dans la relecture et allume le suivi.
- **La validation « À tester »** : la carte (et la vue de la boîte « À toi ») dit « 4 fichiers sur 6 relus », jusqu'à quatre fichiers non relus cliquables. Le réglage du Kanban **« Relire avant de valider »** (`board.reviewBeforeApprove`, éteint par défaut) fait demander « Valider DEM-1 sans tout relire ? · 2 fichiers ne sont pas relus. Valider quand même ? » ; annuler ne fait rien. Le pilote auto et `approve_ticket` n'y passent pas ; `get_ticket` dit `agent.review: { reviewed, total }`.
- **Le faux Claude Code** : un ticket dont le titre porte `[relecture]` écrit `<clé>-a.ts` et `<clé>-b.ts` par l'outil Write ; une étape de démo `{ tool: 'Write', ask: true }` demande la permission d'écrire avant de le faire.

### 8.6 Ce que LR-6 a construit (ESC-58, 2026-12-06)

Les limites du § 5. Le cœur est dans `src-tauri/src/review.rs` (tests : `review_tests.rs`), l'éditeur dans `src/components/editor/FollowAsides.svelte`, `TurnImages.svelte`, `src/lib/vscode/anchor.ts` (tests : `anchor.test.ts`) et `decisions.ts`, le téléphone dans `apps/mobile/src/components/TurnFold.svelte` et `apps/mobile/src/lib/turn.ts` (tests : `turn.test.ts`). Les e2e : `tests/e2e/live-review-limits.spec.ts` (le poste, puis le mode serveur) et `apps/mobile/e2e/review.spec.ts` (le téléphone).

- **Les fichiers que le suivi n'ouvre pas** (`follow.ts`, `asides`) : une bande sous la barre de la vue VS Code les liste pour l'agent suivi, dans l'ordre où il les a écrits. Trop gros (au-delà de 1 Mo ou 20 000 lignes) : « Trop gros pour le suivre en direct · Comparer », qui ouvre son diff du tour à la demande (`follow.compare`, le suivi mis en pause). Généré : « Généré · relu d'office ». Image : « Avant / après » ouvre les deux côte à côte (`review_bytes`, des `<img>` de `blob:`). Autre binaire : « Binaire · 1,2 Mo » (`FileView.size`). Chacun « Refuser le fichier… », sa raison dans la bande, la note à l'agent comme pour un bloc.
- **Un bloc de plus de 400 lignes** est replié sous sa ligne (« 612 lignes ajoutées · Déplier ») : ses lignes cachées dans le côté du fichier (`setHiddenAreas`, une source à elle).
- **L'agent écrit le fichier relu** : la première ligne à l'écran est retenue à chaque défilement de l'utilisateur (son texte, son décalage, la version du modèle) ; à chaque changement du modèle qui n'est pas tapé, elle suit les lignes écrites au-dessus d'elle, ou se retrouve par son texte, la plus proche (`anchor.ts`). Les blocs gardés le restent tant que leur contenu ne change pas (leur id est ce qu'ils changent) ; un refus suit ses lignes (`shift_refused`, d'après le fichier d'avant l'écriture, lu avant elle ou refait en défaisant son patch), et tombe si l'agent récrit ses lignes : ce qui y est est à relire.
- **Le mode serveur** : rien de propre, les commandes de LR-1 passent par l'API distante ; l'e2e le vérifie (le refus fait par le cœur du serveur, sur son disque).
- **Le téléphone** : `review_turn` et `review_start` lui sont servis, pas `review_keep` ni `review_refuse`. La conversation d'un agent porte un pli « Relecture du tour · 2 fichiers · 1 à relire », « À relire sur le poste », chaque fichier avec son état ; un toucher déplie son diff (`PatchLines`, les lignes de `PatchView` sans l'état de l'app). Les demandes avant écriture se répondent en entier, comme toute autorisation.
- **Le faux Claude Code** : `Write` prend `repeat` (le contenu tant de fois : 2 Mo sans 2 Mo dans le fichier des tours) et `base64` (un binaire, sans `originalFile` : le début est la version de la base).

## 9. Les essais réels (LR-7, ESC-59, 2026-12-07)

Faits le 2026-12-07 sous Windows 11, sur les comptes de l'utilisateur, par de petits clients qui parlent à chaque harness le protocole de son plugin et lui répondent comme Escouade (les mêmes champs, les mêmes textes de note et de refus), dans un dossier jetable hors de la source. Versions : **Claude Code 2.1.337** (Haiku), **Codex 0.163.0** (`codex app-server`, gpt-5.6-luna ; le `codex` 0.144.5 du `PATH` n'applique aucun patch sous Windows, son assistant de bac à sable manque), **OpenCode 1.19.3** (`opencode serve`, `opencode/big-pickle`), **Copilot CLI 1.0.116** (`copilot --server --stdio`, son modèle par défaut). Les journaux (un `.jsonl` par essai) sont restés sur le poste, hors du dépôt.

| # | Essai | Résultat |
| --- | --- | --- |
| 1 | Claude Code : `allow` avec un `updatedInput` qui change un `Edit` et un `Write`, puis la note en file | **Confirmé.** Le fichier écrit est exactement l'entrée modifiée (le `new_string` sans le bloc écarté ; le `content` sans la ligne écartée), sans nouvelle demande ni relecture ; le résultat de l'outil dit « The user modified your proposed changes before accepting them ». La note envoyée juste après la réponse est lue à l'étape suivante, dans le même tour (l'agent la cite avant l'étape d'après, un seul `result`). |
| 2 | Claude Code : le contenu d'avant lu avant l'écriture | **Confirmé.** Au `can_use_tool` (mode Demander) le fichier est encore celui d'avant ; en Édits auto, un hook `PreToolUse` le lit avant l'écriture pour `Edit`, `Write` (fichier existant écrasé) et `NotebookEdit`, et le `PostToolUse` voit le nouveau. `MultiEdit` n'est plus dans les outils de Claude Code 2.1.337 : le calcul de LR-3 qui le traite reste, sans objet. |
| 3 | Codex : `decline` + `turn/steer` « refais sans ce bloc » ; l'item `fileChange` avant le patch | **Confirmé.** Après le refus et la note, Codex propose dans le même tour un second patch sans le bloc (`color = blue` gardé, `size = 1` laissé), accepté et écrit. L'item `fileChange` (`item/started`, avec ses `changes` et leurs diffs) arrive avant l'écriture : le fichier est encore celui d'avant, jusqu'à 5 s avant `item/completed`. **Mais :** dans le mode « Demander » d'Escouade (`on-request`, bac à sable `workspace-write`), Codex écrit dans son dossier **sans rien demander** ; seule la politique `untrusted` (qu'Escouade n'emploie pas) fait demander ce patch. Voir plus bas. |
| 4 | OpenCode et Copilot CLI : un refus avec message, puis une nouvelle édition | **Confirmé pour les deux.** OpenCode (`reject` + `message`) et Copilot CLI (`reject` + `feedback`, lu par le modèle comme « User feedback: … ») refont l'édition sans le bloc dans le même tour. **Mais :** dans le mode par défaut d'Escouade, OpenCode écrit dans son dossier sans demander (ses règles : `edit` permis, sauf les chemins gardés) ; Copilot CLI (`manual`) demande chaque écriture. |
| 5 | Les quatre : après un bloc défait sur le disque, l'édition suivante du même passage | **Confirmé.** Elle échoue proprement et l'agent relit le fichier : Claude Code « File has been modified since read… Read it again », OpenCode « Could not find oldString in the file », Copilot CLI « Failed to find expected lines », Codex relit le fichier avant son patch (et son `apply_patch` dit « Failed to find expected lines » à un patch périmé, vu à l'essai 3). **Avec la note**, aucun ne remet le bloc : Claude Code (note en file), Codex et Copilot CLI (note dans le tour, Copilot la reçoit en `steering`) s'arrêtent et le disent ; OpenCode, qui ne lit la note qu'à la fin du tour, a relu, constaté et attendu, puis l'a respectée au tour suivant. **Sans la note**, Claude Code, Codex et Copilot CLI ont relu… puis remis le bloc refusé, croyant leur première édition perdue : c'est pourquoi refuser sans le dire n'existe pas (§ 3.2). |

**Ce que les essais changent.** Les essais 3 et 4 infirment ce que le § 3.1 promettait : « la demande d'éditer » n'arrive pas, dans le mode Demander d'Escouade, pour **Codex** et **OpenCode**, qui écrivent dans leur dossier sans demander (comme le disent leurs modes, `plugins/codex/src/words.rs` et `plugins/opencode/src/rules.rs`). Pour eux, la relecture se fait après écriture (§ 3.2), et l'avant écriture ne sert qu'à ce qu'ils demandent encore : une écriture hors de leur dossier, et pour OpenCode un chemin gardé. Le produit ne change pas : le mode Demander garde son sens pour ces deux harness (changer leurs règles serait un autre choix, à faire à part). La page de spec et la documentation le disent ; l'écran n'a rien à retirer, il ne montre une demande que quand il y en a une. Le reste du § 3.1 tient tel quel, harness par harness. Un risque est dit aussi : OpenCode et Cursor lisent la note à la fin du tour, et un agent sans la note peut remettre le bloc qu'on vient de défaire ; il le verra au tour suivant, et le bloc redevient « à relire ».

## 10. Sources

- Le code de `release/2.3` (294099138) : `src/lib/vscode/changes.ts`, `scm.ts`, `shown.svelte.ts`, `workbench.ts` ; `src/components/editor/VscodeView.svelte` ; `src/lib/panes.ts` ; `src/components/conv/PermissionCard.svelte`, `PatchView.svelte` ; `src/lib/types.ts` (`PermissionItem.patch`) ; `src/lib/outbox.svelte.ts` ; `src-tauri/src/engine/registry.rs` (`MidTurn`) et `engine/*/mod.rs` ; `plugins/claude/src/client.rs`, `translate.rs` ; `plugins/codex/src/client.rs`, `translate.rs` ; `plugins/opencode/src/session.rs`, `translate.rs` ; `plugins/copilot/src/client.rs`, `translate.rs`.
- Les études : `docs/EDITOR-STUDY.md` (ESC-444, la vue VS Code), `docs/SPLIT.md` (ESC-392, l'écran partagé), `docs/MOBILE.md`, `docs/REMOTE.md`, `docs/BROWSER-CLIENT-STUDY.md`.
- La spec : *Éditeur*, *Voir les changements*, *Écran partagé*, *Réglages* (« Délai avant l'envoi pendant un tour »).
- Le ticket voisin : ESC-12, le travail de l'agent regroupé dans la conversation.

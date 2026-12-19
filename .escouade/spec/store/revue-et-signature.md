---
title: "La revue « Vérifié par Escouade » : la file, la signature, la révocation"
subject: "store"
sources: ["docs/STORE.md","design/store/index.html","design/app-redesign/UX-NOTES.md","store/server/utils/review.ts","store/server/utils/discord.ts","store/scripts/plugin-review/","store/scripts/plugins-publish/","docs/PLUGINS-DESIGN.md §5.6","docs/PLUGINS-DESIGN.md §8.5.5, §8.20","docs/PLUGINS-DESIGN.md §8.6.2","Consignes du chef au lancement d'ESC-324 (2026-11-01)","docs/security/audit-2026-11/rapport.md, fiche SEC-03","crates/escouade-plugins/src/store_keys.rs","store/server/utils/minisign.ts","Choix de l'utilisateur du 2026-11-21 (a-5) : « A · Séparer les clés, la première main bornée »"]
tickets: ["ESC-235","ESC-295","ESC-302","ESC-324","ESC-343","ESC-337","ESC-353","ESC-592","ESC-953","ESC-954"]
decisions: [46,76,89,103,301]
compared: "2026-10-30T03:23:39+01:00"
---

# La revue « Vérifié par Escouade » : la file, la signature, la révocation

Détail et procédure : `docs/STORE.md` §4.1, §4.2, §4.5, §4.6 (il fait foi).

## La file `/review`
- Visible des seuls comptes de `STORE_ADMINS` ; pour les autres, la page « n'existe pas ». Le lien « File de revue » et son nombre dans l'en-tête.
- Onglets : « À relire » (versions publiées dont l'auteur a demandé la revue, les plus installées puis les plus anciennes), « Signalements », « Noms proches », « Faites ».
- Le détail d'une version : la commande `npm run plugin-review -- <id>@<version>` à copier, ce qui est nouveau depuis la dernière version vérifiée, la taille du diff (bornée : 2 Mio de texte par fichier, 8 Mio en tout ; au-delà, le fichier est nommé et la file dit « des fichiers trop grands pour être comptés » ; le calcul ne bloque pas le store, et un échec n'est pas refait à chaque lecture), le rapport déposé par le script (lu comme du texte), « Demander des changements » et « Refuser » avec un message à l'auteur. **Pas de bouton « Vérifier »** : on signe sur le poste.
- « Signaler », sur la page d'un plugin, est ouvert à tous avec une adresse e-mail : 5 par heure et par adresse e-mail, 10 par heure et par adresse IP quelle que soit l'adresse e-mail donnée, 200 par heure en tout (seuls les signalements reçus comptent). Au-delà, le formulaire dit « trop de signalements ».
- Les signalements : ceux que plusieurs disent « malveillant » en tête, l'adresse de qui a signalé n'est jamais affichée ; « Retenu » ou « Classer sans suite », avec une réponse envoyée à qui a signalé. Cette réponse, comme l'accusé de réception, ne reprend rien que l'auteur du plugin a écrit (ni son nom ni son identifiant) : seulement le numéro, le motif et les mots de la revue.

## Le jeton d'administration
- Créé dans le compte (« Jetons d'administration »), montré une fois, gardé haché, cinq au plus, révocable ; il n'agit que tant que son compte est dans `STORE_ADMINS`.
- Il permet de lire la file, de déposer un rapport, une signature, une liste de révocation ; ni publier ni supprimer.

## La revue locale d'un plugin `run.js` (ESC-324)
- La revue télécharge aussi le module `.wasm` que le store a compilé et vérifie sa taille et son SHA-256 contre `version.json` ; un écart arrête tout.
- Elle **recompile** le bundle de l'archive relue par l'`escouade-plugin` du poste (`ESCOUADE_PLUGIN`, sinon celui du `PATH`, sinon celui construit dans le dépôt), comme le store le compile : un dossier neuf, un environnement à lui. Cet `escouade-plugin` doit compiler avec les versions que nomme `version.json` (`compiler` : Javy, escouade-js, escouade-plugin).
- **La même empreinte** : le rapport dit « même empreinte, ce qui a été lu est ce qui tourne », et le résumé public « module WASM recompilé, même empreinte ». **Une autre empreinte** : la revue s'arrête là, code 1, verdict « Refuser », comme pour une archive changée. **Pas de recompilation** (pas d'`escouade-plugin` sur le poste, un autre compilateur que celui du store, un bundle qu'il refuse) : la revue continue, le rapport dit lequel installer, et le verdict proposé est « Demander des changements » tant qu'elle n'est pas relancée.
- **Le banc** d'un plugin `run.js` joue le module publié dans l'hôte WASM d'Escouade, hors ligne (`escouade-plugin test --wasm <module> --offline` : tout `fetch` refusé, même vers les hôtes de `permissions.network`), sans conteneur, dans un environnement à lui (ni le jeton d'administration ni rien de la revue). Le rapport dit « le module publié joué dans l'hôte WASM d'Escouade, sans conteneur ni réseau ». Le conteneur sans réseau reste pour un plugin à binaire.
- La lecture (`/review-plugin`) part du bundle (ce qui tourne), puis `src/`, et vérifie que le bundle est le build de `src/` quand le plugin dit comment le faire. Les programmes lancés, `net` et les `import` autres que `node:fs` et `node:readline` ne sont plus à chercher (la compilation les refuse) ; restent les hôtes appelés, comparés à `permissions.network`, et ce que le code fait de ses secrets.

## La signature
- **Qui revoit, qui signe.** La revue est faite par un agent d'IA (`/review-plugin`), pas par un humain. Pour la première main (`dev.escouade.*`), ce même agent, le chef d'escouade, signe ensuite. Pour un tiers, la signature est le geste de l'utilisateur, qui tape le mot de passe de la clé des tiers.
- **Les clés par rôle (ESC-592, audit SEC-03).** Chaque clé minisign a ses rôles, écrits dans le code de l'app (`STORE_KEYS`) et, pour le store et ses outils, par le nom de son fichier dans `store/keys/` ; un test compare les deux :

  | Clé | Ce qu'elle signe | Mot de passe |
  | --- | --- | --- |
  | Première main (`store.pub`, E0516468FFDCBDD5, la clé de tous les jours d'avant) | les plugins `dev.escouade.*` **seulement** | non : le chef signe seul après sa revue |
  | Tiers et révocation (`third-party.pub`, créée par l'utilisateur) | tout autre plugin, et la liste de révocation | oui, demandé par minisign à chaque signature, jamais gardé |
  | Secours (`backup.pub`, hors ligne) | tout | oui |

- **Un sceau hors de son rôle est refusé, avec sa raison**, par l'app (installation, mise à jour, amorce, chaque lecture d'un plugin installé : « … signée par la clé … de la première main d'Escouade, qui ne scelle que les plugins dev.escouade.* : rien n'est installé »), par le store (au dépôt de la signature) et par l'outillage (avant tout envoi). La clé des tiers ne scelle pas non plus `dev.escouade.*`.
- **Un sceau ne compte au store que par une clé qu'il a encore** (`store/keys/`, avec un rôle qui couvre l'identifiant) et que la liste de révocation ne retire pas : catalogue, pages, file de revue et signature servie (404 sinon). Ôter une clé de `store/keys/` ne suffit pas pour les apps, qui embarquent leurs clés : la retirer, c'est aussi l'ajouter à `keys_revoked` (`revoke-key`, signé par la clé de secours), puis la sortir de `STORE_KEYS` dans une version de l'app.
- **Les sceaux d'avant restent valides** : la clé actuelle est devenue celle de la première main, et ses 119 sceaux publiés sont tous `dev.escouade.*`.
- **Tant que la clé des tiers n'est pas créée et embarquée**, un tiers ne se scelle que par la clé de secours. Elle se crée sur le poste de l'utilisateur par `npm run plugin-review -- create-key third-party` (minisign demande deux fois le mot de passe ; la secrète dans `~/.escouade-signing/third-party.key`, la publique dans `store/keys/third-party.pub` ; une clé déjà là n'est jamais remplacée, une clé sans mot de passe est retirée), puis le chef commite le `.pub` et sa ligne de `STORE_KEYS`.
- `npm run plugin-review -- sign <id>@<version>` choisit la clé par l'identifiant (`store.key` pour `dev.escouade.*`, `third-party.key` sinon), refuse une clé des tiers sans mot de passe avant de lancer minisign, signe le `version.json` relu (commentaire `escouade-verified-v1 <id>@<version> <date>`), vérifie localement avec les clés et leurs rôles, dépose avec le résumé public fr/en. Le mot de passe va du terminal à minisign : le script ne le lit ni ne le garde.
- `sign` refuse une version dont la revue a relevé un bloqueur ; pour un plugin `run.js`, une recompilation qui n'a pas été faite ou n'a pas donné la même empreinte en est un. `sign` relit aussi le `wasm` du `version.json` servi et refuse si la revue n'a pas recompilé ce module-là : la signature couvre `version.json`, donc le module.
- Le store vérifie avec ses clés publiques et leurs rôles avant d'accepter ; refuse une version avec un binaire non attesté ou désactivée. La version devient `verified` au catalogue, sa page montre « Relu par Escouade le … », « La revue est faite par un agent d'IA d'Escouade, puis la version est signée par la clé … (son id) » et le résumé, l'auteur est prévenu.
- **Chaque sceau dit sa clé** : son `.minisig` la nomme ; le catalogue la donne (`review.key` : `id` et `role`) ; la page du plugin sur le store (« Signée par la clé des plugins d'Escouade » et l'id) et la vue Plugins de l'app l'écrivent.

## La révocation et le retrait d'urgence
- `npm run plugin-review -- revoke|lift|revoke-key` : liste signée sur le poste par la clé des tiers et de la révocation (minisign demande son mot de passe ; `revoke-key` par la clé de secours), `serial` + 1, vérifiée avant dépôt.
- **La clé de la première main ne signe plus de liste** (ESC-592) : l'app, le store et la copie sur escouade.dev refusent une liste d'elle, sauf la seule qu'elle a signée avant (nº 1 du 2026-11-07, vide), désignée par l'empreinte de ses octets. Une app d'avant la 2.2.6 ne croit que la première main et le secours : un retrait d'urgence qui doit l'atteindre se signe par la clé de secours.
- `disable` sort la version du catalogue (fichiers en 410) ; `unverify` retire le sceau ; l'auteur est prévenu par e-mail sauf `--quiet`.
- **`--quiet` ne coupe que l'e-mail à l'auteur** (quand le prévenir aiderait un attaquant) : l'entrée part quand même dans le salon des admins et dans le salon public fr et en (ESC-302). La liste de révocation est publique de toute façon (`/api/v1/revocations.json`).

## Les annonces
- Chaque version à revoir, signalement, nom trop proche, étiquette déplacée, retrait et révocation part aussi dans le salon privé des admins sur Discord. Pour une entrée de la liste, ce salon dit si l'auteur a été prévenu (« Auteur : prévenu » ou « non prévenu (--quiet) »).
- Les badges et chaque nouvelle entrée de la liste partent dans le salon public fr et en, avec la raison publique de l'entrée dans la langue du salon : « Plugin retiré » / « Plugin taken off » pour `disable`, « Badge retiré » / « Badge withdrawn » pour `unverify`, avec ou sans `--quiet`. Une entrée déjà dans la liste précédente n'est pas annoncée de nouveau. Voir « Les annonces du store sur Discord », `docs/STORE.md` §4.7.

## La première main avant sa release (ESC-343)
- `escouade-plugin validate`, `test` et `dev` prennent `--escouade <version>` : le plugin est joué comme cette version d'Escouade. La plage `escouade` du manifeste se contrôle contre elle, et c'est elle que le plugin voit dans `initialize`. Sans l'option, c'est la version de l'outil. `dev` contrôle désormais la plage, comme `test`. Le rapport JSON du banc nomme la version jouée (`escouade`).
- La revue locale joue la première main (`--first-party`) comme la version en développement : `NEXT` de `website/app/data/site.ts`, complété en `x.y.0`. Elle peut ainsi passer le banc et être signée avant que cette version existe. Un tiers est toujours joué comme l'outil du poste : `--escouade` ne part jamais sans `--first-party`.
- Le rapport dit la version jouée : « Joué comme Escouade 2.2.0, la version en développement » ou « la version de l'outil du poste ».
- La recompilation ne change pas : elle se fait avec le compilateur que nomme `version.json`, sinon `sign` refuse.
- Un `escouade-plugin` construit sans `escouade-js`, ou avec un autre que celui de `version.json` : la revue récupère le bon de la CI de main (artefact `escouade-js`, gardé 7 jours, par `gh run download`) dans `src-tauri/escouade-js/target/`. Elle ne garde que le fichier à l'empreinte de `version.json`. Le rapport dit ce qui reste à faire : `cargo build`, puis relancer la revue. Sans `gh` ou sans artefact, il dit comment l'obtenir à la main.

## La revue locale d'un plugin `run.wasm` (ESC-337)
- La revue télécharge le module et le vérifie comme pour un `run.js`, puis **recompile les sources de l'archive** : `escouade-plugin fetch` puis `build`, avec le `compiler` de `version.json` (`rust`, `target`, `canon`, `lock`).
- **La première main** (`dev.escouade.*` du dépôt de l'app) compile sur le poste, par l'`escouade-plugin` du poste.
- **Un tiers ne compile jamais sur le poste nu.** Son `build.rs` et ses macros sont du code natif, et un `include_bytes!` d'un chemin absolu ferait entrer un fichier du poste dans le module. Il compile dans des conteneurs neufs qui ne voient ni `HOME`, ni `~/.escouade-signing`, ni le dépôt : seulement les fichiers réguliers de l'archive et l'`escouade-plugin` Linux (`ESCOUADE_PLUGIN_LINUX`), en lecture seule. Aucun dossier du poste ne leur est ouvert en écriture.
- Les étapes sont celles du store, en quatre conteneurs : préparer les volumes (sans le plugin), `fetch` avec réseau (rien du plugin ne s'exécute), `build` sans réseau (les outils en lecture seule), lire le module. Les outils et les crates restent dans un volume d'une revue à l'autre ; le reste est retiré.
- **La même empreinte** : le rapport dit « Recompilé dans un conteneur sans réseau », ou « ici » pour la première main. **Une autre empreinte, ou un autre `lock`** : code 1, verdict « Refuser ». **Pas de recompilation** (pas de moteur de conteneur, pas de binaire Linux, un autre `rust`, `target` ou `canon`, des sources refusées, un conteneur tué) : la revue continue, et le verdict proposé est « Demander des changements ».
- `sign` traite un `run.wasm` comme un `run.js` : sans recompilation à la même empreinte, il refuse.
- **Le banc** joue le module publié dans l'hôte WASM, hors ligne, sans conteneur, comme pour un `run.js`.
- **Les pistes de Rust** s'ajoutent aux autres : `build.rs` et macros procédurales ; `unsafe`, `extern`, `#[link]`, `#[no_mangle]`, `asm!`, `transmute` ; `include_bytes!`, `include_str!`, `include!` et `#[path]` vers un chemin absolu, qui sort du dossier ou calculé ; `env!` ; les imports du module, hors de `wasi_snapshot_preview1` et `escouade.call`, et les méthodes `net/*`, `ws/*`, `fs/*`, `proc/*` écrites dans le module, comparées à `permissions.network`, `files` et `commands` ; le `Cargo.lock` paquet par paquet (source, somme, liste fermée `rust_native.json`) et son diff avec la version d'avant ; le code illisible.
- La lecture (`/review-plugin`) part de `Cargo.toml` et de `src/` : la recompilation à la même empreinte prouve que ces sources sont ce qui tourne.

## La première main passe par une commande du chef (ESC-353)
Ceci précise « ni publier ni supprimer » du jeton d'administration : il ouvre aussi, sur `/mcp`, les trois outils de cette commande (*Le serveur MCP du store*), et toujours rien qui supprime.

- `npm run plugins:publish -- [--changed] [<court>…]` fait passer les plugins `dev.escouade.*` de `plugins/` au store, l'un après l'autre. C'est le chef qui la lance, jamais l'agent d'un ticket. `--changed` prend tout dossier dont la version n'est pas signée au store, sauf une version `0.0.0`, pas encore portée ; en nommer une est refusé.
- **Avant tout** : un arbre sale, ou un commit qui n'est pas sur `origin/main`, est refusé, et rien n'est fait (code 2).
- **Pour chaque plugin, dans l'ordre** : l'étiquette `plugins/<court>/vX.Y.Z` sur ce commit, poussée ; la soumission ; les contrôles ; la publication, non vérifiée, en demandant la revue, avec les `store.categories` du manifeste pour une première version ; la revue locale ; puis `report` et `sign` (par la clé de la première main, la seule que ces identifiants prennent).
- **La publication vient avant la revue**, comme pour tout plugin : le store ne sert à la revue et ne signe qu'une version publiée. L'app ne prend aucun `dev.escouade.*` sans signature. Une version publiée et pas encore signée se voit au store avec « En revue », et ne s'installe pas.
- **Elle s'arrête** (code 1, avec sa raison et ce qu'il reste à faire) au premier contrôle rouge, à une version retenue, à la limite de soumissions, à un rapport sans la ligne `**Verdict final : Vérifier**`, ou à un autre verdict. Dans ces deux derniers cas, rien n'est déposé ni signé. La commande n'écrit jamais ce verdict : c'est celui de la lecture (`/review-plugin`). Une proposition du script n'en tient pas lieu.
- **Elle reprend là** sans rien garder à elle : ce qui est au catalogue n'est ni étiqueté ni soumis de nouveau, un rapport présent n'est pas récrit, une version signée n'est pas refaite.
- **Elle ne lit jamais la clé** : `sign` reste `npm run plugin-review -- sign`, dans son propre process. Aucun secret dans son journal.
- Le verdict se lit dans la dernière section « Constats de la revue » : un titre identique cité d'un plugin, plus haut dans le rapport, ne décide de rien.

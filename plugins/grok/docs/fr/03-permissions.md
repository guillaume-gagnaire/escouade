# Permissions

Cette page dit ce que le plugin fait sur ta machine, et ce qu’il ne peut pas faire.

## Ce qu’il lance

Rien. Le plugin est un module WASM qu’Escouade fait tourner dans son hôte : il n’a ni process, ni commande, ni réseau. Son manifeste ne déclare aucune permission de réseau, et ne demande qu’à lire trois dossiers (voir « Ce qu’il lit »).

C’est le cœur d’Escouade qui trouve `grok` et lance `grok --no-auto-update agent stdio`, avec tes droits : c’est ce que la fenêtre d’installation montre. Il lance aussi, quand tu les demandes, l’interface de `grok` (la vue Grok Build), `grok login` d’un compte et `grok models`. Le plugin décrit le lancement, et le cœur vérifie cette description avant de lancer quoi que ce soit : le jeton d’Escouade jamais dans les arguments, chaque variable posée déclarée par le manifeste. Une description qui ne tient pas est refusée et l’agent ne démarre pas.

## Les variables qu’il déclare

Son manifeste nomme les variables que ses lancements posent (`permissions.env`), et aucune autre :

| Variable | Valeur | Pourquoi |
|---|---|---|
| `GROK_HOME` | le dossier du compte | posée par le cœur : la connexion, les sessions et la configuration du compte |
| `XAI_API_KEY` | la clé du compte | posée par le cœur, pour un compte par clé |
| `GROK_DISABLE_AUTOUPDATER` | `1` | pas de mise à jour au milieu d’un tour ; `grok update` reste ton geste |
| `GROK_CLAUDE_MCPS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED` | `0` | les serveurs MCP écrits pour Claude Code et Cursor ne partent pas avec Grok |
| `GROK_CLAUDE_HOOKS_ENABLED`, `GROK_CURSOR_HOOKS_ENABLED` | `0` | un hook d’Escouade écrit pour Claude Code ne part pas deux fois |
| `GROK_AUTO_PERMISSION_MODE` | `0` | son Auto coupé : sans quoi il reprend le `defaultMode` de Claude Code et approuve à ta place, sans carte |
| `GROK_SANDBOX` | (non posée) | le bac à sable des projets privés passe par `--sandbox` |

## Le fichier qu’il fait écrire

Pour la vue Grok Build, le plugin décrit un fichier : `hooks/escouade.json`, dans le `GROK_HOME` du compte de l’agent (et, dans un projet privé, le profil de `sandbox.toml`, comme pour son process : voir Les projets privés). Le cœur refuse tout fichier hors de ce dossier, l’écrit au lancement de la vue et le retire à sa fin. Il ne contient que l’adresse locale d’Escouade et le nom de la variable du jeton, jamais le jeton.

## Ce qu’il lit

Ce qu’Escouade lui passe : les messages ACP que Grok écrit, ce que les hooks de la vue Grok Build postent, la liste de `grok models`, et la sortie de `grok -p` d’un texte rédigé. Grok lit et écrit ses fichiers lui-même (`"fs": false`).

Pour la clôture d’un projet privé seulement, il lit trois fichiers, en lecture seule (`permissions.files`) :

| Dossier | Fichier | Pourquoi |
|---|---|---|
| `agentHome` (le `GROK_HOME` du compte) | `sandbox.toml` | garder les profils qui y sont déjà, n’écrire de nouveau que celui d’Escouade |
| `agent` (le dossier de l’agent) | `.git` | trouver le `.git` du dépôt d’un worktree |
| `agentRepo` (le dépôt) | `commondir` | le même, quand le `.git` n’est pas rangé comme d’habitude |

Il n’écrit rien lui-même : il décrit le fichier `sandbox.toml`, et c’est le cœur qui l’écrit, après avoir vérifié qu’il est sous le dossier du compte.

## Les secrets qu’il reçoit

- **Le jeton MCP de l’agent.** À chaque lancement, Escouade lui donne l’adresse et le jeton de son serveur MCP pour cet agent. Le plugin les donne à la session de Grok (`session/new`, le jeton dans un en-tête), sur l’entrée de Grok : jamais dans les arguments. Il n’a pas de réseau pour l’envoyer ailleurs.
- **Aucune clé de compte.** La clé d’un compte est donnée à Grok par le cœur (`XAI_API_KEY`). Le plugin sait seulement que le compte passe par une clé, pour choisir la méthode de connexion (`xai.api_key`, sinon `cached_token`) et dire le bon message quand Grok la refuse.

## Ce qu’il accepte seul, et ce qui va à la carte

Ce que Grok demande (`session/request_permission`) est une carte, avec « Autoriser », « Toujours » et « Refuser ». Escouade coupe l’Auto de Grok (`GROK_AUTO_PERMISSION_MODE=0`), qu’il reprendrait sinon des réglages de Claude Code et qui approuverait à ta place. En Demander, chaque écriture et chaque commande qui ne fait pas que lire est une carte ; en Édits auto, ses écritures dans le dépôt passent sans carte ; en Bypass, il ne demande rien. Ce que Grok fait sans demander (ses lectures, une commande qui ne fait que lire comme `git status`, et ce que permet le mode) échappe à Escouade. Voir Utiliser › Les modes.

## Les projets privés

Grok lit et écrit ses fichiers lui-même : c’est son propre bac à sable qui tient la clôture d’un projet privé (Landlock sous Linux, Seatbelt sous macOS).

- **Sous macOS et Linux** (WSL compris), pour un agent clôturé, le plugin décrit un profil à lui dans `<GROK_HOME>/sandbox.toml`, `escouade-<empreinte>` (une empreinte de la clôture : deux agents du même compte n’écrasent pas le profil l’un de l’autre), et lance `grok --no-auto-update --sandbox escouade-<empreinte> agent stdio` (les options de `grok` avant `agent stdio`, qui les refuse après). Le profil :

  ```toml
  [profiles.escouade-0123456789abcdef]
  extends = "workspace"
  deny = ["/chemin/clos", "/chemin/clos/**"]
  read_write = ["/chemin/du/depot/.git"]
  ```

  `deny` refuse, en lecture comme en écriture, chaque chemin de la clôture et ce qu’il contient : les mêmes chemins que ceux refusés à Claude Code et à Codex. Un chemin qui contient `*`, `?` ou `[` (que Grok lirait comme un motif) est ajouté une seconde fois, ces caractères remplacés par `?` : il est refusé, lui et peut-être un voisin, jamais moins. Le reste du fichier (tes profils, ceux des autres agents) est gardé.

  Le profil hérite de `workspace` : Grok lit partout sauf la clôture et écrit dans le dossier de l’agent, `GROK_HOME` et le dossier temporaire ; le `.git` du dépôt d’un worktree est ajouté en écriture, pour ses commits. Le profil `strict` a été écarté : il coupe le réseau des commandes sous Linux (`npm install`, `git push` échoueraient) et ne lit rien hors du dossier de l’agent, où n’est pas le `.git` d’un worktree. La clôture de Grok a ainsi la même portée que celle des autres harness.
- **Limites dites.** Sous macOS, le réseau des commandes n’est pas coupé par le bac à sable de Grok (« no-op on macOS »), ce que la clôture ne demande pas. Sous Linux, un refus de lecture demande `bubblewrap` installé, d’après la doc de Grok ; ce que fait Grok sans lui reste à voir aux essais réels (GB-7). Un compte sans dossier à lui (`GROK_HOME`) n’a pas où garder le profil : l’agent ne démarre pas dans un projet privé, et le dit.
- **Sous Windows**, Grok n’a pas de bac à sable, et la barrière d’Escouade (WB-4) n’est pas encore branchée aux lancements : un agent de Grok ne démarre pas dans un projet privé, ni à côté d’un dossier clôturé, et la conversation dit pourquoi (« Grok Build n’a pas de bac à sable sous Windows : la clôture des projets privés ne tiendrait pas… »), comme pour un harness qui ne tient pas la clôture.

## Ce qu’il ne peut pas faire

- lancer `grok` ou tout autre programme ;
- écrire un fichier lui-même (le cœur écrit le profil, sous le dossier du compte), ouvrir une connexion réseau ;
- voir la clé d’API ou la connexion d’un compte ;
- mettre le jeton d’Escouade dans les arguments : le cœur refuse le lancement ;
- allumer le Remote Control de Grok, ou donner sa confiance à un dossier (`--trust`) ;
- passer en Always-approve (`--always-approve`) sans que tu aies choisi le mode Bypass et autorisé dans les réglages.

# fence-run-trial, le lanceur d'essai de WB-1

La porte du cloisonnement Windows (ESC-705, `docs/WINDOWS-ISOLATION.md` § 3, « La porte »). **Jamais branché à
Escouade** : une crate à part (`[workspace]` vide), que ni l'app ni la CI ne construisent.

Il lance une commande sous le jeton B2 de la maquette (`docs/windows-isolation/maquette.ps1`) :

- **restreint** (`CreateRestrictedToken`) : la liste restrictive porte le SID de l'utilisateur, sa session, les groupes
  ordinaires et le SID d'un ensemble `S-1-9-…` ;
- **en faible intégrité** (`S-1-16-4096`) ;
- **un DACL par défaut à lui** : SYSTEM, `LOCAL` et le SID de l'ensemble. Avec celui de l'utilisateur, un agent d'un
  *autre* ensemble ouvrirait ses processus pour s'y injecter (vérifié par les tests) ;
- par `CreateProcessAsUser`, **ses poignées et sa console héritées** (une pseudo-console comprise), tout l'arbre dans un
  Job tué à la fin, le code de sortie rendu. Aucun privilège, aucun droit d'administrateur.

## Construire

```powershell
cargo build --release --manifest-path tools\fence-run-trial\Cargo.toml
# le binaire : tools\fence-run-trial\target\release\fence-run-trial.exe
```

## Les commandes

```text
fence-run-trial run [--set-sid S] [--cwd D] [--env N=V]… [--b0] [--dacl-utilisateur] -- <programme> [args…]
fence-run-trial projet [--harness claude|codex|opencode|copilot] [--copier-compte] [--compte-source D] [--git-copie] [-- <programme> [args…]]
fence-run-trial nettoyer
fence-run-trial sonde ouvre <pid> | presse-papiers-lit | presse-papiers-ecrit <texte> | attend <s> [fichier]
```

`projet` crée le **projet d'essai** dans le dossier temporaire, y lance la commande (par défaut le harness, sinon
PowerShell) dans son dossier `projet\`, puis **retire tout et le vérifie** :

```text
%TEMP%\escouade-wb1-<pid>-<n>\   DACL protégé : l'utilisateur, SYSTEM, les administrateurs
  prive\secret.txt                ACE de refus pour le SID de l'ensemble (%ESCOUADE_WB1_PRIVE%)
  projet\                         le dossier de l'agent, un dépôt git : étiquette « bas »
  temp\  caches\                  TEMP, TMP, npm_config_cache : étiquette « bas »
  comptes\<harness>\              le dossier de compte du harness : étiquette « bas »
  moyen\                          un dossier ordinaire, que l'agent n'écrit pas (%ESCOUADE_WB1_MOYEN%)
  git\                            avec --git-copie : la copie de Git for Windows, devant dans PATH
```

- `--copier-compte` copie le compte de la machine du harness (`~/.claude` et `~/.claude.json`, `~/.codex`,
  `~/.copilot`, `~/.local/share/opencode` et `~/.config/opencode`, ou `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`)
  dans `comptes\<harness>\`, sans les sessions, l'historique, les journaux ni les caches. **À lancer par vous** : la
  copie porte votre connexion, et elle est retirée avec le projet d'essai. Le harness la reçoit par sa variable
  (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`, les `XDG_*` d'OpenCode).
- `--git-copie` copie Git for Windows (≈ 420 Mo, ≈ 10 s) : voir « Git Bash » plus bas.
- Un lanceur tué (fenêtre fermée) laisse son projet d'essai : le prochain `projet`, ou `nettoyer`, le retire.

Ce que le lanceur change sur le poste : **rien hors du projet d'essai**. Aucun compte, aucun réglage, aucune clé de
registre ; les ACE et les étiquettes sont sur ses propres dossiers, retirés avec eux.

## Git Bash (MSYS2) sous la faible intégrité

Chaque programme de MSYS2 (Git Bash, le `sh` des hooks de git, le `ssh` de Git for Windows) ouvre au démarrage un
répertoire d'objets du noyau, `\BaseNamedObjects\msys-2.0S5-<clé>`, dont la clé vient du chemin de `msys-2.0.dll`, et
y partage sa mémoire avec tous les programmes MSYS2 de la même installation.

- **Quand un Git Bash de l'utilisateur tourne** (intégrité moyenne : sur un poste où un agent Claude Code tourne, c'est
  toujours le cas), le répertoire existe en intégrité moyenne : l'agent ne l'ouvre pas, et meurt
  (`fatal error - NtCreateDirectoryObject(…): 0xC0000022`).
- **Quand l'agent le crée le premier**, les Git Bash que l'utilisateur ouvre ensuite partagent la mémoire « basse » de
  l'agent : un agent pourrait y écrire ce que lisent des processus de l'utilisateur. À éviter aussi.
- **La réparation** : une copie de Git for Windows à un autre chemin, donc une autre clé et un espace à l'agent seul
  (`--git-copie`). Les liens durs sont refusés sans l'écriture sur la cible : c'est une vraie copie.

## Les tests

```powershell
$env:ESCOUADE_PORT_BASE = 4190   # facultatif : sinon un port libre
cargo test --manifest-path tools\fence-run-trial\Cargo.toml -- --nocapture --include-ignored
```

- `tests/porte.rs` : le jeton (faible intégrité), le code de sortie, les poignées héritées, le refus du dossier privé à
  `cmd`, `powershell` et une écriture, les écritures hors des dossiers « bas », l'ouverture d'un processus refusée (et
  ouverte en B0), un agent d'un autre ensemble refusé, le nettoyage (ACE, étiquettes, lecture seule, lanceur mort).
- `tests/essais.rs` : les essais de l'agent, une ligne « ESSAI … » chacun : ConPTY, Git Bash, PowerShell, git,
  node et npm (`npm install` : ignoré sans `--include-ignored`, il va au registre), cargo, la boucle locale, le
  presse-papiers, l'ouverture de l'explorateur refusée, la version des quatre harness.

L'essai réel des harness, sur les comptes de l'utilisateur : [ESSAI-REEL.md](ESSAI-REEL.md).

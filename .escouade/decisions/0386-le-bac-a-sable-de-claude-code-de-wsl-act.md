---
number: 386
id: "le-bac-a-sable-de-claude-code-de-wsl-act"
title: "Le bac à sable de Claude Code de WSL, activé et fermé par Escouade pour un agent clôturé"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-710"
pages: ["harness/claude-code-wsl","projets/projets-prives","projets/cloisonnement-windows"]
tickets: ["ESC-710"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"harness/claude-code-wsl","added":33,"removed":3},{"page":"projets/projets-prives","added":10,"removed":2},{"page":"projets/cloisonnement-windows","added":6,"removed":4}]
accepted_at: "2026-11-28T22:26:20+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

W6 (décision 354, choisie le 2026-11-27) : pour un agent clôturé dont le Claude Code tourne dans WSL, Escouade active son bac à sable et vérifie que l'interop ne le contourne pas. Il restait à dire comment, et quoi faire quand le bac à sable manque. L'essai d'ESC-710 (distribution WSL temporaire, sandbox-runtime 0.0.83, Claude Code 2.1.332) montre que le filtre des sockets du bac à sable ferme l'interop (cmd.exe et powershell.exe échouent), et que `allowAllUnixSockets: true` la rouvre : cmd.exe lit alors le fichier refusé.

## Décision

Le fichier --settings d'un agent clôturé de WSL porte `sandbox.enabled: true`, `failIfUnavailable: true` (pas de démarrage sans bac à sable), `allowUnsandboxedCommands: false` (pas de repli hors de lui), `enableWeakerNestedSandbox: false`, `network.allowAllUnixSockets: false` (l'interop reste fermée), `filesystem.denyRead` en Linux, `filesystem.allowWrite` du `.git` du dépôt d'un worktree (ses commits) et `filesystem.denyWrite` des chemins refusés plus les `hooks`, la `config` de ce `.git` et le `config.worktree` du worktree (git de Windows les lancerait hors du bac à sable). Rien pour un agent non clôturé, ni pour un Claude Code de Windows natif, de macOS ou de Linux. La conversation le dit une fois (et quand il cesse), « Ses fichiers » a une ligne « Claude Code (WSL) », Barrière. Aucun réglage de la distribution n'est touché. Pourquoi : la sécurité d'abord ; un bac à sable qui manquerait, ou qu'une commande quitterait, laisserait le denyRead sans valeur, donc mieux vaut refuser le démarrage en le disant.

## Conséquences

Un agent clôturé de WSL sans bubblewrap ou socat dans sa distribution ne démarre plus (Claude Code le dit) ; ses commandes perdent le réseau hors des domaines permis, les sockets Unix (Docker, ssh-agent), l'écriture hors de son dossier et du .git (caches de npm, cargo), et un serveur qu'il lance n'est joignable que du bac à sable. Le serveur MCP d'Escouade, joint par Claude Code lui-même, n'en est pas touché (réseau miroir seulement, comme avant). Limites dites : `excludedCommands` de l'utilisateur garde ses commandes hors du bac à sable ; l'aide seccomp absente désactive le filtre des sockets sans que `claude sandbox status` le dise ; essai fait sans tour de Claude Code connecté.

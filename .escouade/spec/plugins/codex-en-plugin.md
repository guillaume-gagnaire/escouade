---
title: "Codex en plugin"
subject: "plugins"
sources: ["docs/PLUGINS-DESIGN.md §4 (INT-10.4)","docs/TODO-2.2.md, INT-10.1 à 10.5","Ticket ESC-225","plugins/codex/README.en.md"]
tickets: ["ESC-225","ESC-346","ESC-352","ESC-369","ESC-896"]
decisions: []
compared: null
---

# Codex en plugin

La conversation des agents de Codex passe par le plugin de première main `dev.escouade.codex` (INT-10.4) : un process (`escouade-plugins codex`, sa crate `escouade-plugin-codex` dans `plugins/codex/`), livré et signé avec l'app, au registre des plugins livrés et sur le store (sa page pointe vers ce dossier). Pour l'utilisateur, rien ne change : mêmes agents, mêmes modes, même coût estimé, même vue terminal.

Codex n'est pas un harness ACP : il garde son client propre, `codex app-server` en JSON-RPC, une ligne par message.

## Ce que fait le plugin

- Il décrit le lancement (`app-server`, l'outil de plan, les profils de permissions d'un projet privé, le serveur d'Escouade par `-c`, son jeton dans une variable) ; le cœur trouve `codex`, vérifie la description et le lance, chaque compte dans son `CODEX_HOME`.
- Il ouvre le fil par le protocole (nouveau, repris ou copié), lit les modèles du compte, toutes pages, puis dit que l'agent est prêt.
- Ce que Codex écrit lui arrive et repart en éléments de la conversation : raisonnements et textes au fil de l'écriture, outils sous les noms de Claude Code avec leur diff, cartes de permission, questions, plan du mode Plan et son approbation, tâches, sous-agents, jauge de contexte, quota, fin de tour.
- Il glisse un message dans le tour en cours et prend le modèle, l'effort et le mode au tour suivant, comme Codex le demande.
- Il accepte sans carte `git add` et `git commit` du worktree de l'agent, en « Accepter les modifications » et « Auto », par les mêmes règles qu'avant.
- Il estime le coût d'un tour : la grille publique d'OpenAI est dans sa crate.

## La configuration des autres agents n'est pas gardée (ESC-896)

Codex demande avant d'écrire dans `.git`, `.codex` et `.agents`, que son bac à sable protège. Les autres dossiers de configuration d'un agent (`.claude`, `.gemini`, `.vibe`, `.cursor`, `.opencode`, `.husky`, `.githooks`, `.mcp.json`, `.goose*`) s'écrivent sans carte, à la différence des autres harness : une écriture permise par le bac à sable n'est demandée à personne, donc le plugin ne la voit qu'une fois faite.

Un profil de permissions peut les mettre en lecture seule, et l'écriture demande alors. Essayé sur Codex 0.163.0 et 0.177.4 sous Windows, il n'est pas posé : Codex crée au lancement chaque chemin protégé qui manque, en dossier vide, `.mcp.json` et `.goosehints` compris, dans le dossier de l'agent ; une écriture acceptée de `.mcp.json` échoue ensuite. Il ne protège que la racine, pas un sous-dossier. Ne protéger que les dossiers déjà là au lancement n'a pas ce défaut ; c'est la piste à suivre, pas faite. Linux et macOS n'ont pas été essayés.

## Ce qui reste au cœur

Le moteur `Codex` du registre garde ce qui n'est pas la conversation : ses capacités et le sens de ses modes, les comptes et leur connexion, le quota et les modèles d'un compte sans agent (un app-server à lui, lancé puis arrêté), les textes rédigés (`codex exec`), la vue terminal et la confiance de ses hooks, le serveur MCP d'Escouade.

**La vue Codex passe par le module** (`view/translate`, ESC-352) : le cœur lit le rollout et passe ses lignes au plugin, qui les traduit comme les messages d'un process. Voir *Le contrat des harness en process*. Plugin coupé, le terminal marche et la conversation dit qu'elle ne le suit plus.

## Un arrêt se dit

Coupé pour l'app ou pas chargé, un agent de Codex dit au lancement « Le plugin Codex (dev.escouade.codex) est coupé ou n'est pas chargé : rallume-le dans la vue Plugins… » et garde sa session ; rallumé, il reprend. Un plugin qui plante pendant un tour est relancé comme tout plugin de harness : les demandes en attente restent répondables par leur id, et ce qui se traduisait peut être perdu (INT-9).

## Un module, plus un process (ESC-346)

Le plugin est un module (`run.wasm`), en version `2.2.0`, et n'a plus d'entrée `escouade-plugins codex`. Ce qui précède reste vrai pour la conversation, à deux points près : `git add` et `git commit` sont jugés par Escouade (`fs/gitProtected`, racine `agentRepo`), et `config.toml` se lit par l'hôte (racine `agentHome`). Voir *Tous les plugins en WASM*.

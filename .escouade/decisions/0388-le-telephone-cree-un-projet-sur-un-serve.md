---
number: 388
id: "le-telephone-cree-un-projet-sur-un-serve"
title: "Le téléphone crée un projet sur un serveur et un agent, le clonage suivi et jamais Bypass (MO-10)"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-574"
pages: ["a-distance/app-mobile","a-distance/api-distante"]
tickets: ["ESC-574"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/app-mobile","added":13,"removed":0},{"page":"a-distance/api-distante","added":2,"removed":0}]
accepted_at: "2026-11-29T00:49:28+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

M16 (décision 232) a tranché que le téléphone crée un projet sur un espace serveur (cloné ou un dossier du serveur), un agent avec son premier message et un ticket dicté. Le client de bureau clonait par `clone_repo`, un appel qui attend la fin du clone sans rien dire de sa progression : un téléphone qui passe en arrière-plan aurait perdu le clone et son résultat. `create_agent` ne connaît pas le téléphone : il prenait le mode du compte, Bypass compris, et le terminal quand le poste ouvre ses agents dans le terminal.

## Décision

1. Le clonage depuis un client se fait en arrière-plan sur le serveur (`clone_start`) : sa progression (la part faite, pondérée par phase de git, les octets reçus, la ligne de git) est poussée sur un canal au client qui l'a lancé et gardée par le cœur (les 20 derniers, un jour après leur fin) pour qui revient (`clone_jobs`) ; prêt, le cœur fait lui-même le projet du dossier, pour qu'un téléphone fermé ne le perde pas. `clone_repo` reste tel quel pour le bureau.
2. La portée « téléphone » gagne `fs_browse`, `clone_start`, `clone_jobs`, `folder_project` (un dossier du serveur fait projet, plus étroit que `create_project` : ni premier agent, ni historique choisi), `agent_habits` et `agent_launch` ; `create_project`, `create_agent` et `clone_repo` restent d'un poste.
3. Un agent fait depuis le téléphone (`AgentOptions::from_phone`) n'est jamais en Bypass : demandé, il est refusé ; venu du compte, il devient « Demander » ; un harness qui ne tourne qu'en Bypass est refusé. Il est dans sa conversation, jamais un terminal, pour que ses autorisations reviennent au téléphone. « Lancer l'agent » passe par le verrou du système (M3).
4. Sans MO-6, « prêt » est dit dans l'app : l'écran, ou une bande en haut de l'onglet quand l'écran est fermé.

## Conséquences

Un nouveau module du cœur (`clones.rs`) et un clone suivi (`team_projects::clone_followed`, git `--progress`) ; `serverfolders::checked` partagé par les deux clones ; le choix du mode d'un nouvel agent factorisé (`new_agent_mode`). Six commandes de plus pour un téléphone : un jeton de téléphone volé peut cloner sur le serveur, en faire un projet et lancer un agent qui demande ses permissions (jamais en Bypass) ; il ne lit toujours ni fichier, ni terminal, ni secret (`fs_browse` ne liste que des dossiers). L'essai réel sur le VPS reste à l'utilisateur. MO-6 ajoutera la notification « prêt ».

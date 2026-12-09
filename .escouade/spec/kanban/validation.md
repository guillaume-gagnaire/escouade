---
title: "Validation"
subject: "Kanban"
sources: ["docs/SPEC.md","Ticket ESC-552 (constat du 2026-11-20 : ESC-531, ticket de la 2.2, validé dans release/2.3)"]
tickets: ["ESC-143","ESC-259","ESC-263","ESC-59","ESC-61","ESC-552","ESC-70"]
decisions: [58,227]
compared: null
---

## Ce que c'est

Valider un ticket « À tester » termine son travail. Escouade lance les tests, commite ce qui reste, puis merge, ouvre une pull request, pousse ou ne fait rien, selon l'action choisie. Le worktree et l'agent sont ensuite rangés, sans jamais perdre de travail. « Renvoyer » rend plutôt le ticket à son agent.

## Comportement

### Les actions

« Valider et merger », « Valider + PR », « Valider et pousser », « Valider ».

### Les étapes

1. La validation est refusée tant que l'agent travaille : ses fichiers seraient commités en cours d'écriture.
2. Les lancements de test de l'agent s'arrêtent ; aucun ne part tant que le ticket est en validation.
   Si son travail est déjà dans la cible (versé à la main, en squash par exemple), même quand sa branche est en retard, le ticket passe aussitôt « Terminé » avec « ✓ Déjà dans <cible> » : ni tests, ni commit, ni merge, PR ou push, ni message à l'agent ; il est rangé comme après un merge. C'est le cas quand le worktree n'a rien à commiter, que la branche a des commits à elle et que sa fusion à blanc dans la cible ne change rien, ou ne bute que sur des lignes que la branche ajoute et que la cible a déjà, dans leur ordre (une entrée de CHANGELOG suivie d'autres). Tout autre apport ou conflit suit les étapes ci-dessous.
3. Les tests, facultatifs : la commande du Kanban, 20 min au plus, avec `ESCOUADE_PORT_BASE` défini. En échec, le ticket repart chez son agent avec les 80 dernières lignes.
4. Aucune décision n'est plus acceptée ni numérotée (2.3, voir *Décisions*) : le pourquoi du ticket se lit avant, dans « Ce qui change » (voir *Ce qui change*).
5. Les modifications restantes sont commitées. Le message suit Conventional Commits et porte la clé ; il est écrit par le modèle des textes rédigés (voir *Langues*), `feat: <titre> [<clé>]` à défaut. Les fichiers copiés en sont exclus.
6. Sans aucun commit de plus que la cible (aucune modification, ou des modifications défaites), le ticket passe « Terminé » avec « ∅ Aucune modification », sans merge, PR ni push.
7. Refus si un fichier copié du projet est commité dans la branche : « … est commité dans la branche », ou « … est dans l'historique de la branche » s'il en a été retiré depuis.
8. Puis, selon l'action : le merge (merge commit, squash ou rebase ; dans le dossier du projet si la cible y est extraite, sinon dans un worktree temporaire), la PR, le push, ou rien.

En cas de conflit, selon le réglage : me demander (« L'agent résout » / « Annuler »), l'agent résout, ou annuler.

### La pull request d'un ticket

- La branche du ticket est poussée, puis sa PR s'ouvre par l'API de l'hébergeur de son dépôt distant (GitHub, GitLab, Bitbucket Cloud, Gitea / Forgejo, Azure DevOps), avec le compte connecté pour son instance (voir *Hébergeurs de code*). `gh` n'est plus nécessaire : il reste une source de jeton du compte GitHub.
- Le mot de l'hébergeur : « MR » (merge request) sur GitLab, « PR » ailleurs, sur la carte, l'issue et les messages.
- Titre : le message de commit. Corps : la description, l'avancement et les critères en cases à cocher.
- En brouillon selon le réglage : le champ `draft` de GitHub et de Bitbucket, « Draft: » devant le titre sur GitLab, « WIP: » sur Gitea, `isDraft` sur Azure.
- Les relecteurs et les étiquettes par défaut du Kanban lui sont donnés (Bitbucket n'a pas d'étiquettes ; un relecteur que l'hébergeur refuse n'empêche pas la PR).
- Lien vers l'issue d'origine : un ticket importé d'une issue GitHub ou GitLab du même dépôt fait finir le corps par « Closes #n » ; un ticket venu d'Azure Boards est lié à son élément de travail (« Fixes AB#n » sur GitHub) ; la clé Jira ou Linear est dans le titre.
- Ouverte, le ticket passe « En revue » et la suit jusqu'au merge (voir *En revue*).
- Sans compte pour l'hébergeur, ou quand il refuse, la page de création de l'hébergeur s'ouvre dans le navigateur, remplie : `/compare/` de GitHub et de Gitea (titre et corps), `merge_requests/new` de GitLab (titre et description), `pull-requests/new` de Bitbucket, `pullrequestcreate` d'Azure Repos. L'issue dit « ⇡ <branche> poussée · PR à finaliser » et le ticket passe « Terminé ».
- Chez un hébergeur inconnu : le push seul (« PR à ouvrir sur ton hébergeur »).
- D'un projet à plusieurs dépôts, une PR par dépôt changé ; le ticket passe « Terminé » (voir *Projet à plusieurs dépôts*).

### Après la validation

- Avec une branche fixe des docs, la spec et les décisions que son agent a écrites y sont versées maintenant, jamais avant. Après un merge qui a modifié quelque chose, les pages qu'il touche sont comparées au code en arrière-plan (voir *Spec tenue à jour*).
- Une fois le ticket validé (merge, PR, push ou aucune modification), son worktree est supprimé après les commandes de démontage du projet, selon le réglage (ci-dessous). Une PR ouverte ne le garde pas : il sera recréé depuis la branche quand l'agent devra corriger.
- Sa branche part avec lui après un merge, ou quand il n'y avait aucune modification. Poussée ou proposée en PR, elle reste ; mergée ensuite sur l'hébergeur, elle part (voir *En revue*). Une branche reprise, qui existait avant le ticket, est celle de l'utilisateur : elle n'est jamais supprimée, quel que soit le réglage et quoi que devienne le ticket.
- Si le worktree ne peut être supprimé, l'issue finit par « · worktree gardé ».
- L'agent est archivé. Avec « Valider », qui laisse la branche en l'état, il ne l'est que quand son worktree est supprimé.

### Les worktrees des tickets finis

- Le réglage « Supprimer le worktree d'un ticket terminé ou supprimé » est allumé par défaut. Éteint, worktrees et agents restent.
- Allumé, sont supprimés après les commandes de démontage du projet : le worktree d'un ticket terminé, quelle que soit l'action de validation ; ceux d'un ticket supprimé, dans n'importe quelle colonne ; et ceux des agents que le ticket a eus avant (renvoyé « À faire », repris par un autre).
- Jamais avec une perte. Un worktree est gardé :
  - s'il a des changements non commités (fichiers nouveaux compris, fichiers ignorés exclus) ;
  - si sa branche a des commits qui ne sont ni dans la branche cible (merge et squash compris) ni dans aucune autre branche locale ou distante (poussée, proposée en PR) ;
  - si git ne répond pas.
- C'est dit. « Valider » sans action ajoute à l'issue « · worktree gardé : 2 fichier(s) non commité(s) » (ou « … : 1 commit(s) ni mergé(s) ni poussé(s) ») et laisse l'agent tel quel. L'agent archivé d'un ticket supprimé le dit sur sa carte de la liste « Archivés », jusqu'à sa restauration. La confirmation de suppression d'un ticket en cours prévient.
- Un worktree supprimé emporte sa branche quand son travail est dans la cible (mergée ou vide). Poussée, proposée ou reprise, la branche reste, comme celle qu'un agent non archivé a encore.
- Un worktree qu'un autre agent non archivé utilise n'est jamais touché.
- Supprimer un ticket « Terminé » laissé en l'état archive aussi son agent.

### Renvoyer

« Renvoyer » rend le ticket au même agent, avec « Ce qui ne va pas ». Il est refusé lui aussi tant que l'agent travaille.

## Réglages

Dans l'onglet « Kanban » du projet : l'action après validation (« ⚙ Après validation : … » dans l'en-tête), la façon de merger (merge commit, squash ou rebase), la PR en brouillon, ses relecteurs et ses étiquettes par défaut (noms séparés par des virgules), la conduite en cas de conflit, la commande de tests, et « Supprimer le worktree d'un ticket terminé ou supprimé » (allumé par défaut).

Avec « Valider + PR », deux réglages de plus pour la suite de la revue (voir *En revue*) : « Répondre sous les fils corrigés » (éteint par défaut : rien ne se publie sous les fils sans lui, et aucun fil n'est jamais résolu par Escouade), et « Mise à jour de la branche » d'une PR en conflit avec sa cible (Merge par défaut, ou Rebase poussé avec `--force-with-lease`).

### La cible et la garde de la ligne (ESC-552)

- La cible d'une validation est celle du ticket, sinon celle du Kanban (voir *Tickets*) : le merge s'y fait, la PR la vise, l'issue la nomme (« ⤵ Mergé dans main · squash »).
- **Avant toute étape** d'une validation qui merge ou ouvre une PR (avant les tests, le commit et le merge), la branche du ticket doit descendre de sa cible. Elle n'en descend pas quand elle porte des commits que la cible n'a pas et qu'une autre branche, locale ou distante, a aussi : une branche partie de `main` porte les commits de `main` qui ne sont pas dans `release/2.3`. Ne comptent pas : la branche du ticket, la cible et leurs copies distantes, ni les branches des tickets et des agents (leurs préfixes). Le critère est dans la décision proposée par ESC-552.
- La validation s'arrête alors : le ticket reste « À tester », bloqué avec « « ticket/esc-531 » ne part pas de sa cible release/2.3 : elle porte 12 commits de main que release/2.3 n'a pas. Rien n'est fusionné : choisis la cible de ce ticket. » (« 1 commit » au singulier). Rien n'est fusionné, ni dans la cible ni dans la branche ; rien n'est dit à l'agent, qui n'est pas archivé ; la notification « bloqué » part comme pour un conflit.
- La carte offre « Choisir la cible de ce ticket » à la place de « L'agent résout » : un menu avec d'abord la branche d'où elle part (« Sa branche en part »), puis « Celle du Kanban (release/2.3) » et les autres branches locales (sans celles des tickets). Une cible choisie lève l'arrêt (`ticket_set_target`) ; « Valider » valide dedans, la garde jugée de nouveau.
- « L'agent résout » (et la conduite « l'agent résout » d'un conflit) ne fusionne jamais la cible dans une branche d'une autre ligne : refusé avec la même raison, l'agent n'est pas prévenu.
- Une validation qui pousse seulement, ou laisse en l'état, n'a pas de garde : elle ne touche pas la cible.
- D'un projet à plusieurs dépôts : ni cible par ticket ni garde, chaque dépôt garde sa base.

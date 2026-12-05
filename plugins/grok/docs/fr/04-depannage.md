# Dépannage

Les messages ci-dessous sont ceux qu’Escouade et le plugin affichent ; `{…}` est ce qui change d’une fois à l’autre.

## L’agent ne démarre pas

**« Grok Build introuvable. Installe-le ou indique son chemin dans les réglages. »**
Escouade n’a pas trouvé `grok`. Installe Grok Build (voir l’onglet Installer), ou donne le chemin de son exécutable dans Réglages › Comptes et harness.

**« Connecte ce compte : Grok Build n’ouvre pas la session de l’agent sans connexion, et il a refusé la connexion : {raison}. … »**
Grok demande une connexion (`authenticate`) et celle d’Escouade ne va pas : le dossier du compte n’est pas connecté (« Not signed in »), ou la clé est refusée. Connecte le dossier (`GROK_HOME=<dossier> grok login`), ou redonne la clé du compte, puis envoie un message.

**« Grok Build parle ACP {version}, Escouade ACP 1 : mets Grok Build à jour. »**
Grok parle une autre version d’ACP. `grok update`.

**« Le plugin Grok Build (dev.escouade.grok) est coupé ou n’est pas chargé »**, **« … n’est plus installé »**
Rallume-le ou installe-le de nouveau depuis la vue Plugins ; les conversations des agents sont gardées.

**Un agent de Grok dans un projet privé ne démarre pas**
Sous Windows, Grok n’a pas de bac à sable pour tenir la clôture : choisis un autre harness pour ce projet. Sous macOS et Linux, la conversation dit pourquoi : un compte sans dossier à lui (connecte-le dans Réglages › Comptes et harness), ou le bac à sable que Grok refuse (sous Linux, `bubblewrap` doit être installé pour refuser une lecture).

## Pendant un tour

**« La session Grok Build n’a pas pu être reprise : nouvelle session (contexte vidé) »**
Grok n’a pas retrouvé la session de l’agent. L’agent continue sur une session neuve ; Escouade lui redonne ses consignes et un résumé de ce qui a été fait.

**« Grok Build : {erreur} »**
Grok a fini le tour en erreur, ou refusé un réglage (le mode, le modèle, l’effort), avec ses propres mots. Lis-les ; si cela revient, signale-le avec la version de Grok Build (`grok --version`).

## Les textes rédigés

**« Grok Build n’a rien répondu »**, ou la première ligne de son erreur (« not signed in »…)
`grok -p` n’a pas rendu de réponse. Le plus souvent le compte n’est pas connecté : voir plus haut.

**« Grok Build a rendu une réponse vide ({raison}) »**
Grok a fini sans texte (un refus, une limite). Réessaie, ou choisis un autre harness dans Réglages › Agents › Textes rédigés.

## Le plugin

**« Le plugin de Grok Build a redémarré. »**
Escouade l’a relancé. L’agent garde sa session, son tour et les demandes qui attendent.

**« Le plugin de Grok Build s’est arrêté après {n} plantages »**
Après trois plantages en cinq minutes, Escouade ne le relance plus. Relance-le dans Réglages › Plugins, puis envoie un message. Son journal dit ce qui s’est passé.

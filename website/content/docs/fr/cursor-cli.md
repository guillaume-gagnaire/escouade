# Cursor CLI (ancien)

Cursor est devenu Grok Build. L’ancien Cursor CLI marche toujours dans Escouade : cette page dit ce qui change, le piège du changement de canal, et comment passer tes comptes et tes agents à Grok Build sans rien perdre.

## Ce qui change

Le 30 novembre 2026, SpaceXAI a annoncé que Cursor devient Grok Build : le produit du terminal est maintenant `grok`, servi dans Escouade par le plugin [Grok Build](grok-build). L’ancien CLI de Cursor, `agent`, existe encore et son script d’installation publie toujours des versions ; aucune date de fin n’est annoncée.

Dans Escouade, son plugin s’appelle désormais « Cursor CLI (ancien) » (`dev.escouade.cursor-cli`). Il fait tourner tes agents comme avant (voir [les harness](harness#cursor-cli-ancien)), avec deux différences :

- « Usage sur grok.com » ouvre grok.com/dashboard/usage, où mène désormais le tableau de bord de Cursor.
- Un `agent` passé au canal de Grok n’est plus lancé (voir ci-dessous).

Rien ne t’oblige à passer : tes agents restent sur Cursor tant que tu ne les déplaces pas.

## Le changement de canal

`cursor-agent update --channel grok` fait lancer le CLI de Grok par ta commande `agent`. Escouade le reconnaît, à la version que donne `agent` ou au fichier `grok-switch.json` que ce changement laisse dans le dossier de configuration de Cursor (Escouade regarde seulement s’il existe, jamais ce qu’il contient). Cursor CLI dit alors dans Réglages › Comptes et harness :

> Ton `agent` lance maintenant Grok Build. Installe le plugin Grok Build, ou reviens à Cursor CLI : `cursor-agent update --channel cursor`.

Cet `agent`-là n’est jamais lancé pour tes agents de Cursor : le CLI de Grok ne lit pas le dossier de configuration de chaque compte Cursor, et les comptes se mêleraient. Escouade ne le dit pas « trop ancien » et ne te propose pas `agent update`, qui n’y remettrait pas Cursor.

Deux façons d’en sortir :

- **Revenir à Cursor CLI** : `cursor-agent update --channel cursor`, puis relance l’agent.
- **Passer à Grok Build** : installe Grok Build et son plugin, puis passe tes comptes et tes agents comme ci-dessous.

## Passer à Grok Build

Le passage se fait sans perte : rien n’est effacé côté Cursor, et tu passes chaque agent quand tu veux.

### Installer Grok Build

Dans Réglages › Comptes et harness, la carte Cursor CLI dit « Cursor CLI est devenu Grok Build. » et « Tes agents restent sur Cursor : tu passes chacun quand tu veux. » Clique sur « Passer à Grok Build » : la fenêtre d’installation du plugin Grok Build s’ouvre. Installe aussi `grok` lui-même s’il n’est pas sur ta machine (voir [Grok Build](grok-build#installer)).

### Les comptes

Un compte Cursor ne se recopie pas : les deux CLI ne gardent pas leurs connexions au même endroit. Chaque compte de la carte Cursor CLI a « Connecter dans Grok Build », qui crée un compte Grok Build neuf, du même nom, avec son propre dossier. Sa clé Cursor n’est pas reprise : connecte-le à ton compte xAI ou donne-lui une clé `xai-…` (voir [connecter un compte](grok-build#connecter-un-compte)). Le compte Cursor reste là.

### Les agents

Un agent passe sur Grok Build par « Continuer sur Grok Build », dans son menu, un à un. C’est une passation : une nouvelle session sur Grok Build, avec ses consignes redonnées et un dossier de ce qui a été fait (voir [continuer sur un autre harness](accounts#continuer-sur-un-autre-harness)). L’agent garde sa conversation, son dossier et sa branche ; sa session Cursor reste, et « Revenir sur Cursor CLI (ancien) » le ramène.

> [!TIP]
> Les modes ne font pas tout à fait la même chose chez Grok Build : en « Demander », chaque écriture et chaque commande qui ne fait pas que lire est une carte ; en « Édits auto », il écrit dans le dépôt sans demander, et ses commandes sont des cartes. Voir [les modes de Grok Build](grok-build#les-modes-et-les-permissions).

## Quand il partira

L’ancien Cursor CLI est dit « legacy » par SpaceXAI, sans date de fin. Escouade garde son plugin tant qu’il marche ; quand une fin sera annoncée, cette page dira quand il partira.

---
number: 384
id: "reseau-prive-rp-5-l-interface-du-reseau"
title: "Réseau privé (RP-5) : l'interface du réseau privé, la liste proposée par .escouade.yml et la boîte"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-601"
pages: ["a-distance/atteindre-un-reseau-prive","fenetre/reglages","projets/escouade-yml","harness/boite-a-toi"]
tickets: ["ESC-601"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/atteindre-un-reseau-prive","added":55,"removed":5},{"page":"fenetre/reglages","added":10,"removed":1},{"page":"projets/escouade-yml","added":18,"removed":1},{"page":"harness/boite-a-toi","added":10,"removed":1}]
accepted_at: "2026-11-28T20:41:02+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

RP-5 (ESC-601) construit l'interface du réseau privé sur les commandes de RP-4 : Réglages de l'espace › Réseau privé, Réglages du projet › Réseau privé, la clé du .escouade.yml qui propose la liste d'un projet (R5) et la demande « À toi » d'un connecteur coupé (§ 4.8). Plusieurs choix d'interface et de cœur n'étaient pas tranchés par l'étude (docs/PRIVATE-NETWORK.md) ni par R1 à R12.

## Décision

1. Les deux pages ne sont dans la barre des réglages que dans l'espace d'un serveur ; la stratégie servers.privateNetwork à false les réduit à la phrase qui dit pourquoi. 2. La limite est dite en tête des deux pages, dans un encadré « Une consigne, pas une cloison » avec la sortie vers Internet non bornée (R11). 3. Le code d'appairage n'existe que dans la page (ni fichier, ni stockage du navigateur, ni journal), avec la commande escouade-connector pair <entrée> <code> à copier et un compte à rebours à la seconde ; il part à l'appairage, à la fermeture de la page ou à son expiration. 4. La page du projet choisit dans le plafond : une case par règle exacte, un nom tapé sous un motif (*.suffixe:port, vérifié sur place), les plages seulement dites ; chaque case s'enregistre au geste. 5. La clé du fichier est private_network.hosts, une liste de hôte:port, clé du fichier seul (jamais appliquée au projet ni exportée) ; son empreinte est le SHA-256 de « private-network/1 » et des hôtes mis en forme, triés, sans doublon, gardée avec la liste du projet dans private-network.json (« accepted »), une liste vidée gardant l'accord. Chaque hôte proposé va au connecteur dont le plafond le tient (le premier par son nom), sinon il est laissé de côté. 6. Le .escouade.yml d'équipe propose par ses defaults quand le dépôt ne dit rien, et impose par son enforced : la liste est alors écrite par le cœur à chaque lecture du fichier et à chaque ouverture de la page, et ne se change pas sur ce serveur. Une stratégie du poste géré ne fixe pas la liste d'un projet (les stratégies ne visent pas un projet). 7. La demande « À toi » est une vue d'Escouade (ViewSource connector), pas une demande d'agent : une par connecteur, sur le premier projet qui en a besoin, partie d'elle-même au retour, une nouvelle coupure faisant une nouvelle vue ; le cœur regarde toutes les 15 s et dit à la fenêtre de relire la boîte. 8. L'e2e passe par le vrai escouade-connector construit à côté de l'app (la CI le construit avec escouade-server) et une autorité de test faite par openssl.

## Conséquences

Un dépôt ne peut pas ouvrir seul le réseau d'une entreprise : il propose, l'utilisateur accepte une empreinte, chaque hôte reste dans un plafond. Une vue plutôt qu'une demande d'agent fait que la ligne part seule au retour du connecteur et ne s'empile pas. La commande private_network_project rend désormais une vue (la liste, la proposition, ce que l'équipe impose) au lieu de la seule liste ; private_network_accept s'ajoute, servie à un poste seulement, jamais par un outil MCP. La CI de Windows construit aussi escouade-connector pour les e2e. Une stratégie qui fixerait la liste d'un projet reste à faire si un service informatique la demande.

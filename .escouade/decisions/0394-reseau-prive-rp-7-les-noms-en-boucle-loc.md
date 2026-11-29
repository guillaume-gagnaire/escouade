---
number: 394
id: "reseau-prive-rp-7-les-noms-en-boucle-loc"
title: "Réseau privé, RP-7 : les noms en boucle locale, leur plan d'adresses et leur Compose"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-603"
pages: ["a-distance/atteindre-un-reseau-prive"]
tickets: ["ESC-603","ESC-604","ESC-605"]
documents: ["docs/PRIVATE-NETWORK.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/atteindre-un-reseau-prive","added":49,"removed":9}]
accepted_at: "2026-11-29T10:31:38+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

R6 (seconde moitié) veut, dans l'image du serveur seulement, des noms en boucle locale pour ce qui ignore les variables de proxy (Java : Maven, Gradle ; un programme qui ouvre ses sockets lui-même) : `extra_hosts` fait d'un nom du réseau privé une adresse `127.77.x.y` du conteneur, où la porte écoute sur le port de l'hôte et passe les octets tels quels. RP-7 (ESC-603) le construit. Restaient à fixer : comment s'allume la chose, comment chaque nom reçoit une adresse qui reste juste d'un redémarrage à l'autre (pour que le `extra_hosts` écrit une fois ne mente pas), au nom de quel projet va une connexion qui n'a pas de jeton, comment le Compose obtient ses lignes, et ce qu'on écrit dans les Compose d'exemple.

## Décision

1. **L'option** : `escouade-server --gate-loopback` (`ESCOUADE_SERVER_GATE_LOOPBACK=1`, `true`, `on`, `yes`), éteinte par défaut ; elle allume la porte avec elle ; la stratégie `servers.privateNetwork` l'empêche comme la porte. Rien n'écrit `/etc/hosts` : dans l'image, Docker l'écrit d'après le Compose ; hors de l'image, l'option marche mais aucun nom n'y mène sans l'administrateur.
2. **Le plan d'adresses** : `127.77.0.0/16`, une adresse par nom mis en forme, tirée des deux premiers octets de son SHA-256 ramenés à 65 024 places (`x` de 0 à 255, `y` de 1 à 254) : sans fichier d'état, la même à chaque démarrage et sur chaque serveur, quels que soient les autres noms (`nexus.acme.internal` → `127.77.58.106`). Deux noms sur la même place : le premier par ordre alphabétique la garde, le suivant prend la place libre suivante, dit au journal. Les adresses écrites dans une liste n'ont pas d'écoute. Écarté : une adresse par ordre d'arrivée gardée dans un fichier (plus petite, mais un fichier à garder et qui change d'un serveur à l'autre) ; une adresse par ordre alphabétique (un nom ajouté décalerait les autres).
3. **Les écoutes** : une par hôte et port des listes de tous les projets, sur l'adresse de son nom et son propre port ; elles suivent `private-network.json` (un hôte retiré, son écoute fermée ; un ajouté, ouverte) ; un port sous 1024 sans le `sysctl` n'est pas écouté, dit au journal. Les octets passent tels quels vers le connecteur (aucune terminaison TLS : le certificat est vérifié de bout en bout par le client, par le nom).
4. **Sans jeton** : une connexion sur la boucle locale va comme le premier projet (par son id) dont la liste tient l'hôte, `loopback` à la place de l'agent ; mêmes contrôles et journal que la porte (connecteur coupé, plafond, refus du connecteur, hôte plus listé : « … n'est dans la liste d'aucun projet ») ; un refus ferme la connexion sans un mot, la raison au journal.
5. **Le Compose** : `escouade-server gate-hosts` imprime le bloc `extra_hosts` des listes du dossier des données. Les Compose d'exemple (`deploy/docker-compose.yml`, `deploy/coolify/docker-compose.yml`) ont `sysctls: net.ipv4.ip_unprivileged_port_start=0` actif (un `sysctl` du réseau du conteneur, sans capacité ; `cap_drop: ALL` reste), et en commentaire la variable et un exemple d'`extra_hosts` avec les adresses du plan.

## Conséquences

Maven, Gradle et tout client qui ouvre ses sockets lui-même joignent dans l'image les hôtes des listes par leur nom, avec l'autorité interne dans le magasin de Java (la recette est dans la spec, pour RP-9). Un nouvel hôte veut sa ligne `extra_hosts` et un redémarrage du conteneur ; les adresses des noms déjà là ne bougent jamais (le plan est figé par un test : le changer rendrait faux tout `extra_hosts` écrit). Les noms en boucle locale n'ont pas de jeton : tout process du conteneur joint chaque hôte listé au nom du premier projet qui le liste ; c'est la consigne de la porte en plus faible, ce qui tient reste le plafond du connecteur, et la spec le dit. Sous macOS, `127.77.0.0/16` n'est pas sur la boucle sans alias : les essais y passent en le disant (l'image est Linux). Le client Java de bout en bout est laissé à RP-8 (pas de JDK sur la machine de l'essai : un client Rust a fait l'essai).

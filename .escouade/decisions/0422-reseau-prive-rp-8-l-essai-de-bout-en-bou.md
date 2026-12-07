---
number: 422
id: "reseau-prive-rp-8-l-essai-de-bout-en-bou"
title: "Réseau privé, RP-8 : l'essai de bout en bout contre un faux réseau local, et un mot de passe dans l'adresse de la porte"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-605"
pages: ["a-distance/atteindre-un-reseau-prive"]
tickets: ["ESC-605"]
documents: ["docs/PRIVATE-NETWORK.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/atteindre-un-reseau-prive","added":64,"removed":5}]
accepted_at: "2026-12-07T08:29:29+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

RP-8 (ESC-605) essaie les trois cas (C1 git en SSH, C2 un registre npm, C3 des tests qui appellent une API) de bout en bout, de l'agent du serveur à l'hôte de l'entreprise, sans aucun réseau réel, en local sous Windows et dans la CI Linux. Trois choses étaient à fixer : comment le connecteur résout des noms qu'aucun DNS ne connaît et joint des hôtes sur 127.0.0.1 (le vrai les refuse, avec raison), avec quoi servir git en SSH sur une machine sans `sshd` (Windows), et comment voir en quelques secondes la demande de la boîte « À toi » qui attend 10 minutes. L'essai a aussi trouvé un défaut : le `fetch` de Node, par le proxy de l'environnement (`NODE_USE_ENV_PROXY`), n'envoie `Proxy-Authorization` que si l'adresse du proxy a un mot de passe ; l'adresse de la porte, `http://<jeton>@127.0.0.1:P`, n'en avait pas, et C3 recevait `407`.

## Décision

1. **Le connecteur de l'essai est un exemple de la crate** (`crates/escouade-connector/examples/e2e-connector.rs`) : le service même (`commands::pair`, `run::run`) avec un résolveur de l'essai (un fichier nom → adresse, aucun DNS interrogé), la boucle locale permise (`Guards::loopback_for_tests`) et `--version` pour se dire trop ancien ; tous les autres contrôles restent. Le programme `escouade-connector` n'en a rien, la release ne construit que lui. Écarté : une option ou une variable du vrai connecteur (une porte d'essai dans un programme qu'une entreprise installe), une fonctionnalité Cargo (un binaire publié pourrait l'avoir sans le dire), un réseau Docker (rien de tel sous Windows ici, et des images à tirer).
2. **Le faux réseau en Node, sans paquet** : `tests/private-network/network.mjs` (monté et démonté par `up` et `down`) ; l'hôte git est un `sshd` minimal écrit avec `node:crypto` (curve25519, ed25519, aes128-ctr, hmac-sha2-256, l'utilisateur `git` et sa clé, `git-upload-pack` et `git-receive-pack` seulement) ; le registre et l'API en HTTPS, signés par une autorité faite par openssl à l'essai. Écarté : le paquet `ssh2` (une dépendance de plus, et un module natif facultatif), le `sshd` du système (absent sous Windows).
3. **L'adresse de la porte porte un mot de passe qui ne dit rien** : `http://<jeton>:escouade@127.0.0.1:P` et `socks5h://<jeton>:escouade@…` (`escouade_gate::PASSWORD`) ; la porte lit toujours le jeton dans le nom d'utilisateur et ne lit jamais le mot de passe. Écarté : demander aux projets de passer par autre chose que `fetch`, ou mettre le jeton en mot de passe (les clients qui ne lisent que le nom d'utilisateur le perdraient).
4. **Le délai de la boîte raccourci en développement seul** : `ESCOUADE_TEST_DOWN_ASK_MS`, lu par une build de développement (`debug_assertions`), comme `ESCOUADE_TEST_OPEN_VSX` ; une release attend toujours 10 minutes.
5. **Deux essais** : `tests/private-network/e2e.mjs` sans fenêtre (par l'API distante, comme la fenêtre), dans le job `server-linux` de la CI (x64, Node 24) et en local ; `tests/e2e/private-network-cases.spec.ts` dans la fenêtre (Playwright, la CI Windows).

## Conséquences

Le `fetch` de Node passe par la porte (C3), comme `https`, npm, git, curl. Un essai de bout en bout tourne à chaque CI de Linux sans aucun réseau réel ; ce qu'il ne peut pas essayer (un vrai proxy d'entreprise avec inspection TLS, un vrai GitLab sur le port 22 et le vrai DNS de l'entreprise, le connecteur en service sur une vraie machine, la fiche lue par un vrai service informatique, Java hors de l'image) est dit dans la spec et attend l'essai réel de l'utilisateur. Le faux `sshd` ne sert qu'aux essais : il ne sait rien d'autre que ce qu'un `git clone` et un `git push` demandent.

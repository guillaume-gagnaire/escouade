---
number: 420
id: "dans-le-navigateur-un-fichier-d-un-agent"
title: "Dans le navigateur, un fichier d’un agent se télécharge et ne s’ouvre jamais ; ce qui manque se dit"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-714"
pages: ["a-distance/ce-qui-change-de-machine","a-distance/mode-serveur"]
tickets: ["ESC-714"]
documents: ["docs/BROWSER-CLIENT-STUDY.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/ce-qui-change-de-machine","added":37,"removed":3},{"page":"a-distance/mode-serveur","added":2,"removed":2}]
accepted_at: "2026-12-07T08:29:27+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

BC-3 (ESC-714) réalise dans la page de `escouade-server --browser` ce que le poste de bureau fait quand la fenêtre est sur un serveur (ESC-538) : les fichiers joints et reçus, les notifications, les liens, le presse-papiers, « Nouveau projet ». La règle de *Ce qui change de machine* vaut : rien de ce que le serveur envoie ne s'ouvre ni ne s'exécute sans un geste. Un navigateur n'a ni `Téléchargements/Escouade`, ni marque de quarantaine, ni relais SSH, ni micro d'Escouade ; et la page a une origine : tout ce qu'elle ouvre chez elle s'exécute avec son appareil (la clé de BC-2). L'audit Mantis du fork d'OshOEz avait relevé « Ouvrir » proposé pour un exécutable et des liens sans `noreferrer` (étude ESC-655, § 8).

## Décision

1) **Un fichier d'un agent se télécharge, jamais ne s'ouvre** : ses octets (`sent_file_bytes`, `agent_local_bytes`, `inbox_file_bytes`) dans un `Blob` de type `application/octet-stream`, un `<a download>` fait pour lui seul, hors du document, au nom assaini, son adresse révoquée aussitôt ; jamais une navigation vers un `blob:` ou un `data:` d'un agent (onglet, cadre, `location`). Une image se voit dans la visionneuse (`<img>`), un PDF ou un texte dans l'éditeur d'Escouade sur le serveur (pdf.js, sans script). 2) **Un programme, un script ou une page** (HTML, SVG), d'après ses octets (comme `received_save`) ou son nom (`runnable.ts`, tenu égal à `sentfiles::RUNNABLE`), n'a que « Télécharger », avec la mise en garde, redite après. 3) **Les notifications du navigateur** : la permission demandée au premier geste, seulement si elles sont allumées ; rien quand l'onglet est regardé ; une par alerte (`tag` de son id) ; le clic ramène l'onglet et appelle `host_notification_click` ; le carillon par un `<audio>` à nous après un geste ; ce qui attend compté dans le titre ; un `open` du serveur jamais suivi. 4) **Les liens** : `http`, `https`, `mailto`, `tel` seuls, par `window.open(url, '_blank', 'noopener,noreferrer')` ; une adresse de bouclage du serveur n'est pas réécrite : la page dit le tunnel à ouvrir (« Ouvre un tunnel vers le port 5173 du serveur », la ligne `ssh -N -L 5173:127.0.0.1:5173 <compte>@<machine>` à copier) et ne l'ouvre qu'au geste. 5) **Les fichiers joints** par le sélecteur, le glisser-déposer et le collage du navigateur, copiés par les corps bruts de la WebSocket de la page, jamais par un chemin ni une route HTTP ; le presse-papiers par `navigator.clipboard.read()` au geste, après les fichiers du collage. 6) **« Nouveau projet », le logo** : `ServerFolders` et `CloneRepo` servis, le logo choisi dans le navigateur et envoyé par ses octets (`set_project_logo_bytes`) ; aucun sélecteur de chemin de la machine du navigateur. 7) **Ce qui manque est dit**, dans Réglages › Serveurs de la page et là où un geste le demanderait : la voix (micro grisé), les ports relayés, le retour par `localhost` d'une connexion de compte (la ligne `ssh -L` de son port dans `ServerSignIn`), la mise à jour intégrée (la page est celle du serveur), « Afficher dans l'Explorateur ». 8) **`fs_browse` n'est pas borné au dossier personnel** du compte du service : un appareil appairé a déjà son shell ; la borne gênerait `/srv`, `/opt` ou un volume monté, sans rien protéger ; aucun fichier n'y est listé, ni les dossiers cachés.

## Conséquences

Dans la page, aucun fichier d'un agent ne s'exécute dans l'origine de la page, quel que soit ce qu'il dit être : le pire est un fichier enregistré par le navigateur, que celui-ci marque comme téléchargé. La page n'ouvre rien d'elle-même : une page de lancement ou un lien de bouclage attend le geste de l'utilisateur, une fois le tunnel ouvert. `open_url`, `devpage_open` et les commandes du bureau restent du bureau (`desk`). La façade `poste` gagne la réalisation du navigateur pour les liens, les fichiers choisis et le presse-papiers ; les modules `poste/received.ts`, `poste/alerts.ts` et `poste/tunnel.svelte.ts` portent le reste. Restent : un relais des ports dans l'API (pour le navigateur et le téléphone), la voix dans le navigateur (un autre chantier), l'e2e du navigateur (BC-7) et sa revue de sécurité (BC-9).

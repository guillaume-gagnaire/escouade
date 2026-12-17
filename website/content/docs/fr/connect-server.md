# Ajouter un serveur

Donne l’adresse https de ton serveur : Escouade reconnaît s’il porte tes équipes ou tes agents, et te mène au bon geste. Cette page explique comment ajouter un serveur d’exécution, ce que l’app dit de la machine où tu es, ce qui arrive quand la connexion tombe, et comment le retirer.

## Deux sortes de serveurs

- **Le serveur d’équipe** garde le Kanban, les docs et la mémoire partagés avec ton équipe. Il ne lance aucun agent : voir [Rejoindre une équipe](team/join).
- **Le serveur d’exécution** fait tourner tes agents quand ce poste est éteint. C’est le sujet de cette page ; pour en installer un, voir [Le serveur d’exécution](server).

Les deux s’ajoutent au même endroit, par leur adresse. Une machine qui porte les deux a deux adresses.

Escouade se connecte en **https** seulement, sauf à `localhost`, pour un essai. SSH ne sert plus à joindre un serveur. Sans Escouade sur ce poste (un poste verrouillé, une tablette), le serveur d’exécution peut servir l’interface à un navigateur : voir [le client navigateur](browser-client).

## Ajouter un serveur d’exécution

1. Ouvre Réglages › Serveurs et choisis « Ajouter un serveur ». L’entrée est aussi dans le menu du logo, en haut à gauche, puis, dès qu’un serveur est connu, au pied de l’aiguillage de la barre de titre et dans le menu du « + » de la barre des projets.
2. **L’adresse** : `escouade.exemple.fr`, avec son port s’il en a un (`10.0.0.12:46480`). « Continuer » : Escouade demande au serveur ce qu’il est. Rien de secret ne part à ce moment-là.
3. **La suite** dépend du serveur :
   - **neuf, installé avec la clé de ce poste** : « Ce serveur t’attend », puis « Prendre le serveur » ;
   - **neuf, sans propriétaire** : colle la ligne « Code de prise : … » de son journal ;
   - **déjà pris** : « Appairer ce poste », avec un code que crée un poste déjà appairé (Réglages › Appareils › « Créer un code »). Si le serveur a son propre certificat, colle aussi le certificat affiché sous le code : Escouade le compare avant d’envoyer le code.
4. Nomme l’espace (« Travail ») et ce poste, tel que le serveur le verra.
5. « Ouvrir l’espace » : la fenêtre passe sur le serveur. Ses projets, ses agents, ses comptes et ses réglages sont ceux du serveur.

Ce poste se présente ensuite par sa clé, gardée dans son trousseau ; sans trousseau (Linux), dans un fichier lisible de toi seul. Aucun jeton ne passe sur le réseau.

> [!NOTE]
> Un serveur que tu joignais par SSH est marqué « À rajouter » dans Réglages › Serveurs. Donne-lui une adresse https (voir [Se connecter depuis ton poste](server#se-connecter-depuis-ton-poste)), ajoute-le par elle, puis retire l’ancienne ligne. Ses projets et ses agents n’ont pas bougé.

## Savoir sur quelle machine tu es

Dès qu’un serveur est connu, la machine se dit partout où se tromper coûterait :

- **La barre de titre** : la plaque et le nom de l’espace avant le projet (« Travail escouade.exemple.fr / facturation »), ou « Ce poste ». Dans une fenêtre étroite, l’adresse s’efface, le nom reste. Un clic sur la machine ouvre l’aiguillage vers les autres espaces (voir [les espaces](spaces)).
- **La barre d’état** : « Travail · https://escouade.exemple.fr · 38 ms », le temps d’un aller-retour.
- **Le pied de la barre latérale** : « Travail : » devant le dossier du projet, l’icône d’un serveur à la place d’un dossier.
- **Un terminal** : « Travail · escouade@vps.example.net » dans son en-tête.
- **« Nouveau projet »** : « sur Travail · escouade.exemple.fr » ; les dossiers sont ceux du serveur, pas de ce poste (voir plus bas).
- **Un fichier envoyé par un agent** : « envoyé depuis Travail · copié sur ce poste dans … ».
- **Les secrets** : « Gardée dans un fichier sur Travail » là où une clé se donne.
- **Les notifications** : le nom de l’espace en tête, « Travail · facturation · relances ».

## Ce qui se passe sur le serveur, et ce qui reste sur ce poste

Sur un serveur, les projets, les agents et leurs fichiers sont là-bas ; toi, ton navigateur, ton micro et tes dossiers restez ici. Rien de ce que le serveur envoie ne s’ouvre sur ce poste sans ton clic.

- **Un nouveau projet** : « Cloner un dépôt » (le serveur clone avec ses propres clés git), ou « Un dossier du serveur » : ses dossiers, s’ils sont des dépôts et sur quelle branche, ceux qui sont déjà des projets, et la place libre de son disque.
- **Ce que tu envoies** : le logo d’un projet, un fichier joint, une image collée partent de ce poste vers le serveur, toujours en copie.
- **Ce qu’un agent t’envoie** : « Ouvrir » le télécharge à ce moment-là dans `Téléchargements/Escouade/Travail` et ouvre la copie. Un programme ou un script ne s’ouvre jamais : « Télécharger sur ce poste » le copie et le montre dans son dossier. « Voir sur le serveur » le montre dans le panneau Fichiers.
- **Un serveur de test** (Lancement, ou un lien vers `localhost`) : son port n’est pas encore relayé jusqu’à ce poste, et Escouade le dit. Donne-lui une adresse joignable de ton poste, ou regarde-le depuis le serveur.
- **Les notifications, le son, le clignotement** sont ceux de ce poste ; leur choix (Réglages › Notifications) est celui du serveur.
- **La voix** est celle de ce poste : son micro, sa transcription, ses clés et ses réglages. Seul le texte part vers le serveur.
- **Connecter un compte** (Claude Code, Copilot CLI…) : le harness tourne sur le serveur ; « Ouvrir la page sur ce poste » ouvre la page de connexion ici. Colle dans le terminal le code qu’elle affiche, ou tape sur la page le code de l’appareil. Une connexion qui revient sur `localhost` (Codex, Gemini CLI) n’est pas encore relayée : choisis une connexion par code quand le harness en propose une. Le compte reste sur le serveur.
- **Les secrets** (clés de Cursor, des services, des plugins) sont gardés dans un fichier du serveur, lisible de son seul compte : un serveur n’a pas de trousseau.

## Quand la connexion tombe

Les agents continuent sur le serveur : fermer l’app, éteindre ce poste ou couper le réseau ne les arrête pas. Une bande dit « Connexion à Travail perdue à 14:32 », le prochain essai et que ce que tu vois date de 14:32. Escouade réessaie seul, de plus en plus loin, toutes les 5 s au plus ; « Réessayer » le fait tout de suite, « Aller sur Ce poste » te ramène ici.

Pendant la coupure, l’envoi est suspendu : ton brouillon reste dans la zone de saisie, rien ne part en file. À la reprise, l’écran est relu en entier, les terminaux reprennent où ils en étaient, et « Reconnecté à Travail » s’affiche.

## Ce que disent les échecs

Chaque échec dit ce qui s’est passé et quoi faire. À l’ajout, « Ce qu’Escouade a essayé » montre chaque étape, et « Rien n’a été envoyé » quand ni code ni clé n’est parti.

| Ce que tu vois | Ce que ça veut dire | Quoi faire |
| --- | --- | --- |
| « … ne répond pas » | Le serveur est arrêté, ou derrière un VPN ou un pare-feu | Vérifie le réseau et le serveur, « Réessayer » |
| « Aucune machine ne porte ce nom » | Le nom ne se résout pas | Vérifie l’adresse |
| « … répond, mais ce n’est pas un serveur Escouade » | L’adresse mène à un autre site, ou le proxy n’envoie pas au bon port | Vérifie le domaine et le proxy |
| « Le certificat de … n’est pas valable » | Le certificat a expiré, ou n’est pas celui de ce nom | Répare-le sur le serveur ; Escouade ne passe jamais outre |
| « Le certificat de … a changé sans être signé par l’ancien » | Le serveur a été réinstallé, ou quelqu’un se met entre vous | Si c’est toi qui l’as réinstallé, retire-le et ajoute-le de nouveau ; sinon, arrête-toi là |
| « Ce serveur attend la clé d’un autre poste » | `ESCOUADE_OWNER` porte une autre clé que celle de ce poste | Prends-le depuis l’autre poste, ou change la ligne et redéploie |
| « Code d’appairage refusé » | Le code est faux, a expiré ou a déjà servi | Crée un nouveau code : Réglages › Appareils › « Créer un code » depuis un poste appairé |
| « … a une autre version d’Escouade » | Ce poste et le serveur ne se comprennent pas | Mets à jour le côté que dit l’écran |
| « Ce poste n’est plus appairé à Travail » | Ce poste a été révoqué, avec la date et l’appareil qui l’a fait | « Appairer de nouveau » avec un nouveau code, ou retire le serveur |
| « Refusé par la stratégie de ce poste » | Un poste géré n’autorise que certains serveurs (`servers.allowed`) | Voir les [stratégies du poste](managed-policies) |

## Un serveur qui joint le réseau de ton entreprise

Si le serveur est dans le réseau de ton entreprise, tu le joins par son adresse https à travers ton VPN (voir [Escouade dans le réseau de ton entreprise](private-network/company-server)). S’il est ailleurs, ses agents peuvent joindre ce réseau par un connecteur (voir [Atteindre un réseau privé](private-network/introduction)).

## Revenir sur ce poste, retirer un serveur

- « Ce poste » dans l’aiguillage (`Alt+1`), ou « Aller sur Ce poste » dans la bande d’une coupure, ramène la fenêtre ici. L’app rouvre sur la dernière machine où tu étais.
- Réglages › Serveurs liste les serveurs que ce poste connaît, ceux d’équipe et ceux d’exécution, leur état et le geste qui va avec : « Ouvrir », « Réessayer », « Appairer de nouveau ».
- « Retirer » oublie le serveur sur ce poste, et lui demande de révoquer ce poste s’il est joignable ; sinon, révoque-le depuis un autre appareil, dans Réglages › Appareils. Les autres appareils restent appairés et les agents du serveur continuent ; pour revenir, il faudra un nouveau code.

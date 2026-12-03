# L’audit et le RGPD

Allumer l’audit de l’équipe, c’est suivre l’activité de ses membres : qui en répond, la fiche de registre à recopier, l’information des membres et du CSE, la durée de conservation et les adresses IP.

## Qui en est responsable

L’équipe héberge son serveur, choisit d’allumer l’audit, de l’envoyer à son SIEM, et combien de temps elle le garde : l’organisation qui l’installe est **responsable du traitement**. L’éditeur d’Escouade n’en reçoit rien, et son propre registre ne change pas : l’audit d’une équipe ne passe jamais par lui.

Ce que l’audit dit des membres (un membre et ses appareils, ses heures de connexion, ses adresses IP, les tickets qu’il prend, ce qu’il autorise à ses agents) est une donnée personnelle. Le suivre est un contrôle de l’activité des salariés : il faut une finalité écrite, une base légale, l’information préalable de chaque membre et, en France, l’information et la consultation du CSE avant de l’allumer.

> [!NOTE]
> Cette page donne un modèle, pas un avis juridique. Fais relire la fiche par ton délégué à la protection des données, ou par la personne qui tient le registre de ton organisation.

## Ce qu’Escouade garde, et ce qu’il ne garde pas

- **Escouade ne garde que son tampon d’émission** : les événements attendent sur le disque de l’émetteur tant que le SIEM ne les a pas reçus, 7 jours ou 1 Gio au plus. Au-delà, les plus vieux tombent, et un événement `audit.dropped` le dit.
- **La durée est celle du SIEM**, que règle l’équipe.
- **Ce qui ne sort jamais** : le contenu des tickets, de la spec, des décisions, des documents et de la mémoire ; les secrets (jetons, clés, mots de secours) ; le texte des conversations, des prompts, des réponses et des sorties ; le code et les noms de fichiers ; les comptes des harness ; le texte d’une commande autorisée (seulement son programme et une empreinte). `escouade-audit never` imprime la liste.
- **Pas de mesure du travail** : ni les tours d’agent, ni les lectures, ni le volume de travail ne sortent. La finalité est la sécurité, et la fiche doit le dire.

## La fiche de registre

À recopier dans le registre de ton organisation (article 30 du RGPD), en remplaçant ce qui est entre crochets.

| Rubrique | Contenu |
|---|---|
| Nom du traitement | Journal d’audit du serveur d’équipe Escouade |
| Responsable du traitement | [L’organisation, son adresse, son représentant ; le contact de son délégué à la protection des données] |
| Finalité | La sécurité du serveur d’équipe et des projets de l’équipe : la détection des abus et des intrusions, le contrôle des droits donnés (membres, appareils, rôles, réglages imposés, coupe-circuit, plugins, autorisations données aux agents), l’enquête après un incident. Pas la mesure de l’activité ni de la performance des membres. |
| Base légale | Intérêt légitime de l’organisation à sécuriser ses outils et ses données (article 6.1.f du RGPD). |
| Personnes concernées | Les membres de l’équipe Escouade [et ses invités], et les appareils qu’ils inscrivent. |
| Données | L’identifiant du membre et son nom, l’identifiant et la sorte de ses appareils, son rôle ; la date et l’heure de chaque événement ; l’adresse IP des appareils qui joignent le serveur [en entier / tronquée / aucune : le réglage `--audit-ip`] ; les événements de la liste fermée d’Escouade : les arrivées et les départs, les appareils, les sessions ouvertes ou refusées, les réglages imposés et leurs signataires, le coupe-circuit, le store privé, les prises et les passages de tickets (par leur clé), les validations, les autorisations données aux agents (l’outil, le programme et l’empreinte de la commande), les plugins installés. Jamais le contenu des tickets, des documents, des conversations ni du code, ni les secrets. |
| Destinataires | [L’équipe de sécurité ou le RSSI], les administrateurs de l’équipe. |
| Sous-traitants | [L’éditeur du SIEM, s’il l’héberge ; l’hébergeur du serveur d’équipe et du SIEM]. |
| Transferts hors UE | [Aucun / selon le SIEM et son hébergement : le pays, et l’encadrement (décision d’adéquation, clauses types)]. |
| Durée de conservation | [6 mois à 1 an] dans le SIEM, puis suppression ; le tampon d’émission d’Escouade, 7 jours au plus. Plus long seulement sur une obligation écrite. |
| Sécurité | Les événements sont signés et chaînés par leur émetteur, et recoupés entre le serveur et la machine d’audit ; syslog sur TLS ; aucun contenu chiffré de l’équipe ni aucun secret n’en sort ; [les droits d’accès au SIEM, sa journalisation]. |
| Information des personnes | Chaque membre voit dans l’application que l’audit est allumé, par qui, et ce qui sort ; [la note d’information remise aux membres, la date de l’information du CSE]. |
| Exercice des droits | Auprès de [le contact] : l’équipe cherche l’identifiant du membre dans le SIEM. Le droit à l’effacement cède devant la finalité de sécurité pendant la durée de conservation (article 17.3 du RGPD). |

## Informer les membres et le CSE

- **Chaque membre**, avant d’allumer l’audit : ce qui est suivi, pourquoi, qui le lit, combien de temps, et comment exercer ses droits. Escouade le montre aussi dans l’application : allumer l’audit écrit « l’audit est allumé » au journal de l’équipe, et chaque membre voit dans Réglages › Équipe › Audit qui l’a allumé et la liste des événements qui sortent ; dans les réglages de chaque projet de l’équipe, ce qui part de son poste.
- **Le CSE**, en France : un dispositif qui permet de contrôler l’activité des salariés est soumis à son information et à sa consultation avant sa mise en œuvre (article L. 2312-38 du Code du travail). Donne-lui la fiche ci-dessus, la liste des événements (`escouade-audit events`) et celle de ce qui ne sort jamais (`escouade-audit never`).
- **Une note d’information** à remettre aux membres peut reprendre la finalité, les données, les destinataires, la durée et le contact de la fiche.

## La durée de conservation

Escouade recommande **de 6 mois à 1 an** pour les journaux de sécurité, dans le SIEM, ce que recommande la CNIL pour la journalisation (sa recommandation du 14 octobre 2021). Plus long seulement sur une obligation écrite (une réglementation de ton secteur, une enquête en cours). Règle-la dans le SIEM : un index Splunk (`frozenTimePeriodInSecs`), une politique de cycle de vie d’Elastic, la rétention de la table Log Analytics, celle de l’index Datadog.

## Les adresses IP

Le serveur d’équipe écrit, d’office, l’adresse IP entière des appareils qui le joignent : c’est la donnée la plus utile à un SIEM (un pays inattendu, une adresse connue pour attaquer), et la plus personnelle. `--audit-ip` la règle :

- `full` (d’office) : l’adresse entière ;
- `truncated` : un /24 en IPv4, un /48 en IPv6 ; le pays et l’opérateur restent, la personne moins ;
- `off` : aucune adresse.

Écris ce choix dans la rubrique « Données » de la fiche. Derrière un proxy, `--trust-proxy` fait prendre au serveur l’adresse du client plutôt que celle du proxy.

# Confidentialité

Escouade travaille en local, sur ta machine. La seule chose qui part d’elle de son propre chef, et seulement si tu l’as acceptée, ce sont des statistiques d’usage, sans rien qui t’identifie. Cette page dit ce qui est envoyé, ce qui ne l’est jamais, où cela va et comment l’arrêter.

## En bref

- Les statistiques sont **facultatives**. Escouade te pose la question à la fin du premier lancement (et au démarrage, après une mise à jour d’une version qui n’en avait pas) et n’envoie rien avant que tu aies répondu « Partager les statistiques ». Ce qui s’est passé pendant le premier lancement attend ta réponse sur ta machine : envoyé si tu acceptes, oublié si tu refuses.
- Elles ne contiennent **rien qui t’identifie** : un identifiant tiré au hasard, jamais dérivé de ta machine ni de toi, et aucun nom, chemin, code, conversation ni donnée Git. Comme cet identifiant dure, le RGPD les traite comme des données personnelles pseudonymes : tu as donc des droits, plus bas.
- Elles vont à un serveur **à nous**, hébergé en France. Aucun tiers ne les reçoit.
- Tu peux les arrêter à tout moment, et l’identifiant est alors effacé.

## Ce qui est envoyé

Chaque événement porte son nom, son heure (UTC, à la milliseconde), un identifiant de session, l’identifiant de l’installation et les informations du système décrites plus bas.

### Les événements

| Événement | Quand | Informations ajoutées |
|---|---|---|
| `app_started` | À chaque démarrage | La langue de l’interface (`fr` ou `en`), le nombre de comptes Claude, le nombre de projets, si « Les agents peuvent piloter Escouade » (le serveur MCP) est activé (oui ou non), si un projet est dans WSL (oui ou non) |
| `app_active` | Une fois par jour, tant que l’app reste ouverte | — |
| `project_created` | Un projet est créé | — |
| `agent_created` | Un agent est créé | `worktree` : avec un worktree ou non (oui ou non) |
| `message_sent` | Un message est envoyé à un agent | — |
| `ticket_created` | Un ticket est créé | — |
| `ticket_started` | Un ticket est démarré | `by` : `user` ou `autopilot` |
| `ticket_approved` | Un ticket est validé | — |
| `committed` | Un commit est fait | — |
| `merged` | Une branche est mergée | — |
| `git_sync` | Une synchronisation Git | `op` : `fetch`, `pull` ou `push` |
| `branch_created` | Une branche est créée | — |
| `terminal_opened` | Un terminal est ouvert | — |
| `launch_started` | Une commande de lancement démarre | — |
| `test_run_started` | Un test démarre | — |
| `claude_code_view` | Un agent passe à la vue Claude Code | — |
| `file_saved` | Un fichier est enregistré dans l’éditeur | — |
| `code_searched` | Une recherche dans le code | — |
| `mcp_enabled` | « Les agents peuvent piloter Escouade » est activé | — |
| `integration_connected` | Un service est connecté | `service` : `jira`, `trello`, `github`, `linear`, `gitlab`, `clickup`, `azure` ou `other` (la source d’un plugin d’un tiers, jamais nommée) |
| `tickets_imported` | Des tickets sont importés | `service` : `jira`, `trello`, `github`, `linear`, `gitlab`, `clickup`, `azure` ou `other` (la source d’un plugin d’un tiers, jamais nommée) |
| `account_created` | Un compte Claude est ajouté | — |
| `remote_control_enabled` | Le remote control est activé, à la main ou par un réglage | `from` : `agent` (clic droit sur un agent), `project` (réglage d’un projet) ou `global` (réglage de tous les agents) |
| `dictation_used` | Une dictée a donné du texte | `target` : `composer` (le champ de message), `terminal` (la vue Claude Code) ou `ticket` (la description d’un ticket) ; `model` : le modèle Whisper (`tiny`, `base`, `small`…), ou le service de la dictée en ligne (`openai`, `groq`, `mistral`, `elevenlabs`, `deepgram`) ; `online_model` : en ligne, le modèle du service (`gpt-4o-mini-transcribe`…) |
| `voice_conversation` | Une conversation vocale commence | `lang` : la langue de la conversation (`fr`, `en`) ; `voice` : la voix qui lit (`fr_FR-siwis-medium`…, ou celle du service) ; `engine` : ce qui la génère (`piper`, ou le service en ligne) ; `model` : son modèle (`piper`, ou celui du service) ; jamais ce qui est dit ni lu |
| `plugin_installed` | Un plugin est installé ou mis à jour | `from_store` : venu du store ou non (oui ou non) ; jamais lequel |
| `pr_opened` | Escouade ouvre une pull request | `from` : `agent` ou `ticket` ; `forge` : `github`, `gitlab`, `bitbucket`, `gitea` (Forgejo compris), `azure` ou `other` (l’hébergeur d’un plugin d’un tiers, jamais nommé) |
| `pr_merged` | La pull request d’un ticket est mergée, depuis Escouade ou chez l’hébergeur | `forge` : `github`, `gitlab`, `bitbucket`, `gitea` (Forgejo compris), `azure` ou `other` (l’hébergeur d’un plugin d’un tiers, jamais nommé) |
| `ci_fix_started` | Une CI en échec est donnée à un agent | `from` : `agent` ou `ticket` ; `by` : `user` ou `autopilot` |
| `pr_review_started` | Une pull request est donnée à relire à un agent | `forge` : `github`, `gitlab`, `bitbucket`, `gitea` (Forgejo compris), `azure` ou `other` (l’hébergeur d’un plugin d’un tiers, jamais nommé) |
| `ask_created` | Un agent dépose une demande dans la boîte « À toi » | `kind` : `choice`, `confirm`, `answer` ou `task` ; `author` : `agent`, `chef` (le chef d’escouade) ou `client` (Claude hors Escouade) ; `files` : le nombre de fichiers joints par tranche (`0`, `1-3`, `4-12`) ; `recommendation` et `decision` : oui ou non ; jamais le texte ni les fichiers |
| `ask_withdrawn` | Son auteur retire une demande de la boîte | `kind` |
| `ask_expired` | Une demande arrive à sa date sans réponse | `kind` |
| `inbox_view_settled` | Ce qui attendait ailleurs est réglé depuis la boîte « À toi » | `source` : `permission`, `question`, `plan`, `ticketReview`, `ticketBlocked`, `decision` ou `docs` ; `act` : le geste (`allow`, `deny`, `approve`, `accept`, `share`…) |
| `inbox_summary_shown` | Le résumé de la boîte « À toi » est montré | `requests` : le nombre de demandes par tranche (`1`, `2-3`, `4+`) |
| `inbox_opened` | La boîte « À toi » est ouverte | `from` : `tile` (sa tuile), `shortcut` (Ctrl Maj J), `notification` (le résumé de la boîte) ou `settings` (« Ouvrir la boîte ») ; `scope` : `all` ou `project` |
| `ask_answered` | Tu réponds à une demande d’un agent dans la boîte | `kind` : `choice`, `confirm`, `answer` ou `task` ; `delay` : depuis combien de temps elle attendait (`ten_minutes`, `hour`, `day` ou `longer`) ; `via` : `click`, `keyboard` ou `voice` ; `followed` : pour un choix recommandé, si tu as suivi la recommandation (oui ou non) ; jamais la question ni la réponse |
| `ask_snoozed` | Une demande est remise à plus tard | — |
| `ask_reopened` | Tu reviens sur une réponse avant que l’agent l’ait lue | — |
| `inbox_compare_opened` | Les rendus d’un choix sont comparés en grand | — |
| `inbox_attachment_opened` | Un fichier joint à une demande est regardé | `type` : `image`, `pdf`, `markdown`, `word`, `csv` ou `other` ; jamais son nom |
| `onboarding_started` | Le premier lancement commence (envoyé à sa fin, avec ton accord) | `trigger` : `first` (une nouvelle installation) ou `redo` (« Refaire le premier lancement ») ; `profile` : ce qu’Escouade a trouvé, `ready` (un harness connecté), `installed` (installé, pas connecté), `none` (aucun) ou `managed` (une stratégie impose le harness ou le mode) |
| `onboarding_step` | Une station du premier lancement est quittée | `step` : `harness`, `account`, `defaults`, `hookups`, `project`, `agent`, `features` ou `telemetry` ; `outcome` : `done` (faite), `skipped` (passée) ou `policy` (imposée) ; `choice` : là où un choix est recommandé, `recommended` (gardé) ou `other` ; jamais ce qui a été choisi (ni harness, ni compte, ni dossier) |
| `onboarding_finished` | Le premier lancement se termine | `skipped` : le nombre de stations passées ; `seconds` : sa durée par tranche (`<60`, `60-120`, `120-300` ou `>300`) |
| `first_reply` | Le premier agent finit son premier tour pendant le premier lancement | `seconds` : depuis le début du parcours, mêmes tranches ; `demo` : dans le projet de démonstration (oui ou non) ; jamais le message ni la réponse |
| `discover_done` | Une découverte de la carte « À découvrir » est faite | `item` : son identifiant (`ticket`, `terminal`, `dictation`, `secondAgent`…, une liste fermée) ; `from` : `tip` (une bulle l’avait proposée) ou `other` |
| `discover_dismissed` | Une découverte est écartée | `item` |
| `discover_hidden` | « Tout masquer » sur la carte « À découvrir » | — |
| `page_shown` | Un agent te montre une page, ou une nouvelle version d’une page | `template` : `review`, `diagram`, `compare` ou `html` ; `ask` : si elle porte une demande (oui ou non) ; `size` : son poids par tranche (`small`, `medium` ou `large`) ; jamais son titre, son contenu ni un chemin |

Un événement dit qu’une fonctionnalité a servi, pas sur quoi : jamais le nom du projet, de l’agent, de la branche ou du dépôt, ni l’adresse d’un hébergeur, ni ce qui a été écrit.

### Le système et l’installation

Tous les événements portent aussi :

| Information | Exemple ou précision |
|---|---|
| Identifiant de l’installation | Un UUID v4 tiré au hasard quand tu acceptes, gardé dans `~/.escouade/telemetry-id`, effacé quand tu refuses |
| Identifiant de session | Un nombre aléatoire, renouvelé après 4 heures sans aucun événement |
| Version d’Escouade | Par exemple `1.8.0` |
| Version de développement | Si l’app est une version de développement (oui ou non) |
| Système et sa version | Par exemple Windows 10.0.26200, macOS 15.1 |
| Langue du système | Par exemple `fr-FR` (10 caractères au plus) |
| Moteur web et sa version | WebView2, WebKit ou WebKitGTK |

## Ce qui n’est jamais envoyé

- Les noms : le tien, ceux de tes projets, de tes agents, de tes branches, de tes comptes.
- Les adresses e-mail.
- Les chemins et les noms de fichiers.
- Ton code.
- Le contenu des conversations et des instructions données aux agents.
- Les titres et les textes de tes tickets.
- Les données Git : commits, remotes.
- Les pull requests : leur numéro, leur titre, leur diff, leurs commentaires, et l’adresse de ton hébergeur.
- Les jetons et les secrets.
- Tout ce que tu tapes.
- Ce que tu dictes : le son du micro et le texte qu’en tire Whisper restent sur ta machine. La transcription s’y fait ; seul le modèle est téléchargé, une fois, depuis Hugging Face (`huggingface.co`), par le proxy des réglages. La dictée en ligne, éteinte par défaut, est à part : voir « La dictée en ligne, si tu l’allumes », plus bas.
- Ce que tu dis à un agent en conversation vocale : la transcription suit celle de la dictée : par Whisper sur ta machine, ou, si la dictée est en ligne, par son service (voir « La dictée en ligne, si tu l’allumes », plus bas). Ce qu’il te répond à voix haute est lu par Piper sur ta machine, sauf si tu choisis une voix en ligne : voir « La voix de la conversation en ligne, si tu l’allumes », plus bas. Seules les voix de Piper sont téléchargées, une fois chacune, depuis Hugging Face, par le proxy des réglages.

## L’outil et l’endroit où vivent les données

Les statistiques sont reçues par [Aptabase](https://aptabase.com), un outil de mesure d’audience open source ([son code](https://github.com/aptabase/aptabase)). Il est **hébergé par l’auteur d’Escouade**, sur `aptabase.gagnaire.dev`, sur un serveur Scaleway dans un centre de données à Paris (France). Aucun tiers ne reçoit ces données, et rien ne passe par le cloud d’Aptabase.

Côté serveur, Aptabase ne garde pas l’adresse IP (celle que le serveur de ce site garde dans ses journaux est expliquée plus bas). Il s’en sert à la réception pour déduire le pays et, quand il le peut, la région, et, combinée à un sel qui change chaque jour, pour calculer un identifiant de visiteur quotidien.

## Comment les événements partent

- Les événements attendent en mémoire, jamais sur le disque.
- Ils sont envoyés toutes les minutes, par lots de 25, et quand tu quittes l’app (3 secondes au plus), en HTTPS vers `https://aptabase.gagnaire.dev/api/v0/events`.
- Hors connexion, jusqu’à 1 000 événements attendent en mémoire, les plus anciens étant abandonnés en premier. Si tu quittes l’app sans connexion, ils sont perdus.

## Combien de temps

Le serveur supprime les événements automatiquement au bout de 25 mois.

## Dire oui, non, ou changer d’avis

- **À la fin du premier lancement**, sa dernière station « Aider à améliorer Escouade ? » propose « Non merci » ou « Partager les statistiques », avec un lien « Ce qui est envoyé, en détail » vers cette page. Si tu la passes, la question revient une fois au démarrage suivant, dans une fenêtre. Une installation d’avant le premier lancement a la fenêtre à chaque démarrage tant qu’elle n’a pas de réponse.
- **Dans les réglages**, onglet « À propos », la ligne « Statistiques d’usage » a un interrupteur et un bouton « En détail » qui ouvre cette page. Il est désactivé tant que tu n’as pas accepté.
- **Quand tu désactives**, l’identifiant de l’installation est oublié, son fichier `telemetry-id` est supprimé et les événements qui attendaient encore sont abandonnés. Si tu réactives, un nouvel identifiant est tiré : l’installation compte comme une nouvelle.

Voir aussi [les réglages « À propos »](settings-about).

## Les essais et les démonstrations

Une instance lancée avec un dossier de données à part (la variable `ESCOUADE_DATA_DIR`, utilisée par les tests et les démonstrations) n’envoie jamais rien. Voir [les données locales](data).

## Pourquoi, et sur quelle base

Pour mesurer l’usage d’Escouade : combien de personnes l’utilisent (les utilisateurs actifs sur 30 jours, comptés par identifiant d’installation), quelles versions sont encore utilisées (pour savoir quand une ancienne version peut ne plus être prise en charge), sur quels systèmes, et quelles fonctionnalités servent, afin de décider quoi améliorer.

La base légale est ton **consentement** (article 6.1.a du RGPD, et article 82 de la loi Informatique et Libertés pour l’identifiant gardé sur ta machine). Tu peux le retirer à tout moment, dans Réglages › À propos, sans que cela remette en cause ce qui a été fait avant.

## Des données pseudonymes

L’identifiant est tiré au hasard. Il ne dérive de rien de ta machine ni de toi, et les statistiques ne contiennent ni ton nom, ni ton adresse e-mail, ni tes projets. Mais, comme il reste le même d’un lancement à l’autre, il permet de reconnaître une installation : le RGPD traite donc ces statistiques comme des données personnelles pseudonymes. C’est pourquoi cette page donne aussi le responsable, la base légale, les destinataires et tes droits.

## Le responsable du traitement

GAGNAIRE DEVELOPPEMENT, EURL, 2 rue du Taillis, 33620 Cavignac, France, éditeur d’Escouade (voir les [mentions légales](/legal/)). Contact : [guillaume@gagnaire.dev](mailto:guillaume@gagnaire.dev). Un délégué à la protection des données n’est pas obligatoire pour ce traitement : il n’y en a pas.

## Qui reçoit les données

Seule GAGNAIRE DEVELOPPEMENT. Son sous-traitant est Scaleway SAS, qui héberge le serveur à Paris. Aucune donnée ne sort de l’Union européenne.

## Les journaux du serveur

Le serveur qui reçoit les statistiques et celui qui sert ce site sont derrière un reverse proxy (Traefik, géré par Coolify). Il écrit un journal d’accès de chaque requête qu’il reçoit, y compris les statistiques envoyées par l’app et les visites de ce site : adresse IP, date, adresse demandée, navigateur (User-Agent) et page d’origine (referer).

- **Pourquoi** : la sécurité et le bon fonctionnement du serveur. La base légale est l’intérêt légitime (article 6.1.f du RGPD).
- **Où et combien de temps** : ces journaux restent sur le serveur, ne servent à rien d’autre et ne sont pas analysés. Ils tournent chaque jour et sont gardés un an au plus : au-delà, ils sont supprimés.
- Le serveur web propre au site (nginx) ne garde aucun journal d’accès.

## Tes droits

Tu as le droit d’accéder à tes données, de les faire rectifier ou effacer, de limiter leur traitement, de t’y opposer, de les récupérer (portabilité) et de retirer ton consentement.

Pour les exercer, écris à [guillaume@gagnaire.dev](mailto:guillaume@gagnaire.dev) en indiquant l’identifiant qui est dans ton fichier `telemetry-id` (dans `~/.escouade/`), ou ouvre une [demande sur GitHub](https://github.com/guillaume-gagnaire/escouade/issues). La réponse vient dans un délai d’un mois.

Si tu estimes que tes droits ne sont pas respectés, tu peux porter plainte auprès de la CNIL : [www.cnil.fr/fr/plaintes](https://www.cnil.fr/fr/plaintes), 3 place de Fontenoy, TSA 80715, 75334 Paris Cedex 07.

## Le code

Le code qui envoie les statistiques est ouvert : [`telemetry.rs`](https://github.com/guillaume-gagnaire/escouade/blob/main/src-tauri/src/telemetry.rs). Ce qui est écrit sur cette page doit y être vrai.

## Ce qui sort d’Escouade en dehors des statistiques

Escouade n’a pas de compte ni de serveur à elle pour tes projets, tes conversations ou tes réglages : ils restent dans `~/.escouade/` ([les données locales](data)). Elle parle tout de même à quelques services, et seulement pour ce que tu lui demandes :

- **Claude Code**, qu’elle lance sur ta machine, envoie ses requêtes à Anthropic comme il le ferait dans un terminal. Escouade interroge aussi le service d’usage d’Anthropic pour afficher tes quotas ([les quotas](usage)).
- **Les mises à jour** : Escouade lit le fichier `latest.json` de la dernière release sur GitHub, puis télécharge la nouvelle version ([les mises à jour](updates)).
- **Les intégrations** que tu connectes (Jira, Trello, GitHub, Linear, ClickUp, GitLab, Azure Boards) : Escouade s’adresse à ces services avec ton jeton ([les intégrations](integrations)).
- **Les hébergeurs de code** que tu connectes : voir [plus bas](#les-hebergeurs-de-code).
- **La dictée en ligne**, si tu l’allumes : voir juste en dessous.
- **L’accès du téléphone**, si tu l’allumes : voir [plus bas](#l-acces-du-telephone-si-tu-l-allumes).

## La dictée en ligne, si tu l’allumes

Par défaut, la dictée se fait sur ta machine et rien de ce que tu dis n’en sort. Dans Réglages › Voix › « Transcrite par », tu peux choisir « En ligne » et un service, avec **ta propre clé** d’API : c’est éteint tant que tu ne le choisis pas.

- **Ce qui part** : le son de chaque dictée (un fichier WAV, mono, 16 kHz), une fois que tu la finis, avec la langue parlée des réglages et ta clé. Rien d’autre : ni le projet, ni le code, ni la conversation avec l’agent, ni le texte des tickets. En conversation vocale, le son de chaque phrase que tu dis part de la même façon, une fois sa fin trouvée par le silence.
- **En temps réel** : avec « Transcription en temps réel » (cochée par défaut, sauf chez Groq), le son part au fil de ta parole, par un flux chiffré (WebSocket) vers le même service, avec ta clé et par le même proxy, et non plus une fois la dictée ou la phrase finie. En conversation vocale, seulement pendant que tu parles : un flux par phrase, ouvert quand ta voix commence, fermé un instant après ton dernier mot ; jamais le silence entre deux phrases, ni la voix de l’agent, ni ce que le micro entend pendant qu’il travaille. Pour la dictée, ce que le micro entend tant qu’elle dure, comme avant. Les modèles en temps réel : `gpt-live-transcribe` (OpenAI), `voxtral-mini-transcribe-realtime-2602` (Mistral), `scribe_v2_realtime` (ElevenLabs), le modèle choisi (Deepgram).
- **Où** : au seul service choisi, par le proxy des réglages réseau, avec le modèle choisi dans Réglages › Voix (par défaut ceux-ci) :

| Service | Adresse | Modèle de la dictée | Modèle de la voix |
| --- | --- | --- | --- |
| OpenAI | `api.openai.com` | `gpt-4o-mini-transcribe` | `gpt-4o-mini-tts` |
| Groq | `api.groq.com` | `whisper-large-v3-turbo` | `canopylabs/orpheus-v1-english` |
| Mistral | `api.mistral.ai` | `voxtral-mini-latest` | `voxtral-mini-tts-2603` |
| ElevenLabs | `api.elevenlabs.io` | `scribe_v2` | `eleven_flash_v2_5` |
| Deepgram | `api.deepgram.com` | `nova-3` | `aura-2` |

- **Ce qu’il en fait** : le service te renvoie le texte, qu’Escouade met dans le champ dicté. Il traite le son selon ses propres conditions, celles de ton compte chez lui : c’est entre lui et toi, Escouade n’en reçoit rien.
- **Ta clé** : gardée dans le trousseau du système (le Gestionnaire d’identification de Windows, le Trousseau de macOS), jamais dans les fichiers d’Escouade ni dans son journal. Sous Linux, où Escouade n’a pas de trousseau, elle n’est pas enregistrée. Une clé par service : la même sert à la dictée et à la voix de la conversation.
- **La liste des modèles et des voix** : avec ta clé enregistrée, Escouade demande au service ses modèles (et ses voix, celles de ton compte comprises, quand son API les liste) ; seule la clé part. La liste est gardée sur ta machine (`~/.escouade/voice/online-catalog.json`) et relue quand tu l’actualises.

## La voix de la conversation en ligne, si tu l’allumes

Par défaut, les réponses de la conversation vocale sont lues par Piper, sur ta machine. Dans Réglages › Voix › Conversation › « Voix générée par », tu peux choisir « En ligne », un service du tableau ci-dessus et une de ses voix, avec la clé de sa dictée : c’est éteint tant que tu ne le choisis pas.

- **Ce qui part** : le texte de chaque passage lu, phrase par phrase, avec le modèle, la voix, la langue de la conversation, la vitesse quand le service la prend, et ta clé. Pas le son du micro : ce que tu dis est transcrit comme ta dictée (ci-dessus). Ni le projet, ni le code, ni le reste de la conversation.
- **Où** : au seul service choisi, par le proxy des réglages réseau.
- **Ce qu’il en fait** : il renvoie le son, joué sur ta machine. Il traite le texte selon ses propres conditions, celles de ton compte chez lui.
- **Si le service ne répond pas** : la conversation le dit, et Piper lit la suite si une de ses voix est téléchargée ; sinon elle se met en pause. Le journal d’Escouade ne contient jamais ta clé ni le texte lu.

## L’accès du téléphone, si tu l’allumes

Dans Réglages › Téléphone, l’accès depuis le téléphone est éteint par défaut. Allumé, ton poste attend ton téléphone par un tunnel WireGuard sur un port UDP, et cherche comment le joindre depuis l’extérieur :

- **L’adresse publique, par STUN** : à l’allumage, puis toutes les 5 minutes tant que l’accès reste allumé, Escouade demande l’adresse publique du poste à `stun.cloudflare.com` (Cloudflare), puis, s’il ne répond pas, à `stun.l.google.com` (Google). Ils voient ton adresse IP et le port d’où part la demande, rien d’autre : ni ton nom, ni ton projet, ni ton téléphone. La ligne Demander l’adresse publique à STUN, dans Réglages › Téléphone, l’arrête : plus rien ne leur est envoyé, et la box (ci-dessous) ou l’adresse que tu donnes à la main servent encore.
- **Ta box, par UPnP ou NAT-PMP** : Escouade lui demande d’ouvrir le port UDP vers ton poste, renouvelle cette ouverture et la retire quand tu éteins l’accès. Ces échanges restent sur ton réseau local.
- **Tailscale**, s’il est sur ta machine : il est reconnu par sa commande, ou à défaut par sa propre interface réseau, et l’API n’est servie sur son adresse que si tu l’allumes dans Réglages › Téléphone.

Rien de tout cela ne passe par un serveur d’Escouade, et ces adresses ne vont pas dans les statistiques.

## Les hébergeurs de code

Quand tu connectes GitHub, GitLab, Bitbucket Cloud, Gitea, Forgejo ou Azure DevOps, **rien ne part vers les serveurs d’Escouade**.

- **Tes jetons restent sur ta machine**, dans le trousseau du système. Sous Linux, ou quand le trousseau refuse, ils restent dans `~/.escouade/integrations.json`, lisible par toi seul. Ils ne partent que vers l’hébergeur à qui ils sont, ou ne sont demandés qu’à sa CLI (`gh`, `glab`, `az`).
- **Les appels vont directement de l’app à l’hébergeur**, par le proxy des réglages réseau. Tes pull requests, leur CI, leurs commentaires, leurs journaux et tes déploiements ne passent par aucun serveur d’Escouade.
- **Ce que l’app écrit chez l’hébergeur** part à ton geste, ou par un réglage que tu as allumé : ouvrir une PR, merger, publier une relecture. Une PR ouverte devient visible de qui voit le dépôt. Chaque hébergeur traite ces données selon ses propres conditions, celles de ton compte chez lui.
- **La relecture par un agent et les textes proposés** (titre et description d’une PR) donnent le diff, les branches et les commentaires au service du harness que tu as choisi, comme tout ce que tu donnes à un agent. Pas à Escouade.
- **Les statistiques**, si tu les as acceptées, disent seulement qu’une PR a été ouverte ou mergée, qu’une CI en échec ou une PR a été donnée à un agent, et chez quel type d’hébergeur (`pr_opened`, `pr_merged`, `ci_fix_started`, `pr_review_started`) : ni le dépôt, ni le numéro, ni le titre, ni l’adresse d’une instance.

## Le store

[store.escouade.dev](https://store.escouade.dev), la place de marché des plugins d’Escouade, a des comptes pour les **auteurs** de plugins, et pour eux seuls : les utilisateurs de l’app n’y ont pas de compte et ne lui donnent qu’un compteur d’installations, s’ils ont accepté les statistiques (plus bas). Qui **signale** un plugin le fait sans compte, en donnant son adresse e-mail.

- **La connexion** se fait avec GitHub, par la GitHub App « Escouade Store », en lecture seule, sur les seuls dépôts que l’auteur choisit. Le store reçoit de GitHub ton identifiant numérique, ton login, ton nom affiché et l’adresse de ton avatar, relus à chaque connexion. GitHub, Inc. est aux États-Unis : ces informations en viennent à ta demande, quand tu te connectes, sous le cadre de protection des données UE–États-Unis dont GitHub se prévaut ; le store ne lui envoie rien qu’il ne sache déjà.
- **Ce qui est gardé, et combien de temps** :

| Donnée | Pourquoi | Combien de temps |
|---|---|---|
| Identifiant GitHub, login, nom affiché, adresse de l’avatar | Le compte, la page de l’auteur | Jusqu’à la suppression du compte, puis 30 jours dans les sauvegardes |
| E-mail, facultatif, saisi par toi et vérifié par un lien | Les avis (rejet, revue faite, signalement) | Idem ; effacé dès que tu le retires |
| Session (l’empreinte d’un jeton aléatoire, sa date) | Rester connecté | 30 jours |
| Jeton d’accès GitHub de la session, chiffré | Lire les installations de l’App pendant la session | 8 heures au plus ; effacé et révoqué chez GitHub à la déconnexion |
| Plugins, versions, contrôles, résumés de revue | Le service | Tant que le plugin existe |
| Journal des actions (connexion, adresse, export, suppression, installations de l’App) | La sécurité, les litiges | 1 an |
| Signalements : le plugin et sa version, le motif, ton texte, ton adresse e-mail | La modération, et te répondre ; l’auteur sait qu’un signalement est ouvert, jamais qui l’a fait | 1 an après leur clôture |

- **Les bases légales** : l’exécution des [conditions des auteurs](https://store.escouade.dev/terms) (article 6.1.b du RGPD) pour le compte ; l’intérêt légitime (article 6.1.f) pour le journal des actions et les signalements.
- **Un seul cookie**, celui de la session (`__Host-store_session`, `HttpOnly`, `Secure`, `SameSite=Lax`), strictement nécessaire : pas de bandeau, aucune mesure d’audience. Les avatars sont dessinés par le store (tes initiales), et les images des README copiées sur le store : un visiteur ne charge rien chez GitHub ni chez un tiers.
- **Le compteur d’installations** : quand l’app installe ou met à jour un plugin du store et que tu as accepté les statistiques, elle envoie l’identifiant du plugin, sa version et « installation » ou « mise à jour », sans aucun identifiant ; le store ajoute un au compteur du jour de cette version et ne garde rien d’autre. Ton adresse IP sert le temps de la requête à limiter le débit et à ne compter qu’une fois par jour la même version : le store n’en garde en mémoire, un jour au plus, qu’une empreinte calculée avec une clé tirée à son démarrage, et ne l’écrit nulle part. Sans ton accord, rien ne part. Le catalogue, les archives et la liste de révocation se téléchargent sans cookie ni identifiant.
- **Où** : sur le serveur de Scaleway à Paris, comme ce site ; les sauvegardes dans le stockage objet de Scaleway à Paris. Le reverse proxy garde son journal d’accès comme pour le site (voir [les journaux du serveur](#les-journaux-du-serveur)).
- **Tes droits** : la page de ton compte exporte tes données (un fichier JSON) et supprime ton compte ; ton nom et ton avatar se rectifient chez GitHub et sont relus à la connexion suivante. Pour le reste, et pour t’opposer au journal, écris à [guillaume@gagnaire.dev](mailto:guillaume@gagnaire.dev).

## Ce site

Le code de ce site n’inclut ni cookie ni outil de mesure d’audience. Il garde seulement ton choix de langue dans le stockage local de ton navigateur (la clé `escouade-lang`), pour te laisser sur la bonne langue à ta prochaine visite. Cette valeur reste dans ton navigateur et n’est envoyée nulle part. Comme pour les statistiques, le reverse proxy du serveur garde un journal d’accès de tes visites : voir [les journaux du serveur](#les-journaux-du-serveur).

Les images de ce site, y compris les photos des contributeurs, sont des fichiers du site lui-même : une visite ne charge rien chez GitHub ni chez un tiers.

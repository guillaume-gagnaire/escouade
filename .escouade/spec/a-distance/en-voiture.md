---
title: "Escouade en voiture"
subject: "a-distance"
sources: ["docs/CAR.md (ESC-696, ESC-698, puis ESC-721 : l'étude, les choix C1 à C12 tranchés le 2026-11-28, l'appel sous Android Auto, le découpage CAR-1 à CAR-7 ; § 8.7, ESC-725 : la voix sans fenêtre)","docs/REMOTE.md, « Escouade en voiture, la voix, CAR-3 » (ESC-725)","src-tauri/src/car_voice.rs, crates/escouade-voice-local/src/stream.rs, src/components/settings/CarVoiceOnServer.svelte (ESC-725)","docs/MOBILE.md (M3 le verrou, M5 ce qui part en notification, M9 la dictée, MO-3 le tunnel)","docs/OVERSEER.md (l'autorité du chef)","docs/REMOTE.md (l'API distante, ses portées, les commandes du poste dont la voix)","Réponses de l'utilisateur à a-56 (2026-11-28) : « tout recommandé, à part sur l'UI : je veux un whatsapp : liste d'agents qui tournent sur escouade, et je peux les appeler en vocal pour leur dire quoi faire » ; « nope, on fait tout en vocal ou on fait rien »","developer.android.com : Build calling experiences for Android Auto ; Communication apps ; Core-Telecom et CallsManager ; Telecom framework overview ; ConnectionService, PhoneAccount ; AEP guideline: Android Telecom Framework ; Set up your project ; Car app quality ; Distribute to cars (lus le 2026-11-28)","developer.apple.com : CarPlay Developer Guide (octobre 2026) ; l'autorisation carplay-voice-based-conversation ; Requesting CarPlay entitlements (lus le 2026-11-27)"]
tickets: ["ESC-696","ESC-698","ESC-721","ESC-723","ESC-724","ESC-725","ESC-726","ESC-727","ESC-728","ESC-729"]
decisions: [381]
compared: null
draft: true
---

> **En construction** (2.4). Étude d'ESC-696, révisée par ESC-698, puis par ESC-721 d'après les réponses de l'utilisateur du 2026-11-28 (`docs/CAR.md`). Les tickets CAR-1 à CAR-7 la construisent. **Fait : la part du cœur (CAR-1, ESC-723)** : l'origine d'un message, la liste, l'état de conduite, les refus et `servers.carMode` ; **la voix sans fenêtre (CAR-3, ESC-725)** : la voix d'un appel menée par le cœur, sur le poste et sur un serveur, et la clé d'une voix en ligne posée sur un serveur. Le reste (CarPlay, Android Auto) n'est pas encore dans le produit : sans le natif, seule se voit la mention « Dicté en voiture » d'un message qui en vient.

## Ce que c'est : un « WhatsApp » des agents

Dans la voiture, l'écran montre **la liste des agents qui tournent** sur Escouade, et l'utilisateur **les appelle** à la voix pour leur dire quoi faire, comme on appelle un contact dans WhatsApp.

- **La liste** : **l'Overseer en tête, quand il existe** ; puis les agents lancés, **ceux qui t'attendent** (une autorisation, une question, un plan) d'abord, puis **ceux qui travaillent**. Les agents finis et arrêtés n'y sont pas, ni les projets privés. 12 lignes au plus ; une ligne n'a qu'un nom, un projet et un état (« t'attend », « travaille », et pour l'Overseer au repos « prêt »), aucun texte de message. Là où la stratégie d'un espace interdit la vue agrégée (`servers.aggregateView` à `false`), la liste ne donne que des nombres.
- **L'appel** : toucher un agent l'appelle. On lui parle ; ce qu'on dit part comme un message de l'utilisateur, marqué « dicté en voiture » ; il répond avec **la voix d'Escouade** ; l'écoute reprend seule. On **raccroche** ; l'agent continue son travail. **Un appel à la fois.** L'appel ne montre aucun texte.
- **Tout en vocal ou rien** : la voiture ne se fait sur un système que si l'appel à la voix s'y fait. Il n'y a **aucun repli par une messagerie** lue et dictée par l'assistant du système (ni Siri, ni l'assistant de Google).

## Sur quels systèmes

- **CarPlay** : la catégorie de la conversation à la voix d'Apple (iOS 26.4), seule. La liste en racine, puis l'écran de l'appel (« Parler », « Raccrocher »). Il faut l'autorisation d'Apple, demandée par l'utilisateur.
- **Android Auto** : **seulement par l'appel**. La catégorie de l'appel d'Android for Cars (une liste de contacts, un appel déclaré au système par Telecom, l'écran d'appel d'Android Auto, l'audio tenu par l'app) est en bêta, ouverte au test interne et au test fermé. Rien ne dit encore qu'un appel peut aller à un agent plutôt qu'à une personne : le premier ticket Android l'établit d'abord. **S'il ne s'établit pas, il n'y a pas d'Android Auto.**
- **Android Automotive OS** : hors de la 2.4.

## La voix

- **Par le cœur** (le poste ou le serveur), avec Réglages › Voix : Whisper ou le service en ligne réglé pour entendre, Piper ou la voix réglée pour parler. Le téléphone capte et joue ; le son passe par le tunnel chiffré du téléphone. **Les clés des fournisseurs restent sur le cœur**, jamais sur le téléphone ; sur un serveur, la clé d'une voix en ligne y est posée par un réglage de l'espace.
- **Un appel, une session de voix** : pour un agent ou l'Overseer ; **un appel à la fois par téléphone** (en appeler un autre raccroche le premier) ; l'appel se ferme quand on raccroche, et **après une minute sans parler ni tour en cours**. Le cœur écoute, puis réfléchit (la phrase envoyée à l'agent, « dictée en voiture »), puis parle, puis écoute de nouveau ; un tour qui dure plus de quelques secondes est annoncé une fois (« C'est parti, je te le dis quand c'est fini. ») et sa réponse dite à la fin ; une demande d'autorisation est dite (« il te demande quelque chose, tu répondras à l'arrêt »). La première fois sur un serveur, Whisper et la voix de Piper y sont téléchargés avant la première écoute.
- **Sur un serveur**, Réglages › Voix a un groupe « La voix en voiture, sur Travail » : entendre par Whisper sur Travail ou par un service en ligne, parler par Piper sur Travail ou par une voix en ligne ; la clé du service se pose là et reste dans le fichier de secrets du serveur, jamais redonnée.
- **Repli** : la reconnaissance du téléphone quand le cœur n'entend plus.
- **Une exception à M9** (« l'audio ne part jamais au cœur »), pour la seule voix de la voiture : le son ne part que pendant un appel ; le cœur ne l'entend que pendant qu'il écoute (ce qui arrive pendant qu'il réfléchit ou parle est jeté sans être lu) ; il n'est jamais gardé, ni sur le disque ni dans le journal, qui ne dit que l'ouverture et la fin d'un appel, sans texte ; puis il va au fournisseur réglé comme sur le poste. La dictée de l'app reste M9.
- **Ce qui est dit d'un tour** : le passage pour l'oreille (`<spoken>`) que l'agent écrit déjà en conversation vocale, prévenu que l'utilisateur conduit, sous une garde du cœur qui retire code, tableaux et chemins ; sans passage, « C'est fait. La réponse est sur ton téléphone. »

## La sécurité, qui prime

- **Un mode voiture éteint par défaut**, par espace, qui dit ce qu'il implique (les noms et les réponses dits à voix haute, entendus des passagers ; le son vers le cœur et le fournisseur). Jamais sous `servers.contentlessNotifications` ; la stratégie `servers.carMode` (vraie par défaut, fausse sous `servers.contentlessNotifications`) permet à un espace de l'interdire : la liste et l'appel y sont refusés ; `voice.dictation` coupée y refuse l'appel ; `voice.onlineAllowed` s'applique.
- **Aucun feu vert depuis la voiture, tenu par le cœur** : un message venu de la voiture est marqué (`origin: car`, posé par le natif) ; le cœur refuse, au chef comme pour un agent, d'autoriser une commande (le « oui » dit à une autorisation compris), d'approuver un plan, un feu vert, de valider ou de lancer un ticket, d'ajouter une consigne. Une demande d'autorisation est dite (« je te la garde pour le téléphone ») et attend dans « À toi », sous verrou. Ce qu'un tour né de la voiture veut faire et qui demande un feu vert est refusé (« depuis la voiture : déposé dans À toi ») et déposé dans « À toi », pour un « oui » donné à l'arrêt ; un téléphone qui a dit conduire ne donne aucun feu vert non plus. Le cœur sait qu'un téléphone est en voiture quand il le lui dit, et l'oublie seul après 15 minutes sans nouvelle.
- **Les agents qui agissent sans demander** : un agent en **Bypass** ne reçoit rien de la voiture ; le message attend dans « À toi » (« il agit sans te demander : je te le garde pour le téléphone »). Un agent en **Auto** (le mode par défaut) reçoit le message, mais **chaque demande d'autorisation qu'il pose ensuite ne se répond jamais depuis la voiture** : elle reste dans « À toi », pour l'ordinateur ou le téléphone hors de la voiture, et la voix le dit (« il te demande quelque chose, tu répondras à l'arrêt »).
- **Ce que dit la voix d'un tour** : le passage pour l'oreille, sans bloc de code, tableau, Markdown, chemin ni adresse (un bloc retiré devient « du détail, sur ton téléphone »), coupé au-delà de 600 caractères ; sans passage, « C'est fait. La réponse est sur ton téléphone. » ; un tour en erreur, « L'agent s'est arrêté sur une erreur. »
- Rien sur l'écran verrouillé, rien hors de la projection ; la notification d'un appel sous Android ne porte que le nom de l'agent.

## Le découpage

CAR-1 le cœur en voiture, CAR-2 le Rust du téléphone, CAR-3 la voix sans fenêtre, CAR-4 CarPlay, CAR-5 Android Auto par l'appel (établi d'abord), CAR-6 le rappel d'un agent sous Android Auto (en option, sur un « oui » de l'utilisateur), CAR-7 la publication : environ 28 h d'agent. Restent à l'utilisateur : la demande d'autorisation CarPlay à Apple, le facteur de forme Android Auto dans la Play Console, la clé d'une voix sur un serveur s'il en veut une, et l'essai en voiture.

## La décision

Cette page suit la décision `escouade-en-voiture-2-4-un-whatsapp-des` (proposée par ESC-721, le 2026-11-28) : un « WhatsApp » des agents qui tournent, qu'on appelle à la voix ; tout en vocal ou rien.

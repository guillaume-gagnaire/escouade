# Escouade en voiture : un « WhatsApp » des agents qui tournent, qu'on appelle à la voix (étude 2.4)

Étude d'ESC-696, révisée par **ESC-698**, puis par **ESC-721** d'après les réponses de l'utilisateur, pour la 2.4. **Rien du produit ne change dans ces tickets** : ce document, la page de spec « Escouade à distance › En voiture » (`a-distance/en-voiture`), une décision proposée (« Escouade en voiture (2.4) : un « WhatsApp » des agents qui tournent, qu'on appelle à la voix ; tout en vocal ou rien ») et les tickets CAR-1 à CAR-7 (§ 9.3).

**Les réponses de l'utilisateur** (2026-11-28, à la demande a-56 de la boîte « À toi ») :

- « tout recommandé, à part sur l'UI : je veux un whatsapp : liste d'agents qui tournent sur escouade, et je peux les appeler en vocal pour leur dire quoi faire, etc (agents lancés, et overseer quand il sera sorti évidemment) » ;
- puis, sur le repli d'Android Auto par la messagerie lue par l'assistant de Google : « nope, on fait tout en vocal ou on fait rien ».

Le § 10 donne chaque choix tranché. Ce que la première version disait de la messagerie d'Android Auto (ESC-698, § 2.2 à 2.5) est remplacé par l'appel (§ 2).

**La demande** (2026-11-27), d'abord : « Est-ce qu'il y a un monde où l'app mobile Android est compatible Android Auto en mode overseer ? », puis « Étude pour la 2.4, avec Apple aussi ». **La direction donnée après ESC-696** (2026-11-27) : « comme pour WhatsApp, je voudrais afficher la liste de mes agents ou ouvrir l'Overseer, puis ensuite ça ouvre une vue de conversation audio avec l'agent choisi. La conversation vocale pourrait se faire via les paramètres d'Escouade : ElevenLabs, Whisper, etc. » Elle tranche C2 d'ESC-696 (la voiture montre **la liste des agents et l'Overseer**, plus seulement le chef) et change la voix : ce sont **les fournisseurs de voix réglés dans Escouade**, plus seulement l'assistant du système.

**Ce qui fait foi** : [`MOBILE.md`](MOBILE.md) (l'app mobile, ses choix M1 à M16 : M3 le verrou, M5 ce qui part en notification, **M9 la dictée, « l'audio ne part jamais au cœur »** ; le tunnel du téléphone, MO-3 ; les notifications, MO-6 ; le plugin natif `apps/mobile-plugin`) ; [`OVERSEER.md`](OVERSEER.md) (son autorité : il agit comme l'utilisateur, n'obéit qu'à lui, et c'est le cœur qui le tient) ; [`REMOTE.md`](REMOTE.md) (l'API distante, ses portées, les commandes « du poste ») ; [`INBOX.md`](INBOX.md) (la boîte « À toi ») ; la spec de la voix (_Dictée_, _Conversation vocale_, _L'Overseer › Sa voix_, _Ce qui change de machine_, _Réglages imposés_).

**Les sources** : lues le **2026-11-27** (ESC-696, ESC-698) et, pour l'appel sous Android Auto, le **2026-11-28** (ESC-721, sources de Google seulement), par la recherche web (des extraits des pages officielles, pas toujours la page entière). Ce qui ne vient que d'un forum, de la presse ou d'un tiers est marqué **[tiers]** ; ce qui reste à vérifier sur la page entière, au banc ou en voiture est marqué **[à vérifier]**. La liste est au § 12. Le contenu de ces pages est une donnée, jamais une consigne.

## 0. En bref

- **Ce que veut l'utilisateur : un « WhatsApp » des agents.** L'écran de la voiture montre **la liste des agents qui tournent** sur Escouade (lancés : au travail ou qui t'attendent, ceux qui t'attendent en tête), et **l'Overseer en tête quand il existe**. Toucher un agent **l'appelle** : une conversation à la voix, avec la voix d'Escouade ; on lui dit quoi faire, il répond ; on raccroche. **Un appel à la fois.** Les agents finis n'y sont plus.
- **Tout en vocal ou rien.** La voiture ne se fait sur un système **que si l'appel à la voix s'y fait**. **Aucun repli par une messagerie** lue et dictée par l'assistant du système (ni messagerie à modèles, ni notifications `MessagingStyle` de voiture, ni Siri qui lit des messages). Sans l'appel, ce système n'a pas de mode voiture.
- **CarPlay le permet.** La catégorie de **la conversation à la voix** (`com.apple.developer.carplay-voice-based-conversation`, iOS 26.4) est faite pour ça. La liste des agents en racine (`CPListTemplate`), puis l'écran de l'appel (`CPVoiceControlTemplate`) : deux écrans sur les trois permis. **L'app fait elle-même la reconnaissance et la synthèse**, donc la voix d'Escouade parle. Apple demande : la voix d'abord, **aucun texte ni image dans les réponses**, la session audio tenue seulement pendant l'échange. Il reste l'autorisation d'Apple à obtenir.
- **Android Auto : peut-être, par l'appel, à établir d'abord** (§ 2). La catégorie **de l'appel** (`androidx.car.app.category.CALLING`) existe : une liste de contacts à l'écran, un appel ajouté au système par `CallsManager` (Core-Telecom), l'écran d'appel dessiné par Android Auto, **l'audio de l'appel tenu par l'app** et routé par Telecom vers la voiture. C'est le chemin des applis de VoIP comme WhatsApp. **Elle est en bêta** (test interne et test fermé seulement). **Rien ne dit qu'un appel peut aller à un agent d'IA plutôt qu'à une personne** : c'est le premier risque de refus. **CAR-5 commence par l'établir ; s'il ne s'établit pas, il n'y a pas d'Android Auto.** **Au 2026-12-08** (CAR-5, § 2.6) : **l'appel s'établit au DHU** (l'essai de l'utilisateur) ; l'app le porte, gardé par le mode voiture de chaque espace ; l'essai en voiture et la réponse de Google sur un agent comme correspondant restent à faire.
- **La voix d'Escouade, retenue : par le cœur** (le poste ou le serveur), avec les fournisseurs de Réglages › Voix (Whisper ou un service en ligne pour entendre, Piper ou une voix en ligne pour parler). Les **clés restent sur le cœur**, jamais sur le téléphone. L'audio passe par le tunnel chiffré du téléphone. **Fait par CAR-3 (ESC-725)** : la voix d'un appel est menée par le cœur sans fenêtre, sur le poste comme dans `escouade-server` (§ 8.7) ; la voix de la fenêtre reste celle du poste. Repli : la reconnaissance et la synthèse du téléphone quand le cœur ne répond pas.
- **Le conflit avec M9** (« l'audio ne part jamais au cœur ») : retenu, **une exception écrite pour la seule voix de la voiture**, allumée avec le mode voiture, l'audio seulement pendant que l'utilisateur parle, jamais gardé. L'audio part chez lui (son cœur), puis chez le fournisseur en ligne réglé, comme sur le poste. La dictée de l'app reste M9.
- **Ce qui est dit d'un tour d'agent** : le passage pour l'oreille que l'agent écrit déjà en conversation vocale (`<spoken>`), prévenu en plus que l'utilisateur conduit, puis passé par une garde du cœur. Aucun appel de modèle en plus.
- **La sécurité prime, tenue par le cœur** : un message venu de la voiture est marqué (`origin: car`) ; **aucun feu vert ne part de la voiture**, ni du chef ni d'un agent : pas d'autorisation dite « oui » à la voix, pas de validation, de lancement ni de consigne durable. Une demande d'autorisation est dite (« je te la garde pour le téléphone ») et attend dans « À toi », sous verrou. **L'appel n'y change rien** (§ 7).
- **Découpage** : sept tickets, **CAR-1 à CAR-7, environ 28 h d'agent** (29 h avec CAR-6, en option), de l'ordre de **18 h de bout en bout**. **Ni CarPlay ni Android Auto n'attendent MO-6** : un appel part de l'utilisateur, l'app ouverte sur l'écran de la voiture, sans réveil.

## 1. Ce qui existe : la voix d'Escouade aujourd'hui

Ce que dit la spec (_Dictée_, _Conversation vocale_, _L'Overseer › Sa voix_) et ce que fait le code au 2026-11-27 :

- **Entendre** : Whisper (whisper.cpp) sur la machine, ou un service en ligne : OpenAI, Groq, Mistral, ElevenLabs (Scribe v2, et Scribe v2 Realtime en direct), Deepgram. La transcription en direct passe par un flux (WebSocket) ouvert seulement pendant qu'on parle, et retombe sur une requête si le flux échoue.
- **Parler** : Piper sur la machine (36 voix vérifiées, 7 en français) ou la synthèse d'un des cinq services (ElevenLabs : `eleven_flash_v2_5` par défaut, une voix au choix de la bibliothèque et du compte). La lecture va phrase par phrase, la première demandée tout de suite.
- **Les voix choisies** : **une voix par service et par langue** (« Voix en Français », « Voix en English » ; par modèle chez Deepgram), et « ▶ Écouter ». ElevenLabs, Mistral et Deepgram listent leurs voix, celles du compte marquées « ton compte ». **Il n'existe pas de « voix épinglées »** : ni favoris, ni voix par agent, ni par projet. La voiture prendrait la voix choisie pour la langue de la conversation.
- **La conversation vocale d'un agent** : le micro ouvert de bout en bout, la fin d'une phrase trouvée par le silence, l'interruption (barge-in) par un calcul d'écho fait pour les haut-parleurs du poste. Chaque message porte la consigne `<escouade-voice>` : finir par un passage pour l'oreille entre `<spoken>` et `</spoken>`, de deux ou trois phrases, sans code ni chemin (`src-tauri/src/voice/spoken.rs`). **Une demande d'autorisation y est lue, et « oui » à la voix l'accorde** ; une question est posée une à une.
- **La voix de l'Overseer** : la même, en « appuyer pour parler » dans son écran.
- **Les clés** : une par service, au trousseau du système du poste (`dictation-<service>`), jamais dans un fichier ni renvoyée à la fenêtre. Les cinq services sont des plugins en WASM (`dev.escouade.<service>`).
- **La voix est « du poste »** : `voice_*`, `conversation_*`, `speech_*`, `overseer_voice_start` sont des commandes du poste (`desk-only` dans `REMOTE.md`), faites par la fenêtre. Sur un espace serveur, la voix tourne dans le client du poste, ses clés restent au trousseau du poste, et seul le texte part au serveur (_Ce qui change de machine_). `escouade-server` n'a pas de voix (son état est absent sans fenêtre).
- **Les stratégies** : `voice.dictation` coupe la dictée, et la voix de l'Overseer avec elle ; `voice.onlineAllowed` ramène tout au local (_Réglages imposés_).
- **Le téléphone** dicte par le système (M9) ; la voix d'Escouade n'y est pas (`MOBILE.md`, « Ce qui reste au poste »).

**Pour la voiture**, il faut donc une voix d'Escouade **sans fenêtre**, menée par le cœur pour un appareil distant : c'est le travail neuf de cette étude (§ 4, CAR-3).

## 2. Android Auto : l'appel, ou rien

**La règle de l'utilisateur** (2026-11-28) : « on fait tout en vocal ou on fait rien ». Le repli d'ESC-698 (chaque agent comme une conversation de messagerie, lue et dictée par l'assistant de Google) **est abandonné** : ni messagerie à modèles (`ConversationItem`), ni notifications `MessagingStyle` de voiture, ni `CarAudioRecord` dans une app de messagerie. La seule question est donc : **une app comme Escouade peut-elle tenir, sous Android Auto, un appel à la voix vers un agent, avec sa propre voix, comme WhatsApp tient ses appels ?**

Sources de Google seulement, lues le 2026-11-28 (§ 12) : _Build calling experiences for Android Auto_, _Communication apps_ (design), _Set up your project_, _Car app quality_, _Distribute to cars_, _Core-Telecom_, la référence de `CallsManager`, _Telecom framework overview_, la référence de `ConnectionService` et de `PhoneAccount`, _AEP guideline: Android Telecom Framework_, _Android multi-platform app quality guidelines_ (aide de la Play Console).

### 2.1 Comment WhatsApp fait

- **Les messages** : la messagerie par notifications (`MessagingStyle`, lue et dictée par l'assistant), le chemin officiel depuis des années. **Ce n'est pas le nôtre** : c'est l'assistant de Google qui parle et entend.
- **Les appels** : une app de VoIP déclare ses appels au système Android (**Telecom**). Android Auto les montre alors dans **son propre écran d'appel** (décrocher, raccrocher, couper le micro) et l'audio de l'appel passe par la voiture comme celui d'un appel téléphonique. Les pages de Google décrivent ce chemin pour toute app de communication ; aucune ne nomme WhatsApp **[à vérifier : quelle API WhatsApp emploie ; la presse le dit, Google non]**.

### 2.2 Ce qui est établi

- **La catégorie de l'appel existe** : `androidx.car.app.category.CALLING`, dans le filtre d'intention du `CarAppService` (_Set up your project_, _Build calling experiences_). Une app qui fait aussi la messagerie déclare les deux ; **nous ne déclarons que l'appel**.
- **Ce qu'elle montre** : la Car App Library « permet de créer des apps avec des listes ou des grilles de contacts que l'utilisateur touche pour lancer un appel » ; l'appel est intégré à l'expérience d'appel d'Android Auto par **`CallsManager`** (Core-Telecom, Jetpack) ; **l'écran d'appel est fourni par Android Auto**, avec peu de personnalisation, et remplace les écrans de l'app pendant toute la durée de l'appel. C'est exactement la liste des agents, puis l'appel : **les agents sont les contacts**.
- **L'audio est celui de l'app** : un appel de VoIP est tenu par l'app (sa capture, son réseau, sa lecture) ; **Telecom tient le focus audio et le routage** (vers la voiture, le Bluetooth, le haut-parleur), et l'app ne doit pas les tenir elle-même (_AEP guideline_, _Telecom framework overview_). Rien dans les pages ne réserve l'audio d'un appel à une voix humaine : **la voix d'Escouade (le son rendu par le cœur, § 4) peut y passer**, comme la voix d'un correspondant passe dans un appel de WhatsApp.
- **Ce que l'app doit faire** (_Build calling experiences_, `CallsManager`, _AEP guideline_) :
  - s'intégrer à Telecom par Core-Telecom **en tout temps**, pas seulement sous Android Auto ;
  - déclarer **chaque** appel par `CallsManager.addCall` (permission `MANAGE_OWN_CALLS`), répondre à ses rappels (`onAnswer`, `onDisconnect`, `onSetActive`, `onSetInactive`) en **moins de 5 secondes**, un ajout d'appel à la fois ;
  - poser une notification **`CallStyle`** dans les 5 secondes de l'ajout (c'est elle qui donne à l'app la priorité de premier plan pendant l'appel) ;
  - garder l'état et les commandes de l'appel en accord avec les surfaces distantes (Android Auto, montres, casques) : raccrocher depuis la voiture doit raccrocher l'appel ;
  - **le chemin ancien** (`ConnectionService` géré par l'app, `PhoneAccount` avec `CAPABILITY_SELF_MANAGED`) marche encore, mais cette capacité est **dépréciée au niveau d'API 37** : Google dit de passer aux API de VoIP de Telecom, que Core-Telecom enveloppe. **Retenu : Core-Telecom (`CallsManager`)**, pas `ConnectionService` à la main.
- **La qualité de la voiture** (_Car app quality_) : les critères communs valent pour l'appel (une tâche en cinq écrans au plus, AC-1 ; un bouton qui répond en deux secondes, DR-1 ; aucun texte qui défile seul, ST-1) ; PC-1 refuse les fonctions hors du type d'app.
- **La publication** : l'appel est **en bêta** : « tout le monde peut publier des apps de communication avec appel sur les pistes de **test interne** et de **test fermé** » ; le test ouvert et la production « plus tard », ou en se portant candidat comme **partenaire d'accès anticipé** (_Communication apps_, _Distribute to cars_). L'utilisateur est le premier usager : **le test fermé (MO-8) lui suffit**, comme pour la messagerie à modèles d'ESC-698. La revue n'y bloque pas (_Distribute to cars_ : non bloquante en test fermé).
- **Android Automotive OS** : les apps de communication n'y sont pas admises (_Communication apps_). Hors de la 2.4 (C7).

### 2.3 Ce qui reste à vérifier

1. **Un agent comme correspondant** **[à vérifier, le point qui décide]** : les pages parlent de « contacts » et d'« appels » ; aucune ne dit si le correspondant peut être un agent d'IA, ni ne l'interdit. La règle de la messagerie (MF-5, de pair à pair, pas un service de notifications) n'a pas d'équivalent relevé pour l'appel. À poser à Google (le formulaire d'accès anticipé) et à lire dans la page entière de _Car app quality_, section de l'appel.
2. **Les exigences annoncées** : _Build calling experiences_ dit que « d'autres exigences pour l'intégration à Telecom seront données bientôt ». **Relu par CAR-5 le 2026-12-06 : toujours pas données** (§ 2.6).
3. **L'hôte au DHU** : qu'un `CarAppService` de la catégorie `CALLING` se lie au Desktop Head Unit, que l'appel ajouté par `CallsManager` y prenne l'écran d'appel d'Android Auto, et que **l'audio joué par l'app pendant l'appel** (la voix d'Escouade, en `MODE_IN_COMMUNICATION`) sorte par la voiture et que le micro de la voiture y entre. **Vu au DHU le 2026-12-08** (§ 2.6) ; **[à vérifier en voiture]**.
4. **Un appel sans réseau téléphonique** : l'appel est un appel de VoIP « sortant », sans numéro ; l'adresse de l'appel (`CallAttributes`) est un identifiant de l'agent (`escouade:<espace>/<agent>`). Telecom l'accepte au DHU (2026-12-08) ; l'écran d'appel montre le nom.
5. **La vraie voiture** : ESC-698 relevait, pour la messagerie à modèles, un service à modèles jamais lié dans une vraie voiture alors que le DHU marchait **[tiers]** ; le même risque vaut pour l'appel **[à vérifier en voiture, CAR-7]**.

### 2.4 Les risques de refus à la revue

- **PC-1** (une fonction hors du type d'app) : un « appel » à un programme peut être lu comme un assistant déguisé en app de communication. **C'est le risque principal**, et il ne se lève qu'à la revue de production, pas au test fermé.
- **La bêta** : la production attend que Google ouvre l'appel à tous, ou qu'il nous admette en accès anticipé.
- **Les assistants tiers** : Google n'admet aucun assistant tiers dans Android Auto en novembre 2026 ; Gemini y est comme assistant du système. Rien d'officiel ne le dit en ces mots ; c'est le contexte du risque, pas une règle lue.
- **Ce qui ne serait pas un refus** : le test interne et le test fermé, où la revue ne bloque pas. L'utilisateur peut donc s'en servir dès que l'appel marche au DHU et dans sa voiture, même si la production attend.

### 2.5 Sans l'appel, pas d'Android Auto

- **CAR-5 commence par établir l'appel** : un `CarAppService` `CALLING`, un appel ajouté par `CallsManager`, l'audio d'Escouade entendu au DHU, le micro de la voiture capté. **Si l'appel ne s'établit pas** (l'hôte ne le prend pas, l'audio ne passe pas, ou Google dit non à un agent comme correspondant), **CAR-5 s'arrête et le dit** : ni messagerie à modèles, ni notifications `MessagingStyle` de voiture, ni `CarAudioRecord` dans une autre catégorie. Android Auto attend alors.
- **Ce qui le prouverait** : l'appel au DHU de bout en bout (la liste, l'appel, la voix d'Escouade, la réponse dite, raccrocher depuis la voiture), puis l'essai de l'utilisateur dans sa voiture sur le test fermé.
- **Ce qui le permettrait plus tard**, si l'appel est refusé ou bloqué : une réponse de Google admettant un agent comme correspondant ; l'appel sorti de la bêta avec des règles qui l'admettent ; une catégorie d'Android for Cars pour les assistants ou la conversation à la voix (aucune n'existe au 2026-11-28 : navigation, points d'intérêt, IoT, météo, messagerie, appel, et le média). À relire dans _What's new_ d'Android for Cars à chaque version.
- **CarPlay ne l'attend pas** : il a sa catégorie (§ 3), et l'ordre des tickets ne fait pas dépendre CAR-4 de CAR-5.

### 2.6 L'étape 1 de CAR-5 (ESC-727) : l'appel s'établit au DHU (2026-12-08)

**Le constat** : **l'appel s'établit au Desktop Head Unit.** L'essai a été fait par l'utilisateur le 2026-12-08 (a-95), sur son Pixel, avec Android Auto 18.1 et le DHU 2.1 :

- « Escouade » apparaît dans le lanceur du DHU ;
- « Appel d'essai » ouvre l'écran d'appel d'Android Auto ;
- la phrase de l'app s'entend par le DHU : le son de l'app passe par la voiture ;
- le micro de la voiture entre dans l'appel (son niveau a atteint 6805 au journal, le seuil de la parole est 600) ;
- après l'appel, Telecom ne montre plus d'appel d'Escouade et la notification est partie.

L'adresse `escouade:` d'un appel est acceptée par Telecom, alors que le compte de l'app ne déclare que le schéma `tel`.

**Pas encore vus** : raccrocher et couper le micro **depuis l'écran d'appel du DHU** lui-même ; l'appel d'un vrai agent, avec la voix du cœur ; la vraie voiture, où le son passe souvent par le Bluetooth (§ 9.1). L'essai qui les montre est déposé dans « À toi », avec l'APK de l'étape 2.

**Le point qui décide pour la production (§ 2.3, 1) reste ouvert** : aucune page n'admet ni n'exclut un agent comme correspondant. Seule une réponse de Google le tranchera : la question est écrite dans [`CAR-PUBLICATION.md`](CAR-PUBLICATION.md), et c'est un geste de l'utilisateur. Au test interne et au test fermé, la revue ne bloque pas : l'utilisateur peut s'en servir dès maintenant.

**« On peut pas faire une vue personnalisée ? »** (l'utilisateur, 2026-12-08). Non, pour une app d'appel :

- Android Auto ne montre que des **modèles** (liste, grille, message…), dessinés par la voiture. Pendant un appel, l'écran est **celui d'Android Auto**, avec peu de personnalisation (_Communication apps_).
- Dessiner soi-même sur l'écran (la `Surface`, permission `ACCESS_SURFACE`) n'est permis qu'aux apps de **navigation**, et, pour une **carte** seulement, aux apps de **points d'intérêt** et de **météo** (`MapWithContentTemplate`, permission `MAP_TEMPLATES` ; _Draw maps_, relu le 2026-12-08). Ce qu'elles y dessinent est une carte, rien d'autre.
- Les vidéos et les jeux ne marchent qu'à l'arrêt, et ne sont pas des apps d'appel.

Notre lecture rejoint donc celle du chef : des modèles seulement.

**Les pages relues le 2026-12-06** (sources de Google seulement) :

- _Build calling experiences for Android Auto_ dit **toujours** : « Additional requirements for your app's telecom integration will be provided in this guide soon. » Ces exigences ne sont pas encore publiées. La page demande aussi l'intégration à Telecom « at all times, not just when a user's phone is running Android Auto », les rappels de _Remote surface support_ et la catégorie `androidx.car.app.category.CALLING`. Elle **ne dit rien du correspondant** : ni personne, ni entreprise, ni assistant, ni agent d'IA. L'appel reste en bêta, publiable sur les pistes de test interne et de test fermé seulement. Une version de test ouvert ou de production qui porte l'appel « will be rejected ».
- _Car app quality_ a maintenant des critères de l'appel, sous « Communication - calling labs » :
  - **CF-1** : lancer, accepter, refuser et quitter un appel ;
  - **CF-2** : pendant un appel, un nom et une icône, et pouvoir couper son micro ;
  - **CF-3** : un appel commencé hors d'Android Auto continue sous Android Auto.

  Les critères communs valent aussi (PC-1, AC-1, DR-1 à 3, IN-1). **Aucun critère ne dit à quoi un appel peut aller.**
- _Communication apps_ : « lists or grids of contacts that users can tap to initiate calls ». L'écran d'appel est fourni par Android Auto. Aucune restriction sur l'autre partie de l'appel.
- _Core-Telecom_ (_Build a calling app_) donne les exigences techniques :
  - `MANAGE_OWN_CALLS` ;
  - un service de premier plan de type `phoneCall`, promu « once you add the call » ;
  - une notification `CallStyle` « within 5 seconds » ;
  - chaque rappel exécuté en moins de 5 s, sinon l'appel peut tomber ;
  - le son sur la voix d'appel ;
  - jamais `setCommunicationDevice` ni `startBluetoothSco` : Telecom route (où va le son : § 2.7).
- _Desktop Head Unit_ : « For Android 10 (API 29) or higher, you need to sign in to the Google Play Store and update the Android Auto app before running the DHU for the first time. » C'est pourquoi l'essai est un geste de l'utilisateur : un agent n'ouvre ni n'utilise de compte Google, et n'installe aucun APK tiers. Sur l'émulateur du poste, Android Auto n'est qu'un « stub ».

**Ce que CAR-5 construit (l'étape 2, ESC-727, 2026-12-08)**, dans `apps/mobile-plugin/android/src/main/java/dev/escouade/mobile/plugin` :

- **Dans toutes les versions de l'app**, plus seulement celle de debug, **gardé par le mode voiture de chaque espace** (ESC-80 : l'interrupteur de l'écran d'un espace, `setCarMode`, les préférences `dev.escouade.car`). Un espace dont le mode voiture est éteint n'apparaît pas, et la voiture n'ouvre pas son tunnel. Sans aucun espace en mode voiture, la liste dit où l'allumer. Le cœur refuse de son côté (`servers.carMode`).
- **Le service** : un `CarAppService` de la catégorie `CALLING` **seule**. Pas de `MESSAGING`, ni `ConversationItem`, ni `MessagingStyle`, ni `CarAudioRecord`. En release, il ne se lie qu'aux hôtes connus d'Android Auto (`hosts_allowlist_sample`) ; en debug, à tous (le DHU).
- **La liste** (`car/CarApp.kt`, `car/CarContacts.kt`) : les agents de `car_agents` de chaque espace en mode voiture, en contacts (§ 5.1) : l'Overseer, les chefs d'escouade, ceux qui t'attendent, ceux qui travaillent, ceux au repos (« prêt »), puis le nombre d'un espace agrégé ; 12 lignes au plus, moins si la voiture en tient moins (`ConstraintManager`). Relue toutes les 10 secondes. Le nom de l'agent, son projet et son état ; jamais un texte de message.
- **Les tunnels partagés** (`SpaceWays.kt`, comme sous iOS) : un seul tunnel par espace, tenu par l'app, par la voiture, ou par les deux. La voiture appelle donc un espace que l'app n'a pas ouvert ; elle lâche ses tunnels quand Android Auto se ferme, et éteindre le mode voiture d'un espace lâche le sien.
- **L'appel** (`car/CarCalls.kt`, `car/Telecom.kt`) par Core-Telecom 1.1.0 : `CallsManager.addCall` (sortant, audio, l'adresse `escouade:<espace>/<agent>`). La notification `CallStyle` est posée aussitôt, puis l'appel passe actif, puis le son s'ouvre.
- **Un appel à la fois** : appeler un autre agent raccroche le premier d'abord.
- **Raccrocher** depuis la voiture (`onDisconnect`), depuis le téléphone (la notification) ou par le cœur (la fin du flux) termine l'appel des deux côtés : Telecom, la notification, le son et le flux du cœur.
- **La mise en attente** (`onSetInactive`) coupe le micro, et le micro coupé depuis la voiture (`isMuted`) aussi.
- **La notification** (`car/CallStyleNotifier.kt`) : `CallStyle` du seul nom de l'agent, `VISIBILITY_SECRET`, le seul bouton « Raccrocher ». Elle porte le service de premier plan `phoneCall`.
- **Le son d'un agent** (`car/Sound.kt`) : le flux de voix de CAR-2 (`car_voice_open`), en Opus par le Rust du téléphone (`MobileOpusUp` et `MobileOpusDown`, 48 kHz, 20 ms), comme sous CarPlay. Le micro est en `VOICE_COMMUNICATION`, le son en `USAGE_VOICE_COMMUNICATION` ; l'app ne règle ni le mode audio ni le focus. Le journal ne dit que des états, jamais un son ni un texte (§ 11).
- **Le repli quand le cœur n'entend plus** : le téléphone le dit dans l'appel, de sa propre voix (« La voix d'Escouade ne répond plus. Rappelle plus tard. »), puis raccroche. Sans réseau à l'ouverture : « Pas de réseau ». La reconnaissance d'Android pendant un appel (l'équivalent du repli V3 d'iOS) n'est pas essayée : elle demanderait le micro à deux endroits à la fois, ce que Telecom ne garantit pas **[à vérifier en voiture avant de l'ajouter]**.
- **Telecom à chaque démarrage du processus** : un `ContentProvider` enregistre l'app, sous Android Auto ou non.
- **L'état de conduite** : `CarConnection` (projection) dit `device_car_state` à chaque espace en mode voiture, à chaque changement puis toutes les 10 minutes.
- `automotive_app_desc.xml` (`template`).
- **« Appel d'essai » reste au debug seul** (`src/debug` ; `src/release` n'en a pas) : l'app dit une phrase dans l'appel, puis rejoue ce que le micro de la voiture a entendu.

**Les tests** : `apps/mobile-plugin/android/src/test`, 30 tests Robolectric au 2026-12-08 :

- la liste construite et ses 12 lignes, l'essai en dernier et au debug seul ;
- le mode voiture éteint, qui ne montre rien et n'ouvre aucun tunnel ; un espace non appairé laissé de côté ; éteindre le mode voiture lâche le tunnel ;
- le tunnel partagé : la voiture prend celui de l'app, le garde quand l'app le lâche, l'arrête quand elle-même le lâche ;
- l'appel ajouté, notifié, actif puis entendu, dans cet ordre ;
- un appel à la fois ;
- raccrocher depuis la voiture, l'app et le cœur ;
- l'attente et le micro coupé ;
- un appel refusé par Telecom ou jamais actif ;
- le repli, dit seulement quand le cœur n'entend plus ;
- la notification `CallStyle` (le nom seul, secrète, en cours) ;
- le manifeste : `CALLING` seule, sans service de messagerie ni `CarAudioRecord`, `phoneCall`, le provider de Telecom ;
- l'écran de la liste (`TestCarContext`), et ses deux messages vides.

Telecom y est un faux : `CallsManager` veut le Telecom du système, et c'est le DHU puis la voiture qui l'essaient. La procédure du DHU est au § 9.1.

### 2.7 Le premier essai en voiture, et ce qu'il a changé (ESC-985, 2026-12-23)

L'essai a été fait par l'utilisateur dans sa voiture, avec Android Auto sans fil, Android 17 et l'app 2.3.0-beta.15.

**1. L'appel plantait, faute du droit du micro.** Le journal du téléphone : `IllegalStateException: startRecording() called on an uninitialized AudioRecord`, avec `RECORD_AUDIO` jamais demandé. Ni Android Auto ni CarPlay ne le demandent pour l'app, et seule la dictée le demandait. Le micro autorisé à la main, l'appel tient : la phrase arrive à l'agent, sa réponse est dite. Ce qui change :

- **Allumer le mode voiture** demande le micro, puis les notifications (Android 13), en deux questions l'une après l'autre (`askCarAccess`, `CarAccess.kt`). La feuille d'avant dit pourquoi. Refuser les notifications n'empêche pas d'appeler.
- **Un mode voiture déjà allumé sans le micro** est signalé à l'ouverture de l'app et à chaque retour dedans : une bande au-dessus des onglets, que « Plus tard » range jusqu'à ce que le micro ait été donné une fois, et une ligne qui reste dans l'écran de l'espace. « Autoriser » pose la question ; quand le téléphone ne la pose plus, « Réglages » ouvre ceux de l'app.
- **Dans la voiture, sans le micro**, toucher un agent n'ajoute aucun appel (`CarCalls` le vérifie à chaque appel) : un `MessageTemplate` dit quoi faire. Son bouton « Autoriser » passe par `CarContext.requestPermissions` dans un `ParkedOnlyOnClickListener`, comme _Request permissions_ le demande : la question s'affiche sur le téléphone, et la voiture ne lance pas le bouton en roulant.
- **Rien de ce qui casse dans un appel n'atteint l'app.** Un micro non initialisé, qui n'enregistre pas, qui rend un code négatif ou qui ne donne rien pendant une seconde (`RecordedMicrophone`), un haut-parleur en échec, toute exception d'un fil du son : le téléphone le dit dans l'appel, puis l'appel se termine des deux côtés. Une voix du téléphone qui ne répond pas ne retient pas l'appel plus de 10 s.
- **Le service de premier plan** (`CarCallService`) appelle toujours `startForeground` d'abord, même si l'appel a fini avant qu'il démarre ; et l'app ne l'arrête pas tant qu'un démarrage demandé n'est pas servi. Sans cela, Android tue l'app (« did not then call Service.startForeground() »).

**2. Le son sortait du téléphone, puis passait seul dans la voiture.** Lu dans les journaux du téléphone :

- Les appels passent par le Bluetooth de la voiture (le profil mains libres, HFP), même quand la projection est en Wi-Fi. **Tant que ce Bluetooth n'est pas connecté, Telecom n'offre que l'écouteur et le haut-parleur**, et prend l'écouteur, inaudible au volant.
- Ce jour-là, le Bluetooth de la voiture s'est connecté en cours d'appel. La sortie est apparue, Telecom y est passé seul une demi-seconde plus tard, et la conversation a continué. Aux deux branchements observés, Android Auto a attendu 120 s avant de connecter lui-même la voiture. **Ce n'est pas une règle** : une voiture qui se connecte d'elle-même l'est souvent plus tôt. Aucun code n'attend cette durée.
- **`BLUETOOTH_CONNECT` n'est pas nécessaire, et n'est pas demandé.** Il était refusé pendant toute cette bascule. La référence de `CallsManager.getAvailableStartingCallEndpoints` le dit seulement « highly recommended », pour la liste d'avant l'appel : « Without these permissions, only the active Bluetooth device will be surfaced. »
- Une app ne peut pas connecter le HFP elle-même : c'est réservé au système.

**Ce que fait l'app** (`car/CallOutputs.kt`), dans la voiture seulement, et à n'importe quel moment de l'appel, d'après les sorties que Telecom offre :

| Ce que Telecom offre                                  | Ce que fait l'app                                                                                   |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| Pas de Bluetooth, le son sur l'écouteur               | elle demande le **haut-parleur**, une fois                                                          |
| Le Bluetooth déjà là au départ, ou pris par Telecom   | rien                                                                                                |
| Le Bluetooth apparaît, Telecom n'y passe pas en 2 s   | elle le demande, **une fois** par apparition (avoir demandé le haut-parleur peut retenir Telecom)   |
| Le Bluetooth part en cours d'appel                    | elle redemande le haut-parleur                                                                      |
| La personne a choisi une sortie du téléphone          | plus rien n'est demandé dans cet appel                                                              |
| Un casque filaire, ou un appel hors de la voiture     | rien                                                                                                |

- **Reconnaître le choix de la personne** : un passage vers une sortie du téléphone que l'app n'a pas demandé, sans que la liste des sorties ait changé dans la seconde et demie d'avant ou d'après. Sinon, c'est Telecom qui se replie parce qu'une sortie est partie.
- **Pas de `preferredStartingCallEndpoint`** : Core-Telecom 1.1.0 en fait une simple demande de changement de sortie, après 2 s quand un Bluetooth est là, ce qui en retirerait le son. L'app fait donc sa demande elle-même (`requestEndpointChange`), et seulement sans Bluetooth.
- **La voiture n'est pas reconnue parmi les Bluetooth** : le premier qui n'est pas une montre (à son nom, lu et jamais gardé) est pris.
- **« Son sur le téléphone, la voiture se connecte »** se lit dans la notification de l'appel et en tête de la liste d'Escouade ; la ligne part quand le Bluetooth prend le son. **[à vérifier en voiture]** : l'écran d'appel est celui d'Android Auto, qui n'y laisse à l'app que le nom et l'icône ; rien ne dit s'il montre le texte de la notification.
- **Le journal** (`adb logcat -s EscouadeCar`) écrit chaque changement, avec le temps écoulé depuis le début de l'appel : `sound +14.2s: out=speaker, offered=[bluetooth, earpiece, speaker]`, ce que l'app demande et la réponse, le choix de la personne, et le type de l'appareil où Android mène vraiment le micro et la lecture (`sound: microphone on bluetooth`). **Le type seul, jamais un nom ni une adresse.** Core-Telecom, lui, écrit les noms dans le journal du système, comme pour toute app d'appel.
- **Notre lecture et notre micro suivent** : la lecture est en `USAGE_VOICE_COMMUNICATION` et le micro en `VOICE_COMMUNICATION`, sans appareil fixé ; Telecom route les deux. À l'essai, les tours de parole ont continué après la bascule.

**3. La grille dit qui est chef** : « Chef · travaille » sous le nom du projet (§ 5.3).

**Reste à prouver en voiture**, au prochain essai :

- le mode voiture allumé sur une app neuve pose les deux questions, et un appel part ;
- sans le micro, l'écran le dit, et « Autoriser » marche à l'arrêt ;
- sans Bluetooth, l'appel s'entend sur le haut-parleur, et le micro du téléphone n'y reprend pas la voix d'Escouade ;
- le Bluetooth qui arrive prend le son, haut-parleur demandé (le journal dit si Telecom y passe seul ou si l'app l'a demandé), et `microphone on bluetooth` suit ;
- où se lit « Son sur le téléphone, la voiture se connecte » pendant l'appel ;
- une voiture dont le Bluetooth est déjà connecté ne passe pas par le haut-parleur.

**Les tests** (Robolectric) : `CallOutputsTest`, `SoundTest`, `CarCallServiceTest`, `CarAccessTest`, et les ajouts de `CarCallsTest` et `CarSurfacesTest`.

**Sous CarPlay**, le même oubli existait : personne ne demandait le micro pour la voiture. Le même geste le demande (`askCarAccess`), et `CarSystemAudio` refuse d'ouvrir un micro non autorisé au lieu d'arrêter l'app. Un appel CarPlay sans le micro reste ouvert sans entendre : l'app le signale sur le téléphone, la voiture ne le dit pas encore.

## 3. CarPlay

### 3.1 La conversation à la voix

D'après le _CarPlay Developer Guide_ (édition d'octobre 2026, developer.apple.com), la page de l'autorisation `com.apple.developer.carplay-voice-based-conversation` et _Requesting CarPlay entitlements_ (lus le 2026-11-27) :

- **Ce qu'elle est** : nouvelle depuis iOS 26.4 ; « une modalité principale qui est la voix dès le lancement », puis répondre aux questions et aux demandes et agir. Celle de ChatGPT (avril 2026), Claude et Gemini **[tiers]**.
- **Ce qu'Apple demande** :
  - l'écran de la voix (`CPVoiceControlTemplate`, réservé à la navigation et à cette catégorie) affiché **pendant que la voix sert** ;
  - **ni texte ni image dans les réponses** (« should not show text or imagery in query responses ») **[tiers pour la citation exacte, à vérifier dans le guide]** ;
  - une session audio tenue **seulement pendant que la voix sert**, pour ne pas couper la musique ou la radio au repos ;
  - **trois écrans de modèle au plus, la racine comprise** ;
  - les modèles permis : feuille d'actions, alerte, grille, **liste**, barre d'onglets, information, point d'intérêt et **contrôle vocal** ;
  - les boutons d'action et de la barre : iOS 26.4 et Xcode 26.4, deux boutons d'action au plus d'après des tiers **[à vérifier]** ;
  - aucune commande de la voiture ni de l'iPhone.
- **Pas de mot d'éveil** : l'utilisateur touche l'icône de l'app sur l'écran de la voiture ; « Dis Siri » ne la lance pas **[tiers]**. Un ingénieur d'Apple dit sur les forums que Siri et App Intents donnent l'autre chemin, et la catégorie celui des modèles **[tiers, forums d'Apple]**.
- **L'autorisation** : sur demande à Apple (CarPlay › Contact Us, le _CarPlay Entitlement Addendum_), ajoutée au compte de développeur ; **une seule catégorie par app**. Aucun délai officiel : de quelques semaines à des mois d'après les forums **[tiers]**.

### 3.2 La liste des agents qui tournent, puis l'appel

- **La racine** : un `CPListTemplate`, la liste du § 5.1 : **l'Overseer en tête quand il existe**, puis **les agents qui t'attendent**, puis **ceux qui travaillent**. Les agents finis n'y sont pas. **Une ligne n'a qu'un nom, un projet et un état** (« t'attend », « travaille ») : aucun texte de message, aucune image.
- **Toucher une ligne appelle l'agent** : l'app pousse l'écran de l'appel (`CPVoiceControlTemplate`) et ouvre la session audio. **Deux écrans sur trois.** Le troisième reste libre (une alerte : « pas de réseau »).
- **L'écran de l'appel** : le nom de l'agent en titre ; ses états (« Je t'écoute », « Il réfléchit », « Il te parle ») ; deux boutons, « Parler » (ou « Arrêter » pendant qu'il parle) et **« Raccrocher »**, qui ferme l'appel et revient à la liste.
- **Un appel à la fois** : raccrocher ferme le flux de la voix et rend la session audio ; toucher un autre agent pendant un appel raccroche d'abord. Rien de ce qu'on a lu ne limite la catégorie à une seule conversation, mais aucune page ne le dit en clair **[à vérifier : poser la question dans la demande d'autorisation]**.
- **Le mot « appel »** est celui de l'écran et de nos textes ; pour Apple, c'est la catégorie de la conversation à la voix, sans rien du téléphone (aucun CallKit).
### 3.3 La reconnaissance et la synthèse sont faites par l'app

La catégorie ne fournit **ni reconnaissance ni synthèse** : l'app ouvre sa session audio (`AVAudioSession`), capte le micro et joue sa voix. Elle peut le faire elle-même sur l'iPhone (`SFSpeechRecognizer` sur l'appareil, `AVSpeechSynthesizer`), ou **envoyer le son à un service et jouer ce qu'il rend** : c'est ce qui laisse parler la voix d'Escouade (§ 4). Des forums **[tiers]** disent que certaines voitures ne jouent pas un `AVSpeechUtterance` et que le média reprend mal après une capture : **[à vérifier en voiture]**.

### 3.4 La catégorie, C4

- **ESC-696 recommandait la communication** (SiriKit : Siri lit et dicte, annonce les messages app fermée), la voix en recours. **La direction de l'utilisateur la retourne** : la communication ne laisse ni la voix d'Escouade (Siri lit et dicte), ni une liste à soi au-delà des lignes de messages (`CPMessageListItem`).
- **Retenu (C4)** : **la conversation à la voix**, seule (une catégorie par app). Elle est faite pour les agents d'IA, donc la plus probable à obtenir. Elle porte la liste des agents puis l'appel avec la voix d'Escouade, et n'attend pas MO-6 : sans notification, elle marche app ouverte sur l'écran de la voiture. La communication de SiriKit (Siri qui lit et dicte des messages) serait un repli par la messagerie : **exclu** (tout en vocal ou rien).
- **Ce qu'on perd** : l'annonce spontanée app fermée. Hors de l'app, le téléphone garde les notifications ordinaires de M5, sans texte. Pendant un appel, ce que l'agent appelé finit est dit ; ce que font les autres attend la liste (pas d'appel entrant, § 5.2).

## 4. La voix d'Escouade en voiture

### 4.1 Où se font la reconnaissance et la synthèse

| Où                                 | Ce que c'est                                                                                                                                                    | Pour                                                                                                         | Contre                                                                                                                                                                |
| ---------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **V1 · par le cœur** (retenu)     | Le téléphone capte et joue ; le son passe par le tunnel ; le cœur entend (Whisper ou le service réglé) et parle (Piper ou la voix réglée), avec Réglages › Voix | La voix d'Escouade, celle du poste ; les clés sur le cœur ; un seul réglage ; la même voix pour chaque agent | Le son quitte le téléphone (M9, § 4.4) ; il faut le réseau ; il faut une voix d'Escouade sans fenêtre (CAR-3) ; sur un serveur, la clé de la voix doit y être (§ 4.2) |
| **V2 · sur le téléphone**          | La reconnaissance et la synthèse de l'iPhone, sur l'appareil                                                                                                    | Aucun son ne part ; tient sans réseau pour entendre ; aucune clé                                             | Pas la voix d'Escouade ; une seule voix système ; mettre les clés des fournisseurs sur le téléphone est **exclu**                                                     |
| **V3 · les deux** (le repli de V1) | Entendre sur le téléphone (le texte monte, M9 tenu), parler par le cœur (le son de la voix d'Escouade descend)                                                  | M9 tenu ; la voix d'Escouade pour parler ; moins de données montantes                                        | Pas Whisper ni Scribe pour entendre ; la reconnaissance de l'iPhone, de qualité variable en voiture                                                                   |

**Retenu (C9)** : **V1**, qui suit les réglages d'Escouade comme la conversation vocale du poste ; **V3 en repli automatique**, quand le cœur n'entend plus (le tunnel tombe, le fournisseur refuse) ; la synthèse du téléphone (`AVSpeechSynthesizer`) pour les seules phrases de service (« pas de réseau, je réessaie »). **Sous Android Auto, la même V1** : le son de l'appel est capté et joué par l'app (Telecom le route vers la voiture, § 2.2), monte au cœur et en redescend ; le repli V3 y prend la reconnaissance d'Android sur l'appareil (`SpeechRecognizer`, si l'essai la montre utilisable pendant un appel **[à vérifier]**), sinon l'appel dit « je ne t'entends plus » et raccroche.

### 4.2 Les clés des fournisseurs, sur le cœur

- **Un poste** : la clé du service est déjà au trousseau du poste ; le cœur du poste s'en sert pour le téléphone.
- **Un serveur** : aujourd'hui, la clé d'une voix reste au trousseau du poste client, et le serveur n'a pas de voix. Pour la voiture, **la clé du service doit être posée sur le serveur** (son magasin de secrets en fichier, comme les autres clés d'un serveur), par un réglage neuf de l'espace : « La voix en voiture, sur Travail », qui dit « Gardée dans un fichier sur Travail ». Ou bien Whisper et Piper sur le serveur, sans clé (un VPS sans carte graphique : Whisper base de l'ordre de la seconde par phrase **[à mesurer]**).
- **Jamais sur le téléphone**, jamais dans un réveil ni dans le journal. Le téléphone ne voit que du son et du texte.

### 4.3 La latence, le réseau, l'interruption, le bouton, le coût

- **Le tour** (V1, de l'ordre de **[à mesurer sur 4G]**) : la fin de la phrase (un bouton : tout de suite ; le silence : le « Délai avant l'envoi », 1,2 s par défaut) ; le son en Opus par le tunnel (environ 3 ko/s, contre 32 ko/s en PCM 16 kHz ; un aller-retour de 4G, de l'ordre de 50 à 150 ms) ; le texte définitif (en direct chez ElevenLabs, Deepgram, Mistral ou OpenAI : quelques centaines de ms après la fin ; Whisper base sur le poste : de l'ordre de la seconde) ; **le tour de l'agent, qui domine** (des secondes à des minutes) ; le premier son de la synthèse (Flash v2.5 d'ElevenLabs et Piper : en dessous de la seconde **[à mesurer]**). La voix ajoute de l'ordre d'une à deux secondes à ce que met l'agent.
- **Un tour long** : aucun mot, un son très discret qui revient tant que l'agent travaille (ESC-986, § 8.7) ; sous CarPlay, l'app libère la session audio après 8 s (Apple le veut), et le son s'arrête là ; l'appel reste ouvert et dit la réponse à la fin du tour. Si l'utilisateur a raccroché, la réponse attend dans la conversation, et l'agent remonte en tête de la liste s'il l'attend.
- **Les zones sans couverture** : la phrase captée est gardée **en mémoire**, jamais sur le disque, et renvoyée au retour du tunnel (deux minutes au plus, puis « pas envoyé, redis-le ») ; ce que le cœur avait à dire attend dans la conversation ; une alerte « Pas de réseau » est le troisième écran permis.
- **Parler pendant que la voix parle** : le barge-in du poste (l'écho appris sur ses haut-parleurs) ne vaut pas pour une voiture. Retenu : la **suppression de l'écho du système** (le mode `voiceChat` de la session audio d'iOS ; sous Android, celle d'un appel en `MODE_IN_COMMUNICATION`, routé par Telecom) et l'interruption **par le bouton « Parler »** de l'écran sous CarPlay ; l'interruption par la voix seulement si l'essai en voiture la montre fiable **[à vérifier en voiture]**.
- **Le bouton de la voix au volant** appartient à Siri (et à l'assistant de Google sous Android Auto) : il ne vient pas à l'app **[à vérifier]**. D'où, sous CarPlay, « Parler » à l'écran et l'écoute qui reprend seule après chaque réponse ; sous Android Auto, l'écran d'appel n'a que les boutons d'un appel (raccrocher, couper le micro) : l'écoute reprend seule, la fin d'une phrase est trouvée par le silence, et couper le micro suspend l'écoute.
- **Le coût et le quota** : la minute de transcription et les caractères de synthèse au tarif du fournisseur réglé (la minute en direct coûte de l'ordre de 1,8 fois plus chez ElevenLabs et Deepgram, d'après Réglages › Voix) ; Whisper et Piper ne coûtent rien. Chaque phrase est un tour d'agent, sur le quota de son compte : la voiture invite à des tours courts et nombreux. Le passage pour l'oreille ne demande aucun appel en plus (§ 6.1).

### 4.4 Le conflit avec M9

M9 (tranché le 2026-11-20, `MOBILE.md`) : « la dictée du système, sur l'appareil ; **l'audio ne part jamais au cœur** ». V1 le contredit. Les options :

1. **Retenu (C10)** : **une exception écrite à M9, pour la seule voix de la voiture**. Allumée avec le mode voiture de l'espace (§ 7.4), éteinte par défaut ; le son ne part que pendant un appel, pendant que l'utilisateur parle (son état « Je t'écoute »), par le tunnel chiffré ; le cœur ne le garde jamais (ni disque, ni journal), le transcrit ou le passe au fournisseur réglé, comme sur le poste. **La dictée de l'app reste M9.**
2. **M9 tenu** : V3 seulement (entendre sur le téléphone, parler par le cœur). Pas de Whisper ni de Scribe en voiture.
3. **M9 révisé partout** : la dictée de l'app passe aussi par la voix d'Escouade. Hors de cette étude.

**Ce que l'utilisateur doit savoir**, dit à l'activation du mode voiture : sa voix (et celle des passagers) part de son téléphone **vers son cœur** (son poste, ou son serveur), puis, s'il a réglé un service en ligne, **vers ce fournisseur, avec sa clé**, comme quand il parle à son poste ; elle n'est gardée nulle part par Escouade. Sous Android Auto comme sous CarPlay, c'est Escouade qui entend et parle, jamais l'assistant du système.

## 5. La liste et l'appel

### 5.1 Ce que montre la liste

- **L'interface est celle de l'utilisateur** (2026-11-28) : « un whatsapp : liste d'agents qui tournent sur escouade, et je peux les appeler en vocal pour leur dire quoi faire (agents lancés, et overseer quand il sera sorti évidemment) ».
- **La règle de l'utilisateur** (2026-12-08, après l'essai de l'étape 2 au DHU : un agent appelé disparaissait de la liste à la fin de son tour) : « en priorité, on affiche : Overseer s'il est activé ; les agents sélectionnés comme chefs d'équipe ; les autres non archivés ». La liste est un carnet de contacts : un contact qu'on vient d'appeler n'en sort pas.
- **L'Overseer en tête**, **quand il est activé** sur un espace ; sinon la liste commence aux chefs d'escouade.
- **Puis le chef d'escouade de chaque projet** (`Project.chef`, choisi dans Réglages › Projets › Équipe), toujours, même au repos ou avec un ticket à tester.
- **Puis tous les autres agents non archivés**, quel que soit leur état ou la colonne de leur ticket (à tester, en PR, fait) : d'abord **ceux qui t'attendent** (une autorisation, une question, un plan), puis **ceux qui travaillent**, puis **ceux au repos** (finis, arrêtés, en erreur) ; dans chaque groupe, le plus récent d'abord. **Un agent archivé n'y est pas.**
- **12 lignes au plus**, les plus utiles d'abord, dans l'ordre ci-dessus. Sous Android Auto, moins si la voiture en tient moins (`ConstraintManager`, la limite de contenu d'une liste). Une ligne : le nom de l'agent (le titre de son ticket, ESC-836), la clé de son ticket, son projet, son état (« t'attend », « travaille » ou « prêt ») et son visage (§ 5.3), rien d'autre.
- **Les nombres** d'un espace en vue non agrégée (`servers.aggregateView` à `false`) ne changent pas : ceux qui t'attendent et ceux qui travaillent, sans les agents d'un ticket à tester ou fait.
- **Les projets privés** : **hors de la voiture** (C11), comme ils sont hors de la vue du chef (ESC-140) : leurs noms se disent devant les passagers.
- **Les stratégies d'un espace** : `servers.aggregateView` à `false` ne montre de cet espace que des nombres (« 3 agents sur Travail ») ; `servers.contentlessNotifications` y éteint le mode voiture ; `voice.dictation` coupée y éteint l'appel, `voice.onlineAllowed` y ramène tout au local ; la stratégie neuve `servers.carMode` permet à un espace de travail d'interdire la voiture (C5).
- **La même liste** sous CarPlay (§ 3.2) et sous Android Auto (§ 2.2, une liste de contacts de la catégorie de l'appel) : le cœur la donne (`car_agents`), le natif la dessine.

### 5.2 L'appel d'un agent

- **Toucher un agent l'appelle** : une conversation à la voix avec lui, avec la voix d'Escouade (§ 4), jusqu'à ce qu'on raccroche. **Un appel à la fois.**
- **Ce qu'on lui dit** part comme un message de l'utilisateur, marqué « dicté en voiture » (`origin: car`, § 7.2) : on lui dit quoi faire, on lui répond, on lui demande où il en est.
- **Ce qu'il répond** est dit (§ 6.1), puis l'écoute reprend seule ; la réponse entière reste dans sa conversation, sur le poste et le téléphone.
- **La phrase est entendue** (ESC-986) : un son bref dès que l'utilisateur a fini de parler, puis un « pluplup » très discret qui revient jusqu'à la réponse. La voix ne dit rien de l'attente (elle disait « C'est parti, je te le dis quand c'est fini », retiré après le premier appel de l'utilisateur, le 2026-12-23).
- **Un tour long** : l'appel reste ouvert et dit la réponse à la fin du tour, ou l'utilisateur raccroche et rappelle plus tard (§ 4.3).
- **Parler pendant qu'il travaille** (ESC-837, demandé après l'essai au DHU du 2026-12-08) : l'appel écoute pendant le tour ; chaque phrase dite part comme un message de plus (`origin: car`), dans l'ordre, par le chemin d'un message écrit dans la fenêtre pendant un tour, avec le même son bref que la première. Si elle lance un nouveau tour, la voix le dit une fois (« Il continue avec ce que tu as ajouté. »), puis dit sa réponse à sa fin (§ 8.7).
- **Ses questions** (celles qui ne font pas agir) sont posées une à une, comme en conversation vocale ; la réponse dite y répond. **Ses autorisations ne se donnent pas à la voix** (§ 7.1).
- **L'Overseer** s'appelle comme un agent : il résume, dit ce qui attend, transmet ; il ne lance rien depuis la voiture (C8).
- **Raccrocher** (le bouton, ou l'écran d'appel d'Android Auto, ou une minute sans parler ni réponse en cours) ferme le flux de la voix et rend la session audio. L'agent, lui, continue son travail.
- **Pas d'appel entrant dans le socle** : c'est l'utilisateur qui appelle ; ce qui attend se voit en tête de la liste. CarPlay n'a pas d'appel entrant (la catégorie s'ouvre quand l'utilisateur touche l'app). Sous Android Auto, un agent qui t'attend pourrait **te rappeler** (un appel entrant par `CallsManager`, que tu décroches ou non) : c'est **CAR-6, en option**, qui ne se construit qu'après un « oui » de l'utilisateur, car ses réponses ne le demandent pas.

### 5.3 L'allure dans la voiture : la direction B (ESC-836)

Les maquettes, ce que chaque plateforme laisse à l'app et les sources sont dans `design/car-2-4/` (README, `maquette.html`, planches). L'utilisateur a choisi **B · Les favoris** le 2026-12-08 (a-109) : **l'Overseer et les chefs d'escouade en grands ronds en tête**, puis les autres agents en sections de lignes avec leur visage. Le reste de l'écran est à la voiture.

**Ce que le cœur donne** (`car_agents`, ESC-836) : pour chaque agent, en plus du nom, du projet, de l'état et de `chef`, la **couleur de son projet** (`color`, telle que l'app la garde : `oklch(0.72 0.12 48)` ou `#rrggbb`), les **lettres de sa tuile** (`letters` : « Lettres de la tuile », sinon les initiales du nom), la **clé et le titre de son ticket** (`ticket`, `title`, le plus récent s'il en a eu plusieurs). L'Overseer n'a ni couleur, ni lettres, ni ticket. Toujours aucun texte de message.

**Les mêmes règles sous Android Auto et sous CarPlay :**

- **Le nom d'un agent** est **le titre de son ticket** à la place du nom de son worktree (« App mobile : revoir le menu… » plutôt que « esc-835-app-mobile-revoir-le-menu-et-la ») ; sans ticket, son nom. Des noms plus courts pour une ligne étroite, le plus long d'abord : le titre coupé à un mot (24 caractères au plus, « … »), puis la clé. **Le texte** : « ESC-835 · Escouade · t'attend ». Un chef : « Chef · Escouade », texte « Chef d'escouade · travaille ». Le même nom pour l'appel.
- **Les visages**, dessinés par l'app en bitmap :
  - **l'Overseer** : l'orbe teal de son écran, l'étincelle du logo dedans ;
  - **un chef** : un disque plein à la couleur de son projet (lumière 0,76, chroma 0,12), le chevron d'Escouade et les lettres de la tuile, à l'encre `#08090A` ;
  - **un agent** : un disque sombre (`#17181C`) cerclé de la couleur de son projet (0,74 · 0,13), le **numéro de son ticket** en chasse fixe grasse (0,82 · 0,12), sinon ses initiales.
- **L'état d'un coup d'œil** : une pastille en bas à droite, **ambre** (`--wait`, `oklch(0.84 0.14 82)`) avec un point d'exclamation pour « t'attend », **verte** (`--run`, `oklch(0.79 0.15 155)`) pour « travaille » ; **aucune** pour « prêt », et le visage plus pâle (62 %). Sur une grille, la pastille est celle de la plateforme quand elle en a une.
- **L'ordre et les sections** : les favoris (l'Overseer, puis les chefs) ; puis « T'attendent · 2 », « Travaillent · 3 », « Prêts · 1 » ; enfin les nombres des espaces (`servers.aggregateView` à `false`) et, au debug, l'appel d'essai, sans titre. 12 lignes au plus, moins si la voiture le dit.

**Android Auto** (construit, ESC-836 : `car/CarFaces.kt`, `CarContacts.kt`, `CarApp.kt`) :

- **Niveau 8 de la bibliothèque** et plus : un `SectionedItemTemplate` (en-tête : l'icône de l'app et « Escouade ») ; une `GridSection` des favoris (`ITEM_SIZE_LARGE`, `ITEM_IMAGE_SHAPE_CIRCLE`, l'état en `Badge` de couleur standard, jaune ou vert ; le titre : « Overseer » ou le projet ; le texte : l'état, « Chef · travaille » pour un chef, depuis ESC-985) ; puis une `RowSection` par état. Les lignes ont leur visage en `IMAGE_TYPE_LARGE`, des titres en `CarText` à variantes, et le mot de l'état en `ForegroundCarColorSpan` jaune ou vert **standard** (une couleur de l'app n'est pas permise dans un texte).
- **En dessous du niveau 8**, la direction A en repli : un `ListTemplate` à sections (`SectionedItemList`), « En tête » puis les mêmes sections, les favoris en lignes. Vide et en chargement : le `ListTemplate` d'avant.
- **L'appel** : le visage sans pastille devient l'icône de la personne du `CallStyle`, que l'écran d'appel d'Android Auto montre avec le nom (CF-2 : « A call name and icon »). Le reste de cet écran est celui d'Android Auto. L'icône mise à jour pendant l'appel (`addCallIconExtension` de Core-Telecom) reste à faire : elle est encore expérimentale.

**CarPlay** (à construire par le ticket de CarPlay, sur `CarScene.swift` et le module `EscouadeCar`) :

- **La racine** reste un `CPListTemplate` :
  - **première section** : un `CPListImageRowItem` de `CPListImageRowItemImageGridElement` **ronds** (`.circular`, iOS 26), un par favori, leur titre « Overseer » ou le projet. Le toucher appelle (`listImageRowHandler`, l'index de l'élément).
  - **puis une `CPListSection` par état**, son en-tête avec le nombre (« T'attendent », sous-titre « 2 » ; `headerSubtitle` et `headerImage` sont permis), des `CPListItem` avec le visage en `image` (au plus `maximumImageSize`), le nom en `text`, « ESC-835 · Escouade · t'attend » en `detailText`. Le texte reste en couleur système : **l'état n'est porté que par le visage**.
  - Sous iOS 26, faute d'éléments ronds, les favoris passent en `CPListItem` dans une section « En tête » (la direction A). Respecter `maximumItemCount` et `maximumSectionCount`.
- **Le clair et le sombre** : chaque visage en `CPImageSet` (`lightContentImage`, `darkContentImage`). En clair, un agent est un disque blanc cerclé de sa couleur, son numéro à la lumière 0,48. L'ambre et le vert passent à leurs variantes claires (`--wait-light`, `--run-light`), sur un liseré blanc au lieu de noir.
- **L'écran de la conversation** (`CPVoiceControlTemplate`) :
  - l'image de chaque état (`CPVoiceControlState.image`) est **le visage de l'agent sans pastille**, avec, tant qu'il écoute, une **barre de son teal** dessous (une image animée, `repeats`) ;
  - le titre de l'état comme aujourd'hui ; le nom de l'agent en titre de la barre ;
  - « Parler » et « Raccrocher » vont en `actionButtons` (iOS 26.4, au plus `maximumActionButtonCount`), ce qui règle le « [à vérifier] » du § 8.8 ; sous un iOS plus ancien, ils restent dans la barre ;
  - l'image de fond (`backgroundImage`, iOS 27) n'est pas utilisée dans B.
- **Les mêmes mots** que sous Android Auto (`escouade_car.xml` ↔ `CarWords.swift`), et les mêmes règles de nom (titre du ticket, coupé à un mot, puis la clé).

## 6. Ce qui est dit d'un tour d'agent

### 6.1 Qui fait le résumé

La sortie d'un agent a du code, des chemins, des commandes. Les options :

1. **Retenu (C12) : l'agent lui-même, prévenu**. La conversation vocale l'a déjà : la consigne `<escouade-voice>` lui fait finir sa réponse par un passage `<spoken>` de deux ou trois phrases, sans code, chemin ni liste. En voiture, la consigne dit en plus « l'utilisateur conduit : le plus important d'abord, une seule question, fermée si possible ; ce qui demande à voir, dis "je te le garde pour le téléphone" ». **Coût : quelques dizaines de tokens par message**, aucun appel en plus.
2. **Un modèle léger** (Haiku) résume chaque tour : un appel de plus, du quota, une à trois secondes.
3. **Le cœur seul** : `ear_text()` sur la réponse entière ; souvent illisible.

### 6.2 La garde du cœur

Une consigne ne suffit jamais. `ear_text()` (ESC-696 § 3.4) s'applique à ce qui est dit : il retire les blocs de code, les tableaux, le Markdown, les chemins et les adresses, remplace un bloc retiré par « du détail, sur ton téléphone », et coupe au-delà de 600 caractères. **Sans passage `<spoken>`** : « C'est fait. La réponse est sur ton téléphone. » ; tour en erreur : « L'agent s'est arrêté sur une erreur. » Sous CarPlay comme sous Android Auto, c'est ce texte que la voix d'Escouade dit dans l'appel ; il ne va dans aucune messagerie.

## 7. La sécurité, qui prime

**ESC-721 n'y change rien** : les règles ci-dessous valent telles quelles pour l'appel, sous CarPlay et sous Android Auto. Deux mentions datent de la messagerie d'Android Auto, abandonnée, et se lisent ainsi : « le receiver d'Android Auto » (§ 7.2) est l'app d'Android Auto qui tient l'appel, et c'est elle qui pose `origin: car` ; « Google qui lit et entend » et le conflit avec M5 (§ 7.4) n'ont plus d'objet, puisque aucun texte de message n'entre dans une notification et que c'est Escouade qui entend et parle. La règle de C3 reste écrite (rien hors de la projection, rien sur l'écran verrouillé, jamais sous `servers.contentlessNotifications`) et vaut pour la notification `CallStyle` de l'appel, qui ne porte que le nom de l'agent.

### 7.1 Aucun feu vert depuis la voiture

- **La règle** : rien de ce que M3 met sous le verrou du téléphone ne part de la voiture, ni par le chef ni pour un agent : **autoriser une commande** (y compris le « oui » dit à une autorisation, qui existe en conversation vocale), « Toujours autoriser », **approuver un plan**, « oui » à un feu vert (`gate`), **valider un ticket** (un merge), publier, signer, supprimer, **lancer un ticket ou un agent** (recommandé, C8), ajouter une consigne durable.
- **Ce qui reste permis** : refuser, répondre à une question qui ne fait pas agir, envoyer un message, « plus tard », demander des nouvelles, retirer une consigne.
- **Une demande d'autorisation d'un agent**, en voiture : la voix la **dit** sans la lire en entier (« tests-e2e demande à lancer une commande sur Atlas ; je te la garde pour le téléphone ») ; elle **reste** dans « Attend ta réponse » et dans « À toi », pour le téléphone, à l'arrêt, sous verrou. La commande n'est jamais lue.
- **Un agent qui agit sans demander** (le mode Bypass, seul retenu depuis ESC-723, voir le point suivant) : un message de la voiture **ne lui part pas** ; la voix dit « il agit sans te demander : je te le garde pour le téléphone », et le message attend dans « À toi » (recommandé, dans C8). Sinon un passager ou une dictée fautive lui ferait pousser du code.
- **Quels modes, tranché sur ESC-723 (2026-12-03, par le chef pour l'utilisateur, à revoir dans la décision proposée)** : **Bypass seul** retient le message (et un harness tenu pour Bypass, qui ne déclare aucun mode). **Un agent en Auto** (le mode par défaut) **reçoit** le message de la voiture, mais **chaque demande d'autorisation qu'il pose ensuite ne se répond jamais depuis la voiture** : elle reste dans « Attend ta réponse » et dans « À toi », pour l'ordinateur ou le téléphone hors de la voiture, et la voix le dit (« il te demande quelque chose, tu répondras à l'arrêt »). Le cœur le tient : le « oui » d'un appareil qui conduit et celui d'un tour né d'un message `car` sont refusés (§ 7.2).
- **Ce que la règle ne garantit pas** (2.3.0) : un agent en **Auto** fait sans demander ce que son classifieur juge sûr, et un agent en **« acceptEdits »** modifie ses fichiers sans demander. Un message dicté en voiture leur part, et ils agissent dessus sans autre confirmation : seuls les feux verts d'Escouade (§ 7.2) et les autorisations que l'agent demande sont refusés depuis la voiture, pas ce que l'agent fait sans demander. Un passager ou une dictée fautive peut donc faire modifier du code par un agent en Auto ou en « acceptEdits ». Retenir aussi ces deux modes reste un choix de l'utilisateur, pour la 2.4. Le texte de la demande « À toi » d'un message retenu dit encore « mode Bypass ou Auto » : seul Bypass la crée.

### 7.2 Tenue par le cœur, avec `origin: car`

- `origin` (`typed`, `dictated`, `car`) est posé **par le natif** (l'app de CarPlay, le receiver d'Android Auto), jamais par le texte, sur `overseer_send` et sur l'envoi d'un message à un agent. Le cœur le garde avec le message et l'affiche (« dicté en voiture »).
- **Pour le chef** : un tour né d'un message `car` se voit **refuser les outils de feu vert** du serveur MCP (comme ses droits sont déjà tenus par le cœur, `OVERSEER.md`), avec « depuis la voiture : déposé dans À toi » ; il crée alors la demande dans la boîte. `add_directive` refuse un message `car`.
- **Pour un agent** : la voix en voiture du cœur **n'a pas** la réponse vocale aux autorisations ; le cœur refuse `answer_permission` (allow), `approve_ticket`, `start_ticket` et les feux verts quand l'appel vient d'une session de voiture ; il refuse l'envoi d'un message `car` à un agent qui agit sans demander.
- **Testé par nextest** : c'est la partie qui protège. **Fait par CAR-1 (ESC-723)** : `src-tauri/src/car.rs` et `mcp/car_tests.rs` ; « une session de voiture » y est double : le tour d'un agent né d'un message `car` (`AgentMeta::car`, passé à l'agent à qui ce tour écrit) et l'appareil qui a dit conduire (`device_car_state`) ; le détail des outils et des commandes refusés est dans `docs/REMOTE.md`, « Escouade en voiture, le cœur, CAR-1 ».

### 7.3 Les passagers, la dictée, les clés

- **Les passagers** entendent tout et peuvent parler : d'où le mode éteint par défaut, ce qui est dit limité au passage pour l'oreille, et aucun feu vert.
- **Les erreurs de la reconnaissance** : la phrase comprise est redite quand elle fait agir (« je lance ESC-712 ? » sans effet sans un « oui » ; et lancer reste refusé sous C8) ; tout ce qui pèse va dans la boîte.
- **Les clés** : la clé de l'appairage et le jeton au Keystore et au Trousseau (MO-4), jamais dans la WebView ; les clés des fournisseurs sur le cœur (§ 4.2). Le son et le texte reçus en voiture ne sont gardés qu'en mémoire.
- **La révocation** (MO-4) coupe tout : sans jeton, le flux de la voix et les commandes de la voiture sont refusés.

### 7.4 Le mode voiture et M5

- **Un mode voiture**, **éteint par défaut**, à allumer **par espace** dans les réglages de l'app, qui dit en clair ce qu'il implique (§ 4.4) : les noms et les passages lus à voix haute, entendus des passagers ; le son vers le cœur et le fournisseur (CarPlay) ; Google qui lit et entend (Android Auto). **Fait par ESC-80** dans l'app mobile : l'interrupteur est dans l'écran de l'espace (l'onglet « Réglages », l'espace ; `MOBILE.md` § 3.16 et § 3.18), une feuille dit avant l'allumage ce qu'il implique (la voix à voix haute, le son vers le cœur puis le fournisseur, rien d'enregistré, aucun feu vert depuis la voiture), et il est grisé sous `servers.carMode` à `false` (le coup d'œil de l'espace dit `carDenied`).
- **Le conflit avec M5, sous Android Auto seulement** (le texte doit être dans la notification ou le modèle pour que Google le lise) : la réponse d'ESC-696 tient (C3). Le push reste sans texte ; **seulement pendant la projection**, le natif va chercher les passages par le tunnel (`car_feed`) et les pose dans la conversation ; la notification est masquée sur l'écran verrouillé (`VISIBILITY_PRIVATE`) et retirée en fin de projection ; jamais sous `servers.contentlessNotifications`.
- **Sous CarPlay**, rien ne passe par les notifications : le texte et le son viennent par le tunnel, l'app ouverte, et l'écran de la voiture n'en montre rien (Apple l'interdit, et on ne le voulait pas).

## 8. La technique

### 8.1 Comment le cœur sait que l'utilisateur conduit

- **Android** : `CarConnection.getType()` (`CONNECTION_TYPE_PROJECTION`), comme dans ESC-696.
- **iOS** : la scène CarPlay (`CPTemplateApplicationScene`), connectée et déconnectée ; l'app n'y vit qu'ouverte.
- **Le téléphone le dit au cœur** : `device_car_state` (`driving: true|false`) à chaque changement et toutes les 10 minutes ; l'état s'éteint seul après 15 minutes sans nouvelle ; en mémoire seulement.

### 8.2 Le chemin d'une phrase, sous CarPlay

1. L'utilisateur touche un agent (il l'appelle) ; l'app pousse l'écran de l'appel, ouvre la session audio (`playAndRecord`, mode `voiceChat`), monte le tunnel (le Rust de MO-3) et ouvre **un flux de voix** vers le cœur (`car_voice_open`, la conversation nommée ; servi, portée `phone`).
2. Elle envoie le son en Opus ; le cœur transcrit (Whisper, ou le fournisseur réglé, en direct quand il le permet), envoie le texte à l'agent (`origin: car`, la consigne de la voiture), et rend à l'app l'état (« Il réfléchit »).
3. À la fin du tour, le cœur prend le passage pour l'oreille (§ 6), le passe par `ear_text()`, le fait dire (Piper ou la voix réglée), et rend le son phrase par phrase par le même flux ; l'app le joue, puis réécoute.
4. Raccrocher, ou une minute sans parler ni tour en cours, ferme le flux et rend la session audio.

### 8.3 Le chemin d'un appel, sous Android Auto

**Établi au DHU le 2026-12-08** (§ 2.6), construit par CAR-5 ; seulement pour les espaces dont le mode voiture est allumé.

1. Pendant la projection (`CarConnection`), le `CarAppService` de la catégorie `CALLING` montre la liste du cœur (`car_agents`, par le tunnel) en liste de contacts.
2. L'utilisateur touche un agent (sans le droit du micro, aucun appel : § 2.7) : l'app ajoute un appel sortant par `CallsManager.addCall` (l'adresse : l'identifiant de l'agent), pose sa notification `CallStyle` dans les 5 secondes, passe l'appel actif ; Android Auto prend l'écran d'appel.
3. L'app ouvre le flux de voix (`car_voice_open`, comme sous CarPlay), capte le micro en `VOICE_COMMUNICATION` (Telecom le route depuis la voiture) et joue le son rendu par le cœur sur la voix d'appel, que Telecom route vers la voiture dès que son Bluetooth est connecté, sur le haut-parleur du téléphone sinon (§ 2.7) ; l'Opus est celui du Rust du téléphone. Quand le cœur n'entend plus, le téléphone le dit dans l'appel, puis raccroche. Le reste est le chemin du § 8.2, étapes 2 et 3.
4. Raccrocher depuis la voiture (`onDisconnect`), depuis l'app ou par le cœur (fin du flux) termine l'appel des deux côtés.

Aucune notification `MessagingStyle`, aucun `ConversationItem`, aucun receiver de réponse dictée.

### 8.4 Ce qu'il faut construire

- **Le cœur** : `origin` sur `overseer_send` et sur l'envoi à un agent ; `device_car_state`, `car_agents` (la liste du § 5.1), `car_voice_open` servis (portée `phone`) ; la consigne de la voiture pour le chef et pour les agents ; `ear_text()` ; les refus du § 7.2 ; `servers.carMode`. `car_feed` et `car_seen` (la messagerie) ne sont plus à faire. La liste des commandes reste unique (`remoteapi/list.rs`).
- **La voix sans fenêtre** (le plus gros) : une session de voix du cœur pour un appareil distant, qui prend le son d'un flux au lieu du micro et rend le son au lieu des haut-parleurs ; Whisper, les plugins de voix en ligne et Piper appelés par le cœur sans fenêtre, aussi dans `escouade-server` **[à vérifier : ce que les crates `escouade-voice` et `escouade-voice-local` portent déjà hors de Tauri]** ; le décodage et l'encodage Opus ; les stratégies de la voix ; la clé d'un service sur un serveur (§ 4.2) ; un journal sans texte ni son.
- **Le Rust du téléphone** (`crates/escouade-mobile`) : l'appel de l'API dans le tunnel et le flux de voix, exposés par UniFFI.
- **iOS** : la scène CarPlay, `CPListTemplate` et `CPVoiceControlTemplate`, la session audio, la capture et la lecture, le repli V3 (`SFSpeechRecognizer` sur l'appareil) ; l'autorisation dans les entitlements.
- **Android** (fait par CAR-5, § 2.6) : `CarConnection` ; un `CarAppService` de la catégorie `CALLING` (la liste des agents en contacts) ; l'intégration à Telecom par Core-Telecom (`CallsManager`, `MANAGE_OWN_CALLS`, la notification `CallStyle`), tenue en tout temps comme Google le demande ; l'audio de l'appel sur le flux de voix ; `automotive_app_desc.xml`.

### 8.5 Les dépendances

- **Le tunnel** (MO-2, MO-3) et **l'appairage** (MO-4) : faits.
- **MO-6 (ESC-572), les notifications** : **plus nécessaire** à la voiture : un appel part de l'utilisateur, l'app ouverte. Seul CAR-6 (le rappel, en option) s'en sert.
- **MO-8, la publication** : le test fermé de Google Play et TestFlight, où la voiture s'essaie.
- **MO-9 (ESC-577)** (UnifiedPush, en option) : le réveil d'Android sans FCM ; CAR-6 le branche s'il existe, pour le rappel.
- **L'Overseer** (ESC-462, ESC-468) et l'API distante : faits.

### 8.6 Le Rust du téléphone et le flux de voix, sur le fil (CAR-2)

Fait par CAR-2 (ESC-724) dans `crates/escouade-mobile` (module `car`) ; le côté du cœur est de CAR-1 (les appels) et de CAR-3 (le flux), qui s'accordent sur ce qui suit. Le faux cœur des tests (`crates/escouade-mobile/tests/common/fake_core.rs`) le parle.

- **Le chemin** : le natif (la scène CarPlay, le `CarAppService`) appelle le Rust par UniFFI : `MobileTunnel.car(appVersion)` (ou `MobileDirect.car`) donne un `MobileCar` ; `deviceCarState(driving)`, `carAgents()`, `carVoiceOpen(target)` ; ce dernier donne un `MobileCarVoice` : `send(opus)`, `nextEvent(timeoutMs)`, `hangUp()`. Une erreur arrive en `CarException.<Variante>` (Kotlin) ou `CarError.<Variante>` (Swift) : `Stopped`, `Revoked`, `Version`, `Refused`, `Unreachable`, `Failed`, `Busy`, `Closed`, `TooLarge`. Aucune WebView.
- **Le jeton et la clé** ne passent jamais par là : le Rust de la voiture ouvre le WebSocket de l'API (`/remote`) par le proxy local du tunnel, qui écrit lui-même le jeton (`X-Escouade-Device`) ; le `hello` part avec un jeton vide et la version de l'app (celle du cœur, sinon `Version`).
- **`origin: "car"`** est écrit par le Rust dans les arguments de chaque appel (`device_car_state`, `car_agents`, `car_voice_open`, `car_voice_close`), par-dessus tout autre : le natif ne passe aucun argument libre.
- **`device_car_state`** : `{ driving, origin }` ; la réponse est ignorée.
- **`car_agents`** : `{ origin }` ; la réponse est un tableau, ou `{ agents: [...] }`, de lignes `{ id, kind: "overseer" | "agent" | "space", name, project?, state: "waiting" | "working", count? }` (`space` : la ligne d'un espace sous `servers.aggregateView`, son `count`, sans `id`). Une ligne illisible est laissée ; 12 au plus.
- **`car_voice_open`** : `{ agent: "<id>" }` ou `{ overseer: true }`, `channel: "__CHANNEL__:<n>"` (choisi par le téléphone), `codec: "opus"`, `origin`, et `resume: "<id>"` à la reprise d'un flux coupé ; la réponse `{ voice: "<id>" }`. Un refus (agent inconnu, mode voiture éteint…) est une `reply` en erreur avec son `code`.
- **Le son montant** : une trame binaire de sorte **6** (nouvelle, `Voice`), puis le canal sur 8 octets (gros-boutiste), puis **un paquet Opus** (48 kHz, mono, 20 ms d'ordinaire ; 8 Kio au plus).
- **Ce qui descend**, sur le canal : des messages `channel` dont `data` est `{ state: "listening" | "thinking" | "speaking", text? }` (`text` : la phrase entendue, pour le natif seul), ou `{ state: "closed", reason? }` quand le cœur raccroche ; le son en trames binaires de sorte 1 (`Channel`), un paquet Opus chacune.
- **Raccrocher** depuis le téléphone : `car_voice_close` `{ channel, origin }`, puis la fermeture.
- **La coupure** : le Rust envoie un `ping` toutes les 500 ms ; un paquet ne compte comme reçu qu'après le `pong` d'un `ping` parti après lui. Sans `pong` en 5 s (ou la connexion perdue), il garde ce qui n'est pas confirmé, dit `Reconnecting`, se reconnecte dans la même session (`hello` avec `session`), rouvre le flux sur un canal neuf avec `resume`, dit `Resumed` et renvoie ce qu'il gardait. Le cœur peut donc recevoir deux fois la fin d'une phrase coupée. **Ce qui attend plus de deux minutes est abandonné** : `NotSent` (« pas envoyé, redis-le »).
- **La révocation** : un `hello` refusé pour le jeton (`code: "token"`) ferme le flux (`Closed` `Revoked`) et marque le client révoqué : tout appel suivant est refusé sans réseau. Un tunnel arrêté (l'app oublie l'espace) ferme le flux (`Stopped`) et refuse les appels.
- **En mémoire seulement** : le son et les textes reçus ne sont écrits ni sur le disque ni dans un journal (le module n'en écrit aucun ; son `Debug` ne dit que des longueurs ; un test le vérifie).

### 8.7 La voix sans fenêtre, côté cœur (CAR-3)

Fait par CAR-3 (ESC-725) : `src-tauri/src/car_voice.rs` et `crates/escouade-voice-local/src/stream.rs` ; le détail des commandes est dans `docs/REMOTE.md`, « Escouade en voiture, la voix, CAR-3 ».

- **Une session de voix par appel**, pour un agent ou l'Overseer, **un appel à la fois par appareil** (un appel neuf raccroche le précédent, `replaced`) ; `resume` rattache l'appel en cours à un canal neuf. Fermée au raccrocher (`car_voice_close`) et **après une minute sans parler ni tour en cours** (`idle`).
- **La conversation vocale du poste, sans fenêtre** : le cœur reprend `voice/conversation.rs` (la fin d'une phrase par le silence, Whisper ou le service réglé, Piper ou la voix réglée, phrase par phrase), sa source nourrie par le flux du téléphone et sa sortie encodée en Opus en temps réel ; ce que faisait la fenêtre (envoyer la phrase, attendre le tour, dire la réponse) est fait par un fil du cœur par appel. Opus par `opus-pure`, du Rust seul (BSD-3-Clause) : rien à construire, ni sur le poste ni dans l'image du serveur.
- **Ce qui est dit** : le passage `<spoken>` du tour, brut, sous `ear_text()` (§ 6.2) ; `asking_text()` quand l'agent demande. De l'attente, aucun mot : deux sons (ci-dessous).
- **Sur un serveur**, Whisper et Piper y sont téléchargés au premier appel (le « Je réfléchis » de la préparation) ; une voix en ligne y prend sa clé dans le fichier de secrets du serveur, posée par le réglage « La voix en voiture, sur Travail » de Réglages › Voix (§ 4.2).
- **Parler pendant le tour** (ESC-837) : l'appel écoute aussi pendant que l'agent travaille (`Thinking`). Chaque phrase finie par le silence est envoyée par `send_car`, comme un message de la fenêtre pendant un tour : mise en file derrière le tour (Claude Code) ou lue aussitôt (Codex, `turn/steer`), dans l'ordre où elle est dite (une phrase se transcrit avant que la suivante soit écoutée). Un agent passé en Bypass entre-temps ne reçoit rien : la phrase va dans « À toi », et la voix le dit. Le tour reste marqué né de la voiture (`car_mark`) : un « oui » ajouté est un message, aucun feu vert.
  - **L'accusé** : le son « entendu » des deux sons de l'attente (ci-dessous), sans un mot. Plus court qu'un « Noté. » dit par la voix, il ne demande ni Piper ni appel à un service, ne change pas la phase de l'appel et ne coupe pas l'écoute.
  - **Pendant que la voix parle, rien n'est écouté** : le son est jeté pendant `Speaking` et pendant `ECHO_TAIL` (600 ms) après la fin ou l'arrêt de la lecture, ce que le téléphone joue encore (`LEAD`, le réseau, les haut-parleurs). Couper la parole à la voix demanderait une annulation d'écho sûre dans la voiture, ce que rien ne garantit (§ 4.3) : la voix de l'agent n'est jamais prise pour une phrase. « Arrêter » reste le moyen de la couper.
  - **La fin du tour** : sa réponse est dite comme avant, jamais par-dessus une phrase en cours ni pendant sa transcription. Si une phrase ajoutée a été mise en file (ou envoyée après la fin du tour), « Il continue avec ce que tu as ajouté. » suit la réponse, une fois ; l'appel attend la fin du tour suivant et en dit la réponse.
  - **Côté téléphone**, rien à changer : sous Android Auto, `VoiceFlowAudio` envoie le micro pendant tout l'appel ; seuls la mise en attente et le micro coupé par l'écran d'appel le suspendent.
- **Les deux sons de l'attente** (ESC-986, `crates/escouade-voice-local/src/cues.rs`), demandés par l'utilisateur pendant son premier vrai appel :
  - **« Entendu »** (`taken`) : 880 puis 1 320 Hz, 40 ms chacune, 20 ms entre elles, doux. Il part dès que le silence finit la phrase, avant la transcription et l'envoi, une fois par phrase, la première comme celles ajoutées pendant le tour. Une phrase finie pendant que la voix parle a le sien à la fin de la lecture.
  - **« Je réfléchis »** (`thinking`, « pluplup ») : 660 puis 880 Hz, 40 ms chacune, 40 ms entre elles, environ 10 dB plus bas, toutes les 1,5 s, le premier 1,5 s après « entendu ». Il dure autant que la transcription et le tour.
  - **Il s'arrête** dès que la voix parle (une réponse ou une phrase de service), dès que l'utilisateur est entendu, quand l'agent demande et quand l'appel finit ; il reprend si l'agent travaille encore. Rien de compris : il s'arrête à la transcription, et l'appel réécoute. Une note n'est jamais coupée ; le téléphone en a 120 ms d'avance au plus.
  - **Jamais une parole** : chacun donne moins de trames de son que les 8 (sur 12) qui ouvrent une phrase, où qu'il tombe dans les trames, même sans annulation d'écho et à toutes les sensibilités du micro (tests avec `vad::Endpointer`). L'accusé d'avant (deux notes de 60 ms à 40 ms) pouvait en donner 8. Le micro reste ouvert : l'utilisateur parle par-dessus.
  - **La bande étroite du Bluetooth** (300 à 3 400 Hz) garde plus de 97 % de l'énergie des deux.
  - **Pas une activité** : la minute de silence court dès que l'agent a fini.
  - **Sur le fil** : le même flux Opus que la voix, chaque son suivi de 120 ms de silence pour qu'un téléphone qui attend d'avoir rempli son tampon le joue tout de suite. Rien ne part entre deux « pluplup ».
  - **En attente**, le téléphone Android ne joue pas les deux sons (`VoiceFlowAudio`) ; ils reviennent avec l'appel.
  - **Sous CarPlay**, une boucle permanente tiendrait la session audio, qu'Apple veut tenue seulement pendant que la voix sert (§ 3.1). La règle suivie : les deux sons ne jouent que tant que la session est tenue, donc 8 s au plus d'un tour, et ne la reprennent jamais ; seule la voix la reprend.
- **L'exception à M9 tenue** (§ 4.4) : le cœur n'entend le flux que pendant un appel, pendant qu'il écoute ou que l'agent travaille ; le reste (la voix qui parle et son écho) est jeté sans être lu ; rien du son ni du texte n'est écrit sur le disque ni dans le journal. `servers.carMode` et `voice.dictation` refusent l'appel, `voice.onlineAllowed` le ramène à Whisper et Piper.
- **Reste au natif** (CAR-4, CAR-5) : capter et jouer, la session audio, la suppression de l'écho, le repli V3. **Fait sous CarPlay par CAR-4** (§ 8.8).
- **« Arrêter »** (`car_voice_interrupt`, ajouté par CAR-4) : le cœur coupe sa lecture et réécoute, que le tour soit fini ou encore en cours ; rien quand il ne parle pas. Le son n'est jamais entendu pendant que le cœur parle : le bouton remplace l'interruption à la voix du poste, que l'écho d'une voiture tromperait.

### 8.8 CarPlay, côté iPhone (CAR-4)

Fait par CAR-4 (ESC-726) dans `apps/mobile-plugin` : la logique dans le module Swift `EscouadeCar` (`ios/Sources/EscouadeCar`, testé par XCTest sans le Rust), la scène et ce qu'on lui donne dans le plugin (`ios/Sources/EscouadeMobilePlugin/CarScene.swift`, `SpaceWays.swift`).

- **La catégorie, seule** : `com.apple.developer.carplay-voice-based-conversation` dans `apps/mobile/ios/App/App/App.CarPlay.entitlements`, et rien d'autre : aucune catégorie de communication de SiriKit, aucun intent de messagerie, aucun message lu par Siri. Le fichier n'est signé qu'une fois l'autorisation accordée et portée par le profil : la construction de la publication l'ajoute quand la variable du dépôt `ESCOUADE_CARPLAY` vaut `1` (`fastlane`, `mobile-release.yml`) ; avant, un build signé avec elle serait refusé.
- **La scène** : `CPTemplateApplicationSceneSessionRoleApplication` dans l'`Info.plist`, la classe `EscouadeCarSceneDelegate` (du plugin, nommée par son nom Objective-C), choisie aussi par `AppDelegate` pour ce rôle. À sa connexion, `device_car_state` (`driving: true`) pour chaque espace, puis toutes les 10 minutes ; à sa déconnexion, `false`. Aucune WebView : la scène vit téléphone verrouillé.
- **Les espaces de la voiture** : ceux dont le **mode voiture** est allumé (`setCarMode` du plugin, gardé dans les `UserDefaults`, éteint par défaut ; l'interrupteur de l'app est fait par ESC-80, dans l'écran de l'espace : § 7.4). Leurs clés sont lues au Trousseau comme pour l'app. **Un chemin par espace, partagé** (`SpaceWays`) : l'app et la voiture le tiennent chacune ; l'app le lâche en arrière-plan, la voiture le garde pendant qu'elle est branchée (deux tunnels de la même clé se disputeraient la session du cœur).
- **L'allure** (ESC-836, direction B) : les visages, les favoris en rangée ronde, les sections par état et l'image de l'appel sont décrits au § 5.3, à construire ici.
- **La racine** : un `CPListTemplate` rempli par `car_agents` de chaque espace, relu toutes les 10 s hors d'un appel ; l'ordre est refait sur le téléphone (l'Overseer, puis qui t'attend, puis qui travaille, puis les espaces en nombres), 12 lignes au plus. Une ligne : le nom, puis « projet · t'attend » ou « projet · travaille » ; aucune image, aucun texte de message. Une ligne d'espace (« 3 agents ») ne s'appelle pas. Vide : « Aucun agent ne tourne », ou « Pas de réseau ».
- **L'appel** : toucher une ligne raccroche l'appel en cours, pousse un `CPVoiceControlTemplate` (le nom de l'agent dans le titre de chaque état : « Appel… », « Je t'écoute », « Il réfléchit », « Il te parle »), ouvre la session audio, puis `car_voice_open`. « Parler » (« Arrêter » pendant qu'il parle) et « Raccrocher » vont dans la barre du modèle, quand il la prend (`CPBarButtonProviding`) ; sinon le bouton retour raccroche aussi. **[à vérifier au simulateur avec le profil]** : où iOS 26.4 met les deux boutons de l'écran de la voix.
- **La session audio** (`playAndRecord`, mode `voiceChat`, `duckOthers` ; la suppression de l'écho de `AVAudioEngine`) : ouverte à l'appel ; le micro capté seulement pendant « Je t'écoute », en trames de 20 ms à 48 kHz, encodées en Opus par le Rust (`MobileOpusUp`, `opus-pure`, comme le cœur) ; la voix d'Escouade décodée (`MobileOpusDown`) et jouée. **Lâchée** après 8 s de « Il réfléchit » (un tour long, dont le son s'arrête là, ESC-986), reprise quand la voix revient, **rendue** au raccrocher, à la fin de l'appel par le cœur et à la déconnexion.
- **« Arrêter »** : la lecture coupée sur le téléphone (ce qui en arrive encore n'est plus joué) et `car_voice_interrupt` au cœur ; l'écoute reprend quand il le dit.
- **« Pas de réseau »** (le troisième écran, une `CPAlertTemplate`) : quand l'appel ne s'ouvre pas faute de réponse, quand le tunnel tombe pendant un appel (`Reconnecting`, avec « Pas de réseau, je réessaie. » dit par la synthèse de l'iPhone ; le Rust garde la phrase deux minutes), retirée au retour (`Resumed`) ; « Pas envoyé, redis-le. » pour une phrase abandonnée.
- **Le repli V3** : quand la voix du cœur échoue (`closed` `failed`), pour un agent, l'appel reste ouvert ; « Parler » fait entendre une phrase par la reconnaissance de l'iPhone **sur l'appareil seulement** (`requiresOnDeviceRecognition` ; sans elle, pas de repli), la fin trouvée par 1,5 s sans mot ; le texte part en message `origin: car` (`send_message`, `MobileCar.sendText`) ; sans réseau, il est gardé en mémoire et réessayé toutes les 5 s pendant deux minutes, puis « Pas envoyé, redis-le. ». La réponse de l'agent reste dans sa conversation (le cœur ne dit que les tours qu'il a entendus). **Pas de repli pour l'Overseer** : un téléphone ne lui écrit pas (`overseer_send` est d'un poste) ; l'appel se ferme sur « La voix d'Escouade ne répond plus. ». La synthèse de l'iPhone (`AVSpeechSynthesizer`) ne dit que ces phrases de service, jamais une réponse.
- **Les essais** : XCTest (`ios/Tests/EscouadeCarTests`, lancés par le job Mac `mobile-ios` sur un simulateur d'iPhone, sans signer) contre de faux cœur, session audio, reconnaissance et écran : l'ordre de la liste et rien d'autre qu'un nom, un projet et un état ; l'appel poussé au toucher, ses états et ses boutons ; un appel à la fois ; la session tenue puis lâchée puis rendue ; le son dans les deux sens ; « Arrêter » ; le repli V3 et son attente du réseau ; « Pas de réseau ». Le simulateur CarPlay et l'essai en voiture demandent l'autorisation sur le profil : la procédure est dans la demande a-81 de « À toi ».

## 9. Les essais, la publication, le découpage

### 9.1 Les essais

| Quoi                                                                                                                                                                                       | Où                                                                                                                                        | En CI                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Le cœur : `origin: car`, chaque feu vert refusé (chef et agents), le message refusé à un agent qui agit seul, `ear_text()`, la liste (privés exclus, stratégies), l'état qui s'éteint seul | nextest                                                                                                                                   | **Oui** : c'est ce qui protège                                                                                   |
| La voix sans fenêtre : un flux de son enregistré (un fichier WAV de test) transcrit par Whisper et par un faux service, la synthèse rendue en Opus, les refus des stratégies               | nextest (un faux service de voix, comme les tests de la voix en plugins)                                                                  | **Oui**                                                                                                          |
| Le Rust du téléphone : l'appel et le flux dans le tunnel, contre le pair de test de MO-3                                                                                                   | nextest de `crates/escouade-mobile`                                                                                                       | **Oui**                                                                                                          |
| Android : la liste des contacts, l'appel ajouté par `CallsManager` (ses rappels, `CallStyle`), raccrocher des deux côtés                                                                                                              | tests Kotlin (Robolectric, `apps/mobile-plugin/android/src/test`)                                                                                | **Oui**                                                                                                          |
| Android Auto de bout en bout : la liste, l'appel, la voix d'Escouade entendue, la réponse dite, raccrocher depuis la voiture                                                                                                                     | **Desktop Head Unit** (Windows, macOS, Linux ; l'émulateur ou un téléphone par ADB ; le DHU accepte un micro ou des commandes)            | Non : un écran et l'app Android Auto ; une procédure locale écrite                                               |
| iOS : la liste, l'écran de l'appel, « Raccrocher », la session audio, le repli V3                                                                                                                          | XCTest ; **le simulateur CarPlay** (Simulator › I/O › External Displays › CarPlay, ou _CarPlay Simulator_ des Additional Tools for Xcode) | XCTest **oui** (job Mac, sans signer) ; le simulateur **non** (il veut l'autorisation sur le profil **[tiers]**) |
| **En voiture** : la latence sur 4G, une zone sans couverture, l'écho et l'interruption, le bouton du volant                                                                                | **L'utilisateur**, avec sa voiture, l'app du test fermé ou de TestFlight                                                                  | Non : un geste de l'utilisateur, déposé dans « À toi » par chaque ticket                                         |

Apple et Google disent de ne pas se fier au seul simulateur : l'essai en voiture fait partie du ticket.

#### La procédure du DHU (CAR-5, l'appel sous Android Auto)

C'est un **geste de l'utilisateur**, déposé dans « À toi ». Il faut un Android Auto à jour, ce qui veut un compte Google ; un agent n'en ouvre ni n'en utilise, et n'installe aucun APK tiers (§ 2.6). L'étape 1 (l'appel d'essai) a été faite le 2026-12-08 ; les étapes suivantes essaient l'étape 2. Ce qui est **[à vérifier]** l'est parce que la page du DHU n'en parle pas.

**Ce qu'il faut** :

- **Un téléphone Android 10 ou plus**, branché en USB, débogage USB allumé, Android Auto à jour depuis le Play Store. C'est le plus proche de la voiture.
- **Ou l'émulateur** d'une image « Google Play » (API 29 ou plus), connecté au Play Store, avec Android Auto mis à jour.
- **Le DHU** : Android Studio › SDK Manager › SDK Tools › « Android Auto Desktop Head Unit Emulator », ou `sdkmanager "extras;google;auto"`. Il s'installe dans `<SDK>/extras/google/auto/`.

**1. L'APK de debug** (la seule qui ait « Appel d'essai » et qui se lie au DHU sans le Play Store) :

- **Le construire** : `ANDROID_NDK_HOME=<NDK> bash scripts/mobile-android.sh`, puis dans `apps/mobile` : `node ../../node_modules/vite/bin/vite.js build`, `npx cap sync android`, et dans `apps/mobile/android` : `./gradlew assembleDebug`.
- **L'APK** : `apps/mobile/android/app/build/outputs/apk/debug/app-debug.apk`. Signé de la clé de debug du poste : il remplace la version d'essai précédente sans désinstaller, ce qui garde les espaces appairés.
- **L'installer et lui donner le micro et les notifications** (l'app les demande quand on allume un mode voiture ; pour l'appel d'essai seul, par `adb`) :
  - `adb install -r app-debug.apk` ;
  - `adb shell pm grant dev.escouade.mobile android.permission.RECORD_AUDIO` ;
  - `adb shell pm grant dev.escouade.mobile android.permission.POST_NOTIFICATIONS`.

**2. Le mode développeur d'Android Auto**, sur le téléphone :

- Ouvrir Réglages › Appareils connectés › Préférences de connexion › Android Auto. On le trouve aussi en cherchant « Android Auto » dans les Réglages.
- Toucher « Version » une dizaine de fois, puis accepter.
- Dans le menu ⋮ › Paramètres pour les développeurs, cocher **« Sources inconnues »**. Une app qui ne vient pas du Play Store n'apparaît pas sans elle.
- Dans le menu ⋮, choisir **« Démarrer le serveur de l'unité principale »**.

**3. Lancer le DHU**, depuis le poste :

- **Windows** : `adb forward tcp:5277 tcp:5277`, puis `<SDK>\extras\google\auto\desktop-head-unit.exe`.
- **macOS** : `adb forward tcp:5277 tcp:5277`, puis `<SDK>/extras/google/auto/desktop-head-unit`. Au premier lancement, l'autoriser dans Réglages › Confidentialité et sécurité.
- **Linux** : `adb forward tcp:5277 tcp:5277`, puis `<SDK>/extras/google/auto/desktop-head-unit`. Il réclame parfois des bibliothèques du système (SDL, libc++) **[à vérifier selon la distribution]**.
- **Avec un micro** : le DHU prend celui du poste. La commande `mic play <fichier.wav>` de sa console joue un enregistrement à la place.

**4. Le mode voiture**, dans l'app sur le téléphone :

- Sans aucun espace en mode voiture, la liste du DHU ne montre que « Appel d'essai » et dit « Allume le mode voiture d'un espace dans l'app de ton téléphone ».
- Ouvrir un espace appairé, allumer **« Mode voiture »**, accepter ce qui est dit. Sur le cœur, le mode voiture doit aussi être permis (`servers.carMode`).
- Fermer l'app sur le téléphone n'y change rien : la voiture ouvre elle-même le tunnel de l'espace.

**5. L'appel d'essai** (l'étape 1, faite le 2026-12-08, à refaire pour CF-1 et CF-2) :

- **Toucher « Appel d'essai ».** L'écran d'appel d'Android Auto vient, avec le nom ; la phrase de l'app s'entend par le DHU ; puis, après avoir parlé, sa propre voix est rejouée.
- **Pour le micro, le journal le montre aussi** : `adb logcat -s EscouadeCar` dit « trial: microphone level N » chaque seconde, avec N au-dessus de 600 quand on parle. Il ne garde ni son ni texte.
- **Couper le micro depuis l'écran d'appel du DHU** : la voix rejouée s'arrête, et le journal dit « trial: muted true » (CF-2).
- **Raccrocher depuis l'écran d'appel du DHU** (pas depuis le téléphone), ou par `keycode endcall` dans sa console. L'appel finit, la notification disparaît, et `adb shell dumpsys telecom` ne montre plus d'appel d'Escouade.

**6. L'appel d'un agent** (l'étape 2) :

- La liste montre l'Overseer en tête, puis les agents qui t'attendent, puis ceux qui travaillent : un nom, un projet, un état. Aucun texte de message.
- **Toucher un agent**, lui dire quelque chose (« dis-moi où tu en es »), **entendre sa réponse avec la voix d'Escouade**.
- **Raccrocher depuis le DHU** : sur le poste, l'appel de voix du cœur se ferme.
- **Rappeler, puis raccrocher depuis la notification du téléphone** : l'écran d'appel du DHU se ferme aussi.
- **Pendant un appel, en toucher un autre** (revenir à la liste par le DHU) : le premier se termine, un seul appel reste.
- **Couper le réseau du poste (ou arrêter Escouade) pendant un appel** : le téléphone dit « La voix d'Escouade ne répond plus. Rappelle plus tard. », puis l'appel se termine.
- **Éteindre le mode voiture de l'espace** dans l'app : ses agents quittent la liste du DHU dans les 10 secondes.

**7. Le compte rendu**, à rendre dans « À toi » : ce qu'on a vu et entendu à chaque point, et une capture (`screenshot <fichier.png>` dans la console du DHU). Le son en est absent : c'est ce qu'il faut dire.

**Ce qui décide** :

- **L'étape 1 est établie** (2026-12-08) : l'écran d'appel vient, la phrase s'entend par le DHU, le micro entre.
- **L'étape 2 l'est** si l'agent répond avec la voix d'Escouade, si raccrocher depuis le DHU, le téléphone et le cœur raccroche des deux côtés, et si couper le micro depuis le DHU coupe le micro. Puis vient l'essai dans la voiture, avec le même APK branché en USB ou sans fil.
- **Si l'hôte refuse l'appel d'un agent, ou que le son du cœur ne passe pas**, CAR-5 s'arrête et le dit (§ 2.5), sans aucun repli.

Une nuance **[à vérifier]** : dans une vraie voiture, le son d'un appel passe souvent par le Bluetooth (HFP), que le DHU n'imite pas. Un son entendu au DHU ne dispense donc pas de l'essai en voiture.

### 9.2 La publication

- **Apple** : la demande de l'autorisation de **la conversation à la voix**, par le compte de développeur de l'utilisateur, avec son texte (CAR-7, écrit d'abord : c'est le plus long délai, et le seul qu'on ne maîtrise pas) ; puis l'App ID, le profil, TestFlight, l'App Review.
- **Google Play** (l'appel établi au DHU le 2026-12-08) : le facteur de forme Android Auto dans la Play Console, sur le test fermé (la revue n'y bloque pas) ; la production attend que Google ouvre l'appel (en bêta) ou nous admette en accès anticipé, et qu'il admette un agent comme correspondant (§ 2.4). **D'ici là, la production n'a pas de mode voiture sous Android** : aucun repli par la messagerie. **Attention** : depuis CAR-5, l'AAB que la CI envoie au test fermé porte la catégorie `CALLING` ; Google refuse en test ouvert ou en production une version qui la porte. Promouvoir cet AAB en production serait donc refusé : il faudra d'abord une version sans le service de la voiture (un ticket à écrire le jour où la production se demande), ou l'accord de Google.
- **Les agents ne créent aucun compte, ne déposent aucune demande** chez Apple ou Google, ne lisent ni ne copient aucune clé : ils écrivent les textes.
- **Les textes** (la demande à Apple, la question à Google, les fiches, la confidentialité, les notes pour les revues) : [`CAR-PUBLICATION.md`](CAR-PUBLICATION.md) (CAR-7, ESC-729).

### 9.3 Le découpage en tickets

Estimations en **heures d'agent** (Claude Code, six agents en parallèle), jamais en jours-homme. Révisé par ESC-721 : la messagerie sort, l'appel entre ; les tickets sont créés dans le Kanban, en bas d'« À faire », après ceux de la 2.3 : **ESC-723 à ESC-729**.

| Ticket                                    | Ce qu'il fait                                                                                                                                                                                                                                                                                                                         | Dépend de                                                   | Heures |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- | ------ |
| **CAR-1** (ESC-723) · le cœur en voiture            | `origin: car` (chef et agents) ; `device_car_state` ; `car_agents` (la liste du § 5.1 : l'Overseer en tête, les agents qui t'attendent puis qui travaillent, sans les finis ni les privés) ; la consigne de la voiture ; `ear_text()` ; **les refus du § 7.2** et la demande déposée dans « À toi » ; `servers.carMode` ; nextest ; spec et `REMOTE.md` | —                                                           | 5 h    |
| **CAR-2** (ESC-724) · le Rust du téléphone          | L'appel de l'API et le flux de voix dans le tunnel, par UniFFI, sans la WebView ; ses tests                                                                                                                                                                                                                                         | —                                                           | 3 h    |
| **CAR-3** (ESC-725) · la voix sans fenêtre          | La session de voix du cœur pour un appel (`car_voice_open`) : le son d'un flux, Whisper ou le service réglé, Piper ou la voix réglée, Opus ; dans le poste et dans `escouade-server` ; la clé d'un service sur un serveur ; les stratégies ; l'exception à M9 ; nextest                                                              | CAR-1                                                       | 6 h    |
| **CAR-4** (ESC-726) · CarPlay                       | La scène ; `CPListTemplate` (la liste) puis `CPVoiceControlTemplate` (l'appel, « Raccrocher ») ; un appel à la fois ; la session audio (`voiceChat`) tenue pendant l'échange ; le flux vers le cœur ; le repli V3 ; « Pas de réseau » ; XCTest ; l'essai au simulateur et en voiture déposé dans « À toi »                          | CAR-2, CAR-3, **l'autorisation d'Apple** (pour l'essai)     | 6 h    |
| **CAR-5** (ESC-727) · Android Auto, par l'appel     | **D'abord établir l'appel** (§ 2.5) : un `CarAppService` `CALLING`, un appel par `CallsManager`, la voix d'Escouade et le micro de la voiture au DHU. **S'il ne s'établit pas, CAR-5 s'arrête et le dit**, sans messagerie. Sinon : la liste en contacts, l'intégration à Telecom en tout temps, `CallStyle`, le mode voiture par espace, Robolectric, la procédure du DHU | CAR-1, CAR-2, CAR-3                                         | 6,5 h  |
| **CAR-6** (ESC-728) · le rappel (en option)         | Après un « oui » de l'utilisateur : un agent qui t'attend te rappelle pendant la projection (un appel entrant par `CallsManager`), éteint par défaut ; réveillé par le push scellé de MO-6, ou par UnifiedPush (MO-9) sans FCM                                                                                                         | CAR-5, MO-6 (ESC-572), MO-9 (ESC-577)                       | 1,5 h  |
| **CAR-7** (ESC-729) · la publication                | Le texte de la demande à Apple (d'abord), les fiches des stores, la page de confidentialité (le son vers le cœur et le fournisseur), les notes pour les revues, la question à Google sur un agent comme correspondant ; **les gestes de l'utilisateur** dans « À toi », jamais faits par un agent                                         | — (la fiche finale des stores, écrite par CAR-4 et CAR-5 ; la mise en ligne, MO-8)      | 1,5 h  |

- **L'ordre, à six agents** : **CAR-7 (le texte à Apple), CAR-1 et CAR-2 tout de suite**, en parallèle ; puis **CAR-3** ; puis **CAR-4** et **CAR-5** en parallèle (CAR-4 essayé dès l'autorisation d'Apple) ; CAR-6 seulement sur un « oui ». CAR-7 n'attend rien : il écrit les textes d'après cette étude ; CAR-4 et CAR-5 mettent à jour la fiche de leur système, et la mise en ligne passe par MO-8 (ESC-576).
- **Total : environ 28 h d'agent** (29,5 h avec CAR-6), **de l'ordre de 18 h de bout en bout** (le plus long chemin : CAR-1, CAR-3, puis CAR-5 ou CAR-4), sans compter les délais d'Apple et de Google. Si l'appel ne s'établit pas, CAR-5 s'arrête au bout de l'essai (de l'ordre de 2 h) et CAR-6 tombe.
- **ESC-698 comptait 27,5 h** : la messagerie (notifications et modèles, `car_feed`, `car_seen`, le receiver) sort ; l'appel par Telecom et l'essai qui le conditionne entrent ; **CAR-5 n'attend plus MO-6**.
- **Les gestes de l'utilisateur** (CAR-7 les dépose dans « À toi », un agent ne les fait jamais) : la demande de l'autorisation CarPlay à Apple ; le facteur de forme Android Auto dans la Play Console (et, s'il le veut, la candidature d'accès anticipé de Google pour l'appel) ; sur un serveur, la clé d'une voix en ligne à y poser s'il en veut une ; l'essai en voiture, sous CarPlay et sous Android Auto.

## 10. Les choix

**Tranchés par l'utilisateur le 2026-11-28** (a-56) : « tout recommandé, à part sur l'UI », puis « on fait tout en vocal ou on fait rien ». Chaque choix reçoit donc la version recommandée, sauf l'interface (la sienne) et C6 (qui tombe).

1. **C1. Le périmètre et l'ordre** : **tranché, le recommandé** : les deux dans la 2.4 ; la demande à Apple d'abord ; CAR-1 à CAR-3 tout de suite ; CarPlay dès l'autorisation. **Ajusté par « tout en vocal ou rien »** : Android Auto **seulement par l'appel**, établi d'abord dans CAR-5 ; sans l'appel, pas d'Android Auto ; et il n'attend plus MO-6.
2. **C2. Ce que la voiture expose** : **tranché, la version de l'utilisateur** (l'interface) : **un « WhatsApp » des agents qui tournent** : l'Overseer en tête quand il existe, puis les agents lancés, ceux qui t'attendent en tête, puis ceux qui travaillent ; **plus les agents finis** ; 12 lignes au plus ; un nom, un projet, un état. **Toucher un agent l'appelle** ; on raccroche ; un appel à la fois (§ 5).
3. **C3. Le conflit avec M5, sous Android Auto** : **tranché, le recommandé** : le mode voiture par espace ; rien sur l'écran verrouillé, rien hors de la projection, jamais sous `contentlessNotifications`. Sans messagerie, aucun texte de message n'entre dans une notification ; la règle vaut pour la notification `CallStyle` de l'appel (le nom de l'agent).
4. **C4. La catégorie de CarPlay** : **tranché, le recommandé** : la conversation à la voix, seule ; la communication (Siri qui lit et dicte) abandonnée.
5. **C5. Une stratégie pour les espaces de travail** : **tranché, le recommandé** : `servers.carMode` (vrai par défaut, faux sous `contentlessNotifications`), qui coupe la liste et l'appel en voiture.
6. **C6. La messagerie à modèles d'Android Auto** : **tombé** (« tout en vocal ou rien ») : ni messagerie à modèles, ni notifications `MessagingStyle` de voiture. L'appel la remplace (§ 2).
7. **C7. Android Automotive OS** : **tranché, le recommandé** : hors de la 2.4 (les apps de communication n'y sont d'ailleurs pas admises).
8. **C8. Ce que la voiture ne peut pas faire** : **tranché, le recommandé** : tout ce que M3 met sous verrou, lancer un ticket ou un agent compris, le « oui » dit à une autorisation, et aucun message à un agent qui agit sans demander (gardé pour le téléphone).
9. **C9. Où se fait la voix** : **tranché, le recommandé** : par le cœur, avec Réglages › Voix (V1), clés sur le cœur ; repli sur la reconnaissance du téléphone quand le cœur n'entend plus (V3). Sous Android Auto aussi, dans l'appel.
10. **C10. Le conflit avec M9** : **tranché, le recommandé** : une exception écrite pour la seule voix de la voiture (mode voiture allumé, le son seulement pendant un appel et pendant qu'on parle, par le tunnel, jamais gardé, puis au fournisseur réglé) ; la dictée de l'app reste M9.
11. **C11. Les projets privés** : **tranché, le recommandé** : hors de la voiture.
12. **C12. Ce qui est dit d'un tour d'agent** : **tranché, le recommandé** : l'agent lui-même, prévenu (le passage `<spoken>` et la consigne de la voiture), sous la garde `ear_text()` ; aucun appel de modèle en plus.

## 11. Ce qui serait un échec, même si tout marche

- Un feu vert parti d'une phrase dite en voiture : une autorisation accordée d'un « oui », un merge, un lancement, une consigne.
- Une commande d'un agent lue à voix haute, ou un tableau, un chemin, du code.
- Une clé d'un fournisseur de voix sur le téléphone, ou une clé de l'appairage hors du Keystore ou du Trousseau.
- Le son de la voiture gardé sur le disque ou dans un journal, du téléphone ou du cœur.
- Le texte d'un message sur l'écran verrouillé, ou dans une notification hors de la projection.
- Une version de production refusée par Google ou Apple pour ce qu'ils interdisent : la production attend leur avis.
- Un mode voiture qui ne serait pas un appel à la voix : une messagerie lue et dictée par l'assistant du système, sous Android Auto ou sous CarPlay (« tout en vocal ou rien »).

## 12. Les sources (lues le 2026-11-27, et le 2026-11-28 pour l'appel)

**Android, l'appel (lues le 2026-11-28 par ESC-721, sources de Google seulement)**

- _Build calling experiences for Android Auto_ : https://developer.android.com/training/cars/communication/calling
- _Communication apps_ (design : messagerie par notifications, messagerie à modèles et appel, ces deux derniers en bêta) : https://developer.android.com/design/ui/cars/guides/app-types/communications
- _Request permissions_ (Car App Library, lue le 2026-12-23) : https://developer.android.com/training/cars/apps/library/request-permissions
- _Core-Telecom_ : https://developer.android.com/develop/connectivity/telecom/voip-app/telecom ; référence de `CallsManager` : https://developer.android.com/reference/androidx/core/telecom/CallsManager
- _Telecom framework overview_ : https://developer.android.com/develop/connectivity/telecom ; _Manage calls using the Telecom API_ : https://developer.android.com/develop/connectivity/bluetooth/ble-audio/telecom-api-managed-calls
- Référence de `ConnectionService` : https://developer.android.com/reference/android/telecom/ConnectionService ; de `PhoneAccount` (`CAPABILITY_SELF_MANAGED`, dépréciée au niveau 37) : https://developer.android.com/reference/android/telecom/PhoneAccount
- _AEP guideline: Android Telecom Framework_ : https://developer.android.com/distribute/aep/aep-req-telecom-api
- _Android multi-platform app quality guidelines_ (aide de la Play Console) : https://support.google.com/googleplay/android-developer/answer/18058043
- Et, déjà lues : _Set up your project_, _Car app quality_, _Distribute to cars_, _What's new_ (ci-dessous).

**Android (developer.android.com, sauf mention ; lues le 2026-11-27 ; la messagerie n'est plus suivie, gardée pour mémoire)**

- _Extend messaging notifications to Android Auto_ : https://developer.android.com/training/cars/messaging
- _Build templated messaging experiences for Android Auto_ : https://developer.android.com/training/cars/communication/templated-messaging
- _Communication apps_ (design) : https://developer.android.com/design/ui/cars/guides/app-types/communications
- _Record from the car microphone_ : https://developer.android.com/training/cars/apps/library/car-microphone ; référence de `CarAudioRecord` : https://developer.android.com/reference/androidx/car/app/media/CarAudioRecord
- _Communicate with the app by voice_ : https://developer.android.com/design/ui/cars/guides/ux-requirements/communicate-app-by-voice
- _Set up your project_ (les catégories du manifeste) : https://developer.android.com/training/cars/apps/library/set-up-project ; _Android for Cars App Library_ (design) : https://developer.android.com/design/ui/cars/guides/foundations/cal ; _Android for Cars overview_ : https://developer.android.com/training/cars
- _Car app quality_ (PC-1, MF-1 à MF-5, VC-1) : https://developer.android.com/docs/quality-guidelines/car-app-quality
- _Distribute to cars_ : https://developer.android.com/training/cars/distribute
- _Connection API_ : https://developer.android.com/training/cars/apps/library/connection-api
- _Test using the Desktop Head Unit_ : https://developer.android.com/training/cars/testing/dhu
- _What's new_ (Android for Cars) : https://developer.android.com/training/cars/whats-new

**Apple (developer.apple.com, sauf mention)**

- _CarPlay Developer Guide_ (édition d'octobre 2026) : https://developer.apple.com/download/files/CarPlay-Developer-Guide.pdf
- L'autorisation `com.apple.developer.carplay-voice-based-conversation` : https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.carplay-voice-based-conversation
- _Requesting CarPlay entitlements_ : https://developer.apple.com/documentation/carplay/requesting-carplay-entitlements
- _CarPlay_ : https://developer.apple.com/carplay/ ; _Using the CarPlay simulator_ : https://developer.apple.com/documentation/carplay/using-the-carplay-simulator
- Les règles de l'App Review : https://developer.apple.com/app-store/review/guidelines/

**Tiers, pour mémoire (jamais seuls à fonder une conclusion)**

- La catégorie de la voix dans iOS 26.4 : https://www.macrumors.com/2026/02/18/ios-26-4-carplay-support/ ; https://9to5mac.com/2026/02/18/ios-26-4-adds-support-for-voice-based-ai-apps-to-carplay/ ; https://appleinsider.com/articles/26/02/18/ai-agents-are-coming-to-carplay-but-theyre-not-getting-the-keys
- Android Auto et les chatbots : https://www.androidauthority.com/chatgpt-apple-carplay-vs-android-auto-3653922/
- WhatsApp sur l'écran de la voiture : https://thecarplayer.com/blogs/news/whatsapp-official-app-android-auto-apple-carplay
- Forums d'Apple : la catégorie de la voix (https://developer.apple.com/forums/thread/821632, https://developer.apple.com/forums/thread/831674, https://developer.apple.com/forums/thread/849047, https://developer.apple.com/forums/thread/831720) ; la synthèse en voiture (https://developer.apple.com/forums/thread/807197) ; les délais des autorisations (https://developer.apple.com/forums/thread/848946, https://developer.apple.com/forums/thread/847440)
- Le retour d'OpenBubbles sur `ConversationItem` : https://github.com/mumeicopperhead/openbubbles-app

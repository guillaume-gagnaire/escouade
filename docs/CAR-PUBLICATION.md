# Escouade en voiture : les textes de la publication (2.4, CAR-7)

Écrit par **ESC-729** (CAR-7) d'après l'étude [`CAR.md`](CAR.md) (§ 2.4, 2.5, 3.1, 9.2, 9.3) et la décision « Escouade en voiture (2.4) : un « WhatsApp » des agents qui tournent, qu'on appelle à la voix ; tout en vocal ou rien ». **Ce sont des textes, rien d'autre** : aucun agent n'ouvre de compte, ne dépose de demande ni ne lit de clé chez Apple ou chez Google. Chaque dépôt est un geste de l'utilisateur, posé dans « À toi » (§ 7).

**Ce qui suit ce document** : CAR-4 (ESC-726) et CAR-5 (ESC-727) mettent à jour la fiche de leur système d'après ce qu'ils construisent ; la mise en ligne passe par MO-8 (ESC-576, [`MOBILE-PUBLISH.md`](MOBILE-PUBLISH.md)). Les fiches et la page de confidentialité publiées (`apps/mobile/store/listing/`, `website/content/mobile-privacy/`) **ne changent pas encore** : le mode voiture n'existe pas, et une fiche ne promet que ce que l'app fait. Les passages des § 3 et 4 y entrent avec la version qui porte le mode voiture. CAR-4 a ajusté au § 3, au § 4.2 et au § 5.1 ce que fait la scène CarPlay (« Arrêter », le repli sur l'appareil, « Pas de réseau », les mots-clés vérifiés) ; l'interrupteur « Mode voiture » que citent le § 4.1 et les notes du § 5 est fait par ESC-80 : dans l'écran de l'espace (le « + » en haut à droite, « Tes espaces », l'espace), sur un téléphone seulement ; il dit ce que le mode implique avant de s'allumer, et il est grisé sous `servers.carMode` à `false`.

Les textes destinés à Apple et à Google sont en anglais (la langue de leurs formulaires et de leurs revues), avec leur sens en français juste avant.

## 1. La demande d'autorisation CarPlay (d'abord)

**Pourquoi d'abord** : c'est le plus long délai (de quelques semaines à des mois d'après les forums), et le seul qu'on ne maîtrise pas. CAR-4 se construit sans elle, mais ne s'essaie ni au simulateur avec le profil ni en voiture avant qu'elle soit accordée.

**Où** : le formulaire _CarPlay › Contact Us_ ([developer.apple.com/contact/carplay](https://developer.apple.com/contact/carplay/), derrière la connexion au compte ; lié depuis [developer.apple.com/carplay](https://developer.apple.com/carplay/) et [Requesting CarPlay entitlements](https://developer.apple.com/documentation/carplay/requesting-carplay-entitlements)), par le compte de développeur de l'utilisateur, qui accepte le _CarPlay Entitlement Addendum_. **Une seule catégorie par app** : on demande la conversation à la voix, rien d'autre (C4).

**Les champs** :

| Champ                 | Réponse                                                                                     |
| --------------------- | ------------------------------------------------------------------------------------------- |
| App                   | Escouade (iOS), l'identifiant de bundle de MO-8                                             |
| Catégorie             | Voice-based conversation (`com.apple.developer.carplay-voice-based-conversation`)           |
| Version d'iOS visée   | iOS 26.4 et plus récent                                                                     |
| Disponible sur l'App Store | Oui (l'app mobile d'Escouade), ou bientôt : à dire au moment du dépôt                  |
| Description           | Le texte ci-dessous                                                                         |

**Ce que dit le texte** : ce que fait l'app (la liste des agents qui tournent, puis un appel à la voix) ; la voix d'abord ; ni texte ni image dans les réponses ; la session audio tenue seulement pendant l'échange ; aucune commande de la voiture ni de l'iPhone ; aucun feu vert depuis la voiture ; puis **la question** : une liste de plusieurs agents, un appel à la fois, entre-t-elle dans la catégorie ?

```text
Escouade (https://escouade.dev) is an open source desktop app and server (GPL-3.0) that runs AI
coding agents on the user's own computer or server. The iOS app is its companion: it pairs with the
user's own machine through an encrypted tunnel and lets the user follow and answer their agents.

What we would like to build for CarPlay, in the voice-based conversation category:

- The root screen is a list (CPListTemplate) of the AI agents the user currently has running on their
  own machine, at most 12 rows: their supervising agent first, then the agents waiting for the user,
  then the agents at work. Each row shows a name, a project and a state ("waiting for you",
  "working"). No message text, no image.
- Tapping a row starts a voice conversation with that agent (CPVoiceControlTemplate, two screens
  in all). Voice is the primary modality from that moment on: the user speaks, the agent answers
  aloud. The screen only shows the agent's name, its state ("Listening", "Thinking", "Speaking")
  and two buttons: "Talk" (or "Stop" while it speaks) and "Hang up", which ends the conversation
  and goes back to the list. Responses never show text or imagery.
- One conversation at a time: hanging up ends it; tapping another agent hangs up first.
- The app holds its audio session (playAndRecord, voiceChat) only while a conversation is open, and
  releases it when the user hangs up or after one minute of silence, so music and radio are not
  interrupted at rest.
- Speech recognition and synthesis are done by the app and the user's own Escouade machine (the
  voice providers the user chose in Escouade), not by Siri. Nothing is stored: the audio only lives
  in memory during the conversation.
- The app controls nothing in the car or on the iPhone. It does not use CallKit.
- Safety: nothing that grants a permission can be done from the car. The user cannot allow a
  command, approve a plan, merge, publish, delete or start an agent by voice while driving; such
  requests are kept for the phone, behind Face ID, when the user has stopped. The user can ask what
  an agent did, answer a question, send it a message or decline.

Our question: the category is described as one voice conversation with an AI assistant. Is it
acceptable for the root template to be a list of several AI agents, the user picking one and holding
one voice conversation at a time with it (as in a calling app, without any telephony)? If not, we
would show only the supervising agent and drop the list, and we would appreciate knowing it before
we build.
```

**Si Apple répond non à la liste** : l'app n'expose que l'Overseer (un seul agent, l'appel direct) ; CAR-4 le note et la spec change. Si Apple refuse l'autorisation : CarPlay attend, l'app mobile ne change pas.

## 2. La question à Google (l'appel d'un agent)

**Où** : le formulaire d'accès anticipé des apps d'appel d'Android for Cars, lié depuis [Build calling experiences](https://developer.android.com/training/cars/communication/calling) et [Distribute to cars](https://developer.android.com/training/cars/distribute) **[à vérifier au dépôt : le lien du formulaire n'est pas lu, seulement annoncé]**. Facultatif : le test fermé n'en a pas besoin ; la production si. **Le texte seulement** ; c'est l'utilisateur qui le dépose, s'il le veut (§ 7, geste 2).

**Ce qu'elle demande** : un agent d'IA peut-il être le correspondant d'un appel d'une app de la catégorie `CALLING` (`CAR.md` § 2.3, point 1) ? Aucune page ne le dit ni ne l'interdit ; c'est le point qui décide d'Android Auto en production (§ 2.4, PC-1).

```text
Escouade (https://escouade.dev) is an open source desktop app and server (GPL-3.0) that runs AI
coding agents on the user's own computer or server. Its Android app is the user's companion to it.

We would like to publish an Android Auto calling app (androidx.car.app.category.CALLING only, no
messaging) where the contacts are the AI agents the user has running on their own machine:

- The car screen lists the running agents as contacts (at most 12; name, project and state only).
- Tapping one places an outgoing VoIP call through Core-Telecom (CallsManager.addCall, a CallStyle
  notification within 5 seconds, MANAGE_OWN_CALLS), with no phone number: the call address is the
  agent's identifier. Android Auto shows its own call screen; Telecom routes the audio.
- During the call the user speaks to the agent and hears its answers, spoken by the app with the
  voice the user chose in Escouade. Audio goes from the phone to the user's own machine through an
  encrypted tunnel and is never stored. Hanging up from the car ends the call on both sides.
- The app is integrated with Telecom at all times, not only in the car.
- Nothing that grants a permission can be done from the car (no approving, merging, publishing or
  starting an agent by voice); such requests wait for the phone.

Our question: may the other party of a call in a CALLING app be an AI agent rather than a person?
The calling guidelines speak of contacts and calls and we found nothing that allows or forbids it.
If it is not allowed, we will not ship Android Auto support at all (we do not want a messaging
fallback), and we would rather know before building it. If it is, we would like to apply for early
access so the feature can go beyond closed testing.
```

**Si Google répond non** : CAR-5 s'arrête (`CAR.md` § 2.5), Android Auto attend ; aucune messagerie en repli.

## 3. Les fiches des stores

Des passages à **ajouter** aux fiches de MO-8 (`apps/mobile/store/listing/`) avec la version qui porte le mode voiture, par CAR-4 (iOS) et CAR-5 (Android), qui les ajustent à ce qu'ils ont construit. **Tout en vocal** ; aucune messagerie. Sous Android, la phrase « en test fermé » reste tant que l'appel n'est pas admis en production.

### 3.1 Français (`fr-FR`)

**iOS, `description.txt`** (après « PARLER À TES AGENTS ») :

```text
EN VOITURE, À LA VOIX (CARPLAY)
• Sur l'écran de la voiture, la liste de tes agents qui tournent : l'Overseer en tête, puis ceux qui t'attendent, puis ceux qui travaillent.
• Touche un agent : tu l'appelles. Tu lui parles, il te répond à voix haute, avec la voix que tu as choisie dans Escouade. « Arrêter » coupe sa réponse ; « Raccrocher » revient à la liste. Un appel à la fois.
• Si la voix d'Escouade ne répond plus, le téléphone transcrit ta phrase sur l'appareil et l'envoie à l'agent ; sans réseau, l'écran le dit.
• Tout en vocal : ni texte ni image sur l'écran de la voiture.
• Rien qui fasse agir sans toi : autoriser une commande, approuver un plan, valider un ticket ou lancer un agent ne se fait jamais depuis la voiture. Ces demandes t'attendent sur le téléphone, à l'arrêt.
• Le mode voiture est éteint par défaut, à allumer par espace.
```

**Android, `full_description.txt`** (même place ; **placé par CAR-5 le 2026-12-08**, ajusté à ce qu'il a construit) :

```text
EN VOITURE, À LA VOIX (ANDROID AUTO, EN TEST FERMÉ)
• Sur l'écran de la voiture, tes agents sont tes contacts : l'Overseer en tête, puis tes chefs d'escouade, puis ceux qui t'attendent, qui travaillent ou sont au repos. Touche-en un, tu l'appelles.
• Tu lui parles, il te répond à voix haute, avec la voix que tu as choisie dans Escouade. Android Auto montre son écran d'appel ; tu raccroches depuis le volant, l'écran ou le téléphone. Un appel à la fois.
• Si la voix d'Escouade ne répond plus, le téléphone le dit dans l'appel, puis raccroche.
• Tout en vocal : aucune messagerie, aucun texte lu par l'assistant du système.
• Rien qui fasse agir sans toi : autoriser une commande, approuver un plan, valider un ticket ou lancer un agent ne se fait jamais depuis la voiture.
• Le mode voiture est éteint par défaut, à allumer par espace.
```

**Notes de version** (les deux systèmes, au moment de la sortie) : « Nouveau : Escouade en voiture. Appelle tes agents à la voix depuis CarPlay (et Android Auto en test fermé). Éteint par défaut. »

### 3.2 English (`en-US`)

**iOS, `description.txt`**:

```text
IN THE CAR, BY VOICE (CARPLAY)
• On the car's screen, the list of your running agents: the Overseer first, then the ones waiting for you, then the ones at work.
• Tap an agent to call it. You talk, it answers aloud, with the voice you chose in Escouade. "Stop" cuts its answer short; "Hang up" goes back to the list. One call at a time.
• If Escouade's voice stops answering, the phone transcribes your sentence on the device and sends it to the agent; without a network, the screen says so.
• Voice only: no text and no image on the car's screen.
• Nothing that acts without you: allowing a command, approving a plan, merging a ticket or starting an agent is never done from the car. Those requests wait for your phone, once you have stopped.
• Car mode is off by default, turned on per workspace.
```

**Android, `full_description.txt`** (placed by CAR-5 on 2026-12-08):

```text
IN THE CAR, BY VOICE (ANDROID AUTO, CLOSED TESTING)
• On the car's screen, your agents are your contacts: the Overseer first, then your squad leads, then the ones waiting for you, at work or at rest. Tap one to call it.
• You talk, it answers aloud, with the voice you chose in Escouade. Android Auto shows its call screen; hang up from the wheel, the screen or the phone. One call at a time.
• If Escouade's voice stops answering, the phone says so in the call, then hangs up.
• Voice only: no messaging, no text read by the system's assistant.
• Nothing that acts without you: allowing a command, approving a plan, merging a ticket or starting an agent is never done from the car.
• Car mode is off by default, turned on per workspace.
```

**Release notes**: "New: Escouade in the car. Call your agents by voice from CarPlay (and Android Auto in closed testing). Off by default."

**Les mots-clés d'iOS** (`keywords.txt`) : ajouter `carplay`. Vérifié par CAR-4 (ESC-726) sur les fichiers du 2026-12-06 : `en-US` passe de 86 à 94 caractères, il suffit d'ajouter `,carplay` ; `fr-FR` en a 95 (96 octets) et dépasserait 100 : y **remplacer `terminal` par `carplay`** (94 caractères, 95 octets).

## 4. La confidentialité

### 4.1 La page du site (et des stores)

Une section à ajouter à `website/content/mobile-privacy/` (fr et en), avant « Arrêter et effacer », avec la version qui porte le mode voiture ; les fiches pointent déjà vers cette page (`privacy_url.txt`). Elle déroge à « la dictée est celle du système » pour la seule voix de la voiture (C10).

```markdown
## En voiture

Le mode voiture est **éteint par défaut** ; tu l'allumes par espace, dans l'écran de l'espace (« + », « Tes espaces », l'espace, « Mode voiture »). Avant de s'allumer, l'app te dit ce qui suit.

- **Pendant un appel seulement**, le son de ta voix, et celui des passagers que le micro entend, part du téléphone vers **ton poste ou ton serveur** (ton « cœur »), par le tunnel chiffré. Il n'est pas envoyé hors d'un appel, ni quand personne ne parle.
- **Si tu as réglé un service de voix en ligne** dans Escouade (Réglages › Voix), ton poste ou ton serveur lui envoie ce son pour le transcrire, et le texte de la réponse pour le dire, **avec ta propre clé** ; c'est ce fournisseur qui le reçoit, selon ses conditions. Sans service en ligne, la voix reste sur ta machine (Whisper, la voix locale).
- **Rien n'est gardé par Escouade** : ni le son, ni sa transcription hors de la conversation de l'agent, ni sur le téléphone, ni dans un journal. L'éditeur d'Escouade ne reçoit rien.
- **Aucun assistant du système n'entend ni ne lit** : ni Siri, ni l'assistant de Google. Sous CarPlay, l'écran de la voiture ne montre ni texte ni image ; sous Android Auto, la notification d'appel ne porte que le nom de l'agent.
- Ce que l'agent te répond est **dit à voix haute** : les passagers l'entendent.
```

```markdown
## In the car

Car mode is **off by default**; you turn it on per workspace, on the workspace's screen ("+", "Your spaces", the workspace, "Car mode"). Before it turns on, the app tells you what follows.

- **During a call only**, the sound of your voice, and of any passenger the microphone hears, goes from the phone to **your own computer or server** (your "core"), through the encrypted tunnel. Nothing is sent outside a call, nor while nobody speaks.
- **If you set up an online voice service** in Escouade (Settings › Voice), your computer or server sends it that sound to transcribe it, and the text of the answer to speak it, **with your own key**; that provider receives it, under its own terms. Without an online service, the voice stays on your machine (Whisper, the local voice).
- **Nothing is kept by Escouade**: neither the sound nor its transcript outside the agent's conversation, neither on the phone nor in a log. Escouade's publisher receives nothing.
- **No system assistant hears or reads anything**: neither Siri nor Google's assistant. Under CarPlay, the car's screen shows no text and no image; under Android Auto, the call notification only carries the agent's name.
- What the agent answers you is **spoken aloud**: passengers hear it.
```

### 4.2 Ce que ça change aux déclarations des stores

- **Sécurité des données (Google Play, `MOBILE-PUBLISH.md` § 7.1)** : la ligne « Messages, photos, fichiers, audio » devient « l'audio de la voiture, pendant un appel, va du téléphone à ton propre poste ou serveur, par le tunnel ; l'éditeur ne le reçoit jamais ». Par la même prudence que § 7.1 : déclarer aussi **Audio › Enregistrements vocaux ou sonores**, pour le fonctionnement de l'app, non partagé par l'éditeur, non conservé.
- **Étiquette de confidentialité (App Store, § 7.2)** : rien de collecté par l'éditeur ; si l'utilisateur préfère la prudence, **Audio** pour le fonctionnement de l'app, non lié à l'identité, sans suivi.
- **Les chaînes d'autorisation d'iOS** : posées par CAR-4 (ESC-726) dans `apps/mobile/ios/App/App/Info.plist`. `NSMicrophoneUsageDescription` : « Escouade écoute ta dictée pour écrire un ticket, un message ou une réponse à un agent, et ta voix pendant l'appel d'un agent en voiture. » `NSSpeechRecognitionUsageDescription` dit le repli : « … En voiture, quand la voix d'Escouade ne t'entend plus, il transcrit ta phrase sur le téléphone. » (la reconnaissance sur l'appareil seulement).

## 5. Les notes pour les revues

### 5.1 App Review (Apple)

À ajouter à la note du § 7.4 de `MOBILE-PUBLISH.md`, à la soumission de la version qui porte CarPlay. Le relecteur n'a pas à conduire : le simulateur CarPlay suffit.

```text
CarPlay (voice-based conversation entitlement):

How to try it without driving: pair the app with the demo server (above), then turn on "Car mode"
for that workspace: tap "+" at the top right, tap the workspace under "Your spaces", then the
"Car mode" switch, and "Turn on" once you have read what it implies (it is off by default).
Connect the device to a CarPlay unit, or use the
CarPlay window of the iOS Simulator (I/O > External Displays > CarPlay). The car screen lists the
running demo agents; tap one to start a voice conversation, say "what did you do?", and it answers
aloud. "Stop" cuts its answer short, "Hang up" returns to the list. One conversation at a time.

Demo account: there is no Escouade account. The demo server, its pairing code and its demo agents
are listed above; the agents are simulated and answer within a few seconds.

What is refused from the car, by design: allowing a command, approving a plan, merging, publishing,
deleting or starting an agent. Saying "yes" to such a request in the car keeps it for the phone,
where it needs Face ID. The car screen shows no text and no image, and the app holds its audio
session only during a conversation.
```

### 5.2 Revue de Google Play

À coller dans _Accès aux apps_ (App access) de la Play Console, avec le serveur de démonstration de MO-8. L'appel est établi au DHU (CAR-5, 2026-12-08). Le relecteur essaie au **Desktop Head Unit**.

```text
Android Auto (calling app, androidx.car.app.category.CALLING):

How to try it without driving: pair the app with the demo server (address and pairing code below),
turn on "Car mode" for that workspace ("+" at the top right, the workspace under "Your spaces", the
"Car mode" switch, then "Turn on"), then run the Desktop Head Unit
(https://developer.android.com/training/cars/testing/dhu) with the phone connected. The running
demo agents are listed as contacts; tap one to call it. Android Auto shows its call screen; speak,
and the agent answers aloud. Hang up from the DHU or from the phone's call notification. One call
at a time: calling another agent ends the first call.

Demo access: there is no Escouade account. Demo server: [address, pairing code and validity, filled
in at submission]. The agents are simulated.

What is refused from the car, by design: allowing a command, approving a plan, merging, publishing,
deleting or starting an agent; those requests wait for the phone. There is no messaging: no
MessagingStyle notification, no message read by the Assistant.
```

**Le compte de démonstration** : Escouade n'a pas de compte ; c'est le **serveur de démonstration** de MO-8 (`MOBILE-PUBLISH.md` § 7.4), à monter par l'utilisateur au moment de la soumission, avec des agents fictifs qui répondent à la voix (le faux `claude` des captures). Sans lui, les deux revues risquent un refus pour une app qu'on ne peut pas essayer.

## 6. Les liens

Vérifiés le 2026-12-03 (une réponse HTTP 200, ou une redirection vers la page) : developer.apple.com/carplay, le formulaire _Contact Us_, _Requesting CarPlay entitlements_, la page de l'autorisation `carplay-voice-based-conversation`, _Build calling experiences_, _Distribute to cars_, le DHU. Les autres sources sont celles de `CAR.md` § 12.

## 7. Les gestes de l'utilisateur

Jamais faits par un agent ; chacun est déposé **une fois** dans « À toi » par ESC-729, avec le texte prêt, la recommandation et ce qu'il débloque. Déposés le 2026-12-03 : **a-78** (Apple), **a-79** (Android Auto et la question à Google), **a-80** (la clé d'une voix sur un serveur), **a-81** (l'essai en voiture). Un ticket qui reprend l'un d'eux le met à jour (`update_ask`) au lieu d'en déposer un autre.

| Geste                                                                                                                                  | Débloque                                                                                     | Quand                                                         |
| -------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| 1. **Demander l'autorisation CarPlay** à Apple (§ 1), par son compte de développeur                                                    | L'essai de CAR-4 (ESC-726) au simulateur avec le profil et en voiture ; TestFlight de CarPlay | **Maintenant** : c'est le plus long délai                     |
| 2. **Le facteur de forme Android Auto** dans la Play Console, sur le test fermé ; s'il le veut, le formulaire d'accès anticipé (§ 2) | Android Auto sur le test fermé ; plus tard la production                                    | Prêt : CAR-5 (ESC-727) a établi l'appel au DHU le 2026-12-08 ; le formulaire peut partir |
| 3. **Sur un serveur, la clé d'une voix en ligne**, s'il en veut une                                                                   | La voix réglée (pas seulement Whisper et la voix locale) en voiture sur un serveur, CAR-3 (ESC-725) | Après CAR-3                                                   |
| 4. **L'essai en voiture**, sous CarPlay (TestFlight) et sous Android Auto (test fermé) : la latence sur 4G, une zone sans couverture, l'écho et l'interruption, le bouton du volant | La sortie du mode voiture                                                                    | Après CAR-4 et l'autorisation ; après CAR-5                   |

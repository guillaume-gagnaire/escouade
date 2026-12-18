# Étude : une preuve du verrou du téléphone vérifiée par le serveur (ESC-959, 2026-12-18)

**La question.** Sur le téléphone, chaque geste qui fait agir un agent ou la machine passe par le verrou du système (M3, `docs/MOBILE.md` § 3.9) : l'empreinte, le visage ou le code du téléphone. Mais ce verrou est une étape de l'app elle-même. Le serveur ne sait pas s'il a été passé : il ne connaît que la portée de l'appareil (`phone`, `docs/REMOTE.md`, « Les portées des appareils »). La 2.3.0 le dit (`docs/MOBILE.md` § 2, « Ce que le verrou protège, et ce qu'il ne protège pas »). Pour la 2.3.x, il faut que le serveur reçoive une **preuve, geste par geste**, qu'un feu vert vient d'un téléphone que son propriétaire vient de déverrouiller. Le serveur la vérifie, et il refuse le feu vert sans elle. Comment, pour Android, pour iOS, pour la PWA, et à quel coût ?

**Comment cette étude a été faite.** En lisant le code de `release/2.3` : le verrou (`apps/mobile/src/lib/lock.ts`, `act.ts`, `pwa/webauthn.ts`), le natif (`apps/mobile-plugin`, `SpaceWays.kt`, `SpaceWays.swift`), l'appairage (`remoteapi/pairing.rs`, `proto.rs`), la preuve des appareils à clé (`remoteapi/proof.rs`, BC-2 et EX-3), les portées (`remoteapi/list.rs`) et la garde de la voiture (`car.rs`, `Core::car_gate`). Rien n'a été construit ni lancé, aucun téléphone ni hôte réel n'a servi, aucun secret n'a été lu. C'est une étude : pas de code, des choix à trancher (§ 9) et des tickets (§ 10).

**En bref.**
- **Une clé du geste par espace**, faite sur le téléphone à l'appairage et liée au verrou du système : sous Android, une clé EC P-256 de l'AndroidKeyStore (StrongBox quand il y en a un) qui ne signe qu'après le verrou, **à chaque usage** ; sous iOS, une clé P-256 de la Secure Enclave avec `.userPresence` ; dans la PWA, la clé WebAuthn qu'elle a déjà, enregistrée cette fois auprès du serveur. Sa moitié publique part avec l'appairage ; la moitié privée ne sort jamais du matériel.
- **Un défi du serveur qui nomme le geste.** Avant un feu vert, l'app demande un défi pour ce geste précis (« autoriser la demande r-12 de l'agent a-3 »). Le serveur répond un défi à usage unique et **le texte qu'il montrera** ; le natif le met dans la feuille du verrou, puis signe. Le serveur vérifie la signature, le geste, l'appareil, la connexion et la fraîcheur, puis consomme le défi. Sans preuve valable, le feu vert est refusé.
- **Une seule garde, aux endroits où la voiture garde déjà** : les feux verts que `car_gate` refuse à un téléphone qui conduit (autoriser, lancer, valider, reprendre, un « oui » à un feu vert, les gestes de la boîte qui font agir, créer et lancer) demandent aussi la preuve. S'y ajoutent « L'agent résout » (`ticket_resolve_conflict`), `folder_project` et `clone_start`. Les gestes sans verrou (M3) n'en demandent pas.
- **Les postes ne changent pas** : un appareil de portée poste (la fenêtre, la page du navigateur à `/`) a déjà le terminal, une preuve par geste n'y ajouterait rien.
- **Le coût** : 3 tickets, environ 8 h 30 d'agent, 6 h 30 de bout en bout (le cœur d'abord, puis le natif et la PWA en parallèle). Un quatrième ticket, l'attestation des clés, est proposé à part (environ 4 h). Les essais sur de vrais téléphones sont des gestes de l'utilisateur, listés à part (§ 11).

## 1. Ce que la preuve doit dire, et ce qu'elle ne dit pas

**Elle dit** : ce feu vert, pour ce geste-là, a été signé à l'instant par la clé du geste de cet appareil, et cette clé ne signe qu'après le verrou du système du téléphone.

**Elle ne dit pas** :
- que la personne qui a passé le verrou est le propriétaire, si elle connaît **le code du téléphone**. Le code reste le recours du verrou (M3), donc il ouvre aussi la clé. Le choix C3 (§ 9) le garde ;
- qu'un téléphone dont le système est compromis tient ses promesses. La preuve suppose un Keystore, une Secure Enclave ou un authentificateur de plateforme honnêtes ;
- qu'une clé a été faite par l'app, tant que les clés ne sont pas **attestées**. Sans attestation, le serveur prend la clé que lui donne le client qui s'appaire. Il sait alors que la clé est celle de l'appairage, et que l'app ne signe jamais sans le verrou. L'attestation (§ 6, G-4) ajoute que la clé vit dans le matériel d'un vrai téléphone et qu'elle est celle de l'app.

**Ce qui ne change pas** : la révocation reste ce qui protège un téléphone perdu (`docs/MOBILE.md` § 3.10). La portée `phone` reste la première barrière (ni terminal, ni fichiers, ni secrets, ni appareils). La voiture refuse toujours tout feu vert, même avec une preuve (`car_gate` passe avant).

## 2. Le geste sous Android : une clé de l'AndroidKeyStore liée au verrou

**Aujourd'hui.** `SpaceWays.kt` scelle ce que l'espace garde (le jeton, la clé d'appairage, la configuration du tunnel) par une clé AES de l'AndroidKeyStore, sans authentification de l'utilisateur. `EscouadeMobilePlugin.unlock` montre `BiometricPrompt` (`BIOMETRIC_STRONG` ou le code) sans objet cryptographique : le succès est un rappel, pas une signature.

**La clé du geste** (une par espace, alias `escouade-gesture-<espace>`), faite par le natif au moment de `finishPairing` :
- `KeyPairGenerator` EC, `secp256r1`, `PURPOSE_SIGN`, `DIGEST_SHA256` ;
- `setUserAuthenticationRequired(true)` ;
- **Android 11 et plus (API 30)** : `setUserAuthenticationParameters(0, AUTH_BIOMETRIC_STRONG or AUTH_DEVICE_CREDENTIAL)`. Le délai 0 veut dire une authentification **pour chaque signature** : la clé ne s'ouvre que par un `BiometricPrompt` qui porte l'objet `Signature` (`CryptoObject`), l'empreinte, le visage ou le code ;
- **Android 8 à 10 (API 26 à 29)** : une signature authentifiée à chaque usage n'y accepte que la biométrie forte, pas le code. Deux voies, selon le téléphone (choix C4) : avec une biométrie forte, la clé par usage sans le code ; sans elle, une clé ouverte 10 s après le verrou du système (`setUserAuthenticationValidityDurationSeconds(10)`), demandé par `BiometricPrompt` avec `DEVICE_CREDENTIAL`, puis la signature aussitôt. Plus faible (une fenêtre de 10 s, tenue par le natif), et dite dans Réglages › Appareils ;
- `setIsStrongBoxBacked(true)` quand le téléphone a un StrongBox (`FEATURE_STRONGBOX_KEYSTORE`, API 28), sinon le TEE. Ce qu'a obtenu le téléphone part avec la clé (`android-strongbox` ou `android-tee`), pour être montré ;
- `setUnlockedDeviceRequired(true)` (API 28) : aucune signature tant que l'écran est verrouillé ;
- `setInvalidatedByBiometricEnrollment` suit le choix C3 : avec le code en recours, l'invalider à chaque empreinte ajoutée ne protège pas grand-chose, puisqu'ajouter une empreinte demande déjà le code. Recommandé : ne pas l'invalider, pour éviter un réappairage à chaque nouvelle empreinte ;
- `setAttestationChallenge(défi de l'appairage)` quand G-4 est fait (§ 6).

**Le geste.** `Signature.getInstance("SHA256withECDSA").initSign(clé)`, puis `BiometricPrompt.authenticate(info, CryptoObject(signature))`. Le titre est « Escouade », et le sous-titre **le texte du serveur** (§ 4), jamais un texte de la page. Une fois le verrou passé, `update(message)` puis `sign()`. La signature (DER) remonte à la page, qui la joint à l'appel. Annulé ou raté, rien ne part, comme aujourd'hui.

**Écartée : Android Protected Confirmation** (`ConfirmationPrompt`, API 28). Elle montre le texte dans une interface de confiance et le signe, ce qui serait idéal. Mais très peu de téléphones la proposent, et l'app ne peut pas en dépendre. La clé par usage avec le texte du serveur dans `BiometricPrompt` est la base partout.

**Les pièges connus** : une clé du Keystore disparaît quand le verrou d'écran est retiré (l'app refuse déjà de s'appairer sans verrou). Elle ne passe ni par une sauvegarde ni sur un autre téléphone (l'app n'est jamais sauvegardée, `allowBackup` faux). Une clé perdue se refait par un nouvel appairage, et l'app dit pourquoi. L'émulateur a un Keystore logiciel, ce qui suffit pour les essais de l'app mais pas pour éprouver le matériel.

## 3. Le geste sous iOS : une clé de la Secure Enclave

**Aujourd'hui.** `SpaceWays.swift` garde l'espace au Trousseau (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`). `unlock` appelle `LAContext().evaluatePolicy(.deviceOwnerAuthentication, …)`, qui rend un booléen.

**La clé du geste**, faite au moment de `finishPairing` :
- `SecAccessControlCreateWithFlags(…, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, [.privateKeyUsage, .userPresence], …)`. `.userPresence` veut dire Face ID, Touch ID ou le code. `WhenPasscodeSetThisDeviceOnly` détruit la clé si le code du téléphone est retiré, ce qui va avec « pas d'appairage sans verrou d'écran » ;
- `SecKeyCreateRandomKey` avec `kSecAttrTokenIDSecureEnclave`, `kSecAttrKeyTypeECSECPrimeRandom`, 256 bits, permanente, étiquetée par l'espace ;
- avec le choix C3 inverse (la biométrie seule), `.biometryCurrentSet` à la place de `.userPresence` : la clé meurt à chaque changement de Face ID ou de Touch ID, sans le code en recours. Pas recommandé (§ 9).

**Le geste.** Un `LAContext` dont `localizedReason` est **le texte du serveur**, passé à la clé par `kSecUseAuthenticationContext`, puis `SecKeyCreateSignature(clé, .ecdsaSignatureMessageX962SHA256, message)`. Sous Touch ID, la feuille du système montre ce texte. Sous Face ID, il n'apparaît que si l'on passe au code : l'écran de l'app le montre donc juste avant le verrou, et c'est ce même texte qui est signé. La signature (DER) remonte à la page.

**Les pièges connus** : le simulateur n'a pas de Secure Enclave. Les e2e et le développement passent par une clé logicielle, permise seulement dans une build de débogage (`#if targetEnvironment(simulator)`), jamais dans une build des stores, et marquée `test` pour le serveur. Une clé de la Secure Enclave ne passe pas par une sauvegarde iCloud ni sur un autre iPhone : nouveau téléphone, nouvel appairage.

## 4. Ce que vérifie le serveur, et ce qu'il refuse

**À l'appairage.** Le message `pair` d'un téléphone porte déjà sa clé X25519 (`Pair.key`). Il porte en plus `gesture: { key, kind }` : la moitié publique de la clé du geste (SPKI de P-256), et ce que le natif dit d'elle (`android-strongbox`, `android-tee`, `android-tee-window` pour la voie à 10 s, `ios-se`, `webauthn`, `test`). Le serveur la garde avec l'appareil (`remote-devices.json`, `gesture`), après avoir vérifié sa forme (`proof::valid_key`, déjà écrit pour BC-2). `kind` n'est qu'**affiché** tant que G-4 ne l'a pas attesté. Un appareil de portée poste n'en a jamais : le serveur refuse une clé du geste avec un code de poste.

**Le défi** (`gesture_challenge`, portée `phone`) : `{ command, args }`, le feu vert que l'app va faire. Le serveur :
1. refuse si l'appareil n'a pas de clé du geste (refus nommé `proof-missing`, voir § 7) ;
2. calcule lui-même **la forme canonique du geste** à partir de `command` et des seuls arguments qui décident (pour `answer_permission` : l'agent, la demande, la décision ; pour `agent_launch` : le projet, le dossier, le harness, le mode, l'empreinte du premier message ; pour `ticket_approve` : le ticket ; pour `inbox_view_act` : la vue et l'acte ; pour `folder_project` : le dossier ; pour `clone_start` : le dépôt et la destination) ;
3. écrit **le texte du geste**, depuis son propre état et dans la langue de l'appareil (« Autoriser `cargo test` pour tests-e2e · Escouade · Travail »), coupé à ce que montre une feuille du système, jamais tiré d'un texte du client ;
4. tire 32 octets au hasard, et garde `{ défi, appareil, connexion, geste canonique, fin }` **dans la connexion seule** : 60 s (le temps d'un geste humain, quand les défis de BC-2 en vivent 10), quatre au plus en attente par connexion, le plus ancien lâché ;
5. répond `{ challenge, text, expiresAt }`.

**Ce qui est signé** (un nouveau schéma à côté de `escouade-browser-proof/v1`, dans `proof.rs`) :

```
escouade-gesture-proof/v1
<id du serveur>
<appareil>
<défi>
<empreinte SHA-256 du geste canonique>
<texte montré>
```

Le texte est signé avec le reste, pour que le geste et ce qu'on a lu ne puissent pas se séparer.

**Le feu vert** porte la preuve dans l'enveloppe de l'appel (`proof: { challenge, signature }`), pas dans les arguments : les commandes gardent leur signature. Le serveur, à la garde (§ 5) :
- retrouve le défi **de cette connexion**, en temps constant ; un défi d'une autre connexion, déjà servi ou dépassé est refusé ;
- recalcule le geste canonique **de l'appel reçu** et le compare à celui du défi : un défi demandé pour autoriser la demande r-12 ne sert pas pour la demande r-13, ni pour un refus, ni pour un autre agent ;
- refait le message avec l'id du serveur, l'appareil de la connexion (jamais celui que dit le client) et le texte qu'il a lui-même écrit, puis vérifie la signature par `ring` (`ECDSA_P256_SHA256_ASN1` pour le natif, la forme fixe pour WebCrypto ; § 8 pour WebAuthn) ;
- consomme le défi, qu'il réussisse ou non.

**Les refus** sont nommés (`proof`, avec une raison : `missing`, `unknown`, `late`, `other-gesture`, `signature`) et dits par l'app (« Ce feu vert n'a pas pu être prouvé : refais le geste »). Une signature fausse compte comme un essai raté de sa source, comme un jeton faux. Cinq en 10 minutes : une ligne au journal d'administration et une notification aux postes (« Des feux verts mal prouvés viennent de Téléphone de … »), sans révocation automatique. Le journal dit la raison, jamais le défi, la signature, la clé ni le texte.

## 5. Les actions concernées

**La garde** : une fonction du cœur, `green_light(gesture)`, appelée **aux mêmes endroits que `car_gate`** (`answer_permission` et `answer_edit` dans `core.rs` ; `ticket_start`, `ticket_resume` et `ticket_approve` dans `tickets.rs` ; `inbox_answer`, `inbox_view_act`, `launch_from_phone`), et en plus dans `ticket_resolve_conflict`, `folder_project` et `clone_start`. La voiture prend la même liste : « L'agent résout » devient pour elle aussi un feu vert, refusé pendant la conduite. Elle ne fait rien pour la fenêtre du poste, pour un appareil de portée poste ou pour un agent (qui a ses propres règles). Pour un appareil de portée `phone`, elle demande la preuve du geste. Une seule liste, celle des feux verts, tenue pour la voiture et pour la preuve : un feu vert ajouté plus tard est gardé deux fois ou pas du tout, et un test le vérifie (chaque commande de portée `phone` est classée « feu vert » ou « sans preuve », comme `remoteapi_tests` classe déjà les portées).

| Geste | Commande | Preuve |
| --- | --- | --- |
| « Autoriser » une commande, « Approuver le plan » | `answer_permission` (`allow`), `inbox_view_act` (`allow`, `approve`) | Oui |
| « Oui » à un feu vert de la boîte | `inbox_answer` (`gate`, oui) | Oui |
| « Valider » un ticket (un merge suit) | `ticket_approve`, `inbox_view_act` | Oui |
| « Lancer » un ticket, « Reprendre », « L'agent résout » | `ticket_start`, `ticket_resume`, `ticket_resolve_conflict` | Oui |
| « Prendre » un agent passé, accepter une tâche programmée ou une proposition d'équipe | `inbox_view_act` (`take`, `accept` de ces sources) | Oui |
| Lancer un agent, « Créer et lancer » | `agent_launch` (`launch_from_phone`) | Oui |
| Faire un projet d'un dossier du serveur, cloner un dépôt | `folder_project`, `clone_start` | Oui (nouveau : pas de verrou aujourd'hui) |
| Reprendre les agents après un arrêt brutal | `crash_resume` | Oui (nouveau, choix C6) |
| Écrire à un agent | `send_message` | Selon le choix C1 |
| Refuser, répondre à une question, choisir une option, « Plus tard », renvoyer un ticket, déléguer au chef, créer un ticket dans « À faire » | … | Non (M3 inchangé) |

`folder_project` et `clone_start` ne font agir personne, mais ils préparent un lancement dans un dossier choisi depuis le téléphone. Ils prennent la preuve parce qu'elle ne coûte qu'un geste de plus, au moment où l'utilisateur crée déjà quelque chose. Pour l'utilisateur, « Créer et lancer » ne demande qu'un verrou : le natif signe les deux défis du même passage. Sous Android et iOS, une ouverture de la clé ne sert qu'à une signature. Le serveur accepte donc un défi qui nomme **une suite de gestes** (`gestures: [...]`), consommée dans l'ordre, dans les 60 s.

## 6. L'attestation des clés (G-4, à part)

Sans attestation, la preuve lie chaque feu vert à la clé donnée à l'appairage. L'attestation prouve en plus d'où vient cette clé :
- **Android, l'attestation des clés** (`setAttestationChallenge`) : une chaîne de certificats jusqu'à la racine de Google, dont l'extension dit que la clé est dans le TEE ou le StrongBox, qu'elle demande l'authentification de l'utilisateur, et quel paquet signé l'a faite. Le serveur vérifie la chaîne, la racine, le défi de l'appairage, `userAuthType`, l'id du paquet et l'empreinte de son certificat de signature, et il consulte la liste de révocation publiée par Google ;
- **iOS, App Attest** (`DCAppAttestService`) : Apple ne certifie pas les drapeaux d'accès d'une clé de la Secure Enclave. App Attest prouve que l'app est la nôtre, sur un vrai iPhone. Sa clé signe, à l'appairage, la moitié publique de la clé du geste. Le serveur vérifie l'objet d'attestation (CBOR, la racine d'App Attest d'Apple, l'id de l'app). Il faut la capacité App Attest dans le profil de l'app (un geste de l'utilisateur, au portail d'Apple) ;
- **La PWA** : les authentificateurs de plateforme ne donnent en général pas d'attestation utilisable (`none`). Rien n'est vérifié de plus pour elle.

Une clé attestée est montrée comme telle dans Réglages › Appareils (« Clé matérielle, attestée »). Le choix C2 dit s'il faut **l'exiger** (refuser l'appairage d'un téléphone non attesté) ou seulement la montrer. Recommandé : la montrer d'abord ; l'exiger dans une version suivante, une fois les essais faits sur assez de téléphones, parce qu'Android est très divers.

## 7. Les téléphones déjà appairés, et l'ordre de sortie

- **Un téléphone appairé avant** n'a pas de clé du geste. Il garde tout ce qui se passe de preuve. Ses feux verts sont refusés (`proof-missing`), et l'app le dit dans une bande : « Appaire de nouveau ce téléphone : ses feux verts se prouvent désormais au serveur. » Ajouter une clé à un appareil déjà appairé n'est pas permis : l'appairage (un code de dix minutes, montré sur le poste) est le seul moment où le serveur apprend une clé. Le protocole et les données des serveurs peuvent changer (2.3.x) : un réappairage par téléphone est le prix accepté.
- **L'ordre** : l'app des stores qui sait signer (G-2) part **avant** le serveur qui l'exige. Elle n'envoie sa clé et ne demande un défi que si le serveur annonce la preuve dans sa poignée de main ; avec un serveur plus ancien, elle fait comme aujourd'hui. Le serveur et la PWA (G-1, G-3) partent ensuite dans la même 2.3.x. La PWA vient du serveur lui-même, elle est donc toujours à sa version.
- **Pas de réglage pour l'éteindre.** Les essais utilisent des clés `test` (WebCrypto dans le navigateur des e2e, une clé logicielle sur le simulateur). Le serveur les accepte comme les autres, et Réglages › Appareils les montre « Clé de test ».

## 8. Le client web : la PWA

**Aujourd'hui** (`pwa/webauthn.ts`), la PWA fait une clé WebAuthn de plateforme (`userVerification: "required"`) au premier geste. Elle vérifie elle-même les drapeaux « présent » et « vérifié » : c'est un verrou de la page, pas une preuve.

**Demain** :
- **À l'appairage**, juste après la clé de l'appareil (BC-2) et dans le même échange, la PWA crée sa clé WebAuthn avec un défi **du serveur**. Elle envoie `clientDataJSON` et l'objet d'attestation (`attestation: "none"`). Le serveur vérifie le type (`webauthn.create`), le défi, l'origine (celle de l'appairage), l'empreinte du `rpId`, les drapeaux UP et UV et la clé ES256 (COSE). Il garde l'id de la clé, sa moitié publique et le compteur. La clé faite au premier geste par la PWA d'aujourd'hui est abandonnée.
- **À chaque feu vert**, le défi du serveur (§ 4) devient le `challenge` WebAuthn : l'empreinte SHA-256 du message du § 4, pour que l'assertion couvre le geste. Le serveur vérifie `type` (`webauthn.get`), le défi, l'origine (`crossOrigin` faux), l'empreinte du `rpId`, UP et UV, un compteur qui monte (quand il n'est pas nul), puis la signature sur `authenticatorData || SHA-256(clientDataJSON)`.
- **Le code** : la vérification WebAuthn tient en peu de lignes avec `ring` et un lecteur CBOR, limité à ES256. Recommandé plutôt qu'une bibliothèque WebAuthn complète, qui amènerait OpenSSL dans le serveur. Une cible de fuzz (`fuzz/`) couvre la lecture de `authenticatorData` et de la clé COSE.

**Ce que la PWA prouve de moins que l'app des stores** :
- la feuille du navigateur ne montre pas le texte du geste, seulement le nom du site. La preuve dit « le propriétaire a passé le verrou à l'instant, pour ce geste-ci », pas « il a lu ce texte dans une feuille du système ». L'app montre le texte du serveur juste avant ;
- sur iPhone, et souvent sous Android, une clé WebAuthn de plateforme est une **clé d'accès synchronisée** (le Trousseau iCloud, le gestionnaire de Google). Elle vaut alors pour les appareils du même compte, pas pour ce seul téléphone. Les drapeaux « sauvegardable » et « sauvegardée » de `authenticatorData` le disent. Le serveur le garde et Réglages › Appareils l'écrit (« Clé du navigateur, synchronisée »). Le choix C5 dit s'il faut la refuser ;
- sans authentificateur (une adresse IP, un navigateur sans WebAuthn), les feux verts restent refusés, comme aujourd'hui.

**La page du navigateur à `/`** (portée poste) n'est pas concernée : elle a déjà le terminal, et sa protection est sa clé non extractible liée à son origine (BC-2).

## 9. Les choix qui reviennent à l'utilisateur

1. **C1. Un message à un agent.** Aujourd'hui sans verrou (M3). Un agent qui agit sans demander agit sur ce message. **Recommandé : la preuve pour un message à un agent en Bypass ou en `acceptEdits`** (les modes larges, posés exprès), pas pour un agent en Auto, le mode par défaut, qui garde ses propres garde-fous. Sinon chaque message demanderait le verrou. Autres : la preuve pour tout message à un agent qui ne demande pas (Auto compris) ; pas de preuve pour les messages.
2. **C2. L'attestation des clés.** **Recommandé : G-4 après G-1 à G-3, dans la 2.3.x, montrée et non exigée** ; l'exiger plus tard. Autres : l'exiger dès G-4 ; ne pas la faire.
3. **C3. Le code du téléphone en recours.** **Recommandé : le garder** (M3, `.userPresence`, `AUTH_DEVICE_CREDENTIAL`) : sans lui, un visage ou un doigt qui ne passe pas bloque tout feu vert. Autre : la biométrie seule (`.biometryCurrentSet`, `AUTH_BIOMETRIC_STRONG`), la clé perdue à chaque nouvelle empreinte ou visage.
4. **C4. Android 8 à 10 sans biométrie forte.** **Recommandé : la clé ouverte 10 s après le verrou, dite dans Réglages › Appareils.** Autres : la biométrie seule sur ces versions ; refuser les feux verts sur ces téléphones.
5. **C5. Une clé d'accès synchronisée dans la PWA.** **Recommandé : l'accepter et le montrer.** Autre : la refuser (la PWA sur iPhone n'aurait alors plus de feu vert).
6. **C6. « Reprendre » après un arrêt brutal** (`crash_resume`). **Recommandé : sous preuve** (et donc sous verrou dans l'app) : il relance des agents. Autre : le laisser sans, comme aujourd'hui.

## 10. Les tickets proposés

Les coûts sont en heures d'agent.

| Ordre | Ticket | Ce qu'il fait | Coût |
| --- | --- | --- | --- |
| 1 | **G-1 · Le cœur et le protocole** | `gesture` dans `pair` et dans `remote-devices.json` ; `gesture_challenge` ; le schéma `escouade-gesture-proof/v1` dans `proof.rs` ; la preuve dans l'enveloppe d'un appel ; `green_light` aux endroits de `car_gate`, plus `folder_project`, `clone_start`, `crash_resume` et `send_message` selon C1 et C6 ; le geste canonique et son texte, par commande ; les refus nommés, le compte des essais ratés, le journal ; la preuve annoncée dans la poignée de main ; Réglages › Appareils (la sorte de clé, « à appairer de nouveau ») ; le test qui classe chaque commande de portée `phone` ; essais Rust de chaque refus (pas de clé, défi d'une autre connexion, rejoué, en retard, autre geste, autre décision, autre appareil, autre serveur, signature fausse, une suite de gestes) ; `docs/REMOTE.md`, `docs/MOBILE.md` et la spec. | 3 h |
| 2 | **G-2 · Le natif et l'app des stores** (après G-1) | La clé du geste à `finishPairing` (Android : par usage dès l'API 30, la voie de C4 avant, StrongBox ; iOS : Secure Enclave, `.userPresence`, clé logicielle au simulateur seulement) ; `signGesture({ space, challenge, text, message })` dans le plugin, le texte du serveur dans la feuille ; `lock.ts` qui rend une preuve et non plus un booléen, `act.ts` et les écrans qui demandent le défi puis joignent la preuve ; un serveur plus ancien servi comme aujourd'hui ; la bande « Appaire de nouveau ce téléphone » ; Vitest et e2e (une clé WebCrypto `test` dans le navigateur des e2e, vérifiée par un vrai `escouade-server`). | 3 h 30 |
| 2 | **G-3 · La PWA** (après G-1, en parallèle de G-2) | La clé WebAuthn enregistrée à l'appairage par un défi du serveur ; l'assertion sur le défi du geste ; la vérification WebAuthn ES256 du serveur (`ring`, CBOR), sa cible de fuzz ; le drapeau « synchronisée » ; e2e `pwa.spec.ts` avec l'authentificateur virtuel de Chromium (enregistrement, feu vert prouvé, refusé sans UV, refusé avec un autre défi). | 2 h |
| 3 | **G-4 · L'attestation** (après les essais de G-2, selon C2) | Android : l'attestation des clés (chaîne, racine de Google, extension, paquet et certificat, liste de révocation). iOS : App Attest (l'objet CBOR, la racine d'Apple, l'id de l'app). « attestée » dans Réglages › Appareils ; essais avec des chaînes enregistrées. | 4 h |

**En tout** : 8 h 30 pour G-1 à G-3, 6 h 30 de bout en bout (G-2 et G-3 en parallèle) ; 12 h 30 avec G-4. Ce qu'il faut à côté, et qui est à l'utilisateur : la sortie de l'app aux stores avant celle du serveur (§ 7), la capacité App Attest au portail d'Apple pour G-4, et les essais du § 11.

**Le coût par plateforme**, pour comparer :

| Plateforme | Agent | Ce qui pèse |
| --- | --- | --- |
| Le serveur (cœur, protocole) | 3 h (G-1) + 45 min de WebAuthn dans G-3 + 2 h d'attestation dans G-4 | Le geste canonique de chaque commande ; une liste de feux verts tenue avec celle de la voiture |
| Android | 1 h 30 dans G-2 + 1 h dans G-4 | Deux voies (API 30 et plus, API 26 à 29), StrongBox ou TEE, beaucoup de téléphones différents à essayer |
| iOS | 1 h 15 dans G-2 + 1 h dans G-4 | Pas de Secure Enclave au simulateur ; App Attest demande un geste au portail d'Apple |
| L'app (le JavaScript commun) | 45 min dans G-2 | `lock.ts` rend une preuve ; chaque geste demande son défi |
| La PWA | 1 h 15 dans G-3 | La feuille du navigateur ne montre pas le texte ; clés synchronisées |

## 11. Les essais sur un vrai téléphone (gestes de l'utilisateur)

Aucun agent ne les fait : ils demandent un vrai téléphone, un vrai verrou et l'app installée depuis les stores (ou une build signée). Chacun vérifie que le feu vert passe avec le verrou, qu'il est refusé quand le verrou est annulé, et ce que dit Réglages › Appareils.

1. **Android 11 ou plus, avec empreinte** : appairer, autoriser une commande. La feuille montre le texte du serveur, et la commande part. Annuler la feuille : rien ne part.
2. **Android 11 ou plus, code seul** (aucune biométrie) : « Utiliser le code », la commande part.
3. **Android 8 à 10** (si un tel téléphone est à portée) : la voie choisie en C4.
4. **Un Android avec StrongBox** (un Pixel récent) et **un sans** : la sorte de clé montrée dans Réglages › Appareils.
5. **Android, une empreinte ajoutée après l'appairage**, puis **le verrou d'écran retiré** : ce que devient la clé, et la bande qui demande un nouvel appairage.
6. **iPhone avec Face ID**, puis **avec Touch ID** si possible : appairer, valider un ticket ; le texte dans la feuille ; le code en recours.
7. **iPhone, le code retiré puis remis** : la clé perdue, la bande, le nouvel appairage.
8. **« Créer et lancer »** sur chaque téléphone : un seul verrou pour les deux gestes.
9. **La PWA sous Chrome Android** et **sous Safari iPhone (installée)** : appairer, autoriser une commande ; « synchronisée » dit ou non dans Réglages › Appareils.
10. **Un téléphone appairé avant la mise à jour** : la bande, le feu vert refusé, puis accepté après un nouvel appairage.
11. **Le délai** : depuis la notification jusqu'au feu vert prouvé, toujours moins de 15 s (`docs/MOBILE.md` § 2).
12. **Avec G-4** : un Android et un iPhone montrés « attestés » ; App Attest après la capacité posée au portail d'Apple.

## 12. Ce qui n'est pas retenu, et pourquoi

- **Une fenêtre de grâce** (un verrou pour plusieurs feux verts pendant une minute) : M3 l'a écartée (une fois par réponse). La preuve suit M3. Seule « Créer et lancer » signe deux gestes d'un verrou, parce que c'est un seul geste pour l'utilisateur.
- **Signer avec la clé d'appairage ou le jeton** : ils servent sans le verrou (le tunnel, les notifications). Une preuve doit venir d'une clé que seul le verrou ouvre.
- **Le geste confirmé sur le poste** (le téléphone propose, le poste valide) : c'est contraire à l'idée de l'app, qui sert à répondre loin du poste.
- **Android Protected Confirmation** : § 2.
- **Une bibliothèque WebAuthn complète** : § 8.

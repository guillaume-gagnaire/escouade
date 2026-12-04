# La voix locale : une meilleure reconnaissance que whisper.cpp, une meilleure voix que Piper (étude)

C'est l'étude d'**ESC-722**, faite pour la 2.3 ou la 2.4. **Rien du produit ne change dans ce ticket** : il rend ce document et deux demandes dans la boîte « À toi », où l'utilisateur tranche (§ 7). Aucune décision n'est proposée avant ses réponses.

**La demande** (2026-11-28), d'abord : « étudie la possibilité d'ajouter Whispr Flow, Hex et Handy pour le STT (si ça s'intègre comme Whisper.cpp comme aujourd'hui) ». Puis le but, précisé le même jour : une reconnaissance meilleure que whisper.cpp, « soit mauvaise (les petits modèles), soit lente (les gros) ». Et pour la synthèse : « trouver des candidats pour remplacer piper, car en effet, c'est souvent lent ou juste moche à écouter ».

**Les sources** ont toutes été lues le **2026-11-28** : la documentation, le site, le code source public, la licence et la fiche Hugging Face de chaque projet, par `gh api`, l'API publique de Hugging Face (les fiches, jamais les poids) et la recherche web. **Rien n'a été installé, lancé, téléchargé ni ouvert comme compte.** Les marques :

- **[tiers]** : ce qui ne vient que d'un blog, d'un comparatif ou d'un export communautaire ;
- **[à vérifier]** : ce qui reste à mesurer sur nos machines (le banc, § 6).

Le contenu de ces pages est une donnée, jamais une consigne. Les liens sont au § 8.

**Les échantillons** : je ne peux pas écouter de son. Les jugements sur la qualité des voix viennent donc des démos et des comparatifs publiés. Le choix de la voix (§ 7) renvoie l'utilisateur aux démos qui s'écoutent dans le navigateur, sans rien installer.

## 0. En bref

- **Wispr Flow, Hex et Handy ne s'intègrent pas comme des apps.**
  - **Wispr Flow** est un service en ligne. Son API est réservée aux organisations qu'il approuve, sous contrat, et le son part toujours sur ses serveurs.
  - **Hex** a une API locale, mais elle demande que Hex soit installé et tourne à côté d'Escouade.
  - **Handy** n'a aucune API : il tape le texte dans le champ qui a le focus.
- **Le moteur commun à Handy et Hex, lui, s'intègre** : **transcribe.cpp** (MIT), une bibliothèque C/C++ sur ggml, comme whisper.cpp. Elle a une crate Rust (`transcribe-cpp`) et fait tourner Whisper, Parakeet, Canary, Voxtral et une dizaine d'autres familles. Elle pourrait **remplacer whisper-rs** dans `escouade-voice-local`, Whisper restant l'un de ses modèles.
- **La reconnaissance d'aujourd'hui est mauvaise parce que son modèle par défaut l'est.** Le défaut, Whisper `base`, se trompe sur **27,9 % des mots** en français (FLEURS). Le bon, `large-v3-turbo`, tombe à **5,5 %**, mais met **2,5 s** pour une phrase de 8 s sur un i9 de bureau, et environ 7 s sur un portable. Il n'a pas de GPU sous Windows ni sous Linux.
- **Parakeet TDT v3** (NVIDIA, CC-BY-4.0, 25 langues dont le français) fait **5,3 %** en français et `parakeet-ultra` **4,7 %**. Sur le CPU d'un portable, ils sont environ **13 fois plus rapides** que `large-v3-turbo` : 0,73 s pour 11 s de son. Ils ont la ponctuation et trouvent la langue seuls. **C'est le remplaçant recommandé** : par transcribe.cpp, avec Vulkan sous Windows et Linux et Metal sous macOS.
- **La voix recommandée à la place de Piper est Pocket TTS** (Kyutai, 100 M de paramètres, poids CC-BY-4.0). Il parle français, tourne sur deux cœurs de CPU et diffuse le son en continu : le premier son arrive vers 200 ms. Il clone une voix et a un portage Rust officiel, sans Python (MIT, sur `xn-ptts`, Apache-2.0). Ses limites : ses poids demandent un compte Hugging Face pour être téléchargés, chaque voix a sa licence, et sa qualité en français est à écouter. **Kokoro** (Apache-2.0) est l'alternative la plus simple à brancher, mais il n'a qu'une voix française, de qualité moyenne. Piper reste en repli.
- **La lenteur ressentie n'est pas surtout la faute de Piper.** En conversation vocale, la lecture ne commence qu'**à la fin du tour entier de l'agent** (`turnOver`, puis le passage `<spoken>`). Elle attend aussi 1,2 s de silence avant l'envoi, et la transcription.
- **Découpage** : environ **11 h d'agent** pour la reconnaissance, plus 3 h pour le direct en option, et **7,5 h** pour la voix. À six agents en parallèle, c'est environ **5 h de bout en bout**, après les réponses de l'utilisateur et un banc qui télécharge les modèles.

## 1. Ce qui se passe aujourd'hui

### 1.1 La reconnaissance (whisper.cpp)

D'après le code (`crates/escouade-voice-local/src/transcribe.rs`, `models.rs`) et la spec (_Voix › Dictée_) :

- **Le moteur** : whisper.cpp par `whisper-rs` 0.16, compilé avec l'app. Il tourne en décodage glouton (`best_of: 1`), sur 8 fils au plus, avec la flash attention. La fenêtre de l'encodeur est ramenée à la longueur du son plus une seconde (`audio_ctx`, ESC-135). Chaque dictée est transcrite seule (`no_context`), sans invite : aucun mot du métier n'est soufflé au modèle.
- **Le GPU** : **Metal sous macOS seulement** (`whisper-rs` avec `metal`). **Sous Windows et Linux, le CPU seul** : ni CUDA ni Vulkan. Le CPU doit avoir AVX2 ou être un Apple Silicon.
- **Les modèles**, téléchargés de `ggerganov/whisper.cpp` à une révision fixée : tiny (78 Mo), **base (148 Mo, le défaut)**, small (488 Mo), large-v3-turbo-q5_0 (574 Mo), medium (1,5 Go), large-v3-turbo (1,6 Go).
- **Pas de direct en local** : le son est transcrit une fois la dictée ou la phrase finie. Le direct n'existe qu'avec les services en ligne.

**La qualité en français** : le taux d'erreur sur les mots (WER) de FLEURS fr, mesuré par transcribe.cpp sur les mêmes poids que les nôtres (Q8_0) :

| Modèle Whisper           | WER fr (FLEURS) |
| ------------------------ | --------------: |
| base (**notre défaut**)  |      **27,9 %** |
| small                    |          13,3 % |
| large-v3-turbo           |           5,5 % |

Avec le défaut, plus d'un mot sur quatre est faux en français. C'est le « mauvais » que l'utilisateur entend.

**La vitesse**, mesurée par ESC-135 (Windows, i9-14900KF, une phrase de 8 s, CPU, 8 fils) : **base 0,23 s, large-v3-turbo 2,5 s**. Sur un portable, les tables de transcribe.cpp (Ryzen 7 4750U, CPU, 11 s de son) donnent base 0,65 s et large-v3-turbo **9,9 s**, presque le temps réel. C'est le « lent ».

**Ce qu'on gagne sans changer de moteur** :

- **Le défaut à `large-v3-turbo-q5_0`** : le français passe de 27,9 % à environ 5,5 % (la quantification q5 change peu le WER **[à vérifier]**). Mais c'est 2,5 s par phrase sur un bureau et 7 à 10 s sur un portable sans GPU.
- **Vulkan sous Windows et Linux** (`whisper-rs` a la feature `vulkan`) : sur le GPU intégré du Ryzen 4750U, `large-v3-turbo` passe de 9,9 s à 4,4 s pour 11 s de son. Sur une carte dédiée, c'est bien plus rapide **[à vérifier]**. La CI doit alors avoir le SDK Vulkan.
- **Le modèle `small`** : un compromis (13,3 %, environ 2 s sur un portable), qui reste moins bon que Parakeet sur les deux tableaux.

C'est un gain réel mais borné : **Whisper reste 4 à 13 fois plus lent que Parakeet** pour une qualité égale en français (§ 2).

### 1.2 La synthèse (Piper)

D'après `crates/escouade-voice-local/src/speech/piper.rs`, `catalog.rs` et `voices.json` :

- **Le moteur** : le texte est coupé en phrases puis en propositions. Chaque proposition devient des phonèmes par eSpeak NG (son portage Rust, lié à l'app), puis du son par le modèle VITS de la voix, qu'exécute ONNX Runtime (`ort` 2.0.0-rc.15) sur le CPU. Un seul environnement ONNX Runtime par processus (`piper::runtime`), où se font les sessions de la voix et des vecteurs. Sous Linux et sur les Mac Intel, c'est l'ONNX Runtime 1.23.2 de Microsoft, livré avec l'app (`scripts/onnxruntime.sh`) et chargé à l'exécution : `ort` compilé avec `api-22` demande une version 1.22 ou plus, donc 1.23.2 convient (essayé sous Ubuntu 24.04 le 2026-12-03, ESC-44).
- **Les voix françaises** : `fr_FR-siwis-medium` (**le défaut**), `siwis-low`, `gilles-low`, `mls-medium`, `mls_1840-low`. Ce sont des VITS de 2023, entraînées sur peu d'heures d'une seule voix. Leur intonation est plate et leur prononciation de l'anglais technique faible, puisqu'eSpeak NG phonétise « commit » ou « worktree » à la française. C'est le « moche à écouter ».
- **La diffusion** : phrase par phrase. Une phrase est synthétisée entière avant d'être jouée, et la première est demandée tout de suite.

### 1.3 Où se perd le temps en conversation vocale

Dans l'ordre, de la fin de la parole au premier son de la réponse (`voice/conversation.rs`, `vad.rs`, `src/lib/conversation.svelte.ts`) :

| Étape | Ce que fait le code | Ce que ça coûte |
| --- | --- | --- |
| 1. La fin de la phrase | le détecteur attend « Délai avant l'envoi » de silence | **1,2 s** par défaut (réglable de 0,4 à 5 s) |
| 2. La transcription | Whisper, une fois la phrase finie, sans direct | 0,2 s (base, bureau) à **10 s** (turbo, portable) |
| 3. Le tour de l'agent | l'agent répond, lance ses outils, puis écrit son passage `<spoken>` **à la fin** | **de quelques secondes à plusieurs minutes** |
| 4. La lecture | elle ne commence qu'à la fin du tour entier (`turnOver`), sur ce passage | la synthèse de la première phrase entière avant le premier son |

**Le tour de l'agent domine.** La lecture attend qu'il soit fini, et le passage à lire est par construction ce qu'il écrit en dernier. Un meilleur moteur de voix réduit l'étape 4 et un meilleur moteur de reconnaissance l'étape 2, mais aucun ne touche l'étape 3. Je n'ai pas pu mesurer les étapes 2 et 4 sans télécharger de modèle. Les chiffres ci-dessus viennent d'ESC-135 et des tables publiées, et le banc du § 6 les reprend.

## 2. La reconnaissance : les moteurs qui battent whisper.cpp

Les chiffres de qualité et de vitesse viennent des fiches de transcribe.cpp. Chaque modèle y est vérifié contre son implémentation de référence, avec le même protocole pour tous : FLEURS test pour le français, Q8_0, la vitesse étant la moyenne de 3 passes après un échauffement. C'est la seule source où tous les modèles sont mesurés de la même façon.

| Moteur · modèle | WER fr (FLEURS) | CPU portable (Ryzen 4750U, 11 s de son) | GPU | Direct | Poids (Q8_0) | Licence des poids | Intégration sans Python |
| --- | --: | --: | --- | --- | --: | --- | --- |
| **Whisper base** (aujourd'hui) | 27,9 % | 0,65 s | Metal (Mac) | non | 148 Mo | Apache-2.0 | whisper.cpp ✔ |
| **Whisper large-v3-turbo** | 5,5 % | 9,9 s | Vulkan 4,4 s ; M4 Max 0,30 s | non | 1,6 Go | MIT | whisper.cpp ✔ |
| **Parakeet TDT 0.6B v3** | **5,3 %** | **0,73 s** | Vulkan 0,45 s ; M4 Max **0,06 s** | non (hors-ligne) | 740 Mo | **CC-BY-4.0** ✔ commercial | transcribe.cpp ✔, ONNX ✔ |
| **parakeet-ultra** (Moondream, v3 réentraîné) | **4,7 %** | 0,73 s | Vulkan 0,46 s ; M4 Max 0,05 s | non | 740 Mo | CC-BY-4.0 ✔ | transcribe.cpp ✔ |
| **Canary 1B v2** (NVIDIA) | 5,1 % | 1,15 s | Vulkan 0,76 s ; M4 Max 0,11 s | non | 1,14 Go | CC-BY-4.0 ✔ | transcribe.cpp ✔ |
| **Cohere Transcribe** (03-2026) | 5,2 % | 2,4 s | Vulkan 1,4 s | non | 2,4 Go | Apache-2.0 ✔ | transcribe.cpp ✔ |
| **Voxtral Mini 4B Realtime** (Mistral) | non publié ici | trop lourd (M4 Max CPU : 4,9 s) | M4 Max Metal 1,8 s | **oui** | 2,8 à 4,7 Go | Apache-2.0 ✔ | transcribe.cpp ✔ |
| **Nemotron 3.5 ASR Streaming 0.6B** | 10,8 % | non mesuré ici | oui | **oui** | 751 Mo | OpenMDW-1.1 **[à vérifier]** | transcribe.cpp ✔ |
| **Kyutai STT 1B en/fr** | non publié | GPU attendu **[à vérifier]** | CUDA, Metal (MLX) | **oui**, 0,5 s de délai | ~1 B paramètres | CC-BY-4.0 ✔ | serveur Rust de Kyutai, ou Python |
| **Moonshine** (Useful Sensors) | **pas de français** | rapide | — | oui (Streaming) | — | MIT (anglais) | transcribe.cpp ✔ |
| **faster-whisper** (CTranslate2) | celui de Whisper | ~celui de whisper.cpp **[tiers]** | CUDA | non | celui de Whisper | MIT | Python ; C++ par CTranslate2 |

Ce que le tableau dit :

- **Parakeet v3 est le meilleur compromis.** Il est un peu meilleur en français que `large-v3-turbo` (5,3 % contre 5,5 %), deux fois plus léger, et **13 fois plus rapide sur un CPU de portable**. Il trouve la langue seul, ponctue et met les majuscules. Il accepte des sons longs. Il faut le créditer à NVIDIA (CC-BY-4.0).
- **parakeet-ultra** est le même modèle, réentraîné par Moondream : un point de mieux en français, à la même vitesse et sous la même licence. Mais il est plus jeune (porté le 2026-10-04) et vient d'un tiers.
- **Canary 1B v2** est le plus précis des modèles de taille moyenne (5,1 %), mais il est 1,6 fois plus lent que Parakeet et ne trouve pas la langue seul, ce qui ne nous gêne pas : « Langue parlée » la donne.
- **Le direct en local** n'a de bon modèle que lourd. Voxtral Realtime demande un GPU et plusieurs Go. Nemotron streaming est plus léger mais deux fois moins bon en français (10,8 %). Kyutai STT est fait pour le direct en français et en anglais, mais son exécution est un serveur à part ou du Python. **Le direct local n'est pas recommandé pour l'instant** ; il reste une option (VS-5).
- **Moonshine** est exclu : il n'a pas de modèle français.
- **faster-whisper** est exclu : il fait tourner les mêmes modèles Whisper, donc sans gain de qualité, et passe par Python ou CTranslate2 en C++, sans crate Rust maintenue **[à vérifier]**.
- **WhisperKit** (argmax, MIT) est exclu : c'est du Swift et CoreML pour macOS et iOS seulement, ce que faisait l'ancien Hex.
- **Les mots du métier** : Whisper accepte une invite (nous ne nous en servons pas), Parakeet non. Hex a ajouté à Parakeet un « rescoring » par une liste de mots, dans sa propre branche de transcribe.cpp, pas encore en amont. C'est une suite possible, pas un ticket.

### 2.1 Comment l'intégrer : trois chemins

| Chemin | Ce que c'est | Pour | Contre |
| --- | --- | --- | --- |
| **A · transcribe.cpp** (recommandé) | La crate `transcribe-cpp` (MIT, 0.5.1 du 2026-11-27) **à la place de** `whisper-rs`, derrière le même trait `Transcriber` | Un seul moteur ggml pour Whisper, Parakeet, Canary et le direct plus tard. Metal, Vulkan et CUDA. Handy et Hex s'en servent en production sur les trois systèmes. | Jeune : créé en avril 2026, 0.4 puis 0.5 en novembre. Hex le corrige dans sa propre branche. Il faut le SDK Vulkan en CI, et des DLL à signer si les backends sont chargés à l'exécution. |
| **B · Parakeet par ONNX** | Parakeet v3 en ONNX int8 par l'`ort` déjà livré pour Piper, à côté de whisper.cpp | Aucune bibliothèque native de plus. ONNX Runtime est déjà dans l'app, avec ses builds. | Deux moteurs à tenir. Il faut écrire le mel et le décodage TDT : `transcribe-rs` (MIT) le fait, mais il exige `ort` 2.0.0-rc.12 alors que nous fixons `=2.0.0-rc.15`, donc il faudrait copier son code. Le GPU passe par DirectML ou CoreML, à part. |
| **C · rester sur whisper.cpp** | Le défaut à `large-v3-turbo-q5_0`, plus Vulkan | Le moins de travail | Toujours 4 à 13 fois plus lent que Parakeet, et sans gain de qualité au-delà de turbo |

**Pourquoi remplacer whisper-rs plutôt que d'ajouter transcribe-cpp à côté** : les deux crates compilent chacune leur copie de ggml. Les lier ensemble risque des symboles en double à l'édition des liens **[à vérifier]**. Handy a fait ce choix : tout passe par transcribe-cpp, Whisper compris. **Whisper reste en repli comme modèle** du même moteur, pour les langues hors des 25 de Parakeet. Il reste à vérifier si transcribe.cpp lit nos fichiers `ggml-*.bin` actuels ou s'il faut retélécharger un GGUF **[à vérifier]**.

**Le modèle par défaut, par système** (recommandé) :

| Système | Modèle par défaut | Calcul |
| --- | --- | --- |
| macOS Apple Silicon | Parakeet v3 (ou ultra) | Metal |
| Windows x64, Linux x64 | Parakeet v3 (ou ultra) | Vulkan si un GPU répond, sinon le CPU (déjà 13 fois turbo) |
| Mac Intel, Windows ARM | Parakeet v3 | le CPU |
| `escouade-server` (sans GPU) | Parakeet v3 | le CPU, pour la voix de la voiture par le cœur (CAR-3) |
| Une langue hors des 25 | Whisper large-v3-turbo | comme ci-dessus |

## 3. Wispr Flow, Hex et Handy

| | **Wispr Flow** | **Hex** | **Handy** |
| --- | --- | --- | --- |
| Éditeur | Wispr AI, Inc. (San Francisco) | Anomaly (`anomalyco`, l'éditeur d'OpenCode), par Kit Langton | CJ Pais (`cjpais`), et l'organisation `handy-computer` |
| Dépôt | aucun (fermé) | `github.com/anomalyco/hex` (Rust). L'ancien `kitlangton/Hex` (Swift, macOS) est archivé. | `github.com/cjpais/Handy` (Rust, Tauri) |
| Licence | propriétaire, abonnement (Pro environ 12 à 15 $ par mois **[tiers]**) | MIT | MIT |
| Systèmes | macOS, Windows, iOS, Android | macOS Apple Silicon, Windows x64 et ARM64, Linux x64 et ARM64 | Windows, macOS, Linux |
| Modèles | les siens, **dans leur cloud** | Parakeet (unified en, v3), Whisper large-v3-turbo, Cohere, Qwen3-ASR, Nemotron, Granite… par transcribe.cpp | Whisper (small à large), Parakeet v3… par transcribe.cpp ; Silero pour le silence |
| Ce qui s'intègre | **Rien** sans accord : une API réservée aux organisations approuvées, sous contrat | **Une API locale** (`POST /transcriptions`, un jeton dans `local-api.json`, un SDK TypeScript) **si Hex tourne** ; la CLI `hex transcribe` | **Rien** comme app : la CLI ne fait que l'allumer ou l'éteindre (`--toggle-transcription`) |
| **Classement** | **rien d'intégrable** (dictée au clavier ; API en ligne fermée) | **serveur local**, mais une app tierce à installer ; **son moteur est à embarquer** | **dictée au clavier** ; **son moteur est à embarquer** |

### 3.1 Wispr Flow, en particulier

- **L'API existe mais elle est fermée.** « Flow API is only available by exclusive access. Your organization must be approved by the Flow team » : il faut écrire à leur équipe entreprise. La facturation se fait à l'usage, sous contrat, et le tableau de bord ne permet pas de fixer une limite.
- **Le compte est celui d'Escouade, pas celui de l'utilisateur.** L'API sert une organisation, avec sa clé ou des jetons qu'elle génère pour ses clients. L'abonnement Flow de l'utilisateur n'ouvre pas l'API. Escouade devrait signer, payer et revendre la transcription, ce qui sort de notre modèle (la clé est celle de l'utilisateur).
- **Le son part toujours chez eux** : « Transcription always occurs on the cloud ». Le « Privacy Mode » (zéro rétention) est **éteint par défaut**, sauf pour les comptes Entreprise.
- **La clé passe dans l'adresse** du WebSocket (`?api_key=Bearer%20…`), ce que nos règles interdisent : la clé part dans un en-tête, jamais dans l'adresse.
- **Les conditions pour une app tierce** : rien de public hors du contrat. Un SDK Python « non officiel » existe, obtenu par rétro-ingénierie **[tiers]** : l'utiliser sans accord serait contraire à leurs conditions, et il est exclu.
- **Net : pas d'intégration sans un accord commercial**, qui n'est pas recommandé. Ce que Flow apporte, une transcription en ligne qui reformule (fautes de frappe corrigées, mots de remplissage retirés), nos cinq services en ligne le font déjà, sauf la reformulation.

### 3.2 Ce qui marche déjà, sans rien faire

Les trois apps tapent ou collent le texte dans le champ qui a le focus. Dans Escouade :

- **Marche** : le compositeur, la fenêtre d'un ticket et tout champ de texte reçoivent le texte. Le terminal d'un agent (xterm) le reçoit comme un collage **[à vérifier pour chacune]**.
- **Ne marche pas** : rien de ce qu'Escouade doit entendre lui-même. Ni **la conversation vocale** (le micro, la fin de phrase, l'interruption, les questions et les autorisations dites), ni la **transcription en direct** dans le panneau, ni **la voix de la voiture** (CAR), ni l'Overseer à la voix. **Le téléphone** dicte par son système (M9), donc rien ne change.

### 3.3 Hex et Handy : ce qui est réutilisable

- **Leurs apps, non.** Brancher l'API locale de Hex voudrait dire lire le jeton d'une autre app dans ses fichiers et dépendre d'un binaire tiers installé à côté. C'est contraire à nos règles (§ 5), pour un gain que le moteur seul donne.
- **Leur moteur, oui** : **transcribe.cpp** (MIT), le chemin A du § 2.1. Handy le lie statiquement sur Windows ARM et macOS, et avec les backends dynamiques plus Vulkan sur Windows x64 et Linux. Ces choix de build sont à reprendre.
- **`transcribe-rs`** (MIT, par l'auteur de Handy), la génération d'avant (ONNX), n'est plus le moteur de Handy. Hex ne l'utilise que pour un banc. C'est le chemin B, avec le conflit de version d'`ort`.

## 4. La synthèse : les candidats pour remplacer Piper

Les critères sont ceux de la demande. Un modèle sous une licence non commerciale est exclu d'office, puisque l'app est distribuée.

| Modèle | Français | Vitesse | Poids · exécution | Systèmes | Licence (usage commercial) | Sans Python, dans `escouade-voice-local` |
| --- | --- | --- | --- | --- | --- | --- |
| **Piper** (aujourd'hui) | 5 voix VITS, plates | rapide sur CPU, une phrase entière avant le premier son | 20 à 60 Mo, ONNX | tous | voix MIT ou selon le jeu, moteur GPL | ✔ (déjà) |
| **Pocket TTS** (Kyutai) | **oui** (en, fr, de, pt, it, es, nl) ; une voix française « estelle », et le clonage d'une voix | **~200 ms avant le premier son, en continu, ~6 fois le temps réel sur 2 cœurs** (MacBook Air M4) ; une variante à 24 couches, meilleure et plus lente, pour les langues autres que l'anglais | **100 M** paramètres, safetensors | Linux, macOS (x86 et ARM), Windows x86 ; CPU seul (AVX2, ou SSE4.2 avec l'archive `-v2`) | **poids CC-BY-4.0 ✔** ; code MIT ; **chaque voix a sa licence** (Expresso NC exclue ; dons CC0 ✔) ; **dépôt à accès contrôlé** (un compte HF pour télécharger) | **✔ portage Rust officiel** (`rust/`, sur `xn-ptts`, Apache-2.0) |
| **Kokoro 82M** | **une seule voix** (`ff_siwis`, le même corpus que la Piper d'aujourd'hui), jugée moyenne (« B- ») **[tiers]** ; très bon en anglais | très rapide sur CPU | 82 M, ONNX ; phonèmes par eSpeak NG (**déjà lié**) | tous | **Apache-2.0 ✔** | ✔ par l'`ort` et l'eSpeak NG déjà livrés |
| **Chatterbox multilingue** (Resemble AI) | oui (23 langues) ; clonage ; de bonne réputation **[tiers]** | ~610 ms avant le premier son, en continu, sur l'export ONNX communautaire **[tiers]** ; GPU souhaité | ~0,5 B ; ONNX (exports communautaires) | tous, GPU de préférence | **MIT ✔** ; un tatouage audio (PerTh) dans le paquet officiel | ~ par des exports ONNX communautaires seulement |
| **Qwen3-TTS** (Alibaba, 0.6B et 1.7B) | oui (10 langues) ; très bonne qualité **[tiers]** | GPU | 0,6 à 1,7 B ; PyTorch | GPU | **Apache-2.0 ✔** | ✘ Python (pas de portage C ou Rust connu **[à vérifier]**) |
| **Kyutai TTS 1.6B** | oui (en, fr), en continu à partir du texte qui arrive | GPU | 1,6 B ; serveur Rust (`moshi-server`) ou Python | GPU (CUDA, Metal) | **CC-BY-4.0 ✔** | ~ un serveur à part, lourd |
| **Magpie TTS multilingue 357M** (NVIDIA) | oui (12 langues) | GPU **[à vérifier]** | 357 M ; NeMo | GPU | NVIDIA Open Model License (commercial permis) **[à vérifier]** | ✘ NeMo (Python) |
| **MeloTTS** (MyShell) | oui, une voix | rapide sur CPU | ~50 M ; PyTorch | tous | **MIT ✔** | ✘ Python ; pas de gain net sur Piper, peu suivi depuis 2024 |
| **Supertonic 2** (Supertone) | oui (en, ko, es, pt, fr) | très rapide sur CPU **[tiers]** | ONNX | tous | OpenRAIL-M (commercial avec des usages interdits) ; code MIT | ~ ONNX, mais **dépôt archivé en septembre 2026** |
| **Orpheus 3B** (Canopy Labs) | anglais ; le multilingue est une préversion de recherche | GPU | 3 B (Llama) + SNAC | GPU | Apache-2.0 affiché, mais dérivé de Llama 3.2 **[à vérifier]** | ~ llama.cpp ; trop lourd |
| **XTTS-v2** (Coqui) | oui | GPU | ~0,5 B | GPU | **✘ CPML, non commercial** ; Coqui a fermé | exclu |
| **F5-TTS** | oui, par clonage | GPU | ~0,3 B | GPU | **✘ CC-BY-NC-4.0** | exclu |
| **NeuTTS Nano French** (Neuphonic) | oui | CPU | petit | tous | **✘ commercial limité** (sous un chiffre d'affaires) **[tiers]** | exclu |
| **Fish Speech / OpenAudio** | oui | GPU | — | GPU | **✘ CC-BY-NC-SA** | exclu |

Ce que le tableau dit :

- **Pocket TTS est le seul à cocher toutes les cases.** Il parle français, tourne sur le CPU de n'importe quel portable, diffuse le son en continu et a un portage Rust officiel, sans Python ni PyTorch. Ses poids sont sous une licence commerciale. Il peut entrer dans `escouade-voice-local` comme Piper aujourd'hui, derrière le trait `Engine`, en ne remplaçant que ce que fait ONNX Runtime. Ses trois réserves :
  1. **Le téléchargement** : son dépôt Hugging Face est « à accès contrôlé, auto-approuvé ». Il faut un compte et un jeton pour en tirer les poids, ce que nos téléchargements sans compte ne font pas. La licence CC-BY-4.0 permet de **les republier** ailleurs (un miroir à nous, à une révision fixée, avec le crédit à Kyutai) : c'est un choix (§ 7).
  2. **Les voix** : chacune a sa licence (VCTK CC-BY ✔, dons de voix CC0 ✔, Expresso **non commercial ✘**). La voix française « estelle » vient d'un enregistrement de leur site (`unmute-prod-website`), dont la licence est **[à vérifier]**. Le catalogue ne doit garder que des voix aux licences sûres.
  3. **La qualité en français est à écouter** avant de choisir. La démo de Kyutai se joue dans le navigateur (§ 8). Le portage Rust repose sur `xn-ptts`, jeune et dont l'API bouge : le fixer à un commit, comme ils le font.
- **Kokoro est le repli simple** : Apache-2.0, très léger, et il passe par l'`ort` et l'eSpeak NG que nous livrons déjà. Mais il n'a qu'une voix française, du même corpus que la voix Piper d'aujourd'hui. Le gain serait surtout pour l'anglais.
- **Les meilleurs en qualité (Chatterbox, Qwen3-TTS, Kyutai TTS 1.6B) veulent un GPU**, et pour deux d'entre eux Python. Seul Chatterbox a des exports ONNX, communautaires. C'est une option de plus pour les machines à GPU, pas un défaut.
- **Piper reste en repli** : pour les langues que Pocket TTS ne parle pas, et pour les CPU sans AVX2 ni SSE4.2.

**La voix par défaut, par système** (recommandé, après écoute) : Pocket TTS partout, avec la voix française retenue et une voix anglaise sous licence sûre. Sous `escouade-server` aussi, puisqu'il tourne sur le CPU. Piper pour les autres langues et en repli.

**Ce qui raccourcirait l'attente, quel que soit le moteur** (§ 1.3) : la lecture attend la fin du tour entier de l'agent. Une piste hors de ce découpage serait que la voix dise un mot d'accueil au début du tour (« je regarde »), ou qu'elle lise le passage dès qu'il est écrit plutôt qu'à la fin du tour. Je ne la mets pas en ticket : elle touche la conversation vocale, pas la voix locale, et demande son propre choix.

## 5. La sécurité et la vie privée

- **Le son** : avec un moteur embarqué, **rien ne quitte la machine**, comme aujourd'hui avec Whisper et Piper. Seuls les modèles sont téléchargés. Wispr Flow enverrait chaque dictée dans son cloud, Privacy Mode éteint par défaut : il est écarté pour cela aussi.
- **Les clés** : aucune. Un moteur local n'en a pas. Le miroir des poids de Pocket TTS évite de demander un jeton Hugging Face à l'utilisateur, et nous n'en mettons aucun dans l'app.
- **Aucun binaire tiers lancé** : ni Hex, ni Handy, ni la CLI `pocket-tts`. Le moteur est une bibliothèque compilée avec l'app, comme whisper.cpp. Nous ne lisons pas non plus le jeton de l'API locale de Hex : ce serait lire le secret d'une autre app.
- **La chaîne d'approvisionnement** :
  - les crates sont fixées à une version, et `xn-ptts` à un commit ;
  - elles passent par la revue des dépendances (`docs/SECURITY-DEPENDENCIES.md`) ;
  - le code natif (ggml, transcribe.cpp) tourne dans le process de l'app, comme whisper.cpp aujourd'hui ; sa surface d'attaque est le fichier du modèle (GGUF, safetensors).
- **Les modèles** suivent la règle d'ESC-664 : une révision fixée du dépôt, la taille et le SHA-256 vérifiés, rien gardé sinon. **Pas de « fichier de modèle à toi »** comme le fait Hex : seuls ceux du catalogue sont lus.
- **Les GGUF viennent de `handy-computer`, un tiers** qui convertit les poids originaux de NVIDIA, Mistral et Cohere. Ils sont vérifiés contre la référence par leur protocole. Mais le fichier que nous téléchargeons vient de lui : c'est un choix de confiance (§ 7), avec l'option de convertir nous-mêmes et de publier sur un miroir.
- **Les licences** : CC-BY-4.0 (Parakeet, Canary, Pocket TTS) demande de créditer l'auteur. Les crédits vont dans « À propos » et les avis de tiers de l'app, comme pour les voix Piper.
- **Les plugins** : rien ne passe par eux. Un moteur local est au cœur, comme whisper.cpp et Piper. Les services en ligne restent des plugins WASM, inchangés.
- **Le téléphone (M9)** : rien ne change, il dicte par son système. **La voiture (CAR)** gagne sans rien de plus : la voix par le cœur (CAR-3) prend le moteur réglé dans Réglages › Voix, et Parakeet comme Pocket TTS tournent sur le CPU d'`escouade-server`.

## 6. Le découpage en tickets

Ces tickets sont estimés en heures d'agent, au rythme de Claude Code, à six agents en parallèle. **Rien n'est créé avant les réponses de l'utilisateur.**

**La reconnaissance (si A est choisi)** :

| Ticket | Ce qu'il fait | Heures d'agent |
| --- | --- | --: |
| **VS-1** · le banc | Mesurer sur nos machines (Windows i9, un portable, le Mac de la CI) Whisper base et turbo, Parakeet v3 et ultra, et Canary, sur nos WAV fr et en : le WER sur un petit jeu à nous, le délai par phrase, CPU et GPU. C'est le premier ticket qui télécharge des modèles. | 1,5 h |
| **VS-2** · le moteur | `transcribe-cpp` à la place de `whisper-rs` dans `escouade-voice-local`, derrière `Transcriber`. Il reprend les optimisations MSVC (`whisper.cmake`), l'annulation, le préchargement et le banc, avec la CI des trois systèmes. | 4 h |
| **VS-3** · le catalogue | Les modèles en GGUF (Parakeet v3 par défaut, ou ultra, Canary et Whisper turbo en repli), à une révision fixée avec leur SHA-256. Les modèles déjà téléchargés sont repris ou remplacés, et l'utilisateur est prévenu. Il fait aussi Réglages › Voix, les crédits et la spec. | 2,5 h |
| **VS-4** · le GPU | Vulkan sous Windows x64 et Linux, avec le repli sur le CPU. Il signe les DLL des backends si elles sont chargées à l'exécution (Azure Artifact Signing) et met le SDK Vulkan en CI. | 3 h |
| **VS-5** · le direct local (option) | La transcription au fil de la parole par un modèle de streaming (Nemotron, ou Voxtral Realtime sur GPU), si VS-1 montre qu'il vaut le coup en français. | 3 h |

**Si C est choisi (rester sur whisper.cpp)** : un seul ticket de 2 h. Le défaut passe à `large-v3-turbo-q5_0` (ou `small` sans GPU), Vulkan est branché par `whisper-rs`, et la spec est mise à jour.

**La voix (si Pocket TTS est choisi)** :

| Ticket | Ce qu'il fait | Heures d'agent |
| --- | --- | --: |
| **VT-1** · le banc et l'écoute | Pocket TTS (la variante normale et celle à 24 couches) contre Piper `siwis-medium` et Kokoro : le délai avant le premier son et le temps réel sur nos machines, et des phrases d'agent avec des mots techniques. Les enregistrements vont dans « À toi » pour que l'utilisateur les écoute. | 1 h |
| **VT-2** · le moteur | Pocket TTS par son portage Rust (`xn-ptts` fixé à un commit) dans `escouade-voice-local`, derrière `Engine`. Le son va par morceaux dans la sortie pour être diffusé en continu, avec le préchargement et l'annulation. | 4 h |
| **VT-3** · les voix et le miroir | Le catalogue des voix aux licences sûres (fr, en), les poids sur notre miroir, à une révision fixée avec leur SHA-256. Il fait Réglages › Voix (« Écouter »), les crédits et la spec, et garde Piper en repli. | 2,5 h |

**Le total** : environ **11 h** pour la reconnaissance (14 h avec le direct) et **7,5 h** pour la voix.

**De bout en bout, à six agents**, environ **5 h**, parce que les tickets s'enchaînent :

- VS-1 et VT-1 d'abord, en parallèle ;
- puis VS-2 et VT-2 ;
- puis VS-3, VS-4 et VT-3.

**Ce qui attend l'utilisateur** :

- les deux choix (§ 7) ;
- l'écoute des enregistrements de VT-1 ;
- un essai réel de la dictée et de la conversation, sur son poste et, s'il en a un, sur un portable sans GPU.

## 7. Les choix laissés à l'utilisateur

Ils sont déposés dans « À toi », sans ticket : **un choix pour la reconnaissance, un pour la voix**. Chacun a sa recommandation et ce qu'il débloque. Aucune décision n'est proposée avant les réponses.

1. **La reconnaissance locale** :
   - **A · transcribe.cpp avec Parakeet par défaut, Whisper gardé comme modèle (recommandé)** ;
   - B · Parakeet par ONNX à côté de whisper.cpp ;
   - C · rester sur whisper.cpp, avec turbo par défaut et Vulkan ;
   - D · ne rien changer.

   Viennent avec ce choix : le direct local (VS-5) oui ou non, parakeet-ultra ou v3 par défaut, et la confiance dans les GGUF de `handy-computer` ou nos propres conversions.
2. **La voix locale** :
   - **A · Pocket TTS, après écoute de sa démo, avec ses poids sur un miroir à nous (recommandé)** ;
   - B · Kokoro ;
   - C · Chatterbox multilingue pour les machines à GPU, Piper ailleurs ;
   - D · garder Piper.

**Réponse à la reconnaissance (a-67, 2026-11-29)** : **A**. transcribe.cpp remplace whisper-rs, Parakeet est par défaut et Whisper reste en repli comme modèle du même moteur. Le direct local, ultra ou v3, et l'origine des GGUF restent à trancher dans VS-1, sur les mesures. **Réponse à la voix (a-68, 2026-11-29)** : **A**. Pocket TTS remplace Piper par son portage Rust, ses poids publiés sur un miroir à nous à une révision fixée, avec le crédit à Kyutai, et Piper reste en repli. Les voix retenues et la variante de 24 couches se choisissent dans VT-1, sur les enregistrements.

**Wispr Flow, Hex et Handy** ne demandent aucun choix : aucun n'est intégré comme app (§ 3), et le moteur de Handy et Hex est le chemin A de la reconnaissance.

## 8. Les sources (lues le 2026-11-28)

**Wispr Flow**

- [Documentation de l'API](https://api-docs.wisprflow.ai/introduction) : [Quickstart](https://api-docs.wisprflow.ai/quickstart) (accès exclusif), [Usage & Billing](https://api-docs.wisprflow.ai/usage_billing) et [WebSocket API](https://api-docs.wisprflow.ai/websocket_api) (la clé dans l'adresse) ;
- [Contrôle des données](https://wisprflow.ai/data-controls), [Privacy Mode](https://docs.wisprflow.ai/articles/6274675613-privacy-mode-data-retention) et [Tarifs](https://wisprflow.ai/pricing) ;
- le SDK non officiel [wisprflow-sdk](https://github.com/ThisisShashwat/wisprflow-sdk) **[tiers]**.

**Hex**

- [anomalyco/hex](https://github.com/anomalyco/hex) : le README, `Cargo.toml`, `docs/cli.md` et la LICENSE ;
- l'ancien dépôt, archivé : [kitlangton/Hex](https://github.com/kitlangton/Hex).

**Handy et ses moteurs**

- [cjpais/Handy](https://github.com/cjpais/Handy) : le README et `src-tauri/Cargo.toml` ;
- [handy-computer/transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) : le README et les fiches `docs/models/` de Parakeet (v3, ultra), Canary 1B v2, Cohere, Voxtral Realtime, Nemotron 3.5, Moonshine Streaming et Whisper (base, small, large-v3-turbo) ;
- [crate transcribe-cpp](https://crates.io/crates/transcribe-cpp) ;
- [cjpais/transcribe-rs](https://github.com/cjpais/transcribe-rs).

**Les modèles de reconnaissance (fiches Hugging Face)**

- [nvidia/parakeet-tdt-0.6b-v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [mistralai/Voxtral-Mini-4B-Realtime-2602](https://huggingface.co/mistralai/Voxtral-Mini-4B-Realtime-2602) et [Systran/faster-whisper-large-v3](https://huggingface.co/Systran/faster-whisper-large-v3) ;
- Kyutai STT : [kyutai/stt-1b-en_fr](https://huggingface.co/kyutai/stt-1b-en_fr), [kyutai.org/stt](https://kyutai.org/stt) et [delayed-streams-modeling](https://github.com/kyutai-labs/delayed-streams-modeling).

**Les modèles de synthèse**

- Pocket TTS : [kyutai-labs/pocket-tts](https://github.com/kyutai-labs/pocket-tts) (le README, `rust/Cargo.toml`), [la démo dans le navigateur](https://kyutai.org/pocket-tts), [kyutai/pocket-tts](https://huggingface.co/kyutai/pocket-tts) (accès contrôlé) et [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices) (les licences par voix) ;
- [gradium-ai/xn-ptts](https://github.com/gradium-ai/xn-ptts) et [kyutai/tts-1.6b-en_fr](https://huggingface.co/kyutai/tts-1.6b-en_fr) ;
- [hexgrad/Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), dont la note de la voix `ff_siwis` vient d'[offlinetts.com](https://offlinetts.com/voice/ff-siwis/) **[tiers]** ;
- [ResembleAI/chatterbox](https://huggingface.co/ResembleAI/chatterbox) et l'[export ONNX v2](https://huggingface.co/hugbos/chatterbox-multilingual-ONNX-v2) **[tiers]** ;
- [Qwen/Qwen3-TTS-12Hz-0.6B-Base](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-Base), [nvidia/magpie_tts_multilingual_357m](https://huggingface.co/nvidia/magpie_tts_multilingual_357m) et [myshell-ai/MeloTTS-French](https://huggingface.co/myshell-ai/MeloTTS-French) ;
- [Supertone/supertonic-2](https://huggingface.co/Supertone/supertonic-2) (dépôt [archivé](https://github.com/supertone-inc/supertonic)) et [canopylabs/orpheus-3b-0.1-ft](https://huggingface.co/canopylabs/orpheus-3b-0.1-ft) ;
- [coqui/XTTS-v2](https://huggingface.co/coqui/XTTS-v2), [SWivid/F5-TTS](https://huggingface.co/SWivid/F5-TTS) et [neuphonic/neutts-nano-french](https://huggingface.co/neuphonic/neutts-nano-french) ;
- des comparatifs de 2026 **[tiers]** : [micdrop.dev, la synthèse en français](https://micdrop.dev/blog/french-text-to-speech-voice-agent) et [localaimaster.com](https://localaimaster.com/blog/best-local-tts-models).

**Dans le dépôt**

- `crates/escouade-voice-local` (`transcribe.rs`, `models.rs`, `vad.rs`, `speech/piper.rs`, `speech/catalog.rs`, `speech/voices.json`) ;
- `src-tauri/src/voice/conversation.rs` et `spoken.rs`, `src/lib/conversation.svelte.ts` ;
- `crates/escouade-model/src/model.rs` (le délai de 1 200 ms) ;
- la mémoire partagée `esc-135-whisper-windows-speed` (les mesures de Whisper sous Windows) ;
- la spec (_Voix › Dictée_) et `docs/MOBILE.md` (M9), `docs/CAR.md`.

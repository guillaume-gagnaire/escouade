---
number: 425
id: "escouade-en-voiture-la-voix-sans-fenetre"
title: "Escouade en voiture, la voix sans fenêtre (CAR-3) : le cœur reprend la conversation vocale du poste pour chaque appel, en Opus du Rust seul ; l'exception à M9 tenue par l'écoute seule"
date: "2026-12-05"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-725"
pages: ["a-distance/en-voiture","a-distance/ce-qui-change-de-machine"]
tickets: ["ESC-725"]
documents: ["docs/CAR.md","docs/MOBILE.md","docs/REMOTE.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/en-voiture","added":5,"removed":3},{"page":"a-distance/ce-qui-change-de-machine","added":1,"removed":0}]
accepted_at: "2026-12-07T08:31:30+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

C9 et C10 (`docs/CAR.md`, tranchés le 2026-11-28) veulent la voix d'Escouade par le cœur, pour un téléphone en voiture, avec une exception écrite à M9 (« l'audio ne part jamais au cœur »). Jusqu'ici la voix était « du poste » : la conversation vocale vivait dans la fenêtre (son orchestration en `conversation.svelte.ts`), absente d'`escouade-server`, et ses clés au trousseau du poste. CAR-3 devait la rendre au cœur, sans fenêtre, sur le poste comme sur un serveur, et dire comment l'exception à M9 est tenue.

## Décision

1. **Le cœur reprend la conversation vocale du poste pour chaque appel** (`voice/conversation.rs` : la fin d'une phrase par le silence, Whisper ou le service réglé, Piper ou la voix réglée, phrase par phrase) au lieu d'en écrire une seconde : sa source est nourrie par le flux du téléphone, sa sortie encodée en Opus en temps réel, et un fil du cœur par appel fait ce que faisait la fenêtre (envoyer la phrase en `origin: car`, attendre le tour, dire `ear_text()` du passage `<spoken>` brut, `asking_text()`, « C'est parti… » après 6 s).
2. **Opus par `opus-pure`** (du Rust seul, BSD-3-Clause, sans dépendance) plutôt que libopus : rien de C à construire, ni sur les trois systèmes du poste ni dans l'image d'`escouade-server`. 48 kHz, mono, 20 ms, 24 kbit/s en descente.
3. **Un appel à la fois par appareil** : un appel neuf du même téléphone raccroche le précédent (`replaced`) plutôt que d'être refusé, pour qu'un téléphone dont l'appel est resté ouvert de l'autre côté puisse toujours rappeler ; `resume` rattache l'appel en cours. La minute de silence ne court que pendant l'écoute : un tour long ne raccroche pas.
4. **L'exception à M9 tenue par l'écoute** : le cœur ne décode un paquet que si l'appel écoute ; le reste est compté et jeté sans être lu ; rien du son ni du texte n'est écrit sur le disque ni dans le journal (l'ouverture, la cible, le moteur, la fin et sa raison seulement). `servers.carMode` et `voice.dictation` refusent l'appel ; `voice.onlineAllowed` le ramène à Whisper et Piper.
5. **La clé d'une voix en ligne sur un serveur** se pose par Réglages › Voix, « La voix en voiture, sur Travail », des commandes **du poste** (`car_voice_get`, `car_voice_set`, `car_voice_key_set`, `car_voice_key_delete`) : gardée dans le fichier de secrets du serveur, jamais redonnée (la vue ne dit que quels services ont une clé), jamais au téléphone. Les choix de ce groupe sont ceux de la voix du serveur, qui n'en avait pas.

## Conséquences

- `docs/MOBILE.md` (M9), `docs/CAR.md` (§ 0 et § 8.7), `docs/REMOTE.md` (« Escouade en voiture, la voix, CAR-3 ») et les pages « Escouade en voiture » et « Ce qui change de machine » le disent.
- CAR-4 et CAR-5 n'ont plus qu'à capter, jouer et tenir la session audio ; le cœur fait le reste.
- À mesurer en voiture : la latence d'un tour sur 4G, Whisper base sur un VPS sans carte graphique (C9) ; à revoir si `replaced` doit devenir un refus (`Busy`, que CAR-2 sait déjà dire).

---
title: "Température du cache"
subject: "conversation"
sources: ["docs/FEATURES.md §3 (conception du 2026-10-28)","docs/AUTOWARM.md (étude ESC-980, livré par ESC-981, piloté par le plugin depuis ESC-982)","design/features/temperature.png","design/features/temperature-echelle.png","design/features/maquettes-temperature.html","tests/fixtures/claude/long-turn.jsonl","tests/fixtures/codex/full-turn.jsonl","tests/fixtures/copilot/full-turn.jsonl"]
tickets: ["ESC-398","ESC-421","ESC-981","ESC-982"]
decisions: [140,150]
compared: null
---

# Température du cache

Sur chaque agent, quel que soit son harness, un chiffre en degrés dit combien de temps son cache tient encore : un message parti au chaud relit le contexte pour ~5 à 10 % du prix, un message parti à froid le relit au plein tarif.

## Le chiffre

- **100 °C** au dernier tour qui a servi le cache (la dernière requête de l'agent qui l'a lu ou écrit), puis il baisse **en ligne droite** sur la durée de vie du cache, jusqu'à **0 °C** à l'expiration. Arrondi à l'entier supérieur : 0 °C seulement une fois expiré. La ligne droite dit la part de vie qui reste ; le fournisseur jette le cache d'un coup à l'échéance, il ne s'use pas.
- **0 °C** aussi quand le cache est cassé : modèle changé, compte changé, consigne système ajoutée par Escouade modifiée, contexte compacté (compaction de Claude Code, ou `/compact` demandé au harness), nouvelle conversation. Il le reste jusqu'au tour suivant qui lit ou écrit le cache.
- **« — °C »** quand le harness ne dit rien de son cache, ou pas combien de temps il vit. Rien n'est inventé.
- **Couleur du texte** : rouge-orangé de 67 à 100 °C, ambre de 34 à 66 °C, bleu en dessous (0 °C compris), gris pour « — °C ». Les trois teintes (`--heat-hot`, `--heat-mid`, `--heat-cool`) passent le contraste AA dans les deux thèmes ; un thème de plugin peut les donner.
- **Accessible** : le chiffre a un libellé en mots (« Cache : 72 °C, expire dans 3 min 40 », « Cache : 0 °C, cassé (modèle changé) : … », « Cache : — °C, Cursor CLI ne dit rien de la durée de vie de son cache »), en français et en anglais.

## Où

- **Carte de l'agent** (barre latérale) : au bout de la ligne de son modèle, à droite ; son libellé en infobulle.
- **En-tête de la conversation** : une figure « Cache » parmi Contexte, Tokens et Coût, qui part avec elles quand la conversation est trop étroite. Au survol ou au focus (Échap la referme), le détail du dernier tour : le temps qui reste et la durée de vie du cache de ce harness, une barre lus / mis en cache / plein tarif, les tokens lus depuis le cache, mis en cache et nouveaux au plein tarif (lus et mis en cache en une ligne quand le harness ne les dit qu'ensemble), ce que le cache a fait économiser sur ce tour (tokens lus × (prix d'entrée − prix d'une lecture), quand le prix est connu), et ce que coûterait le prochain message s'il partait à froid (le contexte au plein tarif, réécrit en cache pour sa durée chez Anthropic) au lieu du coût au chaud.
- **Barre d'état**, seulement si « Économies du cache dans la barre d'état » est allumé (Réglages › Comptes et harness › Avancé ; éteint par défaut, ESC-421) : « Cache aujourd'hui : ≈ 3,10 $ économisés », tous agents confondus, depuis minuit (heure locale) ; « Cache ≈ 3,10 $ » sous 1240 px ; absente tant que le cache n'a rien économisé. Ce réglage ne touche ni la carte ni l'en-tête.

## Durée de vie, harness par harness

- **Claude Code** : l'usage de chaque requête de l'agent lui-même (pas d'un sous-agent) : `cache_read_input_tokens`, `cache_creation_input_tokens` et leur part en 5 min et en 1 h (`cache_creation.ephemeral_5m_input_tokens` / `ephemeral_1h_input_tokens`). 1 h quand la requête a écrit pour une heure (ce que fait Claude Code, vu sur ses enregistrements), 5 min quand elle a écrit pour 5 min ou sans le détail ; une requête qui n'a fait que lire garde la durée d'avant. Le tour additionne ses requêtes.
- **Les autres** disent les tokens de leur tour (lus et écrits en un chiffre, `TurnUsage.cache`) ; la durée est celle que le fournisseur du modèle annonce : 5 min chez Anthropic (une écriture d'une heure se demande, seul Claude Code le dit), 5 min chez OpenAI (« 5 à 10 minutes sans activité », la plus courte). Chez OpenAI, le cache ne s'écrit pas : ce qui est en cache a été lu, et l'économie se calcule. Ailleurs (Gemini, Mistral, `auto`…) : « — °C ».
  - Codex : `cachedInputTokens` (ses écritures valent toujours 0).
  - Copilot CLI, OpenCode, harness ACP qui le disent : lus et écrits ensemble ; pas d'économie affichée sur un modèle d'Anthropic.
  - Gemini CLI, Antigravity CLI, Mistral Vibe : « — °C » (durée non annoncée).
  - Cursor CLI : ne dit rien de son cache : « — °C ».
- Un tour sans token en cache ne chauffe rien. Un plugin ancien qui ne passe pas ces chiffres donne « — °C ».

## Ce qui est gardé

- L'état du cache est enregistré avec l'agent (heure de la dernière requête, durée, chiffres du dernier tour, économie du jour) : le cache vit chez le fournisseur, un redémarrage de l'app ne le refroidit pas.
- **Un seul minuteur** pour tous les chiffres : il bat chaque seconde tant qu'un cache est chaud et s'arrête à l'expiration du dernier ; rien ne tourne quand aucun agent n'est chaud.
- Le thermomètre montre, il n'agit pas : Escouade n'envoie jamais de message pour garder un cache chaud, sauf si on l'a allumé (*Garder le cache chaud*, plus bas).
- La fonctionnalité « Coût » n'a pas encore d'interrupteur : la température s'affiche toujours sur la carte et dans l'en-tête. Seule l'économie du jour dans la barre d'état a son réglage (ESC-421). Elle partira avec « Coût » quand celle-ci se coupera.

## Garder le cache chaud

Pour les agents d'un harness dont le plugin installé, de première main, le déclare (`caps.warm`, un objet lu dans son manifeste) : aujourd'hui Claude Code (plugin 2.3.1 ou plus). Codex ne le déclare pas : une copie de sa conversation ne relit pas le cache de l'agent (essai réel d'ESC-982, docs/AUTOWARM.md §8). Sans déclaration valide, ou avec un plugin plus ancien, aucun réchauffement n'est lancé et rien de ce qui suit n'apparaît. Les durées, seuils et fichiers ci-dessous sont ceux que déclare le plugin de Claude Code ; un autre plugin déclare les siens.

- **Réglages** : dans Réglages › Comptes et harness, dans la carte de chaque harness qui le déclare : « Garder le cache chaud » (éteint par défaut : il dépense du quota sans geste), « Pendant au plus » (4 h, de 1 à 12 h après le dernier tour de l'agent) et « Jusqu'à ce que le quota atteigne » (80 %). Les mêmes sont sur la page du plugin, et valent pour ce harness seul. Chaque projet a son interrupteur dans sa page Plugins (« Comme pour tous les projets », « Activé », « Désactivé »), gardé sur la machine. Le menu d'un agent de ce harness a « Ne pas garder chaud » (puis « Garder chaud comme les réglages le disent ») seulement quand « Garder le cache chaud » est allumé pour ce harness dans son projet.
- **Qui** : un agent au repos (tour fini, jamais lancé, ou en attente d'une réponse), ni archivé, ni dans la vue Claude Code ou le Code Mode, dont le cache est chaud, pas cassé, d'au moins 60 000 tokens et sous 85 % de sa fenêtre (le contexte minimal et la part de compaction que déclare le plugin). Rien quand l'app est fermée ; après un redémarrage, un cache encore chaud reprend son calendrier, un cache expiré n'est pas rattrapé.
- **Quand** : 50 min après la requête qui l'a servi pour un cache d'une heure, 3 min 30 pour un cache de 5 min (les avances que déclare le plugin, par durée de vie ; sans avance pour cette durée, rien) ; le suivant compte depuis le début du réchauffement d'avant. Au plus « Pendant au plus » après le dernier tour de l'agent : 4 réchauffements pour 4 h, puis le cache refroidit. Rien quand le quota de 5 h ou de la semaine du compte atteint le seuil, ni quand le pilote auto attend le quota.
- **Comment** : une copie jetable de la conversation, lancée comme l'agent (même compte, dossier, serveurs MCP, variables, clôture) ; le plugin la construit (pour Claude Code : `--fork-session --no-session-persistence --max-turns 1` et le message « . », tout outil bloqué par un crochet `PreToolUse` donné à l'initialisation). Toute autorisation et toute question sont refusées ; la copie est arrêtée à la fin de son premier tour ; seuls les chemins que déclare le plugin sont effacés (pour Claude Code, ses dossiers `file-history` et `session-env`), jamais hors du dossier du compte, jamais par un lien, jamais ce qui porte l'id de la session de l'agent. La session de l'agent n'est jamais écrite.
- **Échec** : un réchauffement qui relit moins de 90 % de ce qu'il lit et écrit arrête ceux de l'agent jusqu'à son prochain tour ; deux de suite sur un compte arrêtent ceux du compte pour la journée.
- **Ce qui se voit** : un réchauffement réussi remet le chiffre à 100 °C au début du réchauffement, sans compter un tour de l'agent ; son coût s'ajoute à celui de l'agent, pas à « Cache aujourd'hui ». Le détail de l'en-tête dit « Réchauffé à 14 h 05 (2 sur 4) » et ne parle plus du prochain message à froid tant que le cache est chaud ; après un échec : « Plus réchauffé jusqu'au prochain tour ».

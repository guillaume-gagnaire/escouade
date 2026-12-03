# Recouper et vérifier l’audit

Ce que garantit l’intégrité de l’audit d’équipe, les règles qui recoupent le serveur et la machine d’audit en SPL, ES|QL, KQL et Datadog, et comment vérifier un export avec escouade-audit verify.

## Ce que porte chaque événement

Un SIEM garde ce qu’il reçoit, mais ne sait pas vérifier une signature. L’audit d’Escouade se contrôle donc en deux temps : des règles dans le SIEM, qui cherchent ce qui manque ou ce qui ne colle pas, et un outil qui vérifie tout sur un export. Pour cela, chaque événement porte quatre liens :

1. **La signature** (`sig`) : l’appareil qui émet (le serveur, ou la machine d’audit) signe le JSON canonique de l’événement (RFC 8785) avec sa clé Ed25519.
2. **La chaîne** (`emitter`) : chaque événement a son numéro (`seq`, de 1 en 1) et l’empreinte du précédent (`prev`). Un événement retiré ou changé casse la chaîne.
3. **L’ancre** (`anchor`) : un événement né d’une entrée du journal du serveur dit son flux (`stream`), son numéro (`n`), son époque (`epoch`) et l’empreinte de ses octets chiffrés (`ct`). Le serveur et la machine donnent la même ancre pour la même entrée.
4. **Le point de contrôle** (`audit.checkpoint`) : toutes les heures, et quand l’audit s’éteint, la machine écrit son dernier numéro et l’empreinte de son dernier événement dans sa sortie **et** dans le journal de l’équipe, que chaque membre reçoit. Retirer la fin d’un export se voit.

## Le recoupement du serveur et de la machine

Pour une même entrée du journal, le serveur dit « l’appareil 3f0c… a écrit l’entrée 17 du flux `escouade.setting`, de chiffré `aa91…` », et la machine dit « Alice Martin a changé `telemetry.enabled`, entrée 17 de `escouade.setting`, de chiffré `aa91…` ». Le SIEM les joint par l’équipe, le flux et le numéro (`team.id`, `anchor.stream`, `anchor.n`). Trois écarts sont à surveiller :

| Écart | Ce qu’il veut dire |
|---|---|
| `different_ciphertext` : deux empreintes pour une entrée | l’un des deux ment : un serveur qui a servi d’autres octets à la machine, ou un événement changé en route |
| `no_server_entry` : un événement de la machine sans l’entrée du serveur | la machine invente, ou le serveur la cache, ou il n’émettait pas encore |
| `no_machine_event` : une entrée du serveur, d’un flux que suit la machine, sans son événement | la machine ne suit plus, ou n’a pas la clé de ce projet |

Les règles ci-dessous tournent une fois par heure sur la tranche d’une à deux heures avant : la machine a ainsi une heure pour rattraper son retard. Les deux émetteurs datent l’événement par l’heure de l’entrée (`at`), si bien qu’une entrée ne se coupe pas en deux tranches. Elles ne comptent que les événements qui portent une ancre ; les flux que la machine ne suit pas (un projet gardé à quelques membres) ne donnent pas d’alerte.

### Splunk (SPL)

Essayé sur Splunk Enterprise 10.2.11, contre la sortie réelle du serveur et de la machine : rien sur l’export entier, et les trois écarts trouvés sur un export abîmé exprès (une empreinte changée, une entrée du serveur retirée, un événement de la machine retiré). Le `spath` lit notre `source`, que Splunk mêle au sien (voir [Splunk](team/audit#splunk)).

```text
index=escouade sourcetype=escouade:audit anchor.n=* earliest=-2h@h latest=-1h@h
| spath output=origin path=source
| eval side=if(origin=="server", "server", "machine")
| stats dc(anchor.ct) as prints, values(side) as sides, min(_time) as _time by team.id, anchor.stream, anchor.n
| eventstats count(eval(sides=="machine")) as named by team.id, anchor.stream
| eval problem=case(prints>1, "different_ciphertext", mvcount(sides)==1 AND sides=="machine", "no_server_entry", mvcount(sides)==1 AND sides=="server" AND named>0, "no_machine_event")
| where isnotnull(problem)
| table _time, team.id, anchor.stream, anchor.n, problem
```

Enregistre-la en alerte planifiée (toutes les heures, « déclencher si le nombre de résultats est supérieur à 0 »).

### Elastic (ES|QL)

Essayé sur Elasticsearch 9.5.7, avec les mêmes exports et les mêmes résultats. Les champs sont ceux de Filebeat (`escouade.*`, voir [Elastic](team/audit#elastic)). `INLINE STATS` compte, pour chaque flux, les entrées que la machine a nommées.

```esql
FROM logs-escouade.audit-*
| WHERE escouade.anchor.n IS NOT NULL AND @timestamp >= NOW() - 2 hours AND @timestamp < NOW() - 1 hour
| EVAL side = CASE(escouade.source == "server", "server", "machine")
| STATS prints = COUNT_DISTINCT(escouade.anchor.ct),
        by_server = COUNT(*) WHERE side == "server",
        by_machine = COUNT(*) WHERE side == "machine",
        at = MIN(@timestamp)
    BY escouade.team.id, escouade.anchor.stream, escouade.anchor.n
| INLINE STATS named = COUNT(*) WHERE by_machine > 0 BY escouade.team.id, escouade.anchor.stream
| EVAL problem = CASE(
    prints > 1, "different_ciphertext",
    by_server == 0, "no_server_entry",
    by_machine == 0 AND named > 0, "no_machine_event")
| WHERE problem IS NOT NULL
| KEEP at, escouade.team.id, escouade.anchor.stream, escouade.anchor.n, problem
```

Dans Kibana, une règle « Elasticsearch query » de sorte ES|QL, toutes les heures, qui alerte dès qu’une ligne sort.

### Microsoft Sentinel (KQL)

> [!NOTE]
> **À essayer.** Écrite pour la table `EscouadeAudit_CL` de [la page des SIEM](team/audit#l-agent-azure-monitor-sur-le-fichier), avec une colonne `TeamId` en plus (`TeamId = tostring(e.team.id)` dans la transformation). Pas encore essayée sur un espace Log Analytics.

```kusto
let window = EscouadeAudit_CL
    | where TimeGenerated between (ago(2h) .. ago(1h)) and isnotnull(AnchorN);
window
| extend Side = iff(Source == "server", "server", "machine")
| summarize Prints = dcount(AnchorCt), ByServer = countif(Side == "server"), ByMachine = countif(Side == "machine"),
    At = min(TimeGenerated) by TeamId, AnchorStream, AnchorN
| join kind=leftouter (window | where Source != "server" | summarize Named = count() by TeamId, AnchorStream)
    on TeamId, AnchorStream
| extend Problem = case(Prints > 1, "different_ciphertext", ByServer == 0, "no_server_entry",
    ByMachine == 0 and Named > 0, "no_machine_event", "")
| where Problem != ""
| project At, TeamId, AnchorStream, AnchorN, Problem
```

En règle d’analyse planifiée, toutes les heures, sur les deux dernières heures.

### Datadog

> [!NOTE]
> **À essayer.** Pas encore essayé sur un compte Datadog. Les monitors de logs regroupent mais ne joignent pas : ils trouvent une entrée qui n’a qu’un côté, sans dire lequel.

Deux monitors de logs sur `source:escouade @anchor.n:*`, regroupés par `@team.id`, `@anchor.stream` et `@anchor.n`, sur la dernière heure :

- **deux empreintes** : le nombre de valeurs distinctes de `@anchor.ct` au-dessus de 1 ;
- **un seul côté** : le nombre de valeurs distinctes de `@source` au-dessous de 2. Une entrée des faits des postes (`escouade.audit.f`) a `server` d’un côté et `device` de l’autre : elle compte bien deux.

Pour dire quel côté manque, ouvre le groupe dans le Log Explorer, ou écris la requête dans un Log Workspace.

## Vérifier un export

`escouade-audit`, livré avec le serveur d’équipe, vérifie un export sans réseau : chaque ligne, chaque signature contre les clés des émetteurs, chaque chaîne, chaque point de contrôle, et le recoupement. Lance-le chaque nuit, ou avant de montrer l’audit à un auditeur.

1. **Les clés et les points de contrôle** : `escouade-server team audit export <dossier>` sur la machine d’audit, ou « Copier les clés d’émetteur » et « Copier les points de contrôle » dans Réglages › Équipe › Audit. Les clés (`<équipe>-keys.json`) sont signées par la machine ; une liste dont la signature ne tient pas est refusée. Sans elles, seules les chaînes sont vérifiées, et l’outil le dit.
2. **L’export**, en JSON lines, un événement par ligne, le JSON tel que l’émetteur l’a écrit. L’ordre ne compte pas, ni une ligne en double. Depuis Splunk, le `_raw` (par l’API, `output_mode=raw`) :

```sh
curl -sk -u admin https://splunk.acme.fr:8089/services/search/jobs/export \
  -d output_mode=raw -d earliest_time=-7d \
  --data-urlencode 'search=search index=escouade sourcetype=escouade:audit | fields _raw' > export.jsonl
```

Depuis Elasticsearch, le `_source.escouade` de chaque document (Filebeat garde l’objet entier, `target` et `detail` compris) :

```sh
curl -s 'https://elastic.acme.fr:9200/logs-escouade.audit-*/_search?size=10000&_source=escouade' \
  | jq -c '.hits.hits[]._source.escouade' > export.jsonl
```

3. **La vérification** :

```sh
escouade-audit verify --keys ACME-keys.json --checkpoints ACME-checkpoints.jsonl export.jsonl
```

Sur ce poste, les exports tirés de Splunk et d’Elasticsearch ont rendu :

```text
99 events, 2 emitters, whole chains, 0 problems, 41 entries cross-checked between the server and the machine
```

Et sur l’export abîmé exprès, chaque écart avec son fichier et sa ligne :

```text
bad-machine.jsonl:43: 7a858460abf9fe0e7079b42e40d2bc1c #44: the signature does not hold
bad-machine.jsonl:16: 7a858460abf9fe0e7079b42e40d2bc1c: #16 to #16 missing
bad-server.jsonl:43: server-e81744237a0618df: #43 to #43 missing
entry 1 of escouade.setting: two events of different encrypted bytes
entry 11 of team: said by the server, without its event of the machine
97 events, 2 emitters, chains not whole, 6 problems, 39 entries cross-checked between the server and the machine
```

Il répond 0 quand l’export est entier, 1 quand il a trouvé un écart, 2 quand il n’a pas pu lire ce qu’on lui a donné. Un trou que dit un événement `audit.dropped` (le tampon plein) n’en est pas un. Les événements en CEF ne se vérifient pas : la signature ne passe pas en CEF ; vérifie le fichier, ou le JSON de syslog.

## Ce que l’intégrité ne prouve pas

- **Le contenu d’un commit MLS** : la machine l’a déchiffré et vérifié avant de l’émettre. Sans les clés de l’équipe, un vérificateur la croit sur ce point : il vérifie qu’elle a signé, pas que MLS l’aurait accepté.
- **Ce qu’un poste piraté tait** : les faits des postes disent ce que font des postes honnêtes, pas ce qu’un poste modifié cache.
- **Une machine d’audit prise** peut signer de faux événements : le recoupement avec le serveur la trahit pour tout ce qui passe par le serveur, pas pour les faits des postes qu’elle seule ouvre.

`escouade-audit verify` rappelle ces trois limites à la fin de chaque rapport.

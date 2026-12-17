# Brancher l’audit sur un SIEM

Comment envoyer l’audit de ton équipe à Splunk, Elastic, Microsoft Sentinel ou Datadog : les options du serveur et de la machine d’audit, les agents, syslog, CEF, l’OpenTelemetry Collector, et la table OCSF.

## Ce qui sort, et d’où

L’audit de l’équipe est éteint d’office. Allumé, il écrit des événements de sécurité en liste fermée (les membres, les appareils, les accès au serveur, les réglages imposés, le coupe-circuit, le store privé, les prises de tickets, les autorisations données aux agents), jamais un titre, un prompt, un fichier, le texte d’une commande ni un secret. Deux émetteurs écrivent le même modèle, `escouade.audit/v1`, un objet JSON par événement :

- **le serveur d’équipe** (`source` vaut `server`) : ce que voient ses routes, avec des identifiants opaques, sans aucune clé de l’équipe ;
- **la machine d’audit** (`source` vaut `machine`, et `device` pour les faits des postes qu’elle ouvre) : une machine de l’équipe, ou le poste d’un administrateur, qui lit le journal de l’équipe et nomme qui et où (les membres, les appareils, les projets par leur nom court, les tickets par leur clé).

Envoie les deux au même SIEM : c’est ce qui permet de [les recouper](team/audit-checks). Le détail de chaque événement, de ce qui ne sort jamais et de l’intégrité est dans [Recouper et vérifier l’audit](team/audit-checks) ; la fiche de registre et l’information des membres, dans [L’audit et le RGPD](team/audit-gdpr).

Un événement ressemble à ceci (les membres de chaque objet viennent dans l’ordre alphabétique) :

```json
{"actor":{"device":"3f0c…","kind":"desktop","member":"9a1e…","name":"Alice Martin"},"anchor":{"ct":"sha256:aa91…","epoch":4,"n":17,"stream":"escouade.setting"},"at":"2026-12-03T10:42:07.120Z","detail":{"changes":[{"value":{"from":{"flag":true},"key":"telemetry.enabled","to":{"flag":false}}}],"reason":"Pas de télémétrie chez nous","signers":[{"member":"9a1e…","name":"Alice Martin"}],"version":2},"emitter":{"device":"0b5e…","prev":"sha256:5c0e…","seq":48},"event":"settings.changed","id":"01M8XKG976TR32M961SBEYSXYF","schema":"escouade.audit/v1","seen":"2026-12-03T10:42:07.410Z","severity":4,"sig":"ed25519:Jx3…","source":"machine","target":{"keys":["telemetry.enabled"]},"team":{"id":"5d2a…","name":"ACME"}}
```

- `at` est l’heure du fait, `seen` celle où l’émetteur l’a eu : indexe sur `at`.
- `severity` va de 1 (information) à 5 (alerte).
- `id` est unique : un SIEM déduplique par lui ce qu’une coupure aurait fait renvoyer.
- `emitter`, `anchor` et `sig` portent l’intégrité : ne les retire pas en route.

## Allumer l’audit

### Le serveur d’équipe

Les options de `escouade-team-server serve`, chacune avec sa variable d’environnement (pour Docker ou Coolify). Elles se cumulent : un fichier et syslog à la fois, par exemple.

| Option | Variable | Ce qu’elle fait |
|---|---|---|
| `--audit-file <chemin>` | `ESCOUADE_TEAM_AUDIT_FILE` | JSON lines dans un fichier, tourné à 100 Mio et chaque jour (UTC) : `audit.jsonl` devient `audit-<jour>.<n>.jsonl`. |
| `--audit-stdout` | `ESCOUADE_TEAM_AUDIT_STDOUT=1` | JSON lines sur la sortie standard (le journal du serveur passe alors sur la sortie d’erreur) : pour `docker logs` et journald. |
| `--audit-syslog <adresse>` | `ESCOUADE_TEAM_AUDIT_SYSLOG` | syslog RFC 5424, `tls://hôte:port` (RFC 5425) ou `tcp://hôte:port`, en trames à longueur (RFC 6587). Jamais UDP. |
| `--audit-syslog-ca <pem>` | `ESCOUADE_TEAM_AUDIT_SYSLOG_CA` | les autorités que croit le TLS de syslog (celles du système sinon). |
| `--audit-cef` | `ESCOUADE_TEAM_AUDIT_CEF=1` | CEF dans le message syslog, au lieu du JSON. |
| `--audit-ip <mode>` | `ESCOUADE_TEAM_AUDIT_IP` | `full` (d’office), `truncated` (un /24 en IPv4, un /48 en IPv6) ou `off` : ce que le serveur garde des adresses (voir [L’audit et le RGPD](team/audit-gdpr#les-adresses-ip)). |

Le serveur signe ses événements avec sa clé d’audit, tirée à son premier démarrage. « Gérer le serveur » › Déploiement la montre, et `escouade-team-server audit-key` aussi : un émetteur (`server-` et 16 chiffres hexadécimaux) et une clé (`ed25519:…`). Inscris-la au journal de l’équipe (plus bas), pour qu’un vérificateur sache que c’est bien elle.

Tant qu’une sortie ne répond pas, les événements attendent sur le disque (`<données>/audit`, 7 jours ou 1 Gio). Au-delà, les plus vieux tombent et un événement `audit.dropped` dit combien, et de quand à quand.

### La machine d’audit

Sur une machine de l’équipe (un `escouade-server` entré dans l’équipe par `escouade-server team pair`, sous le rôle de service), `team audit` allume l’audit de l’équipe avec les mêmes sorties :

```sh
escouade-server team audit \
  --audit-syslog tls://siem.acme.fr:6514 --audit-syslog-ca /etc/escouade/siem-ca.pem \
  --audit-file /var/log/escouade/audit.jsonl \
  --server-key server-892a20d477f892fb:ed25519:bAZyMwpKV2LQOgDqO5ZB5BSKVTBYorI9N0wfNSkVrqc=
```

- `--server-key` inscrit au journal la clé d’audit du serveur, telle que l’affiche `escouade-team-server audit-key`.
- `team audit status` dit ce que fait l’audit de chaque équipe ; `team audit off` l’éteint, après un dernier point de contrôle.
- `team audit export <dossier>` écrit, pour chaque équipe, `<équipe>-keys.json` (les clés des émetteurs, signées par la machine) et `<équipe>-checkpoints.jsonl` (les points de contrôle lus du journal) : ce que prend [escouade-audit verify](team/audit-checks#verifier-un-export).

Sans machine, le poste d’un administrateur tient ce rôle : Réglages › Équipe › Audit, avec les mêmes sorties (« Fichier JSON lines », « Adresse syslog », « Certificat de l’autorité syslog (PEM) », « En CEF dans syslog (ArcSight, Sentinel) », « Sur la sortie standard »). Il émet tant que l’application est ouverte, et dit à son retour, dans l’ordre du journal, ce qui s’est passé pendant qu’elle était fermée. Allumer écrit « l’audit est allumé » au journal : chaque membre le voit.

### Quelle voie choisir

| Voie | Quand | Ce qu’il faut |
|---|---|---|
| Fichier JSON lines | le SIEM a un agent sur la machine | l’agent du SIEM, qui suit `audit*.jsonl` |
| Sortie standard | le serveur tourne dans Docker | l’agent qui lit les journaux des conteneurs |
| syslog sur TLS | un collecteur syslog existe déjà | un collecteur qui lit les trames RFC 6587 (octet counting), pas les lignes |
| CEF sur syslog | Sentinel, ArcSight, QRadar | le connecteur CEF ; la signature ne passe pas en CEF |
| OpenTelemetry | tu as déjà un Collector | le Collector qui lit le fichier (`file_log`) |

> [!WARNING]
> Nos trames syslog sont à longueur (`<longueur> <message>`, RFC 6587), sans saut de ligne entre deux messages : un récepteur qui découpe par lignes (une entrée TCP brute de Splunk, l’écoute TCP de l’agent Datadog) colle les messages : à l’essai, les 51 trames de la machine sont devenues un seul événement de Splunk, coupé à 10 000 caractères. Passe par un collecteur syslog (SC4S, rsyslog, syslog-ng, l’entrée `tcp` de Filebeat avec `framing: rfc6587`), ou par le fichier.

## Splunk

Essayé sur ce poste avec Splunk Enterprise 10.2.11 (licence d’essai), le Universal Forwarder 10.2.11, Splunk Connect for Syslog 3.50.0 et l’OpenTelemetry Collector 0.166.0 (contrib), contre la sortie du serveur d’équipe et de la machine d’audit.

### Le Universal Forwarder sur le fichier

Sur la machine qui écrit le fichier, `inputs.conf` (dans une app, par exemple `etc/apps/escouade_audit/local/`) :

```ini
[monitor:///var/log/escouade/audit*.jsonl]
index = escouade
sourcetype = escouade:audit
```

Sur l’indexeur, `props.conf`, pour couper une ligne par événement, dater par `at` et lire le JSON à la recherche :

```ini
[escouade:audit]
SHOULD_LINEMERGE = false
LINE_BREAKER = ([\r\n]+)
TIME_PREFIX = "at":"
TIME_FORMAT = %Y-%m-%dT%H:%M:%S.%3QZ
TZ = UTC
MAX_TIMESTAMP_LOOKAHEAD = 30
TRUNCATE = 10000
KV_MODE = json
```

Crée l’index `escouade` avant (Paramètres › Index). Le forwarder renvoie à l’indexeur par `outputs.conf` (`[tcpout:siem]`, `server = splunk.acme.fr:9997`).

> [!WARNING]
> Splunk a déjà un champ `source` (le fichier ou l’entrée d’où vient l’événement), et `KV_MODE = json` y ajoute le nôtre : `source` vaut alors deux valeurs. Dans tes recherches, lis le nôtre par `spath` : `| spath output=origin path=source`. Les [règles de recoupement](team/audit-checks#splunk-spl) le font.

### Splunk Connect for Syslog

SC4S reçoit le syslog du serveur et de la machine et l’envoie au HEC de Splunk. Vise son port **601** (syslog sur TCP en trames RFC 6587) : `--audit-syslog tcp://sc4s.acme.fr:601`, ou son port TLS si tu l’as allumé (`SC4S_SOURCE_TLS_ENABLE=yes`, port 6514 d’office ; non essayé ici). Pour que nos événements aillent dans l’index `escouade`, en JSON seul, ajoute un analyseur, `/opt/sc4s/local/config/app_parsers/app-syslog-escouade.conf` :

```text
block parser app-syslog-escouade() {
    channel {
        rewrite {
            r_set_splunk_dest_default(
                index('escouade')
                sourcetype('escouade:audit')
                vendor('escouade')
                product('audit')
                template('t_msg_only')
            );
        };
    };
};
application app-syslog-escouade[sc4s-syslog] {
    filter {
        program('escouade' type(string) flags(prefix));
    };
    parser { app-syslog-escouade(); };
};
```

`t_msg_only` n’envoie que le message, notre JSON : le `props.conf` du forwarder s’applique tel quel. Le jeton HEC de SC4S doit permettre l’index `escouade` (et `main`, que SC4S essaie à son démarrage).

### L’OpenTelemetry Collector et splunk_hec

Le Collector (distribution contrib) lit le fichier et l’envoie au HEC. Lis le JSON dans le corps (`parse_to: body`) : dans les attributs, l’exportateur les enverrait en champs indexés et la recherche les verrait deux fois.

```yaml
receivers:
  file_log:
    include: [/var/log/escouade/audit*.jsonl]
    operators:
      - type: json_parser
        parse_to: body
        timestamp:
          parse_from: body.at
          layout_type: gotime
          layout: "2006-01-02T15:04:05.999Z07:00"
exporters:
  splunk_hec:
    token: ${env:SPLUNK_HEC_TOKEN}
    endpoint: https://splunk.acme.fr:8088/services/collector
    index: escouade
    sourcetype: escouade:audit
service:
  pipelines:
    logs:
      receivers: [file_log]
      exporters: [splunk_hec]
```

Depuis le Collector 0.166, le récepteur s’appelle `file_log` ; `filelog` marche encore, avec un avertissement.

## Elastic

Essayé sur ce poste avec Elasticsearch et Kibana 9.5.7, Filebeat 9.5.7, Elastic Agent 9.5.7 (autonome) et le Collector 0.166.0, contre la sortie du serveur d’équipe (fichier, syslog et CEF) et de la machine d’audit.

### Le modèle d’index

Les champs `target` et `detail` changent d’un événement à l’autre : range-les en `flattened`, qui n’ajoute pas un champ au mappage par clé rencontrée. Un modèle pour le flux de données `logs-escouade.audit-default` (Kibana › Dev Tools) :

```json
PUT _index_template/logs-escouade.audit
{
  "index_patterns": ["logs-escouade.audit-*"],
  "data_stream": {},
  "priority": 200,
  "composed_of": ["logs@mappings", "logs@settings", "ecs@mappings"],
  "template": {
    "mappings": {
      "properties": {
        "escouade": {
          "properties": {
            "event": { "type": "keyword" },
            "source": { "type": "keyword" },
            "id": { "type": "keyword" },
            "severity": { "type": "byte" },
            "anchor": {
              "properties": {
                "stream": { "type": "keyword" },
                "n": { "type": "long" },
                "epoch": { "type": "long" },
                "ct": { "type": "keyword" }
              }
            },
            "target": { "type": "flattened" },
            "detail": { "type": "flattened" },
            "sig": { "type": "keyword", "index": false }
          }
        }
      }
    }
  }
}
```

### Filebeat ou Elastic Agent sur le fichier

L’entrée `filestream` et l’analyseur `ndjson`, le JSON rangé sous `escouade`, la date prise de `at` :

```yaml
filebeat.inputs:
  - type: filestream
    id: escouade-audit-file
    paths: ["/var/log/escouade/audit*.jsonl"]
    parsers:
      - ndjson:
          target: escouade
          add_error_key: true
    processors:
      - timestamp:
          field: escouade.at
          layouts: ["2006-01-02T15:04:05.999Z"]
          test: ["2026-11-21T10:42:07.120Z"]
output.elasticsearch:
  hosts: ["https://elastic.acme.fr:9200"]
  index: "logs-escouade.audit-default"
setup.template.enabled: false
setup.ilm.enabled: false
```

Elastic Agent prend la même entrée : essayée en autonome (`type: filestream` et les mêmes `parsers` et `processors` sous `streams`, `data_stream.dataset: escouade.audit`), et dans Fleet l’intégration « Custom Logs (Filestream) », ces deux processeurs dans ses réglages avancés. Les règles de recoupement lisent les champs `escouade.*` ; par le Collector et son exportateur `elasticsearch`, ils sont sous `body.structured.*`.

### L’entrée syslog

Filebeat (ou l’intégration « Custom TCP Logs » d’Elastic Agent) écoute en TCP, lit nos trames à longueur, puis l’en-tête syslog, puis le JSON du message :

```yaml
  - type: tcp
    id: escouade-audit-syslog
    host: "0.0.0.0:5514"
    framing: rfc6587
    processors:
      - syslog:
          field: message
          format: rfc5424
      - decode_json_fields:
          fields: [message]
          target: escouade
      - timestamp:
          field: escouade.at
          layouts: ["2006-01-02T15:04:05.999Z"]
          test: ["2026-11-21T10:42:07.120Z"]
```

L’en-tête arrive sous `log.syslog` : l’application `escouade`, l’événement en `msgid`, la facilité 13 (« log audit ») et nos données structurées sous `log.syslog.structured_data.escouade@32473`. Pour le TLS, ajoute `ssl.certificate` et `ssl.key` à l’entrée. En CEF (`--audit-cef`), remplace `decode_json_fields` par `decode_cef` : l’essai rend `cef.device.vendor` = `Escouade`, `cef.device.product` = `escouade-team`, l’événement en `cef.name`, et nos champs dans `cs1` à `cs6` (l’équipe, l’appareil, la cible, le détail, la chaîne, l’ancre).

## Microsoft Sentinel

> [!NOTE]
> **À essayer.** Cette voie n’a pas été essayée : elle demande un abonnement Azure et un espace Log Analytics. Les noms ci-dessous viennent de la documentation de Microsoft ; vérifie-les à ton premier branchement.

### L’agent Azure Monitor sur le fichier

1. Crée une table personnalisée, `EscouadeAudit_CL`, avec au moins `TimeGenerated` (datetime) et `RawData` (string), puis les colonnes que tu veux (`Event`, `Source`, `AnchorStream`, `AnchorN`, `AnchorCt`…).
2. Crée une règle de collecte de données (DCR) de sorte « Custom JSON Logs » qui suit `/var/log/escouade/audit*.jsonl` sur la machine où tourne l’agent Azure Monitor, vers cette table.
3. Sa transformation date l’événement par `at` et range les colonnes :

```kusto
source
| extend e = parse_json(RawData)
| extend TimeGenerated = todatetime(e.at), Event = tostring(e.event), Source = tostring(e.source),
    AnchorStream = tostring(e.anchor.stream), AnchorN = tolong(e.anchor.n), AnchorCt = tostring(e.anchor.ct)
```

### syslog et CEF par l’agent Azure Monitor

Le chemin des connecteurs « Syslog via AMA » et « Common Event Format (CEF) via AMA » : un collecteur Linux (rsyslog) reçoit `--audit-syslog`, et l’agent Azure Monitor envoie à la table `Syslog`, ou, avec `--audit-cef`, à `CommonSecurityLog`. Nos événements sont de la facilité 13 (« log audit ») : vérifie que la règle de collecte la prend, ou fais-la réécrire par rsyslog. En CEF, `DeviceVendor` vaut `Escouade` et `DeviceProduct` `escouade-team`.

## Datadog

> [!NOTE]
> **À essayer.** Cette voie n’a pas été essayée : elle demande un compte Datadog. Vérifie les noms et le comportement des attributs à ton premier branchement.

### L’Agent sur le fichier

Dans `conf.d/escouade.d/conf.yaml` de l’Agent (avec `logs_enabled: true` dans `datadog.yaml`) :

```yaml
logs:
  - type: file
    path: /var/log/escouade/audit*.jsonl
    service: escouade-audit
    source: escouade
```

Dans le pipeline de logs de `source:escouade`, ajoute un « Date Remapper » sur `at`. Datadog lit d’office l’attribut `severity` comme le statut d’un log, à la manière de syslog (où 1 est une alerte et 5 une simple notice) : ajoute un « Status Remapper » ou une catégorie qui traduit nos sévérités (5 alerte, 4 erreur, 3 avertissement, 2 et 1 information).

### L’écoute TCP et OTLP

- L’écoute TCP de l’Agent (`type: tcp`, `port: 10518`) lit une ligne par log : nos trames syslog n’ont pas de saut de ligne. Mets un rsyslog ou un syslog-ng entre deux, ou lis le fichier.
- OTLP : allume l’ingestion OTLP de l’Agent (`otlp_config.receiver.protocols.grpc.endpoint`, `otlp_config.logs.enabled: true`), et envoie-lui le Collector (`file_log`, puis l’exportateur `otlp`).

## L’OpenTelemetry Collector

Pour un SIEM qui prend OTLP ou dont le Collector a un exportateur, le Collector lit le fichier avec `file_log` et `json_parser` comme pour [Splunk](#l-opentelemetry-collector-et-splunk-hec). Essayé avec `splunk_hec` et `elasticsearch` (Collector 0.166.0, contrib). Escouade n’émet pas OTLP lui-même : le fichier suffit au Collector.

## La table OCSF

Pour un SIEM qui normalise en OCSF (Open Cybersecurity Schema Framework), voici où vont nos événements. Escouade n’émet pas OCSF : la table sert à écrire la transformation dans ton SIEM.

| Nos événements | Classe OCSF | Activité |
|---|---|---|
| `member.added`, `member.removed` | Account Change (3001) | Create, Delete |
| `role.changed` | Account Change (3001) | Other (le rôle dans `unmapped`) |
| `session.opened`, `session.refused` | Authentication (3002) | Logon, `status_id` Success ou Failure |
| `recovery.used`, `invitation.reused` | Authentication (3002) | Logon ; Failure pour un jeton servi deux fois |
| `device.added`, `device.enrolled`, `device.revoked` | Entity Management (3004) | Create, Delete |
| `invitation.created`, `invitation.used`, `escrow.set`, `escrow.removed`, `epoch.opened` | Entity Management (3004) | Create, Update, Delete |
| `settings.changed`, `settings.signers.changed`, `project.access.changed` | Entity Management (3004) | Update |
| `killswitch.raised`, `killswitch.lifted` | Entity Management (3004) | Update |
| `store.namespace.declared`, `store.plugin.published`, `store.plugin.revoked` | Entity Management (3004) | Create, Delete |
| `stream.written`, `claim.*`, `handoff.*` | API Activity (6003) | Create, Update |
| `rate.limited`, `client.too_old`, `server.too_old`, `request.too_large` | API Activity (6003) | Other, `status_id` Failure |
| les faits des postes (`lock.refused`, `permission.answered`, `command.*`, `plugin.*`, `ticket.*`, `agent.mode.changed`, `directive.*`, `killswitch.applied`, `policy.applied`, `settings.sensitive.answered`) | API Activity (6003) | Other |
| `team.created`, `team.fork`, `team.rollback`, `memory.*`, `budget.crossed`, `audit.dropped`, `audit.checkpoint` | aucune | à garder tels quels |

Les champs communs :

| Le nôtre | OCSF |
|---|---|
| `at` | `time` (en millisecondes) |
| `severity` (1 à 5) | `severity_id` (les mêmes : Informational, Low, Medium, High, Critical) |
| `id` | `metadata.uid` |
| `event` | `metadata.event_code` |
| `actor.member`, `actor.name` | `actor.user.uid`, `actor.user.name` |
| `actor.device` | `device.uid` |
| `actor.ip` | `src_endpoint.ip` |
| `team.id`, `team.name` | `metadata.tenant_uid`, `unmapped` |
| `target`, `detail`, `emitter`, `anchor`, `sig` | `unmapped` (garde-les : ils servent au recoupement et à la vérification) |

Le produit : `metadata.product.name` = `Escouade`, `metadata.product.vendor_name` = `Escouade`.

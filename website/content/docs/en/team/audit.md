# Connect the audit to a SIEM

How to send your team’s audit to Splunk, Elastic, Microsoft Sentinel or Datadog: the options of the server and of the audit machine, the agents, syslog, CEF, the OpenTelemetry Collector, and the OCSF table.

## What goes out, and from where

The team’s audit is off by default. Once on, it writes security events from a closed list (members, devices, access to the server, enforced settings, the circuit breaker, the private store, ticket claims, the permissions given to agents), never a title, a prompt, a file, the text of a command or a secret. Two emitters write the same model, `escouade.audit/v1`, one JSON object per event:

- **the team server** (`source` is `server`): what its routes see, with opaque IDs, without any of the team’s keys;
- **the audit machine** (`source` is `machine`, and `device` for the stations’ facts it opens): a machine of the team, or an administrator’s computer, that reads the team’s journal and names who and where (members, devices, projects by their short name, tickets by their key).

Send both to the same SIEM: that is what lets you [cross-check them](team/audit-checks). Each event, what never goes out and the integrity are detailed in [Cross-check and verify the audit](team/audit-checks); the record of processing and how to inform members, in [The audit and the GDPR](team/audit-gdpr).

An event looks like this (the members of each object come in alphabetical order):

```json
{"actor":{"device":"3f0c…","kind":"desktop","member":"9a1e…","name":"Alice Martin"},"anchor":{"ct":"sha256:aa91…","epoch":4,"n":17,"stream":"escouade.setting"},"at":"2026-12-03T10:42:07.120Z","detail":{"changes":[{"value":{"from":{"flag":true},"key":"telemetry.enabled","to":{"flag":false}}}],"reason":"Pas de télémétrie chez nous","signers":[{"member":"9a1e…","name":"Alice Martin"}],"version":2},"emitter":{"device":"0b5e…","prev":"sha256:5c0e…","seq":48},"event":"settings.changed","id":"01M8XKG976TR32M961SBEYSXYF","schema":"escouade.audit/v1","seen":"2026-12-03T10:42:07.410Z","severity":4,"sig":"ed25519:Jx3…","source":"machine","target":{"keys":["telemetry.enabled"]},"team":{"id":"5d2a…","name":"ACME"}}
```

- `at` is the time of the fact, `seen` when the emitter got it: index on `at`.
- `severity` goes from 1 (information) to 5 (alert).
- `id` is unique: a SIEM deduplicates by it what an outage made the emitter send again.
- `emitter`, `anchor` and `sig` carry the integrity: don’t drop them on the way.

## Turn the audit on

### The team server

The options of `escouade-team-server serve`, each with its environment variable (for Docker or Coolify). They add up: a file and syslog at once, for example.

| Option | Variable | What it does |
|---|---|---|
| `--audit-file <path>` | `ESCOUADE_TEAM_AUDIT_FILE` | JSON lines in a file, rotated at 100 MiB and every day (UTC): `audit.jsonl` becomes `audit-<day>.<n>.jsonl`. |
| `--audit-stdout` | `ESCOUADE_TEAM_AUDIT_STDOUT=1` | JSON lines on the standard output (the server’s log then goes to the standard error): for `docker logs` and journald. |
| `--audit-syslog <address>` | `ESCOUADE_TEAM_AUDIT_SYSLOG` | syslog RFC 5424, `tls://host:port` (RFC 5425) or `tcp://host:port`, in octet-counted frames (RFC 6587). Never UDP. |
| `--audit-syslog-ca <pem>` | `ESCOUADE_TEAM_AUDIT_SYSLOG_CA` | the authorities syslog’s TLS trusts (the system’s otherwise). |
| `--audit-cef` | `ESCOUADE_TEAM_AUDIT_CEF=1` | CEF in the syslog message, instead of the JSON. |
| `--audit-ip <mode>` | `ESCOUADE_TEAM_AUDIT_IP` | `full` (by default), `truncated` (a /24 in IPv4, a /48 in IPv6) or `off`: what the server keeps of addresses (see [The audit and the GDPR](team/audit-gdpr#ip-addresses)). |

The server signs its events with its audit key, drawn at its first start. “Manage the server” › Deployment shows it, and so does `escouade-team-server audit-key`: an emitter (`server-` and 16 hexadecimal digits) and a key (`ed25519:…`). Write it in the team’s journal (below), so a verifier knows it is really that key.

While an output does not answer, the events wait on the disk (`<data>/audit`, 7 days or 1 GiB). Beyond that, the oldest are dropped and an `audit.dropped` event says how many, and from when to when.

### The audit machine

On a machine of the team (an `escouade-server` that joined the team with `escouade-server team pair`, under the service role), `team audit` turns the team’s audit on with the same outputs:

```sh
escouade-server team audit \
  --audit-syslog tls://siem.acme.com:6514 --audit-syslog-ca /etc/escouade/siem-ca.pem \
  --audit-file /var/log/escouade/audit.jsonl \
  --server-key server-892a20d477f892fb:ed25519:bAZyMwpKV2LQOgDqO5ZB5BSKVTBYorI9N0wfNSkVrqc=
```

- `--server-key` writes the server’s audit key in the journal, as `escouade-team-server audit-key` shows it.
- `team audit status` tells what each team’s audit does; `team audit off` turns it off, after a last checkpoint.
- `team audit export <folder>` writes, for each team, `<team>-keys.json` (the emitters’ keys, signed by the machine) and `<team>-checkpoints.jsonl` (the checkpoints read from the journal): what [escouade-audit verify](team/audit-checks#verify-an-export) takes.

Without a machine, an administrator’s computer holds this role: Settings › Team › Audit, with the same outputs (“JSON lines file”, “Syslog address”, “Syslog authority certificate (PEM)”, “As CEF in syslog (ArcSight, Sentinel)”, “On the standard output”). It emits while the app is open, and on its return tells, in the journal’s order, what happened while it was closed. Turning it on writes “the audit is on” in the journal: every member sees it.

### Which way to choose

| Way | When | What you need |
|---|---|---|
| JSON lines file | the SIEM has an agent on the machine | the SIEM’s agent, following `audit*.jsonl` |
| Standard output | the server runs in Docker | the agent that reads the containers’ logs |
| syslog over TLS | a syslog collector already exists | a collector that reads RFC 6587 frames (octet counting), not lines |
| CEF over syslog | Sentinel, ArcSight, QRadar | the CEF connector; the signature does not survive CEF |
| OpenTelemetry | you already run a Collector | the Collector reading the file (`file_log`) |

> [!WARNING]
> Our syslog frames are octet-counted (`<length> <message>`, RFC 6587), with no newline between two messages: a receiver that splits by lines (a raw TCP input of Splunk, the TCP listener of the Datadog Agent) glues the messages together: in the trial, the machine’s 51 frames became one single Splunk event, cut at 10,000 characters. Go through a syslog collector (SC4S, rsyslog, syslog-ng, the `tcp` input of Filebeat with `framing: rfc6587`), or through the file.

## Splunk

Tried on this computer with Splunk Enterprise 10.2.11 (trial license), the Universal Forwarder 10.2.11, Splunk Connect for Syslog 3.50.0 and the OpenTelemetry Collector 0.166.0 (contrib), against the output of the team server and of the audit machine.

### The Universal Forwarder on the file

On the machine that writes the file, `inputs.conf` (in an app, for example `etc/apps/escouade_audit/local/`):

```ini
[monitor:///var/log/escouade/audit*.jsonl]
index = escouade
sourcetype = escouade:audit
```

On the indexer, `props.conf`, to break one line per event, date it by `at` and read the JSON at search time:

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

Create the `escouade` index first (Settings › Indexes). The forwarder sends to the indexer through `outputs.conf` (`[tcpout:siem]`, `server = splunk.acme.com:9997`).

> [!WARNING]
> Splunk already has a `source` field (the file or input the event comes from), and `KV_MODE = json` adds ours to it: `source` then holds two values. In your searches, read ours with `spath`: `| spath output=origin path=source`. The [cross-check rules](team/audit-checks#splunk-spl) do.

### Splunk Connect for Syslog

SC4S receives the syslog of the server and of the machine and sends it to Splunk’s HEC. Aim at its port **601** (syslog over TCP in RFC 6587 frames): `--audit-syslog tcp://sc4s.acme.com:601`, or its TLS port if you turned it on (`SC4S_SOURCE_TLS_ENABLE=yes`, port 6514 by default; not tried here). For our events to go to the `escouade` index, as JSON alone, add a parser, `/opt/sc4s/local/config/app_parsers/app-syslog-escouade.conf`:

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

`t_msg_only` sends the message alone, our JSON: the forwarder’s `props.conf` applies as is. The HEC token of SC4S must allow the `escouade` index (and `main`, which SC4S tries when it starts).

### The OpenTelemetry Collector and splunk_hec

The Collector (contrib distribution) reads the file and sends it to the HEC. Parse the JSON into the body (`parse_to: body`): in the attributes, the exporter would send them as indexed fields and the search would see them twice.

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
    endpoint: https://splunk.acme.com:8088/services/collector
    index: escouade
    sourcetype: escouade:audit
service:
  pipelines:
    logs:
      receivers: [file_log]
      exporters: [splunk_hec]
```

Since Collector 0.166, the receiver is called `file_log`; `filelog` still works, with a warning.

## Elastic

Tried on this computer with Elasticsearch and Kibana 9.5.7, Filebeat 9.5.7, Elastic Agent 9.5.7 (standalone) and the Collector 0.166.0, against the output of the team server (file, syslog and CEF) and of the audit machine.

### The index template

The `target` and `detail` fields change from one event to the next: store them as `flattened`, which does not add a field to the mapping for each key it meets. A template for the `logs-escouade.audit-default` data stream (Kibana › Dev Tools):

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

### Filebeat or Elastic Agent on the file

The `filestream` input and the `ndjson` parser, the JSON stored under `escouade`, the date taken from `at`:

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
  hosts: ["https://elastic.acme.com:9200"]
  index: "logs-escouade.audit-default"
setup.template.enabled: false
setup.ilm.enabled: false
```

Elastic Agent takes the same input: tried standalone (`type: filestream` and the same `parsers` and `processors` under `streams`, `data_stream.dataset: escouade.audit`), and in Fleet the “Custom Logs (Filestream)” integration, these two processors in its advanced settings. The cross-check rules read the `escouade.*` fields; through the Collector and its `elasticsearch` exporter, they are under `body.structured.*`.

### The syslog input

Filebeat (or the “Custom TCP Logs” integration of Elastic Agent) listens on TCP, reads our octet-counted frames, then the syslog header, then the JSON of the message:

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

The header lands under `log.syslog`: the app `escouade`, the event as `msgid`, facility 13 (“log audit”) and our structured data under `log.syslog.structured_data.escouade@32473`. For TLS, add `ssl.certificate` and `ssl.key` to the input. As CEF (`--audit-cef`), replace `decode_json_fields` with `decode_cef`: the trial gives `cef.device.vendor` = `Escouade`, `cef.device.product` = `escouade-team`, the event as `cef.name`, and our fields in `cs1` to `cs6` (the team, the device, the target, the detail, the chain, the anchor).

## Microsoft Sentinel

> [!NOTE]
> **To try.** This way has not been tried: it needs an Azure subscription and a Log Analytics workspace. The names below come from Microsoft’s documentation; check them when you first connect it.

### The Azure Monitor Agent on the file

1. Create a custom table, `EscouadeAudit_CL`, with at least `TimeGenerated` (datetime) and `RawData` (string), then the columns you want (`Event`, `Source`, `AnchorStream`, `AnchorN`, `AnchorCt`…).
2. Create a data collection rule (DCR) of the “Custom JSON Logs” kind that follows `/var/log/escouade/audit*.jsonl` on the machine where the Azure Monitor Agent runs, to that table.
3. Its transformation dates the event by `at` and fills the columns:

```kusto
source
| extend e = parse_json(RawData)
| extend TimeGenerated = todatetime(e.at), Event = tostring(e.event), Source = tostring(e.source),
    AnchorStream = tostring(e.anchor.stream), AnchorN = tolong(e.anchor.n), AnchorCt = tostring(e.anchor.ct)
```

### syslog and CEF through the Azure Monitor Agent

The path of the “Syslog via AMA” and “Common Event Format (CEF) via AMA” connectors: a Linux collector (rsyslog) receives `--audit-syslog`, and the Azure Monitor Agent sends to the `Syslog` table, or, with `--audit-cef`, to `CommonSecurityLog`. Our events are of facility 13 (“log audit”): check that the collection rule takes it, or have rsyslog rewrite it. As CEF, `DeviceVendor` is `Escouade` and `DeviceProduct` is `escouade-team`.

## Datadog

> [!NOTE]
> **To try.** This way has not been tried: it needs a Datadog account. Check the names and how the attributes behave when you first connect it.

### The Agent on the file

In the Agent’s `conf.d/escouade.d/conf.yaml` (with `logs_enabled: true` in `datadog.yaml`):

```yaml
logs:
  - type: file
    path: /var/log/escouade/audit*.jsonl
    service: escouade-audit
    source: escouade
```

In the log pipeline of `source:escouade`, add a “Date Remapper” on `at`. Datadog reads the `severity` attribute as the status of a log by default, the syslog way (where 1 is an alert and 5 a mere notice): add a “Status Remapper” or a category that translates our severities (5 alert, 4 error, 3 warning, 2 and 1 info).

### The TCP listener and OTLP

- The TCP listener of the Agent (`type: tcp`, `port: 10518`) reads one line per log: our syslog frames have no newline. Put an rsyslog or a syslog-ng in between, or read the file.
- OTLP: turn on the OTLP ingestion of the Agent (`otlp_config.receiver.protocols.grpc.endpoint`, `otlp_config.logs.enabled: true`), and send the Collector to it (`file_log`, then the `otlp` exporter).

## The OpenTelemetry Collector

For a SIEM that takes OTLP or that a Collector exporter reaches, the Collector reads the file with `file_log` and `json_parser` as for [Splunk](#the-opentelemetry-collector-and-splunk-hec). Tried with `splunk_hec` and `elasticsearch` (Collector 0.166.0, contrib). Escouade does not emit OTLP itself: the file is enough for the Collector.

## The OCSF table

For a SIEM that normalizes to OCSF (Open Cybersecurity Schema Framework), here is where our events go. Escouade does not emit OCSF: the table is there to write the transformation in your SIEM.

| Our events | OCSF class | Activity |
|---|---|---|
| `member.added`, `member.removed` | Account Change (3001) | Create, Delete |
| `role.changed` | Account Change (3001) | Other (the role in `unmapped`) |
| `session.opened`, `session.refused` | Authentication (3002) | Logon, `status_id` Success or Failure |
| `recovery.used`, `invitation.reused` | Authentication (3002) | Logon; Failure for a token served twice |
| `device.added`, `device.enrolled`, `device.revoked` | Entity Management (3004) | Create, Delete |
| `invitation.created`, `invitation.used`, `escrow.set`, `escrow.removed`, `epoch.opened` | Entity Management (3004) | Create, Update, Delete |
| `settings.changed`, `settings.signers.changed`, `project.access.changed` | Entity Management (3004) | Update |
| `killswitch.raised`, `killswitch.lifted` | Entity Management (3004) | Update |
| `store.namespace.declared`, `store.plugin.published`, `store.plugin.revoked` | Entity Management (3004) | Create, Delete |
| `stream.written`, `claim.*`, `handoff.*` | API Activity (6003) | Create, Update |
| `rate.limited`, `client.too_old`, `server.too_old`, `request.too_large` | API Activity (6003) | Other, `status_id` Failure |
| the stations’ facts (`lock.refused`, `permission.answered`, `command.*`, `plugin.*`, `ticket.*`, `agent.mode.changed`, `directive.*`, `killswitch.applied`, `policy.applied`, `settings.sensitive.answered`) | API Activity (6003) | Other |
| `team.created`, `team.fork`, `team.rollback`, `memory.*`, `budget.crossed`, `audit.dropped`, `audit.checkpoint` | none | keep them as they are |

The common fields:

| Ours | OCSF |
|---|---|
| `at` | `time` (in milliseconds) |
| `severity` (1 to 5) | `severity_id` (the same: Informational, Low, Medium, High, Critical) |
| `id` | `metadata.uid` |
| `event` | `metadata.event_code` |
| `actor.member`, `actor.name` | `actor.user.uid`, `actor.user.name` |
| `actor.device` | `device.uid` |
| `actor.ip` | `src_endpoint.ip` |
| `team.id`, `team.name` | `metadata.tenant_uid`, `unmapped` |
| `target`, `detail`, `emitter`, `anchor`, `sig` | `unmapped` (keep them: they serve the cross-check and the verification) |

The product: `metadata.product.name` = `Escouade`, `metadata.product.vendor_name` = `Escouade`.

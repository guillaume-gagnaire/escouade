# Cross-check and verify the audit

What the integrity of the team’s audit guarantees, the rules that cross-check the server and the audit machine in SPL, ES|QL, KQL and Datadog, and how to verify an export with escouade-audit verify.

## What each event carries

A SIEM keeps what it receives, but cannot check a signature. Escouade’s audit is therefore checked in two steps: rules in the SIEM, which look for what is missing or does not match, and a tool that checks everything on an export. For that, each event carries four links:

1. **The signature** (`sig`): the device that emits (the server, or the audit machine) signs the canonical JSON of the event (RFC 8785) with its Ed25519 key.
2. **The chain** (`emitter`): each event has its number (`seq`, one by one) and the fingerprint of the one before (`prev`). An event removed or changed breaks the chain.
3. **The anchor** (`anchor`): an event born of an entry of the server’s journal tells its stream (`stream`), its number (`n`), its epoch (`epoch`) and the fingerprint of its encrypted bytes (`ct`). The server and the machine give the same anchor for the same entry.
4. **The checkpoint** (`audit.checkpoint`): every hour, and when the audit is turned off, the machine writes its last number and the fingerprint of its last event in its output **and** in the team’s journal, which every member receives. Removing the end of an export shows.

## The cross-check of the server and the machine

For one entry of the journal, the server says “device 3f0c… wrote entry 17 of the `escouade.setting` stream, of ciphertext `aa91…`”, and the machine says “Alice Martin changed `telemetry.enabled`, entry 17 of `escouade.setting`, of ciphertext `aa91…`”. The SIEM joins them by the team, the stream and the number (`team.id`, `anchor.stream`, `anchor.n`). Three mismatches are worth watching:

| Mismatch | What it means |
|---|---|
| `different_ciphertext`: two fingerprints for one entry | one of the two lies: a server that served other bytes to the machine, or an event changed on the way |
| `no_server_entry`: an event of the machine without the server’s entry | the machine invents, or the server hides it, or it was not emitting yet |
| `no_machine_event`: an entry of the server, of a stream the machine follows, without its event | the machine no longer follows, or does not have the key of that project |

The rules below run once an hour over the slice from two hours to one hour ago: the machine thus has an hour to catch up. Both emitters date the event by the time of the entry (`at`), so an entry is not cut across two slices. They count only the events that carry an anchor; the streams the machine does not follow (a project kept to a few members) raise no alert.

### Splunk (SPL)

Tried on Splunk Enterprise 10.2.11, against the real output of the server and of the machine: nothing on the whole export, and the three mismatches found on an export damaged on purpose (a fingerprint changed, an entry of the server removed, an event of the machine removed). The `spath` reads our `source`, which Splunk mixes with its own (see [Splunk](team/audit#splunk)).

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

Save it as a scheduled alert (every hour, “trigger if the number of results is greater than 0”).

### Elastic (ES|QL)

Tried on Elasticsearch 9.5.7, with the same exports and the same results. The fields are Filebeat’s (`escouade.*`, see [Elastic](team/audit#elastic)). `INLINE STATS` counts, for each stream, the entries the machine named.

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

In Kibana, an “Elasticsearch query” rule of the ES|QL kind, every hour, that alerts as soon as a row comes out.

### Microsoft Sentinel (KQL)

> [!NOTE]
> **To try.** Written for the `EscouadeAudit_CL` table of [the SIEM page](team/audit#the-azure-monitor-agent-on-the-file), with one more `TeamId` column (`TeamId = tostring(e.team.id)` in the transformation). Not yet tried on a Log Analytics workspace.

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

As a scheduled analytics rule, every hour, over the last two hours.

### Datadog

> [!NOTE]
> **To try.** Not yet tried on a Datadog account. Log monitors group but do not join: they find an entry that has one side only, without telling which.

Two log monitors on `source:escouade @anchor.n:*`, grouped by `@team.id`, `@anchor.stream` and `@anchor.n`, over the last hour:

- **two fingerprints**: the count of distinct values of `@anchor.ct` above 1;
- **one side only**: the count of distinct values of `@source` below 2. An entry of the stations’ facts (`escouade.audit.f`) has `server` on one side and `device` on the other: it does count two.

To tell which side is missing, open the group in the Log Explorer, or write the query in a Log Workspace.

## Verify an export

`escouade-audit`, shipped with the team server, checks an export without the network: each line, each signature against the emitters’ keys, each chain, each checkpoint, and the cross-check. Run it every night, or before you show the audit to an auditor.

1. **The keys and the checkpoints**: `escouade-server team audit export <folder>` on the audit machine, or “Copy the emitters’ keys” and “Copy the checkpoints” in Settings › Team › Audit. The keys (`<team>-keys.json`) are signed by the machine; a list whose signature does not hold is refused. Without them, only the chains are checked, and the tool says so.
2. **The export**, in JSON lines, one event per line, the JSON as the emitter wrote it. The order does not matter, nor a duplicated line. From Splunk, the `_raw` (through the API, `output_mode=raw`):

```sh
curl -sk -u admin https://splunk.acme.com:8089/services/search/jobs/export \
  -d output_mode=raw -d earliest_time=-7d \
  --data-urlencode 'search=search index=escouade sourcetype=escouade:audit | fields _raw' > export.jsonl
```

From Elasticsearch, the `_source.escouade` of each document (Filebeat keeps the whole object, `target` and `detail` included):

```sh
curl -s 'https://elastic.acme.com:9200/logs-escouade.audit-*/_search?size=10000&_source=escouade' \
  | jq -c '.hits.hits[]._source.escouade' > export.jsonl
```

3. **The check**:

```sh
escouade-audit verify --keys ACME-keys.json --checkpoints ACME-checkpoints.jsonl export.jsonl
```

On this computer, the exports taken from Splunk and from Elasticsearch gave:

```text
99 events, 2 emitters, whole chains, 0 problems, 41 entries cross-checked between the server and the machine
```

And on the export damaged on purpose, each mismatch with its file and its line:

```text
bad-machine.jsonl:43: 7a858460abf9fe0e7079b42e40d2bc1c #44: the signature does not hold
bad-machine.jsonl:16: 7a858460abf9fe0e7079b42e40d2bc1c: #16 to #16 missing
bad-server.jsonl:43: server-e81744237a0618df: #43 to #43 missing
entry 1 of escouade.setting: two events of different encrypted bytes
entry 11 of team: said by the server, without its event of the machine
97 events, 2 emitters, chains not whole, 6 problems, 39 entries cross-checked between the server and the machine
```

It answers 0 when the export is whole, 1 when it found a mismatch, 2 when it could not read what it was given. A gap that an `audit.dropped` event tells (the buffer full) is not one. Events in CEF cannot be verified: the signature does not survive CEF; verify the file, or the JSON of syslog.

## What the integrity does not prove

- **The content of an MLS commit**: the machine decrypted and checked it before it emitted. Without the team’s keys, a verifier takes its word on that point: it checks that the machine signed, not that MLS would have accepted.
- **What a hacked station keeps quiet**: the stations’ facts tell what honest stations do, not what a modified station hides.
- **An audit machine taken over** can sign false events: the cross-check with the server betrays it for everything that goes through the server, not for the stations’ facts it alone opens.

`escouade-audit verify` recalls these three limits at the end of each report.

# Install a team server

For whoever hosts a team server: run it, claim it and create its teams from Escouade, without a console; https, the certificate, backups, updates and monitoring.

> [!WARNING]
> The team server comes with 2.3, first as a beta. During the beta, take the image’s `beta` tag: `latest` only names the latest stable version. The members need 2.3, betas included: 2.2 knows no teams.

## What the server does

`escouade-team-server` keeps, numbers and broadcasts what the team’s devices send it, end-to-end encrypted. It holds no content key and runs nothing: no agent, no command, no plugin. What it sees is detailed in [the security officer’s guide](team/security#what-the-server-sees).

A server holds as many teams as you like, closed to one another. It is not [the execution server](server), where agents run: they are two programs, at two addresses.

## In two steps

1. **Run it**, by one of the ways in the table. Its database is made at the first start.
2. **Claim it** from Escouade: Settings › Servers › “Add a server”, its `https://…` address, then “Claim the server”. The computer that claims it is its owner. “Create a team” comes next.

No command to type on the server.

| Way | For whom | The certificate |
|---|---|---|
| [“Install a server”](#with-coolify) in Escouade | you have a Coolify and a token of its API | Coolify’s with a domain, otherwise [the server’s own](#https-and-the-certificate) |
| [Coolify’s compose file](#paste-the-compose-file-yourself), pasted by hand | you have a Coolify, without giving Escouade a token | Coolify’s |
| [Docker and Caddy](#with-docker-and-caddy) | you have Docker and a domain | Caddy’s |
| [The image alone](#without-a-domain-on-an-internal-network) | an internal network, without a domain | the server’s own |
| [systemd](#with-systemd) | a Linux machine without Docker | a proxy, yours or the server’s own |

## Requirements

- A Linux machine every member can reach. A domain name pointed at it (`team.example.org`) is preferable; on an internal network, its address is enough.
- For the example compose file: Docker with Compose, and ports 80 and 443 open (Caddy gets the certificate).
- For the binary: Linux x64 or arm64 (glibc 2.35 or newer: Debian 12, Ubuntu 22.04…). To build it yourself: the repository’s Rust toolchain (`src-tauri/rust-toolchain.toml`).
- Optionally, a PostgreSQL database and S3-compatible storage (MinIO, Garage, AWS).
- **https is mandatory**: Escouade refuses an `http://` address, except on the machine itself (`127.0.0.1`, `localhost`), for a trial.

## What is published

Every version of Escouade, on [its releases page](https://github.com/guillaume-gagnaire/escouade/releases), publishes the team server for Linux x64 and arm64:

| File | What it is |
|---|---|
| `escouade-team-server-<version>-linux-x64.tar.gz`, `…-linux-arm64.tar.gz` | The program, its license and the deployment examples (`deploy/`: the systemd service, the compose file with Caddy, Coolify’s compose file). |
| `….tar.gz.sha256` | Its SHA-256. |
| `….tar.gz.sig` | Its signature, by the key of Escouade’s updates (minisign). |
| `ghcr.io/guillaume-gagnaire/escouade/escouade-team-server` | The image (x64 and arm64), tagged with the version, with `latest` for a stable version alone, with `beta` for a beta. |

Each archive and the image carry a build provenance attestation (GitHub, Sigstore): `gh attestation verify <file> --repo guillaume-gagnaire/escouade`, or `gh attestation verify oci://ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:<version> --repo guillaume-gagnaire/escouade` for the image.

Before anything goes up, each binary is tried in a bare Debian container: its version, its start, `/healthz`, a too old client refused, a clean stop.

## The lines of the claim

“Install a server” sets them for you on Coolify. Elsewhere, the same page gives you the first two under “No Coolify?”, to put in the configuration **before** the first start.

| Variable | What it is | Without it |
|---|---|---|
| `ESCOUADE_OWNER` | Your computer’s public key: it alone can claim the server. Not a secret. Also `--owner`. | The server writes a claim code in its log, to paste into Escouade. |
| `ESCOUADE_CLAIM_KEY` | A **secret** used once: it proves the server’s own certificate to Escouade. Remove the line once the server is claimed. | Escouade asks for the certificate’s fingerprint, written in the log. Not needed behind a proxy. |
| `ESCOUADE_TLS_NAMES` | The names and addresses of the server’s own certificate, separated by commas (`team.internal,10.0.0.12`). | The machine’s name, the loopback and its outgoing addresses. |

**Without `ESCOUADE_OWNER`**, the log gives a line at each start, as long as nobody claimed the server (“Code de prise” is French for “claim code”):

```text
Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P
```

Paste the whole line in “Claim the server”: the first half is the code, the second the certificate’s fingerprint, which Escouade compares before it sends the code. One try a minute, and a 15-minute pause after five wrong codes.

**The owner lost every device?** Put another computer’s key in `ESCOUADE_OWNER` and restart: it alone can then claim the server again. The teams and the operators stay.

## The binary

With your machine’s archive (x64 here):

```sh
v=2.3.0-beta.24   # the version you want
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz.sha256
sha256sum -c escouade-team-server-$v-linux-x64.tar.gz.sha256
tar -xzf escouade-team-server-$v-linux-x64.tar.gz
# the program: escouade-team-server/escouade-team-server, the examples: escouade-team-server/deploy/
```

To build it from Escouade’s repository: `cd src-tauri && cargo build --release -p escouade-team-server` (the binary: `src-tauri/target/release/escouade-team-server`).

`escouade-team-server --help` lists the commands; `escouade-team-server serve --help` gives the options of one of them, their environment variables and their defaults, without creating or listening to anything. `--version` prints the version. An unknown option, or one that isn’t the command’s, is refused (exit code 2).

## The commands

`serve` is enough. The others do at the console what [“Manage the server”](#manage-the-server) does in Escouade, for whoever has access to the machine.

| Command | What it does |
|---|---|
| `escouade-team-server serve` | Creates the database if it doesn’t exist, then serves, until `Ctrl+C` or the service stops. |
| `escouade-team-server recovery-token --team <id>` | Prints a one-use token, valid for 7 days at most, to [recover a team](#recover-a-team). |
| `escouade-team-server drop-entry --team <id> --stream team --seq <n>` | Removes an entry that blocks the team or a project (`--project <id>`), after a confirmation (see [Unfreeze a team or a project](#unfreeze-a-team-or-a-project)). |
| `escouade-team-server audit-key` | Prints the public key that signs [the audit](team/audit). |
| `escouade-team-server apply-update` | Installs the update Escouade left, its signature checked. The systemd unit provided runs it before each start. |

Give them the same database and file options as `serve`.

## The options

Each option has its environment variable; the option wins over the variable. An option is written `--listen 0.0.0.0:8443` or `--listen=0.0.0.0:8443`. An empty variable counts as unset.

| Option | Variable | Default | What it sets |
|---|---|---|---|
| `--data <folder>` | `ESCOUADE_TEAM_DATA` | `./data` | The folder of the SQLite database (`team.db`) and of the files (`files/`). |
| `--database <address>` | `ESCOUADE_TEAM_DATABASE_URL` | SQLite in `--data` | A PostgreSQL database: `postgres://…` or `postgresql://…`. |
| `--files <folder>` | `ESCOUADE_TEAM_FILES` | `<data>/files` | The folder of the encrypted files. |
| `--s3-endpoint <address>` | `ESCOUADE_TEAM_S3_ENDPOINT` | none | The files in an S3 bucket, path-style (`<address>/<bucket>/<prefix><key>`). |
| `--s3-bucket <name>` | `ESCOUADE_TEAM_S3_BUCKET` | none | The bucket, required with S3. |
| `--s3-region <name>` | `ESCOUADE_TEAM_S3_REGION` | `us-east-1` | The region. |
| `--s3-prefix <text>` | `ESCOUADE_TEAM_S3_PREFIX` | empty | Put before every key. |
| none | `ESCOUADE_TEAM_S3_ACCESS_KEY`, `ESCOUADE_TEAM_S3_SECRET_KEY` | none | The S3 keys, through the environment only, never as an argument. |
| `--owner <line>` | `ESCOUADE_OWNER` | none | The computer that may claim the server (see [The lines of the claim](#the-lines-of-the-claim)). |
| `--listen <address:port>` | `ESCOUADE_TEAM_LISTEN` | `127.0.0.1:8443` | Where `serve` listens. Beyond the loopback, in https, except behind a proxy. |
| `--tls-cert <pem>`, `--tls-key <pem>` | `ESCOUADE_TEAM_TLS_CERT`, `ESCOUADE_TEAM_TLS_KEY` | none | Your certificate, served by the server itself; the two go together. Without them or a proxy, it serves its own. |
| `--behind-proxy` | `ESCOUADE_TEAM_BEHIND_PROXY=1` | off | A proxy holds https: the server speaks http to it. |
| `--trust-proxy` | `ESCOUADE_TEAM_TRUST_PROXY=1` | off | Like `--behind-proxy`, and the client’s address is the last one of `X-Forwarded-For`, the one the proxy saw. |
| `--metrics-listen <address:port>` | `ESCOUADE_TEAM_METRICS_LISTEN` | off | Prometheus metrics on `/metrics`, at their own address. |
| `--max-file <bytes>` | `ESCOUADE_TEAM_MAX_FILE` | `26214400` (25 MiB) | The largest encrypted file. |
| `--team-quota <bytes>` | `ESCOUADE_TEAM_QUOTA` | `2147483648` (2 GiB) | What a team keeps in all: its streams and its files. A small reserve beyond it lets an administrator take someone out of a full team. |
| `--accounts-per-hour <n>` | `ESCOUADE_TEAM_ACCOUNTS_PER_HOUR` | `5` | The accounts created per hour and per address, with a team code. To raise for an office behind a single address. |
| `--requests-per-hour <n>` | `ESCOUADE_TEAM_REQUESTS_PER_HOUR` | `10` | The requests to join per hour and per address. |
| `--teams-per-day <n>` | `ESCOUADE_TEAM_TEAMS_PER_DAY` | `3` | The teams created per day and per account. |
| `--memory-budget <bytes>` | `ESCOUADE_TEAM_MEMORY_BUDGET` | `268435456` (256 MiB) | What the server holds in memory for its clients, with a share for each team: half of the memory you give it. |
| none | `RUST_LOG` | `info` | The log’s level. |

A switch takes `1` or `true`. `recovery-token` and `drop-entry` also read the team’s id from `ESCOUADE_TEAM_ID`. The audit’s options are in [Connect a SIEM](team/audit).

## With Docker and Caddy

The example compose file (`deploy/docker-compose.yml` in the archive, `crates/escouade-team-server/deploy/` in the repository, with its `Caddyfile`) runs the published image and Caddy in front of it, which gets and renews the certificate. The server is published only on the compose network: only Caddy reaches it, WebSocket included.

```sh
cd escouade-team-server/deploy
export ESCOUADE_TEAM_DOMAIN=team.example.org   # the name members reach, pointed at this machine
export ESCOUADE_TEAM_TAG=beta                  # during the beta; latest (the default) once 2.3.0 is out
export ESCOUADE_OWNER=escouade-owner:ed25519:…   # the line Escouade gives
docker compose up -d
```

Then, in Escouade: “Add a server”, `https://team.example.org`, “Claim the server”. Without `ESCOUADE_OWNER`, the claim code is in `docker compose logs team-server`.

- `ESCOUADE_TEAM_TAG` picks the image: `latest` by default (the latest stable version), `beta` (the latest beta) or a version (`2.3.0-beta.24`).
- To build the image from the sources instead, the compose file has the `build:` lines commented out.
- The data is in the `team-data` volume (the SQLite database and the files).
- The metrics listen on port 9464 of the compose network, without being published.
- For PostgreSQL or S3, the compose file has the lines commented out: the `ESCOUADE_TEAM_DATABASE_URL` variable and the `postgres` service, the `ESCOUADE_TEAM_S3_*` variables.

### Without a domain, on an internal network

The image alone serves https by its own certificate:

```sh
docker run -d --name escouade-team --restart unless-stopped \
  -p 8443:8443 -v team-data:/data --read-only --tmpfs /tmp --cap-drop ALL \
  -e ESCOUADE_TEAM_LISTEN=0.0.0.0:8443 -e ESCOUADE_TLS_NAMES=10.0.0.12 \
  -e ESCOUADE_OWNER=escouade-owner:ed25519:… -e ESCOUADE_CLAIM_KEY=… \
  ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:beta
```

In Escouade, the address is then `https://10.0.0.12:8443`. See [https and the certificate](#https-and-the-certificate).

## With Coolify

**From Escouade**, the shortest: Settings › Servers › “Install a server”.

1. Choose “Team server”, then give your Coolify’s `https://` address and a token of its API (Keys & Tokens › API tokens, with `read`, `write` and `deploy`).
2. Give a domain that already points at the machine, or leave it empty: the server then has its own certificate, on port 8443, to open in the firewall.
3. “Install”. Escouade creates the resource in Coolify’s “Escouade” project, inscribes your computer in it, deploys it, waits for its answer and claims the server. Each step shows; an error says what to do, and “Try again” takes up the resource already created.

The token stays in your computer’s keychain, goes to that Coolify alone, and is forgotten once the server is installed if you leave the box checked.

### Paste the compose file yourself

Coolify’s compose file (`deploy/coolify.yml` in the archive, `crates/escouade-team-server/deploy/coolify.yml` in the repository) is pasted as it is into a resource. It publishes no port: Coolify’s proxy (Traefik) holds TLS and passes HTTPS and the WebSocket to the server. The examples name the domain `team.example.org`: put yours, pointed at the Coolify machine.

1. **The resource.** In Coolify, your project › “+ New” › “Docker Compose Empty”, then paste the file (or take Escouade’s repository as the source, with that path).
2. **The domain.** In the resource, the `team` service › “Domains”: `https://team.example.org`. Coolify starts from `SERVICE_FQDN_TEAM_8443`, which names the server’s port: keep it. The `https://` has the certificate asked of Let’s Encrypt, which must reach the machine on ports 80 and 443.
3. **The environment variables.** `ESCOUADE_OWNER`: the line Escouade gives. During the beta, `ESCOUADE_TEAM_TAG` set to `beta`: without it, the image is `latest`, which doesn’t exist before 2.3.0.
4. **The deployment.** “Deploy”. The server creates its database at startup. `https://team.example.org/healthz` must answer `ok`.
5. **The claim.** In Escouade: “Add a server”, `https://team.example.org`, “Claim the server”. Without `ESCOUADE_OWNER`, the claim code is in the resource › Logs.

The container runs read-only, with no capability, as its own user; only `/data` (the `team-data` volume) is written. `ESCOUADE_TEAM_TRUST_PROXY=1` is set: Traefik alone reaches the server.

**What survives a restart.** Everything in the `team-data` volume: the base, the encrypted files, the audit key. It holds through a restart, a “Redeploy” and a new image. `/tmp` (SQLite’s temporary files) is in memory, and so are the members’ sessions: their apps reconnect by themselves. Two gestures erase everything: deleting the resource with the deletion of its volumes checked, or `docker volume rm` of the volume. See also [Back up and restore](#back-up-and-restore).

**When it does not work.**

- **The deployment fails on the image** (`manifest unknown`, `not found`): `ESCOUADE_TEAM_TAG` is missing or names a version that does not exist. Set `beta`, or the exact version (`2.3.0-beta.24`).
- **The browser says the certificate is not valid, or nothing answers**: the domain does not point at the machine yet, ports 80 and 443 are closed, or “Domains” is in `http://`. The log of Coolify’s proxy says what Let’s Encrypt answers.
- **“This server waits for another computer’s key”**: `ESCOUADE_OWNER` is not this computer’s line. Replace it with the one Escouade shows, then redeploy.
- **The team server is from a version before (protocol 1)**: see [Coming from a server of before](#coming-from-a-server-of-before).
- **“Update Escouade”**: the server no longer speaks this app’s version of the protocol (see [Update](#update)).
- **“This feature needs a more recent team server”**: the app is newer than the server and uses it, but this feature doesn’t exist on it yet. Update the server to get it; the rest works.

## With systemd

`crates/escouade-team-server/deploy/escouade-team-server.service` runs the server under its own user, apart from an execution server’s, in a systemd sandbox (`ProtectSystem=strict`, no capability, `MemoryDenyWriteExecute`, a system call filter). It listens on `127.0.0.1:8443`, behind a reverse proxy on the same machine, and its metrics on `127.0.0.1:9464`.

```sh
sudo install -m 0755 escouade-team-server /usr/local/bin/
sudo useradd --system --home-dir /var/lib/escouade-team-server --shell /usr/sbin/nologin escouade-team
sudo install -m 0644 escouade-team-server.service /etc/systemd/system/
sudo install -d -o escouade-team -m 0700 /var/lib/escouade-team-server
sudo systemctl daemon-reload && sudo systemctl enable --now escouade-team-server
```

Before the start, put in the service file the `ESCOUADE_OWNER` line Escouade gives (it is there, commented out). Otherwise, the claim code is in `journalctl -u escouade-team-server`. Without a proxy on the machine: `ESCOUADE_TEAM_LISTEN=0.0.0.0:8443`, without `ESCOUADE_TEAM_TRUST_PROXY`, and the server serves its own certificate.

The secrets (`ESCOUADE_CLAIM_KEY`, the S3 keys) go in a file only root reads, named by `EnvironmentFile=` (the line is commented out in the service file).

## Create the team

In Settings › Servers, under your server: “Create a team”. No token: the server knows whether your account may.

1. **Its name.** It is encrypted: the server doesn’t see it.
2. **Its recovery key**: 24 words and the team’s six words, to write on the same sheet (see [The recovery key](team/join#the-recovery-key)).
3. **Its code**: “Give the team code”, to send to your teammates (see [Give the team code](team/join#give-the-team-code)). The team’s tile comes into the projects rail, and each project is shared with its “Share” button (see [Share a project](team/join#share-a-project)).

**Who may create one.** At first, you alone. In “Manage the server”, “Who creates teams” is “Allowed accounts” (you, your operators and the accounts you add) or “Everyone”. An account creates three teams at most, unless you set otherwise.

Owning the server gives you the key to no team: you only read those you are a member of. This role and the operator’s do hold the access to the server, though: see [Who administers the server](team/security#who-administers-the-server).

## Manage the server

Settings › Servers › your server › “Manage the server”, for the owner and the operators they name:

- **Who and how much**: who creates teams, the quota of each (2 GiB by default), the server’s limit, the teams per account.
- **To settle**: a recovery requested, an entry that blocks a team. They also come to [“Your turn”](inbox).
- **Teams on the server**: their id, their date, their numbers of accounts and devices, their size. Never their name, except those you belong to. You can suspend one, change its quota, or erase it by typing its id again.
- **Operators and allowed accounts**: only the owner names operators.
- **Version**, **Backup**, **Certificate**: see below.
- **Deployment**, read-only: the listening address, https, the database, the files, the audit outputs. These are set where the server is deployed.

## The database

- **SQLite, by default**: `team.db` in `--data`, in WAL (the files `team.db-wal` and `team.db-shm` are there while the server runs).
- **PostgreSQL**: `--database postgres://user:password@host/database`. The connection is made without TLS: keep the database next to the server (the compose network, a Unix socket, a VPN). The service file gives the example of a Unix socket: `postgres://team@/team?host=/run/postgresql`.

On startup, the server creates what its database lacks.

## The files

The encrypted documents and images go, by default, on the disk (`<data>/files`, or `--files`). With `--s3-endpoint` and `--s3-bucket`, they go to a path-style S3 bucket: MinIO, Garage, AWS. Each file is stored under `<team>/<file>`, in hexadecimal, with no name or type.

Today, the app stores no file there: the spec, decisions and documents stay in each project’s repository.

## https and the certificate

https is mandatory: Escouade reaches a server over `http://` only on the machine itself. Three ways to serve it:

- **A reverse proxy** (Caddy, Traefik, nginx), **the one to keep for a server open to the Internet**: it takes the slow or too many connections first. It holds TLS and passes the requests to the server, which listens on `127.0.0.1` or on the compose network. Set `--trust-proxy` so that the rate limit counts per client address, not per proxy address. The proxy must:
  - pass the WebSocket of `/v2/live` (the live broadcast);
  - add the client’s address to `X-Forwarded-For`;
  - let bodies through up to the largest file (25 MiB by default).

  The example `Caddyfile`, in a few lines, does all of this. The repository gives no configuration for nginx.
- **Your certificate**: `--tls-cert` and `--tls-key`, PEM files the service’s user can read. It is read on startup: after a renewal, restart the server.
- **The server’s own certificate**, when there is neither a proxy nor a given certificate. It is the way for an internal network or a VPN.

Only turn on `--trust-proxy` behind a proxy that is the only one to reach the server: otherwise a client would choose the address the rate limit counts.

### The server’s own certificate

- It is drawn at the first start, in `<data>/tls/`, and is valid for 20 years. Its private key never leaves the server.
- **Escouade doesn’t trust it on first sight.** It asks for a proof: `ESCOUADE_CLAIM_KEY`, the claim code line, or the fingerprint written in the log. It then pins that certificate, and refuses any other at that address. Nothing secret leaves before the proof.
- **Your teammates have nothing to check**: the fingerprint is in the team’s card, which their code opens.
- **Renewing it**: “Manage the server” › “Renew the certificate”. The old key signs the new one, and each device usually follows without asking anything. Don’t stop the server meanwhile, and renew only when needed: after a cut at the wrong moment, or more than 64 renewals, the devices no longer recognize the certificate and stop. An administrator then proves it as after a reinstallation.
- **The server is installed again?** Its certificate is new, and the devices stop. An administrator of the team proves it on their computer: they claim the new server, or paste the fingerprint from the log under “This server presents another certificate”. The other members then follow by themselves.

## The defenses in place

- A team’s routes ask for a session and for membership of that team, checked at each call. To anyone else, the server answers as if the team did not exist.
- Without a session, a stranger only reaches the server’s state (`/healthz`, `/.well-known/escouade`), its claim while it is new, the card a team code opens, enrollment, sign-in and the request of a recovery. None says which teams exist.
- **Accounts and requests**: per address, 5 accounts and 10 requests to join an hour; 3 requests waiting per account, 50 per team; 3 teams created a day per account. A request expires after 7 days; an account with neither team nor request is erased after 30.
- A rate limit per address (30 requests a second, 120 at once) and per device (20 a second, 80 at once). An IPv6 address counts by its /64 prefix. Beyond that: `429` and `Retry-After`.
- Bounded sizes everywhere: 1 MiB per stream entry, 25 MiB per file, 2 GiB per team, 500 devices and 10,000 projects per team, 4 live connections per device, 64 KiB of headers read within 15 seconds.
- **Timeouts**: a body comes whole within 30 seconds, plus the time of its length at 64 KiB a second (about 7 minutes for a 25 MiB file), else `408` and the connection closes; a connection where nothing passes for 60 seconds closes.
- **A capped number of connections**: 8,192 open at once, and 512 from one address (an IPv6 address by its /64). Beyond that, a new connection is closed at once, and counted in the metrics. Behind a proxy (`--trust-proxy`), only the overall cap holds, since every connection comes from the proxy.
- **Sessions**: eight open per device, a new one closes the oldest. A device signs in whatever others ask of the server.
- **Pairing by a short code**: a slot among 33 million (the first 5 characters of the 10-character code), a rate limit per address to read a slot and make its try (10 at once, then one every 5 seconds), and the answer is taken only with the token the try returns.

## Back up and restore

**From Escouade**, for the owner alone: “Manage the server” › Backup › “Back up”. Your computer keeps a `.escouade-team-backup` file, with the server’s teams, accounts and settings.

To restore: run a new server, claim it, then “Restore a backup…” while it has no team. You stay its owner. The members find it again by themselves, once an administrator of their team is back on it.

Escouade checks the file’s form, not who wrote it: a backup that was changed can bring an operator or an administrator nobody named. Keep it where you alone write, restore only your own, then read “Operators and allowed accounts” again before you open the server back to the teams.

**By hand**, back up the database and the files together:

- with SQLite and the disk: the whole `--data` folder (the compose file’s `team-data` volume, `/var/lib/escouade-team-server` with systemd);
- with PostgreSQL: the database, with its own tools;
- with S3: the bucket.

For a consistent copy of SQLite, stop the server, copy the folder (with `team.db-wal` if it is there), then start it again. To restore, stop the server, put the folder back, start it again.

The teams’ content is encrypted in it, and unreadable without the members’ keys. The metadata listed in [the security officer’s guide](team/security#what-the-server-sees) is in clear: keep the backup as you keep the database itself. A copy of the whole `--data` folder also holds the private key of the server’s own certificate (`tls/`) and the audit key; Escouade’s file never does.

> [!WARNING]
> Each device remembers what it already read of the team. A backup older than what the members read shows them a rollback: their app says “The server went back on what this device had already read.” and stops reading the team. So restore the most recent backup; best is to make it right before you stop the server. What members wrote since is lost for the server.
>
> If the alert is there, an administrator recovers the team from it (“Recover the team…”). An old backup also brings back the people who left since: Escouade shows the date of the state found and its members, and those taken out read nothing of what follows.
>
> **After a restore, redo the removals made since the backup.** Dismissed operators, revoked devices and invitations already used get their access to the server back, and Escouade doesn’t say so. Dismiss the operators again in “Manage the server”; each team removes its own again in Members. An invitation expires by itself, 7 days at most after it was made.

## Recover a team

If every administrator of a team loses their devices, its recovery sheet brings it back, with your agreement:

1. The person chooses “Recover a team” in Settings › Servers, and gives the team’s id.
2. The request comes to “Your turn” and to “Manage the server” › To settle, with an eight-character code. **Compare it out loud** with the one the person sees, then “Grant”. The server keeps only a limited number of waiting requests; beyond that, a new one doesn’t arrive, and the person isn’t told. If you don’t see theirs, refuse those nobody recognizes, then have them start again.
3. They type the 24 words and the team’s six words, read from their sheet.
4. They check the date of the state found and its members, tick who to remove, then recover the team. If they give up there, nothing is written, and your agreement still serves.

Your agreement gives no key: without the 24 words, it opens nothing. A request lives 7 days.

At the console, a token does the same:

```sh
escouade-team-server recovery-token --team <id> --data /var/lib/escouade-team-server
```

The team’s id (32 hexadecimal digits) is shown in Escouade when the team is created (“Team id”). It is also the `id` of the `team` key in the `.escouade.yml` of a shared project. The person pastes it in “Recover a team”, through “I already have a token”.

## Unfreeze a team or a project

The server keeps the first commit of an epoch without being able to read it. If that commit does not open on the devices (arbitrary bytes, or a commit against the team’s rules), the team, or the project, is frozen: the members’ apps say they no longer read the team, and the administrator can neither remove the member at fault nor change the keys. Their alert offers to ask you to remove the entry: the request comes to “Your turn” and to “Manage the server” › To settle, with “Remove the entry” or “Leave it”.

At the console, with the number of the entry at fault:

```sh
escouade-team-server drop-entry --team <id> --stream team --seq <n> --data /var/lib/escouade-team-server
```

For a project’s stream: `--project <project id>` instead of `--stream team`; for one of the team’s own streams, its name (`--stream escouade/setting`). The command shows the entry (its kind, its epoch, the device that wrote it, its date, its size, its digest) and asks you to type `yes`; `--yes` skips the question, `--by <name>` says who removes it (the account’s name otherwise). Without `--team`, it does nothing.

- **A commit must be the last of its stream**: its epoch is free again, and the administrator can remove the member or change the keys. If several unreadable commits follow each other, remove them from the newest to the oldest.
- **The audit** stays in the database (table `dropped_entries`): who, when, which stream, which number, the digest of the entry removed, never its content. `drop-entry --team <id> --list` reads it again. The server’s log keeps a single line of it, without any id.
- **The devices see the hole** and read on; the administrators see it at the top of Members, in the team’s window (“Entries the server’s operator removed”).

> [!WARNING]
> Only remove the entry that blocks. Removing a commit that devices read shows them a fork; removing a valid operation of a project makes the next ones of its device refused; removing an administrator’s entry (the list of projects, the enforced settings, the private store) erases it for everyone. The command neither reads an entry nor brings one back: the server only holds encrypted bytes.

## Update

“Manage the server” › Version says whether a version is out. Back up first. Then:

- **The binary and systemd**: “Update”. The server downloads the archive, checks its signature and restarts on it. Never an older version.
- **Docker**: `docker compose pull` (the tag of `ESCOUADE_TEAM_TAG`), then `docker compose up -d`.
- **Coolify**: “Redeploy” on the resource.

Sessions and live connections are held in memory: on restart, the members’ apps reconnect and sign a new session on their own.

**The version handshake.** The app and the server don’t compare their version numbers but that of their protocol (`Escouade-Protocol`, `2` today): as long as it doesn’t change, an app and a server of different versions talk, either way round. Each also states the oldest protocol it still speaks (`Escouade-Protocol-Min`):

- a newer app speaks to the server in the server’s protocol, as long as it still speaks it; a feature the server doesn’t have yet says it waits for the server’s update;
- an app older than what the server serves is refused, and tells its user to update Escouade;
- an app that no longer speaks the server’s protocol says the team server is too old and its administrator must update it.

So the server doesn’t have to follow every version of the app: update it when a new feature needs it.

### Coming from a server of before

Protocol 2 is a break. A server installed before 2.3.0-beta.23 no longer speaks to today’s apps, and its database is not taken over: the new server refuses to start on it, without touching it.

1. **Before any update**, on a computer that still reads the team (Escouade 2.3.0-beta.19 to beta.22): “Bring back home”, in the bubble of each project’s “Share” button. Its tickets, its spec, its documents and its memory come back to its folder.
2. Update Escouade, run the new server on an empty volume, and claim it.
3. Create the team, give its code, and share the projects again. On each computer, the old team goes away with “Remove from this device”.

## Monitor

- **`/healthz`** answers `200` and `ok` when the database answers, `503` and `base unavailable` otherwise. It does without the version handshake: a probe reaches it with no header.
- **Prometheus metrics**, on `/metrics` at the `--metrics-listen` address only, never at the exposed address: requests by method, route template and status, refused sign-ins and sessions, connections closed at once for want of room, rate-limit refusals, entries and files written and their bytes, commits refused because their epoch was taken, frames sent live, the numbers of accounts, teams, devices and revoked devices, live connections. No team, project or device id.
- **The log** goes to standard error (`journalctl -u escouade-team-server`, `docker compose logs team-server`), at the `RUST_LOG` level. One line per request: the method, the route template (`/v2/teams/{team}/projects/{project}/stream`), the status and the duration. Never an id, an IP address, a token or content. Your reverse proxy’s log, on the other hand, keeps the clients’ addresses: set how long it keeps them.

## What is not there yet

- The reader role in a team: one is an administrator or a member (coming).
- Several servers on one database: sessions, challenges, rate limits and the broadcast are in memory, one process serves.

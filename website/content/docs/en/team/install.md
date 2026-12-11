# Install the team server

For whoever hosts a team’s server: install it (image, Coolify, signed binary or systemd), create the team, choose the database and the storage, put it behind TLS, back it up, update it and monitor it.

> [!WARNING]
> The team server comes with 2.3, first as a beta. Every version of Escouade publishes its signed binaries and its image, at its number: during the beta, take the `beta` tag (or `2.3.0-beta.1`), as `latest` only names the latest stable version. The team’s members need 2.3 (betas included): 2.2 knows no teams.

## What the server does

`escouade-team-server` keeps, numbers and broadcasts what the team’s devices send it, end-to-end encrypted. It holds no content key and runs nothing: no agent, no command, no plugin. What it sees is detailed in [the security officer’s guide](team/security#what-the-server-sees).

It is a program apart from Escouade’s server mode, which runs agents and is never exposed. The team server, on the other hand, must be reachable by every member, over HTTPS.

## Requirements

- A Linux machine every member can reach, and a domain name pointed at it (`team.example.org`).
- For the example compose file: Docker with Compose, and ports 80 and 443 open (Caddy gets the certificate).
- For the binary: Linux x64 or arm64 (glibc 2.35 or newer: Debian 12, Ubuntu 22.04…). To build it yourself: the repository’s Rust toolchain (`src-tauri/rust-toolchain.toml`).
- Optionally, a PostgreSQL database and S3-compatible storage (MinIO, Garage, AWS).
- On the members’ side: Escouade reaches a server over `https://`; over `http://` only on the machine itself (`127.0.0.1`, `localhost`), for a trial.

## What is published

Every version of Escouade, on [its releases page](https://github.com/guillaume-gagnaire/escouade/releases), publishes the team server for Linux x64 and arm64:

| File | What it is |
|---|---|
| `escouade-team-server-<version>-linux-x64.tar.gz`, `…-linux-arm64.tar.gz` | The program, its license and the deployment examples (`deploy/`: the systemd service, the compose file with Caddy, Coolify’s compose file). |
| `….tar.gz.sha256` | Its SHA-256. |
| `….tar.gz.sig` | Its signature, by the key of Escouade’s updates (minisign). |
| `ghcr.io/guillaume-gagnaire/escouade/escouade-team-server` | The image (x64 and arm64), tagged with the version, with `latest` for a stable version alone, with `beta` for a beta. |

Each archive and the image carry a build provenance attestation (GitHub, Sigstore): `gh attestation verify <file> --repo guillaume-gagnaire/escouade`, or `gh attestation verify oci://ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:<version> --repo guillaume-gagnaire/escouade` for the image.

Before anything goes up, the Release tries each binary in a bare Debian container: its version, `init`, `/healthz` on `127.0.0.1`, a too old client refused, a clean stop.

## The binary

With your machine’s archive (x64 here):

```sh
v=2.3.0-beta.1
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz.sha256
sha256sum -c escouade-team-server-$v-linux-x64.tar.gz.sha256
tar -xzf escouade-team-server-$v-linux-x64.tar.gz
# the program: escouade-team-server/escouade-team-server, the examples: escouade-team-server/deploy/
```

To build it from Escouade’s repository: `cd src-tauri && cargo build --release -p escouade-team-server` (the binary: `src-tauri/target/release/escouade-team-server`).

`escouade-team-server --help`, or the program run with no argument, lists the commands; `escouade-team-server init --help` (likewise `serve --help`, `recovery-token --help`, `drop-entry --help`, or `help serve`) gives a command’s options, their environment variables and their defaults, without creating or listening to anything. `--version` prints the version. An unknown option, or one that isn’t the command’s, is refused (exit code 2).

## The commands

| Command | What it does |
|---|---|
| `escouade-team-server init` | Creates the database if it doesn’t exist, then prints a one-use token that creates a team. Run again, it gives another token, for another team on the same server. |
| `escouade-team-server serve` | Serves, until `Ctrl+C` or the service stops. |
| `escouade-team-server recovery-token --team <id>` | Prints a one-use token, valid for 7 days at most, for the holder of the recovery key of a team whose administrators all lost their devices (see [Recover a team](#recover-a-team)). |
| `escouade-team-server drop-entry --team <id> --stream team --seq <n>` | Removes an entry that blocks the team or a project (`--project <id>`), after a confirmation, and notes it in the database’s audit (see [Unfreeze a team or a project](#unfreeze-a-team-or-a-project)). |

All of them take the same database and file options: give `init`, `recovery-token` and `drop-entry` the same ones as `serve`.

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
| `--listen <address:port>` | `ESCOUADE_TEAM_LISTEN` | `127.0.0.1:8443` | Where `serve` listens. |
| `--tls-cert <pem>`, `--tls-key <pem>` | `ESCOUADE_TEAM_TLS_CERT`, `ESCOUADE_TEAM_TLS_KEY` | none | TLS by the server itself; the two go together. Without them, put a reverse proxy in front. |
| `--trust-proxy` | `ESCOUADE_TEAM_TRUST_PROXY=1` | off | The client’s address is the last one of `X-Forwarded-For`, the one the proxy saw. |
| `--metrics-listen <address:port>` | `ESCOUADE_TEAM_METRICS_LISTEN` | off | Prometheus metrics on `/metrics`, at their own address. |
| `--max-file <bytes>` | `ESCOUADE_TEAM_MAX_FILE` | `26214400` (25 MiB) | The largest encrypted file. |
| `--team-quota <bytes>` | `ESCOUADE_TEAM_QUOTA` | `2147483648` (2 GiB) | What a team keeps in all: its streams and its files. |
| none | `RUST_LOG` | `info` | The log’s level. |

`ESCOUADE_TEAM_TRUST_PROXY` takes `1` or `true`. `recovery-token` and `drop-entry` also read the team’s id from `ESCOUADE_TEAM_ID`.

## With Docker and Caddy

The example compose file (`deploy/docker-compose.yml` in the archive, `crates/escouade-team-server/deploy/` in the repository, with its `Caddyfile`) runs the published image and Caddy in front of it, which gets and renews the certificate. The server is published only on the compose network: only Caddy reaches it, WebSocket included.

```sh
cd escouade-team-server/deploy
export ESCOUADE_TEAM_DOMAIN=team.example.org   # the name members reach, pointed at this machine
export ESCOUADE_TEAM_TAG=beta                  # during the beta; latest (the default) once 2.3.0 is out
docker compose run --rm team-server init       # prints the token that creates the team, once
docker compose up -d
```

- `ESCOUADE_TEAM_TAG` picks the image: `latest` by default (the latest stable version), `beta` (the latest beta) or a version (`2.3.0-beta.1`).
- To build the image from the sources instead, the compose file has the `build:` lines commented out.

- The data is in the `team-data` volume (the SQLite database and the files).
- The metrics listen on port 9464 of the compose network, without being published.
- For PostgreSQL or S3, the compose file has the lines commented out: the `ESCOUADE_TEAM_DATABASE_URL` variable and the `postgres` service, the `ESCOUADE_TEAM_S3_*` variables.

## With Coolify

Coolify’s compose file (`deploy/coolify.yml` in the archive, `crates/escouade-team-server/deploy/coolify.yml` in the repository) is pasted as it is into a resource. It publishes no port: Coolify’s proxy (Traefik) holds TLS and passes HTTPS and the WebSocket to the server. The examples name the domain `team.example.org`: put yours, pointed at the Coolify machine.

1. **The resource.** In Coolify, your project › “+ New” › “Docker Compose Empty”, then paste the file (or take Escouade’s repository as the source, with that path).
2. **The domain.** In the resource, the `team` service › “Domains”: `https://team.example.org`. Coolify starts from `SERVICE_FQDN_TEAM_8443`, which names the server’s port: keep it, Traefik leads the domain to the container’s port `8443`. The `https://` has the certificate asked of Let’s Encrypt, which must reach the machine on ports 80 and 443.
3. **The image’s tag.** During the beta, in the environment variables tab, `ESCOUADE_TEAM_TAG` set to `beta`. Without it, the image is `latest`, which names a stable version only: before 2.3.0 there is none, and the deployment fails.
4. **The deployment.** “Deploy”. The server creates its base at startup. `https://team.example.org/healthz` must answer `ok`.
5. **The creation token.** In the resource › Terminal, `team` container: `escouade-team-server init`. It prints, once, the token that creates the team, valid for 24 hours and a single use (with the public key of the server’s audit). The container already has `ESCOUADE_TEAM_DATA=/data`: no option to add.
6. **The team.** In Escouade, “Create a team” (see [Create the team](#create-the-team)): the address `https://team.example.org`, the token in “Creation token”, a name. The members then reach the same address.

The container runs read-only, with no capability, as its own user; only `/data` (the `team-data` volume) is written. `ESCOUADE_TEAM_TRUST_PROXY=1` is set: Traefik alone reaches the server.

**What survives a restart.** Everything in the `team-data` volume: the base, the encrypted files, the audit key. It holds through a restart, a “Redeploy” and a new image. `/tmp` (SQLite’s temporary files) is in memory, and so are the members’ sessions: their apps reconnect by themselves. Two gestures erase everything: deleting the resource with the deletion of its volumes checked, or `docker volume rm` of the volume. To back it up, stop the resource (“Stop”), then copy the volume from the server’s terminal (`docker volume ls --format '{{.Name}}' | grep team-data` gives its name, prefixed by Coolify), as in [Back up and restore](#back-up-and-restore).

**When it does not work.**

- **The deployment fails on the image** (`manifest unknown`, `not found`): `ESCOUADE_TEAM_TAG` is missing or names a version that does not exist. Set `beta`, or the exact version (`2.3.0-beta.3`).
- **The browser says the certificate is not valid, or nothing answers**: the domain does not point at the machine yet, ports 80 and 443 are closed, or “Domains” is in `http://`. The log of Coolify’s proxy says what Let’s Encrypt answers.
- **“Create a team” says the token is not (or no longer) valid**: the token was already used, or is more than 24 hours old. Run `escouade-team-server init` again for a new token.
- **“Update Escouade”, or the team server is too old**: the app and the server no longer share a version of the protocol (see [Update](#update)).
- **“This feature needs a more recent team server”**: the app is newer than the server and uses it, but this feature doesn’t exist on it yet. Update the server to get it; the rest works.

## With systemd

`crates/escouade-team-server/deploy/escouade-team-server.service` runs the server under its own user, apart from any Escouade server mode, in a systemd sandbox (`ProtectSystem=strict`, no capability, `MemoryDenyWriteExecute`, a system call filter). It listens on `127.0.0.1:8443`, behind a reverse proxy on the same machine, and its metrics on `127.0.0.1:9464`.

```sh
sudo install -m 0755 escouade-team-server /usr/local/bin/
sudo useradd --system --home-dir /var/lib/escouade-team-server --shell /usr/sbin/nologin escouade-team
sudo install -m 0644 escouade-team-server.service /etc/systemd/system/
sudo install -d -o escouade-team -m 0700 /var/lib/escouade-team-server
sudo -u escouade-team ESCOUADE_TEAM_DATA=/var/lib/escouade-team-server escouade-team-server init
sudo systemctl daemon-reload && sudo systemctl enable --now escouade-team-server
```

The S3 keys go in a file only root reads, named by `EnvironmentFile=` (the line is commented out in the service file).

## Create the team

1. Run `init`: it prints a token, once. Keep it secret until it is used.
2. The first administrator opens Escouade, “Join or create a team…” of the welcome screen (with projects: “Teams…” of the projects rail’s “+” button, or Help › “Discover”), then “Create a team”.
3. They enter the server’s address, the token (“Creation token”) and a name. Escouade creates the team, then shows them its 24-word recovery key and the team’s six-word fingerprint (see [Join a team](team/join)). The team’s tile comes into the projects rail.
4. They share their projects, each with the “Share” button of its title bar, then invite the members: “Invite to Acme” in the bubble of a project shared with Acme, or “Invite…” in Members (see [Share a project](team/join#share-a-project) and [Invite](team/join#invite)).

The token serves once. For another team on the same server, run `init` again.

## The database

- **SQLite, by default**: `team.db` in `--data`, in WAL (the files `team.db-wal` and `team.db-shm` are there while the server runs).
- **PostgreSQL**: `--database postgres://user:password@host/database`. The connection is made without TLS: keep the database next to the server (the compose network, a Unix socket, a VPN). The service file gives the example of a Unix socket: `postgres://team@/team?host=/run/postgresql`.

On startup, the server creates what its database lacks.

## The files

The encrypted documents and images go, by default, on the disk (`<data>/files`, or `--files`). With `--s3-endpoint` and `--s3-bucket`, they go to a path-style S3 bucket: MinIO, Garage, AWS. Each file is stored under `<team>/<file>`, in hexadecimal, with no name or type.

Today, the app stores no file there: the spec, decisions and documents stay in each project’s repository.

## TLS and the reverse proxy

Members reach the server over HTTPS. Two ways, and **the first is the one to keep** for a server reachable from the Internet: a proxy (Caddy, Traefik) takes the slow or too many connections first, with its own timeouts, before the server has to bound them itself (see *The defenses in place*).

- **A reverse proxy** (Caddy, Traefik, nginx) holds TLS and passes the requests to the server, which listens on `127.0.0.1` or on the compose network. Set `--trust-proxy` so that the rate limit counts per client address, not per proxy address. The proxy must:
  - pass the WebSocket of `/v1/live` (the live broadcast);
  - add the client’s address to `X-Forwarded-For`;
  - let bodies through up to the largest file (25 MiB by default).

  The example `Caddyfile`, in a few lines, does all of this. The repository gives no configuration for nginx.
- **The server itself**, through rustls: `--tls-cert` and `--tls-key`, PEM files the service’s user can read. The certificate is read on startup: after a renewal, restart the server. Keep this for a private network (a VPN, Tailscale): exposed alone on the Internet, the server has only its own bounds against a stranger’s connections.

Only turn on `--trust-proxy` behind a proxy that is the only one to reach the server: otherwise a client would choose the address the rate limit counts.

## The defenses in place

- Every route asks for a session, except `/healthz`, enrollment by a token, the two steps of the signed challenge, the page of an invitation link and the new device’s side of pairing by a short code.
- A rate limit per address (30 requests a second, 120 at once) and per device (20 a second, 80 at once). An IPv6 address counts by its /64 prefix. Beyond that: `429` and `Retry-After`.
- Bounded sizes everywhere: 1 MiB per stream entry, 25 MiB per file, 2 GiB per team, 500 devices and 10,000 projects per team, 4 live connections per device, 64 KiB of headers read within 15 seconds.
- **Timeouts**: a body comes whole within 30 seconds, plus the time of its length at 64 KiB a second (about 7 minutes for a 25 MiB file), else `408` and the connection closes; a connection where nothing passes for 60 seconds closes.
- **A capped number of connections**: 8,192 open at once, and 512 from one address (an IPv6 address by its /64). Beyond that, a new connection is closed at once, and counted in the metrics. Behind a proxy (`--trust-proxy`), only the overall cap holds, since every connection comes from the proxy.
- **Sign-ins per device**: at most two challenges waiting per device (a new one takes the place of the oldest), 1,024 per team, eight sessions open per device. A device, or a team, that asks for them without end does not stop the other teams from signing in.
- **Pairing by a short code**: a slot among 33 million (the first 5 characters of the 10-character code), a rate limit per address to read a slot and make its try (10 at once, then one every 5 seconds), and the answer is taken only with the token the try returns.

## Back up and restore

Back up the database and the files together:

- with SQLite and the disk: the whole `--data` folder (the compose file’s `team-data` volume, `/var/lib/escouade-team-server` with systemd);
- with PostgreSQL: the database, with its own tools;
- with S3: the bucket.

For a consistent copy of SQLite, stop the server, copy the folder (with `team.db-wal` if it is there), then start it again. To restore, stop the server, put the folder back, start it again.

A backup holds only encrypted bytes and the metadata listed in [the security officer’s guide](team/security#what-the-server-sees): it is not very sensitive, and it is useless without the members’ keys, which never leave their devices.

> [!WARNING]
> Each device remembers what it already read of the team. A backup older than what the members read shows them a rollback: their app says “The server went back on what this device had already read.” and stops reading the team. So restore the most recent backup, and what members wrote since is lost for the server.

## Recover a team

If every administrator of a team loses their devices, its owner keeps the 24-word recovery key. You, the host, give them a token:

```sh
escouade-team-server recovery-token --team <id> --data /var/lib/escouade-team-server
```

The team’s id (32 hexadecimal digits) is shown in Escouade when the team is created (“Team id”). It is also the `id` of the `team` key in the `.escouade.yml` of a shared project. The token enrolls one device as an administrator of the server; it gives no key: the 24 words give them. The holder types them in “Recover a team”, with the team’s six words from the same sheet, the server’s address and the token.

With Docker: `docker compose run --rm team-server recovery-token --team <id>`.

## Unfreeze a team or a project

The server keeps the first commit of an epoch without being able to read it. If that commit does not open on the devices (arbitrary bytes, or a commit against the team’s rules), the team, or the project, is frozen: the members’ apps say they no longer read the team, and the administrator can neither remove the member at fault nor change the keys. When an administrator tells you so, with the number of the entry at fault, remove it:

```sh
escouade-team-server drop-entry --team <id> --stream team --seq <n> --data /var/lib/escouade-team-server
```

For a project’s stream: `--project <project id>` instead of `--stream team`; for one of the team’s own streams, its name (`--stream escouade/setting`). The command shows the entry (its kind, its epoch, the device that wrote it, its date, its size, its digest) and asks you to type `yes`; `--yes` skips the question, `--by <name>` says who removes it (the account’s name otherwise). Without `--team`, it does nothing. With Docker: `docker compose run --rm team-server drop-entry --team <id> --stream team --seq <n>`.

- **A commit must be the last of its stream**: its epoch is free again, and the administrator can remove the member or change the keys. If several unreadable commits follow each other, remove them from the newest to the oldest.
- **The audit** stays in the database (table `dropped_entries`): who, when, which stream, which number, the digest of the entry removed, never its content. `drop-entry --team <id> --list` reads it again. The server’s log keeps a single line of it, without any id.
- **The devices see the hole** and read on; the administrators see it at the top of Members, in the team’s window (“Entries the server’s operator removed”).

> [!WARNING]
> Only remove the entry that blocks. Removing a commit that devices read shows them a fork; removing a valid operation of a project makes the next ones of its device refused; removing an administrator’s entry (the list of projects, the enforced settings, the private store) erases it for everyone. The command neither reads an entry nor brings one back: the server only holds encrypted bytes.

## Update

1. Back up the database and the files.
2. Get the new version: `docker compose pull` (the tag of `ESCOUADE_TEAM_TAG`), “Redeploy” in Coolify, or the new version’s archive (check its SHA-256).
3. Restart: `docker compose up -d`, or replace the binary and `sudo systemctl restart escouade-team-server`.

Sessions and live connections are held in memory: on restart, the members’ apps reconnect and sign a new session on their own.

**The version handshake.** The app and the server don’t compare their version numbers but that of their protocol (`Escouade-Protocol`, `1` today): as long as it doesn’t change, an app and a server of different versions talk, either way round. Each also states the oldest protocol it still speaks (`Escouade-Protocol-Min`):

- a newer app speaks to the server in the server’s protocol, as long as it still speaks it; a feature the server doesn’t have yet says it waits for the server’s update;
- an app older than what the server serves is refused, and tells its user to update Escouade;
- an app that no longer speaks the server’s protocol says the team server is too old and its administrator must update it.

So the server doesn’t have to follow every version of the app: update it when a new feature needs it.

## Monitor

- **`/healthz`** answers `200` and `ok` when the database answers, `503` and `base unavailable` otherwise. It does without the version handshake: a probe reaches it with no header.
- **Prometheus metrics**, on `/metrics` at the `--metrics-listen` address only, never at the exposed address: requests by method, route template and status, refused sign-ins and sessions, connections closed at once for want of room, rate-limit refusals, entries and files written and their bytes, commits refused because their epoch was taken, frames sent live, the numbers of teams, devices and revoked devices, live connections. No team, project or device id.
- **The log** goes to standard error (`journalctl -u escouade-team-server`, `docker compose logs team-server`), at the `RUST_LOG` level. One line per request: the method, the route template (`/v1/projects/{project}/stream`), the status and the duration. Never an id, an IP address, a token or content. Your reverse proxy’s log, on the other hand, keeps the clients’ addresses: set how long it keeps them.

## What is not there yet

- The team creation link printed by `init`: today, the token is pasted into Escouade (coming).
- The owner and reader roles on the server, which knows only administrator and member (coming).
- Per-project rights on the server: it serves a project to every device of the team, and only encryption protects a project kept to a few members (coming).
- Several servers on one database: sessions, challenges, rate limits and the broadcast are in memory, one process serves.

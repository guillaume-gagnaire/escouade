# Deploying escouade-server

Escouade's server mode: its core without a window, on a machine with no desktop, driven from Escouade on your computer.
The user's guide is the site's page, [Server mode](https://escouade.dev/en/docs/server/) (in French at `/docs/server/`).

| File | What it is |
|---|---|
| `Dockerfile` | The image `ghcr.io/guillaume-gagnaire/escouade/escouade-server` (linux/amd64, linux/arm64), built from the archives of a release |
| `docker-compose.yml` | An example: the port on `127.0.0.1` of the host alone, read-only, no capability, the advised limits |
| `coolify/docker-compose.yml` | The same as Coolify takes it; a domain behind its proxy, in TLS, commented out. Its step by step: [On Coolify](https://escouade.dev/en/docs/server/#on-coolify) |
| `install.sh` | systemd without Docker: the archive checked (SHA-256, signature), a service of the user or of the system, idempotent, `--browser` / `--no-browser`, `--archive <file>`, `--uninstall [--purge]` |

What none of them does: publish the API without TLS on the Internet. By default the API listens on `127.0.0.1` (of the
container, in Docker); the examples publish it on `127.0.0.1` of the host, for an SSH tunnel:

```sh
ssh -N -L 46480:127.0.0.1:46480 <the server>
```

With the image, `escouade-server` is in the container, not on the host: the tunnel needs an SSH account on the host,
best one of the tunnel alone, whose key opens that port and nothing else (in `authorized_keys`:
`restrict,port-forwarding,permitopen="127.0.0.1:46480",command="/usr/sbin/nologin" <public key>`, its shell
`/usr/sbin/nologin`). The client finds no `escouade-server status --json` on such a host and takes the port
(`src-tauri/src/servers_tests.rs`, the restricted account behind `tests/fixtures/fake-ssh.mjs`); the pairing code is
asked for in the container (`docker exec escouade escouade-server pair`, or the resource's terminal on Coolify), and the
harnesses install from Escouade (Settings › Accounts and harnesses, « Install »), that terminal as the fallback. The site's page [SSH access to the host](https://escouade.dev/en/docs/server/#ssh-access-to-the-host)
says the whole of it.

Everything is in the volume (`/data`): a restart, a redeploy and a new image keep it; `docker volume rm`, or deleting a
Coolify resource with its volumes, erases it.

## https: the server's own certificate (EX-0)

Escouade reaches a server in https alone (http to `127.0.0.1` or `localhost` only). `escouade-server` chooses at its start:

| Case | What it serves |
|---|---|
| a Unix socket, or `--listen` on the loopback (the default) | http, to this machine alone (the SSH tunnel's end) |
| `--behind-proxy` (`ESCOUADE_SERVER_BEHIND_PROXY=1`), or a TLS proxy named by `--allow-host` / `--trust-proxy` | http for what holds TLS in front: the **proxy mode**. Both examples set it (the SSH tunnel or Coolify's proxy) |
| `--tls-cert` and `--tls-key` (`ESCOUADE_SERVER_TLS_CERT`, `ESCOUADE_SERVER_TLS_KEY`, PEM) | that certificate; a server that held its own passes to it by a statement its own key signs, then erases that key |
| else (`--listen 0.0.0.0` alone) | **its own certificate** |

**Its own certificate** is drawn at the first start in the data folder's `tls/` (`/data/.escouade/tls` in the image):
ECDSA P-256, self-signed by rcgen, 20 years, named `escouade-server <id>`, for the names of `ESCOUADE_TLS_NAMES`
(names and addresses, comma or space separated) or else the machine's name, `localhost`, the loopback and its outbound
addresses. Its **fingerprint** (SHA-256 of its public key, and a short form of 16 characters) is written in the log at
each start. `tls/key.pem` **never leaves**: no command of the API gives it, and `escouade-server backup` leaves it out
(a server restored draws a new one; its devices add it again). Escouade pins it on a proof of that fingerprint (the claim
line of the log, the MAC of `ESCOUADE_CLAIM_KEY`, or the fingerprint pasted) and sends nothing secret before. A paired
computer renews it (`rotateCertificate`): the new pair is signed by the old key, which is erased, and
`/.well-known/escouade` publishes the chain, which Escouade follows without asking. A certificate changed without that
signature is refused.

## Taking a new server without a console (EX-2)

`escouade-server pair` is no longer needed for the first device. « Ajouter un serveur » (Add a server) in Escouade gives
two lines to put in the deployment's environment (Coolify's Environment Variables, `environment:` of Compose,
`docker run -e`, or `sh install.sh --owner` for systemd):

| Variable | What it is |
|---|---|
| `ESCOUADE_OWNER` (`--owner`) | `escouade-owner:ed25519:…`, the public key of the computer that takes the server: it alone may, by a signed challenge bound to the address, the server's id and its certificate. Not a secret |
| `ESCOUADE_CLAIM_KEY` | 32 bytes (hex or base64) that prove the server's own certificate to that computer (an HMAC of its fingerprint) before it pins it; forgotten by Escouade after the claim |

Without `ESCOUADE_OWNER`, the log says at each start, while no device is paired, a line
`Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P` (the code, then the short fingerprint of the server's own
certificate): pasted whole in Escouade, the fingerprint is checked before the code leaves. One try a minute, a pause of
15 minutes after 5 wrong ones. Once a device is paired, the server is taken: the next devices pair by a code, whose
QR and line carry the same short fingerprint.

## Building the image here

From the archive of `scripts/server-package.sh` (or a release's), in a folder of its own. The program carries the page of
the browser's client, built before it (`server-package.sh` refuses a program without it):

```sh
npm ci && npm run build:web
(cd src-tauri && ESCOUADE_WEB_DIST=dist-web cargo build --release --package escouade --bin escouade-server --no-default-features)
sh scripts/server-package.sh src-tauri/target/release/escouade-server 2.3.0 x64 dist <seed folder>
docker build -f deploy/Dockerfile --build-arg VERSION=2.3.0 -t escouade-server:2.3.0 dist
sh scripts/server-image-test.sh escouade-server:2.3.0 --harness
```

`scripts/server-coolify-check.sh <image> [<port>]` runs it as Coolify does (the options of `coolify/docker-compose.yml`),
without a domain (https by its own certificate, on `127.0.0.1:<port>` of the host) then behind a proxy (a Caddy in TLS
on `<port>+1`), and tries from the host, as Escouade does and without a console, each gesture of an execution server
the app holds: the claim by `ESCOUADE_OWNER`, the devices, the overview and the log, an agent in a worktree, the
harnesses, the gate and its `extra_hosts`, a backup, « Renouveler le certificat » (Renew the certificate), a restart.
Podman by default (`DOCKER=docker` else; build with `--format docker` for its `HEALTHCHECK`). `docs/REMOTE.md` (EX-5)
says what each line checks.

`scripts/server-release.sh` is the Release's part for one architecture (archive, signature checked, image pushed by
its digest), and runs the same way as a dry run with a key of your own and without `PUSH=1`.
`scripts/server-install-test.sh` tries `install.sh` on a machine with systemd (the CI's runner, or a container of
`debian:trixie` with systemd).

The browser's client is off in the examples: `ESCOUADE_SERVER_BROWSER=1` (or `escouade-server --browser`) serves the
interface on the API's port, through an SSH tunnel on an uncommon local port (`ssh -N -L 47823:127.0.0.1:46480 <server>`,
then `http://127.0.0.1:47823`) or behind a TLS proxy named by `ESCOUADE_SERVER_ALLOW_HOSTS` (`https://<name>` alone).
`sh install.sh --browser` writes it in the unit, kept by the next runs until `--no-browser`. Keep that local port to
Escouade alone: another program served on it, before or after, acts as that browser as long as one of its pages stays
open or cached; after lending it, « Oublier ce serveur » (Forget this server) in the page, then pair again.

## A server built from the sources

`install.sh --archive <file>` installs a local archive (the one `server-package.sh` makes above) instead of downloading
one. Its SHA-256 (`<file>.sha256`) and its signature (`<file>.sig`, the updater's format: the minisign signature in
base64) beside it are checked as a download's, by the key of Escouade's updater; without them it is refused.
`--insecure-unsigned` skips the signature, says so loudly, and is for a trial only: nothing then proves where the
program comes from, and it runs with the accounts signed in on the server.

## What systemd starts again

The units of `install.sh` have `Restart=always` and `RestartPreventExitStatus=2 3`: a failure (exit code 1, a crash) and
the stop of an update are started again; invalid arguments or configuration (2, a socket refused by its folder too) and a data folder
or a socket held by another server (3) are not, since starting again would change nothing. `escouade-server --help` lists these codes; `install.sh`
says at once which one stopped the service.

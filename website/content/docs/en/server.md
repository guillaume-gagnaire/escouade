# The execution server

Run your agents around the clock on a server, a VPS or a container, and drive them from your computer: installing it without a console, claiming it from Escouade, its https address, backups, updates and what it keeps.

> [!WARNING]
> The execution server is a preview of 2.3, published with its betas. To share a Kanban with your team, you need the other kind of server: [the team server](team/install).

## What the server does

`escouade-server` is Escouade’s core without a window: the projects, the agents and their harnesses, the worktrees, the board and the autopilot, the terminals, the MCP server. It runs on the server, and Escouade on your computer is only a view of it: closing the client, shutting down the computer or losing the network touches no agent.

Escouade reaches it by its **https** address, and by it alone: a domain behind a TLS proxy, or the certificate the server draws itself on an internal network (see [Connect from your computer](#connect-from-your-computer)). SSH no longer serves to reach or install a server. It exists for Linux x64 and arm64.

## Install without a console

Three ways, and none needs a terminal once deployed:

- **Coolify**, the shortest: Settings › Servers › “Install a server”. Escouade creates the resource, deploys it and claims the server (see [On Coolify](#on-coolify)).
- **Docker or Compose**: the image, with a line Escouade gives you (see [With Docker](#with-docker)).
- **systemd**, without Docker: `install.sh`, with the same line (see [Without Docker](#without-docker-with-systemd)).

A new server has no owner. The first computer that proves it may becomes one: this is **the claim**.

1. In Settings › Servers › “Install a server”, “No Coolify?” gives two lines to paste into the deployment’s environment variables, before you start it:
   - `ESCOUADE_OWNER`, your computer’s public key. It is not secret: only the computer that holds the private key can claim the server.
   - `ESCOUADE_CLAIM_KEY`, which proves the server’s own certificate to your computer. It only serves without a domain, and it is a secret until the claim.
2. Once the server runs, give its address in “Add a server”, then “Claim the server” and “Open the space”.

**Without these lines**, the server’s log carries at each start, as long as nobody claimed it, a line “Claim code: …”. Paste it whole into Escouade: it holds the code and the certificate’s fingerprint, checked before the code leaves. One try a minute, and a 15-minute pause after five wrong codes.

## With Docker

The image `ghcr.io/guillaume-gagnaire/escouade/escouade-server` (linux/amd64 and linux/arm64) is ready to use. On the server, with your domain and the `ESCOUADE_OWNER` line Escouade gives you:

```sh
docker volume create escouade-data
docker run -d --name escouade --restart unless-stopped --stop-timeout 60 \
  -e ESCOUADE_SERVER_LISTEN=0.0.0.0 -p 127.0.0.1:46480:46480 \
  -e ESCOUADE_SERVER_BEHIND_PROXY=1 -e ESCOUADE_SERVER_ALLOW_HOSTS=escouade.example.org \
  -e ESCOUADE_OWNER=’escouade-owner:ed25519:…’ \
  -v escouade-data:/data --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges \
  ghcr.io/guillaume-gagnaire/escouade/escouade-server:2.3
```

The machine’s TLS proxy (Caddy, nginx) carries the domain and passes it to `127.0.0.1:46480`: see [A TLS proxy in front](#a-tls-proxy-in-front). Then, in Escouade, “Add a server”, `https://escouade.example.org`, “Claim the server”. During the beta, take the `:beta` tag instead of `:2.3`, which names the stable versions alone.

- **What it holds.** A slim Debian 13, `escouade-server` and the seed of its plugins, `git`, `openssh-client`, `curl`, `tini` (which reaps the harnesses’ orphaned processes), Node.js and npm (for the harnesses installed with `npm install -g`). It weighs 427 MB uncompressed, about 150 MB to download. No harness and no account: you install the harnesses and sign their accounts in from Escouade (see [The harnesses on the server](#the-harnesses-on-the-server)).
- **A user without privileges.** It runs as `escouade` (uid 10001), with no root and no sudo, a read-only filesystem (`--read-only`) and no capability at all (`--cap-drop ALL`).
- **Everything in `/data`.** `HOME` is `/data`: Escouade’s data (`/data/.escouade`), your projects and their worktrees (clone them into `/data/projects`), the harnesses and their sign-ins (`/data/.local`, `/data/.npm-global`, `/data/.claude`…). Nothing is written anywhere else, except `/tmp`, in memory.
- **Nothing exposed by default.** Without `ESCOUADE_SERVER_LISTEN`, the API listens on the container’s `127.0.0.1` alone: even a published port does not reach it. `ESCOUADE_SERVER_LISTEN=0.0.0.0` opens it to the container’s network, for the port published on the host’s `127.0.0.1` only. The API is then **in clear** there (HTTP and WebSocket without TLS): any other container of that network (on Coolify, the other resources of the same network) reaches it and may try pairing codes. TLS is that of the proxy in front (Coolify’s Traefik, Caddy): never a port in clear published on a public address. Without `ESCOUADE_SERVER_BEHIND_PROXY` or a declared domain, the server serves https itself, by [its own certificate](#without-a-domain-the-server-s-certificate).
- **Its health.** Its `HEALTHCHECK` runs `escouade-server health`, which checks that the server runs and writes its status. `docker ps` says “healthy”.
- **Its stop.** `docker stop` sends SIGTERM: the turns under way are cut cleanly, the state is written, and each agent resumes its session at the next start. Give it time (`--stop-timeout 60`).
- **At its first start**, without `ESCOUADE_OWNER`, the log (`docker logs escouade`) carries the claim code. Once the server is claimed, it carries none.

A volume mounted from a folder of the host (`-v /srv/escouade:/data`) must belong to uid 10001: `sudo chown 10001:10001 /srv/escouade`.

## With Docker Compose

The repository gives an example, `deploy/docker-compose.yml`: the port published on the host’s `127.0.0.1` only, for the machine’s TLS proxy, a read-only filesystem, no capability, the advised limits. Before starting it, uncomment and fill `ESCOUADE_SERVER_ALLOW_HOSTS` (your domain) and `ESCOUADE_OWNER` (Escouade’s line).

```sh
curl -fsSLO https://raw.githubusercontent.com/guillaume-gagnaire/escouade/main/deploy/docker-compose.yml
docker compose up -d
```

Then, in Escouade: “Add a server”, your domain, “Claim the server”.

## On Coolify

The simplest is to let Escouade do it, through Coolify’s API:

1. In Coolify, “Keys & Tokens” › “API tokens”: create a token with the `read`, `write` and `deploy` rights (and `read:sensitive` to read the log of a failure here).
2. In Escouade, Settings › Servers › “Install a server”, then “Execution server”. Give Coolify’s address, the token, and the server’s domain. Without a domain, the server serves https by its own certificate, on a port of the machine.
3. Escouade creates the resource, deploys it, waits for it to answer and claims the server. “Open the space” takes you there. The token goes through this computer’s keychain, and “Forget Coolify’s token once the server is installed”, checked beforehand, erases it from there at the end.

### Create the resource yourself

Without giving Escouade a token, with the repository’s Compose file, `deploy/coolify/docker-compose.yml`:

1. In Coolify, your project › “+ New” › “Docker Compose Empty”, and paste the file. During the beta, replace the image’s tag, `:2.3`, with `:beta`: `2.3` names the stable versions of 2.3 alone. Take the same version as your computer.
2. Check the domain of the `escouade` service (“Domains”, to the port 46480): Coolify makes one, behind its Traefik, in TLS. No port is published.
3. In “Environment Variables”, put into `ESCOUADE_OWNER` the line Escouade gives.
4. “Deploy”. Once the container is “Healthy”: in Escouade, “Add a server”, the domain, “Claim the server”, “Open the space”. Without `ESCOUADE_OWNER`, the claim code is in “Logs”.

The domain puts the API on the Internet: read [its risks](#a-tls-proxy-in-front), and declare Coolify’s proxy in `ESCOUADE_SERVER_TRUST_PROXIES`.

### Install the harnesses

1. In Escouade, on the server’s space: Settings › Accounts and harnesses. For a harness that is not found, the page shows the install command for the server’s system; “Install” runs it in the container, after your confirmation, as the `escouade` user (see [The harnesses on the server](#the-harnesses-on-the-server)). Claude Code goes into `/data/.local/bin`, npm’s harnesses into `/data/.npm-global`: in the volume.
2. Then “Add an account…” on that harness. The sign-in opens in your computer’s browser, and the account stays on the server, in `/data`.

The fallback, if the button fails: Coolify › the resource › Terminal, `escouade` container, then the command the page shows (for Claude Code, `curl -fsSL https://claude.ai/install.sh | bash`; for the others, `npm install -g` and their package: `@openai/codex`, `@github/copilot`, `@google/gemini-cli`, `opencode-ai`). Escouade finds the harness with no other setting.

### What survives a restart

- **What survives: the whole `escouade-data` volume**, mounted on `/data`. Escouade’s state, the paired devices, the projects and their worktrees, the harnesses and their signed-in accounts. It holds through a restart (“Restart”), a “Redeploy” and a new image.
- **What is lost: `/tmp`**, in memory. The agents in the middle of a turn are cut; their conversations are kept, and each resumes its session at the next start.
- **What erases everything**: deleting the resource in Coolify with the deletion of its volumes checked, or `docker volume rm` of the volume. Nothing else empties it.
- **Back it up**: Coolify does not back this volume up by itself. From your computer, without stopping the resource: Settings › General of the server’s space › “Back up…” (see [Back up](#back-up)). The archive reaches your computer encrypted; nothing of it stays on the server.

### Update on Coolify

The image does not replace itself: when a new one is out, Escouade says so in the space’s Settings › General, and on the server’s screen if your computer already moved to the new version. To take it: in Coolify, the resource › **Advanced › Pull Latest Images & Restart**. Coolify pulls the image of the Compose file’s tag and makes the container again on the same volume; the agents resume their sessions. A plain “Restart” or “Redeploy” does not pull the image. The `2.3` tag follows the stable fixes of 2.3, `beta` the last beta; an exact version does not move: change it in the Compose file to take another. Your computer and the server must have the same version (see [Update](#update)).

### When it does not work

- **“… does not answer”**. The container is stopped or not “Healthy” yet, or the domain doesn’t lead to the machine: look at its state and its “Logs” in Coolify.
- **“… answers, but it is not an Escouade server”**. The domain leads to another resource, or not to the port `46480`: check the service’s “Domains” field.
- **“The certificate of … is not valid”**. Traefik doesn’t have its certificate yet, or the domain doesn’t point to it. Wait a minute, then “Try again”. Escouade never goes past it.
- **“This server waits for another computer’s key”**. `ESCOUADE_OWNER` holds another computer’s key: claim the server from it, or replace the line with this computer’s and redeploy.
- **“This server has an owner already”**. It is claimed: pair this computer with a code (see [Pairing](#pairing)).
- **“That code has expired”**, **“That code is wrong”**, **“Too many wrong tries”**. Ask for a new code and paste it within 10 minutes: from a computer already paired, Settings › Devices › “Create a code”.
- **“… runs another version of Escouade”**. The computer and the image must have the same: update the side the screen says (for the server, [a new image](#update-on-coolify)).

## Without Docker, with systemd

`install.sh` puts the program and a systemd service in place, on Linux x64 or arm64 with systemd (Debian 12, Ubuntu 22.04 and newer).

```sh
curl -fsSLO https://github.com/guillaume-gagnaire/escouade/releases/latest/download/install.sh
less install.sh
sh install.sh --owner ’escouade-owner:ed25519:…’
```

The line of `--owner` is the one Escouade gives (“No Coolify?”). Without it, the claim code is in the service’s log (`journalctl --user -u escouade-server`). The server then needs an https address: [a TLS proxy in front](#a-tls-proxy-in-front), or [its own certificate](#without-a-domain-the-server-s-certificate).

- **What it checks.** It downloads the release’s archive for your machine, checks its SHA-256 and its signature, made by the same key as the app’s updates (with `minisign` if it is there, else `openssl`). An archive whose signature does not hold is refused, and nothing is changed.
- **A service of your user** by default (`systemctl --user`): the program in `~/.local/share/escouade-server`, a link in `~/.local/bin`, the service in `~/.config/systemd/user`. It turns on `loginctl enable-linger`, so that the service also runs with no session open.
- **A service of the system** with `sudo sh install.sh --system`: it creates the user `escouade` (home `/var/lib/escouade`) if it does not exist, and the service runs as it. `--user <name>` picks another user.
- **On a Unix socket**, by default: `$XDG_RUNTIME_DIR/escouade/server.sock` for your user’s service (`%t/escouade/server.sock` in the unit), `/run/escouade-server/server.sock` for the system’s. The socket is `0600`, in a `0700` folder that is the service user’s alone: the other accounts of the machine don’t reach the API, and can’t take its place while it restarts. A TLS proxy of the machine can reach it if it runs as that account; otherwise, give it a port.
- **On a port**, with `--port 46480` (or another): the API listens on `127.0.0.1` at that port. This is the usual case, for a TLS proxy in front of the server. `--socket` puts it back on the socket.
- **Run again**, it changes only what differs (another version, another service); at the same version, the server is not restarted. It keeps how the service there listens (the socket or the port), says so, and changes it only with `--socket` or `--port`. `--version X.Y.Z` targets a given version.
- **The browser client**: `sh install.sh --browser` writes `ESCOUADE_SERVER_BROWSER=1` into the service, which then serves the interface where the API listens (its socket or its port). Run again without it, it keeps it and says so; `--no-browser` turns it off. At the end, it says the address to open in a browser of your computer, on an uncommon local port, `http://127.0.0.1:47823/`, and the tunnel to open by hand for it (`ssh -N -L 47823:<the socket> <your server>`, or the service’s port with `--port`). Keep that port to Escouade alone: see [the browser client](browser-client#opening-the-page-through-the-tunnel).
- **A local archive**: `sh install.sh --archive escouade-server-2.3.0-linux-x64.tar.gz` installs an archive built from the sources (`scripts/server-package.sh`) or downloaded separately, instead of downloading one. Its SHA-256 (`<archive>.sha256`) and its signature (`<archive>.sig`), next to it, are checked the same way; without them, it is refused. `--insecure-unsigned` skips the signature, says so in big letters, and is for a trial only: nothing then proves where the program comes from, and it runs with the accounts signed in on the server.
- **What systemd restarts**: a failure (code 1, a crash) and the stop of an update, always. A server that cannot start, never: invalid arguments or configuration (code 2), a data folder or a socket already held by another server (code 3). The service then stops (`RestartPreventExitStatus=2 3`), and `install.sh` says which.
- **To uninstall**: `sh install.sh --uninstall` removes the service and the program, and keeps the data. `--uninstall --purge` also removes `~/.escouade`; with `--system`, the user `escouade` and its whole home (the harnesses and their sign-ins included).

At the end, it says how to claim the server from Escouade. With `--system`, commands run as the service’s user: `sudo -u escouade -H escouade-server pair`. `escouade-server` refuses to run as root or as another account, and gives that command: its program belongs to the service’s account, which its agents may change.

## Pairing

The first computer claims the server; the next ones pair, with a code:

1. From a paired computer, the space’s Settings › Devices › “Create a code”, then “Create” to confirm. The code, like `8NUC-W6HS`, is good once and for 10 minutes; a wrong code does not void it. If the server serves its own certificate, its fingerprint is shown with the code.
2. On the other computer: “Add a server”, the https address, “Pair this computer”, then the code and a name for the device.

A computer then presents itself by its key, kept in its keychain: no token crosses the network. If no computer is paired any more, `escouade-server pair` on the server gives a code too (in Docker: `docker exec escouade escouade-server pair`).

A browser pairs the same way, in its page, with this code; it keeps a key of its own instead of a token (see [Pairing a browser](browser-client#pairing-a-browser)).

The same page lists the devices and removes one, once confirmed: its connections close within seconds.

## No terminal after the setup

Once the server is claimed, everything is done in Escouade, on the server’s space. Only a paired computer has access: never a phone. Each gesture that changes something asks for a confirmation and goes to the server’s log.

| In the terminal | In Escouade |
|---|---|
| `escouade-server pair` (another device) | Settings › Devices › “Create a code” |
| `escouade-server pair --qr` | Settings › Devices › “Pair a phone” |
| `escouade-server devices`, `devices revoke` | Settings › Devices, “Remove” |
| `escouade-server status`, `docker logs`, `journalctl` | Settings › General › “State of …” and “Log of …” |
| `curl … \| bash` for a harness | Settings › Accounts and harnesses › “Install” |
| `escouade-server update`, `config` | Settings › General › the server’s updates |
| `escouade-server phone` | Settings › Phone |
| `escouade-server connector pair`, `connectors` | Settings › Private network |
| `escouade-server team audit` | Project settings › Team |
| `docker stop`, then `tar -czf` of the volume | Settings › General › “Back up…” |
| `tar -xzf` into a new volume | Settings › General › “Restore a backup…”, on a new server |
| `escouade-server team pair` | Settings › General › “The team of …” › “Enter the team…” (see [Join a team](team/join#have-a-server-enter-as-a-machine-of-the-team)) |
| `escouade-server team overseer` | Settings › Overseer › “Team’s Overseer of …” |

Left outside Escouade: the deployment itself, except on Coolify; the new image, pulled on the host (Escouade tells you when it is out, with Coolify’s button or the command); the `extra_hosts` lines of `gate-hosts`.

Neither a pairing code nor a token is ever written to the log. The claim code is there, as long as the server has no owner.

## Connect from your computer

“Add a server”, in Settings › Servers, asks for the address alone (see [Add a server](connect-server)). It is in https, with no exception but `localhost`. Two ways to have one.

### A TLS proxy in front

The server is reached by a domain, behind a proxy that holds TLS (Coolify’s Traefik, Caddy, nginx). This is the usual case. The server knows it by `ESCOUADE_SERVER_BEHIND_PROXY=1` (or `--behind-proxy`). In a container, it listens on the container’s network (`ESCOUADE_SERVER_LISTEN=0.0.0.0`) and takes the domain’s name in the `Host` header (`ESCOUADE_SERVER_ALLOW_HOSTS=escouade.example.org`, or `--allow-host`); any other name is still refused. A request that gives `Host` or `Origin` twice, or whose full address names another host than its `Host`, is refused: the proxy and the server always read the same name.

Its risks: the API is then on the Internet. Anyone who reaches the domain may try to pair (a 40-bit code, good for 10 minutes, once, 120 tries read a minute at most) or to guess a token (256 bits); every try is in the log. A wrong code never cancels yours, and tries from the Internet never block the one you type on the server. Declare the proxy (`--trust-proxy <its address>`, or `ESCOUADE_SERVER_TRUST_PROXIES`): each client behind it then counts its failed tries apart, from the `X-Forwarded-For` header the proxy writes; otherwise they all count as one source. A flaw of the server would be exposed to everyone: keep this mode to a domain filtered by IP address on the proxy, or to a private network (Tailscale, WireGuard). Never without TLS: behind a proxy, the API is in clear. The browser client opens in `https://` behind this proxy too: see [Behind an HTTPS proxy](browser-client#behind-an-https-proxy), with a Caddy example.

### Without a domain, the server’s certificate

On an internal network or behind a VPN, the server can serve https itself. When it listens on another address than the loopback, with no proxy declared, it draws **a certificate of its own** at its first start, good for 20 years.

- **Set it up.** `ESCOUADE_SERVER_LISTEN=0.0.0.0`, and in `ESCOUADE_TLS_NAMES` the name or address you will type in Escouade (`escouade.internal`, `10.0.0.12`). In Compose, remove `ESCOUADE_SERVER_BEHIND_PROXY` and publish the port on the machine’s internal address, never on a public one. With systemd, install with `--port 46480`, then add these two variables with `systemctl --user edit escouade-server`.
- **Why Escouade accepts it.** Nobody signed this certificate. Escouade pins it after a proof: `ESCOUADE_CLAIM_KEY`, the claim line of the log, or the fingerprint shown with a pairing code. Without a proof, it sends nothing.
- **If it changes.** A certificate changed without the old one’s signature is refused. The space’s Settings › General › “Renew the certificate” draws a new one, which your other computers follow without doing anything.
- **Your own certificate** (a company authority’s): `--tls-cert` and `--tls-key`, in PEM. Escouade then checks it like any site’s, by the system’s authorities.

## The harnesses on the server

The agents use the harnesses installed on the server. In the server’s space, Settings › Accounts and harnesses shows, for a harness that is not found, its plugin’s install command for the **server’s system**, even when your computer runs Windows: for Claude Code on Linux, `curl -fsSL https://claude.ai/install.sh | bash`, which puts it in `~/.local/bin` (in Docker: `/data/.local/bin`, in the volume); Codex, Copilot CLI, Gemini CLI and OpenCode install with `npm install -g` (in Docker, into `/data/.npm-global`). They survive a new image.

The “Install” button, next to the command, runs it on the server. It asks first: the window shows the exact command, the server it runs on and the plugin that gives it (for a third-party plugin, the warning that the command comes from that plugin, not from Escouade). The command always comes from the plugin’s manifest, never from typed text. It runs in the home folder of the server’s account (`/data` in Docker, as the `escouade` user), never as root. Its output scrolls while it installs. When it ends, Escouade reads the harness again and shows its version and path; when it fails, it shows the exit code and the output. Each installation is written to `harness-installs.jsonl`, in the server’s data: when, which device, which command, which plugin, and how it ended. Only a computer can use it: a phone has no such button, and the server refuses it to a device paired as a phone.

Without the button, you can run the command yourself in a terminal of the server: in Docker, `docker exec -it -u escouade escouade bash`, then the command. A harness put in `~/.local/bin` or `~/.npm-global/bin` on the server is found with no setting.

Signing an account in starts from your computer, on the server’s space: Settings › Accounts and harnesses › “Add an account…”. The harness’s sign-in address opens in your browser, and the account stays on the server.

## SSH keys

To clone and push over SSH, the server needs keys of its own. In the server’s space, Settings › SSH keys manages them without a terminal. They live in `~/.ssh` of the server’s account (`/data/.ssh` in Docker, in the volume).

- **Generate a key**: ed25519, no passphrase, since the server uses it on its own. The page shows the public key, with a button to copy it and where to paste it: a GitHub repository’s “Deploy keys” (tick “Allow write access” to push), a GitLab project’s “Deploy keys”, or your account’s SSH keys. The private key never leaves the server: neither the page nor the API returns it.
- **Import a key**: paste an existing private key. It’s written 0600 and never read back. A key protected by a passphrase is refused, since nobody would type it.
- **Delete** a key, after a confirmation. A key a host of the config uses must be removed from it first.
- **Known hosts**: “Read its key” shows the host’s fingerprint before anything is written. For github.com and gitlab.com, the page compares it with the fingerprints they publish. Nothing is accepted until you click “Accept”. A host can be removed from the list.
- **Config by host**: a form (alias, host name, port, user, key, `ProxyJump` jump host). Escouade writes these hosts in a block of its own at the top of `~/.ssh/config`, between two markers, and never touches your own lines. The repository is then `git@<alias>:org/repo.git`.
- **A key’s name matters.** ssh only offers a host its default names (`id_ed25519`, `id_rsa`…) or the key the config names for it. The first key generated therefore takes `id_ed25519`. A key of another name is offered to no host: “Use for…” (github.com, gitlab.com, a known host) writes its block in the config in one click, and `git@github.com:org/repo.git` takes it with the same address.
- **Test** runs `ssh -v -T` from the server and says the result: “Connected as …”, “Unknown host”… A refusal says why: **no key offered** (the page shows the key to link and its “Use for {host}” button), or **key offered, refused by the host**, with its fingerprint: compare it with the key pasted at the host.
- **A refused clone** (“New project › Clone a repository”) with `Permission denied (publickey)` gives the same diagnosis, and “Open SSH keys” runs that test on the repository’s host.

**Git behind a VPN.** For a host in a project’s list of the [private network](private-network/introduction), the form offers “Through the private network”: it adds the line `ProxyCommand <escouade-server> via %h %p` to the host, which sends it through the connector’s gate. “Read its key” and “Test” then go through it too. The box is only offered while the gate runs.

Only a paired computer manages the keys: a phone doesn’t see them, and the server refuses it these commands. No MCP tool reads, creates or deletes a key. Each gesture is written to `ssh-keys.jsonl`, in the server’s data: when, which device, which name, which host, which fingerprint, never a key.

**The limit**: agents run as the same account as the server, and git needs these keys. So they can read them: no fence keeps them out of `~/.ssh`. Give each key as few rights as you can, one deploy key per repository rather than your account’s key.

## Send a project and its Kanban to your server

A project on your computer moves to the server in one gesture: right-click its name in the rail (or click its name in the title bar), then “Send to a server…”. The entry only shows once a server is paired.

- **The repository.** The server clones `origin` on your current branch, with its own keys. If it has no access, the screen says so and helps without a terminal: generate a key, copy its public key, open the keys page of GitHub, GitLab, Bitbucket or Codeberg, accept the host by its fingerprint, then “Try again”. A repository without `origin` goes as it is, as a git bundle, up to 60 MB.
- **What isn’t pushed.** Commits not yet pushed and changed files are flagged before the send, with “Push first”. Changed files stay on your computer.
- **The Kanban.** It goes over the connection to the server, never through files in the repository. Tick the columns that go: To do, In progress, To test, and Done if you like. Each ticket keeps its key, criteria, dependencies, images and attached files (above 20 MB, a file stays on the computer, and the screen says so). On the server, the tickets are yours: the autopilot and the agents start them like any other. A ticket “In progress” arrives stopped, and “Resume” starts it on the server; its agent stays on your computer.
- **Move or copy.** “Move” marks each ticket sent “On {server}” on your computer: it no longer starts there, and its menu offers “Take back here”. “Copy” leaves your Kanban as it is.
- **The project’s settings.** They follow: name, color, Kanban, worktrees, launch commands, harness… The screen says in one line what stays behind: the accounts, secrets such as `.env`, running agents and their conversations. Tickets shared through the repository or with the team also stay where they are.
- **Already on the server.** If the server already has the project, the screen shows “Already on {server}” and offers “Open it” or “Send the Kanban only”. A ticket already sent is never doubled.

Only a paired computer can send a project: the server refuses a phone. Each reception is written to `received-projects.jsonl`, in the server’s data. No MCP tool does it.

## Reach a private network

If your agents must reach a git, a package registry or an API that can only be seen inside a company’s network, behind its VPN, two ways: put the server in that network (see [Escouade in your company’s network](private-network/company-server)), or keep the server here and have the company install a connector, which opens an outbound connection to it and lets through only the hosts of its list (see [the connector](private-network/connector)). How to choose: [Reach a private network](private-network/introduction).

## What the server keeps

Everything Escouade keeps on a computer, it keeps on the server: the projects, the conversations, the board, the stats (see [Local data](data)). Two differences:

- **The accounts’ sign-ins live on the server.** The harnesses sign in there (Claude Code, Codex…) and keep their tokens there. The server’s security becomes your accounts’: its disk, its administration access, its backups.
- **The secrets are in a file.** A server has no keychain: the phones’ tokens, the keys of the integrations, of Cursor, of the online voices and of the plugins are in `~/.escouade/secrets.json`, readable by its owner alone (mode 0600, set back to 0600 at start if it is not).

## Back up

From your computer, without stopping the server or opening a terminal: on the server’s space, **Settings › General › “Back up…”**. Type a passphrase twice (12 characters at least), choose whether the projects go with it, then “Choose the file and back up” and where to save it on your computer.

- **What it keeps**: Escouade’s data (the state and its copies, the conversations, the paired devices, `secrets.json`, the plugins), the harnesses’ folders and their signed-in accounts (`.claude`, `.codex`, `.copilot`…), the server’s `.ssh` and git settings. With the box ticked, it also keeps the projects and their worktrees, with the work not pushed yet.
- **What it leaves out**: what is made again. `node_modules`, the folders marked with a `CACHEDIR.TAG` (cargo’s `target`…), Escouade’s caches and temporary folders, the installed harnesses (“Install” puts them back).
- **Consistent, with the server running**: the server saves its state first. It then reads each file whole, reads it again if it changes during the read, and has SQLite copy its SQLite databases. What an agent in a turn writes meanwhile may be caught halfway, as after a power cut. The screen warns before it starts, and says at the end which files were still changing.
- **Where it goes**: the archive goes through the space’s connection, in https, to your computer. Your computer encrypts it and writes it into the file you chose (`.escouade-backup`); nothing of it is written on the server.
- **Its encryption**: PBKDF2-HMAC-SHA256 (600,000 rounds) to derive the key from your passphrase, then ChaCha20-Poly1305 by blocks. A file cut short, changed or with its blocks moved does not open. The passphrase does not leave your computer and Escouade keeps it nowhere: without it, the backup does not open.
- **Who can start it**: a paired computer, never a phone. The server’s journal (`server-admin.jsonl` in its data) says who started it, when, and how many bytes went.

Without Escouade at hand, the same backup is made with the server stopped, on the host. That archive is not encrypted: encrypt it before it leaves the machine.

```sh
docker stop escouade
docker run --rm -v escouade-data:/data -v "$PWD":/backup debian:trixie-slim tar -czf /backup/escouade-data.tar.gz -C /data .
docker start escouade
```

### Restore

From your computer, without a terminal, on a **new server**: install it (Docker, Coolify or systemd), claim it, then, on its space, **Settings › General › “Restore a backup…”**. Type the passphrase, then “Choose the backup and restore” and pick the `.escouade-backup` file.

- **A new server only**: no project, no agent. A server in use is refused, and the screen says why: its state never mixes with the backup.
- **Your passphrase stays on your computer**: the backup is decrypted there, then goes up block by block through the space’s connection. A wrong passphrase is said before anything is sent.
- **The server checks everything before writing**: the names (nothing going up with `..`, no absolute path), the links (none leaves the server’s folder), the kinds of files, and the free space. A refused archive leaves nothing, and the screen says why.
- **It writes apart, then switches by restarting**: Docker, Coolify or systemd start it again by themselves. Its state of before is kept until it restarts well; if it doesn’t start, the next start puts it back as it was.
- **After**: your computer reconnects by itself. The screen says what was put back: the files, the projects, the harnesses’ folders and accounts. The harnesses’ programs come back with “Install”, in Settings › Accounts and harnesses.
- **Who can do it**: a paired computer, never a phone. The server’s journal keeps who did it, when, and each refusal.

**On the host, as a fallback.** Without Escouade at hand, or on a volume you want to fill yourself:

1. **Open the backup on your computer.** In Escouade, Settings › Servers › “Open a backup…”, or the same row in Settings › General of a server’s space. It takes the passphrase, the backup, then where to write the `.tar.gz` archive. A wrong passphrase or a damaged file writes nothing.
2. **Pour the archive into a new volume, with the container stopped.** On the host (for Coolify: create the resource, “Stop”, then find the volume’s name with `docker volume ls`):

   ```sh
   docker run --rm -v escouade-data:/data -v "$PWD":/backup debian:trixie-slim \
     tar -xzf /backup/escouade-work-2026-12-05.tar.gz -C /data --strip-components=1 --numeric-owner home
   ```

   With systemd, the service stopped, as the service’s user: `tar -xzf <archive> -C ~ --strip-components=1 home`.
3. **Start the server again.** It finds its state, its devices, its secrets, its accounts and its projects. The installed harnesses come back with “Install”, in Settings › Accounts and harnesses.

The archive keeps under `home/` what was in the server user’s home (`/data` in the image). A project kept elsewhere is under `outside/`, with its full path. The key of the server’s own certificate is never in a backup: a server made anew draws another, and you add it again on your computers.

## Update

The server updates **itself**. Shortly after it starts, then every 15 minutes, it looks for a version of its channel: stable, or beta when it was installed as a beta (`install.sh --version X.Y.Z-beta.N`) or put on beta. It downloads it, checks its signature as `escouade-server update` does, puts it in place, then restarts **at rest** only: no turn under way, no question waiting, no background task, no launch, no terminal used in the last 5 minutes. systemd starts it again on the new version. It never takes an older version than its own, and an archive whose signature does not hold changes nothing. Its log says each version found, checked, put in place and started again, and each refusal with its reason.

To turn it off or change the channel, on the server:

```sh
escouade-server config                      # what is set
escouade-server config automatic off        # it says the version found, putting nothing in place
escouade-server config channel beta         # or stable
```

From your computer, on the server’s space, **Settings › General** shows its version, the one it found and these two settings; “Update the server” asks it. A policy of your company or your team may impose either (`updates.automatic`, `updates.channel`), as for the app. Without systemd, the server puts nothing in place itself: it says the version and the command to run.

- **In Docker**, an update is a new image: `docker compose pull && docker compose up -d` in the Compose file’s folder (or `docker pull`, then the container made again on the same volume). On Coolify: Advanced › Pull Latest Images & Restart. The agents resume their sessions. `escouade-server update` refuses to run in the image, and the server never replaces anything there: it says that a new image exists, in its log and in your Settings, with that gesture.
- **With systemd, by hand**: `escouade-server update`. It reads the latest version (`--to X.Y.Z` for a given version, `--beta` for the higher of the beta and stable channels, `--check` to only say it), downloads the archive, checks its signature with the key of the app’s updates and that this signature names this very archive, then puts each file in place of the old one, kept as `.old`. It then waits for the server to be at rest (no turn under way, no question waiting, no background task, no terminal used in the last 5 minutes); in a terminal, it offers to restart right away, cutting the turns, and `--now` does so without waiting. systemd starts the server again on the new version. It never goes back to an older version than its own unless it is named: `--to X.Y.Z --downgrade`.

When your computer’s version and the server’s differ, the server refuses the connection and says which to update. When it is the server, the space says both versions and offers **“Update the server”**: once you confirm, your computer asks it with its key (a phone cannot), and the server moves to your version, then restarts at rest; your computer reconnects. In Docker, the screen gives the command to run on the host; on Coolify, its button.

## Advised limits

Measured on the image, on an x64 computer: the server at rest, its plugins loaded, takes about 235 MB and 106 tasks (processes and threads); an agent of the tests’ fake `claude` in the middle of a turn adds about 18 MB and 7. A real harness weighs more: count several hundred MB per working agent, plus what its commands start (builds, tests). The Compose example sets `mem_limit: 4g` and `pids_limit: 2048`: enough for a few agents at a time; raise them with the number of agents in parallel. On a server, the Kanban takes up to 64 tickets at once (16 on a computer); beyond 6, Settings › Kanban says what the server’s machine holds.

## Commands

| Command | What it does |
|---|---|
| `escouade-server` or `escouade-server run` | The server, until SIGTERM |
| `escouade-server pair` | A pairing code for a new device, when no paired computer can create it |
| `escouade-server devices` | The paired devices |
| `escouade-server devices revoke <id>` | Revokes a device |
| `escouade-server health` | Exit code 0 if the server runs and answers, 1 otherwise (the image’s `HEALTHCHECK`) |
| `escouade-server status` | What the server says of itself and where its API listens, its socket or its port (`--json` for a script) |
| `escouade-server update` | Puts the server at the latest signed version (`--to`, `--beta`, `--now`, `--check`) |
| `escouade-server config` | The automatic update and its channel (`automatic on` or `off`, `channel stable` or `beta`) |
| `escouade-server connector pair <name>` | A pairing code for a connector of the private network (see [the connector](private-network/connector)) |
| `escouade-server connectors` | The paired connectors, their state, and those removed (`remove <name>` removes one) |
| `escouade-server via <host> <port>` | The `ProxyCommand` of `ssh` through the agents’ gate |

Each option has its environment variable; the option wins over the variable.

| Option | Variable | Default |
|---|---|---|
| `--data-dir <folder>` | `ESCOUADE_SERVER_DATA` | `~/.escouade` |
| `--port <n>` | `ESCOUADE_SERVER_PORT` | `46480` |
| `--listen <address>` | `ESCOUADE_SERVER_LISTEN` | `127.0.0.1` |
| `--socket <path>` | `ESCOUADE_SERVER_SOCKET` | none (the service of `install.sh` gives it) |
| `--owner <line>` | `ESCOUADE_OWNER` | none: the claim code is in the log |
| none | `ESCOUADE_CLAIM_KEY` | none |
| `--behind-proxy` | `ESCOUADE_SERVER_BEHIND_PROXY` (`1`) | off |
| `--tls-cert <file>`, `--tls-key <file>` | `ESCOUADE_SERVER_TLS_CERT`, `ESCOUADE_SERVER_TLS_KEY` | the server’s own certificate |
| none | `ESCOUADE_TLS_NAMES` (separated by commas) | the machine’s names and addresses |
| `--allow-host <name>` | `ESCOUADE_SERVER_ALLOW_HOSTS` (names separated by commas) | none |
| `--trust-proxy <address>` | `ESCOUADE_SERVER_TRUST_PROXIES` (addresses separated by commas) | none |
| `--browser` | `ESCOUADE_SERVER_BROWSER` (`1`) | off |
| `--gate` | `ESCOUADE_SERVER_GATE` | off |
| `--connector-listen <address:port>` | `ESCOUADE_SERVER_CONNECTOR_LISTEN` | off |
| `--connector-cert <file>`, `--connector-key <file>` | `ESCOUADE_SERVER_CONNECTOR_CERT`, `ESCOUADE_SERVER_CONNECTOR_KEY` | none |
| `--connector-url <wss://…>` | `ESCOUADE_SERVER_CONNECTOR_URL` | made from the listening address |
| `--debug` | none | off |

`--listen` on another address than `127.0.0.1` warns in the log: that port must never be open to the Internet.

Its exit codes are stable, and `escouade-server --help` lists them: `0` done; `1` a failure, which systemd restarts; `2` invalid arguments or configuration (an unknown option, `--browser` on a program without its page), or a socket refused (its folder open to others, a link); `3` the data folder or the socket is held by another server. systemd restarts neither `2` nor `3`.

`--socket` replaces the port: `--socket` and `--port` (or `--listen`) exclude each other, and `--socket` is refused under Windows. The socket’s folder is made `0700`, refused if it is not yours or is open to others; each folder above it must be yours or root’s, and no one else may change it, but a sticky folder of root’s (`/tmp`). A lock holds the socket: a socket left by a killed server is replaced, a live one never (“another server listens on …”). The socket is `0600`, and removed at a clean stop.

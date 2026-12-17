# The browser client

Open Escouade in a browser, with nothing installed on this computer: your server serves the interface itself. How to turn it on, open the page behind an HTTPS proxy or through a tunnel, pair a browser, forget it, and what works differently than in the app.

> [!WARNING]
> The browser client is a preview of 2.3, like [the execution server](server).

## What it does

`escouade-server` can serve Escouade’s interface to a browser: the same as the app, with the server’s projects, agents, board, terminals, editor and Plugins view. It is for whoever cannot install Escouade: a locked-down work computer, a tablet, a Chromebook.

- **Off by default.** A server without it serves no page and accepts no web page: most servers, driven by the app or the phone, do not need it.
- **The page is inside the program.** Nothing is read from the disk: the page and the server always have the same version, and update together.
- **The core stays on the server.** Closing the tab, shutting this computer down or cutting the network touches no agent, as with the app.

The browser opens the server’s https address, behind [a proxy](#behind-an-https-proxy), as the app does. Without a domain, it goes through [an SSH tunnel opened by hand](#opening-the-page-through-the-tunnel); the app has none any more. The phone’s app without a store, at `/m/` of the same address, is described in [the mobile app](mobile-app#the-app-without-a-store-pwa).

## Turning it on

With `install.sh` (see [the systemd service](server#without-docker-with-systemd)):

```sh
sh install.sh --browser
```

The service keeps `ESCOUADE_SERVER_BROWSER=1` and serves the page where the API listens, its socket or its port. Run again without the option, it keeps it and says so; `sh install.sh --no-browser` turns it off. At the end, it says the address to open and the tunnel to start for it.

Elsewhere:

- **By hand**: `escouade-server --browser` (or `ESCOUADE_SERVER_BROWSER=1`).
- **In Docker, Compose or Coolify**: the variable `ESCOUADE_SERVER_BROWSER=1` in the container’s environment. The repository’s examples leave it off, in a comment.

An `escouade-server` built without the page (a development build) refuses `--browser`, says why and exits with code `2`, which systemd does not restart.

## Opening the page through the tunnel

For a server without a domain: nothing new is opened on it. On the computer where the browser runs, open the tunnel, leave it open, then open `http://127.0.0.1:47823/`. `47823` is the port of your computer that `install.sh` proposes: an uncommon one, that nothing else uses.

```sh
ssh -N -L 47823:/run/user/1000/escouade/server.sock <your server>   # on a socket (install.sh’s service)
ssh -N -L 47823:127.0.0.1:46480 <your server>                       # on a port (Docker, install.sh --port)
```

The socket’s path is the one `install.sh` says at the end, or `escouade-server status` on the server (`/run/escouade-server/server.sock` for the system’s service). `47823` is your computer’s port: if it is taken, take another just as uncommon, and the address to open changes with it.

> [!WARNING]
> Keep this port to Escouade alone. Another program served on this port, before or after (another tunnel, an agent’s development server), acts as this browser as long as one of its pages stays open or cached. The server cannot prevent it: a page kept open or cached does not contact it. If you lent it, use “Forget this server” (Settings › Servers), then pair again.

## Pairing a browser

The first time, the page shows “Pair this browser”:

1. From an already paired computer, the space’s Settings › Devices › “Create a code” gives one, good once and for 10 minutes. Without a paired computer, `escouade-server pair` on the server prints one too.
2. In the page, type this code and a name for this device (the browser’s is suggested), then “Pair”.
3. The server’s interface shows.

A refused code is said with its reason: no code waits, the code expired, it is not the right one, or too many wrong tries from this address (wait a minute). A refused pairing leaves nothing in the browser.

From then on, the page reconnects by itself: reloaded, reopened or after a cut of the tunnel (the band “Connection to the core lost · retrying…”, then the resume, with no line lost in the terminals). When the server moves to another version, the page reloads once to take the new one.

### What the browser keeps

- **A key, no token.** The browser makes a signing key (ECDSA P-256, through WebCrypto) that it keeps in IndexedDB without ever exposing it: the page uses it to answer the server’s challenge at each connection, but neither it, nor another page, nor an extension can read it or carry it elsewhere. A leak therefore lasts no longer than the open page.
- **Nothing else**: no token in `localStorage`, `sessionStorage`, a cookie or the address. The only memory of the session is the server version the page reloaded for.
- **One key per address.** The key is bound to the address where the browser was paired: `http://127.0.0.1:47823` and `http://localhost:47823`, or your proxy’s name, are three devices to pair separately.
- **A recent browser.** Without WebCrypto or IndexedDB (a page that is neither on `http://127.0.0.1`, nor on `http://localhost`, nor in https), the page does not pair and says so.

On the server, `escouade-server devices` names each browser as such, so you know which to remove: `Tablet  (Browser · Firefox · 127.0.0.1:47823)`.

## Forgetting this server, revoking

- **From the browser**: Settings › Servers › “This browser” › “Forget this server”, then confirm. The page closes its connection, has the server revoke the device, erases its key and goes back to pairing (“This server is forgotten”). If the server does not answer, the key is erased anyway, and the page says to revoke the device on the server.
- **From the server**: `escouade-server devices revoke <id>`, or the space’s Settings › Devices › “Remove” from a paired computer. The browser’s connection closes within seconds; the page erases its key and goes back to pairing, saying when the device was revoked, and from which device.

A lost browser or a lent computer is revoked from the server: without the page open, its key is of no use any more.

## Behind an HTTPS proxy

This is the advised access, and the only one for a device without `ssh` (a tablet, a locked-down computer). The server is reached by a domain, behind a proxy that holds TLS (Coolify’s Traefik, Caddy, nginx). The page of `https://<your domain>/` is accepted once the name is declared:

- **`--allow-host <your domain>`** (`ESCOUADE_SERVER_ALLOW_HOSTS`): the server accepts this name in `Host`, and the page of `https://<your domain>`;
- **`--trust-proxy <the proxy’s address>`** (`ESCOUADE_SERVER_TRUST_PROXIES`): each client behind the proxy counts its failed tries apart, from the `X-Forwarded-For` the proxy writes;
- **a port**, not the socket: `install.sh --port 46480`, or `ESCOUADE_SERVER_LISTEN=0.0.0.0` in a container (see [With Docker](server#with-docker)).

**Never `http://`**: the page of a declared name in `http://` is refused, with no fallback, as the proxy would pass the interface and the device’s proof in the clear. The proxy must keep the original name in `Host` and let the WebSocket through (`/remote`).

### An example with Caddy

Caddy on the server’s machine, which gets the certificate by itself, lets only your addresses in, and passes the rest to the API’s port:

```caddyfile
escouade.example.org {
	@me remote_ip 203.0.113.0/24
	handle @me {
		reverse_proxy 127.0.0.1:46480
	}
	respond 403
}
```

Then the service, on the port, with the name and the proxy declared:

```sh
sh install.sh --browser --port 46480
systemctl --user edit escouade-server
```

```ini
[Service]
Environment=ESCOUADE_SERVER_ALLOW_HOSTS=escouade.example.org
Environment=ESCOUADE_SERVER_TRUST_PROXIES=127.0.0.1
```

For the system’s service, `sudo systemctl edit escouade-server`. The file of `systemctl edit` survives a new installation. Restart the service (`systemctl --user restart escouade-server`), then open `https://escouade.example.org/` and pair the browser as above. On Coolify, the same variables go into the resource’s environment, with its domain (see [On Coolify](server#on-coolify)).

### Its risks

- **The API is on the Internet.** Anyone who reaches the domain may try to pair: a 40-bit code, good for 10 minutes, once, 120 tries read a minute at most, every try in the log. A wrong code never cancels yours.
- **A flaw of the server would be exposed to everyone.** Filter by IP address on the proxy (as the example does), or go through a private network (Tailscale, WireGuard).
- **The proxy sees everything in the clear**: it holds TLS. It never sees the device’s key, only its signatures, which are good for one connection only, from this address.
- **What a paired device can do**: everything a computer does, terminals included. Revoke a browser you no longer use.

## In the app, in the browser

The core, the agents and their files are on the server; you and your browser, here. The rule is the app’s on a server (see [Add a server](connect-server)): nothing the server sends opens or runs here without your gesture.

| What | In the app, on a server | In the browser |
|---|---|---|
| “New project” | “Clone a repository”, “A folder of the server” | The same; no folder of this computer |
| Attaching a file | A copy sent to the server | The browser’s picker, drag and drop or paste, then the same copy |
| Pasting an image | The computer’s clipboard | The paste, otherwise the browser’s clipboard, read at your gesture |
| A file from an agent | Copied into `Downloads/Escouade`, an image or a PDF opened | Downloaded by the browser, never opened; an image in the viewer, a PDF or a text in the editor |
| A program, a script or an HTML page | Never opened | “Download” alone, with the warning |
| A link | The computer’s browser | A new tab, without a `Referer` (`http`, `https`, `mailto`, `tel` only) |
| An agent’s test server | Not forwarded yet | Not forwarded: the `ssh -L` line of its port to copy, then “Open localhost:5173” |
| Notifications | The system’s | The browser’s, asked at your first click; none while the tab is looked at; what waits counted in the tab’s title |
| Signing in a harness account | The page on the computer; a return through `localhost` is not forwarded yet | The page in a tab; a return through `localhost` (Codex, Gemini) needs the `ssh -L` line of its port, otherwise the code is pasted in the terminal |
| Plugins and the store | The Plugins view | The same; “From a folder…” takes a folder of the server (see [installing a plugin](plugins/installer#in-the-browser-on-a-server)) |
| Voice | The computer’s | Absent, the microphone grayed out |
| Updates | The app’s and the server’s | The server’s only: the page reloads with it |
| The window | Its title bar, its zoom | The browser’s |

## What is missing

Settings › Servers › “What the browser doesn’t do” says it again in the page:

- **Voice**: the microphone, the transcription and the spoken voices are the app’s on a desktop computer.
- **The server’s ports** are not forwarded: for an agent’s test page, open a tunnel to its port (`ssh -N -L 5173:127.0.0.1:5173 <your server>`), then open it.
- **Account sign-ins that come back through `localhost`** need the same tunnel, on their port.
- **Updating from the page**: it is done on the server (automatic, or `escouade-server update`), and the page follows.
- **“Show in Explorer”**: the folders are the server’s, they open in the Files panel.
- **The plugins’ developer mode** (“Load a folder…”) and the store’s `escouade://` links stay with the app: on the store, “Copy the identifier”, then look it up in the Plugins view.

## Troubleshooting

- **The page does not answer at all** (“Connection reset”, `ERR_EMPTY_RESPONSE`): the tunnel is open, but the server does not serve the page. Turn it on (`sh install.sh --browser`); the server’s log says at startup when it is served.
- **“Unable to connect”**: the tunnel is not open, or it listens on another port. Start the `ssh -N -L` line again, and open the address of the same port.
- **“The server does not answer: check the tunnel, then try again.”**: the tunnel dropped during the pairing. Start it again.
- **The tunnel to the socket refuses** (“open failed: administratively prohibited”): the SSH server forbids forwarding to a socket. Move the service to a port (`sh install.sh --port 46480 --browser`) and open the tunnel to the port.
- **The local port is already taken** (“Address already in use”, “Permission denied”): VS Code Remote-SSH forwards by itself the ports it sees, and Windows reserves whole ranges (`netsh interface ipv4 show excludedportrange protocol=tcp`). Take another uncommon port.
- **The page asks for a code again**: it is open at another address than the pairing’s (`localhost` instead of `127.0.0.1`, another port), or the device was revoked, which it then says.
- **Behind the proxy, the page stays blank or the connection is refused**: the name is not in `ESCOUADE_SERVER_ALLOW_HOSTS`, the proxy changes the `Host`, does not pass the WebSocket, or the page is open in `http://`. The server’s log says each refusal and its reason.
- **“Too many wrong tries from this address”** behind a proxy for everyone at once: the proxy is not declared (`--trust-proxy`), and all its clients count as one.

# Add a server

Give your server’s https address: Escouade tells whether it carries your teams or your agents, and takes you to the right gesture. This page explains how to add an execution server, what the app says about the machine you are on, what happens when the connection drops, and how to remove it.

## Two kinds of servers

- **The team server** keeps the Kanban, docs and memory shared with your team. It starts no agent: see [Join a team](team/join).
- **The execution server** runs your agents while this computer is off. It is what this page is about; to install one, see [The execution server](server).

Both are added in the same place, by their address. A machine that carries both has two addresses.

Escouade connects over **https** alone, except to `localhost`, for a trial. SSH no longer serves to reach a server. Without Escouade on this computer (a locked-down computer, a tablet), the execution server can serve the interface to a browser: see [the browser client](browser-client).

## Add an execution server

1. Open Settings › Servers and choose “Add a server”. The entry is also in the logo’s menu, top left, then, once a server is known, at the foot of the title bar’s switcher and in the menu of the “+” of the projects bar.
2. **The address**: `escouade.example.org`, with its port if it has one (`10.0.0.12:46480`). “Continue”: Escouade asks the server what it is. Nothing secret leaves at that point.
3. **What comes next** depends on the server:
   - **new, installed with this computer’s key**: “This server is waiting for you”, then “Claim the server”;
   - **new, without an owner**: paste the line “Claim code: …” from its log;
   - **claimed already**: “Pair this computer”, with a code created on a paired computer (Settings › Devices › “Create a code”). If the server has its own certificate, also paste the certificate shown below the code: Escouade compares it before it sends the code.
4. Name the space (“Work”) and this computer, as the server will see it.
5. “Open the space”: the window moves to the server. Its projects, agents, accounts and settings are the server’s.

This computer then presents itself by its key, kept in its keychain; without a keychain (Linux), in a file only you can read. No token crosses the network.

> [!NOTE]
> A server you used to reach over SSH is marked “To add again” in Settings › Servers. Give it an https address (see [Connect from your computer](server#connect-from-your-computer)), add it by that address, then remove the old line. Its projects and agents have not moved.

## Knowing which machine you are on

Once a server is known, the machine shows wherever a mistake would cost:

- **The title bar**: the space’s plate and name before the project (“Work escouade.example.org / billing”), or “This computer”. In a narrow window, the address goes away, the name stays. A click on the machine opens the switcher to the other spaces (see [the spaces](spaces)).
- **The status bar**: “Work · https://escouade.example.org · 38 ms”, the round trip time.
- **The foot of the sidebar**: “Work:” before the project’s folder, a server icon instead of a folder.
- **A terminal**: “Work · escouade@vps.example.net” in its header.
- **“New project”**: “on Work · escouade.example.org”; the folders are the server’s, not this computer’s (see below).
- **A file an agent sends**: “sent from Work · copied to this computer in …”.
- **Secrets**: “Kept in a file on Work” wherever a key is given.
- **Notifications**: the space’s name first, “Work · billing · reminders”.

## What happens on the server, and what stays on this computer

On a server, the projects, the agents and their files are there; you, your browser, your microphone and your folders stay here. Nothing the server sends opens on this computer without your click.

- **A new project**: “Clone a repository” (the server clones with its own git keys), or “A folder of the server”: its folders, whether they are repositories and on which branch, those that are projects already, and the room left on its disk.
- **What you send**: a project’s logo, an attached file, a pasted image go from this computer to the server, always as a copy.
- **What an agent sends you**: “Open” downloads it then into `Downloads/Escouade/Work` and opens the copy. A program or a script never opens: “Download to this computer” copies it and shows it in its folder. “See on the server” shows it in the Files panel.
- **A test server** (Launch, or a link to `localhost`): its port is not relayed to this computer yet, and Escouade says so. Give it an address your computer can reach, or look at it from the server.
- **Notifications, sound, flashing** are this computer’s; their choices (Settings › Notifications) are the server’s.
- **Voice** is this computer’s: its microphone, its transcription, its keys and its settings. Only the text goes to the server.
- **Signing an account in** (Claude Code, Copilot CLI…): the harness runs on the server; “Open the page on this computer” opens the sign-in page here. Paste the code it shows into the terminal, or type the device code on the page. A sign-in that comes back to `localhost` (Codex, Gemini CLI) is not relayed yet: choose a sign-in by code when the harness offers one. The account stays on the server.
- **Secrets** (keys of Cursor, of services, of plugins) are kept in a file on the server, readable by its own account alone: a server has no keychain.

## When the connection drops

Agents keep working on the server: closing the app, turning this computer off or losing the network does not stop them. A band says “Connection to Work lost at 14:32”, the next try, and that what you see is from 14:32. Escouade tries again by itself, further and further apart, every 5 s at most; “Try again” does it now, “Go to This computer” brings you back here.

During the cut, sending is paused: your draft stays in the input, nothing is queued. Once back, the screen is read again whole, terminals resume where they were, and “Reconnected to Work” shows.

## What the failures say

Each failure says what happened and what to do. When you add a server, “What Escouade tried” shows each step, and “Nothing was sent” when neither a code nor a key left.

| What you see | What it means | What to do |
| --- | --- | --- |
| “… does not answer” | The server is stopped, or behind a VPN or a firewall | Check the network and the server, “Try again” |
| “No machine has this name” | The name does not resolve | Check the address |
| “… answers, but it is not an Escouade server” | The address leads to another site, or the proxy does not send to the right port | Check the domain and the proxy |
| “The certificate of … is not valid” | The certificate expired, or is not this name’s | Fix it on the server; Escouade never goes past it |
| “The certificate of … changed without being signed by the old one” | The server was installed again, or someone stands between you | If you are the one who installed it again, remove it and add it again; otherwise, stop there |
| “This server waits for another computer’s key” | `ESCOUADE_OWNER` holds another key than this computer’s | Claim it from the other computer, or change the line and redeploy |
| “Pairing code refused” | The code is wrong, expired or already used | Create a new one: Settings › Devices › “Create a code” from a paired computer |
| “… runs another version of Escouade” | This computer and the server do not understand each other | Update the side the screen says |
| “This computer is no longer paired with Work” | This computer was revoked, with the date and the device that did it | “Pair again” with a new code, or remove the server |
| “Refused by this computer’s policy” | A managed computer only allows some servers (`servers.allowed`) | See the [managed policies](managed-policies) |

## A server that reaches your company’s network

If the server is in your company’s network, you reach it by its https address through your VPN (see [Escouade in your company’s network](private-network/company-server)). If it is elsewhere, its agents can reach that network through a connector (see [Reach a private network](private-network/introduction)).

## Coming back to this computer, removing a server

- “This computer” in the switcher (`Alt+1`), or “Go to This computer” in the band of a cut, brings the window back here. The app reopens on the last machine you were on.
- Settings › Servers lists the servers this computer knows, the team’s and the execution ones, their state and the matching gesture: “Open”, “Try again”, “Pair again”.
- “Remove” forgets the server on this computer, and asks it to revoke this computer if it can be reached; otherwise, revoke it from another device, in Settings › Devices. The other devices stay paired and the server’s agents keep working; coming back will take a new code.

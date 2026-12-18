# The mobile app

Escouade’s mobile app, for Android and iPhone, shows what is waiting for you on your computer and your servers and lets you answer it. This page covers installing it, pairing it, answering from it and revoking it.

## Installing it

The app comes first as a closed test on Google Play and in TestFlight, then on both stores. It needs Escouade 2.3 or later on the computer or server it reaches, and a phone with a screen lock. The iPad has no layout of its own.

## Pairing it

1. On your computer: Settings › Phone, turn on “Access from the phone”, then “Pair a phone” shows a QR code. On a server: its space’s Settings › Devices › “Pair a phone” (or `escouade-server pair --qr`).
2. In the app: “Scan the QR code”, or type the 8-character code beside it with the space’s address.
3. Give this phone a name, then “Pair this phone”.

The QR code lasts 10 minutes, for one phone. The phone then reaches the machine through a WireGuard tunnel built into Escouade: one UDP port open in the router, and the API is served inside the tunnel alone. The keys stay in Android’s Keystore or iOS’s Keychain. Without a screen lock, the app refuses to pair.

Each paired machine is a [space](spaces): “Everywhere” gathers what is waiting in each, and one chip per space filters the thread.

## The three tabs

- **Your turn**: stopped agents (a permission, a question, a plan), oldest first, then the requests of the [“Your turn” inbox](inbox). A line unfolds in place.
- **Agents**: those waiting for your answer, then those working, with what they are doing. An agent opens its conversation, where you write or dictate a message, with a photo.
- **Kanban**: a project’s [Kanban](board), its columns as segments. A ticket in “To review” is approved or sent back to its agent.

The “+” at the top creates an agent, a dictated ticket or a project on a server.

## Answering under the lock

A command to allow reads in full before the button. Every answer that makes an agent act (allowing a command, approving a plan, approving a ticket, giving a go-ahead) goes through the phone’s lock: fingerprint, face or passcode. Canceling changes nothing: the request stays open.

What the lock does not do: sending a message to an agent goes without it, and an agent that acts without asking (Auto, “acceptEdits”) acts on that message. The lock guards the app’s gestures on this phone, not access to the server, which does not see it. Whoever knows the phone’s passcode gets through it. A lost phone is revoked from the computer or the server: revoking is what cuts it off.

“Always allow”, permission rules and Bypass mode are never set from the phone: they are set on the computer, with the whole context in view.

## Offline

When a space is cut off, its chip says so, a band offers “Try again”, and the app keeps what it said last, dated. Answering waits for the connection: an answer never leaves from an outdated screen. In the background, the app closes its connections and reopens them when you come back.

## Notifications

At pairing, the app offers notifications. Their text is sealed by your computer with the pairing’s key: the publisher’s relay, Google and Apple only see a wake-up. Tapping one reopens what it announces, or says the request was settled in the meantime. Without them, nothing goes through the publisher.

## The app without a store (PWA)

Your server can serve the app itself, as a page to install: no store, the same tabs.

1. Start the server with its page: `escouade-server --browser` (or `ESCOUADE_SERVER_BROWSER=1`), behind an https proxy declared by `--allow-host escouade.example.com`.
2. On the phone, open `https://escouade.example.com/m/` and type a code: Settings › Devices › “Create a code” from a paired computer, or `escouade-server pair`. The browser keeps a key no page can read, never a token; the device has a phone’s scope.
3. Install it: “Install the app” on Android; on iOS, Share › Add to Home Screen.

It opens offline and says “Offline”, with the last known state, read only. Each answer that makes an agent act asks for the phone’s lock (WebAuthn: the fingerprint, the face or the code). Through an SSH tunnel, open `http://localhost:47823/m/`, not `127.0.0.1`: the lock needs a name, not an IP address.

Its notifications: in the sheet of the “+”, tap “Turn on notifications” and accept the browser’s request. Your server sends them itself to the browser’s push service (Google, Mozilla or Apple), encrypted for this browser alone: that service sees only a wake-up, and nothing goes through the publisher. They say what waits, the project and the agent, never the text of a question or a command; tapping one opens the agent. Revoking the phone or “Forget this server” turns them off. On an iPhone, they only reach the app installed on the Home Screen (iOS 16.4 or later) and opened from there, never a Safari tab.

What stays with the store app: notifications on an iPhone until the app is installed, the WireGuard tunnel (here, your server answers over https on your domain), its dictation (here, your keyboard’s alone) and the Keystore or the Secure Enclave.

It lives on your domain, never on an Escouade domain: the browser’s key is bound to the page’s address, and a shared address would be the key to every server.

## Revoking a phone

On the computer, Settings › Phone › “Phones”: “Remove” revokes its tunnel, its token and its notification registration at once. The phone says so at its next connection (“This phone is no longer paired with…”) and erases what it knew of that space; the others do not move. From the app, “Your spaces” in the “+” sheet removes a space.

What the app sends, and to whom: [the mobile app’s privacy](https://escouade.dev/en/mobile/privacy/).

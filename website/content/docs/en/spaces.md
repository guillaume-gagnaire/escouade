# Several servers: the spaces

One Escouade can drive several servers, one for work and one of your own. Each machine is a **space**: this computer, and each server you [connected to](connect-server), with its projects, agents and settings.

Nothing crosses from one space to another. As long as you have one space, the window does not change.

## This computer or a server, at the top of the window

- **The machine is the first word of the title bar**, before the project: its plate (a screen for this computer, a letter for a server), its name, and the number of requests waiting in the other spaces. It turns amber, with “reconnecting”, when its connection is cut.
- **A click on the machine, or Ctrl and the key under Escape**, opens the switcher: a lane per space, with its way there (this computer, or the SSH host and the round trip time), its projects, its shortcut and its first two requests. `↑` `↓` to choose, `Enter` to go, `Ctrl+Enter` to open it in its own window, `Escape` to close.
- **A right click on the machine** opens the space’s menu: “Go to…”, “Open in a window”, “Retry” when it is cut, the space’s settings, “Remove… from this computer”.
- The projects bar only shows the projects of the open space.
- With one space, nothing is added: “Connect to a server” is in the logo’s menu, top left.

Each server stays connected, even while you are on another space: its SSH tunnel and its connection come back by themselves after a cut, without touching the others.

## “Everywhere”: all that waits, at a glance

From two spaces on, the overview (`Ctrl+Shift+A`) opens on **“Everywhere”**: what waits in each space, under its machine (its name, its address, the round trip time), the open space first. Its tabs filter by space.

- **You answer there without changing space**: a permission you can read whole is granted with “Allow on Work”, and goes to the Work server.
- **The machine is written on each request and on its button**, so you never allow a command on the wrong server.
- A question, a plan, or a request too long to read there is answered in its conversation: “Open” takes you there.
- A space that is cut is amber, with the time of what you see; its requests are greyed, with no button, until it is back.

## Changing space

- The machine’s switcher, “Open” in “Everywhere”, or a notification.
- `Alt+1` to `Alt+9` (`⌃1` to `⌃9` on macOS): the nth space, this computer being the first. Ctrl and the key under Escape: the switcher. `Ctrl+1` to `Ctrl+9` stay the projects’; a question on screen keeps `Alt+1` to `Alt+9` for its options.
- `Ctrl+Enter` in the switcher, or “Open in a window”, puts a space in its own window, with its title bar and its machine. One window per space: asking again brings back the first.

## Notifications

A request from another server notifies you with its space’s name first: “Work · billing · unpaid-reminders”. This computer’s say “This computer”. A click takes you to the agent, in its space.

## A server’s devices

On a server, Settings › “Devices” lists the paired devices (this computer is marked), with when they were last seen. “Remove” revokes another device: its connections close. “Create a code” gives a 10-minute pairing code for a new device, without going to the server.

## On a managed computer

The [device policies](managed-policies) can:

- **`servers.personalSpace` set to `false`**: only add the servers of the allowed servers’ list (`servers.allowed`); this computer stays a space.
- **`servers.aggregateView` set to `false`**: “Everywhere” and the switcher show only the numbers of a work server, no text nor button; the details stay in its space.
- **`servers.contentlessNotifications` set to `true`**: a work server’s notifications say an agent is waiting, never what.

A work server is one of the `servers.allowed` list when it is set, else any server. These locks show in Settings › “Servers”, under “Imposed on this computer”.

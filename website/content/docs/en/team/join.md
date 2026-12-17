# Join a team

Join a team with its code, let your teammates in, share a project or propose it, find the team in its window, add your devices and answer the settings it asks you to accept.

> [!NOTE]
> The team server is a preview of 2.3. Today, a team shares its members, its project list, its settings and the Kanban of its projects. The shared memory goes there too, by a gesture; the spec stays in the repository, with the code.

## A team, in a few words

A team shares, on a server it hosts, what Escouade keeps on your machine today. Everything there is end-to-end encrypted on your machine: the server reads nothing. Your harness accounts, your secrets, your agents’ conversations and your code never go there (see [Where does my data go?](team/data)).

Each member has a role: **Administrator** (they let the others in, keep the project list and sign the team’s settings) or **Member**.

A server holds several teams, and you can be in several of them with the same **account**: an id, with no name or password, made when you first join. Your teams are in Settings › Servers, under their server.

## Join with a code

An administrator gives you the server’s address and the **team code**, sixteen characters: “Join Acme in Escouade: team.example.org, code K7Q4-M2XZ-8PRT-W9HB”, or the `escouade://team/code/…` link. Prefer the link: it holds both, and also says which team it is for.

1. Click the link, or open Settings › Servers › “Add a server”, type the address, then the code under “Join with a code”.
2. Escouade shows the team, its server and its administrators. With the link, it checks that this is the right one. If you typed the code, ask an administrator for their team’s six words, check that they are the same, then tick “These are the same six words”.
3. Give your name and, if you like, a word for the administrators, then “Ask to join”. They alone read them, not the server.
4. An administrator lets you in. You can close the page: the request waits 7 days at most, under its server, and “Cancel the request” withdraws it.

If the team verifies each arrival, the page shows you six words: send them to an administrator through a channel where they recognize you, out loud or on your team’s chat. They are not secret.

If no team of the server matches the code, it was replaced, it expired, or the address is wrong. Ask for a new one.

“This server shows another team than the one of your link”: don’t try again with the code alone, and tell whoever gave you the link. A link made by an older version of Escouade is refused too: ask for a new one.

## Join by an invitation link

An administrator can also invite you, and you alone, with a link like `escouade://team/join/team.example.org/…#s=…&t=…`. It serves only once, and expires (72 h by default). What follows the `#` is a secret: the link opens in Escouade, never on a web page, and the secret does not go through the server.

1. Click the link: Escouade opens on “Join a team”, the link filled in, and does nothing more. If your messaging app does not make it clickable, copy it and paste it in Settings › Servers › “Add a server”.
2. Escouade shows the server and the six words of the team’s fingerprint. **Check them with the person inviting you**: they are their team’s. If they differ, don’t join.
3. Give the team a name on this device, then “Join”.
4. The request goes out, and your window shows six words. Say them to the person inviting you: they compare them with theirs, then let you in.

A link of the old form (`https://…/join/…`, from before 2.3) is refused: ask the person inviting you for a new link.

If the app says the invitation was already used, someone used it before you: the link may have leaked, and its administrator is told; ask them for a new link. If the server doesn’t know the invitation, it expired: ask for a new link.

## Share a project

![The bubble “Share billing” under the “Share” button of the title bar: “Only you · for now”, the team Acme, “Share with Acme” and the line of what goes and what stays](/images/en/team-share.jpg)

The **“Share”** button, in the title bar, is for the project open. It opens a bubble:

- **“Only you · for now”** and the team (a choice if this device is in several);
- **what goes** to the team (the tickets and the shared memory, encrypted on this device) and **what stays here** (the code and the spec, which stay in Git, the conversations, the accounts, the attachments);
- **“Share with Acme”**, for an administrator. A member proposes (see [Propose a project](#propose-a-project)).

“See the detail” shows the four steps:

1. **Add to Acme’s list**, at the repository’s address read from its `origin`. With several remotes, you choose.
2. **Attach the project**: the `team` key is added to `.escouade.yml`. You commit it.
3. **Register the Kanban**: the other members will see it.
4. **Pour** what is ticked: the tickets (those of `.escouade/tickets/` and those of this device) and the shared memory. Untick what must stay.

The detail also says who has access (the whole team). Nothing goes before “Share”.

**“Share”** ticks the steps one by one. If it stops (offline, refused by the server), the bubble says where and why: “Resume sharing” starts again from there, with no duplicate, even after a restart.

**Once shared**, the button says “Acme” with the members’ faces, and the project’s tile wears the team’s plate. The bubble says who has access and what is left to you, which Escouade never does for you:

- **`.escouade.yml` changed**: “See the diff”, then “Commit…” opens the app’s commit;
- **`.escouade/tickets/` frozen**: Escouade no longer writes there; “Copy git rm -r -- .escouade/tickets” gives the command, to run when you like.

What stops it is said with its reason: a private project does not leave this device; a project without an `https://` or ssh remote, the team would not know how to clone it; a project of another team. If the team keeps its memory in the repository, it doesn’t go, the rest does.

## Propose a project

![An administrator’s “Your turn”: “Bob Durand proposes “payroll””, with the repository’s address, what will go, who has access, and “Accept”, “Restrict access…”, “Decline”](/images/en/team-proposal.jpg)

For a member, the bubble says **“Propose to Acme”**. Nothing goes before an administrator answers: only the project’s name, its repository’s address and what is ticked, as counts. The bubble then says “Proposed to Acme · waiting”.

The administrators find it in [“Your turn”](inbox): “Bob Durand proposes “payroll””, with the address, what will go and who has access. Three gestures:

- **“Accept”**: the project enters the team’s list with its Kanban, open to the whole team;
- **“Restrict access…”**: you tick the members, then “Accept for them” (the one who proposes and you are always among them);
- **“Decline”**, with a reason for the member (optional).

Accepted, the member’s device shares it alone, as soon as it is online: the bubble says “Accepted by Acme · sharing follows”, then the button says “Acme”. Declined, it says “Refused by Acme” and the reason; the member can propose again.

## The team’s window

![The window of the team Acme at the Members tab: a request to join to handle, the invitation links, Léa Moreau and a member, with their role and their devices](/images/en/team-members.jpg)

Each team of this device has its **tile** in the projects rail, at its initial. It opens the team’s window without leaving your project; its badge counts the requests to join that wait. At the top, the team’s name and its fingerprint in six words. Four tabs:

- **Members**: what the team says of itself (its escrow key, this device’s keys in a file, the recovery key to confirm, entries removed by the server’s operator). Then “To handle” (the requests to join), “Team code”, “Invitation links” (open, used, expired), “In the team”: each person, their role and their devices, with the day each was last seen. An administrator invites there (“Invite…”), lets people in, [removes someone](#remove-someone) and changes a role; the last administrator keeps theirs. At the bottom, “This device”: “Add a device…”, “Refresh”, “Remove from this device”; then [“Leave” and “Erase the team”](#leave-or-erase-a-team).
- **Projects**: the team’s projects, to open or to clone, and the team’s Overseer (see [Team projects](#team-projects)).
- **Settings**: the team’s settings in words (see [The team’s settings](#the-team-s-settings)); “On this device”, the team’s plugins, your costs and the circuit breaker.
- **Administration**, for administrators alone: the month’s costs, the log, the circuit breaker and “New recovery key…”.

“All teams”, at the top of the window, opens Settings › Servers: each team server, with your teams and your waiting requests. That is where you create a team, join one, and recover one (the server’s “…” menu).

## Give the team code

The ordinary way: one code for the whole team. Members › “Team code”, for administrators:

- **“Create a code”**, then “Copy the invitation” (the sentence with the address and the code) or “Copy the link”.
- **“Joins as”**: the role of whoever joins with this code, Member by default. **“Expires”**: never, 24 h, 7 days or 30 days. A code that gives the administrator role always expires.
- **The team’s six words** are there too: give them to whoever typed the code and asks you for them.
- **“New code”** replaces the old one, which no longer finds the team; **“Disable”** removes it. Do it as soon as a code has gone around, or an administrator leaves the team or the role.

The code lets nobody in, and the server doesn’t know it. Whoever has it sees the team’s name and its administrators’ names, nothing else.

### Remove someone

In Members, an administrator clicks “Remove” on the person’s card. All their devices leave the team and its projects, and read nothing of what is written from then on; their open invitations stop working. Nobody else leaves, and their other teams on the server don’t change.

- **“Is no longer in the team”** shows once the server has confirmed that it has none of their devices left. If it doesn’t answer, Escouade says so and tries again on its own.
- “New team code” is ticked from the start, since they may know the old one: give the new one to whoever still has to join.
- **Cut midway** (network, app closed)? Escouade finishes the removal the next time it reads the team. You can also do it again.
- **An administrator** may have kept the [recovery key](team/join#the-recovery-key). After their removal, “Make a new recovery key” gives a new one, and the old one stops working.
- **On the person’s side**, Escouade says they are no longer in the team. Their copies stay on their computer until “Remove from this device”. To come back, they ask for a code or a link, and an administrator decides.

### Let someone in

Each request comes to [“Your turn”](inbox) and to Members › “To handle”, with the person’s name and their word. “Let Malik in” is enough. Escouade has already checked that the request comes from someone who has the code, and that the server did not touch it.

> [!WARNING]
> The code doesn’t prove who the person is: it may have gone around. If you don’t recognize them, “Refuse”, or “Refuse and block this account”.

- **“Verify each arrival”**, in Settings of the team’s window, is off by default. Turned on, or when the code gives the administrator role, the person sends you six words, which you find among three sequences before letting them in; a wrong sequence refuses the request.
- The projects open to the whole team are open to them; a project kept to a few members stays closed until you add them to it.
- Letting someone in is done on the computer only. From the phone, you can refuse.

## Invite

![“Invite to Acme”: the link created, “Copy the link”, and the team’s six words in large type, to say aloud](/images/en/team-invite.jpg)

An invitation link is for one given person: it sets their role and projects beforehand, and serves once. An administrator creates it from the bubble of a shared project (“Invite to Acme”) or from Members (“Invite…”):

1. **The role**: Member or Administrator.
2. **The projects**: “All”, or “Choose…”. Those open to the whole team are always in; a project kept to a few members opens to the invitee when they join.
3. **How long**: 24 h, 72 h (by default) or 7 days.
4. **“Create the link”**, then “Copy the link” (or the QR code). Send the link in writing, and **say the team’s six words aloud**, never in the same message: the invitee finds them when joining.

The request comes back in Members, under “To handle”, and in “Your turn”; the tile’s badge counts it. Compare the request’s six words with the invitee’s screen, then “Let in”. “Refuse” turns it away.

## Add one of your devices

A single code lets your new device into **all your teams** of a server.

1. On a device already in your account: Settings › Servers, the team server’s “…” menu, “Add a device to my account”. It shows a 10-character code (`K7Q4M-2XZ8P`), for one try and 10 minutes.
2. On the new device, in Settings › Servers, “Join my account with a code”: the server’s address and this code.
3. Both screens show six words. If they are the same, confirm it on the old device.

The new device also gets the fingerprints of your servers: it has no certificate to check.

For a single team, “Add a device…” in Members gives a QR code or a short code. If you are not an administrator, that new device waits for an administrator to be online.

**A lost or stolen device?** Settings › Servers › “Account devices” › “Remove”: it leaves all your teams, and the server refuses it. You lost nothing: the content belongs to the team. If it was your only device, ask to join again with the code.

## Leave or erase a team

At the bottom of Members:

- **“Leave Acme”** takes all your devices out of the team. Your other teams don’t change. The last administrator must first name another one.
- **“Erase the team…”**, for an administrator: type its name. The server erases everything it keeps of it, for all its members and for good.

The copies already on your computer stay there until “Remove from this device”.

## Have a server enter as a machine of the team

An [execution server](server) can join the team as a **machine of the team**. It takes the tickets you give it and can run the team’s Overseer. It gets the service role, with no administration rights. Everything happens in Escouade, with no terminal on the server.

1. An administrator opens the team’s window, Members tab › “Machines of the team” › “Enroll a machine of the team”. A code shows (one hour, one try).
2. On a computer paired with the server, in the server’s space: Settings › General › “The team of …”. Type the team server’s address and the code. The team’s name on this server is optional. Click “Enter the team…”, then confirm.
3. Escouade shows the six words of the request. The administrator compares them with their screen, then clicks “Words match”.

This server’s team Overseer is set in the same space: Settings › Overseer › “Team’s Overseer of …”. Choose its harness and model, then click “Turn on…”. “Turn off…” leaves it to another machine. “Stop…” stops it on this server until the next “Turn on…”. Below, what it does: the projects it follows, what it launched, or why it does not run. The team’s [policies](managed-policies) apply.

Only paired computers have these gestures, never a phone. Each asks for a confirmation and goes into the server’s log, without the code or the six words. On the command line: `escouade-server team pair` and `escouade-server team overseer`.

## The recovery key

Whoever creates the team becomes its owner and gets its **recovery key**: 24 words, shown only once, three of which they type back. If every administrator loses their devices, these words and the agreement of the server’s host bring the team back: Settings › Servers › “Recover a team”. The host asks you to compare a code out loud, and has no key to give you.

- Write them down at creation: print them, or keep them in the organization’s password manager. Never in a message.
- Write them down with the team’s six words, shown under them: the recovery asks for the 24 words and the six words.
- As long as they are not confirmed, Members says so. If the app was closed before, the words are lost: “New recovery key…”, in Administration, makes another one.
- A recovery gives a new recovery key; the old one no longer opens anything.
- An administrator left? Members offers “Make a new recovery key”.

A plain member has no recovery key to keep.

## Team projects

The Projects tab of the team’s window shows its project list, encrypted: the server reads neither the names nor the addresses. To put one of your projects there: [“Share”](#share-a-project).

- **On this device**: the projects of the list one of whose repositories is already cloned here, recognized by their repository’s address. “Attach to the team” makes it a team project, with no new clone: what the team imposes and recommends then holds for it. Your name and logo stay.
- **To clone**: the others, each with its full addresses, its branch and who has access. “Clone” opens the “New project” assistant on the clone. **Check the addresses before cloning.** The clone goes through your accounts on the code host (your git credentials, your ssh keys); without access, the assistant says so and tells you whom to ask on which host.
- A project kept to other members is marked “Restricted to some members.”
- An administrator can also add a project by hand, edit it or remove it. Only `https://` and ssh addresses get in.

## The team’s Kanban and the tickets of before

- **No id to copy.** A project’s entry in the list carries its team Kanban, encrypted like the rest. Attaching the project, or cloning it from the list, joins that Kanban: you see its tickets at once. Under each project, the screen says “The team’s Kanban joined”, “The team’s Kanban written” or “No Kanban of the team yet”.
- **Who writes it.** “Share” writes it, with the rest. For a project added to the list by hand, an administrator writes it by sharing its Kanban; a member proposes it, and the administrator sees in Projects “A member proposes their Kanban for this project” and “Write the Kanban”. A project outside the list is still joined by its Kanban’s id.
- **Attaching writes the `team` key** of the repository’s `.escouade.yml` (the server’s address, the team’s and the project’s ids, the team’s name; nothing secret). Commit it: whoever opens the repository will see the project is the team’s. Escouade commits nothing.
- **“Pour into the team”**, on the Kanban, does the last step of “Share” alone: it puts the tickets of before on the team’s Kanban: those of the `.escouade/tickets/` files ([Sharing the Kanban](shared-board)) and those of this machine you check (“Check all” is there). A preview first says which tickets leave, what leaves (key, title, description, criteria, column…) and what stays on your machine (images, joined files, account, model, harness); the shared memory goes with them, checked. Nothing leaves before “Pour”.
  - While the team does not have the shared memory on the server yet, the preview also names the memories of `.escouade/memory/`: “Also pour the shared memory” sends them with the tickets, without removing them from the repository. Attaching the project or joining its Kanban never sends them for you. When they do not go (on the server already, kept in the repository by the team, a private project), the preview says why. The spec and decisions stay in the repository.
  - The tickets of the files keep their id: poured twice, or by two teammates at once, they are never doubled.
  - A ticket poured takes a key of the team (`ACM-4`); a ticket imported from Jira, GitHub… keeps its own. Its card says “Former key: DEM-12”, and it can still be found by it.
  - The files are then frozen: Escouade no longer writes them, and the screen offers to remove them from the repository (`git rm -r .escouade/tickets`), removing and committing nothing.

## A repository that names a team

When you open a repository whose `.escouade.yml` carries the `team` key, a band at the top of the window says so:

- **You are not in that team**: “This project belongs to the team Acme on team.acme.fr.” “Ask for an invitation” opens the “Join a team” screen, with the server’s address: ask an administrator of the team for its code, or for a link.
- **You are**: “Attach to the team” attaches the project, as in the Projects tab.
- “Don’t offer again for this project” hides the band, until the file names another team.

The name and the address come from the repository, not from the team: the band says so. Escouade never connects to that address by itself, neither when it shows the band nor when it opens the join screen; an address that is not a team server’s (`file://`, a password in the address…) shows no band. A repository therefore cannot plug your machine into a server.

## The team’s settings

The team recommends and imposes settings on its projects through its team `.escouade.yml`, signed by its administrators (see [the security officer’s guide](team/security#what-a-team-can-impose)). The Settings tab of the team’s window says it in words, one line per setting:

- the version in force, who signed it and when, and the quorum rule;
- **what the team imposes**, with the reason the administrator wrote, and **what it recommends**;
- **what is to accept on this device** (see below);
- “History”: each version and its change, key by key. An administrator changes them with “Edit…”.

In the settings of a team project, what it imposes is grayed out, with a padlock and “Imposed by the team …”; a forbidden choice says “not allowed by the team …”.

### The consent you are asked for

What touches the network or runs a command never applies without your consent, on this device:

- **A sensitive key** (a proxy’s address, its exclusions, a certificate authorities file) comes with what it allows, said plainly: “This certificate lets its holder read Escouade’s TLS traffic.” “Accept on this device” applies it.
- **A proposed command** (the worktree setup, `launch`, the test command) comes with its text and its fingerprint. Read it: it will run on this device, with your rights, in the team’s projects. “I read it, accept” accepts it.
- A change of the value or of the command asks for your consent again. “Withdraw my consent” withdraws it.

A band, at the top of the window, announces each new version (“The team Acme changed 2 settings · Claire Martin, 5 min ago · View”) and each consent waiting (“Acme asks your consent for 1 setting”).

## If the app says the server lies

If the server shows two versions of the team, goes back, or changes what your device had already read, the team’s window shows only the alarm: “The server shows two versions of the team: contact an administrator.”, and why. Your device then stops reading the team and sending it anything.

- Compare the head’s six words with an administrator. If they differ, the server is lying to one of you.
- “Try again” reads again: a reading that passes lifts the alarm.
- “Remove the team from this device” erases its state and keys from this machine.

## What is not there yet

- The Reader role: the invitation offers Member and Administrator (coming).
- The key-by-key settings editor: “Edit…” has them written in YAML (coming).

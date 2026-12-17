# The security officer’s guide

For the security officer who assesses a team server: what it sees and what it doesn’t, accounts included, who administers it, whom it protects against and whom not, the keys, what a team can impose and how it is signed, and what remains a matter of trust.

> [!WARNING]
> **The external audit of the cryptography has not been done.** The scheme rests on MLS (RFC 9420) and standard primitives, but the way Escouade puts them together has only been checked by its own tests and fuzzing. An audit by outside auditors is planned before the server is called stable; until then, the team server is a preview.

## In short

- **The server is blind.** It keeps, numbers and broadcasts bytes encrypted on the devices. It holds no content key and runs nothing: no agent, no command, no plugin.
- **End-to-end encryption is the only mode.** There is no option where the server reads the content.
- **It doesn’t see the content, it sees the activity**: which account writes, when, how much, in which teams and on how many projects. The details are below, without playing anything down.
- **The teams of one server are closed to one another**, and administering the server gives access to none.
- **https is mandatory**, and a server’s own certificate is accepted only on a proof.
- **A team can only restrict.** Nothing that runs is imposed by the team: each command waits for each device to read and accept it.
- **Harness accounts, secrets, agents’ conversations and code never go to the server.** See [Where does my data go?](team/data).

## What the server sees

The server is hosted by the team: it chooses the machine and who administers it. Here is what that host, or whoever takes the server, can read.

| Visible to the server | Hidden from the server |
|---|---|
| **The accounts**: an opaque id, its date, its devices and their public keys, the day each was last seen | Who is behind an account: there is no name, no email address, no password |
| **Which teams share an account**, and which accounts are in the same team, with their role (administrator, member, machine of the team) | The names of the teams and of the people |
| **The teams an account created**, their date and their size | Their content |
| **The requests to join**: when, for which team, from which account, accepted or refused | The person’s name and word, and the team code: the server only has a fingerprint of it, which doesn’t give it back |
| **The server’s roles**: the owner, the operators, the accounts allowed to create teams | |
| The number of the team’s epochs, that is, of changes to its members and its keys | Who is a member of what in the team’s roster, which travels in encrypted messages |
| Each write: its stream (the team or a project), its kind, the device that wrote it, its time, its size | What it says: the operations, the settings, the invitations, the key envelopes |
| The number of projects, under opaque ids, their streams, and the devices that have access to a restricted project | The projects’ names, repositories and branches: the team’s project list is encrypted |
| Files: an opaque id, the size, the device that wrote it, the time | Their name, their type, their content |
| Which device holds which ticket, until when, under an opaque id: this is what guarantees that two agents never take the same one | Which ticket it is, its key, its title |
| The SHA-256 of invitation tokens, their expiry, a second use | An invitation’s secret, which stays after the link’s `#` |
| The devices’ IP addresses, held in memory for the rate limit, and the connection times | The team’s `.escouade.yml` and what it imposes |

- **What this reveals**: the team’s activity (which account works when, at what pace, on how many projects), the size of objects, changes to its members.
- **The price of an account.** A person has a single account for all their teams of a server. So the server knows that the same account is in two teams, without knowing who it is. To keep two teams apart even there, put them on two servers.
- **The server’s log** keeps only each request’s method, route template, status and duration: no id, no IP address, no token. The log of the reverse proxy in front of it, however, keeps IP addresses.
- **The metrics** carry no team, project or device id.

Escouade’s tests look for the ids in the server’s log and metrics, and for the titles, names and addresses in what it keeps, and don’t find them.

## Who administers the server

The server’s roles are separate from those of the teams:

| Role | What it can do | What it can’t |
|---|---|---|
| **Owner**: the computer that claimed the server | name the operators, back up, restore, and all an operator can | read a team’s content: this role gives no key to it |
| **Operator** | set who creates teams and the quotas, suspend or erase a team, grant a recovery, update the server, renew its certificate | the same, nor name an operator |
| **Allowed account** | create teams | everything else |

- They see the teams by their id, their date, their numbers of accounts and devices and their size. Never their name.
- **They hold the access to the server, not the keys.** A malicious owner or operator can give themselves, on the server’s side, an access to a team: they receive its encrypted bytes and metadata, and can cut devices off from it, without being able to decrypt anything. Only name as operator someone you would trust with the machine.
- **A new server is claimed only once**, by the computer whose key is inscribed in its configuration (`ESCOUADE_OWNER`) or with the code written in its log (50 bits, one try a minute). See [the lines of the claim](team/install#the-lines-of-the-claim).
- **Whoever has access to the machine** can always take that role back, by changing that key. They gain no content from it.

## https and the server’s certificate

- Escouade reaches a server over https alone. `http://` is accepted only on the machine itself.
- A server behind a proxy, or with a certificate you give it, is checked by the device’s authorities, those of your TLS inspection included.
- Without that, it serves **its own certificate** (ECDSA P-256, 20 years). The devices pin it, but only on a proof: the claim line of its log, a secret set at the deployment, the fingerprint copied over, or the team’s card. Never “on first connection”. A certificate that changes without being signed by the old one is refused.
- After a reinstallation, an administrator of the team proves the new certificate on their computer; the other devices follow their signed statement. The server can’t make one up.

## The threat model

| Threat | What it gets |
|---|---|
| The server taken over, or its curious system administrator | The encrypted bytes and the metadata above. It can neither read, nor write on behalf of a member, nor slip its own key into the team. It can deny service, delay, show an old state or hide recent changes, and the devices don’t always see it (see below). |
| A malicious owner or operator of the server | The same: they can suspend or erase a team, or give themselves an access to it on the server’s side. They can’t read it: they have no key to it. |
| A member of another team of the same server | Nothing: the server answers as if the team did not exist. |
| A leaked backup of the server | The same encrypted bytes and metadata. A backup that was **changed** and then restored can, however, bring an operator or an administrator nobody named, without any content key: keep it where nobody else writes. |
| **A leaked team code** | The team’s name and its administrators’ names, and the right to ask to join. **Not the entry**: an administrator gives it, request by request. The risk is that they let in a stranger who uses a known name (see below). |
| The server making up a request to join, or changing one | Nothing: each request is tied to the code, which the server doesn’t have. The administrator’s computer checks it and drops it without showing it. |
| A leaked invitation link | A request, which the person inviting refuses: its six words are not those on the invitee’s screen. The rightful invitee sees that the invitation was already used. The link carries no key. |
| A member who leaves | Nothing written by the devices that learned they left. A malicious server can hide the departure from some, and the person who left can then still read what those write: after a sensitive departure, check on the other computers that the person is no longer in Members. They keep what they already read. |
| A stolen device | Nothing after its revocation, with the same limit. Before: what the system keychain, the locked session and disk encryption protect. |
| A member’s compromised machine | Everything this member reads. It is out of scope: their agents run on this machine and already read the code and the docs. |

### How the server is held in check

- **It can’t slip in a key.** The team is an MLS group; each device checks each change of members against the team’s rules (an administrator adds and removes, a member adds only their own devices), and wraps a key only for a device of that verified group.
- **It can’t forge a write.** Each operation is signed by the device that writes it, chained to the earlier ones of the same device, and encrypted with its project and its epoch as associated data: the server can neither move it, replay it, reorder it nor drop one without it showing.
- **If it rolls back, a device that had read further usually sees it.** Each keeps, in the keychain, the highest epoch it saw and its head, and refuses an older state, from the server as from a backup put back on the disk. But the alert depends in part on what the server declares: a malicious server can silence it, or hide recent changes, a departure included. Have the server run by someone you trust and, after a sensitive departure, compare Members from one computer to another. A device that never read the team can’t know: that is why a recovery first shows the date of the state found and its members, to keep or to remove.
- **A fork shows.** If it shows two versions of the team to two members, the first write that passes from one version to the other reveals it. The app then says “The server shows two versions of the team: contact an administrator.”, stops reading the team and writing to it, and shows the six words of the team’s head to compare out loud. A cut connection or a proxy that loses an answer isn’t enough to cause it: the device sends the same change again, or recognizes it if it went through, and stays with the others.

### What it doesn’t protect against

- **An administrator who lets people in without looking.** The code proves that a request comes from someone who received it, not who that person is. Three safeguards: refuse anyone you don’t recognize, “New code” as soon as the old one has gone around, and “Verify each arrival” for a sensitive team, where the person sends six words through a channel where they are recognized.
- **A member’s compromised machine**, nor what a member already read before leaving.
- **Activity analysis**: the server sees who writes, when and how much. Sizes are not rounded.
- **Denial of service**: the server, or an administrator, can stop the team from working together. Each device then keeps its copy, readable offline.
- **A lasting partition**: a server that forever shows two versions of the team, with nothing passing from one to the other, only shows when the six words of the head are compared out of band. Likewise, a version of the settings hidden from a device that never saw it doesn’t show from that device alone.
- **The holder of the escrow key**, if the team has one: they read everything, by design (see below).
- **The local copy** of each team project, on each device, is not encrypted, like today’s local Kanban: only the keys are in the encrypted state. The device’s disk encryption protects it.

## The keys

- **Each device has its keys**, created on it and never exported: an Ed25519 key per server to connect to it (it signs a challenge: there is no password) and, for each team, an Ed25519 key as a member of the MLS group (it signs its writes), and the key that encrypts its state on the disk. Two signing keys rather than one: the server can’t link a device to its writes.
- **Where they live**: in the system keychain, the Windows Credential Manager, the macOS keychain. On Linux, where Escouade has no keychain, they go in a file only the owner can read, and Members, in the team’s window, says so. The checkpoint against rollback is then on the same disk: its protection is weaker.
- **The encryption**: MLS (RFC 9420) through openmls, with the suite `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519`. The content keys are derived from the group at each epoch, then per project and per object; the content is encrypted with XChaCha20-Poly1305 and signed with Ed25519. Nothing is invented in cryptography: standard primitives, in Rust (RustCrypto).
- **The history can be read**: a new device climbs back through past epochs by a chain of links. This is on purpose, since a Kanban and a spec last; the flip side is that a compromised device gives away all the history it can read.
- **The team code**: 80 bits drawn on an administrator’s computer, from which three keys are derived. One gives the fingerprint by which the server finds the team; another opens its card, signed by an administrator whose appointment goes back, signature by signature, to the team’s founder; the third proves that a request comes from the code. The link also carries a fingerprint of the founder: Escouade refuses anyone else’s team before sending anything. A code typed by hand doesn’t carry it, hence the six words to compare. The person’s name and word are encrypted for the administrators alone.
- **The invitation**: the link carries a secret after the `#`, which neither browsers nor HTTP send to the server. The server keeps only the hash of a token derived from that secret, and lets it serve only once; it expires (72 h by default). The invitee checks the six words of the team’s fingerprint with whoever invites them, and an administrator online lets them in. The server can neither swap its own key for the invitee’s, nor show them a fake team.
- **Another device of the same account** joins by a 10-character short code, exchanged over SPAKE2: one try, 10 minutes, and nothing the server can try offline. Six words are then compared between the two screens, and it joins all the account’s teams.

### The recovery key and the escrow key

- **The recovery key**, mandatory: 24 words, shown once to the owner when the team is created, who types three back. It counts as an offline administrator. If every administrator loses their devices, the host grants the recovery, after comparing a code with the person, and the 24 words bring the team back on a new device; the host’s agreement alone opens nothing; a new recovery key then replaces the old one, which no longer opens anything. Keep it printed, or in the organization’s password manager, with the team’s six words that the rescue sheet also carries: the recovery asks for both. It follows only an envelope signed by an administrator of the team, with a key drawn from the 24 words that only administrator devices hold: neither a member nor the server can bring it into another group. After an administrator leaves or is made a member again, Members says to make a new one.
- **The escrow key**, optional, at creation: a key pair held by the organization, for which all the content is encrypted too. The organization can then always read it, which some companies require. **Every member sees it**, at the top of Members in the team’s window, with its holder. It reads, it writes nothing.
- **A member who loses their devices loses nothing**: an administrator invites them again.
- **A single administrator** is a risk: the app says so as long as there is only one, and suggests naming a second.

## A member leaving and key rotation

- Removing a member first has the server cut off their devices (their sessions and live connections close), then opens a new epoch without them: what is written next escapes them. The app then reads the server’s list again, and only says the removal is done if none of their devices is left there; otherwise it tries again. Revoking a stolen device cuts it off on the server, then changes the keys in the same way.
- An administrator’s computer also compares that list with the team at each change of keys, and cuts off the devices that no longer belong there. The list never changes who is in the team, and a device that is joining is left alone.
- The old content is not re-encrypted: the departed member already had it, and re-encrypting it would take nothing away from them. The server no longer serves it to them.
- **Leaving on one’s own**: “Leave” takes all the account’s devices out of the team. The server cuts them off at once, and the computer of an administrator online then changes the keys.
- **A stolen device** is removed from another device of the same account (Settings › Servers › “Account devices”): it leaves all its teams at once.
- In the app, an administrator removes another member from Members (see [Remove someone](team/join#remove-someone)). Changing the keys on demand, without removing anyone, is coming. “Remove from this device” only erases that computer’s copies and keys.

## What a team can impose

A team recommends and imposes settings through its team `.escouade.yml`: a file signed by its administrators, encrypted under the team’s key, that lives on the server and never in a repository. Its keys are those of the [device policies](managed-policies#the-policies) and of a repository’s [.escouade.yml](escouade-yml).

- `defaults`: what the team recommends; the repository and the device change it.
- `enforced`: what it imposes. The setting is grayed out, with a padlock and who imposes it, and it is Escouade’s core that refuses to change it, through the window, the MCP server or the repository’s `.escouade.yml` alike.
- `proposed`: what runs, proposed only (see [the hook trap](#the-hook-trap)).
- `reasons`: the reason for each setting, shown to the member.

What a team imposes holds for its projects only. The settings of the app itself (the network, telemetry, voice, updates, plugins) hold for the app while the device is in the team: the team’s place as a separate space, which will bound them to it, is coming.

### The kinds of keys

Each key has its kind, set by the app, not by the team:

| Kind | Examples | What it becomes |
|---|---|---|
| Restrict | the allowed permission modes, harnesses and models, telemetry turned off, Remote Control forbidden | Applied right away. The worst an attacker gets from it is a denial of service. |
| Value | the target branch, a branch prefix, what approval does | Applied and shown. |
| Sensitive | a proxy’s address, its exclusions, a certificate authorities file | Waiting for each member’s consent, on their device, with what it allows said plainly (“This certificate lets its holder read Escouade’s TLS traffic.”). A changed value asks for consent again. |
| Executable | the worktree commands, `launch`, the test command, hooks, an MCP server, the agents’ environment variables, a plugin to install | Never imposed. Only proposed, read and accepted on each device at its fingerprint. |

### How it is signed

- **Each version** of the file carries its number, the hash of the one before, the name its author gives and the time. It is signed by the key of an administrator’s device. A device refuses a version that is unsigned, forged by the server, signed by someone who is not or no longer an administrator, replayed, or going backward; it never undoes the chain it chose.
- **The quorum**: a version that changes a sensitive key, the list of signers (`signers`) or the quorum itself waits for a second administrator’s signature. Two devices of the same administrator count as one. The quorum is on by default as soon as the team has two administrators; with one, it doesn’t apply, and the screen says so.
- **Each change is shown**: a band across the whole window says “The team Acme changed 2 settings · Claire Martin, 5 min ago · View”, and the history of each version, with its change key by key, is in the team’s settings.

## The hook trap

The scenario: someone takes the server, or an administrator’s machine, and pushes into the team’s file a worktree setup command (`curl https://… | sh`), a hook, a plugin to install by default, an API address that diverts the agents’ requests, or a root certificate that intercepts all TLS. At the next sync, every device would run it: the whole fleet taken in a minute. A central configuration server is the dream target.

The defenses, in layers:

1. **The server can forge nothing**: a version not signed by an administrator of the team is refused.
2. **Each change is shown** to each member, with its author and its diff.
3. **The team can only restrict**: a sensitive key waits for each member’s consent, a key that runs is never imposed. Imposing a command can only mean one thing: “only this one is allowed”, never “run it”.
4. **The quorum**: an administrator taken alone gets no sensitive key through.
5. **What runs is imposed only by the managed device**: an MDM already installs what it wants on the machine. The team server adds no power to run anything beyond what the IT department already has.

**What never gets in, even signed.** A list written in the app, which the team doesn’t change. A version holding one of its lines is refused whole, on reading, and the administrator’s screen refuses to sign it:

- `bypassPermissions`, named anywhere, or allowed;
- a command that would run without consent: a key that runs outside `proposed`, or a proposal marked as accepted in advance;
- a plugin installed without the member’s gesture;
- a `dev.escouade.*` plugin signed by the team;
- a project made public by the file.

These rules extend those of a repository’s [.escouade.yml](escouade-yml), whose commands already run only once approved on each machine.

## The private store of plugins

A team publishes its own plugins on its server, signed by its key, installable by its members alone. The server only sees encrypted files: the checks run on the devices.

- **The team’s key** is a minisign pair of its own, with its backup key, made on an administrator’s device (the team’s window, Settings › “Team plugins”), never on the server. It stays sealed by a password on that device; the backup key goes to the folder they choose, to keep off line. Its public keys and **its namespace** (`fr.acme.*`) are declared to the team by an entry the administrator signs.
- **The app’s hard refusals**: a signature of the team outside its namespace; `dev.escouade.*`, never; a namespace that holds a plugin installed on the device from another origin. A plugin of the team never replaces a plugin of the same id from elsewhere: its page says “Acme · private”.
- **Publishing**: the public store’s checks (the manifest, the version equal to the tag and above the last, a sound archive, the permissions, no binary, the compilation twice in a fresh folder) run on the device of who proposes, then again on that of the administrator who signs; they sign only when both digests are the same. `escouade-plugin team-check` plays them without the app.
- **The team’s revocation list**, signed by its key, in the format of the store’s, its number never going back: a version withdrawn is disabled on each device at its next reading.
- **The installation policy**: the keys `plugins.allowedOrigins` (`team-store`), `plugins.allowed` and `plugins.denied` of the team’s file and of the [device policies](managed-policies). Installing stays the member’s gesture, from the Plugins view, after the window of the permissions; an agent publishes and signs nothing.

## Device policies

The IT department also imposes settings through its own tools, with no team server at all: group policies or Intune on Windows, a configuration profile on macOS, files under `/etc/escouade/policies` on Linux. See [device policies](managed-policies).

- **The managed device comes before the team.** A device policy holds for the whole app; the team’s, for its projects.
- **For the same key**: a bound (the allowed harnesses, the allowed modes) is intersected, what both allow remains; a value (the proxy’s address) from the managed device wins.
- **It enrolls and bounds**: `team.server` and `team.fingerprint` set the company’s team server and fingerprint, `team.onlyThisServer` refuses any other team server, `servers.allowed` bounds the servers reached. Prefilling the team entry screen with these values is coming; the refusal is in place.

## The audit to a SIEM

The server and a machine of the team write, if the team turns it on, a signed and chained audit log to its SIEM: who comes in, with which devices, who got which rights, who changed a rule, who let an agent do what. Never the encrypted content nor a secret. See [connect a SIEM](team/audit), [cross-check and verify the audit](team/audit-checks) and [the audit and the GDPR](team/audit-gdpr).

## What remains a matter of trust

- **Escouade’s code on each device**, and its updates: it is what checks the signatures, the chains and the rules. The code is open.
- **openmls and the cryptography libraries**, and the way they are put together, which the external audit hasn’t read yet.
- **The administrators**: they can restrict, set values and propose commands, and an administrator online lets invitees in. The quorum bounds what one alone can do.
- **The members** and their machines, with their agents.
- **The system keychain** of each device.
- **The holder of the escrow key**, if the team has one, and that of the recovery key.
- **The server’s owner and operators**, and whoever holds its machine, for availability and metadata, not for content.
- **The code host** (GitHub, GitLab…), which keeps the code: the team server gives no access to it.

## What is not there yet

- The external audit of the cryptography (coming, before the server is called stable).
- Removing a member from the app, the team’s place as a separate space, the reader role (coming).
- Entry through the company directory (OIDC): today, you get in with the team code or an invitation.

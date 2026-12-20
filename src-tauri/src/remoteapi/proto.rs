//! The messages of the remote API (`docs/REMOTE.md`, « L'API distante » of the spec): JSON in text frames, the bytes
//! of the channels (the terminals), of the raw answers and of the raw bodies in binary frames, all on one WebSocket.
//!
//! - The client's first message is the handshake ([`ToServer::Hello`]): its version (shown alone), the protocol it
//!   speaks ([`PROTOCOL`], ESC-834), its device token, and the session it had before a cut, if any. The server answers
//!   [`ToClient::Welcome`] (the session, kept or new, its own protocol and the commands it serves this device), or
//!   [`ToClient::Refused`] and closes. A client and a server go together by their protocols ([`verdict`]), never by
//!   their versions of Escouade; a client of before the protocols, which says none, by the same version alone.
//! - A call ([`ToServer::Call`]) has the id its answer takes back ([`ToClient::Reply`]); its arguments are the IPC's,
//!   by the same names; a channel is given as the IPC gives it, `__CHANNEL__:<id>`, an id the client chooses (unique in
//!   its session). A raw body (`attach_chunk`, `fs_write_bytes`) comes first in binary frames ([`Frame::Body`]), then
//!   the call says its length and its headers.
//! - What a channel is sent comes back as [`ToClient::Channel`] (JSON: the events of `subscribe`), or in a binary
//!   frame: a terminal's output, numbered ([`Frame::Term`]), or bytes outside the numbering ([`Frame::Channel`]: a
//!   replay of a screen, then [`ToClient::Mark`]).
//! - After a cut, the client resumes its terminals ([`ToServer::Resume`]: the end of the last bytes it received from
//!   each); a gap the server made when the client read too slowly is said ([`ToClient::Gap`]), as is a state to read
//!   again whole ([`ToClient::Resync`]).
//! - What the host publishes (a notification, the count of what waits: `host::HostEvent`) comes as
//!   [`ToClient::Host`].

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::time::Duration;

/// The path of the WebSocket: `ws://127.0.0.1:<port>/remote`.
pub const PATH: &str = "/remote";

/// The protocol of the remote API this build speaks (ESC-834, `docs/REMOTE.md`, « Le protocole et ses versions »): a
/// client and a server go together by it, never by their versions of Escouade.
///
/// - **A change that adds** (a new command, a new optional argument or field, a new event, a new message) leaves it as
///   it is: the server says what it serves in its `welcome` (`served`), and a client hides what a server does not
///   serve. Its note « additive » goes in the shape (`remoteapi/protocol-shape.txt`).
/// - **A change that breaks** (a command, an argument, a field or a message removed, renamed or of another type, a new
///   required argument) raises it, and [`MIN_CLIENT_PROTOCOL`] when the server no longer serves the one before.
///
/// `remoteapi_protocol_tests` holds the shape of the protocol and fails when it changes without one or the other. The
/// clients say the same numbers: `src/lib/protocol.ts` (the window, the browser's page, the PWA, the phone's app) and
/// `crates/escouade-mobile/src/car/conn.rs` (the phone's car); a test checks they follow.
pub const PROTOCOL: u32 = 3;

/// The oldest protocol of a client this server still serves. Still 1 at 2 (ESC-848): protocol 2 took away the commands of
/// the Docs (the discussions, Planifier, the documents, the decisions, the docs branch, the conflicts of the team's docs),
/// which no client of protocol 1 but a window of before used; the phone, the PWA and the car call none of them, and a
/// window of before that does is answered `unknown-command`, as any command a server does not have. Still 1 at 3
/// (ESC-909): the code of a device of the account and the recovery key are the desktop's alone, which the phone, the PWA
/// and the car never called, and which a window of before is refused by name.
pub const MIN_CLIENT_PROTOCOL: u32 = 1;

/// The oldest protocol of a server a client of this build still speaks to.
pub const MIN_SERVER_PROTOCOL: u32 = 1;

/// The protocols a server speaks: its own, and the oldest of a client it serves. [`Protocols::OURS`] but in a build of
/// development's e2e (`ESCOUADE_SERVER_TEST_PROTOCOL`: an older or a newer server).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocols {
    pub protocol: u32,
    pub min_client: u32,
}

impl Protocols {
    pub const OURS: Protocols = Protocols {
        protocol: PROTOCOL,
        min_client: MIN_CLIENT_PROTOCOL,
    };

    /// `N` (its protocol; the oldest client's, ours or N if older) or `MIN-N`, as `ESCOUADE_SERVER_TEST_PROTOCOL` says.
    pub fn parse(text: &str) -> Option<Protocols> {
        let text = text.trim();
        let (min, protocol) = match text.split_once('-') {
            Some((min, n)) => (Some(min.trim().parse().ok()?), n.trim().parse().ok()?),
            None => (None, text.parse().ok()?),
        };
        let min_client = min.unwrap_or(MIN_CLIENT_PROTOCOL.min(protocol));
        (min_client <= protocol).then_some(Protocols {
            protocol,
            min_client,
        })
    }
}

/// The side to update (`Refused`'s `update`).
pub const UPDATE_CLIENT: &str = "client";
pub const UPDATE_SERVER: &str = "server";

/// Whether a server of `server`'s protocols, at the version `server_version`, takes a client at `client_version` that
/// says it speaks the protocols `client` (its own, and the oldest of a server it speaks to; none: a client of before
/// the protocols). `None`: taken; else the side to update, [`UPDATE_CLIENT`] or [`UPDATE_SERVER`].
///
/// - A client of before the protocols (the phone's apps already installed) keeps the rule of before them: the same
///   version, exactly, else the client is the one to update (ESC-834: nothing more open for it).
/// - Another client: taken when the two ranges meet, whatever their versions. Its protocol older than the server
///   serves: the client to update; the oldest server it speaks to newer than this one: the server.
pub fn verdict(
    server: Protocols,
    server_version: &str,
    client_version: &str,
    client: Option<(u32, u32)>,
) -> Option<&'static str> {
    match client {
        None => (client_version != server_version).then_some(UPDATE_CLIENT),
        Some((protocol, min_server)) => {
            // A minimum past its own protocol is none a client can keep: its own is the most it may ask.
            let min_server = min_server.min(protocol);
            if protocol < server.min_client {
                Some(UPDATE_CLIENT)
            } else if min_server > server.protocol {
                Some(UPDATE_SERVER)
            } else {
                None
            }
        }
    }
}

/// Whether a client of this build speaks to a server that says `protocol` in its `welcome` (none: a server of before
/// the protocols, which took it by its version alone): `Some(UPDATE_SERVER)` when that server is too old.
pub fn client_verdict(protocol: Option<u32>) -> Option<&'static str> {
    match protocol {
        Some(p) if p < MIN_SERVER_PROTOCOL => Some(UPDATE_SERVER),
        _ => None,
    }
}

/// The header in which a phone's native proxy writes its device token (ESC-570, SR1-15): the WebView's JavaScript never
/// holds it and gives an empty token in its handshake. `crates/escouade-mobile/src/tunnel/gate.rs` writes the same.
pub const DEVICE_HEADER: &str = "x-escouade-device";

/// The largest message the server reads, and the largest it sends: a message past it closes the connection; an answer
/// or a body past it goes in parts.
pub const MAX_MESSAGE: usize = 16 << 20;

/// The largest raw body of a call (`fs_write_bytes`: a file of the editor, 64 MB at most, as `fs_read_bytes`).
pub const MAX_BODY: usize = 64 << 20;

/// The time the client has to send its handshake once the WebSocket is open.
pub const HELLO_WAIT: Duration = Duration::from_secs(10);

/// The longest session id a client may give back.
pub const MAX_SESSION: usize = 64;

/// The most channels a client resumes in one message.
pub const MAX_RESUME: usize = 1024;

/// The most headers of a raw call, and their sizes.
pub const MAX_HEADERS: usize = 32;
pub const MAX_HEADER_NAME: usize = 64;
pub const MAX_HEADER_VALUE: usize = 8 << 10;

/// The close code of a connection that read nothing for too long, or let too much wait unread.
pub const CLOSE_SLOW: u16 = 4002;

/// The `Origin` a connection may come with: none (a program of its own), or the page of Escouade's own window
/// (`tauri://localhost` under macOS and Linux, `http://tauri.localhost` under Windows). Any other is a web page of the
/// machine: refused.
pub const ORIGINS: &[&str] = &[
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

/// The origin of the Android app's WebView (SR1-09, ESC-631): a name of its own (`apps/mobile/scripts/android-hostname.mjs`),
/// under `.invalid`, which no site has (RFC 6761), in place of `https://localhost`, which any page served on port 443
/// of a machine has.
pub const ANDROID_ORIGIN: &str = "https://app.escouade.invalid";

/// The `Origin`s an app of the phone comes with besides (ESC-567), through the phone's tunnel alone: its WebView's
/// (Capacitor's, under iOS and Android), those of an app built before its own name too. Never on the loopback, where
/// they would be a page of the machine.
pub const PHONE_ORIGINS: &[&str] = &[
    "capacitor://localhost",
    ANDROID_ORIGIN,
    "https://localhost",
    "http://localhost",
];

/// The `Origin`s an app of the phone comes with through Tailscale (SR1-09, ESC-631): its WebView's alone, never a
/// `localhost` of any kind, which a web page of another machine of the tailnet may be served from. (No browser makes
/// `capacitor://`.)
pub const TAILSCALE_ORIGINS: &[&str] = &["capacitor://localhost", ANDROID_ORIGIN];

/// A terminal to resume: its channel, and the end of the last bytes the client received of it (none: nothing yet).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    pub channel: u32,
    #[serde(default)]
    pub after: Option<u64>,
}

/// What the client sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum ToServer {
    /// The handshake: the client's version (the app's, `2.3.0`: shown, compared for a client of before the protocols
    /// alone), its device's token, and the session it had before a cut (its terminals are resumed in it).
    ///
    /// `protocol` and `minProtocol` (ESC-834): the protocol the client speaks ([`PROTOCOL`]) and the oldest of a server
    /// it speaks to ([`MIN_SERVER_PROTOCOL`]); none from a client of before them, taken at the same version alone.
    Hello {
        version: String,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<u32>,
        #[serde(
            default,
            rename = "minProtocol",
            skip_serializing_if = "Option::is_none"
        )]
        min_protocol: Option<u32>,
    },
    /// A command, `cmd`, with the IPC's arguments. `body`: the length of its raw body, sent before in binary frames
    /// ([`Frame::Body`]), with its `headers`.
    Call {
        id: u64,
        cmd: String,
        #[serde(default)]
        args: Map<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<u64>,
        #[serde(default, skip_serializing_if = "Map::is_empty")]
        headers: Map<String, Value>,
    },
    /// The terminals of the session to take over again, each from where the client stopped.
    Resume { channels: Vec<Resume> },
    /// In place of the handshake, a new device's first connection (ESC-514): the pairing code `escouade-server pair`
    /// showed (`remoteapi::pairing`), and the name the user gives the device. Answered by [`ToClient::Paired`] (its
    /// token, given once) or [`ToClient::Refused`] (`pairing`), then closed: the device connects again with its token.
    ///
    /// `key` (ESC-570): a phone's public key (X25519, base64), made by its native side. The device's token is then
    /// derived on both sides from the secret they share (`pairing::derive`), never sent: [`ToClient::Paired`] gives
    /// the core's public key in its place.
    ///
    /// `publicKey` (BC-2, ESC-711): a browser's key (ECDSA P-256, SPKI in base64), made by WebCrypto and never
    /// extractable, with `browser`, the browser's name. From the browser's page alone (its `Origin`): the device has no
    /// token, [`ToClient::Paired`] gives none, and it connects by [`ToServer::Prove`].
    Pair {
        code: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        #[serde(default, rename = "publicKey", skip_serializing_if = "Option::is_none")]
        public_key: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        browser: Option<String>,
        /// `scope` (ESC-5): with a browser's key, the scope the page asks for its device, never more than its code's:
        /// `phone` for the phone's app served as a PWA (`/m/`), as narrow as the app of the stores; none, a computer's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<super::Scope>,
        /// `desk` (EX-3, ESC-875): a computer's key, reached over https (`escouade-owner:ed25519:…`, the public half of
        /// the key its keychain keeps). The device has no token, [`ToClient::Paired`] gives none, and it connects by
        /// [`ToServer::Prove`] with its `address`. Never with `key` nor `publicKey`; a computer's code alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desk: Option<String>,
    },
    /// In place of the handshake, a device of a key: a browser's (BC-2), from the browser's page alone; a computer's
    /// over https (EX-3), with `address`, the address it reached (its host the request's `Host`). Its id, the client's
    /// version, the session it had before a cut, and what it proves itself for: a connection; `forget` (« Oublier ce
    /// serveur », the device revoked once proven); `update` (the server's update to that version, ESC-702); `rotate`
    /// (the server's own certificate renewed, EX-0). Answered by [`ToClient::Challenge`], which the client signs
    /// ([`ToServer::Proof`]), then by [`ToClient::Welcome`] (or [`ToClient::Unpaired`], [`ToClient::UpdateAsked`],
    /// [`ToClient::CertificateRotated`]) or [`ToClient::Refused`] (`token`).
    ///
    /// `protocol` and `minProtocol` (ESC-834): as [`ToServer::Hello`]'s.
    Prove {
        version: String,
        device: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        forget: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<u32>,
        #[serde(
            default,
            rename = "minProtocol",
            skip_serializing_if = "Option::is_none"
        )]
        min_protocol: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rotate: bool,
    },
    /// The answer to [`ToClient::Challenge`]: the challenge answered, and its signature by the device's key (ECDSA
    /// P-256 with SHA-256, `r || s` in base64) of `remoteapi::proof::message`.
    Proof {
        challenge: String,
        signature: String,
    },
    /// In place of the handshake, a device that forgets the server (ESC-537, « Retirer un serveur de ce poste »): its
    /// token, which the server revokes (its own name said as who revoked it); answered by [`ToClient::Unpaired`] or
    /// [`ToClient::Refused`] (`token`), then closed.
    Unpair { token: String },
    /// In place of the handshake, a computer's device refused for its version asks the server to put itself at
    /// `version` (ESC-702, « Mettre à jour le serveur »): the same update as the automatic one, signed, never older than
    /// the server, restarted at rest. A device of the scope `computer` alone (a phone is refused with `scope`);
    /// answered by [`ToClient::UpdateAsked`] or [`ToClient::Refused`] (`token`, `scope`, `update`), then closed.
    UpdateServer { token: String, version: String },
    /// A computer renews the server's own certificate (EX-0, `docs/TEAM-MULTI.md` § 4.5): a new key, the statement signed by
    /// the old one and added to the chain of `/.well-known/escouade`, the old key erased; the devices that pinned it follow
    /// without asking. A device of the scope `computer` alone; answered by [`ToClient::CertificateRotated`] or
    /// [`ToClient::Refused`] (`token`, `scope`, `unavailable` when it holds no certificate of its own), then closed.
    RotateCertificate { token: String },
    /// After the handshake, a measure of the way to the server and back (ESC-537: the latency the status bar says):
    /// answered at once by [`ToClient::Pong`] with the same `id`.
    Ping { id: u64 },
    /// In place of the handshake, the claim of a new server by its first device (EX-2, `docs/TEAM-MULTI.md` § 5),
    /// without `escouade-server pair`: `address`, the server's address as the client typed it (its host is the
    /// request's `Host`), `name`, the device's.
    ///
    /// - `key`, the owner's key inscribed in `ESCOUADE_OWNER` (`escouade-owner:ed25519:…`): answered by
    ///   [`ToClient::ClaimChallenge`], which the client signs ([`ToServer::Proof`], `remoteapi::claim::message`);
    /// - or `code`, the claim code the server wrote in its log, without `ESCOUADE_OWNER`;
    /// - or `setup` (ESC-977), the setup key posed in `ESCOUADE_SETUP_KEY`, never sent: answered by
    ///   [`ToClient::ClaimChallenge`], which the client proves ([`ToServer::Proof`], its `signature` the HMAC-SHA-256
    ///   under the key of `escouade_cert::setup::message`, base64url), with `desk`, the device's key it binds.
    ///
    /// Then [`ToClient::Paired`] (a computer's device and its token) or [`ToClient::Refused`] (`claim`, with its
    /// `reason`), and closed.
    ///
    /// `desk` (EX-3, ESC-875): the computer's key its device will prove itself by over https (as [`ToServer::Pair`]'s):
    /// the device has no token then, and [`ToClient::Paired`] gives none.
    Claim {
        version: String,
        address: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desk: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        setup: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<u32>,
        #[serde(
            default,
            rename = "minProtocol",
            skip_serializing_if = "Option::is_none"
        )]
        min_protocol: Option<u32>,
    },
}

/// The machine a server runs on (ESC-537), as the client says it: « escouade@vps.example.net ».
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Machine {
    /// Its name on its network (`gethostname`).
    pub host: String,
    /// The account the server runs as.
    pub user: String,
    /// Its system, as the window names it (`windows`, `mac`, `linux`, ESC-733): the install command of a harness
    /// the window shows is this system's, not the client's. Empty from a server of before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub os: String,
}

/// A device's token refused because it was revoked (ESC-537): when, and by whom (the name of the device that asked
/// for it; none: the server itself, `escouade-server devices revoke`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revoked {
    /// The name of the device revoked.
    pub device: String,
    /// When (ms since the epoch).
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// What the server sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum ToClient {
    /// The handshake passed: the server's version, the client's name for this connection, its device's name, its
    /// session (`resumed`: the one it gave, whose terminals it may resume), the desktop's commands.
    Welcome {
        version: String,
        client: String,
        device: String,
        #[serde(default)]
        session: String,
        #[serde(default)]
        resumed: bool,
        /// The desktop's commands (`desk-only` here): a client that has a desktop of its own does them there.
        #[serde(default)]
        desk: Vec<String>,
        /// The server keeps its secrets (the keys of the integrations, of Cursor, of the voices and of the plugins) in a
        /// file of its data readable by its owner alone, not in a keychain (`escouade-server`, ESC-514): the client says
        /// so where they are given.
        #[serde(default, rename = "secretsInFile")]
        secrets_in_file: bool,
        /// The machine the server runs on (ESC-537): what the title bar and a terminal's head say. None from a window's
        /// own core.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        machine: Option<Machine>,
        /// A session taken again (`resumed`): the events of the state emitted since its client left (ESC-538,
        /// « Reconnecté à Travail · 12 événements rattrapés »). The state itself is read again whole.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        missed: Option<u64>,
        /// The server's protocol (ESC-834, [`PROTOCOL`]), and the oldest of a client it serves: a client checks the first
        /// against its own range ([`client_verdict`]). 0 from a server of before them.
        #[serde(default)]
        protocol: u32,
        #[serde(default, rename = "minProtocol")]
        min_protocol: u32,
        /// The commands the server serves this connection (ESC-834): those of the list served at a distance, within its
        /// device's scope. A client hides or disables what is not here rather than fail on it (a server of an older
        /// protocol, or of the same one before a command was added). None from a server of before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        served: Option<Vec<String>>,
    },
    /// The device forgot the server (ESC-537): its token is revoked. The connection then closes.
    Unpaired {},
    /// The server's update asked (ESC-702): it puts `to` in place, then restarts once at rest. The connection closes.
    UpdateAsked { to: String },
    /// The server's certificate renewed (EX-0): the old fingerprint and the new one (SHA-256 of their SPKI, in base32 by
    /// groups of four). The connection closes.
    CertificateRotated { old: String, new: String },
    /// The answer to [`ToServer::Ping`].
    Pong { id: u64 },
    /// What a browser's device signs to connect (BC-2): 32 bytes at random (base64url), for this connection alone,
    /// worth `remoteapi::proof::CHALLENGE_LIFE`, once.
    Challenge { challenge: String },
    /// What the owner's key signs to claim the server (EX-2): the challenge (32 bytes at random, base64url, for this
    /// connection alone), the server's id (hexadecimal) and, when it serves its own certificate, its fingerprint
    /// (hexadecimal) with, when `ESCOUADE_CLAIM_KEY` is set, the HMAC-SHA-256 of it under that key
    /// (`escouade_cert::proof::claim_mac`, hexadecimal): the client checks it against the certificate it sees before
    /// it signs or pins anything. To a claim by the setup key (ESC-977), `setupMac`: the HMAC-SHA-256 of the
    /// fingerprint under that key (`escouade_cert::setup::fingerprint_mac`, hexadecimal), checked the same way.
    ClaimChallenge {
        challenge: String,
        server: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mac: Option<String>,
        #[serde(default, rename = "setupMac", skip_serializing_if = "Option::is_none")]
        setup_mac: Option<String>,
    },
    /// The pairing passed (ESC-514): the new device and its token, which the client keeps and gives at each handshake
    /// from now on. Given once; the connection then closes.
    /// For a phone that gave its key (ESC-570), `token` is empty and `key` is the core's public key: the phone derives
    /// the token itself.
    Paired {
        device: super::devices::Device,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    /// The connection refused, then closed: `code` says why (`remoteapi::codes`). For `version`, both versions and
    /// which one to update (`server` or `client`, by their protocols: [`verdict`]), for the client to offer « Mettre à
    /// jour le serveur ».
    #[serde(rename_all = "camelCase")]
    Refused {
        code: String,
        error: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server_version: Option<String>,
        /// With `serverVersion` (ESC-834): the server's protocol and the oldest of a client it serves, for a client
        /// not paired yet to tell whether they go together. None from a server of before them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_protocol: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<String>,
        /// With `update` at `server` (ESC-515): how to put the server at the client's version, for the client to offer
        /// it (the screen is the client's).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server_update: Option<ServerUpdate>,
        /// For `pairing` (ESC-537): why, for the client to say it in its words (`none`, `expired`, `wrong`, `tries`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// For `token` (ESC-537): the token was a device's, revoked; when and by whom.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revoked: Option<Revoked>,
    },
    /// The answer to the call `id`: `ok` (its value, `null` for none), or `error` (as the IPC gives it: a text for
    /// most) with `code` when the remote API refused it. An answer in bytes comes in binary frames instead.
    Reply {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ok: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
    /// A message of the channel `channel`, in JSON.
    Channel { channel: u32, data: Value },
    /// The output of the terminal of `channel` is numbered from `end` on, after a replay of its screen.
    Mark { channel: u32, end: u64 },
    /// `bytes` of the terminal of `channel` left its ring before the client could have them: what follows is all
    /// that is kept.
    Lost { channel: u32, bytes: u64 },
    /// The replay of a resume of `channel` is over (`ended`: its program ended; `gone`: no such terminal in the
    /// session, nothing to resume).
    Resumed {
        channel: u32,
        #[serde(default)]
        ended: bool,
        #[serde(default)]
        gone: bool,
    },
    /// The client read too slowly: some output of the terminal of `channel` was not sent. To resume.
    Gap { channel: u32 },
    /// The client read too slowly: events of the state were not sent. To read it again whole (`subscribe`).
    Resync {},
    /// What the host published (`host::HostEvent`).
    Host { event: Value },
    /// A message the server could not take (no call to answer): `code` says why.
    Error { code: String, error: String },
}

/// The kinds of the binary frames: a byte, then the id (8 bytes, big-endian), then the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// The bytes sent on a channel outside the numbering (a replay of a screen).
    Channel = 1,
    /// The answer in bytes to a call (`tauri::ipc::Response`), or its last part.
    Reply = 2,
    /// A terminal's output, numbered: after the id, the end of these bytes (8 bytes, big-endian), then the bytes.
    Term = 3,
    /// A part of an answer in bytes past [`MAX_MESSAGE`], before its last ([`Frame::Reply`]).
    ReplyPart = 4,
    /// From the client: a part of the raw body of the call of this id, before the call.
    Body = 5,
    /// From a phone (CAR-3, `docs/CAR.md` § 8.6): a packet of the sound of a call from the car (Opus), on the channel of
    /// its `car_voice_open`.
    Voice = 6,
}

/// The length of a binary frame's head.
pub const FRAME_HEAD: usize = 9;

/// A binary frame of `kind` for `id`.
pub fn frame(kind: Frame, id: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEAD + bytes.len());
    out.push(kind as u8);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(bytes);
    out
}

/// A terminal's output on `channel`, its bytes ending at `end`.
pub fn term_frame(channel: u32, end: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEAD + 8 + bytes.len());
    out.push(Frame::Term as u8);
    out.extend_from_slice(&u64::from(channel).to_be_bytes());
    out.extend_from_slice(&end.to_be_bytes());
    out.extend_from_slice(bytes);
    out
}

/// A binary frame read back: its kind, its id, its bytes (for [`Frame::Term`], the end first).
pub fn read_frame(bytes: &[u8]) -> Option<(Frame, u64, &[u8])> {
    if bytes.len() < FRAME_HEAD {
        return None;
    }
    let kind = match bytes[0] {
        1 => Frame::Channel,
        2 => Frame::Reply,
        3 => Frame::Term,
        4 => Frame::ReplyPart,
        5 => Frame::Body,
        6 => Frame::Voice,
        _ => return None,
    };
    let id = u64::from_be_bytes(bytes[1..FRAME_HEAD].try_into().ok()?);
    Some((kind, id, &bytes[FRAME_HEAD..]))
}

/// The end and the bytes of a [`Frame::Term`]'s rest.
pub fn read_term(rest: &[u8]) -> Option<(u64, &[u8])> {
    let end = u64::from_be_bytes(rest.get(..8)?.try_into().ok()?);
    Some((end, &rest[8..]))
}

/// The frames of an answer in bytes to `id`: parts of [`MAX_MESSAGE`] at most, the last one a [`Frame::Reply`].
pub fn reply_frames(id: u64, bytes: &[u8]) -> Vec<Vec<u8>> {
    let piece = MAX_MESSAGE - FRAME_HEAD;
    if bytes.len() <= piece {
        return vec![frame(Frame::Reply, id, bytes)];
    }
    let pieces: Vec<&[u8]> = bytes.chunks(piece).collect();
    let last = pieces.len() - 1;
    pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let kind = if i == last {
                Frame::Reply
            } else {
                Frame::ReplyPart
            };
            frame(kind, id, p)
        })
        .collect()
}

/// The text of a `Reply` whose value `json` is already JSON (Tauri's answer): put in as it is, never parsed again.
pub fn reply_ok(id: u64, json: &str) -> String {
    format!(r#"{{"t":"reply","id":{id},"ok":{json}}}"#)
}

/// The text of a `Channel` message whose data `json` is already JSON (an event, serialized once).
pub fn channel_json(channel: u32, json: &str) -> String {
    format!(r#"{{"t":"channel","channel":{channel},"data":{json}}}"#)
}

/// How a server is put at a client's version (ESC-515): `command`, `escouade-server update --to <version>` run on the
/// server (it checks the signature and waits for the turns), or `image`, a new image of the container (the server
/// never changes itself there), and what to run; `coolify` (ESC-1), a new image that Coolify's button pulls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerUpdate {
    pub how: String,
    pub command: String,
}

/// Where a server of the image runs, when it can tell (ESC-1): the shortest gesture of a new image is that platform's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    /// Coolify: Advanced › Pull Latest Images & Restart.
    Coolify,
}

/// The image of the server (`deploy/Dockerfile`, published by the Release).
pub const SERVER_IMAGE: &str = "ghcr.io/guillaume-gagnaire/escouade/escouade-server";

/// How to put this server at `client`'s version: `in_image`, it runs in the image of Escouade.
pub fn server_update(client: &str, in_image: bool) -> ServerUpdate {
    let version: String = client
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .take(32)
        .collect();
    if in_image {
        ServerUpdate {
            how: match crate::server::admin::platform() {
                Some(Platform::Coolify) => "coolify".into(),
                None => "image".into(),
            },
            command: crate::server::autoupdate::image_command(),
        }
    } else {
        ServerUpdate {
            how: "command".into(),
            command: format!("escouade-server update --to {version}"),
        }
    }
}

/// Two versions of Escouade compared with their pre-release (ESC-834): `2.3.0-beta.11 < 2.3.0-beta.13 < 2.3.0`, by
/// semantic versioning; a version semver does not read (`2.3`, a test's) by its numbers, then its pre-release's.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    match (
        semver::Version::parse(a.trim()),
        semver::Version::parse(b.trim()),
    ) {
        (Ok(a), Ok(b)) => a.cmp_precedence(&b),
        _ => loose(a).cmp(&loose(b)),
    }
}

/// A version semver does not read: its three numbers, then whether it has no pre-release, then the parts of its
/// pre-release (a number before a word).
fn loose(v: &str) -> (Vec<u64>, bool, Vec<(u64, String)>) {
    let v = v.trim().split('+').next().unwrap_or_default();
    let (core, pre) = match v.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (v, None),
    };
    let mut numbers: Vec<u64> = core
        .split('.')
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    numbers.resize(3, 0);
    let parts = pre
        .map(|p| {
            p.split('.')
                .map(|x| match x.parse::<u64>() {
                    Ok(n) => (n, String::new()),
                    Err(_) => (u64::MAX, x.to_string()),
                })
                .collect()
        })
        .unwrap_or_default();
    (numbers, pre.is_none(), parts)
}

/// Which side is behind by its version (with its pre-release, ESC-834): the client when it is older than the server,
/// else the server. The side a refusal of the handshake asks to update is its protocols' ([`verdict`]).
pub fn to_update(server: &str, client: &str) -> &'static str {
    if compare_versions(client, server) == std::cmp::Ordering::Less {
        UPDATE_CLIENT
    } else {
        UPDATE_SERVER
    }
}

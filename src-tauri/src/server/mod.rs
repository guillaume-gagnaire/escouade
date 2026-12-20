//! `escouade-server` (ESC-514, `docs/REMOTE.md`, « Le mode serveur »): the core without a window, for a machine that has
//! no desktop (a VPS, a container). It holds the data folder (`headless::InstanceLock`), loads the core
//! (`Headless::start_with`, its secrets in a file: `secrets`), serves the remote API on 127.0.0.1 (`Headless::serve_remote`),
//! writes its log (`logs`: the standard output and a file that turns), and stops cleanly at SIGTERM (the agents'
//! turns cut, the state written, as when the app quits: `Core::shutdown`).
//!
//! Its commands:
//! - `escouade-server [run]`: the server;
//! - `escouade-server pair`: a pairing code for a new device, once and briefly (`remoteapi::pairing`);
//! - `escouade-server devices [list]`, `devices revoke <id>`: the paired devices;
//! - `escouade-server team pair <serveur> <CODE> [--name <nom>]` (OE-1): the machine enters a team as a machine of the
//!   team (the role of service), by the short code an administrator shows (`teampair`);
//! - `escouade-server team audit [on|off|status|export <dossier>]` (AU-5): the audit machine of the teams it emits the
//!   audit of, to the outputs of the team server's options (`--audit-file`, `--audit-stdout`, `--audit-syslog`,
//!   `--audit-syslog-ca`, `--audit-cef`), the server's keys inscribed (`--server-key`): `teamauditor.rs`;
//! - `escouade-server team overseer [on|off|status] [--model <modèle>] [--engine <harness>]` (OE-3): the team's Overseer
//!   on this machine of the team, turned on or off in its setting (`teams/overseer.json`, read again by a server that
//!   runs), and what the server says of it (`teams/overseer.status.json`): running under the lease, or waiting;
//!   `team overseer stop` (OE-5) stops it on this machine, without the server: its agent at once, its agents at the end
//!   of their turn, nothing launched until `on`;
//! - `escouade-server health`: whether the server of the folder runs and still answers (the image's `HEALTHCHECK`);
//! - `escouade-server status [--json]` (ESC-706): what the server of the folder says of itself, where its API listens
//!   (its socket or its port);
//! - `escouade-server update [--to X.Y.Z [--downgrade]] [--beta] [--now] [--check]`: the server at a signed version (`update`);
//! - `escouade-server config [automatic on|off] [channel stable|beta]` (ESC-702): the automatic update and its channel,
//!   the server's settings (`autoupdate`);
//! - `escouade-server phone [status]`, `phone on [PORT]`, `phone off`, `phone add NAME [--endpoint HOST]`,
//!   `phone remove ID` (ESC-567): the phone's tunnel, its file changed, read again by a server that runs; `add` prints
//!   the phone's WireGuard config and its QR code for the user alone (the official WireGuard app, until MO-4's pairing);
//! - `escouade-server via <host> <port>` (RP-1): `ssh`'s `ProxyCommand` through the gate (`escouade_gate::via`), which
//!   the core puts in `GIT_SSH_COMMAND` and `core.sshCommand`; nothing else read, nothing logged;
//! - `--gate` (`ESCOUADE_SERVER_GATE`, RP-1): the gate of the private network on 127.0.0.1, the agents' one proxy
//!   (`privatenet`); off by default;
//! - `--gate-loopback` (`ESCOUADE_SERVER_GATE_LOOPBACK`, RP-7), in the image: the gate also on an address `127.77.x.y`
//!   of each host of the projects' lists, on its port, for what ignores the proxies (`escouade_gate::loopback`); off by
//!   default, the gate with it; `escouade-server gate-hosts`: the Compose's `extra_hosts` for the lists of the data
//!   folder (nothing writes `/etc/hosts`);
//! - `--socket <path>` (`ESCOUADE_SERVER_SOCKET`, ESC-706): the API on a Unix socket in a folder `0700` of its user's, in
//!   place of the port (`socket`: the folder and those above checked, a lock, a dead socket replaced, `0600`); it and
//!   `--port`/`--listen` exclude each other; refused under Windows;
//! - `--connector-listen <adresse:port>` (`ESCOUADE_SERVER_CONNECTOR_LISTEN`, RP-4): the connectors' entry, off by
//!   default, which speaks their protocol alone (never the remote API), and the gate with it (`privateentry`);
//!   `--connector-cert`, `--connector-key` (a certificate of its own, else behind a TLS proxy), `--connector-url`
//!   (its address as the connectors reach it);
//! - `escouade-server connector pair <nom>`, `connectors [list]`, `connectors remove <nom>` (RP-4): a connector's
//!   pairing code (8 letters, 10 minutes, once), the connectors paired and their state, one removed;
//! - `--data-dir <folder>` (else `~/.escouade`), `--port <n>` (else [`DEFAULT_PORT`]), `--listen <address>` (another
//!   interface than 127.0.0.1: for Docker, behind a tunnel or a proxy; it warns), `--allow-host <name>` (a `Host`
//!   the API takes besides the loopback's: the name a TLS proxy serves it under), `--trust-proxy <address>` (a proxy
//!   whose `X-Forwarded-For` says where a connection comes from: its clients' failures counted apart, SR1-04),
//!   `--browser` (BC-1: the page of the browser's client on the API's port, off by default), `--debug`, `--version`,
//!   `--help`.
//! - Their variables, for a container (ESC-515): `ESCOUADE_SERVER_DATA`, `ESCOUADE_SERVER_PORT`, `ESCOUADE_SERVER_LISTEN`,
//!   `ESCOUADE_SERVER_ALLOW_HOSTS` (names separated by commas), `ESCOUADE_SERVER_TRUST_PROXIES` (addresses separated by
//!   commas), `ESCOUADE_SERVER_GATE` and `ESCOUADE_SERVER_BROWSER` (`1`); an option given wins over its variable. So
//!   `docker exec <container> escouade-server pair` finds the folder of the server it runs beside.
//! - Its exit codes (BC-6): 1 a failure, [`EXIT_INVALID`] the arguments or the configuration refused, [`EXIT_HELD`] the
//!   data folder held by another server; `install.sh`'s units do not start the last two again.
//!
//! Built without the desktop (`cargo build --bin escouade-server --no-default-features`: no WebKit, no GTK, docs/CRATES.md
//! § 14); it builds with it too (the e2e under Windows).

pub mod admin;
pub mod autoupdate;
pub mod backup;
pub mod cert;
pub mod logs;
pub mod restore;
pub mod secrets;
pub mod socket;
pub mod status;
pub mod teampair;
pub mod update;

use crate::headless::Headless;
use crate::host::HeadlessHost;
use crate::paths::DataDir;
use crate::remoteapi::devices::Devices;
use crate::remoteapi::page::Page;
use crate::remoteapi::pairing;
use crate::remoteapi::server::{Limits, Listen, RemoteApi};
use anyhow::{anyhow, bail, Context, Result};
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

/// The port of the remote API when `--port` gives none.
pub const DEFAULT_PORT: u16 = 46480;

/// The exit codes (BC-6), stable, said by `--help`: 0 done; [`EXIT_FAILED`] a failure, which systemd starts again;
/// [`EXIT_INVALID`] and [`EXIT_HELD`] what starting again would not change, which the units of `install.sh` name in
/// `RestartPreventExitStatus`.
pub const EXIT_FAILED: i32 = 1;
/// The arguments or the configuration refused (an unknown option, `--browser` on a program without its page…).
pub const EXIT_INVALID: i32 = 2;
/// The data folder held by another server (`headless::FolderHeld`), or its socket (`--socket`: [`Held`]).
pub const EXIT_HELD: i32 = 3;

/// What another server holds besides the data folder (the socket of `--socket`, ESC-706): `escouade-server` exits with
/// [`EXIT_HELD`].
#[derive(Debug)]
pub struct Held(pub String);

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Held {}

/// A refusal of the arguments or of the configuration: `escouade-server` exits with [`EXIT_INVALID`].
#[derive(Debug)]
pub struct Invalid(pub String);

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Invalid {}

/// The exit code of an error: [`EXIT_HELD`], [`EXIT_INVALID`] or [`EXIT_FAILED`], whatever context wraps it.
pub fn exit_code(e: &anyhow::Error) -> i32 {
    if e.chain()
        .any(|c| c.is::<crate::headless::FolderHeld>() || c.is::<Held>())
    {
        EXIT_HELD
    } else if e.chain().any(|c| c.is::<Invalid>()) {
        EXIT_INVALID
    } else {
        EXIT_FAILED
    }
}

/// The variables that stand for the options (an option given wins).
pub const DATA_VAR: &str = "ESCOUADE_SERVER_DATA";
pub const PORT_VAR: &str = "ESCOUADE_SERVER_PORT";
pub const LISTEN_VAR: &str = "ESCOUADE_SERVER_LISTEN";
pub const HOSTS_VAR: &str = "ESCOUADE_SERVER_ALLOW_HOSTS";
pub const PROXIES_VAR: &str = "ESCOUADE_SERVER_TRUST_PROXIES";
/// `--socket` (ESC-706): the path of the Unix socket, in place of the port.
pub const SOCKET_VAR: &str = "ESCOUADE_SERVER_SOCKET";
/// `--gate` (RP-1): `1`, `true`, `on` or `yes`.
pub const GATE_VAR: &str = "ESCOUADE_SERVER_GATE";
/// `--gate-loopback` (RP-7): `1`, `true`, `on` or `yes`.
pub const GATE_LOOPBACK_VAR: &str = "ESCOUADE_SERVER_GATE_LOOPBACK";
/// `--browser` (BC-1): `1`, `true`, `on` or `yes`.
pub const BROWSER_VAR: &str = "ESCOUADE_SERVER_BROWSER";
/// `--connector-listen` and its company (RP-4).
pub const CONNECTOR_LISTEN_VAR: &str = "ESCOUADE_SERVER_CONNECTOR_LISTEN";
pub const CONNECTOR_CERT_VAR: &str = "ESCOUADE_SERVER_CONNECTOR_CERT";
pub const CONNECTOR_KEY_VAR: &str = "ESCOUADE_SERVER_CONNECTOR_KEY";
pub const CONNECTOR_URL_VAR: &str = "ESCOUADE_SERVER_CONNECTOR_URL";
/// `--tls-cert`, `--tls-key` (EX-0): a certificate given, in place of its own.
pub const TLS_CERT_VAR: &str = "ESCOUADE_SERVER_TLS_CERT";
pub const TLS_KEY_VAR: &str = "ESCOUADE_SERVER_TLS_KEY";
/// `--behind-proxy` (EX-0): `1`, `true`, `on` or `yes`.
pub const BEHIND_PROXY_VAR: &str = "ESCOUADE_SERVER_BEHIND_PROXY";
/// `--owner` (EX-2): the owner's key a new server waits for, `escouade-owner:ed25519:…`.
pub const OWNER_VAR: &str = crate::remoteapi::claim::OWNER_VAR;
/// The proof of the fingerprint at the claim (EX-2): 32 bytes drawn by Escouade, never an option of the command line.
pub const CLAIM_KEY_VAR: &str = crate::remoteapi::claim::CLAIM_KEY_VAR;
/// The setup key the user posed (ESC-977): a UUID v4, never an option of the command line.
pub const SETUP_KEY_VAR: &str = escouade_cert::setup::VAR;

/// What the command line asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Run,
    Pair,
    Devices,
    Revoke(String),
    Health,
    /// `status [--json]` (ESC-706): what the server of the folder says of itself, where its API listens included.
    Status,
    Update,
    /// `config …` (ESC-702): the automatic update (`automatic`) and the channel (`beta`), each when given.
    Config {
        automatic: Option<bool>,
        beta: Option<bool>,
    },
    /// `phone …` (ESC-567).
    Phone(PhoneCommand),
    /// `team pair <serveur> <CODE>` (OE-1): enters a team as a machine of the team.
    TeamPair {
        server: String,
        code: String,
    },
    /// `team audit [on|off|status|export <dossier>]` (AU-5): the audit machine of the teams this machine emits the
    /// audit of, its outputs by the server's options (`--audit-file`, `--audit-stdout`, `--audit-syslog`…).
    TeamAudit(TeamAuditCommand),
    /// `team overseer [on|off|status]` (OE-3): the team's Overseer on this machine.
    TeamOverseer(OverseerCommand),
    /// `connector pair <nom>` (RP-4): a connector's pairing code.
    ConnectorPair(String),
    /// `connectors [list]` (RP-4).
    Connectors,
    /// `connectors remove <nom>` (RP-4).
    ConnectorRemove(String),
    /// `gate-hosts` (RP-7): the Compose's `extra_hosts` of the names on the loopback.
    GateHosts,
    Version,
    Help,
}

/// What `escouade-server team audit` asks (AU-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamAuditCommand {
    /// Switched on, to the outputs given.
    On,
    Off,
    Status,
    /// The keys and the checkpoints of `escouade-audit verify`, copied into this folder.
    Export(PathBuf),
}

/// What `escouade-server team overseer` asks (OE-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverseerCommand {
    On,
    Off,
    /// `team overseer stop` (OE-5): stopped here, without the server.
    Stop,
    Status,
}

/// The harness and the model of the team's Overseer (`team overseer --engine … --model …`, OE-3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverseerArgs {
    pub engine: Option<String>,
    pub model: Option<String>,
}

/// What `escouade-server phone` asks (ESC-567).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneCommand {
    Status,
    On(Option<u16>),
    Off,
    Add(String),
    Remove(String),
}

/// The command line, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub data_dir: Option<PathBuf>,
    pub port: u16,
    /// Another address than 127.0.0.1, asked for in so many words.
    pub listen: Option<IpAddr>,
    /// The names the API takes in a `Host` besides the loopback's (`--allow-host`).
    pub hosts: Vec<String>,
    /// The addresses of the proxies whose `X-Forwarded-For` is read (`--trust-proxy`, SR1-04).
    pub proxies: Vec<IpAddr>,
    pub debug: bool,
    /// The gate of the private network (`--gate`, RP-1): the agents’ one proxy.
    pub gate: bool,
    /// The names on the loopback (`--gate-loopback`, RP-7), in the image: the gate with them.
    pub gate_loopback: bool,
    /// The page of the browser's client on the API's port (`--browser`, BC-1): off by default.
    pub browser: bool,
    /// What `update` is asked.
    pub update: update::Asked,
    /// Where a phone reaches the server (`phone add --endpoint`, `pair --qr --endpoint`): its name or address on the
    /// Internet.
    pub endpoint: Option<String>,
    /// `pair --qr` (ESC-570): a phone's QR code, in characters, in place of a computer's code.
    pub qr: bool,
    /// The name of the team on this machine (`team pair --name`; else its server's address).
    pub name: Option<String>,
    /// The Unix socket the API listens on, in place of the port (`--socket`, ESC-706): never under Windows.
    pub socket: Option<PathBuf>,
    /// `status --json`.
    pub json: bool,
    /// The connectors' entry (RP-4): `--connector-listen`, its certificate, its address.
    pub connector: ConnectorArgs,
    /// `team audit`'s outputs (`--audit-file`, `--audit-stdout`, `--audit-syslog`, `--audit-syslog-ca`, `--audit-cef`)
    /// and the server's keys to inscribe (`--server-key server-…:ed25519:…`, AU-5).
    pub audit: escouade_audit::OutputConfig,
    pub server_keys: std::collections::BTreeMap<String, String>,
    /// An option of `team audit` was given.
    pub audit_flags: bool,
    /// `team overseer --engine … --model …` (OE-3).
    pub overseer: OverseerArgs,
    /// How the API is served on another address than the loopback (EX-0): a certificate given, or behind a proxy.
    pub tls: TlsArgs,
    /// How a new server is claimed without a console (EX-2): `--owner`, `ESCOUADE_OWNER`, `ESCOUADE_CLAIM_KEY`.
    pub claim: ClaimArgs,
}

/// How a new server is claimed (EX-2, `docs/TEAM-MULTI.md` § 5): the owner's key inscribed (`--owner`,
/// `ESCOUADE_OWNER`), else the claim code of the log; `ESCOUADE_CLAIM_KEY`, the proof of its certificate's
/// fingerprint. Read as given: `serve` says in the log a value that is none, and leaves it aside.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaimArgs {
    pub owner: Option<String>,
    pub claim_key: Option<String>,
    /// `ESCOUADE_SETUP_KEY` (ESC-977): the environment alone, a secret; never an option of the command line.
    pub setup_key: Option<String>,
}

/// What the command line says of the API's TLS (EX-0, `docs/TEAM-MULTI.md` § 4.5). On the loopback, http; elsewhere,
/// its own certificate, unless a certificate is given (`--tls-cert`, `--tls-key`) or it is behind a proxy
/// (`--behind-proxy`, or `--allow-host`, `--trust-proxy`: the names and addresses of a TLS proxy in front of it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlsArgs {
    pub cert: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub behind_proxy: bool,
}

/// `--server-key`: `server-<16 hex>:ed25519:<base64>`, as `escouade-team-server audit-key` prints its two lines, or the
/// file of keys it prints (`{"keys": {…}}`).
fn server_keys_of(v: &str) -> std::result::Result<Vec<(String, String)>, String> {
    if let Ok(text) = std::fs::read_to_string(v) {
        #[derive(serde::Deserialize)]
        struct File {
            keys: std::collections::BTreeMap<String, String>,
        }
        let f: File = serde_json::from_str(&text).map_err(|e| format!("{v}: {e}"))?;
        return Ok(f.keys.into_iter().collect());
    }
    match v.split_once(':') {
        Some((emitter, public)) if emitter.starts_with("server-") && public.starts_with("ed25519:") => {
            Ok(vec![(emitter.to_string(), public.to_string())])
        }
        _ => Err(tr!(
            "--server-key attend server-…:ed25519:… (escouade-team-server audit-key), ou le fichier de clés qu’il affiche",
            "--server-key needs server-…:ed25519:… (escouade-team-server audit-key), or the keys' file it prints"
        )),
    }
}

/// Where an option came from: the command line wins over its variable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    Var,
    Flag,
}

/// `--socket` refused under Windows, in so many words.
fn socket_of(v: &str) -> std::result::Result<PathBuf, String> {
    if cfg!(windows) {
        return Err(tr!(
            "--socket : pas de socket Unix sous Windows ; le serveur y écoute sur un port (--port)",
            "--socket: no Unix socket under Windows; the server listens on a port there (--port)"
        ));
    }
    let path = PathBuf::from(v);
    match socket::path_refusal(&path) {
        Some(why) => Err(why),
        None => Ok(path),
    }
}

/// What the command line says of the connectors' entry (RP-4).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectorArgs {
    pub listen: Option<SocketAddr>,
    pub cert: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub url: Option<String>,
}

/// The command line `args` (without the program's name), with the process's variables. `--help` anywhere is the
/// help, whatever else is there: never a command run in its place.
pub fn parse(args: &[String]) -> std::result::Result<Args, String> {
    parse_with(args, |name| std::env::var(name).ok())
}

/// The same, with the variables `var` gives.
pub fn parse_with(
    args: &[String],
    var: impl Fn(&str) -> Option<String>,
) -> std::result::Result<Args, String> {
    let var = |name: &str| {
        var(name)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let mut out = Args {
        command: Command::Run,
        data_dir: var(DATA_VAR).map(PathBuf::from),
        port: DEFAULT_PORT,
        listen: None,
        hosts: Vec::new(),
        proxies: Vec::new(),
        debug: false,
        gate: var(GATE_VAR).is_some_and(|v| on(&v)),
        gate_loopback: var(GATE_LOOPBACK_VAR).is_some_and(|v| on(&v)),
        browser: var(BROWSER_VAR).is_some_and(|v| on(&v)),
        update: update::Asked::default(),
        endpoint: None,
        qr: false,
        name: None,
        socket: None,
        json: false,
        connector: ConnectorArgs::default(),
        audit: Default::default(),
        server_keys: Default::default(),
        audit_flags: false,
        overseer: OverseerArgs::default(),
        tls: TlsArgs {
            cert: var(TLS_CERT_VAR).map(PathBuf::from),
            key: var(TLS_KEY_VAR).map(PathBuf::from),
            behind_proxy: var(BEHIND_PROXY_VAR).is_some_and(|v| on(&v)),
        },
        claim: ClaimArgs {
            owner: var(OWNER_VAR).filter(|v| !v.trim().is_empty()),
            claim_key: var(CLAIM_KEY_VAR).filter(|v| !v.trim().is_empty()),
            setup_key: var(SETUP_KEY_VAR).filter(|v| !v.trim().is_empty()),
        },
    };
    if let Some(v) = var(CONNECTOR_LISTEN_VAR) {
        out.connector.listen = Some(listen_of(&v)?);
    }
    out.connector.cert = var(CONNECTOR_CERT_VAR).map(PathBuf::from);
    out.connector.key = var(CONNECTOR_KEY_VAR).map(PathBuf::from);
    if let Some(v) = var(CONNECTOR_URL_VAR) {
        out.connector.url = Some(connector_url_of(&v)?);
    }
    // A port (`--port`, `--listen`) and a socket exclude each other; given on the command line, one wins over the
    // other's variable.
    let mut network: Option<Given> = None;
    let mut socket: Option<Given> = None;
    if let Some(v) = var(PORT_VAR) {
        out.port = port_of(&v)?;
        network = Some(Given::Var);
    }
    if let Some(v) = var(LISTEN_VAR) {
        out.listen = Some(ip_of(&v)?);
        network = Some(Given::Var);
    }
    if let Some(v) = var(SOCKET_VAR) {
        out.socket = Some(socket_of(&v)?);
        socket = Some(Given::Var);
    }
    if let Some(v) = var(HOSTS_VAR) {
        for h in v.split(',').map(str::trim).filter(|h| !h.is_empty()) {
            out.hosts.push(host_of(h)?);
        }
    }
    if let Some(v) = var(PROXIES_VAR) {
        for p in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            out.proxies.push(proxy_of(p)?);
        }
    }
    if args
        .iter()
        .any(|a| a == "-h" || a == "--help" || a == "help")
    {
        out.command = Command::Help;
        return Ok(out);
    }
    if args
        .iter()
        .any(|a| a == "-V" || a == "--version" || a == "version")
    {
        out.command = Command::Version;
        return Ok(out);
    }
    let mut words = Vec::new();
    let mut update_flags = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = |name: &str| -> std::result::Result<String, String> {
            inline
                .clone()
                .or_else(|| it.next().cloned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| tr!("{name} attend une valeur", "{name} needs a value"))
        };
        match flag {
            "--data-dir" => out.data_dir = Some(PathBuf::from(value("--data-dir")?)),
            "--port" => {
                out.port = port_of(&value("--port")?)?;
                network = Some(Given::Flag);
            }
            "--listen" => {
                out.listen = Some(ip_of(&value("--listen")?)?);
                network = Some(Given::Flag);
            }
            "--socket" => {
                out.socket = Some(socket_of(&value("--socket")?)?);
                socket = Some(Given::Flag);
            }
            "--json" => out.json = true,
            "--allow-host" => {
                let v = host_of(&value("--allow-host")?)?;
                out.hosts.push(v);
            }
            "--trust-proxy" => {
                let v = proxy_of(&value("--trust-proxy")?)?;
                out.proxies.push(v);
            }
            "--debug" => out.debug = true,
            "--gate" => out.gate = true,
            "--gate-loopback" => out.gate_loopback = true,
            "--browser" => out.browser = true,
            "--behind-proxy" => out.tls.behind_proxy = true,
            "--owner" => out.claim.owner = Some(value("--owner")?),
            "--tls-cert" => out.tls.cert = Some(PathBuf::from(value("--tls-cert")?)),
            "--tls-key" => out.tls.key = Some(PathBuf::from(value("--tls-key")?)),
            "--connector-listen" => {
                out.connector.listen = Some(listen_of(&value("--connector-listen")?)?)
            }
            "--connector-cert" => {
                out.connector.cert = Some(PathBuf::from(value("--connector-cert")?))
            }
            "--connector-key" => out.connector.key = Some(PathBuf::from(value("--connector-key")?)),
            "--connector-url" => {
                out.connector.url = Some(connector_url_of(&value("--connector-url")?)?)
            }
            "--endpoint" => out.endpoint = Some(value("--endpoint")?),
            "--qr" => out.qr = true,
            "--name" => out.name = Some(value("--name")?),
            "--audit-file" => {
                out.audit_flags = true;
                out.audit.file = Some(PathBuf::from(value("--audit-file")?));
            }
            "--audit-stdout" => {
                out.audit_flags = true;
                out.audit.stdout = true;
            }
            "--audit-syslog" => {
                out.audit_flags = true;
                out.audit.syslog = Some(value("--audit-syslog")?);
            }
            "--audit-syslog-ca" => {
                out.audit_flags = true;
                out.audit.syslog_ca = Some(PathBuf::from(value("--audit-syslog-ca")?));
            }
            "--audit-cef" => {
                out.audit_flags = true;
                out.audit.cef = true;
            }
            "--server-key" => {
                out.audit_flags = true;
                out.server_keys
                    .extend(server_keys_of(&value("--server-key")?)?);
            }
            "--model" => out.overseer.model = Some(value("--model")?),
            "--engine" => out.overseer.engine = Some(value("--engine")?),
            "--to" => {
                update_flags = true;
                out.update.to = Some(value("--to")?);
            }
            "--beta" => {
                update_flags = true;
                out.update.beta = true;
            }
            "--now" => {
                update_flags = true;
                out.update.now = true;
            }
            "--check" => {
                update_flags = true;
                out.update.check = true;
            }
            "--downgrade" => {
                update_flags = true;
                out.update.downgrade = true;
            }
            f if f.starts_with('-') => {
                return Err(tr!("option inconnue : {f}", "unknown option: {f}"))
            }
            word => words.push(word.to_string()),
        }
    }
    out.command = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["run"] => Command::Run,
        ["pair"] => Command::Pair,
        ["devices"] | ["devices", "list"] => Command::Devices,
        ["devices", "revoke", id] => Command::Revoke(id.to_string()),
        ["health"] => Command::Health,
        ["status"] => Command::Status,
        ["update"] => Command::Update,
        ["config"] => Command::Config {
            automatic: None,
            beta: None,
        },
        ["config", ..] => config_of(&words[1..])?,
        ["phone"] | ["phone", "status"] => Command::Phone(PhoneCommand::Status),
        ["phone", "on"] => Command::Phone(PhoneCommand::On(None)),
        ["phone", "on", port] => Command::Phone(PhoneCommand::On(Some(port_of(port)?))),
        ["phone", "off"] => Command::Phone(PhoneCommand::Off),
        ["phone", "add", name] => Command::Phone(PhoneCommand::Add(name.to_string())),
        ["phone", "remove", id] => Command::Phone(PhoneCommand::Remove(id.to_string())),
        ["team", "audit"] | ["team", "audit", "on"] => Command::TeamAudit(TeamAuditCommand::On),
        ["team", "audit", "off"] => Command::TeamAudit(TeamAuditCommand::Off),
        ["team", "audit", "status"] => Command::TeamAudit(TeamAuditCommand::Status),
        ["team", "audit", "export", dir] => {
            Command::TeamAudit(TeamAuditCommand::Export(PathBuf::from(dir)))
        }
        ["team", "audit", ..] => {
            return Err(tr!(
                "team audit [on|off|status|export DOSSIER] (escouade-server team audit --audit-syslog tls://siem.acme.fr:6514)",
                "team audit [on|off|status|export FOLDER] (escouade-server team audit --audit-syslog tls://siem.acme.fr:6514)"
            ))
        }
        ["team", "pair", server, code] => Command::TeamPair {
            server: server.to_string(),
            code: code.to_string(),
        },
        ["team", "overseer"] | ["team", "overseer", "on"] => {
            Command::TeamOverseer(OverseerCommand::On)
        }
        ["team", "overseer", "off"] => Command::TeamOverseer(OverseerCommand::Off),
        ["team", "overseer", "stop"] => Command::TeamOverseer(OverseerCommand::Stop),
        ["team", "overseer", "status"] => Command::TeamOverseer(OverseerCommand::Status),
        ["team", "overseer", ..] => {
            return Err(tr!(
                "team overseer attend on, off, stop ou status (escouade-server team overseer status)",
                "team overseer needs on, off, stop or status (escouade-server team overseer status)"
            ))
        }
        ["connector", "pair", ref name @ ..] if !name.is_empty() => {
            Command::ConnectorPair(name.join(" "))
        }
        ["connector", ..] => {
            return Err(tr!(
                "connector pair attend le nom du connecteur (escouade-server connector pair Acme)",
                "connector pair needs the connector's name (escouade-server connector pair Acme)"
            ))
        }
        ["connectors"] | ["connectors", "list"] => Command::Connectors,
        ["connectors", "remove", ref name @ ..] if !name.is_empty() => {
            Command::ConnectorRemove(name.join(" "))
        }
        ["gate-hosts"] => Command::GateHosts,
        ["connectors", "remove"] => {
            return Err(tr!(
                "connectors remove attend le nom ou l’id d’un connecteur (escouade-server connectors)",
                "connectors remove needs a connector's name or id (escouade-server connectors)"
            ))
        }
        ["team", ..] => {
            return Err(tr!(
                "team pair attend l’adresse du serveur d’équipe et le code que montre l’administrateur (escouade-server team pair team.acme.fr K7Q4M-2XZ8P)",
                "team pair needs the team server's address and the code the administrator shows (escouade-server team pair team.acme.fr K7Q4M-2XZ8P)"
            ))
        }
        ["phone", "add"] | ["phone", "remove"] => {
            return Err(tr!(
                "phone add attend un nom, phone remove l’id d’un téléphone (escouade-server phone)",
                "phone add needs a name, phone remove a phone's id (escouade-server phone)"
            ))
        }
        ["devices", "revoke"] => {
            return Err(tr!(
                "devices revoke attend l’id d’un appareil (escouade-server devices)",
                "devices revoke needs a device's id (escouade-server devices)"
            ))
        }
        _ => {
            return Err(tr!(
                "commande inconnue : {} (escouade-server --help)",
                "unknown command: {} (escouade-server --help)",
                words.join(" ")
            ))
        }
    };
    match (network, socket) {
        (Some(a), Some(b)) if a == b => {
            return Err(tr!(
                "--socket et --port (ou --listen) s’excluent : l’API écoute sur l’un ou sur l’autre",
                "--socket and --port (or --listen) exclude each other: the API listens on one or the other"
            ))
        }
        // The command line wins over the other's variable.
        (Some(Given::Flag), Some(Given::Var)) => out.socket = None,
        (Some(Given::Var), Some(Given::Flag)) => {
            out.port = DEFAULT_PORT;
            out.listen = None;
        }
        _ => {}
    }
    if out.json && out.command != Command::Status {
        return Err(tr!(
            "--json va avec « status »",
            "--json goes with “status”"
        ));
    }
    if out.qr && out.command != Command::Pair {
        return Err(tr!("--qr va avec « pair »", "--qr goes with “pair”"));
    }
    if out.audit_flags && out.command != Command::TeamAudit(TeamAuditCommand::On) {
        return Err(tr!(
            "--audit-file, --audit-stdout, --audit-syslog, --audit-syslog-ca, --audit-cef et --server-key vont avec « team audit »",
            "--audit-file, --audit-stdout, --audit-syslog, --audit-syslog-ca, --audit-cef and --server-key go with “team audit”"
        ));
    }
    if out.name.is_some() && !matches!(out.command, Command::TeamPair { .. }) {
        return Err(tr!(
            "--name va avec « team pair »",
            "--name goes with “team pair”"
        ));
    }
    let overseer_on = out.command == Command::TeamOverseer(OverseerCommand::On);
    if (out.overseer.model.is_some() || out.overseer.engine.is_some()) && !overseer_on {
        return Err(tr!(
            "--model et --engine vont avec « team overseer on »",
            "--model and --engine go with “team overseer on”"
        ));
    }
    if let Some(e) = &out.overseer.engine {
        let e = e.trim();
        if e.is_empty()
            || !e
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(tr!(
                "--engine : « {e} » n’est pas un harness d’Escouade (claude, codex, copilot, cursor, opencode…)",
                "--engine: “{e}” is not a harness of Escouade (claude, codex, copilot, cursor, opencode…)"
            ));
        }
    }
    if update_flags && out.command != Command::Update {
        return Err(tr!(
            "--to, --beta, --now, --check et --downgrade vont avec « update »",
            "--to, --beta, --now, --check and --downgrade go with “update”"
        ));
    }
    // An older version is taken only when it is named (SR1-07): never from latest.json nor beta.json.
    if out.update.downgrade && out.update.to.is_none() {
        return Err(tr!(
            "--downgrade va avec --to X.Y.Z : la version plus ancienne se nomme",
            "--downgrade goes with --to X.Y.Z: the older version is named"
        ));
    }
    if let Some(to) = &out.update.to {
        if !update::is_version(to.trim_start_matches('v')) {
            return Err(tr!(
                "--to : « {to} » n’est pas une version (X.Y.Z)",
                "--to: “{to}” is not a version (X.Y.Z)"
            ));
        }
    }
    Ok(out)
}

/// A variable that turns something on: `1`, `true`, `on` or `yes` (any case).
fn on(v: &str) -> bool {
    matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes")
}

/// The address of the connectors' entry (`--connector-listen`): `adresse:port`, an IP address and its port.
fn listen_of(v: &str) -> std::result::Result<SocketAddr, String> {
    v.trim().parse().map_err(|_| {
        tr!(
            "--connector-listen : « {v} » n’est pas une adresse:port (0.0.0.0:8443, [::]:8443, 127.0.0.1:8443)",
            "--connector-listen: “{v}” is not an address:port (0.0.0.0:8443, [::]:8443, 127.0.0.1:8443)"
        )
    })
}

/// The entry's address as the connectors reach it (`--connector-url`): `wss://…` (or `ws://` for a test).
fn connector_url_of(v: &str) -> std::result::Result<String, String> {
    let v = v.trim();
    let ok = escouade_gate::entry::proto::pairing::pairing_url(v).is_some();
    if !ok {
        return Err(tr!(
            "--connector-url : « {v} » n’est pas une adresse wss:// (wss://escouade.exemple.fr:8443/connector)",
            "--connector-url: “{v}” is not a wss:// address (wss://escouade.exemple.fr:8443/connector)"
        ));
    }
    Ok(v.to_string())
}

/// The words after `config`: `automatic on|off`, `channel stable|beta`, one or both.
fn config_of(words: &[String]) -> std::result::Result<Command, String> {
    let wrong = || {
        tr!(
            "config attend « automatic on|off » ou « channel stable|beta » (escouade-server config)",
            "config needs “automatic on|off” or “channel stable|beta” (escouade-server config)"
        )
    };
    let (mut automatic, mut beta) = (None, None);
    let mut it = words.iter().map(String::as_str);
    while let Some(word) = it.next() {
        match (word, it.next()) {
            ("automatic" | "auto", Some("on" | "true" | "1")) => automatic = Some(true),
            ("automatic" | "auto", Some("off" | "false" | "0")) => automatic = Some(false),
            ("channel", Some("stable")) => beta = Some(false),
            ("channel", Some("beta")) => beta = Some(true),
            _ => return Err(wrong()),
        }
    }
    Ok(Command::Config { automatic, beta })
}

fn port_of(v: &str) -> std::result::Result<u16, String> {
    v.parse().map_err(|_| {
        tr!(
            "--port : « {v} » n’est pas un port",
            "--port: “{v}” is not a port"
        )
    })
}

fn ip_of(v: &str) -> std::result::Result<IpAddr, String> {
    v.parse().map_err(|_| {
        tr!(
            "--listen : « {v} » n’est pas une adresse IP",
            "--listen: “{v}” is not an IP address"
        )
    })
}

/// The address of a proxy (`--trust-proxy`).
fn proxy_of(v: &str) -> std::result::Result<IpAddr, String> {
    v.trim().parse().map_err(|_| {
        tr!(
            "--trust-proxy : « {v} » n’est pas une adresse IP",
            "--trust-proxy: “{v}” is not an IP address"
        )
    })
}

/// A host name (`--allow-host`), in lower case: letters, digits, dots and dashes; never one of the loopback's, which
/// the API takes already.
fn host_of(v: &str) -> std::result::Result<String, String> {
    let v = v.trim().to_ascii_lowercase();
    if v.is_empty()
        || !v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return Err(tr!(
            "--allow-host : « {v} » n’est pas un nom d’hôte",
            "--allow-host: “{v}” is not a host name"
        ));
    }
    Ok(v)
}

/// The help.
pub fn help() -> String {
    tr!(
        "escouade-server {version} : le cœur d’Escouade sans fenêtre, piloté à distance.\n\n\
         Usage :\n  \
         escouade-server [run]              sert l’API distante sur 127.0.0.1 (port {port})\n  \
         escouade-server pair               un code d’appairage pour un nouvel appareil (10 min, une fois)\n  \
         escouade-server pair --qr          le QR code d’un téléphone (10 min, une fois ; --endpoint HÔTE)\n  \
         escouade-server devices            les appareils appairés\n  \
         escouade-server devices revoke ID  révoque un appareil\n  \
         escouade-server health             le serveur tourne-t-il et répond-il ? (code 0 si oui)\n  \
         escouade-server status [--json]    ce que dit le serveur de lui-même, où écoute son API (sa socket ou son port)\n  \
         escouade-server update             met le serveur à la dernière version signée (--to X.Y.Z [--downgrade], --beta, --now, --check)\n  \
         escouade-server config             la mise à jour automatique et son canal (automatic on|off, channel stable|beta)\n  \
         escouade-server phone              le tunnel WireGuard du téléphone (on [PORT], off, add NOM [--endpoint HÔTE], remove ID)\n  \
         escouade-server team pair SERVEUR CODE  entre dans une équipe comme machine de l’équipe, par le code que montre un administrateur (--name NOM : son nom ici)\n  \
         escouade-server team audit         la machine d’audit de l’équipe : allumée vers --audit-file FICHIER, --audit-stdout, --audit-syslog tls://HÔTE:PORT [--audit-syslog-ca PEM] [--audit-cef] ; --server-key server-…:ed25519:… (escouade-team-server audit-key) ; off, status, export DOSSIER (les clés et les points de contrôle d’escouade-audit verify)\n  \
         escouade-server team overseer      allume l’Overseer d’équipe sur cette machine de l’équipe (off : l’éteint ; stop : l’arrête en local, sans le serveur ; status : ce qu’il fait ; --model MODÈLE, haiku par défaut ; --engine HARNESS, claude par défaut)\n  \
         escouade-server via HÔTE PORT      le ProxyCommand de ssh par la porte (ProxyCommand=\"escouade-server via %h %p\")\n  \
         escouade-server connector pair NOM le code d’appairage d’un connecteur du réseau privé (8 lettres, 10 min, une fois)\n  \
         escouade-server connectors         les connecteurs appairés, leur état, et ceux retirés\n  \
         escouade-server connectors remove NOM  retire un connecteur : sa clé ne vaut plus, son canal est fermé\n  \
         escouade-server gate-hosts         les extra_hosts du Compose pour les noms en boucle locale (--gate-loopback)\n\n\
         Options :\n  \
         --data-dir DOSSIER  le dossier des données (sinon ~/.escouade)\n  \
         --port N            le port de l’API distante (sinon {port})\n  \
         --socket CHEMIN     écoute sur cette socket Unix à la place du port, dans un dossier 0700 qui n’est qu’à toi (pas sous Windows)\n  \
         --listen ADRESSE    écoute sur une autre adresse que 127.0.0.1 (Docker, un tunnel, un proxy) : à ne jamais exposer sur Internet ; en https, par le certificat propre du serveur tiré au premier démarrage dans le dossier des données (ECDSA P-256, 20 ans, pour les noms de ESCOUADE_TLS_NAMES ou ceux de la machine), sauf derrière un proxy ou avec un certificat donné\n  \
         --tls-cert FICHIER, --tls-key FICHIER  un certificat donné, à la place du certificat propre\n  \
         --behind-proxy      en http sur le réseau du déploiement, pour un proxy TLS seul (--allow-host et --trust-proxy le disent aussi)\n  \
         --owner escouade-owner:ed25519:…  la clé du poste qui prendra ce serveur neuf depuis Escouade, sans console (ESCOUADE_OWNER) ; ou une clé d’installation, un UUID v4 dans la variable ESCOUADE_SETUP_KEY ; sans l’une ni l’autre, un code de prise est écrit dans le journal\n  \
         --allow-host NOM    accepte ce nom dans l’en-tête Host (celui d’un proxy TLS devant le serveur)\n  \
         --trust-proxy IP    lit X-Forwarded-For de ce proxy seul : chaque client y compte ses échecs à part\n  \
         --gate              la porte du réseau privé : le seul proxy des agents, sur 127.0.0.1\n  \
         --gate-loopback     dans l’image : la porte aussi sur une adresse 127.77.x.y par hôte des listes, pour ce qui ignore les proxys (Java), et la porte avec elle\n  \
         --browser           sert l’interface dans un navigateur sur le port de l’API (éteint sinon) ; derrière un proxy, en https:// seulement\n  \
         --connector-listen ADRESSE:PORT  l’entrée des connecteurs (éteinte sinon), et la porte avec elle : le seul protocole des connecteurs, jamais l’API distante\n  \
         --connector-cert FICHIER, --connector-key FICHIER  son certificat TLS (sinon, derrière un proxy TLS)\n  \
         --connector-url wss://…  son adresse telle que les connecteurs la joignent\n  \
         --debug             le journal en détail\n  \
         --version, --help\n\n\
         Codes de sortie :\n  \
         0  fait\n  \
         1  une panne (systemd relance le service)\n  \
         {invalid}  arguments ou configuration invalides (systemd ne relance pas : corrige-les)\n  \
         {held}  le dossier de données (ou la socket) est tenu par un autre serveur (systemd ne relance pas)",
        "escouade-server {version}: Escouade's core without a window, driven from afar.\n\n\
         Usage:\n  \
         escouade-server [run]              serves the remote API on 127.0.0.1 (port {port})\n  \
         escouade-server pair               a pairing code for a new device (10 min, once)\n  \
         escouade-server pair --qr          a phone's QR code (10 min, once; --endpoint HOST)\n  \
         escouade-server devices            the paired devices\n  \
         escouade-server devices revoke ID  revokes a device\n  \
         escouade-server health             does the server run and answer? (exit code 0 if so)\n  \
         escouade-server status [--json]    what the server says of itself, where its API listens (its socket or its port)\n  \
         escouade-server update             puts the server at the latest signed version (--to X.Y.Z [--downgrade], --beta, --now, --check)\n  \
         escouade-server config             the automatic update and its channel (automatic on|off, channel stable|beta)\n  \
         escouade-server phone              the phone's WireGuard tunnel (on [PORT], off, add NAME [--endpoint HOST], remove ID)\n  \
         escouade-server team pair SERVER CODE  enters a team as a machine of the team, by the code an administrator shows (--name NAME: its name here)\n  \
         escouade-server team audit         the team's audit machine: on to --audit-file FILE, --audit-stdout, --audit-syslog tls://HOST:PORT [--audit-syslog-ca PEM] [--audit-cef]; --server-key server-…:ed25519:… (escouade-team-server audit-key); off, status, export FOLDER (the keys and the checkpoints of escouade-audit verify)\n  \
         escouade-server team overseer      turns the team's Overseer on, on this machine of the team (off: turns it off; stop: stops it here, without the server; status: what it does; --model MODEL, haiku by default; --engine HARNESS, claude by default)\n  \
         escouade-server via HOST PORT      ssh's ProxyCommand through the gate (ProxyCommand=\"escouade-server via %h %p\")\n  \
         escouade-server connector pair NAME  a pairing code for a connector of the private network (8 letters, 10 min, once)\n  \
         escouade-server connectors         the paired connectors, their state, and those removed\n  \
         escouade-server connectors remove NAME  removes a connector: its key no longer holds, its channel is closed\n  \
         escouade-server gate-hosts         the Compose's extra_hosts for the names on the loopback (--gate-loopback)\n\n\
         Options:\n  \
         --data-dir FOLDER  the data folder (else ~/.escouade)\n  \
         --port N           the port of the remote API (else {port})\n  \
         --socket PATH      listens on this Unix socket in place of the port, in a folder 0700 that is yours alone (not under Windows)\n  \
         --listen ADDRESS   listens on another address than 127.0.0.1 (Docker, a tunnel, a proxy): never to expose to the Internet; in https, by the server's own certificate drawn at the first start in the data folder (ECDSA P-256, 20 years, for the names of ESCOUADE_TLS_NAMES or the machine's), unless behind a proxy or given a certificate\n  \
         --tls-cert FILE, --tls-key FILE  a certificate given, in place of its own\n  \
         --behind-proxy     in http on the deployment's network, for a TLS proxy alone (--allow-host and --trust-proxy say it too)\n  \
         --owner escouade-owner:ed25519:…  the key of the computer that will claim this new server from Escouade, without a console (ESCOUADE_OWNER); or a setup key, a UUID v4 in the variable ESCOUADE_SETUP_KEY; without either, a claim code is written in the log\n  \
         --allow-host NAME  takes this name in the Host header (a TLS proxy's in front of the server)\n  \
         --trust-proxy IP   reads X-Forwarded-For from this proxy alone: each client behind it counts its failures apart\n  \
         --gate             the gate of the private network: the agents' one proxy, on 127.0.0.1\n  \
         --gate-loopback    in the image: the gate also on an address 127.77.x.y per host of the lists, for what ignores the proxies (Java), and the gate with it\n  \
         --browser          serves the interface to a browser on the API's port (off otherwise); behind a proxy, in https:// alone\n  \
         --connector-listen ADDRESS:PORT  the connectors' entry (off otherwise), and the gate with it: the connectors' protocol alone, never the remote API\n  \
         --connector-cert FILE, --connector-key FILE  its TLS certificate (else, behind a TLS proxy)\n  \
         --connector-url wss://…  its address as the connectors reach it\n  \
         --debug            a detailed log\n  \
         --version, --help\n\n\
         Exit codes:\n  \
         0  done\n  \
         1  a failure (systemd starts the service again)\n  \
         {invalid}  invalid arguments or configuration (systemd does not start it again: fix them)\n  \
         {held}  the data folder (or the socket) is held by another server (systemd does not start it again)",
        version = env!("CARGO_PKG_VERSION"),
        port = DEFAULT_PORT,
        invalid = EXIT_INVALID,
        held = EXIT_HELD
    )
}

/// The data folder `args` names (else the default one), made or put back in mode 0700 under Unix (`DataDir::ensure`,
/// SR1-13): a server started by hand, without systemd's `UMask=0077` nor the image's `/data`, keeps it to its user.
pub(crate) fn data_of(args: &Args) -> Result<DataDir> {
    let root = args
        .data_dir
        .clone()
        .unwrap_or_else(crate::paths::default_data_dir);
    let data = DataDir::new(root);
    data.ensure()
        .with_context(|| format!("{}", data.root().display()))?;
    Ok(data)
}

/// The languages of the settings of the data folder `args` names (else the default one), the system's when it has none:
/// what the commands print is in them, as the core will write.
fn speak_as_the_settings(args: &[String]) {
    let named = args
        .iter()
        .position(|a| a == "--data-dir")
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| {
            args.iter()
                .find_map(|a| a.strip_prefix("--data-dir=").map(String::from))
        })
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var(DATA_VAR)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
        });
    let root = named.unwrap_or_else(crate::paths::default_data_dir);
    let settings: serde_json::Value = std::fs::read(DataDir::new(root).settings_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let text = |key: &str| settings[key].as_str().unwrap_or("").to_string();
    crate::i18n::configure(&text("language"), &text("claudeLanguage"));
}

/// `escouade-server` with `args` (without the program's name): its exit code. No page of the browser's client.
pub fn main(args: Vec<String>) -> i32 {
    main_with(args, Web::default())
}

/// The page of the browser's client a binary carries (`escouade-web`, BC-1): its files (`(name, gzip)`) and its mark.
#[derive(Debug, Clone, Copy, Default)]
pub struct Web {
    pub files: &'static [(&'static str, &'static [u8])],
    pub mark: &'static str,
}

/// `escouade-server` with `args`, and the page `web` it serves with `--browser`: its exit code.
pub fn main_with(args: Vec<String>, web: Web) -> i32 {
    // As the app's (`run`): no program of a child's current folder run by its name alone, before any launch.
    crate::proc::no_current_dir_in_exe_path();
    // No box of the system for a child that cannot start (git, `0xc0000142`), before any child (ESC-40, ESC-68).
    #[cfg(windows)]
    crate::crashlog::quiet_child_errors();
    // `ssh`’s ProxyCommand (RP-1): nothing else read, nothing logged; its refusal on its standard error.
    if args.first().map(String::as_str) == Some("via") {
        return escouade_gate::via::main(&args[1..]);
    }
    speak_as_the_settings(&args);
    let args = match parse(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("escouade-server: {e}");
            return EXIT_INVALID;
        }
    };
    let done = match &args.command {
        Command::Help => {
            println!("{}", help());
            Ok(())
        }
        Command::Version => {
            println!("escouade-server {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::Pair => pair(&args),
        Command::Devices => devices(&args),
        Command::Revoke(id) => revoke(&args, id),
        Command::Health => health(&args),
        Command::Status => status_command(&args),
        Command::Update => data_of(&args).and_then(|data| update::run(&data, &args.update)),
        Command::Config { automatic, beta } => config(&args, *automatic, *beta),
        Command::Phone(what) => phone(&args, what),
        Command::TeamPair { server, code } => team_pair(&args, server, code),
        Command::TeamAudit(what) => team_audit(&args, what),
        Command::TeamOverseer(what) => team_overseer(&args, *what),
        Command::ConnectorPair(name) => connector_pair(&args, name),
        Command::Connectors => connectors(&args),
        Command::ConnectorRemove(name) => connector_remove(&args, name),
        Command::GateHosts => gate_hosts(&args),
        Command::Run => run(&args, web),
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            log::error!("escouade-server: {e:#}");
            eprintln!("escouade-server: {e:#}");
            exit_code(&e)
        }
    }
}

/// `team pair <serveur> <CODE>` (OE-1): the request left for the server of the folder, its answer waited for, the six
/// words printed for the user alone (never in the log), to compare with the administrator's screen.
fn team_pair(args: &Args, server: &str, code: &str) -> Result<()> {
    let data = data_of(args)?;
    let running = status::read(&data)
        .is_some_and(|s| status::healthy(&s, crate::model::now_ms(), status::alive).is_ok());
    if !running {
        bail!(tr!(
            "aucun serveur lancé sur {} : lance « escouade-server » d’abord, puis « team pair »",
            "no server running on {}: start “escouade-server” first, then “team pair”",
            data.root().display()
        ));
    }
    let id = hex::encode(crate::model::now_ms().to_be_bytes());
    let request = teampair::Request {
        server: server.trim().to_string(),
        code: code.trim().to_string(),
        name: args.name.clone().unwrap_or_default(),
        id: id.clone(),
    };
    teampair::ask(data.root(), &request)?;
    println!(
        "{}",
        tr!(
            "Code transmis au serveur ; il attend l’appareil de l’administrateur…",
            "Code given to the server; it waits for the administrator's device…"
        )
    );
    let answer = teampair::wait(data.root(), &id, teampair::WAIT)?;
    if let Some(e) = answer.error {
        bail!(e);
    }
    println!(
        "{}",
        tr!(
            "Demande d’entrée dans l’équipe « {} », comme machine de l’équipe.\n\nLes six mots de cette machine : {}\n\nL’administrateur les compare avec ceux de son écran, puis « Admettre ». La machine entre alors, sous le rôle de service : elle lit et écrit les projets qu’on lui ouvre et prend des tickets, sans rien signer d’administratif.",
            "Asked to enter the team “{}”, as a machine of the team.\n\nThis machine's six words: {}\n\nThe administrator compares them with those of their screen, then “Admit”. The machine then enters, under the role of service: it reads and writes the projects opened to it and takes tickets, signing nothing of the administrators'.",
            answer.team.unwrap_or_default(),
            answer.words.join(" ")
        )
    );
    Ok(())
}

/// `gate-hosts` (RP-7): the `extra_hosts` of the Compose for the lists of the data folder, in YAML, to paste under the
/// service (the address of each name, `escouade_gate::loopback::plan`). Nothing writes `/etc/hosts`: in the image,
/// Docker writes it from the Compose.
fn gate_hosts(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    let path = data.root().join(escouade_gate::lists::FILE);
    let lists = escouade_gate::Lists::read(&path).with_context(|| format!("{}", path.display()))?;
    print!("{}", crate::privatenet::extra_hosts_yaml(&lists));
    Ok(())
}

/// `team audit …` (AU-5): the audit machine's setting for every team this machine emits the audit of
/// (`teams/audit-machine.json`), read by the server at its next pass (15 s): switched on, it writes « l'audit est
/// allumé » in the team's journal, which every member sees. `status` says what each team's machine did last; `export`
/// copies the keys and the checkpoints `escouade-audit verify` takes.
fn team_audit(args: &Args, what: &TeamAuditCommand) -> Result<()> {
    use crate::teamauditor::{load_status, save_config, team_dir, MachineConfig, CONFIG_FILE};
    let data = data_of(args)?;
    let teams = data.root().join("teams");
    let running = status::read(&data)
        .is_some_and(|s| status::healthy(&s, crate::model::now_ms(), status::alive).is_ok());
    let read_global = || -> MachineConfig {
        crate::paths::read_kept(&teams.join(CONFIG_FILE))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    };
    match what {
        TeamAuditCommand::On => {
            let mut config = read_global();
            if args.audit.is_on() {
                config.outputs = args.audit.clone();
            }
            config.on = true;
            config.server_keys.extend(args.server_keys.clone());
            save_config(&teams, None, &config).map_err(|e| anyhow::anyhow!(e))?;
            println!(
                "{}",
                tr!(
                    "L’audit de l’équipe est réglé sur cette machine : {outputs}.\n\nAu prochain passage du serveur (15 s), « l’audit est allumé » s’écrit au journal de l’équipe, que voit chaque membre dans Réglages › Équipe › Audit. La machine émet alors les faits nommés de l’équipe et ceux des postes, ancrés au journal du serveur, et un point de contrôle de sa tête chaque heure.",
                    "The team's audit is set on this machine: {outputs}.\n\nAt the server's next pass (15 s), “the audit is on” is written in the team's journal, which every member sees in Settings › Team › Audit. The machine then emits the team's named facts and the stations', anchored to the server's journal, and a checkpoint of its head every hour.",
                    outputs = outputs_text(&config.outputs)
                )
            );
            if !running {
                println!(
                    "\n{}",
                    tr!(
                        "Aucun serveur ne tourne sur ce dossier : l’audit partira quand « escouade-server » sera lancé.",
                        "No server runs on this folder: the audit goes once “escouade-server” is started."
                    )
                );
            }
            Ok(())
        }
        TeamAuditCommand::Off => {
            let mut config = read_global();
            config.on = false;
            save_config(&teams, None, &config).map_err(|e| anyhow::anyhow!(e))?;
            println!(
                "{}",
                tr!(
                    "L’audit de l’équipe s’éteint au prochain passage : son dernier point de contrôle part, puis « l’audit est éteint » s’écrit au journal.",
                    "The team's audit goes off at the next pass: its last checkpoint goes, then “the audit is off” is written in the journal."
                )
            );
            Ok(())
        }
        TeamAuditCommand::Status => {
            let all = load_status(&teams);
            if all.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "Aucune équipe dont cette machine émet l’audit, ou le serveur n’a pas encore tourné.",
                        "No team this machine emits the audit of, or the server has not run yet."
                    )
                );
            }
            for (team, s) in all {
                println!(
                    "{team}: {}",
                    if s.emitting {
                        tr!(
                            "émet ({events} événements, {waiting} en attente, chaîne n° {seq}) vers {outputs}",
                            "emits ({events} events, {waiting} waiting, chain #{seq}) to {outputs}",
                            events = s.events,
                            waiting = s.waiting,
                            seq = s.seq,
                            outputs = s.outputs.join(", ")
                        )
                    } else if s.emitter {
                        tr!("éteint", "off")
                    } else {
                        tr!(
                            "n’émet pas : l’audit de cette équipe est tenu par un autre appareil",
                            "does not emit: another device holds this team's audit"
                        )
                    }
                );
                if !s.unfollowed.is_empty() {
                    println!(
                        "  {}",
                        tr!(
                            "{n} projets sur {of} ne sont pas suivis : la machine d’audit n’y a pas accès ({names})",
                            "{n} projects of {of} are not followed: the audit machine has no access to them ({names})",
                            n = s.unfollowed.len(),
                            of = s.projects,
                            names = s.unfollowed.join(", ")
                        )
                    );
                }
                for f in &s.failing {
                    println!("  {f}");
                }
                if let Some(e) = &s.error {
                    println!("  {e}");
                }
            }
            Ok(())
        }
        TeamAuditCommand::Export(dir) => {
            std::fs::create_dir_all(dir)?;
            let mut copied = 0;
            for team in load_status(&teams).keys() {
                for (file, to) in [("keys.json", "keys"), ("checkpoints.jsonl", "checkpoints")] {
                    let from = team_dir(&teams, team).join(file);
                    if from.exists() {
                        let ext = if to == "keys" { "json" } else { "jsonl" };
                        std::fs::copy(&from, dir.join(format!("{team}-{to}.{ext}")))?;
                        copied += 1;
                    }
                }
            }
            if copied == 0 {
                bail!(tr!(
                    "rien à exporter : la machine n’a pas encore émis l’audit d’une équipe",
                    "nothing to export: the machine has not emitted a team's audit yet"
                ));
            }
            println!(
                "{}",
                tr!(
                    "Exporté dans {dir} : pour chaque équipe, ses clés (escouade-audit verify --keys) et ses points de contrôle (--checkpoints).",
                    "Exported into {dir}: for each team, its keys (escouade-audit verify --keys) and its checkpoints (--checkpoints).",
                    dir = dir.display()
                )
            );
            Ok(())
        }
    }
}

fn outputs_text(o: &escouade_audit::OutputConfig) -> String {
    let mut out = Vec::new();
    if let Some(f) = &o.file {
        out.push(f.display().to_string());
    }
    if o.stdout {
        out.push(tr!("la sortie standard", "the standard output"));
    }
    if let Some(s) = &o.syslog {
        out.push(format!("syslog {s}{}", if o.cef { " (CEF)" } else { "" }));
    }
    out.join(", ")
}

/// `team overseer [on|off|status]` (OE-3): the machine's setting of its team's Overseer written (a server that runs
/// reads it again within its pass), then what the server last said of it.
fn team_overseer(args: &Args, what: OverseerCommand) -> Result<()> {
    use crate::teamoverseer_core::{apply, read_status, Gesture};
    let data = data_of(args)?;
    let teams = data.root().join("teams");
    match what {
        OverseerCommand::On => {
            let config = apply(
                &teams,
                Gesture::On,
                args.overseer.engine.as_deref(),
                args.overseer.model.as_deref(),
            )?;
            println!(
                "{}",
                tr!(
                    "Overseer d’équipe allumé sur cette machine ({engine} · {model}). Il ne tourne que sous le rôle de service et le bail d’équipe : « escouade-server team overseer status » dit ce qu’il fait.",
                    "Team's Overseer turned on, on this machine ({engine} · {model}). It runs only under the role of service and the lease of the team: “escouade-server team overseer status” says what it does.",
                    engine = config.engine().as_str(),
                    model = config.model()
                )
            );
        }
        OverseerCommand::Off => {
            apply(&teams, Gesture::Off, None, None)?;
            println!(
                "{}",
                tr!(
                    "Overseer d’équipe éteint sur cette machine : le serveur rend le bail d’équipe à sa prochaine passe ; ses agents finissent leur tour.",
                    "Team's Overseer turned off, on this machine: the server gives the lease of the team back at its next pass; its agents finish their turn."
                )
            );
        }
        OverseerCommand::Stop => {
            apply(&teams, Gesture::Stop, None, None)?;
            println!(
                "{}",
                tr!(
                    "Overseer d’équipe arrêté sur cette machine, sans le serveur : le serveur arrête son agent à sa prochaine passe, ses agents finissent leur tour puis s’arrêtent, et la machine ne lance plus rien jusqu’à « escouade-server team overseer on ».",
                    "Team's Overseer stopped on this machine, without the server: the server stops its agent at its next pass, its agents finish their turn then stop, and the machine launches nothing more until “escouade-server team overseer on”."
                )
            );
        }
        OverseerCommand::Status => {
            let status = read_status(&teams);
            println!(
                "{}",
                crate::teamoverseer::status_text(
                    crate::i18n::ui(),
                    &status,
                    crate::model::now_ms(),
                    crate::teamoverseer_core::every().as_millis() as u64
                )
            );
        }
    }
    Ok(())
}

/// The policies of this device on the private network (RP-4): what a command beside the server checks first.
fn check_private_network() -> Result<()> {
    let managed = crate::locks::Managed::read();
    crate::locks::Locks::compute(crate::locks::KEYS, None, &managed).check_private_network()
}

/// A date of the connectors, in local time.
fn connector_date(ms: u64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// `connector pair <nom>` (RP-4): a code for the connector to be named `name`, printed for the user alone (never in the
/// log), with the entry's address and the connector's command. Refused when a policy denies the private network.
fn connector_pair(args: &Args, name: &str) -> Result<()> {
    check_private_network()?;
    let data = data_of(args)?;
    let store = Arc::new(secrets::FileStore::open(&data)?);
    let registry = crate::privateentry::registry_of(&data, store);
    let code = registry
        .create_code(name, crate::model::now_ms() as u64)
        .map_err(anyhow::Error::msg)?;
    let until = chrono::DateTime::from_timestamp_millis(code.expires_at as i64)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    let url = args.connector.url.clone().or_else(|| registry.entry_url());
    let minutes = escouade_gate::entry::registry::CODE_LIFETIME_MS / 60_000;
    let name = name.trim();
    println!(
        "{}",
        tr!(
            "Code d’appairage du connecteur « {name} » : {}\n\nValable une fois, {minutes} minutes (jusqu’à {until}) ; un code faux ne l’annule pas. Un nouveau « connector pair {name} » remplace ce code.",
            "Pairing code of the connector “{name}”: {}\n\nGood once, for {minutes} minutes (until {until}); a wrong code does not void it. A new “connector pair {name}” replaces this code.",
            code.text
        )
    );
    match url {
        Some(url) => println!(
            "{}",
            tr!(
                "Sur la machine du connecteur : escouade-connector pair {url} {}",
                "On the connector's machine: escouade-connector pair {url} {}",
                code.text
            )
        ),
        None => println!(
            "{}",
            tr!(
                "Sur la machine du connecteur : escouade-connector pair wss://<ce serveur>:<port>/connector {}\n(aucune entrée des connecteurs ouverte : lance escouade-server avec --connector-listen, et --connector-url pour l’adresse qu’elle a vue d’ailleurs)",
                "On the connector's machine: escouade-connector pair wss://<this server>:<port>/connector {}\n(no connectors' entry open: start escouade-server with --connector-listen, and --connector-url for its address as seen from elsewhere)",
                code.text
            )
        ),
    }
    Ok(())
}

/// `connectors` (RP-4): the connectors paired, their state, and the traces of those removed.
fn connectors(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    let store = Arc::new(secrets::FileStore::open(&data)?);
    let registry = crate::privateentry::registry_of(&data, store);
    let views = registry.views();
    if views.is_empty() {
        println!(
            "{}",
            tr!(
                "Aucun connecteur appairé (escouade-server connector pair NOM).",
                "No paired connector (escouade-server connector pair NAME)."
            )
        );
    }
    use escouade_gate::entry::{State, VersionState};
    for v in &views {
        let state = match (v.state, v.since) {
            (State::Connected, Some(s)) => tr!(
                "connecté depuis {}",
                "connected since {}",
                connector_date(s)
            ),
            (State::Connected, None) => tr!("connecté", "connected"),
            (State::Down, Some(s)) => tr!("coupé depuis {}", "cut since {}", connector_date(s)),
            (State::Down, None) => tr!("coupé", "cut"),
            (State::Never, _) => tr!("jamais connecté", "never connected"),
        };
        let version = match (&v.version, v.version_state) {
            (Some(ver), Some(VersionState::Outdated)) => {
                tr!("{ver}, à mettre à jour", "{ver}, to update")
            }
            (Some(ver), Some(VersionState::TooOld)) => {
                tr!("{ver}, trop ancien (refusé)", "{ver}, too old (refused)")
            }
            (Some(ver), Some(VersionState::TooNew)) => tr!(
                "{ver}, plus récent que le serveur (refusé)",
                "{ver}, newer than the server (refused)"
            ),
            (Some(ver), _) => ver.clone(),
            (None, _) => "—".into(),
        };
        println!(
            "{}  {}  {state}  escouade-connector {version}  {}",
            v.id,
            v.name,
            tr!("plafond : {} règles", "ceiling: {} rules", v.ceiling.len())
        );
        if let Some(advice) = &v.advice {
            println!("    {advice}");
        }
    }
    let removed = registry.removed();
    if !removed.is_empty() {
        println!("\n{}", tr!("Retirés :", "Removed:"));
        for r in removed.iter().rev() {
            println!(
                "{}  {}  {}",
                r.id,
                r.name,
                tr!(
                    "retiré le {} par {}",
                    "removed on {} by {}",
                    connector_date(r.at),
                    r.by
                )
            );
        }
    }
    Ok(())
}

/// `connectors remove <nom>` (RP-4): its key no longer holds; a server that runs closes its channel within seconds.
fn connector_remove(args: &Args, which: &str) -> Result<()> {
    let data = data_of(args)?;
    let store = Arc::new(secrets::FileStore::open(&data)?);
    let registry = crate::privateentry::registry_of(&data, store);
    let removed = registry
        .remove(
            which,
            escouade_gate::entry::registry::BY_COMMAND,
            crate::model::now_ms() as u64,
        )
        .map_err(anyhow::Error::msg)?;
    let Some(r) = removed else {
        bail!(tr!(
            "aucun connecteur « {which} » (escouade-server connectors)",
            "no connector “{which}” (escouade-server connectors)"
        ));
    };
    println!(
        "{}",
        tr!(
            "Connecteur « {} » retiré : sa clé ne vaut plus, et un serveur qui tourne ferme son canal dans les secondes qui viennent.",
            "Connector “{}” removed: its key no longer holds, and a server that runs closes its channel within seconds.",
            r.name
        )
    );
    Ok(())
}

/// `pair`: a new code, printed for the user alone (never in the log).
fn pair(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    if args.qr {
        return pair_qr(args, &data);
    }
    let now = crate::model::now_ms();
    let code = pairing::create(&data, now)?;
    let until = chrono::DateTime::from_timestamp_millis(code.expires_at)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    // With the short fingerprint of its own certificate (EX-2): the new device compares it before the code leaves.
    let shown = match crate::remoteapi::server::fingerprint_for(data.root()) {
        Some(f) => format!("{} · {}", code.text, f.short()),
        None => code.text.clone(),
    };
    println!(
        "{}",
        tr!(
            "Code d’appairage : {}\n\nValable une fois, {} minutes (jusqu’à {until}) ; un code faux ne l’annule pas.\nDonne-le à Escouade sur le nouvel appareil (Réglages › Serveurs › « Ajouter un serveur », l’adresse https de ce serveur). Un nouveau « pair » remplace ce code.",
            "Pairing code: {}\n\nGood once, for {} minutes (until {until}); a wrong code does not void it.\nGive it to Escouade on the new device (Settings › Servers › “Add a server”, this server’s https address). A new “pair” replaces this code.",
            shown,
            pairing::LIFETIME_MS / 60_000
        )
    );
    // On a socket (ESC-706): said, for a client beside the server.
    if let Some(path) = status::read(&data).and_then(|s| s.socket) {
        println!(
            "{}",
            tr!(
                "L’API écoute aussi sur la socket {path}.",
                "The API also listens on the socket {path}."
            )
        );
    }
    Ok(())
}

/// `pair --qr` (ESC-570): a phone's QR code, in characters, and its code beside it, for the user alone (never in the
/// log): the phone's WireGuard config, its private key included. The phone's tunnel must be on.
fn pair_qr(args: &Args, data: &DataDir) -> Result<()> {
    let store = Arc::new(secrets::FileStore::open(data)?);
    let phone = crate::phone::Phone::load(data, store);
    phone.mark_server();
    let qr = phone.pair_qr(data, None, false, args.endpoint.as_deref())?;
    let drawn = qrcode::QrCode::with_error_correction_level(qr.text.as_bytes(), qrcode::EcLevel::M)
        .map(|c| {
            c.render::<qrcode::render::unicode::Dense1x2>()
                .quiet_zone(true)
                .build()
        })
        .unwrap_or_default();
    let until = chrono::DateTime::from_timestamp_millis(qr.expires_at)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    println!(
        "{drawn}\n{}",
        tr!(
            "Dans l’app Escouade du téléphone : « Scanner le QR code ». Code : {}\nValable une fois, {} minutes (jusqu’à {until}). Le téléphone joindra {}{}.\nCe QR porte la clé du téléphone : ne le photographie pas, ne le partage pas.",
            "In Escouade’s app on the phone: “Scan the QR code”. Code: {}\nGood once, for {} minutes (until {until}). The phone will reach {}{}.\nThis QR holds the phone’s key: do not photograph it, do not share it.",
            qr.code,
            crate::remoteapi::pairing::LIFETIME_MS / 60_000,
            qr.endpoint,
            if qr.endpoint_unknown {
                tr!(" (à vérifier : --endpoint HÔTE)", " (to check: --endpoint HOST)")
            } else {
                String::new()
            }
        )
    );
    Ok(())
}

/// `phone …` (ESC-567): the phone's tunnel of the folder, its file changed (a server that runs reads it again within
/// seconds). `add` prints the phone's private key, in its WireGuard config and its QR code, for the user alone: never in
/// the log, kept nowhere.
fn phone(args: &Args, what: &PhoneCommand) -> Result<()> {
    let data = data_of(args)?;
    let store = Arc::new(secrets::FileStore::open(&data)?);
    let phone = crate::phone::Phone::load(&data, store);
    match what {
        PhoneCommand::Status => {
            let s = phone.summary();
            println!(
                "{}",
                if s.enabled {
                    tr!(
                        "Tunnel du téléphone : allumé, port UDP {}.",
                        "Phone tunnel: on, UDP port {}.",
                        s.port
                    )
                } else {
                    tr!(
                        "Tunnel du téléphone : éteint (port UDP {}).",
                        "Phone tunnel: off (UDP port {}).",
                        s.port
                    )
                }
            );
            if let Some(key) = &s.public_key {
                println!("{}", tr!("Clé publique : {key}", "Public key: {key}"));
            }
            for p in phone.peers() {
                println!("{}  {}  {}", p.id, p.name, p.address);
            }
        }
        PhoneCommand::On(port) => {
            phone.set_saved(Some(true), *port)?;
            println!(
                "{}",
                tr!(
                    "Tunnel du téléphone allumé sur le port UDP {} : ouvre-le dans le pare-feu du serveur.",
                    "Phone tunnel on, on UDP port {}: open it in the server's firewall.",
                    phone.summary().port
                )
            );
        }
        PhoneCommand::Off => {
            phone.set_saved(Some(false), None)?;
            println!(
                "{}",
                tr!("Tunnel du téléphone éteint.", "Phone tunnel off.")
            );
        }
        PhoneCommand::Add(name) => {
            let (config, peer) = phone.add_phone(name, args.endpoint.as_deref())?;
            let qr = qrcode::QrCode::new(config.as_bytes())
                .map(|c| {
                    c.render::<qrcode::render::unicode::Dense1x2>()
                        .quiet_zone(true)
                        .build()
                })
                .unwrap_or_default();
            println!(
                "{}\n\n{qr}\n\n{config}\n{}",
                tr!(
                    "Téléphone « {} » ajouté ({}). Dans l'app WireGuard : + › Scanner un QR code.",
                    "Phone “{}” added ({}). In the WireGuard app: + › Scan from QR code.",
                    peer.name,
                    peer.address
                ),
                tr!(
                    "Cette config porte la clé privée du téléphone : elle n'est gardée nulle part, ne la partage pas.",
                    "This config holds the phone's private key: it is kept nowhere, do not share it."
                )
            );
        }
        PhoneCommand::Remove(id) => {
            let Some(peer) = phone.take_peer(id)? else {
                bail!(tr!(
                    "aucun téléphone {id} (escouade-server phone)",
                    "no phone {id} (escouade-server phone)"
                ));
            };
            // Its device's token revoked with it (SR1-03): it no longer passes by any way.
            match peer.device {
                Some(device) => {
                    devices_of(&data)?.revoke(&device)?;
                    println!(
                        "{}",
                        tr!(
                            "Téléphone {id} retiré et son accès révoqué.",
                            "Phone {id} removed and its access revoked."
                        )
                    );
                }
                None => println!(
                    "{}",
                    tr!(
                        "Téléphone {id} retiré du tunnel (il n'était lié à aucun appareil).",
                        "Phone {id} removed from the tunnel (it was tied to no device)."
                    )
                ),
            }
        }
    }
    Ok(())
}

/// The devices of `data`, their tokens in the server's file.
fn devices_of(data: &DataDir) -> Result<Devices> {
    let store = Arc::new(secrets::FileStore::open(data)?);
    Ok(Devices::load(data, store))
}

/// `devices`: the list.
fn devices(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    // Those gone of themselves whose line remains too (ESC-951): revoking one takes the devices born of it.
    let list = devices_of(&data)?.shown();
    if list.is_empty() {
        println!(
            "{}",
            tr!(
                "Aucun appareil appairé (escouade-server pair).",
                "No paired device (escouade-server pair)."
            )
        );
        return Ok(());
    }
    let date = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    };
    for d in list {
        if let Some(left) = d.left_at {
            println!(
                "{}  {}  {}",
                d.id,
                d.name,
                tr!(
                    "parti de lui-même le {} ; des appareils appairés depuis lui restent (devices revoke {} les retire)",
                    "left of itself on {}; devices paired from it remain (devices revoke {} removes them)",
                    date(left),
                    d.id
                )
            );
            continue;
        }
        let seen = d.last_seen.map(date).unwrap_or_else(|| "—".into());
        // A browser's device says so (BC-2): « Navigateur · Chrome · 127.0.0.1:8765 », to know which to revoke.
        let name = match d.kind() {
            Some(kind) => format!("{}  ({kind})", d.name),
            None => d.name.clone(),
        };
        println!(
            "{}  {}  {}",
            d.id,
            name,
            tr!(
                "appairé le {}, vu le {seen}",
                "paired on {}, seen on {seen}",
                date(d.created_at)
            )
        );
    }
    Ok(())
}

/// `devices revoke <id>`: the device can no longer connect; a server that runs closes its connections within seconds.
fn revoke(args: &Args, id: &str) -> Result<()> {
    let data = data_of(args)?;
    if !devices_of(&data)?.revoke(id)? {
        bail!(tr!(
            "aucun appareil {id} (escouade-server devices)",
            "no device {id} (escouade-server devices)"
        ));
    }
    println!("{}", tr!("Appareil {id} révoqué.", "Device {id} revoked."));
    Ok(())
}

/// `config` (ESC-702): the automatic update and its channel changed when asked, then said.
fn config(args: &Args, automatic: Option<bool>, beta: Option<bool>) -> Result<()> {
    let data = data_of(args)?;
    autoupdate::configure(&data, automatic, beta)?;
    if status::supervisor() == Some(status::Supervisor::Docker) {
        println!(
            "{}",
            tr!(
                "Dans l’image Docker, rien n’est remplacé : le serveur dit seulement qu’une nouvelle image existe.",
                "In the Docker image, nothing is replaced: the server only says that a new image exists."
            )
        );
    }
    println!("{}", autoupdate::shown(&data));
    Ok(())
}

/// `health`: the server of the folder runs and still writes its status (`status`): exit code 0, else 1 and why.
fn health(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    let Some(s) = status::read(&data) else {
        bail!(tr!(
            "aucun serveur lancé sur {}",
            "no server running on {}",
            data.root().display()
        ));
    };
    status::healthy(&s, crate::model::now_ms(), status::alive).map_err(|e| anyhow!(e))?;
    // On a socket (ESC-706): it is still there, a socket. Nothing connects to it: the server would log an empty
    // connection as a refused one.
    if let Some(path) = &s.socket {
        status::socket_there(std::path::Path::new(path)).map_err(|e| anyhow!(e))?;
    }
    println!("{}", running_line(&s));
    Ok(())
}

/// `escouade-server X en marche (processus N, API sur …)`.
fn running_line(s: &status::Status) -> String {
    match &s.socket {
        Some(path) => tr!(
            "escouade-server {} en marche (processus {}, API sur la socket {path})",
            "escouade-server {} running (process {}, API on the socket {path})",
            s.version,
            s.pid
        ),
        None => tr!(
            "escouade-server {} en marche (processus {}, API sur {})",
            "escouade-server {} running (process {}, API on {})",
            s.version,
            s.pid,
            s.api
        ),
    }
}

/// `status [--json]` (ESC-706): what the server of the folder says of itself, running or not: whether it runs, its
/// version, where its API listens.
fn status_command(args: &Args) -> Result<()> {
    let data = data_of(args)?;
    let now = crate::model::now_ms();
    let s = status::read(&data).filter(|s| status::healthy(s, now, status::alive).is_ok());
    if args.json {
        println!("{}", serde_json::to_string(&status::Said::of(s.as_ref()))?);
        return Ok(());
    }
    match s {
        Some(s) => println!("{}", running_line(&s)),
        None => println!(
            "{}",
            tr!(
                "aucun serveur lancé sur {}",
                "no server running on {}",
                data.root().display()
            )
        ),
    }
    Ok(())
}

/// The folder of the resources beside the program (the seed of the plugins, `seed/`), when it has one.
fn resources() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|d| d.to_path_buf())
        .filter(|d| d.join("seed").is_dir())
}

/// The stop the system asks for: SIGTERM (systemd, `docker stop`) or SIGINT (Ctrl+C); Ctrl+C under Windows.
async fn stop_asked() -> &'static str {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
        ) {
            (Ok(mut term), Ok(mut int)) => tokio::select! {
                _ = term.recv() => "SIGTERM",
                _ = int.recv() => "SIGINT",
            },
            _ => {
                let _ = tokio::signal::ctrl_c().await;
                "SIGINT"
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
        "Ctrl+C"
    }
}

/// The server, until the system asks it to stop.
fn run(args: &Args, web: Web) -> Result<()> {
    let page = browser_page(args.browser, web)?;
    let data = data_of(args)?;
    // A restoration ready switches in before anything holds the data folder (ESC-78): its log once the log is open.
    let restored = restore::on_start(data.root());
    logs::install(data.root(), args.debug);
    for line in restored {
        log::info!("{line}");
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("escouade-server")
        .build()?;
    // What the core spawns runs on this runtime.
    tauri::async_runtime::set(runtime.handle().clone());
    let endpoint = Endpoint {
        listen: args.listen,
        port: args.port,
        hosts: args.hosts.clone(),
        proxies: args.proxies.clone(),
        gate: args.gate || args.gate_loopback,
        page,
        socket: args.socket.clone(),
        private: crate::privateentry::Asked {
            gate: args.gate || args.gate_loopback,
            loopback: args.gate_loopback,
            listen: args.connector.listen,
            cert: args.connector.cert.clone(),
            key: args.connector.key.clone(),
            url: args.connector.url.clone(),
            proxies: args.proxies.clone(),
        },
        tls: args.tls.clone(),
        claim: args.claim.clone(),
    };
    let done = runtime.block_on(serve(
        data,
        endpoint,
        Limits::default(),
        |_| {},
        stop_asked(),
    ));
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    done
}

/// The page `--browser` asks for (BC-1), none without it; refused when the binary carries none (a build without
/// `ESCOUADE_WEB_DIST`): `--browser` never starts a server that serves nothing.
pub fn browser_page(asked: bool, web: Web) -> Result<Option<Arc<Page>>> {
    if !asked {
        return Ok(None);
    }
    match Page::embedded(web.files)? {
        Some(page) => {
            log::debug!("escouade-server: the browser's page: {}", web.mark);
            Ok(Some(Arc::new(page)))
        }
        None => Err(Invalid(tr!(
            "--browser : ce escouade-server n’a pas la page du navigateur (construit sans ESCOUADE_WEB_DIST : npm run build:web, puis cargo build avec ESCOUADE_WEB_DIST=dist-web)",
            "--browser: this escouade-server carries no browser page (built without ESCOUADE_WEB_DIST: npm run build:web, then cargo build with ESCOUADE_WEB_DIST=dist-web)"
        ))
        .into()),
    }
}

/// Where the API listens: 127.0.0.1:`port`, or `listen`:`port`, asked for in so many words, said loudly.
fn listen_on(listen: Option<IpAddr>, port: u16) -> Result<Listen> {
    match listen {
        None => Ok(Listen::Port(port)),
        Some(ip) if ip.is_loopback() => {
            let socket = std::net::TcpListener::bind(SocketAddr::new(ip, port))
                .with_context(|| format!("{ip}:{port}"))?;
            Ok(Listen::Bound(socket))
        }
        Some(ip) => {
            let warning = tr!(
                "ATTENTION : l’API distante écoute sur {ip}:{port}, pas seulement sur 127.0.0.1 (--listen). Qui atteint ce port peut tenter de s’appairer : garde-le derrière un tunnel, un réseau privé ou un proxy, jamais ouvert sur Internet.",
                "WARNING: the remote API listens on {ip}:{port}, not on 127.0.0.1 alone (--listen). Whoever reaches this port may try to pair: keep it behind a tunnel, a private network or a proxy, never open to the Internet."
            );
            eprintln!("{warning}");
            log::warn!("{warning}");
            let socket = std::net::TcpListener::bind(SocketAddr::new(ip, port))
                .with_context(|| format!("{ip}:{port}"))?;
            Ok(Listen::Bound(socket))
        }
    }
}

/// Where the API listens, and the names it takes in a `Host` besides the loopback's.
#[derive(Debug, Clone, Default)]
pub struct Endpoint {
    /// Another address than 127.0.0.1, asked for in so many words (`--listen`).
    pub listen: Option<IpAddr>,
    pub port: u16,
    /// `--allow-host`.
    pub hosts: Vec<String>,
    /// `--trust-proxy`.
    pub proxies: Vec<IpAddr>,
    /// `--gate` (RP-1).
    pub gate: bool,
    /// The page of the browser's client (`--browser`, BC-1): none by default.
    pub page: Option<Arc<Page>>,
    /// `--socket` (ESC-706): a Unix socket in place of the port.
    pub socket: Option<PathBuf>,
    /// The private network (RP-4): `--connector-listen` and its company (its `gate` is `--gate` too).
    pub private: crate::privateentry::Asked,
    /// How the API is served elsewhere than the loopback (EX-0): a certificate given, or behind a proxy.
    pub tls: TlsArgs,
    /// How a new server is claimed (EX-2).
    pub claim: ClaimArgs,
}

impl Endpoint {
    /// 127.0.0.1:`port`.
    pub fn port(port: u16) -> Self {
        Self {
            port,
            ..Self::default()
        }
    }
}

/// The server on `data`: the core started, the API served (`ready` is told it), until `stop` comes; then the API
/// closed and the core stopped as when the app quits, its state written. On a runtime of Tokio.
pub async fn serve(
    data: DataDir,
    endpoint: Endpoint,
    limits: Limits,
    ready: impl FnOnce(&Arc<RemoteApi>),
    stop: impl Future<Output = &'static str>,
) -> Result<()> {
    // The data folder first: nothing of it is touched while another process holds it.
    // Its refusal keeps its type (`FolderHeld`): the exit code says it (`EXIT_HELD`).
    let lock = crate::headless::InstanceLock::acquire(data.root())?;
    // A file that is there and cannot be read starts nothing on its defaults (ESC-915); the supervisor starts it again.
    crate::startfiles::check(&data)?;
    let store = Arc::new(secrets::FileStore::open(&data)?);
    let mut host = HeadlessHost::new(resources()).with_secrets(store.clone());
    // In a build of development only, another version (the e2e of « Mettre à jour le serveur », ESC-702).
    if let Some(v) = test_version() {
        host = host.with_version(&v);
    }
    // And other protocols (ESC-834): a server too old, or too new, for this build's clients.
    if let Some(p) = test_protocols() {
        host = host.with_protocols(p);
    }
    let host = Arc::new(host);
    let root = data.root().to_path_buf();
    let listen = endpoint.listen;
    // Where the API listens, bound before the core starts: a socket or a port refused starts nothing.
    // https elsewhere than the loopback (EX-0): its own certificate, drawn at the first start, unless behind a proxy or
    // given one.
    // The tests of a build of development (EX-3): its own certificate on the loopback too, as on a host, without
    // listening elsewhere (`ESCOUADE_SERVER_TEST_OWN_TLS=1`).
    let own_on_loopback = cfg!(debug_assertions)
        && std::env::var("ESCOUADE_SERVER_TEST_OWN_TLS").is_ok_and(|v| v == "1");
    let serving = cert::serving(
        &endpoint.tls,
        endpoint.listen,
        endpoint.socket.is_some(),
        !endpoint.hosts.is_empty() || !endpoint.proxies.is_empty(),
        &root,
        &escouade_cert::own::names_from_env(),
        if own_on_loopback {
            cert::Loopback::OwnCertificate
        } else {
            cert::Loopback::Http
        },
    )?;
    let (listening, socket) = listening_of(&endpoint, serving.tls.clone())?;
    // The process groups of agents a killed server left behind, stopped before any agent starts (as the app).
    crate::agentgroups::start(root.join("agent-groups.json"));
    let headless = Headless::start_locked(lock, data, host);
    let core = headless.core.clone();
    // The teams of the team server (OE-1): a machine of the team in server mode is a device of its own, served to the
    // remote windows; `escouade-server team pair` (another process) leaves its request for it.
    let teams = headless.open_teams();
    teampair::watch(teams, root.clone());
    let api = match headless.serve_remote_on(listening, limits).await {
        Ok(api) => api,
        Err(e) => {
            stop_core(headless).await;
            return Err(e);
        }
    };
    // Its own certificate's names go in a `Host` too: the names a device reaches it by (EX-0).
    let mut hosts = endpoint.hosts.clone();
    if let Some(own) = &serving.own {
        for name in escouade_cert::own::host_names(own.names()) {
            if !hosts.contains(&name) {
                hosts.push(name);
            }
        }
    }
    api.allow_hosts(hosts);
    api.set_tls(crate::remoteapi::server::Served {
        mode: serving.mode,
        own: serving.own.clone(),
        data: Some(root.clone()),
    });
    api.trust_proxies(endpoint.proxies.clone());
    api.serve_page(endpoint.page.clone());
    // The phone's tunnel (ESC-567), when Réglages de l'espace › Téléphone turned it on: the same API, in the tunnel.
    core.phone.attach(&api);
    core.phone.mark_server();
    // Its Kanbans go up to 64 tickets at once (ESC-620).
    core.mark_server();
    // The VAPID key of Web Push (ESC-6), made at the first start, kept with the other secrets; never logged.
    if let Err(e) = crate::webpush::Vapid::ensure(&*core.secrets) {
        log::warn!("escouade-server: no VAPID key, no Web Push for the PWA: {e:#}");
    }
    // The private network (RP-1, RP-4), before any agent starts: the gate, the agents’ one proxy, and the connectors'
    // entry, whose channels the gate goes through; neither when a policy forbids it (`servers.privateNetwork`).
    let mut private = endpoint.private.clone();
    private.gate |= endpoint.gate;
    if private.proxies.is_empty() {
        private.proxies = endpoint.proxies.clone();
    }
    if private.any() {
        if let Err(e) = core.start_private_network(private, store.clone()).await {
            stop_core(headless).await;
            return Err(e);
        }
    }
    {
        let core = core.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = core.phone.apply(&core).await {
                log::warn!("escouade-server: the phone's tunnel is off: {e:#}");
            }
            // `escouade-server phone on|off|add|remove` from another process: its file read again, applied.
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if core.phone.reload_if_changed() {
                    if let Err(e) = core.phone.apply(&core).await {
                        log::warn!("escouade-server: the phone's tunnel: {e:#}");
                    }
                }
            }
        });
    }
    let addr = api.addr();
    let socket_path = socket.as_ref().map(socket_shown);
    let shown = match (&socket_path, listen) {
        (Some(path), _) => path.clone(),
        (None, Some(ip)) if !ip.is_loopback() => addr.to_string(),
        (None, _) => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port()).to_string(),
    };
    match &socket_path {
        Some(path) => log::info!(
            "escouade-server {} ready: remote API on the socket {path} (ws://…{}), data in {}, secrets in {}",
            env!("CARGO_PKG_VERSION"),
            crate::remoteapi::proto::PATH,
            root.display(),
            store.path().display()
        ),
        None => log::info!(
            "escouade-server {} ready: remote API on {}://{shown}{}, data in {}, secrets in {}",
            env!("CARGO_PKG_VERSION"),
            serving.scheme(),
            crate::remoteapi::proto::PATH,
            root.display(),
            store.path().display()
        ),
    }
    // What the app does once its core is up, but its window (ESC-128, ESC-124, ESC-133).
    let migrating = core.clone();
    tauri::async_runtime::spawn(async move { migrating.migrate_accounts().await });
    let warm = core.clone();
    tauri::async_runtime::spawn_blocking(move || warm.warm_claude());
    core.read_all_account_models();
    crate::selfupdate::watch(core.clone());
    // Its own update (ESC-702): its channel looked at, a version put in place, the restart at rest.
    let own_update = server_update(&core);
    if !endpoint.hosts.is_empty() {
        log::info!(
            "escouade-server: the API takes the Host {} besides the loopback's (--allow-host)",
            endpoint.hosts.join(", ")
        );
    }
    if let Some(page) = &endpoint.page {
        log::info!(
            "escouade-server: the browser's page on http://{shown}/ ({}; --browser): through a tunnel, or behind a proxy in https:// alone",
            page.summary
        );
    }
    if !endpoint.proxies.is_empty() {
        let proxies: Vec<String> = endpoint.proxies.iter().map(IpAddr::to_string).collect();
        log::info!(
            "escouade-server: X-Forwarded-For read from {} alone (--trust-proxy)",
            proxies.join(", ")
        );
    }
    // A new server (EX-2): it waits for its owner's key, or writes its claim code in the log with the short
    // fingerprint of its own certificate, at each start until it is taken.
    api.set_claim(Some(claim_of(&endpoint.claim, &root, &serving)?));
    if api.claimable() {
        if api.waits_for_setup() {
            let line = in_ui(
                escouade_cert::setup::WAITS_LINE,
                escouade_cert::setup::WAITS_LINE_EN,
            );
            eprintln!("{line}");
            log::info!("{line}");
        }
        let claim = api.claim_line();
        eprintln!("{claim}");
        log::info!("{claim}");
        if api.devices().list().is_empty() {
            log::info!("{}", first_start_hint(status::supervisor()));
        }
    } else if api.devices().list().is_empty() {
        log::warn!("escouade-server: no device any more, and this server was taken already: inscribe another owner's key (ESCOUADE_OWNER), then restart it");
    }
    // What it says of itself, for `health` and `update` beside it.
    let writer = tauri::async_runtime::spawn(write_status(
        core.clone(),
        shown.clone(),
        socket_path.clone(),
    ));
    ready(&api);
    // A restoration switched in at this start (ESC-78): it serves, so the folders of before go.
    restore::confirm(&root);
    let restoring = restore::restarting(&root);
    let why = match &own_update {
        Some(u) => tokio::select! {
            why = stop => why,
            _ = u.restarting() => "update",
            _ = restoring => "restore",
        },
        None => tokio::select! {
            why = stop => why,
            _ = restoring => "restore",
        },
    };
    log::info!("escouade-server: {why}: stopping (the agents' turns are cut, the state written)");
    writer.abort();
    core.private_network.close();
    core.gate.stop();
    let status_data = core.data.clone();
    drop(core);
    stop_core(headless).await;
    status::remove(&status_data);
    // The socket removed at the clean stop, its lock let go (ESC-706); none under Windows.
    #[cfg(unix)]
    drop(socket);
    #[cfg(not(unix))]
    let _ = socket;
    log::info!("escouade-server: stopped");
    Ok(())
}

/// The socket bound, as `server-status.json` and the log say it.
#[cfg(unix)]
fn socket_shown(bound: &socket::Bound) -> String {
    bound.path().display().to_string()
}

/// No socket under Windows: never called there.
#[cfg(not(unix))]
fn socket_shown(bound: &NoSocket) -> String {
    match *bound {}
}

/// What holds a socket bound: nothing under Windows.
#[cfg(not(unix))]
enum NoSocket {}

#[cfg(unix)]
type SocketHeld = socket::Bound;
#[cfg(not(unix))]
type SocketHeld = NoSocket;

/// Where the API of `endpoint` listens, bound now: its socket (`--socket`, held until the server stops) or its port.
fn listening_of(
    endpoint: &Endpoint,
    tls: Option<Arc<rustls::ServerConfig>>,
) -> Result<(Listen, Option<SocketHeld>)> {
    match &endpoint.socket {
        #[cfg(unix)]
        Some(path) => {
            let (listener, bound) = socket::bind(path)?;
            Ok((Listen::Unix(listener), Some(bound)))
        }
        #[cfg(not(unix))]
        Some(_) => bail!(tr!(
            "--socket : pas de socket Unix sous Windows ; le serveur y écoute sur un port (--port)",
            "--socket: no Unix socket under Windows; the server listens on a port there (--port)"
        )),
        None => {
            let listen = listen_on(endpoint.listen, endpoint.port)?;
            // In TLS (EX-0): its own certificate, or one given.
            Ok(match (listen, tls) {
                (Listen::Bound(socket), Some(config)) => (Listen::Tls(socket, config), None),
                (Listen::Port(port), Some(config)) => {
                    let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
                        .with_context(|| format!("127.0.0.1:{port}"))?;
                    (Listen::Tls(socket, config), None)
                }
                (listen, _) => (listen, None),
            })
        }
    }
}

/// In a build of development, `ESCOUADE_SERVER_TEST_VERSION`: the version the server says it is (never in a release).
fn test_version() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("ESCOUADE_SERVER_TEST_VERSION")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| update::is_version(v))
}

/// In a build of development, `ESCOUADE_SERVER_TEST_PROTOCOL` (`N` or `MIN-N`): the protocols of the remote API the
/// server says it speaks (never in a release, ESC-834).
fn test_protocols() -> Option<crate::remoteapi::proto::Protocols> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("ESCOUADE_SERVER_TEST_PROTOCOL")
        .ok()
        .and_then(|v| crate::remoteapi::proto::Protocols::parse(&v))
}

/// The server's own update (ESC-702), kept in the core for the remote API and its commands, its loop started.
fn server_update(core: &Arc<crate::core::Core>) -> Option<Arc<autoupdate::ServerUpdate>> {
    let target = match autoupdate::Target::here() {
        Ok(t) => t,
        Err(e) => {
            log::warn!("escouade-server update: no automatic update: {e:#}");
            return None;
        }
    };
    let client = match update::client(&core.settings.read()) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("escouade-server update: no automatic update: {e:#}");
            return None;
        }
    };
    let source = autoupdate::Source {
        client,
        base: update::base(),
        key: update::key(),
        arch: update::arch().to_string(),
    };
    let u = autoupdate::ServerUpdate::new(&core.host.version(), core.data.clone(), source, target);
    // A build of development reads no real release by itself (as the app, ESC-543): a release of test, or nothing.
    let u = if cfg!(debug_assertions) && std::env::var(update::URL_VAR).is_err() {
        log::info!(
            "escouade-server update: a build of development looks for no version by itself without {}",
            update::URL_VAR
        );
        u.without_looking()
    } else {
        u
    };
    let _ = core.server_update.set(u.clone());
    u.watch(core.clone());
    Some(u)
}

/// What the log of a server with no paired device says: how to pair one (never a code).
/// How `serving` may be claimed (EX-2): its id, the owner's key read from `--owner`/`ESCOUADE_OWNER` (a value that is
/// none refuses to start: no server waits for a key nobody holds), `ESCOUADE_CLAIM_KEY` (one that is none is said and
/// left aside), and, without an owner, a claim code drawn for this start.
pub fn claim_of(
    args: &ClaimArgs,
    root: &std::path::Path,
    serving: &cert::Serving,
) -> Result<crate::remoteapi::claim::ClaimConfig> {
    use crate::remoteapi::claim::{self as c, ClaimConfig, CodeGate};
    let server = c::server_id(root, serving.own.as_ref().map(|o| o.id()))?;
    let owner = match args.owner.as_deref() {
        None => None,
        Some(text) => Some(c::OwnerKey::parse(text).ok_or_else(|| {
            Invalid(tr!(
                "ESCOUADE_OWNER (--owner) n’est pas une clé de propriétaire : copie la ligne que donne Escouade, « escouade-owner:ed25519:… »",
                "ESCOUADE_OWNER (--owner) is not an owner's key: copy the line Escouade gives, “escouade-owner:ed25519:…”"
            ))
        })?),
    };
    let claim_key = args.claim_key.as_deref().and_then(|text| {
        let key = c::claim_key_of(text);
        if key.is_none() {
            log::warn!("escouade-server: ESCOUADE_CLAIM_KEY is not 32 bytes in hexadecimal or base64: left aside");
        }
        key
    });
    // Never its value in the log (ESC-977): what it is, or why it is left aside.
    let setup = match escouade_cert::setup::read(args.setup_key.as_deref(), owner.is_some()) {
        None => None,
        Some(Ok(key)) => Some(escouade_cert::setup::SetupGate::new(key)),
        Some(Err(ignored)) => {
            log::warn!("{}", in_ui(ignored.line(), ignored.line_en()));
            None
        }
    };
    let code = owner.is_none().then(c::draw_code);
    Ok(ClaimConfig {
        server,
        owner,
        claim_key,
        code: code.map(|code| parking_lot::Mutex::new(CodeGate::shown(&code))),
        setup: parking_lot::Mutex::new(setup),
    })
}

/// One of two texts already written, in the interface's language.
fn in_ui(fr: &'static str, en: &'static str) -> &'static str {
    match escouade_base::i18n::ui() {
        escouade_base::i18n::Lang::Fr => fr,
        escouade_base::i18n::Lang::En => en,
    }
}

pub fn first_start_hint(supervisor: Option<status::Supervisor>) -> String {
    let how = if supervisor == Some(status::Supervisor::Docker) {
        "docker exec <container> escouade-server pair"
    } else {
        "escouade-server pair"
    };
    tr!(
        "Aucun appareil appairé. Prends ce serveur depuis Escouade, Réglages › Serveurs › Ajouter un serveur : par la clé de ton poste inscrite (ESCOUADE_OWNER), ou par le code de prise ci-dessus. Sinon : « {how} » sur ce serveur.",
        "No paired device. Claim this server from Escouade, Settings › Servers › Add a server: by your computer's key inscribed (ESCOUADE_OWNER), or by the claim code above. Else: “{how}” on this server."
    )
}

/// `server-status.json`, written again every `status::EVERY` and as soon as what would keep a restart waiting
/// changes (`updates::busy`, as the app's automatic restart reads it), until the task is stopped.
async fn write_status(core: Arc<crate::core::Core>, api: String, socket: Option<String>) {
    let updates = crate::updates::Updates::default();
    let supervisor = status::supervisor();
    let started_at = crate::model::now_ms();
    let mut written: Option<(Option<String>, usize, Option<autoupdate::State>)> = None;
    let mut last = std::time::Instant::now();
    loop {
        let now = crate::model::now_ms();
        let snapshot = crate::updates::snapshot(&core, &updates, now);
        let busy = crate::updates::busy(&snapshot).map(|b| status::busy_word(b).to_string());
        let update = core.server_update.get().map(|u| u.state());
        let seen = (busy.clone(), snapshot.turns, update.clone());
        if written.as_ref() != Some(&seen) || last.elapsed() >= status::EVERY {
            let s = status::Status {
                pid: std::process::id(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                api: api.clone(),
                socket: socket.clone(),
                started_at,
                at: now,
                busy,
                turns: snapshot.turns,
                supervisor,
                update,
            };
            if let Err(e) = status::write(&core.data, &s) {
                log::warn!("escouade-server: {} not written: {e:#}", status::FILE);
            }
            written = Some(seen);
            last = std::time::Instant::now();
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// The core stopped off the runtime's threads (its plugins are waited for): the API closed, the agents, terminals and
/// plugins stopped, the state written.
async fn stop_core(headless: Headless) {
    let stopped = tokio::task::spawn_blocking(move || headless.stop()).await;
    if let Err(e) = stopped {
        log::error!("escouade-server: the stop did not finish: {e}");
    }
}

//! « Se connecter à un serveur » (ESC-537, `docs/SERVER-UX.md` § 2 and 3, MS-3): the servers this computer knows, the
//! SSH tunnel to the one the window is on, the pairing, and the states of a connection.
//!
//! - **The servers known** (`servers.json` in the app's data, this computer's): a name (« Travail »), the SSH host
//!   (`acme-escouade`, or one typed), the server's port, the name of this computer there, the last state seen. No
//!   token: each one is kept **in the keychain of this computer, one per server** (`server-token-<id>`), or, where there
//!   is none (Linux), in `servers-tokens.json`, readable by its owner alone; never in the settings, never in the log.
//! - **The dialog** ([`Servers::attempt`]): the policy of this computer first (`servers.allowed`), then the tunnel and
//!   the handshake without a token (Escouade answers? its version?), then the pairing by a code typed or got by SSH
//!   (`escouade-server pair` run through the same host), then the handshake with the token.
//! - **The window on a server** ([`Servers::open`]): the tunnel kept up — `ssh` ended is started again at the delays
//!   of the window's own tries (250 ms … 5 s), on the same local port when it is still free; an end that trying again
//!   cannot mend (a host key, a refused account) stops it, and says why. The window asks where to connect
//!   ([`Servers::link`]) before each of its tries.
//! - **Several servers at once** (ESC-539, the spaces; ESC-732, chosen in the title bar): every server known keeps its own tunnel up, each
//!   with its own tries ([`Servers::resume`] at the start, [`Servers::ensure`] after a pairing): the switcher of the title bar
//!   and « Partout » read each space through it, and a space opens in its own window ([`Servers::link_of`]). One that
//!   goes down never touches another's.
//! - **Forgetting a server** ([`Servers::forget`]): the server asked to revoke this computer when it answers (S15), its
//!   token and its line forgotten here; the agents of the server go on.
//!
//! A server is another machine: nothing it says is run here, its texts are data; nothing listens but on this
//! computer's 127.0.0.1.

pub mod claim;
pub mod client;
pub mod received;
pub mod recognize;
pub mod sshconfig;
pub mod tunnel;
#[cfg(feature = "desktop")]
pub mod window;

use crate::integrations::secrets::{keep_secret, SecretStore};
use crate::model::{new_id, now_ms};
use crate::remoteapi::proto::{Machine, Revoked};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tunnel::{Dest, Failure, Remote, Ssh, Tunnel, Why};

/// The file of the servers known, in the app's data.
pub const FILE: &str = "servers.json";
/// Where the tokens go when the system has no keychain (Linux): readable by the owner alone.
pub const TOKENS_FILE: &str = "servers-tokens.json";

/// The delays between two starts of a tunnel that ended, growing to their bound (as the window's tries).
pub const RETRY_DELAYS: [u64; 6] = [250, 500, 1000, 2000, 4000, 5000];

/// How long « le lancer d'ici par SSH » waits for `escouade-server pair`.
const PAIR_OVER_SSH_WAIT: Duration = Duration::from_secs(45);

/// The command « le lancer d'ici par SSH » runs on the host: `escouade-server pair`, found on the `PATH` of a shell
/// without login, or where the installation puts it.
pub const PAIR_COMMAND: &str = "sh -c 'for p in escouade-server \"$HOME/.local/bin/escouade-server\" /usr/local/bin/escouade-server /opt/escouade/escouade-server; do if command -v \"$p\" >/dev/null 2>&1; then exec \"$p\" pair; fi; done; echo \"escouade-server: not found\" >&2; exit 127'";

/// How long reading the server's status by SSH may take (`escouade-server status --json`, ESC-706).
const STATUS_WAIT: Duration = Duration::from_secs(30);

/// The command that reads where the server's API listens (ESC-706): `escouade-server status --json`, found as
/// [`PAIR_COMMAND`] finds it. Its answer says the socket, never guessed here (`%t` depends on the server's uid).
pub const STATUS_COMMAND: &str = "sh -c 'for p in escouade-server \"$HOME/.local/bin/escouade-server\" /usr/local/bin/escouade-server /opt/escouade/escouade-server; do if command -v \"$p\" >/dev/null 2>&1; then exec \"$p\" status --json; fi; done; echo \"escouade-server: not found\" >&2; exit 127'";

/// A server this computer knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub id: String,
    /// The space's name, the user's (« Travail »).
    pub name: String,
    /// The SSH host.
    pub dest: Dest,
    /// Its address (`HostName` of the config, or the host typed): what the title bar and the policy read.
    pub host: String,
    /// The port of `escouade-server` on it.
    pub remote_port: u16,
    /// The Unix socket of `escouade-server` on it (ESC-706), read from it by SSH: the tunnel goes there, not to the
    /// port. None: the port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
    /// This computer's name there.
    pub device: String,
    pub added_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Machine>,
    /// When the window was last on it, connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<i64>,
    /// What failed the last time, until it passes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    #[serde(default)]
    servers: Vec<Known>,
    /// The server the window is on; none: this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<String>,
    /// The servers claimed by their https address (EX-2), their token in the keychain; their window opens over https
    /// with EX-3.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    claimed: Vec<ClaimedServer>,
}

/// An execution server this computer claimed by its address (EX-2, `docs/TEAM-MULTI.md` § 5): its token kept as a
/// paired server's (`server-token-<id>`), its certificate pinned when it is its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimedServer {
    pub id: String,
    /// The space's name (« Travail »).
    pub name: String,
    /// Its address: `https://host[:port]` (`http://` on the loopback).
    pub url: String,
    /// This computer's name there.
    pub device: String,
    pub added_at: i64,
    /// The fingerprint of its own certificate, pinned; none for a public certificate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

/// What « Prendre le serveur » asks (EX-2): the address recognized, the space's name, this computer's name there, and
/// the way: the line of the log (`code`), else this computer's owner key, with the fingerprint pasted (`pasted`)
/// when no claim key proves it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerClaimAsk {
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub pasted: Option<String>,
}

/// The secrets of the claim where the system has no keychain (Linux): in the file of the tokens, readable by its owner
/// alone.
struct FileSecrets(PathBuf);

impl FileSecrets {
    fn read(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.0)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write(&self, map: &BTreeMap<String, String>) -> anyhow::Result<()> {
        if map.is_empty() {
            let _ = std::fs::remove_file(&self.0);
            return Ok(());
        }
        Ok(crate::paths::write_private(
            &self.0,
            &serde_json::to_vec_pretty(map)?,
        )?)
    }
}

impl SecretStore for FileSecrets {
    fn get(&self, name: &str) -> anyhow::Result<Option<String>> {
        Ok(self.read().get(name).cloned())
    }

    fn set(&self, name: &str, secret: &str) -> anyhow::Result<()> {
        let mut map = self.read();
        map.insert(name.to_string(), secret.to_string());
        self.write(&map)
    }

    fn delete(&self, name: &str) -> anyhow::Result<()> {
        let mut map = self.read();
        if map.remove(name).is_some() {
            self.write(&map)?;
        }
        Ok(())
    }
}

/// What went wrong with a server, as `docs/SERVER-UX.md` § 3 tells it: each says what happened, and the window says
/// what did not change and what to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Problem {
    /// Refused by this computer's policy, before any connection.
    Policy { message: String },
    /// `ssh` did not get there: no route, timed out, a name unknown, an account refused, forwards refused, no `ssh`.
    #[serde(rename_all = "camelCase")]
    Unreachable {
        why: Why,
        output: String,
        command: String,
    },
    /// The host's key is not known (or changed): Escouade accepts none in the user's place.
    #[serde(rename_all = "camelCase")]
    HostKey {
        changed: bool,
        output: String,
        command: String,
    },
    /// Nothing answers as Escouade on the server's port.
    #[serde(rename_all = "camelCase")]
    NoEscouade { output: String, command: String },
    /// The pairing code refused: `wrong`, `expired`, `none`, `tries`.
    Code { reason: String, message: String },
    /// Not the same version: which side to update, and for the server how, when it said it (ESC-515).
    ///
    /// `before_protocols` (ESC-855): the server is of before the protocols (it says none, or 0): it takes a client at
    /// its exact version alone. The server is then the one to update, once, never this computer.
    #[serde(rename_all = "camelCase")]
    Version {
        server: String,
        client: String,
        update: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server_update: Option<crate::remoteapi::proto::ServerUpdate>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        before_protocols: bool,
    },
    /// This computer's token is no longer good there: revoked (when, by whom) or unknown.
    Revoked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revoked: Option<Revoked>,
    },
    /// Refused by the server's own policy (`servers.remoteApi`), or for another reason it names.
    Refused { code: String, message: String },
}

impl Known {
    /// Where its tunnel goes on the server: its socket, else its port.
    pub fn remote(&self) -> Remote {
        match &self.socket {
            Some(path) => Remote::Socket(path.clone()),
            None => Remote::Port(self.remote_port),
        }
    }
}

impl Problem {
    fn of_failure(f: Failure) -> Problem {
        match f.why {
            Why::UnknownHostKey | Why::ChangedHostKey => Problem::HostKey {
                changed: f.why == Why::ChangedHostKey,
                output: f.output,
                command: f.command,
            },
            Why::NoEscouade => Problem::NoEscouade {
                output: f.output,
                command: f.command,
            },
            why => Problem::Unreachable {
                why,
                output: f.output,
                command: f.command,
            },
        }
    }

    pub(crate) fn of_refusal(
        r: client::Refusal,
        tunnel: Option<&Tunnel>,
        client_version: &str,
    ) -> Problem {
        match r {
            client::Refusal::NoEscouade { detail } => {
                // A forward the host refused when the connection came (`-L` listens here, the host says no then):
                // its own state, not « no Escouade » (ESC-706: a socket's refused, the fallback is the port).
                if let Some(t) = tunnel {
                    let why = tunnel::classify_for(&t.output(), t.remote.is_socket());
                    if matches!(why, Why::Forwarding | Why::SocketForwarding) {
                        return Problem::Unreachable {
                            why,
                            output: tunnel::shown_output(
                                &t.output().lines().map(str::to_string).collect::<Vec<_>>(),
                            ),
                            command: tunnel::shown_command(&t.dest, t.port, &t.remote),
                        };
                    }
                }
                let output = tunnel
                    .map(|t| {
                        tunnel::shown_output(
                            &t.output().lines().map(str::to_string).collect::<Vec<_>>(),
                        )
                    })
                    .filter(|o| !o.is_empty())
                    .unwrap_or(detail);
                Problem::NoEscouade {
                    output,
                    command: tunnel
                        .map(|t| tunnel::shown_command(&t.dest, t.port, &t.remote))
                        .unwrap_or_default(),
                }
            }
            client::Refusal::Refused {
                code,
                error,
                server_version,
                protocols,
                update,
                reason,
                revoked,
                server_update,
            } => match code.as_str() {
                "version" => {
                    // A server of before the protocols (ESC-855): whatever it says, it is the one to update.
                    let before_protocols = before_protocols(protocols);
                    Problem::Version {
                        server: server_version.unwrap_or_default(),
                        client: client_version.to_string(),
                        update: if before_protocols {
                            crate::remoteapi::proto::UPDATE_SERVER.into()
                        } else {
                            update.unwrap_or_else(|| "server".into())
                        },
                        server_update,
                        before_protocols,
                    }
                }
                "token" => Problem::Revoked { revoked },
                "pairing" => Problem::Code {
                    reason: reason.unwrap_or_else(|| "wrong".into()),
                    message: error,
                },
                _ => Problem::Refused {
                    code,
                    message: error,
                },
            },
        }
    }
}

/// Whether a server that says `protocols` with its version is of before the protocols (ESC-855): it says none, or 0 (a
/// build of development's e2e, `ESCOUADE_SERVER_TEST_PROTOCOL=0`). It takes a client at its exact version alone.
pub fn before_protocols(protocols: Option<crate::remoteapi::proto::Protocols>) -> bool {
    protocols.is_none_or(|p| p.protocol == 0)
}

/// Whether this computer, at `client`, goes with a server not paired yet at `server` (ESC-834): by their protocols when
/// the server says them, else (a server of before them, or none said) by the same version. The side to update if not:
/// a server of before the protocols is always the one (ESC-855), never this computer, which speaks them.
pub fn paired_with(
    server: &str,
    protocols: Option<crate::remoteapi::proto::Protocols>,
    client: &str,
) -> Option<&'static str> {
    use crate::remoteapi::proto;
    match protocols {
        Some(p) => proto::verdict(
            p,
            server,
            client,
            Some((proto::PROTOCOL, proto::MIN_SERVER_PROTOCOL)),
        ),
        None => (!server.is_empty() && server != client).then_some(proto::UPDATE_SERVER),
    }
}

/// A server as the window shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    #[serde(flatten)]
    pub known: Known,
    /// The window is on it.
    pub active: bool,
    /// The SSH host as typed back (`acme-escouade`, `escouade@vps.example.net:2222`).
    pub ssh: String,
}

/// The servers known, for « Réglages › Serveurs » and the title bar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub servers: Vec<ServerView>,
    pub active: Option<String>,
    /// The tokens are kept in a file of this computer, not in a keychain (Linux).
    pub tokens_in_file: bool,
    /// This computer's name, as a server will be told it (« DESKTOP-7QK2 · Windows »).
    pub this_device: String,
    /// The policies of this computer (ESC-539): what « Partout » and the notifications of a work server follow, even
    /// while the window is on a server (whose own the window reads otherwise).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locks: Option<crate::locks::Locks>,
    /// The servers claimed by their address (EX-2), whose window opens over https with EX-3.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claimed: Vec<ClaimedServer>,
}

/// How the tunnel of the active server stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum TunnelState {
    /// Being started, or started again (`tries`: how many times since it went down; `since`: when).
    #[serde(rename_all = "camelCase")]
    Starting { tries: u32, since: Option<i64> },
    /// Its forward listens.
    Up,
    /// Down for good until the user does something.
    Failed { problem: Problem },
}

/// Where the window connects to its server, before each of its tries.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub url: String,
    pub token: String,
    pub version: String,
    pub server: ServerView,
    pub tunnel: TunnelState,
}

/// A port of the server relayed to this computer (ESC-538).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relayed {
    /// This computer's port, on 127.0.0.1.
    pub local: u16,
    /// The server's port, on its 127.0.0.1.
    pub remote: u16,
}

/// The first steps of the dialog: a tunnel open to a host, before (or for) a pairing.
struct Attempt {
    tunnel: Arc<Tunnel>,
    dest: Dest,
    host: String,
    remote_port: u16,
    socket: Option<String>,
    /// Pairing again a server known (its token revoked): the same line.
    existing: Option<String>,
}

/// What the dialog's step « Connexion » found.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reached {
    pub attempt: String,
    pub version: String,
    /// The space's name to suggest (the SSH alias, the host).
    pub name: String,
    /// This computer's name to suggest.
    pub device: String,
    pub host: String,
}

/// The answer of a step: done, or the state to show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum Outcome<T: Serialize> {
    Ok { value: T },
    Problem { problem: Problem },
}

fn problem<T: Serialize>(p: Problem) -> Outcome<T> {
    Outcome::Problem { problem: p }
}

/// The tunnel of a server, kept up.
struct Live {
    id: String,
    port: Arc<Mutex<u16>>,
    state: Arc<Mutex<TunnelState>>,
    wake: Arc<tokio::sync::Notify>,
    stop: Arc<tokio::sync::Notify>,
    current: Arc<Mutex<Current>>,
}

/// The tunnel its watcher runs now, held here too (ESC-541): stopped at once by whoever stops the watch, not by the
/// watcher's task, which may never run again (the app exiting, a runtime that is never shut down).
#[derive(Default)]
struct Current {
    tunnel: Option<Arc<Tunnel>>,
    /// The watch stopped: a tunnel started meanwhile is stopped as it comes.
    closed: bool,
}

impl Live {
    /// The watch stopped, and its tunnel with what it started, now.
    fn close(self) {
        let tunnel = {
            let mut c = self.current.lock();
            c.closed = true;
            c.tunnel.take()
        };
        if let Some(t) = tunnel {
            t.stop();
        }
        self.stop.notify_one();
        self.stop.notify_waiters();
    }
}

/// The policy of this computer for a server's address (`Locks::check_ssh_server`).
pub type Policy = Arc<dyn Fn(&str) -> Result<()> + Send + Sync>;

pub struct Servers {
    file: PathBuf,
    tokens_file: PathBuf,
    store: Arc<dyn SecretStore>,
    ssh: Ssh,
    version: String,
    policy: Policy,
    ssh_config: Option<PathBuf>,
    saved: Mutex<Saved>,
    attempts: Mutex<HashMap<String, Attempt>>,
    /// The tunnels kept up, by server.
    live: Mutex<HashMap<String, Live>>,
    /// The ports of the server relayed to this computer (ESC-538), by the server's port: a forward of its own each.
    relays: Mutex<HashMap<u16, Arc<Tunnel>>>,
}

fn entry(id: &str) -> String {
    format!("server-token-{id}")
}

/// « DESKTOP-7QK2 · Windows »: this computer's name, as a server is told it.
pub fn this_device() -> String {
    let machine = crate::remoteapi::this_machine();
    let os = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    if machine.host.is_empty() {
        os.to_string()
    } else {
        format!("{} · {os}", machine.host)
    }
}

impl Servers {
    /// The servers of the data folder `root`, their tokens in `store`; `ssh` to run; `version`: the app's.
    pub fn load(
        root: &std::path::Path,
        store: Arc<dyn SecretStore>,
        ssh: Ssh,
        version: String,
        policy: Policy,
        ssh_config: Option<PathBuf>,
    ) -> Arc<Servers> {
        let file = root.join(FILE);
        let saved = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
            .unwrap_or_default();
        Arc::new(Servers {
            tokens_file: root.join(TOKENS_FILE),
            file,
            store,
            ssh,
            version,
            policy,
            ssh_config,
            saved: Mutex::new(saved),
            attempts: Mutex::new(HashMap::new()),
            live: Mutex::new(HashMap::new()),
            relays: Mutex::new(HashMap::new()),
        })
    }

    fn save(&self) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&*self.saved.lock())?;
        crate::paths::write_private(&self.file, &bytes).with_context(|| format!("writing {FILE}"))
    }

    fn change(&self, f: impl FnOnce(&mut Saved)) {
        f(&mut self.saved.lock());
        if let Err(e) = self.save() {
            log::warn!("servers: {FILE} not written: {e:#}");
        }
    }

    fn known(&self, id: &str) -> Option<Known> {
        self.saved
            .lock()
            .servers
            .iter()
            .find(|k| k.id == id)
            .cloned()
    }

    fn set_problem(&self, id: &str, p: Option<Problem>) {
        self.change(|s| {
            if let Some(k) = s.servers.iter_mut().find(|k| k.id == id) {
                k.problem = p;
            }
        });
    }

    // ---------- the tokens ----------

    fn file_tokens(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.tokens_file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write_file_tokens(&self, tokens: &BTreeMap<String, String>) -> Result<()> {
        if tokens.is_empty() {
            let _ = std::fs::remove_file(&self.tokens_file);
            return Ok(());
        }
        let bytes = serde_json::to_vec_pretty(tokens)?;
        crate::paths::write_private(&self.tokens_file, &bytes)
            .with_context(|| format!("writing {TOKENS_FILE}"))
    }

    /// The token of the server `id`: the keychain's, else the file's.
    pub fn token(&self, id: &str) -> Option<String> {
        if let Ok(Some(t)) = self.store.get(&entry(id)) {
            if !t.is_empty() {
                return Some(t);
            }
        }
        self.file_tokens().remove(id).filter(|t| !t.is_empty())
    }

    /// The token of the server `id` kept: in the keychain, else (none there) in the file.
    fn keep_token(&self, id: &str, token: &str) -> Result<()> {
        match keep_secret(&*self.store, &entry(id), token) {
            Ok(()) => Ok(()),
            Err(e) => {
                log::warn!("servers: a server's token kept in {TOKENS_FILE}, the system keychain refused it: {e:#}");
                let mut tokens = self.file_tokens();
                tokens.insert(id.to_string(), token.to_string());
                self.write_file_tokens(&tokens)
            }
        }
    }

    fn forget_token(&self, id: &str) {
        if let Err(e) = self.store.delete(&entry(id)) {
            log::warn!("servers: the system keychain did not forget a server's token: {e:#}");
        }
        let mut tokens = self.file_tokens();
        if tokens.remove(id).is_some() {
            if let Err(e) = self.write_file_tokens(&tokens) {
                log::warn!("servers: {TOKENS_FILE} not written: {e:#}");
            }
        }
    }

    // ---------- what the window reads ----------

    pub fn view(&self) -> View {
        let saved = self.saved.lock().clone();
        View {
            servers: saved
                .servers
                .iter()
                .map(|k| ServerView {
                    active: saved.active.as_deref() == Some(&k.id),
                    ssh: k.dest.shown(),
                    known: k.clone(),
                })
                .collect(),
            active: saved.active.clone(),
            tokens_in_file: !self.file_tokens().is_empty(),
            this_device: this_device(),
            locks: None,
            claimed: saved.claimed.clone(),
        }
    }

    // ---------- the claim (EX-2) ----------

    /// Where the secrets of the claim go: the keychain, else the file of the tokens (Linux).
    fn claim_store(&self) -> Arc<dyn SecretStore> {
        if self.store.present() {
            self.store.clone()
        } else {
            Arc::new(FileSecrets(self.tokens_file.clone()))
        }
    }

    /// The two lines that inscribe this computer in a server's configuration (`ESCOUADE_OWNER`, `ESCOUADE_CLAIM_KEY`).
    pub fn claim_lines(&self) -> Result<claim::ClaimLines> {
        claim::lines(&*self.claim_store())
    }

    /// This computer's owner key, as `ESCOUADE_OWNER` holds it: what « Ce serveur t'attend » compares.
    pub fn owner_line(&self) -> Result<String> {
        Ok(
            crate::remoteapi::claim::OwnerKey::of_seed(&claim::owner_seed(&*self.claim_store())?)
                .line(),
        )
    }

    /// « Prendre le serveur » (EX-2): the server at `ask.url` claimed by this computer, its token kept, the server known
    /// by its address from now on; the claim key forgotten once it proved the certificate. Its id.
    pub async fn claim(
        &self,
        settings: &crate::model::Settings,
        data: &std::path::Path,
        ask: ServerClaimAsk,
    ) -> Outcome<String> {
        let host = escouade_cert::refusal::host_of(&ask.url).unwrap_or_default();
        if let Err(e) = (self.policy)(&host) {
            return problem(Problem::Policy {
                message: e.to_string(),
            });
        }
        let store = self.claim_store();
        let way = match ask.code.as_deref().filter(|c| !c.trim().is_empty()) {
            Some(line) => claim::ClaimWay::Code {
                line: line.to_string(),
            },
            None => match claim::owner_seed(&*store) {
                Ok(seed) => claim::ClaimWay::Owner {
                    seed,
                    claim_key: claim::claim_key(&*store),
                    pasted: ask.pasted.clone().filter(|p| !p.trim().is_empty()),
                },
                Err(e) => {
                    return problem(Problem::Refused {
                        code: "keychain".into(),
                        message: e.to_string(),
                    })
                }
            },
        };
        let device = if ask.device.trim().is_empty() {
            this_device()
        } else {
            ask.device.trim().to_string()
        };
        let claimed = match claim::claim(settings, data, &ask.url, &device, way).await {
            Ok(c) => c,
            Err(e) => {
                return problem(Problem::Refused {
                    code: format!("claim-{}", e.reason),
                    message: e.message,
                })
            }
        };
        let id = new_id();
        if let Err(e) = self.keep_token(&id, &claimed.token) {
            return problem(Problem::Refused {
                code: "keychain".into(),
                message: e.to_string(),
            });
        }
        if claimed.used_claim_key {
            claim::forget_claim_key(&*store);
        }
        let name = ask.name.trim();
        let name = if name.is_empty() {
            host.clone()
        } else {
            name.chars().filter(|c| !c.is_control()).take(48).collect()
        };
        self.change(|s| {
            s.claimed.retain(|c| c.url != ask.url);
            s.claimed.push(ClaimedServer {
                id: id.clone(),
                name,
                url: ask.url.clone(),
                device: claimed.device.clone(),
                added_at: now_ms(),
                fingerprint: claimed.fingerprint.clone(),
            });
        });
        log::info!("servers: this computer claimed the server {host}");
        Outcome::Ok { value: id }
    }

    /// The hosts of `~/.ssh/config`.
    pub fn ssh_hosts(&self) -> Vec<sshconfig::SshHost> {
        self.ssh_config
            .as_deref()
            .map(sshconfig::hosts)
            .unwrap_or_default()
    }

    /// The server the window is on.
    pub fn active(&self) -> Option<String> {
        self.saved.lock().active.clone()
    }

    /// Where the window connects to the server it is on; none on this computer.
    pub fn link(&self) -> Option<Link> {
        self.link_of(&self.active()?)
    }

    /// Where to connect to the server `id` (a space's own window, a pile, « Partout »): through its tunnel, or the
    /// tunnel down for good and why. None when it is not known.
    pub fn link_of(&self, id: &str) -> Option<Link> {
        let known = self.known(id)?;
        let (port, tunnel) = match self.live.lock().get(id) {
            Some(l) => (*l.port.lock(), l.state.lock().clone()),
            None => (
                0,
                TunnelState::Failed {
                    problem: known
                        .problem
                        .clone()
                        .unwrap_or(Problem::Revoked { revoked: None }),
                },
            ),
        };
        let active = self.active().as_deref() == Some(id);
        Some(Link {
            url: format!("ws://127.0.0.1:{port}{}", crate::remoteapi::proto::PATH),
            token: self.token(id).unwrap_or_default(),
            version: self.version.clone(),
            server: ServerView {
                active,
                ssh: known.dest.shown(),
                known,
            },
            tunnel,
        })
    }

    /// The links of every server known, in their order (the spaces after this computer's).
    pub fn links(&self) -> Vec<Link> {
        let ids: Vec<String> = self
            .saved
            .lock()
            .servers
            .iter()
            .map(|k| k.id.clone())
            .collect();
        ids.iter().filter_map(|id| self.link_of(id)).collect()
    }

    /// How many servers this computer knows.
    pub fn count(&self) -> usize {
        self.saved.lock().servers.len()
    }

    /// How many tunnels are kept up (the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn tunnels(&self) -> usize {
        self.live.lock().len()
    }

    // ---------- the dialog ----------

    /// The address of `dest` as the policy reads it: the config's `HostName`, else its host.
    fn host_of(&self, dest: &Dest) -> String {
        if dest.port.is_none() && !dest.target.contains('@') {
            if let Some(h) = self
                .ssh_hosts()
                .into_iter()
                .find(|h| h.alias.eq_ignore_ascii_case(&dest.target))
            {
                return h.host_name;
            }
        }
        dest.host().to_string()
    }

    /// Step « Connexion »: the policy, the tunnel to `typed`, the handshake without a token. `existing`: pairing again
    /// a server known.
    pub async fn attempt(
        &self,
        typed: &str,
        remote_port: Option<u16>,
        existing: Option<String>,
    ) -> Outcome<Reached> {
        let dest = match Dest::parse(typed) {
            Ok(d) => d,
            Err(message) => {
                return problem(Problem::Refused {
                    code: "host".into(),
                    message,
                })
            }
        };
        let host = self.host_of(&dest);
        if let Err(e) = (self.policy)(&host) {
            return problem(Problem::Policy {
                message: e.to_string(),
            });
        }
        // Where its API listens, read from it (ESC-706): a port typed is the user's choice and is taken as it is; a
        // server reached the first time and not said on a socket is tried on its port (its pairing asks a code).
        let socket = if remote_port.is_none() {
            match self.read_listening(&dest).await {
                Ok(Listening::Socket(s)) => Some(s),
                Ok(Listening::Port | Listening::Unknown) => None,
                Err(f) => return problem(Problem::of_failure(f)),
            }
        } else {
            None
        };
        let remote_port = remote_port.unwrap_or(tunnel::SERVER_PORT);
        let remote = match &socket {
            Some(path) => Remote::Socket(path.clone()),
            None => Remote::Port(remote_port),
        };
        let tunnel = match Tunnel::start(&self.ssh, &dest, &remote, None) {
            Ok(t) => Arc::new(t),
            Err(f) => return problem(Problem::of_failure(f)),
        };
        let stream = match tunnel.listening(tunnel::READY_WAIT).await {
            Ok(s) => s,
            Err(f) => return problem(Problem::of_failure(f)),
        };
        let (version, update, before) =
            match client::hello(stream, tunnel.port, &self.version, "").await {
                // No token yet: refused as such, by an Escouade that says its version and its protocols.
                Err(client::Refusal::Refused {
                    code,
                    server_version,
                    protocols,
                    ..
                }) if code == "token" => {
                    let version = server_version.unwrap_or_default();
                    let update = paired_with(&version, protocols, &self.version);
                    (version, update, before_protocols(protocols))
                }
                Err(r) => {
                    // What `ssh` wrote of it comes in a moment after the socket closed.
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    return problem(Problem::of_refusal(r, Some(&tunnel), &self.version));
                }
                Ok(w) => (w.version, None, false),
            };
        if let Some(update) = update {
            return problem(Problem::Version {
                server: version.clone(),
                client: self.version.clone(),
                update: update.into(),
                // Read before the pairing, from a refusal of the token: how is not said yet.
                server_update: None,
                before_protocols: before,
            });
        }
        let name = existing
            .as_deref()
            .and_then(|id| self.known(id))
            .map(|k| k.name)
            .unwrap_or_else(|| {
                dest.target
                    .rsplit('@')
                    .next()
                    .unwrap_or(&dest.target)
                    .to_string()
            });
        let id = new_id();
        self.attempts.lock().insert(
            id.clone(),
            Attempt {
                tunnel,
                dest,
                host: host.clone(),
                remote_port,
                socket,
                existing,
            },
        );
        Outcome::Ok {
            value: Reached {
                attempt: id,
                version,
                name,
                device: this_device(),
                host,
            },
        }
    }

    /// Where the API of the server `dest` listens, as it says it by SSH (`escouade-server status --json`, ESC-706). A
    /// failure of SSH itself (a host key, an account refused, a host unreachable) is said as the tunnel would say it.
    async fn read_listening(&self, dest: &Dest) -> Result<Listening, Failure> {
        match tunnel::run(&self.ssh, dest, STATUS_COMMAND, STATUS_WAIT).await {
            Ok(out) => Ok(listening_in_status(&out)),
            Err(f) if matches!(f.why, Why::NoEscouade | Why::Ended) => Ok(Listening::Unknown),
            Err(mut f) => {
                f.command = format!("ssh {} escouade-server status --json", dest.shown());
                Err(f)
            }
        }
    }

    /// Where the API of the server `id` listens, read again (ESC-706): true when it changed, kept. A server known on its
    /// socket goes to its port only when it says it runs there: while it does not run (a restart, an update), its port
    /// may be another account's of its machine, which would get this computer's token (BC-9).
    async fn read_remote_again(&self, id: &str) -> bool {
        let Some(known) = self.known(id) else {
            return false;
        };
        let socket = match self.read_listening(&known.dest).await {
            Ok(Listening::Socket(s)) => Some(s),
            Ok(Listening::Port) => None,
            Ok(Listening::Unknown) | Err(_) => return false,
        };
        if socket == known.socket {
            return false;
        }
        log::info!(
            "servers: {} listens {} now",
            known.dest.shown(),
            if socket.is_some() {
                "on a socket"
            } else {
                "on its port"
            }
        );
        self.change(|s| {
            if let Some(k) = s.servers.iter_mut().find(|k| k.id == id) {
                k.socket = socket.clone();
            }
        });
        true
    }

    fn attempt_of(&self, id: &str) -> Option<(Arc<Tunnel>, Dest)> {
        self.attempts
            .lock()
            .get(id)
            .map(|a| (a.tunnel.clone(), a.dest.clone()))
    }

    /// « Le lancer d'ici par SSH »: `escouade-server pair` run on the host of the attempt; the code it printed.
    pub async fn code_over_ssh(&self, attempt: &str) -> Outcome<String> {
        let Some((_, dest)) = self.attempt_of(attempt) else {
            return problem(gone());
        };
        match tunnel::run(&self.ssh, &dest, PAIR_COMMAND, PAIR_OVER_SSH_WAIT).await {
            Ok(out) => match find_code(&out) {
                Some(code) => Outcome::Ok { value: code },
                None => problem(Problem::NoEscouade {
                    output: out.lines().take(10).collect::<Vec<_>>().join("\n"),
                    command: format!("ssh {} escouade-server pair", dest.shown()),
                }),
            },
            Err(f) => problem(Problem::of_failure(f)),
        }
    }

    /// Step « Appairage »: `code` given to the server, this computer named `device` there; the token kept, the server
    /// known as `name`, then the handshake with the token. The id of the server.
    pub async fn pair(
        &self,
        attempt: &str,
        code: &str,
        name: &str,
        device: &str,
    ) -> Outcome<String> {
        let Some((tunnel, _)) = self.attempt_of(attempt) else {
            return problem(gone());
        };
        let connect = |t: Arc<Tunnel>| async move { t.listening(Duration::from_secs(10)).await };
        let stream = match connect(tunnel.clone()).await {
            Ok(s) => s,
            Err(f) => return problem(Problem::of_failure(f)),
        };
        let token = match client::pair(stream, tunnel.port, code, device.trim()).await {
            Ok(t) => t,
            Err(r) => return problem(Problem::of_refusal(r, Some(&tunnel), &self.version)),
        };
        let Some(a) = self.attempts.lock().remove(attempt) else {
            return problem(gone());
        };
        let id = a.existing.clone().unwrap_or_else(new_id);
        if let Err(e) = self.keep_token(&id, &token) {
            return problem(Problem::Refused {
                code: "keychain".into(),
                message: e.to_string(),
            });
        }
        // Its version and its machine, with the token.
        let welcome = match a.tunnel.listening(Duration::from_secs(10)).await {
            Ok(stream) => client::hello(stream, a.tunnel.port, &self.version, &token)
                .await
                .ok(),
            Err(_) => None,
        };
        let name = name.trim();
        let name = if name.is_empty() {
            a.dest.host().to_string()
        } else {
            name.chars().filter(|c| !c.is_control()).take(48).collect()
        };
        self.change(|s| {
            let known = Known {
                id: id.clone(),
                name: name.clone(),
                dest: a.dest.clone(),
                host: a.host.clone(),
                remote_port: a.remote_port,
                socket: a.socket.clone(),
                device: device.trim().to_string(),
                added_at: now_ms(),
                version: welcome.as_ref().map(|w| w.version.clone()),
                machine: welcome.as_ref().and_then(|w| w.machine.clone()),
                last_seen: None,
                problem: None,
            };
            match s.servers.iter_mut().find(|k| k.id == id) {
                Some(k) => {
                    k.problem = None;
                    k.remote_port = known.remote_port;
                    k.socket = known.socket.clone();
                    k.device = known.device.clone();
                    k.version = known.version.clone();
                    k.machine = known.machine.clone();
                }
                None => s.servers.push(known),
            }
        });
        log::info!(
            "servers: this computer paired with a server ({})",
            a.dest.shown()
        );
        a.tunnel.stop();
        Outcome::Ok { value: id }
    }

    /// The dialog closed: its tunnel stopped.
    pub fn cancel(&self, attempt: &str) {
        if let Some(a) = self.attempts.lock().remove(attempt) {
            a.tunnel.stop();
        }
    }

    // ---------- the window on a server ----------

    /// The window to go on the server `id`: its tunnel up and its handshake passed with this computer's token, then it
    /// is the active one (the window loads again on it).
    pub async fn open(self: &Arc<Self>, id: &str) -> Outcome<()> {
        let Some(known) = self.known(id) else {
            return problem(gone());
        };
        if let Err(e) = (self.policy)(&known.host) {
            let p = Problem::Policy {
                message: e.to_string(),
            };
            self.set_problem(id, Some(p.clone()));
            return problem(p);
        }
        let Some(token) = self.token(id) else {
            let p = Problem::Revoked { revoked: None };
            self.set_problem(id, Some(p.clone()));
            return problem(p);
        };
        // Its tunnel kept up already (another space was open): its handshake through it.
        if let Some(port) = self.up_port(id).await {
            let checked = match tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                Ok(stream) => client::hello(stream, port, &self.version, &token).await,
                Err(_) => Err(client::Refusal::NoEscouade {
                    detail: String::new(),
                }),
            };
            match checked {
                Ok(welcome) => {
                    self.opened(id, &welcome);
                    return Outcome::Ok { value: () };
                }
                Err(client::Refusal::NoEscouade { .. }) => {}
                Err(r) => {
                    let p = Problem::of_refusal(r, None, &self.version);
                    self.set_problem(id, Some(p.clone()));
                    return problem(p);
                }
            }
        }
        // A tunnel of its own, then kept up.
        self.stop_tunnel(id);
        let mut known = known;
        // Nothing at its socket or its port: where it listens may have changed on the server (install.sh again,
        // ESC-706), read again once.
        let mut read_again = true;
        let (welcome, tunnel) = loop {
            let p = match Tunnel::start(&self.ssh, &known.dest, known.remote(), None) {
                Err(f) => Problem::of_failure(f),
                Ok(t) => {
                    let tunnel = Arc::new(t);
                    match tunnel.listening(tunnel::READY_WAIT).await {
                        Err(f) => {
                            tunnel.stop();
                            Problem::of_failure(f)
                        }
                        Ok(stream) => {
                            match client::hello(stream, tunnel.port, &self.version, &token).await {
                                Ok(w) => break (w, tunnel),
                                Err(r) => {
                                    tokio::time::sleep(Duration::from_millis(300)).await;
                                    let p = Problem::of_refusal(r, Some(&tunnel), &self.version);
                                    tunnel.stop();
                                    p
                                }
                            }
                        }
                    }
                }
            };
            if read_again
                && matches!(p, Problem::NoEscouade { .. })
                && self.read_remote_again(id).await
            {
                read_again = false;
                if let Some(k) = self.known(id) {
                    known = k;
                    continue;
                }
            }
            self.set_problem(id, Some(p.clone()));
            return problem(p);
        };
        self.opened(id, &welcome);
        self.keep_up(id, tunnel);
        Outcome::Ok { value: () }
    }

    /// The server `id` reached with this computer's token: the window's from now on (the ports relayed for the server
    /// it was on stop, ESC-538).
    fn opened(&self, id: &str, welcome: &client::Welcome) {
        if self.active().as_deref() != Some(id) {
            self.stop_relays();
        }
        self.change(|s| {
            if let Some(k) = s.servers.iter_mut().find(|k| k.id == id) {
                k.problem = None;
                k.version = Some(welcome.version.clone());
                k.machine = welcome.machine.clone();
                k.last_seen = Some(now_ms());
            }
            s.active = Some(id.to_string());
        });
    }

    /// The port of the tunnel of `id` once it is up (waited for while it starts); none when it is not kept up, or
    /// failed.
    async fn up_port(&self, id: &str) -> Option<u16> {
        let deadline = tokio::time::Instant::now() + tunnel::READY_WAIT;
        loop {
            let (state, port) = {
                let live = self.live.lock();
                let found = live
                    .get(id)
                    .map(|l| (l.state.lock().clone(), *l.port.lock()));
                drop(live);
                found?
            };
            match state {
                TunnelState::Up => return Some(port),
                TunnelState::Failed { .. } => return None,
                TunnelState::Starting { .. } if tokio::time::Instant::now() >= deadline => {
                    return None
                }
                TunnelState::Starting { .. } => {
                    tokio::time::sleep(Duration::from_millis(100)).await
                }
            }
        }
    }

    /// At the app's start: every server known gets its tunnel, kept up (the window connects to the one it was on as it
    /// comes; the switcher and « Partout » to the others). One the policy now refuses is not reached; when the window was
    /// on it, it is back on this computer.
    pub fn resume(self: &Arc<Self>) {
        if let Some(id) = self.active() {
            match self.known(&id) {
                None => self.change(|s| s.active = None),
                Some(known) => {
                    if (self.policy)(&known.host).is_err() {
                        log::warn!("servers: the server the window was on is refused by the policy: back on this computer");
                        self.change(|s| s.active = None);
                    }
                }
            }
        }
        let ids: Vec<String> = self
            .saved
            .lock()
            .servers
            .iter()
            .map(|k| k.id.clone())
            .collect();
        for id in ids {
            self.ensure(&id);
        }
    }

    /// The tunnel of the server `id` kept up, unless it is already, or the policy refuses it, or this computer has no
    /// token for it (each said as its problem).
    pub fn ensure(self: &Arc<Self>, id: &str) {
        if self.live.lock().contains_key(id) {
            return;
        }
        let Some(known) = self.known(id) else {
            return;
        };
        if let Err(e) = (self.policy)(&known.host) {
            self.set_problem(
                id,
                Some(Problem::Policy {
                    message: e.to_string(),
                }),
            );
            return;
        }
        if self.token(id).is_none() {
            self.set_problem(id, Some(Problem::Revoked { revoked: None }));
            return;
        }
        let port = tunnel::free_port().unwrap_or(0);
        self.supervise(id.to_string(), None, port);
    }

    /// The tunnel `tunnel` (up) of the server `id` kept up from now on.
    fn keep_up(self: &Arc<Self>, id: &str, tunnel: Arc<Tunnel>) {
        let port = tunnel.port;
        self.supervise(id.to_string(), Some(tunnel), port);
    }

    fn supervise(self: &Arc<Self>, id: String, first: Option<Arc<Tunnel>>, port: u16) {
        let state = Arc::new(Mutex::new(if first.is_some() {
            TunnelState::Up
        } else {
            TunnelState::Starting {
                tries: 0,
                since: None,
            }
        }));
        let port = Arc::new(Mutex::new(port));
        let wake = Arc::new(tokio::sync::Notify::new());
        let stop = Arc::new(tokio::sync::Notify::new());
        let held = Arc::new(Mutex::new(Current::default()));
        let before = self.live.lock().insert(
            id.clone(),
            Live {
                id: id.clone(),
                port: port.clone(),
                state: state.clone(),
                wake: wake.clone(),
                stop: stop.clone(),
                current: held.clone(),
            },
        );
        if let Some(before) = before {
            before.close();
        }
        let me = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            let mut current = first;
            let mut tries: u32 = 0;
            let mut since: Option<i64> = None;
            loop {
                let Some(this) = me.upgrade() else { return };
                let tunnel = match current.take() {
                    Some(t) => t,
                    None => {
                        let dest = match this.known(&id) {
                            Some(k) => {
                                let remote = k.remote();
                                (k.dest, remote)
                            }
                            None => return,
                        };
                        let wanted = *port.lock();
                        match Tunnel::start(
                            &this.ssh,
                            &dest.0,
                            dest.1,
                            Some(wanted).filter(|p| *p != 0),
                        ) {
                            Ok(t) => {
                                *port.lock() = t.port;
                                Arc::new(t)
                            }
                            Err(f) => {
                                let p = Problem::of_failure(f);
                                *state.lock() = TunnelState::Failed { problem: p.clone() };
                                this.set_problem(&id, Some(p));
                                return;
                            }
                        }
                    }
                };
                drop(this);
                {
                    let mut held = held.lock();
                    if held.closed {
                        drop(held);
                        tunnel.stop();
                        return;
                    }
                    held.tunnel = Some(tunnel.clone());
                }
                // Up as it says; then until it ends, or is stopped.
                let up = tokio::select! {
                    r = tunnel.ready(tunnel::READY_WAIT) => r,
                    _ = stop.notified() => { tunnel.stop(); return; }
                };
                let failure = match up {
                    Ok(()) => {
                        if tries > 0 {
                            log::info!("servers: the tunnel of {id} is up again");
                        }
                        tries = 0;
                        since = None;
                        *state.lock() = TunnelState::Up;
                        tokio::select! {
                            _ = tunnel.ended() => {}
                            _ = stop.notified() => { tunnel.stop(); return; }
                        }
                        tunnel.failure()
                    }
                    Err(f) => f,
                };
                tunnel.stop();
                if !failure.why.passing() {
                    log::warn!(
                        "servers: the tunnel of {id} ended for good ({:?})",
                        failure.why
                    );
                    let p = Problem::of_failure(failure);
                    *state.lock() = TunnelState::Failed { problem: p.clone() };
                    if let Some(this) = me.upgrade() {
                        this.set_problem(&id, Some(p));
                    }
                    return;
                }
                if failure.why == Why::PortBusy {
                    // Its port taken meanwhile: another one.
                    *port.lock() = tunnel::free_port().unwrap_or(0);
                }
                since.get_or_insert_with(now_ms);
                let delay = RETRY_DELAYS[(tries as usize).min(RETRY_DELAYS.len() - 1)];
                tries += 1;
                log::info!(
                    "servers: the tunnel of {id} ended ({:?}): started again in {delay} ms (try {tries})",
                    failure.why
                );
                *state.lock() = TunnelState::Starting { tries, since };
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(delay)) => {}
                    _ = wake.notified() => {}
                    _ = stop.notified() => return,
                }
            }
        });
    }

    /// « Réessayer »: the tunnel of the server the window is on started again now rather than at its next try; one that
    /// failed for good, tried again.
    pub fn retry(self: &Arc<Self>) {
        if let Some(id) = self.active() {
            self.retry_of(&id);
        }
    }

    /// « Réessayer » on the space `id` (its pile, « Partout », its own window): its tunnel alone, the others untouched.
    pub fn retry_of(self: &Arc<Self>, id: &str) {
        let failed = {
            let live = self.live.lock();
            match live.get(id) {
                Some(l) => {
                    l.wake.notify_one();
                    matches!(*l.state.lock(), TunnelState::Failed { .. })
                        .then(|| (l.id.clone(), *l.port.lock()))
                }
                None => None,
            }
        };
        match failed {
            Some((id, port)) => self.supervise(id, None, port),
            None => self.ensure(id),
        }
    }

    /// The tunnel of the server `id` stopped, with what its `ssh` started, before this returns (ESC-541).
    fn stop_tunnel(&self, id: &str) {
        let live = self.live.lock().remove(id);
        if let Some(live) = live {
            live.close();
        }
    }

    /// Back on this computer. The tunnels stay up: the servers are still spaces (the switcher, « Partout »); the ports
    /// relayed for the server the window was on stop (ESC-538).
    pub fn leave(&self) {
        self.stop_relays();
        self.change(|s| s.active = None);
    }

    /// « Mettre à jour le serveur » (ESC-702) on the server `id`, which refused this computer's version: asked by this
    /// computer's token, through the tunnel already up or one of its own, briefly. The version it aims at, or what the
    /// server said (as text, never run).
    pub async fn update_server(
        self: &Arc<Self>,
        id: &str,
        version: &str,
    ) -> Result<String, String> {
        let Some(known) = self.known(id) else {
            return Err(tr!("serveur inconnu", "unknown server"));
        };
        let Some(token) = self.token(id) else {
            return Err(tr!(
                "ce poste n’a pas de jeton pour ce serveur",
                "this computer has no token for this server"
            ));
        };
        let up = self
            .live
            .lock()
            .get(id)
            .filter(|l| *l.state.lock() == TunnelState::Up)
            .map(|l| *l.port.lock());
        let own = if up.is_none() {
            Some(
                Tunnel::start(&self.ssh, &known.dest, known.remote(), None)
                    .map_err(|e| e.output.trim().to_string())?,
            )
        } else {
            None
        };
        let stream = match (&own, up) {
            (Some(t), _) => t
                .listening(Duration::from_secs(20))
                .await
                .map_err(|e| e.output.trim().to_string()),
            (None, Some(port)) => tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .map_err(|e| e.to_string()),
            (None, None) => Err(tr!("aucun tunnel", "no tunnel")),
        };
        let port = own.as_ref().map(|t| t.port).or(up).unwrap_or(0);
        let answer = match stream {
            Ok(stream) => client::update_server(stream, port, &token, version)
                .await
                .map_err(|r| match r {
                    client::Refusal::Refused { error, .. } => error,
                    client::Refusal::NoEscouade { detail } => detail,
                }),
            Err(e) => Err(e),
        };
        if let Some(t) = own {
            t.stop();
        }
        match &answer {
            Ok(to) => log::info!(
                "servers: the update of {} to {to} asked",
                known.dest.shown()
            ),
            Err(e) => log::warn!(
                "servers: the update of {} to {version} refused: {e}",
                known.dest.shown()
            ),
        }
        answer
    }

    /// The server `id` forgotten here (S15): asked to revoke this computer when it answers, then its token and its line
    /// forgotten. Whether the server revoked it.
    pub async fn forget(self: &Arc<Self>, id: &str) -> bool {
        let Some(known) = self.known(id) else {
            return false;
        };
        let mut revoked = false;
        if let Some(token) = self.token(id) {
            // Through the tunnel already up, else one of its own, briefly.
            let up = self
                .live
                .lock()
                .get(id)
                .filter(|l| *l.state.lock() == TunnelState::Up)
                .map(|l| *l.port.lock());
            let own = if up.is_none() {
                Tunnel::start(&self.ssh, &known.dest, known.remote(), None).ok()
            } else {
                None
            };
            let stream = match (&own, up) {
                (Some(t), _) => t.listening(Duration::from_secs(20)).await.ok(),
                (None, Some(port)) => tokio::net::TcpStream::connect(("127.0.0.1", port))
                    .await
                    .ok(),
                (None, None) => None,
            };
            let port = own.as_ref().map(|t| t.port).or(up).unwrap_or(0);
            if let Some(stream) = stream {
                revoked = client::unpair(stream, port, &token).await.is_ok();
            }
            if let Some(t) = own {
                t.stop();
            }
        }
        if self.active().as_deref() == Some(id) {
            self.leave();
        }
        self.stop_tunnel(id);
        self.forget_token(id);
        self.change(|s| s.servers.retain(|k| k.id != id));
        log::info!(
            "servers: a server forgotten on this computer ({}){}",
            known.dest.shown(),
            if revoked {
                ", this computer revoked there"
            } else {
                ""
            }
        );
        revoked
    }

    /// What the window saw stop its tries on the server `id` (a token revoked, another version, the policy): kept for
    /// Réglages › Serveurs, until it passes.
    pub fn note(&self, id: &str, problem: Problem) {
        self.set_problem(id, Some(problem));
    }

    /// A server's name changed.
    pub fn rename(&self, id: &str, name: &str) {
        let name: String = name
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect();
        if name.is_empty() {
            return;
        }
        self.change(|s| {
            if let Some(k) = s.servers.iter_mut().find(|k| k.id == id) {
                k.name = name;
            }
        });
    }

    // ---------- the ports relayed ----------

    /// The port `remote` of the server the window is on (its 127.0.0.1) relayed to a port of this computer's 127.0.0.1
    /// (ESC-538): a test server of an agent (« Lancement »), or the return of a sign-in that waits on `localhost` (S13).
    /// A forward of its own (`ssh -N -L`, the same safe options as the tunnel), kept while the window is on that
    /// server. `same`: only on the same port (the sign-in's return names it), else the same one when it is free, else
    /// another. The relay already there is given again while it runs.
    pub async fn relay(&self, remote: u16, same: bool) -> std::result::Result<Relayed, Problem> {
        let refused = |message: String| Problem::Refused {
            code: "relay".into(),
            message,
        };
        if remote == 0 {
            return Err(refused("port 0".into()));
        }
        let Some(id) = self.active() else {
            return Err(refused(tr!(
                "La fenêtre n’est pas sur un serveur.",
                "The window is not on a server."
            )));
        };
        let Some(known) = self.known(&id) else {
            return Err(gone());
        };
        if let Some(t) = self.relays.lock().get(&remote).filter(|t| t.alive()) {
            if !same || t.port == remote {
                return Ok(Relayed {
                    local: t.port,
                    remote,
                });
            }
        }
        let free = |p: u16| std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).is_ok();
        let local = if free(remote) {
            Some(remote)
        } else if same {
            return Err(Problem::Refused {
                code: "relay-busy".into(),
                message: tr!(
                    "Le port {remote} est déjà pris sur ce poste : le retour par localhost ne peut pas être relayé.",
                    "Port {remote} is already taken on this computer: the return through localhost can’t be relayed."
                ),
            });
        } else {
            None
        };
        let tunnel =
            Tunnel::start(&self.ssh, &known.dest, remote, local).map_err(Problem::of_failure)?;
        tunnel
            .ready(tunnel::READY_WAIT)
            .await
            .map_err(Problem::of_failure)?;
        let tunnel = Arc::new(tunnel);
        let relayed = Relayed {
            local: tunnel.port,
            remote,
        };
        // Still on that server: kept; else let go.
        if self.active().as_deref() == Some(id.as_str()) {
            if let Some(old) = self.relays.lock().insert(remote, tunnel) {
                old.stop();
            }
            log::info!(
                "servers: the server's port {remote} relayed to this computer's {}",
                relayed.local
            );
        } else {
            tunnel.stop();
        }
        Ok(relayed)
    }

    /// The ports relayed now: the server's and this computer's.
    pub fn relays(&self) -> Vec<Relayed> {
        let mut out: Vec<Relayed> = self
            .relays
            .lock()
            .iter()
            .filter(|(_, t)| t.alive())
            .map(|(r, t)| Relayed {
                local: t.port,
                remote: *r,
            })
            .collect();
        out.sort_by_key(|r| r.remote);
        out
    }

    /// Every relay stopped (the window leaves the server, or the app ends).
    pub fn stop_relays(&self) {
        for (_, t) in self.relays.lock().drain() {
            t.stop();
        }
    }

    /// The tunnels stopped, with what their `ssh` started, before this returns: the app ends.
    pub fn shutdown(&self) {
        self.stop_relays();
        let lives: Vec<Live> = self.live.lock().drain().map(|(_, l)| l).collect();
        for live in lives {
            live.close();
        }
        let attempts: Vec<Attempt> = self.attempts.lock().drain().map(|(_, a)| a).collect();
        for a in attempts {
            a.tunnel.stop();
        }
    }
}

/// Servers gone without a `shutdown` (a test's, a core dropped): their tunnels end with them all the same (ESC-541).
impl Drop for Servers {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn gone() -> Problem {
    Problem::Refused {
        code: "gone".into(),
        message: tr!(
            "Cette connexion n’est plus ouverte : recommence.",
            "This connection is no longer open: start again."
        ),
    }
}

/// Where a server's API listens, as `escouade-server status --json` says it (ESC-706).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listening {
    /// It runs on this Unix socket, whose path `ssh -L` can reach ([`tunnel::socket_path_ok`]).
    Socket(String),
    /// It runs on its port.
    Port,
    /// Nothing sure: it does not run (a restart, an update), it is older than `status`, it said a socket `ssh -L`
    /// cannot reach, or something else.
    Unknown,
}

/// Where the API listens in what `escouade-server status --json` printed. What the server says is data: read, never
/// run.
pub fn listening_in_status(out: &str) -> Listening {
    let Some(said) = out
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str::<crate::server::status::Said>(l.trim()).ok())
    else {
        return Listening::Unknown;
    };
    match said.socket {
        _ if !said.running => Listening::Unknown,
        None => Listening::Port,
        Some(socket) if tunnel::socket_path_ok(&socket) => Listening::Socket(socket),
        Some(_) => {
            log::warn!("servers: the server said a socket ssh -L cannot reach");
            Listening::Unknown
        }
    }
}

/// The pairing code in what `escouade-server pair` printed (`ABCD-EFGH`).
pub fn find_code(out: &str) -> Option<String> {
    const ALPHABET: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    out.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .find(|w| {
            w.len() == 9
                && w.as_bytes()[4] == b'-'
                && w.chars()
                    .enumerate()
                    .all(|(i, c)| i == 4 || ALPHABET.contains(c))
        })
        .map(str::to_string)
}

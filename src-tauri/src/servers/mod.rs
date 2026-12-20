//! The execution servers this computer knows (ESC-537, `docs/SERVER-UX.md` § 2 and 3, `docs/TEAM-MULTI.md` § 4 and
//! § 12): each reached by its https address (EX-3, ESC-875), the window on one, and the states of a connection.
//!
//! - **The servers known** (`servers.json` in the app's data, this computer's): a name (« Travail »), the server's https
//!   address, the name of this computer there, the last state seen. No token: a token, when there is one, is kept **in
//!   the keychain of this computer, one per server** (`server-token-<id>`), or, where there is none (Linux), in
//!   `servers-tokens.json`, readable by its owner alone; never in the settings, never in the log.
//! - **Added by its address** (« Ajouter un serveur », [`recognize`]): taken ([`Servers::claim`]) or paired
//!   ([`Servers::pair_https`]); the policy of this computer (`servers.allowed`) first.
//! - **The window on a server** ([`Servers::open`]): a door of this computer's core ([`https`]) reaches the server in
//!   wss, its certificate validated or pinned (EX-0), and proves this computer by its key (a signed challenge, no
//!   token). Its own certificate renewed from the space ([`Servers::rotate_certificate`]).
//! - **Several servers at once** (ESC-539, the spaces; ESC-732, chosen in the title bar): every server known keeps its
//!   own door up ([`Servers::resume`] at the start, [`Servers::ensure`] after a pairing): the switcher of the title bar
//!   and « Partout » read each space through it, and a space opens in its own window ([`Servers::link_of`]). One that
//!   goes down never touches another's.
//! - **Forgetting a server** ([`Servers::forget`]): the server asked to revoke this computer when it answers (S15), its
//!   token and its line forgotten here; the agents of the server go on.
//! - **A server known from before EX-6** (ESC-876), reached then by a tunnel this computer no longer opens: read, kept,
//!   never reached; it says to add it again by its https address ([`Problem::AddAgain`]), and is forgotten only by the
//!   user's gesture.
//!
//! A server is another machine: nothing it says is run here, its texts are data; nothing listens but on this
//! computer's 127.0.0.1.

pub mod claim;
pub mod client;
pub mod coolify;
pub mod https;
pub mod install;
pub mod received;
pub mod recognize;
#[cfg(feature = "desktop")]
pub mod window;

use crate::integrations::secrets::{keep_secret, SecretStore};
use crate::model::{new_id, now_ms};
use crate::remoteapi::proto::{Machine, Revoked};
use crate::servertrust;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The file of the servers known, in the app's data.
pub const FILE: &str = "servers.json";
/// Where the tokens go when the system has no keychain (Linux): readable by the owner alone.
pub const TOKENS_FILE: &str = "servers-tokens.json";

/// How long a door has to listen, from its start.
const READY_WAIT: Duration = Duration::from_secs(40);

/// A server this computer knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub id: String,
    /// The space's name, the user's (« Travail »).
    pub name: String,
    /// How a server known from before EX-6 (ESC-876) was reached (`{ "target": "acme-escouade" }`): read and kept as it
    /// is, never used to reach it. None for a server reached by its https address.
    #[serde(
        default,
        rename = "dest",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    pub before: Option<serde_json::Value>,
    /// Its https address (EX-3): the window reaches it through this computer's door. None: a server known from before
    /// EX-6, to add again ([`Problem::AddAgain`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub https: Option<Https>,
    /// Its host: what the title bar and the policy read.
    #[serde(default)]
    pub host: String,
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
    /// What failed the last time, until it passes. One of a kind this version no longer has (a state of the tunnel of
    /// before EX-6) is read as none: the line stays.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    pub problem: Option<Problem>,
}

/// A field read when it can be, else none: a value of a kind this version no longer has never makes the whole file
/// unreadable (the servers known would be lost at the next write).
fn lenient<'de, D, T>(d: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// How a server reached by its https address is (EX-3, `docs/TEAM-MULTI.md` § 4.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Https {
    /// `https://host[:port]` (`http://` on the loopback alone).
    pub url: String,
    /// The fingerprint of its own certificate, pinned (hexadecimal); none for a public certificate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// This computer's device there, one of its key: it proves itself by a signed challenge. None: a device of a token
    /// (claimed with EX-2, its token in the keychain as a paired server's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    #[serde(default)]
    servers: Vec<Known>,
    /// The server the window is on; none: this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<String>,
    /// The servers claimed by their https address with EX-2, read once: they join `servers` (EX-3).
    #[serde(default, skip_serializing)]
    claimed: Vec<ClaimedServer>,
    /// « Installer un serveur » (EX-4): Coolify's address, the project, the resource not taken yet. No secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    install: Option<install::Kept>,
}

/// An execution server this computer claimed by its address with EX-2 (`docs/TEAM-MULTI.md` § 5): its token kept as a
/// paired server's (`server-token-<id>`), its certificate pinned when it is its own. Read to join the servers known.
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
    /// The setup key the user typed (ESC-977, `ESCOUADE_SETUP_KEY`, a UUID v4): proved, never sent nor kept.
    #[serde(default)]
    pub setup: Option<String>,
}

impl ServerClaimAsk {
    /// The setup key typed, read: None when none was typed; refused, before anything leaves, when it is no UUID v4.
    pub fn setup_key(&self) -> Result<Option<escouade_cert::setup::SetupKey>, String> {
        match self.setup.as_deref().filter(|s| !s.trim().is_empty()) {
            None => Ok(None),
            Some(text) => escouade_cert::setup::SetupKey::parse(text)
                .map(Some)
                .ok_or_else(|| {
                    tr!(
                        "Ce n’est pas une clé d’installation. Elle a la forme d’un UUID v4 : xxxxxxxx-xxxx-4xxx-xxxx-xxxxxxxxxxxx (8-4-4-4-12 caractères hexadécimaux).",
                        "This is not a setup key. It has the form of a UUID v4: xxxxxxxx-xxxx-4xxx-xxxx-xxxxxxxxxxxx (8-4-4-4-12 hexadecimal characters)."
                    )
                }),
        }
    }
}

/// What « Appairer ce poste » asks of a server reached by its address (EX-3), already taken: the pairing code its owner
/// made (« Appareils › Appairer un poste »), the space's name, this computer's name there, and the fingerprint of its
/// own certificate when this computer does not know it yet (shown with the code).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPairAsk {
    pub url: String,
    pub code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub pasted: Option<String>,
}

/// The secrets of the claim where the system has no keychain (Linux): in the file of the tokens, readable by its owner
/// alone.
struct FileSecrets(PathBuf);

impl FileSecrets {
    fn read(&self) -> BTreeMap<String, String> {
        crate::paths::read_kept(&self.0)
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
    /// A server known from before EX-6 (ESC-876), reached then by a tunnel this computer no longer opens: to add again
    /// by its https address (« Ajouter un serveur »). Never reached, never forgotten without the user's gesture.
    AddAgain,
    /// Nothing answers as Escouade at its address: what was read instead.
    #[serde(rename_all = "camelCase")]
    NoEscouade {
        #[serde(default)]
        output: String,
    },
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
    /// Its address as the screens show it: its https one; for a server known from before EX-6, the name it was reached
    /// by (`acme-escouade`), else its host.
    pub fn shown(&self) -> String {
        match &self.https {
            Some(h) => h.url.clone(),
            None => self
                .before
                .as_ref()
                .and_then(|b| b.get("target"))
                .and_then(|t| t.as_str())
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| self.host.clone()),
        }
    }
}

impl Problem {
    pub(crate) fn of_refusal(r: client::Refusal, client_version: &str) -> Problem {
        match r {
            client::Refusal::NoEscouade { detail } => Problem::NoEscouade { output: detail },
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
#[cfg(test)]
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
    /// Its address as the screens show it: its https one, or the name a server known from before EX-6 was reached by.
    pub address: String,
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
    /// The languages of this computer's settings (ESC-893): the window's while the space it is on gives no state (a
    /// server to add again, out of reach), whose own language wins once its state comes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<crate::i18n::LangInfo>,
}

/// How the door of a server stands (`tunnel` for the window, its name of before EX-6).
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

/// The door of a server, kept up.
struct Live {
    port: Arc<Mutex<u16>>,
    state: Arc<Mutex<TunnelState>>,
    current: Arc<Mutex<Current>>,
}

/// The door its watcher started, held here too (ESC-541): stopped at once by whoever stops the watch, not by the
/// watcher's task, which may never run again (the app exiting, a runtime that is never shut down).
#[derive(Default)]
struct Current {
    door: Option<Arc<https::Door>>,
    /// The watch stopped: a door started meanwhile is stopped as it comes.
    closed: bool,
}

impl Live {
    /// The watch stopped, and its door, now.
    fn close(self) {
        let door = {
            let mut c = self.current.lock();
            c.closed = true;
            c.door.take()
        };
        if let Some(d) = door {
            d.stop();
        }
    }
}

/// The policy of this computer for a server's address (`Locks::check_run_server`).
pub type Policy = Arc<dyn Fn(&str) -> Result<()> + Send + Sync>;

/// This computer's settings as they are now (its proxy, its authorities), for the servers reached over https (EX-3).
pub type SettingsOf = Arc<dyn Fn() -> crate::model::Settings + Send + Sync>;

pub struct Servers {
    /// The data folder (the pins of the certificates, EX-0).
    root: PathBuf,
    settings: Mutex<Option<SettingsOf>>,
    file: PathBuf,
    tokens_file: PathBuf,
    store: Arc<dyn SecretStore>,
    version: String,
    policy: Policy,
    saved: Mutex<Saved>,
    /// The doors kept up, by server.
    live: Mutex<HashMap<String, Live>>,
    /// The installation that goes, or the last one's outcome (EX-4).
    install: Mutex<Option<Arc<install::Job>>>,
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
    /// The servers of the data folder `root`, their tokens in `store`; `version`: the app's.
    pub fn load(
        root: &std::path::Path,
        store: Arc<dyn SecretStore>,
        version: String,
        policy: Policy,
    ) -> Arc<Servers> {
        let file = root.join(FILE);
        let mut saved = crate::paths::read_kept(&file)
            .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
            .unwrap_or_default();
        // The servers known from before EX-6 (ESC-876): kept, to add again by their https address.
        for k in saved.servers.iter_mut().filter(|k| k.https.is_none()) {
            k.problem = Some(Problem::AddAgain);
        }
        // The servers claimed with EX-2 join the others: reached by their address, with their token (EX-3).
        let claimed = std::mem::take(&mut saved.claimed);
        let migrated = !claimed.is_empty();
        for c in claimed {
            if saved.servers.iter().any(|k| k.id == c.id) {
                continue;
            }
            saved.servers.push(Known {
                id: c.id,
                name: c.name,
                before: None,
                https: Some(Https {
                    url: c.url.clone(),
                    fingerprint: c.fingerprint,
                    device_id: None,
                }),
                host: escouade_cert::refusal::host_of(&c.url).unwrap_or_default(),
                device: c.device,
                added_at: c.added_at,
                version: None,
                machine: None,
                last_seen: None,
                problem: None,
            });
        }
        let servers = Arc::new(Servers {
            root: root.to_path_buf(),
            settings: Mutex::new(None),
            tokens_file: root.join(TOKENS_FILE),
            file,
            store,
            version,
            policy,
            saved: Mutex::new(saved),
            live: Mutex::new(HashMap::new()),
            install: Mutex::new(None),
        });
        if migrated {
            if let Err(e) = servers.save() {
                log::warn!("servers: {FILE} not written: {e:#}");
            }
        }
        servers
    }

    /// Where this computer's settings are read when a server is reached over https (EX-3); the defaults without.
    pub fn set_settings(&self, settings: SettingsOf) {
        *self.settings.lock() = Some(settings);
    }

    fn settings(&self) -> crate::model::Settings {
        match self.settings.lock().clone() {
            Some(of) => of(),
            None => crate::model::Settings::default(),
        }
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
        crate::paths::read_kept(&self.tokens_file)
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
                    address: k.shown(),
                    known: k.clone(),
                })
                .collect(),
            active: saved.active.clone(),
            tokens_in_file: !self.file_tokens().is_empty(),
            this_device: this_device(),
            locks: None,
            lang: None,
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

    /// The secrets of a claim of a team server (MT-2, `docs/TEAM-MULTI.md` §5: this computer's one owner key, for both
    /// kinds of servers): its owner key's seed, and the claim key that waits for the claim of `url`. Never shown.
    pub fn claim_secrets(&self, url: &str) -> Result<([u8; 32], Option<[u8; 32]>)> {
        let store = self.claim_store();
        Ok((claim::owner_seed(&*store)?, self.claim_key_of(url)))
    }

    /// The claim key `url`'s server may hold: the one of the installation that made it, else the one of the lines copied
    /// by hand (ESC-909: never one for the other).
    fn claim_key_of(&self, url: &str) -> Option<[u8; 32]> {
        let store = self.claim_store();
        match self.installed_at(url) {
            Some(service) => claim::install_key(&*store, &service),
            None => claim::claim_key(&*store),
        }
    }

    /// The claim key proved the certificate of `url`: forgotten (one use).
    pub fn claim_key_used(&self, url: &str) {
        let store = self.claim_store();
        match self.installed_at(url) {
            Some(_) => claim::forget_install_key(&*store),
            None => claim::forget_claim_key(&*store),
        }
    }

    /// This computer's owner key, as `ESCOUADE_OWNER` holds it: what « Ce serveur t'attend » compares.
    pub fn owner_line(&self) -> Result<String> {
        Ok(
            crate::remoteapi::claim::OwnerKey::of_seed(&claim::owner_seed(&*self.claim_store())?)
                .line(),
        )
    }

    /// « Prendre le serveur » (EX-2): the server at `ask.url` claimed by this computer, the server known by its address
    /// from now on, its device there one of this computer's key (EX-3: no token); the claim key forgotten once it
    /// proved the certificate. Its id; its door kept up.
    pub async fn claim(
        self: &Arc<Self>,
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
        let setup = match ask.setup_key() {
            Ok(s) => s,
            Err(message) => {
                return problem(Problem::Refused {
                    code: "claim-setup-form".into(),
                    message,
                })
            }
        };
        let way = match (setup, ask.code.as_deref().filter(|c| !c.trim().is_empty())) {
            (Some(key), _) => claim::ClaimWay::Setup { key },
            (None, Some(line)) => claim::ClaimWay::Code {
                line: line.to_string(),
            },
            (None, None) => match claim::owner_seed(&*store) {
                Ok(seed) => claim::ClaimWay::Owner {
                    seed,
                    claim_key: self.claim_key_of(&ask.url),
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
        let desk = match self.owner_line() {
            Ok(line) => line,
            Err(e) => {
                return problem(Problem::Refused {
                    code: "keychain".into(),
                    message: e.to_string(),
                })
            }
        };
        let claimed =
            match claim::claim_with(settings, data, &ask.url, &device, way, Some(desk)).await {
                Ok(c) => c,
                Err(e) => {
                    return problem(Problem::Refused {
                        code: format!("claim-{}", e.reason),
                        message: e.message,
                    })
                }
            };
        if claimed.used_claim_key {
            self.claim_key_used(&ask.url);
        }
        let id = self.known_by_address(&ask.url, &ask.name, &host, claimed);
        log::info!("servers: this computer claimed the server {host}");
        Outcome::Ok { value: id }
    }

    /// « Appairer ce poste » (EX-3) on a server reached by its address, already taken: by the pairing code its owner
    /// made, this computer's device there one of its key. Its id; its door kept up.
    pub async fn pair_https(
        self: &Arc<Self>,
        settings: &crate::model::Settings,
        data: &std::path::Path,
        ask: ServerPairAsk,
    ) -> Outcome<String> {
        let host = escouade_cert::refusal::host_of(&ask.url).unwrap_or_default();
        if let Err(e) = (self.policy)(&host) {
            return problem(Problem::Policy {
                message: e.to_string(),
            });
        }
        let desk = match self.owner_line() {
            Ok(line) => line,
            Err(e) => {
                return problem(Problem::Refused {
                    code: "keychain".into(),
                    message: e.to_string(),
                })
            }
        };
        let device = if ask.device.trim().is_empty() {
            this_device()
        } else {
            ask.device.trim().to_string()
        };
        // The code as the owner's window shows it: `ABCD-EFGH · AB3D-EF5G-HJ6K-MN7P`, the short fingerprint with it.
        let (code, shown) = match ask.code.split_once('·') {
            Some((code, fingerprint)) => (
                code.trim().to_string(),
                Some(fingerprint.trim().to_string()),
            ),
            None => (ask.code.trim().to_string(), None),
        };
        let pasted = ask
            .pasted
            .clone()
            .filter(|p| !p.trim().is_empty())
            .or(shown);
        let paired =
            match claim::pair(settings, data, &ask.url, &code, &device, &desk, pasted).await {
                Ok(c) => c,
                Err(e) => {
                    return problem(Problem::Refused {
                        code: format!("pair-{}", e.reason),
                        message: e.message,
                    })
                }
            };
        let id = self.known_by_address(&ask.url, &ask.name, &host, paired);
        log::info!("servers: this computer paired with the server {host}");
        Outcome::Ok { value: id }
    }

    /// The server at `url`, claimed or paired (`done`), known from now on (the same address known before is replaced),
    /// its door kept up. Its id.
    fn known_by_address(
        self: &Arc<Self>,
        url: &str,
        name: &str,
        host: &str,
        done: claim::Claimed,
    ) -> String {
        let id = new_id();
        let name = name.trim();
        let name = if name.is_empty() {
            host.to_string()
        } else {
            name.chars().filter(|c| !c.is_control()).take(48).collect()
        };
        let url = url.trim().trim_end_matches('/').to_string();
        let before: Vec<String> = self
            .saved
            .lock()
            .servers
            .iter()
            .filter(|k| k.https.as_ref().is_some_and(|h| h.url == url))
            .map(|k| k.id.clone())
            .collect();
        for old in &before {
            self.stop_door(old);
            self.forget_token(old);
        }
        let device_id = if done.token.is_empty() {
            Some(done.device_id.clone())
        } else {
            if let Err(e) = self.keep_token(&id, &done.token) {
                log::warn!("servers: a server's token not kept: {e:#}");
            }
            None
        };
        self.change(|s| {
            s.servers.retain(|k| !before.contains(&k.id));
            if s.active.as_ref().is_some_and(|a| before.contains(a)) {
                s.active = None;
            }
            s.servers.push(Known {
                id: id.clone(),
                name,
                before: None,
                https: Some(Https {
                    url: url.clone(),
                    fingerprint: done.fingerprint.clone(),
                    device_id,
                }),
                host: host.to_string(),
                device: done.device.clone(),
                added_at: now_ms(),
                version: None,
                machine: None,
                last_seen: None,
                problem: None,
            });
        });
        self.ensure(&id);
        id
    }

    /// Where the door of the server `id` goes (EX-3), read at each of its connections.
    fn upstream(&self, id: &str) -> Option<(https::Upstream, crate::model::Settings)> {
        let known = self.known(id)?;
        let h = known.https?;
        let token = if h.device_id.is_none() {
            Some(self.token(id)?)
        } else {
            None
        };
        let seed = claim::owner_seed(&*self.claim_store()).ok()?;
        Some((
            https::Upstream {
                url: h.url,
                device: h.device_id,
                token,
                seed,
            },
            self.settings(),
        ))
    }

    /// The port and the secret of the door of the server `id` once it is up (EX-3); none when it is not, or failed.
    async fn door_of(&self, id: &str) -> Option<(u16, String)> {
        let port = self.up_port(id).await?;
        let secret = self
            .live
            .lock()
            .get(id)?
            .current
            .lock()
            .door
            .as_ref()
            .map(|d| d.secret().to_string())?;
        Some((port, secret))
    }

    /// « Renouveler le certificat » (EX-0, EX-3) on the server `id`, reached by its address, which serves its own
    /// certificate: asked by this computer's key through its door, then its rotation followed (signed by the old key,
    /// pinned without asking). The new fingerprint, or what refused it.
    pub async fn rotate_certificate(self: &Arc<Self>, id: &str) -> Result<String, String> {
        let Some(h) = self.known(id).and_then(|k| k.https) else {
            return Err(tr!(
                "Seul un serveur joint par son adresse https a un certificat à renouveler d’ici.",
                "Only a server reached by its https address has a certificate to renew from here."
            ));
        };
        self.ensure(id);
        let Some((port, secret)) = self.door_of(id).await else {
            return Err(tr!(
                "Le serveur ne répond pas.",
                "The server does not answer."
            ));
        };
        let stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .map_err(|e| e.to_string())?;
        client::rotate(stream, port, &secret)
            .await
            .map_err(|r| match r {
                client::Refusal::Refused { error, .. } => error,
                client::Refusal::NoEscouade { detail } => detail,
            })?;
        // The rotation followed now (the old key signed the new certificate), the pin and the fingerprint with it.
        let settings = self.settings();
        let fingerprint = match servertrust::reach(&settings, &self.root, &h.url).await {
            Ok(escouade_cert::client::Reached::Ready(ready)) => match ready.seen {
                Some(escouade_cert::Seen::Own(own)) => Some(own.fingerprint.display()),
                _ => None,
            },
            Ok(escouade_cert::client::Reached::NeedsProof { refusal, .. }) => {
                return Err(servertrust::said(&refusal))
            }
            Err(e) => return Err(e),
        };
        self.change(|s| {
            if let Some(k) = s.servers.iter_mut().find(|k| k.id == id) {
                if let Some(h) = k.https.as_mut() {
                    h.fingerprint = fingerprint.clone();
                }
            }
        });
        log::info!(
            "servers: the certificate of {} renewed, its new one pinned",
            escouade_cert::refusal::host_of(&h.url).unwrap_or_default()
        );
        Ok(fingerprint.unwrap_or_default())
    }

    /// The server the window is on.
    pub fn active(&self) -> Option<String> {
        self.saved.lock().active.clone()
    }

    /// Where the window connects to the server it is on; none on this computer.
    pub fn link(&self) -> Option<Link> {
        self.link_of(&self.active()?)
    }

    /// Where to connect to the server `id` (a space's own window, a pile, « Partout »): through its door, or the
    /// door down for good and why. None when it is not known.
    pub fn link_of(&self, id: &str) -> Option<Link> {
        let known = self.known(id)?;
        let (port, tunnel, door) = match self.live.lock().get(id) {
            Some(l) => (
                *l.port.lock(),
                l.state.lock().clone(),
                l.current
                    .lock()
                    .door
                    .as_ref()
                    .map(|d| d.secret().to_string()),
            ),
            None => (
                0,
                TunnelState::Failed {
                    problem: known
                        .problem
                        .clone()
                        .unwrap_or(Problem::Revoked { revoked: None }),
                },
                None,
            ),
        };
        let active = self.active().as_deref() == Some(id);
        // The window's token is the door's secret (EX-3): this computer's token or key never reach it. None for a
        // server known from before EX-6, never reached.
        let token = door.unwrap_or_default();
        Some(Link {
            url: format!("ws://127.0.0.1:{port}{}", crate::remoteapi::proto::PATH),
            token,
            version: self.version.clone(),
            server: ServerView {
                active,
                address: known.shown(),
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

    /// How many doors are kept up (the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn doors(&self) -> usize {
        self.live.lock().len()
    }

    // ---------- the window on a server ----------

    /// The window to go on the server `id`: its door up and its handshake passed, this computer proven there, then it
    /// is the active one (the window loads again on it). A server known from before EX-6 is never reached: it says to
    /// add it again by its https address.
    pub async fn open(self: &Arc<Self>, id: &str) -> Outcome<()> {
        let Some(known) = self.known(id) else {
            return problem(gone());
        };
        if known.https.is_none() {
            self.set_problem(id, Some(Problem::AddAgain));
            return problem(Problem::AddAgain);
        }
        if let Err(e) = (self.policy)(&known.host) {
            let p = Problem::Policy {
                message: e.to_string(),
            };
            self.set_problem(id, Some(p.clone()));
            return problem(p);
        }
        self.open_https(id).await
    }

    /// [`Servers::open`] for a server reached by its address (EX-3): its door up (started again when it failed), then
    /// the handshake through it, this computer proven there by its key.
    async fn open_https(self: &Arc<Self>, id: &str) -> Outcome<()> {
        self.retry_of(id);
        let checked = match self.door_of(id).await {
            Some((port, secret)) => match tokio::net::TcpStream::connect(("127.0.0.1", port)).await
            {
                Ok(stream) => client::hello(stream, port, &self.version, &secret).await,
                Err(e) => Err(client::Refusal::NoEscouade {
                    detail: e.to_string(),
                }),
            },
            None => {
                let p = self.known(id).and_then(|k| k.problem).unwrap_or_else(gone);
                return problem(p);
            }
        };
        match checked {
            Ok(welcome) => {
                self.opened(id, &welcome);
                Outcome::Ok { value: () }
            }
            Err(r) => {
                let p = Problem::of_refusal(r, &self.version);
                self.set_problem(id, Some(p.clone()));
                problem(p)
            }
        }
    }

    /// The server `id` reached: the window's from now on.
    fn opened(&self, id: &str, welcome: &client::Welcome) {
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

    /// The port of the door of `id` once it is up (waited for while it starts); none when it is not kept up, or
    /// failed.
    async fn up_port(&self, id: &str) -> Option<u16> {
        let deadline = tokio::time::Instant::now() + READY_WAIT;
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

    /// At the app's start: every server known gets its door, kept up (the window connects to the one it was on as it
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

    /// The door of the server `id` kept up, unless it is already, or it is known from before EX-6, or the policy
    /// refuses it, or this computer has no token for it (each said as its problem).
    pub fn ensure(self: &Arc<Self>, id: &str) {
        if self.live.lock().contains_key(id) {
            return;
        }
        let Some(known) = self.known(id) else {
            return;
        };
        let Some(h) = known.https.as_ref() else {
            self.set_problem(id, Some(Problem::AddAgain));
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
        if h.device_id.is_none() && self.token(id).is_none() {
            self.set_problem(id, Some(Problem::Revoked { revoked: None }));
            return;
        }
        let port = free_port().unwrap_or(0);
        self.supervise_https(id.to_string(), port);
    }

    /// The door of the server `id`, reached by its address (EX-3), kept up: up as soon as it listens on
    /// this computer's 127.0.0.1; failed for good when the server's certificate is refused (nothing sent), until the
    /// user does something.
    fn supervise_https(self: &Arc<Self>, id: String, port: u16) {
        let state = Arc::new(Mutex::new(TunnelState::Starting {
            tries: 0,
            since: None,
        }));
        let port = Arc::new(Mutex::new(port));
        let held = Arc::new(Mutex::new(Current::default()));
        let before = self.live.lock().insert(
            id.clone(),
            Live {
                port: port.clone(),
                state: state.clone(),
                current: held.clone(),
            },
        );
        if let Some(before) = before {
            before.close();
        }
        let me = Arc::downgrade(self);
        let root = self.root.clone();
        let fetch: https::Fetch = {
            let me = me.clone();
            let id = id.clone();
            Arc::new(move || me.upgrade()?.upstream(&id))
        };
        let on_problem: https::OnProblem = {
            let me = me.clone();
            let id = id.clone();
            let state = state.clone();
            Arc::new(move |message: String| {
                let p = Problem::Refused {
                    code: https::CERTIFICATE.into(),
                    message,
                };
                *state.lock() = TunnelState::Failed { problem: p.clone() };
                if let Some(this) = me.upgrade() {
                    this.set_problem(&id, Some(p));
                }
            })
        };
        tauri::async_runtime::spawn(async move {
            let wanted = *port.lock();
            match https::Door::start(Some(wanted), fetch, root, on_problem).await {
                Ok(door) => {
                    let mut held = held.lock();
                    if held.closed {
                        door.stop();
                        return;
                    }
                    *port.lock() = door.port;
                    held.door = Some(door);
                    *state.lock() = TunnelState::Up;
                }
                Err(e) => {
                    let p = Problem::Refused {
                        code: https::UNREACHABLE.into(),
                        message: e.to_string(),
                    };
                    *state.lock() = TunnelState::Failed { problem: p.clone() };
                    if let Some(this) = me.upgrade() {
                        this.set_problem(&id, Some(p));
                    }
                }
            }
        });
    }

    /// « Réessayer »: the door of the server the window is on started again when it failed for good.
    pub fn retry(self: &Arc<Self>) {
        if let Some(id) = self.active() {
            self.retry_of(&id);
        }
    }

    /// « Réessayer » on the space `id` (its pile, « Partout », its own window): its door alone, the others untouched.
    pub fn retry_of(self: &Arc<Self>, id: &str) {
        let failed = {
            let live = self.live.lock();
            match live.get(id) {
                Some(l) => {
                    matches!(*l.state.lock(), TunnelState::Failed { .. }).then(|| *l.port.lock())
                }
                None => None,
            }
        };
        match failed {
            Some(port) => self.supervise_https(id.to_string(), port),
            None => self.ensure(id),
        }
    }

    /// The door of the server `id` stopped before this returns (ESC-541).
    fn stop_door(&self, id: &str) {
        let live = self.live.lock().remove(id);
        if let Some(live) = live {
            live.close();
        }
    }

    /// Back on this computer. The doors stay up: the servers are still spaces (the switcher, « Partout »).
    pub fn leave(&self) {
        self.change(|s| s.active = None);
    }

    /// « Mettre à jour le serveur » (ESC-702) on the server `id`, which refused this computer's version: asked through
    /// its door, this computer proven by its key (EX-3). The version it aims at, or what the server said (as text, never
    /// run).
    pub async fn update_server(
        self: &Arc<Self>,
        id: &str,
        version: &str,
    ) -> Result<String, String> {
        let Some(known) = self.known(id) else {
            return Err(tr!("serveur inconnu", "unknown server"));
        };
        if known.https.is_none() {
            return Err(add_again());
        }
        self.ensure(id);
        let Some((port, secret)) = self.door_of(id).await else {
            return Err(tr!(
                "Le serveur ne répond pas.",
                "The server does not answer."
            ));
        };
        let stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .map_err(|e| e.to_string())?;
        let answer = client::update_server(stream, port, &secret, version)
            .await
            .map_err(|r| match r {
                client::Refusal::Refused { error, .. } => error,
                client::Refusal::NoEscouade { detail } => detail,
            });
        match &answer {
            Ok(to) => log::info!("servers: the update of {} to {to} asked", known.host),
            Err(e) => log::warn!(
                "servers: the update of {} to {version} refused: {e}",
                known.host
            ),
        }
        answer
    }

    /// The server `id` forgotten here (S15): asked to revoke this computer when it answers, then its token and its line
    /// forgotten. Whether the server revoked it. A server known from before EX-6 is forgotten here alone.
    pub async fn forget(self: &Arc<Self>, id: &str) -> bool {
        let Some(known) = self.known(id) else {
            return false;
        };
        let mut revoked = false;
        if let Some(h) = known.https.as_ref() {
            // Through its door, this computer proven by its key (EX-3); its pin forgotten with it.
            self.ensure(id);
            if let Some((port, secret)) = self.door_of(id).await {
                if let Ok(stream) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                    revoked = client::unpair(stream, port, &secret).await.is_ok();
                }
            }
            servertrust::forget_pin(&self.root, &h.url);
        }
        if self.active().as_deref() == Some(id) {
            self.leave();
        }
        self.stop_door(id);
        self.forget_token(id);
        self.change(|s| s.servers.retain(|k| k.id != id));
        log::info!(
            "servers: a server forgotten on this computer ({}){}",
            known.shown(),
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

    /// The port `remote` of the server the window is on relayed to this computer (ESC-538): refused, a server reached by
    /// its https address has none relayed yet (its relay went with the tunnel of before EX-6). Said in the window's
    /// words, where it would have opened the address.
    pub async fn relay(&self, remote: u16, _same: bool) -> std::result::Result<Relayed, Problem> {
        let refused = |message: String| Problem::Refused {
            code: "relay".into(),
            message,
        };
        if remote == 0 {
            return Err(refused("port 0".into()));
        }
        if self.active().is_none() {
            return Err(refused(tr!(
                "La fenêtre n’est pas sur un serveur.",
                "The window is not on a server."
            )));
        }
        Err(refused(tr!(
            "Les ports d’un serveur joint par son adresse https ne se relaient pas encore jusqu’à ce poste.",
            "The ports of a server reached by its https address are not relayed to this computer yet."
        )))
    }

    /// The doors stopped before this returns: the app ends.
    pub fn shutdown(&self) {
        let lives: Vec<Live> = self.live.lock().drain().map(|(_, l)| l).collect();
        for live in lives {
            live.close();
        }
    }
}

/// Servers gone without a `shutdown` (a test's, a core dropped): their doors end with them all the same (ESC-541).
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

/// What a server known from before EX-6 says (ESC-876), as text where no problem is shown.
fn add_again() -> String {
    tr!(
        "Ce serveur était joint par SSH, qui n’est plus pris en charge. Rajoute-le par son adresse https.",
        "This server was reached over SSH, which is no longer supported. Add it again by its https address."
    )
}

/// A free port of this computer's loopback.
fn free_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
}

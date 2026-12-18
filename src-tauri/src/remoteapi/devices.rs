//! The devices that may connect to the remote API (`docs/REMOTE.md`, « La fondation commune », point 6): one token
//! each, revocable one by one. The list (`remote-devices.json`: id, name, dates) holds no token; each token is in the
//! keychain (`remote-device-<id>`), as Escouade's other secrets, or in the list's file, readable by its owner only,
//! when the keychain refuses it (Linux has none), as the MCP server's token.
//!
//! A presented token is compared with every device's in constant time, each time: the time an answer takes says
//! nothing of how close a token came.
//!
//! A revoked device leaves a trace beside the list (`remote-revoked.json`, ESC-537): its name, when and by whom, and
//! its token's SHA-256 (never the token), so that a client that still presents it is told « revoked on …, from … »
//! rather than « unknown ». The last [`MAX_REVOKED`] are kept. Who revoked it is the device of the connection that
//! asked, or the window, never a name the asker gives (SR1-02).
//!
//! Each device keeps the device it was paired from (`pairedBy`: the one that asked for its code; none for the window
//! or `escouade-server pair`). A device revoked takes with it the devices paired from it, and theirs (SR1-02): one
//! that leaked cannot leave a device of its own behind. A device that leaves of itself (ESC-892) goes alone, but its
//! line stays (ESC-951): the devices born of it still name it, it is kept beside the list (`remote-devices-left.json`,
//! no token, no key, `left_at` set) while one of them remains, and revoking it, or what paired it, takes them.
//!
//! Each device has its scope (ESC-570, SR1-01, [`Scope`]): `computer` (every command, as before the scopes: a device
//! of before them is one) or `phone`, chosen when it was paired. A device revoked takes with it what was kept for it
//! beside its token (ESC-570): its pairing key (`remote-device-key-<id>`, which seals its notifications) and its
//! registration to the push (`remote-device-push-<id>`, written by MO-6).
//!
//! A browser's device (BC-2, ESC-711) has no token: a key of WebCrypto that never leaves its browser (ECDSA P-256,
//! not extractable), whose public half (SPKI) the list keeps ([`BrowserKey`]), with the browser's name and the origin
//! of the page it was paired from. It connects by signing a challenge (`remoteapi::proof`), never by a token: no token
//! is ever found for it, and its trace once revoked is kept by its id.
//!
//! A computer's device reached over https (EX-3, ESC-875, `docs/TEAM-MULTI.md` § 10.2) has no token either: the public
//! half of its key (Ed25519, its seed in that computer's keychain, the key `ESCOUADE_OWNER` names) is in the list
//! ([`DeskKey`]). It connects by signing a challenge bound to the address it reached and to the server's own
//! certificate (`remoteapi::claim::desk_message`), as a browser does; its trace once revoked is kept by its id too.

use crate::integrations::secrets::{keep_secret, SecretStore};
use crate::model::{new_id, now_ms};
use crate::paths::DataDir;
pub use crate::remoteapi::Scope;
use anyhow::{bail, Context, Result};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The file of the devices, in the data folder.
pub const FILE: &str = "remote-devices.json";

/// The file of the revoked devices' traces (ESC-537), beside it.
pub const REVOKED_FILE: &str = "remote-revoked.json";

/// The mark of a server taken once (EX-2), beside it: written with the first device, it outlives them all.
pub const TAKEN_FILE: &str = "remote-taken.json";

/// The revoked devices whose trace is kept.
pub const MAX_REVOKED: usize = 32;
/// The devices gone of themselves whose line remains (ESC-951): no token, no key; read with the list, written with it.
pub const LEFT_FILE: &str = "remote-devices-left.json";

/// A revoked device's trace: never its token, its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Trace {
    name: String,
    at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    hash: String,
}

/// What [`TAKEN_FILE`] holds: the owner's key that took the server (`ESCOUADE_OWNER`, its line), none when none was
/// inscribed. That key claims nothing any more; another one, inscribed since, does (the owner's recovery, as on the team
/// server: MT-2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Taken {
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

/// The mark of `file`: none when it was never written (the server was never taken).
fn read_taken(file: &Path) -> Option<Taken> {
    match std::fs::read(file) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(Taken::default()),
    }
}

/// The trace's key of a browser's device, which has no token: its id, hashed in a domain of its own. A token's hash
/// starts from `escouade-device:`, this one from `escouade-browser-device:`: they part at their tenth byte, and no
/// token, whatever it holds, gives the trace of a browser's device (a `hello` with `browser-device:<id>` reads nothing).
fn key_trace(id: &str) -> String {
    hash_in(b"escouade-browser-device:", id)
}

fn token_hash(token: &str) -> String {
    hash_in(b"escouade-device:", token)
}

/// The SHA-256 of `text` after `domain`, in hex.
fn hash_in(domain: &[u8], text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(domain);
    h.update(text.as_bytes());
    hex::encode(h.finalize())
}

/// A device, as the list keeps it and the interface will show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    /// The name the user gave it (« Téléphone », « Portable du bureau »).
    pub name: String,
    pub created_at: i64,
    #[serde(default)]
    pub last_seen: Option<i64>,
    /// The device it was paired from (the one that asked for its code), none for the window or `escouade-server pair`:
    /// revoking that one revokes it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_by: Option<String>,
    /// What it may call (ESC-570): `computer` when the file does not say (a device of before the scopes).
    #[serde(default)]
    pub scope: Scope,
    /// A browser's device (BC-2): its key, its browser and its page's origin; none for a device of a token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserKey>,
    /// A computer's device reached over https (EX-3): its key; none for a device of a token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desk: Option<DeskKey>,
    /// When it left of itself (ESC-951): it connects no more, and is kept for the devices born of it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_at: Option<i64>,
}

/// What a computer's device of a key is (EX-3, ESC-875): the public half of its key, as `ESCOUADE_OWNER` writes it
/// (`escouade-owner:ed25519:<base64url>`). Not a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskKey {
    pub public_key: String,
}

/// What a browser's device is (BC-2, ESC-711): the public half of its key, the browser it is and the origin of the
/// page it was paired from, as `escouade-server devices` says it (« Navigateur · Chrome · 127.0.0.1:8765 »).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserKey {
    /// The public key, ECDSA P-256 in SPKI (DER), base64.
    pub public_key: String,
    /// The browser, as the page says it (« Firefox », « Chrome »): a name shown, never trusted.
    pub name: String,
    /// The origin of its page (`http://127.0.0.1:8765`, `https://escouade.example.org`).
    pub origin: String,
}

impl Device {
    /// Whether it proves itself by a key (a browser's, a computer's over https): it has no token.
    pub fn keyed(&self) -> bool {
        self.browser.is_some() || self.desk.is_some()
    }

    /// What the lists say of its kind: « Navigateur · Chrome · 127.0.0.1:8765 » for a browser's, « Poste · clé » for a
    /// computer's of a key, none else.
    pub fn kind(&self) -> Option<String> {
        if self.desk.is_some() {
            return Some(tr!("Poste · clé", "Computer · key"));
        }
        let b = self.browser.as_ref()?;
        let at = b
            .origin
            .strip_prefix("http://")
            .or_else(|| b.origin.strip_prefix("https://"))
            .unwrap_or(&b.origin);
        Some(format!(
            "{} · {} · {at}",
            tr!("Navigateur", "Browser"),
            b.name
        ))
    }
}

/// A device as its file keeps it: its token there only when the keychain refused it.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    #[serde(flatten)]
    device: Device,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token: Option<String>,
}

/// The devices and their tokens.
pub struct Devices {
    file: Option<PathBuf>,
    store: Arc<dyn SecretStore>,
    /// Each device with its token, read from the file and the store.
    known: RwLock<Vec<(Device, String, bool)>>,
    /// The devices gone of themselves whose line remains ([`LEFT_FILE`], ESC-951).
    left: RwLock<Vec<Device>>,
    /// The file as it was last read or written (its time and length): another process of the same data folder
    /// (`escouade-server devices revoke`, ESC-514) changes it, and `refresh` reads it again.
    stamp: Mutex<Option<(SystemTime, u64)>>,
    /// The owner's key inscribed on this process (`ESCOUADE_OWNER`, its line), for [`TAKEN_FILE`].
    owner: Mutex<Option<String>>,
}

fn entry(id: &str) -> String {
    format!("remote-device-{id}")
}

/// The keychain's entry of a device's pairing key (ESC-570): what seals its notifications (MO-6).
pub fn key_entry(id: &str) -> String {
    format!("remote-device-key-{id}")
}

/// The keychain's entry of a device's registration to the push (MO-6): its push token, its platform.
pub fn push_entry(id: &str) -> String {
    format!("remote-device-push-{id}")
}

/// The ids of the browsers' devices of `data` (BC-2), read from the devices' file alone: no token, no keychain
/// (ESC-6: what `Core::alert` asks before a Web Push, at each alert).
pub fn browser_ids(data: &DataDir) -> Vec<String> {
    let Ok(bytes) = std::fs::read(data.root().join(FILE)) else {
        return Vec::new();
    };
    let devices: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap_or_default();
    devices
        .iter()
        .filter(|d| d.get("browser").is_some_and(|b| !b.is_null()))
        .filter_map(|d| d.get("id")?.as_str().map(str::to_string))
        .collect()
}

fn read_traces(file: &Path) -> Vec<Trace> {
    crate::paths::read_kept(file)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The devices gone of themselves of [`LEFT_FILE`] beside `file`; none when it is not there or not read.
fn read_left(file: &Path) -> Vec<Device> {
    crate::paths::read_kept(&file.with_file_name(LEFT_FILE))
        .and_then(|b| serde_json::from_slice::<Vec<Device>>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.left_at.is_some())
        .collect()
}

/// Each device of the line, paired or gone of itself, and the one it was paired from.
fn edges(known: &[(Device, String, bool)], left: &[Device]) -> Vec<(String, Option<String>)> {
    known
        .iter()
        .map(|(d, _, _)| d)
        .chain(left.iter())
        .map(|d| (d.id.clone(), d.paired_by.clone()))
        .collect()
}

/// The devices gone of themselves of no line any more forgotten: those of which no paired device is born.
fn prune(known: &[(Device, String, bool)], left: &mut Vec<Device>) {
    let all = edges(known, left);
    left.retain(|gone| {
        descendants(&all, &gone.id)
            .iter()
            .any(|i| known.iter().any(|(d, _, _)| d.id == *i))
    });
}

fn stamp_of(file: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// The devices of `file`, their tokens from the file or from `store`.
fn read_known(file: &Path, store: &dyn SecretStore) -> Vec<(Device, String, bool)> {
    let kept: Vec<Kept> = match crate::paths::read_kept(file) {
        Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::error!("remote API: {FILE} unreadable ({e}): no device");
            Vec::new()
        }),
        None => Vec::new(),
    };
    let mut known = Vec::new();
    for k in kept {
        let (token, in_file) = match k.token {
            Some(t) if !t.is_empty() => (Some(t), true),
            _ => (store.get(&entry(&k.device.id)).ok().flatten(), false),
        };
        match token {
            // A device of a key has no token (BC-2, EX-3): its key is in the list.
            _ if k.device.keyed() => known.push((k.device, String::new(), false)),
            Some(token) if !token.is_empty() => known.push((k.device, token, in_file)),
            _ => log::warn!(
                "remote API: the device {} has no token any more: it cannot connect",
                k.device.id
            ),
        }
    }
    known
}

impl Devices {
    /// The devices of `data`, their tokens read from `store` (or the file).
    pub fn load(data: &DataDir, store: Arc<dyn SecretStore>) -> Self {
        let file = data.root().join(FILE);
        let known = read_known(&file, &*store);
        let left = read_left(&file);
        Self {
            stamp: Mutex::new(stamp_of(&file)),
            file: Some(file),
            store,
            known: RwLock::new(known),
            left: RwLock::new(left),
            owner: Mutex::new(None),
        }
    }

    /// A device of the tests alone, kept in memory (`ESCOUADE_REMOTE_API_TOKEN`, debug builds): no file, no keychain.
    #[cfg(debug_assertions)]
    pub fn of_test(name: &str, token: String, store: Arc<dyn SecretStore>) -> Self {
        let device = Device {
            id: "test".into(),
            name: name.into(),
            created_at: now_ms(),
            last_seen: None,
            paired_by: None,
            scope: Scope::Computer,
            browser: None,
            desk: None,
            left_at: None,
        };
        Self {
            file: None,
            store,
            known: RwLock::new(vec![(device, token, true)]),
            left: RwLock::new(Vec::new()),
            stamp: Mutex::new(None),
            owner: Mutex::new(None),
        }
    }

    /// The file read again when another process changed it since: true when it did.
    pub fn refresh(&self) -> bool {
        let Some(file) = &self.file else {
            return false;
        };
        let now = stamp_of(file);
        let mut stamp = self.stamp.lock();
        if *stamp == now {
            return false;
        }
        *self.known.write() = read_known(file, &*self.store);
        *self.left.write() = read_left(file);
        *stamp = now;
        drop(stamp);
        if let Err(e) = self.mark_taken() {
            log::warn!("remote API: {e:#}");
        }
        true
    }

    /// The owner's key inscribed on this process, from now on (`ESCOUADE_OWNER`, its line).
    pub fn inscribed(&self, owner: Option<String>) {
        *self.owner.lock() = owner;
        if let Err(e) = self.mark_taken() {
            log::warn!("remote API: {e:#}");
        }
    }

    /// Whether the server waits for its owner: it was never taken, or another owner's key than the one that took it was
    /// inscribed since, its devices left or not. The list emptied by a revocation reopens nothing.
    pub fn untaken(&self) -> bool {
        let Some(file) = &self.file else {
            return self.known.read().is_empty();
        };
        match read_taken(&file.with_file_name(TAKEN_FILE)) {
            None => self.known.read().is_empty(),
            Some(taken) => {
                let owner = self.owner.lock();
                owner.is_some() && *owner != taken.owner
            }
        }
    }

    /// The server was taken by `owner`, the key inscribed (none: by the code of its log): what its claim says.
    pub fn taken_by(&self, owner: Option<String>) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        crate::paths::write_private(
            &file.with_file_name(TAKEN_FILE),
            &serde_json::to_vec_pretty(&Taken { owner })?,
        )
        .with_context(|| format!("writing {TAKEN_FILE}"))
    }

    /// [`TAKEN_FILE`] written once there is a device, when it was not yet: the server is taken, with the key inscribed
    /// now. Never written over: the key that took the server stays, whichever is inscribed since.
    fn mark_taken(&self) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if self.known.read().is_empty() {
            return Ok(());
        }
        if read_taken(&file.with_file_name(TAKEN_FILE)).is_some() {
            return Ok(());
        }
        let owner = self.owner.lock().clone();
        self.taken_by(owner)
    }

    /// `change` made to the devices as the file holds them now, then written, one process at a time (the file's lock):
    /// what another process of the data folder wrote meanwhile is kept.
    fn change<T>(&self, change: impl FnOnce(&mut Vec<(Device, String, bool)>) -> T) -> Result<T> {
        self.change_line(|known, _| change(known))
    }

    /// As `change`, with the devices gone of themselves whose line remains (ESC-951): those of no line any more are
    /// forgotten after it.
    fn change_line<T>(
        &self,
        change: impl FnOnce(&mut Vec<(Device, String, bool)>, &mut Vec<Device>) -> T,
    ) -> Result<T> {
        let Some(file) = self.file.clone() else {
            let mut known = self.known.write();
            let mut left = self.left.write();
            let out = change(&mut known, &mut left);
            prune(&known, &mut left);
            return Ok(out);
        };
        crate::headless::with_file_lock(&file, || {
            self.refresh();
            // Before too: the last device of a server of before this mark may be the one revoked.
            self.mark_taken()?;
            let out = {
                let mut known = self.known.write();
                let mut left = self.left.write();
                let out = change(&mut known, &mut left);
                prune(&known, &mut left);
                out
            };
            self.mark_taken()?;
            self.save()?;
            *self.stamp.lock() = stamp_of(&file);
            Ok(out)
        })
    }

    /// A new device named `name`, and its token: given once, to the device; kept in the keychain (or the file).
    pub fn add(&self, name: &str) -> Result<(Device, String)> {
        self.add_from(name, None)
    }

    /// A new device named `name`, paired from the device `paired_by` (the one that asked for its code; none: the
    /// window, `escouade-server pair`), and its token.
    pub fn add_from(&self, name: &str, paired_by: Option<&str>) -> Result<(Device, String)> {
        self.add_as(name, paired_by, Scope::Computer, None)
    }

    /// A new device of the scope `scope`, paired from `paired_by`, and its token: `token` when it is given (derived
    /// at its pairing, ESC-570: the phone derives the same, it is never sent), else a new one.
    pub fn add_as(
        &self,
        name: &str,
        paired_by: Option<&str>,
        scope: Scope,
        token: Option<String>,
    ) -> Result<(Device, String)> {
        let name = name.trim();
        if name.is_empty() {
            bail!(tr!("un appareil a un nom", "a device has a name"));
        }
        let device = Device {
            id: new_id(),
            name: name.to_string(),
            created_at: now_ms(),
            last_seen: None,
            paired_by: paired_by.map(str::to_string),
            scope,
            browser: None,
            desk: None,
            left_at: None,
        };
        let token = token
            .filter(|t| !t.is_empty())
            .unwrap_or_else(escouade_mcp::new_token);
        let in_file = match keep_secret(&*self.store, &entry(&device.id), &token) {
            Ok(()) => false,
            Err(e) => {
                log::warn!("remote API: a device's token kept in its file, the system keychain refused it: {e:#}");
                true
            }
        };
        self.change(|known| known.push((device.clone(), token.clone(), in_file)))?;
        Ok((device, token))
    }

    /// A new browser's device named `name` (BC-2), paired from `paired_by`, of the key `browser`: no token, nothing
    /// kept in the keychain; the scope of a computer (the page is the whole interface), or a phone's (the phone's app
    /// served as a PWA, ESC-5: `scope` is what the page asked, never more than its code's).
    pub fn add_browser(
        &self,
        name: &str,
        paired_by: Option<&str>,
        browser: BrowserKey,
        scope: Scope,
    ) -> Result<Device> {
        let name = name.trim();
        if name.is_empty() {
            bail!(tr!("un appareil a un nom", "a device has a name"));
        }
        let device = Device {
            id: new_id(),
            name: name.to_string(),
            created_at: now_ms(),
            last_seen: None,
            paired_by: paired_by.map(str::to_string),
            scope,
            browser: Some(browser),
            desk: None,
            left_at: None,
        };
        self.change(|known| known.push((device.clone(), String::new(), false)))?;
        Ok(device)
    }

    /// A new computer's device of a key named `name` (EX-3): the claim's first device, or one paired from `paired_by`
    /// over https; no token made nor given, nothing kept in the keychain; a computer's scope.
    pub fn add_desk(&self, name: &str, paired_by: Option<&str>, desk: DeskKey) -> Result<Device> {
        let name = name.trim();
        if name.is_empty() {
            bail!(tr!("un appareil a un nom", "a device has a name"));
        }
        let device = Device {
            id: new_id(),
            name: name.to_string(),
            created_at: now_ms(),
            last_seen: None,
            paired_by: paired_by.map(str::to_string),
            scope: Scope::Computer,
            browser: None,
            desk: Some(desk),
            left_at: None,
        };
        self.change(|known| known.push((device.clone(), String::new(), false)))?;
        Ok(device)
    }

    /// The device of a key `id` (a browser's, a computer's over https), while it is one: none for a device of a token.
    pub fn keyed(&self, id: &str) -> Option<Device> {
        self.get(id).filter(Device::keyed)
    }

    /// The browser's device `id` (BC-2), while it is one: none for a device of a token.
    pub fn browser(&self, id: &str) -> Option<Device> {
        self.get(id).filter(|d| d.browser.is_some())
    }

    /// The device `id` revoked: its token forgotten, it can no longer connect. False when there is none.
    pub fn revoke(&self, id: &str) -> Result<bool> {
        self.revoke_by(id, None)
    }

    /// The device `id` revoked at the demand of the device named `by` (none: the server itself), its trace kept, and
    /// the devices paired from it with it. False when there is none.
    pub fn revoke_by(&self, id: &str, by: Option<&str>) -> Result<bool> {
        Ok(!self.revoke_with(id, by)?.is_empty())
    }

    /// The devices still paired born of `id`, and of them, as far as it goes (not `id` itself), through the devices
    /// gone of themselves of its line (ESC-951).
    pub fn born_of(&self, id: &str) -> Vec<Device> {
        let known = self.known.read();
        let left = self.left.read();
        descendants(&edges(&known, &left), id)
            .into_iter()
            .filter_map(|i| {
                known
                    .iter()
                    .find(|(d, _, _)| d.id == i)
                    .map(|(d, _, _)| d.clone())
            })
            .collect()
    }

    /// As `revoke_by`: the devices revoked, `id` first when it was still paired, then those born of it, through the
    /// devices gone of themselves of its line (ESC-951: `id` may be one of them). None: no device `id`, paired or
    /// gone with a line.
    pub fn revoke_with(&self, id: &str, by: Option<&str>) -> Result<Vec<Device>> {
        let gone = self.change_line(|known, left| {
            if !known.iter().any(|(d, _, _)| d.id == id) && !left.iter().any(|d| d.id == id) {
                return Vec::new();
            }
            let mut ids = vec![id.to_string()];
            ids.extend(descendants(&edges(known, left), id));
            let gone: Vec<(Device, String, bool)> = ids
                .iter()
                .filter_map(|i| known.iter().find(|(d, _, _)| d.id == *i).cloned())
                .collect();
            known.retain(|(d, _, _)| !ids.contains(&d.id));
            left.retain(|d| !ids.contains(&d.id));
            gone
        })?;
        self.forget(&gone, by);
        Ok(gone.into_iter().map(|(d, _, _)| d).collect())
    }

    /// The device `id` gone of itself (ESC-892: « Oublier ce serveur », an espace removed in the app), its trace kept
    /// as `by`'s: it alone is revoked, and connects no more. The devices paired from it stay paired, and of its line
    /// (ESC-951): they still name it, it is kept gone ([`LEFT_FILE`], `left_at`) while one of them remains, and
    /// `revoke_with` on it, or on what paired it, takes them. One that leaves with its own token or key takes no one
    /// with it; one that leaked and left before it was seen does not leave its devices out of reach. None: there was
    /// no `id`.
    pub fn leave(&self, id: &str, by: Option<&str>) -> Result<Option<Device>> {
        let gone = self.change_line(|known, left| {
            let pos = known.iter().position(|(d, _, _)| d.id == id)?;
            let gone = known.remove(pos);
            let mut kept = gone.0.clone();
            kept.left_at = Some(now_ms());
            kept.last_seen = None;
            left.retain(|d| d.id != id);
            left.push(kept);
            Some(gone)
        })?;
        let Some(gone) = gone else {
            return Ok(None);
        };
        self.forget(std::slice::from_ref(&gone), by);
        Ok(Some(gone.0))
    }

    /// The devices `gone` (revoked at the demand of `by`) forgotten: their traces kept, their token, key and push
    /// registration out of the keychain.
    fn forget(&self, gone: &[(Device, String, bool)], by: Option<&str>) {
        if let (Some(file), false) = (&self.file, gone.is_empty()) {
            let traces = file.with_file_name(REVOKED_FILE);
            let at = now_ms();
            let kept = crate::headless::with_file_lock(&traces, || {
                let mut all = read_traces(&traces);
                all.extend(gone.iter().map(|(device, token, _)| Trace {
                    name: device.name.clone(),
                    at,
                    by: by.map(str::to_string),
                    hash: if device.keyed() {
                        key_trace(&device.id)
                    } else {
                        token_hash(token)
                    },
                }));
                let over = all.len().saturating_sub(MAX_REVOKED);
                all.drain(..over);
                let bytes = serde_json::to_vec_pretty(&all)?;
                crate::paths::write_private(&traces, &bytes)
                    .with_context(|| format!("writing {REVOKED_FILE}"))
            });
            if let Err(e) = kept {
                log::warn!("remote API: a revoked device's trace not kept: {e:#}");
            }
        }
        for (device, _, _) in gone {
            if let Err(e) = self.store.delete(&entry(&device.id)) {
                log::warn!("remote API: the system keychain did not forget a revoked device's token: {e:#}");
            }
            // Its pairing key and its registration to the push with it (ESC-570): nothing is sealed nor sent to it
            // any more.
            for kept in [key_entry(&device.id), push_entry(&device.id)] {
                if let Err(e) = self.store.delete(&kept) {
                    log::warn!("remote API: the system keychain did not forget what a revoked device kept: {e:#}");
                }
            }
        }
    }

    /// The pairing key of the device `id` kept (ESC-570), in the keychain.
    pub fn keep_key(&self, id: &str, key: &str) -> Result<()> {
        keep_secret(&*self.store, &key_entry(id), key)
    }

    /// The device `id`, while it is one.
    pub fn get(&self, id: &str) -> Option<Device> {
        self.known
            .read()
            .iter()
            .find(|(d, _, _)| d.id == id)
            .map(|(d, _, _)| d.clone())
    }

    /// The name of the device `id`, while it is one.
    pub fn name_of(&self, id: &str) -> Option<String> {
        self.known
            .read()
            .iter()
            .find(|(d, _, _)| d.id == id)
            .map(|(d, _, _)| d.name.clone())
    }

    /// The device whose token `presented` is, compared in constant time with every one of them. Never a browser's
    /// device (BC-2): it has no token, and no token finds it.
    pub fn find(&self, presented: &str) -> Option<Device> {
        let mut found = None;
        for (device, token, _) in self.known.read().iter() {
            if escouade_mcp::same_token(token, presented) && !device.keyed() {
                found = Some(device.clone());
            }
        }
        found.filter(|_| !presented.is_empty())
    }

    /// The token `presented` was a device's, revoked: its name, when and by whom.
    pub fn revoked(&self, presented: &str) -> Option<crate::remoteapi::proto::Revoked> {
        let file = self.file.as_ref()?.with_file_name(REVOKED_FILE);
        if presented.is_empty() {
            return None;
        }
        let hash = token_hash(presented);
        read_traces(&file)
            .into_iter()
            .rev()
            .find(|t| escouade_mcp::same_token(&t.hash, &hash))
            .map(|t| crate::remoteapi::proto::Revoked {
                device: t.name,
                at: t.at,
                by: t.by,
            })
    }

    /// The device of a key `id` was revoked (a browser's, BC-2; a computer's over https, EX-3): its name, when and by
    /// whom.
    pub fn revoked_browser(&self, id: &str) -> Option<crate::remoteapi::proto::Revoked> {
        let file = self.file.as_ref()?.with_file_name(REVOKED_FILE);
        if id.is_empty() {
            return None;
        }
        let hash = key_trace(id);
        read_traces(&file)
            .into_iter()
            .rev()
            .find(|t| escouade_mcp::same_token(&t.hash, &hash))
            .map(|t| crate::remoteapi::proto::Revoked {
                device: t.name,
                at: t.at,
                by: t.by,
            })
    }

    /// Whether the device `id` is still one (not revoked).
    pub fn holds(&self, id: &str) -> bool {
        self.known.read().iter().any(|(d, _, _)| d.id == id)
    }

    pub fn list(&self) -> Vec<Device> {
        self.known
            .read()
            .iter()
            .map(|(d, _, _)| d.clone())
            .collect()
    }

    /// What Réglages › Appareils and `escouade-server devices` show (ESC-951): the devices paired, then those gone
    /// of themselves whose line remains (`left_at` set), so that each `paired_by` names one of the list.
    pub fn shown(&self) -> Vec<Device> {
        let mut all = self.list();
        all.extend(self.left.read().iter().cloned());
        all
    }

    /// The device `id` seen now.
    pub fn seen(&self, id: &str) {
        let changed = self.change(|known| {
            let mut changed = false;
            for (d, _, _) in known.iter_mut().filter(|(d, _, _)| d.id == id) {
                d.last_seen = Some(now_ms());
                changed = true;
            }
            changed
        });
        if let Err(e) = changed {
            log::warn!("remote API: {FILE} not written: {e:#}");
        }
    }

    fn save(&self) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let kept: Vec<Kept> = self
            .known
            .read()
            .iter()
            .map(|(device, token, in_file)| Kept {
                device: device.clone(),
                token: in_file.then(|| token.clone()),
            })
            .collect();
        let bytes = serde_json::to_vec_pretty(&kept)?;
        crate::paths::write_private(file, &bytes).with_context(|| format!("writing {FILE}"))?;
        // The line of the devices gone of themselves (ESC-951): written when there is one, or was.
        let left_file = file.with_file_name(LEFT_FILE);
        let left = self.left.read();
        if !left.is_empty() || left_file.exists() {
            let bytes = serde_json::to_vec_pretty(&*left)?;
            crate::paths::write_private(&left_file, &bytes)
                .with_context(|| format!("writing {LEFT_FILE}"))?;
        }
        Ok(())
    }
}

/// The ids of the devices paired from `id`, and from them, as far as it goes (a loop in the file stops it), of
/// `all`: each device and the one it was paired from.
fn descendants(all: &[(String, Option<String>)], id: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut from = vec![id.to_string()];
    while let Some(parent) = from.pop() {
        for (d, by) in all {
            if by.as_deref() == Some(parent.as_str()) && d != id && !found.contains(d) {
                found.push(d.clone());
                from.push(d.clone());
            }
        }
    }
    found
}

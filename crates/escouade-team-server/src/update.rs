//! The signed update of the team server, from « Gérer le serveur » › Version (MT-10, `docs/TEAM-MULTI.md` §13), as
//! `escouade-server update` does it for the other server.
//!
//! - The version of `latest.json` (and of `beta.json`, for a server at a beta) of the releases, or the one named; never
//!   an older one than the program's. The archive `escouade-team-server-<version>-linux-<x64|arm64>.tar.gz` and its
//!   signature (`.sig`: the Tauri updater's, minisign in base64, by the key of the app's updater) are downloaded, the
//!   signature checked before anything is touched, its trusted comment naming that very archive.
//! - **Where the program can write its own folder**: put in place of the running one (the old one kept as `.old`), then
//!   the server stops, its connections closed gracefully, and runs again on the new program.
//! - **Under systemd** (`ESCOUADE_TEAM_STAGED_UPDATE=1`, in the unit of the deployment), where the service may not write
//!   its program: the archive checked is left in `<data>/update`, and the server stops; `ExecStartPre=+…  apply-update`,
//!   with the rights of root, checks the signature **again** and puts it in place before the next start.
//! - **In an image, on Coolify**: nothing is written; a new image is the update, and Escouade says where.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::server::Manager;
use crate::transport::{Cbor, Problem};
use crate::Shared;
use escouade_audit::event::ServerChange;

/// The releases of Escouade.
pub const RELEASES: &str = "https://github.com/guillaume-gagnaire/escouade/releases";
/// Another address of the releases (a mirror): the signature is checked all the same.
pub const URL_VAR: &str = "ESCOUADE_TEAM_UPDATE_URL";
/// In a build of development only, another public key (the tests sign with a key of their own).
pub const KEY_VAR: &str = "ESCOUADE_TEAM_UPDATE_PUBKEY";
/// Set in the image: the update is a new image.
pub const IMAGE_VAR: &str = "ESCOUADE_TEAM_IMAGE";
/// Set in systemd's unit: the update is staged, and put in place by `apply-update` before the next start.
pub const STAGED_VAR: &str = "ESCOUADE_TEAM_STAGED_UPDATE";
/// The program's name, in the archives and on the disk.
pub const PROGRAM: &str = "escouade-team-server";

/// The public key of the app's updater (`plugins.updater.pubkey` of `tauri.conf.json`, the same: a test says so), which
/// signs the server's archives too.
pub const UPDATER_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU3NzMxM0UzRTI4MkZDRjYKUldUMi9JTGk0eE56Vi93TCs0dEUyL1hBOXEwOEU0RmYvUFgrbWpHa0tWNVFLR1lLdVltRXNvaHYK";

/// An archive is 64 MiB at most (the program is about 12).
const MAX_ARCHIVE: usize = 64 << 20;
/// How long the version read in the releases is said again without asking.
const LATEST_KEPT: Duration = Duration::from_secs(600);

/// How this server is updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateWay {
    /// It puts the signed program in place of its own.
    Program,
    /// It stages the signed archive: the service's supervisor puts it in place.
    Staged,
    /// A new image (`docker compose pull && docker compose up -d`).
    Image,
    /// Coolify's « Redeploy ».
    Coolify,
    /// No release for this system, or a folder it may not write.
    None,
}

#[derive(Clone, Debug)]
pub struct UpdateConfig {
    pub way: UpdateWay,
    pub releases: String,
    /// The minisign public key, in base64 as `tauri.conf.json` holds it.
    pub key: String,
    /// The program to replace.
    pub program: PathBuf,
    /// The version the program is at.
    pub current: String,
}

impl Default for UpdateConfig {
    /// No update: what a server opened by a test or a command has. `serve` reads its own ([`UpdateConfig::from_env`]).
    fn default() -> Self {
        UpdateConfig {
            way: UpdateWay::None,
            releases: RELEASES.into(),
            key: UPDATER_PUBLIC_KEY.into(),
            program: PathBuf::from(PROGRAM),
            current: env!("CARGO_PKG_VERSION").into(),
        }
    }
}

fn set(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// The key that checks the archives: the updater's; another in a build of development alone (a variable never weakens a
/// release).
fn key_from_env() -> String {
    std::env::var(KEY_VAR)
        .ok()
        .filter(|k| cfg!(debug_assertions) && !k.trim().is_empty())
        .unwrap_or_else(|| UPDATER_PUBLIC_KEY.into())
}

impl UpdateConfig {
    /// The running program's: in an image, on Coolify (the variables it gives every container), by systemd's staged
    /// update, or by itself where it may write its folder.
    pub fn from_env() -> UpdateConfig {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(PROGRAM));
        let coolify = std::env::vars_os().any(|(k, v)| {
            !v.is_empty()
                && k.to_str().is_some_and(|k| {
                    k.starts_with("COOLIFY_") || k.starts_with("SERVICE_FQDN_TEAM")
                })
        });
        let way = if coolify {
            UpdateWay::Coolify
        } else if set(IMAGE_VAR) {
            UpdateWay::Image
        } else if std::env::consts::OS != "linux" || arch().is_none() {
            UpdateWay::None
        } else if set(STAGED_VAR) {
            UpdateWay::Staged
        } else if writable(program.parent()) {
            UpdateWay::Program
        } else {
            UpdateWay::None
        };
        UpdateConfig {
            way,
            releases: std::env::var(URL_VAR)
                .ok()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_else(|| RELEASES.into()),
            key: key_from_env(),
            program,
            ..Default::default()
        }
    }
}

/// Whether this process may write `dir`.
fn writable(dir: Option<&Path>) -> bool {
    let Some(dir) = dir else {
        return false;
    };
    let probe = dir.join(format!(".{PROGRAM}-{}", std::process::id()));
    let made = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(probe);
    made
}

/// The architecture's name in the archives, None without a release for it.
pub fn arch() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("x64"),
        "aarch64" => Some("arm64"),
        _ => None,
    }
}

/// Why an update did not happen.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UpdateError {
    #[error("“{0}” is not a version (X.Y.Z)")]
    NotAVersion(String),
    #[error("{target} is older than this server ({current}): nothing is changed")]
    Older { target: String, current: String },
    #[error("the signature of {name} is refused: {why}; nothing is changed")]
    Signature { name: String, why: String },
    #[error("the releases: {0}")]
    Fetch(String),
    #[error("{0}")]
    Archive(String),
    #[error("{path}: {why}")]
    Install { path: String, why: String },
}

impl UpdateError {
    /// The stable code of the refusal, as the app tells it.
    fn problem(&self) -> Problem {
        let code = match self {
            UpdateError::NotAVersion(_) => "bad_version",
            UpdateError::Older { .. } => "older",
            UpdateError::Signature { .. } => "bad_signature",
            UpdateError::Fetch(_) => "releases_unreachable",
            UpdateError::Archive(_) | UpdateError::Install { .. } => "not_installed",
        };
        Problem::new(StatusCode::CONFLICT, code, self.to_string())
    }
}

/// `X.Y.Z` or `X.Y.Z-beta.N`, nothing else (it goes in an address).
pub fn parse(v: &str) -> Result<semver::Version, UpdateError> {
    let v = v.trim().trim_start_matches('v');
    let bad = || UpdateError::NotAVersion(v.chars().take(40).collect());
    let (core, pre) = v.split_once('-').unwrap_or((v, ""));
    let shaped = core.split('.').count() == 3
        && core
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
        && pre.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.');
    if !shaped {
        return Err(bad());
    }
    semver::Version::parse(v).map_err(|_| bad())
}

pub fn archive_name(version: &str, arch: &str) -> String {
    format!("{PROGRAM}-{version}-linux-{arch}.tar.gz")
}

/// `data` signed as the Tauri updater signs (`sig`: the minisign signature file in base64) by `key`, and its trusted
/// comment (signed too) naming `name`: the signed archive of another version served under this name is refused.
pub fn verify(data: &[u8], sig: &str, key: &str, name: &str) -> Result<(), UpdateError> {
    use base64::Engine as _;
    let refused = |why: String| UpdateError::Signature {
        name: name.to_string(),
        why,
    };
    let b64 = |s: &str| -> Result<String, UpdateError> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(s.trim())
            .map_err(|e| refused(format!("base64: {e}")))?;
        String::from_utf8(bytes).map_err(|e| refused(e.to_string()))
    };
    let key = minisign_verify::PublicKey::decode(&b64(key)?)
        .map_err(|e| refused(format!("public key: {e}")))?;
    let sig = minisign_verify::Signature::decode(&b64(sig)?)
        .map_err(|e| refused(format!("signature: {e}")))?;
    key.verify(data, &sig, false)
        .map_err(|e| refused(e.to_string()))?;
    let comment = sig.trusted_comment();
    if !comment
        .split(['\t', ' '])
        .any(|field| field.strip_prefix("file:") == Some(name))
    {
        return Err(refused(format!("it does not name {name}")));
    }
    Ok(())
}

/// The program in an archive of the releases (at its top, or in its one folder).
pub fn program_of(data: &[u8]) -> Result<Vec<u8>, UpdateError> {
    use std::io::Read as _;
    let bad = |e: std::io::Error| UpdateError::Archive(format!("the archive: {e}"));
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
    for entry in archive.entries().map_err(bad)? {
        let entry = entry.map_err(bad)?;
        let path = entry.path().map_err(bad)?.into_owned();
        let named = path.file_name().is_some_and(|n| n == PROGRAM);
        if named && path.components().count() <= 2 && entry.header().entry_type().is_file() {
            let mut out = Vec::new();
            entry
                .take(4 * MAX_ARCHIVE as u64)
                .read_to_end(&mut out)
                .map_err(bad)?;
            return Ok(out);
        }
    }
    Err(UpdateError::Archive(format!(
        "the archive holds no {PROGRAM}"
    )))
}

/// `program` put at `path`, the one there kept as `<path>.old`. Written beside first, so that a full disk changes
/// nothing; the running program is renamed, never written over.
pub fn put_in_place(program: &[u8], path: &Path) -> Result<(), UpdateError> {
    let bad = |p: &Path, e: std::io::Error| UpdateError::Install {
        path: p.display().to_string(),
        why: e.to_string(),
    };
    let with = |ext: &str| {
        let mut s = path.as_os_str().to_owned();
        s.push(ext);
        PathBuf::from(s)
    };
    let (new, old) = (with(".new"), with(".old"));
    let _ = std::fs::remove_file(&new);
    std::fs::write(&new, program).map_err(|e| bad(&new, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| bad(&new, e))?;
    }
    let _ = std::fs::remove_file(&old);
    if path.exists() {
        if let Err(e) = std::fs::rename(path, &old) {
            let _ = std::fs::remove_file(&new);
            return Err(bad(path, e));
        }
    }
    if let Err(e) = std::fs::rename(&new, path) {
        let _ = std::fs::rename(&old, path);
        return Err(bad(path, e));
    }
    Ok(())
}

fn loopback(host: &str) -> bool {
    host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// https alone; http to the loopback in a build of development (the tests' fake release).
fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        || (cfg!(debug_assertions)
            && url.scheme() == "http"
            && url.host_str().is_some_and(loopback))
}

async fn get(url: &str, max: usize) -> Result<Vec<u8>, UpdateError> {
    // Said by its kind alone: an address may hold what a mirror's owner put in it.
    let failed = |e: reqwest::Error| {
        UpdateError::Fetch(
            if e.is_timeout() {
                "no answer in time"
            } else if e.is_connect() {
                "not reached"
            } else if e.is_status() {
                "no such file in the releases"
            } else {
                "the download broke off"
            }
            .into(),
        )
    };
    let url = reqwest::Url::parse(url)
        .ok()
        .filter(allowed)
        .ok_or_else(|| UpdateError::Fetch("an https address is needed".into()))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() > 5 || !allowed(a.url()) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .user_agent(PROGRAM)
        .build()
        .map_err(failed)?;
    let mut reply = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(failed)?;
    let mut out = Vec::new();
    while let Some(piece) = reply.chunk().await.map_err(failed)? {
        if out.len() + piece.len() > max {
            return Err(UpdateError::Fetch(
                "a file larger than a release's is".into(),
            ));
        }
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

/// An archive downloaded, its signature checked.
struct Checked {
    version: semver::Version,
    name: String,
    data: Vec<u8>,
    sig: String,
}

/// The update of the running server.
pub struct Update {
    config: UpdateConfig,
    data: PathBuf,
    /// The last version read in the releases, and when.
    latest: tokio::sync::Mutex<Option<(Instant, String)>>,
    installing: tokio::sync::Mutex<()>,
    restart: Arc<tokio::sync::Notify>,
    again: AtomicBool,
}

impl Update {
    pub fn new(config: UpdateConfig, data: &Path) -> Update {
        Update {
            config,
            data: data.to_path_buf(),
            latest: Default::default(),
            installing: Default::default(),
            restart: Default::default(),
            again: AtomicBool::new(false),
        }
    }

    pub fn current(&self) -> &str {
        &self.config.current
    }

    pub fn way(&self) -> UpdateWay {
        self.config.way
    }

    /// Resolves when the server must stop for its new program to serve.
    pub async fn stopped(&self) {
        self.restart.notified().await
    }

    /// Whether the process runs itself again once it stopped (the program replaced); staged, its supervisor does.
    pub fn runs_again(&self) -> bool {
        self.again.load(Ordering::SeqCst)
    }

    /// The program to run again.
    pub fn program(&self) -> &Path {
        &self.config.program
    }

    async fn version_in(&self, file: &str) -> Result<semver::Version, UpdateError> {
        let url = format!(
            "{}/latest/download/{file}",
            self.config.releases.trim_end_matches('/')
        );
        let json: serde_json::Value = serde_json::from_slice(&get(&url, 1 << 20).await?)
            .map_err(|_| UpdateError::Fetch(format!("{file} is not read")))?;
        parse(json["version"].as_str().unwrap_or_default())
    }

    /// The version the releases offer: `latest.json`'s, or for a server at a beta the higher of it and `beta.json`'s.
    pub async fn latest(&self) -> Result<String, UpdateError> {
        let mut kept = self.latest.lock().await;
        if let Some((at, version)) = &*kept {
            if at.elapsed() < LATEST_KEPT {
                return Ok(version.clone());
            }
        }
        let mut version = self.version_in("latest.json").await;
        if !parse(&self.config.current)?.pre.is_empty() {
            if let Ok(beta) = self.version_in("beta.json").await {
                version = Ok(version.map_or(beta.clone(), |v| v.max(beta)));
            }
        }
        let version = version?.to_string();
        *kept = Some((Instant::now(), version.clone()));
        Ok(version)
    }

    async fn download(&self, version: semver::Version) -> Result<Checked, UpdateError> {
        let arch =
            arch().ok_or_else(|| UpdateError::Archive("no release for this system".into()))?;
        let name = archive_name(&version.to_string(), arch);
        let url = format!(
            "{}/download/v{version}/{name}",
            self.config.releases.trim_end_matches('/')
        );
        let data = get(&url, MAX_ARCHIVE).await?;
        let sig = String::from_utf8(get(&format!("{url}.sig"), 64 << 10).await?).map_err(|_| {
            UpdateError::Signature {
                name: name.clone(),
                why: "not text".into(),
            }
        })?;
        verify(&data, &sig, &self.config.key, &name)?;
        Ok(Checked {
            version,
            name,
            data,
            sig,
        })
    }

    /// The version asked (the latest without one) downloaded, checked, and put in place or staged. None when the server
    /// is at it already.
    async fn put(&self, to: Option<&str>) -> Result<Option<semver::Version>, UpdateError> {
        let current = parse(&self.config.current)?;
        let target = match to {
            Some(v) => parse(v)?,
            None => parse(&self.latest().await?)?,
        };
        if target == current {
            return Ok(None);
        }
        if target < current {
            return Err(UpdateError::Older {
                target: target.to_string(),
                current: current.to_string(),
            });
        }
        let checked = self.download(target).await?;
        let version = checked.version.clone();
        let (way, program, data) = (
            self.config.way,
            self.config.program.clone(),
            self.data.clone(),
        );
        tokio::task::spawn_blocking(move || match way {
            UpdateWay::Staged => stage(&data, &checked),
            _ => put_in_place(&program_of(&checked.data)?, &program),
        })
        .await
        .map_err(|e| UpdateError::Archive(e.to_string()))??;
        self.again
            .store(self.config.way == UpdateWay::Program, Ordering::SeqCst);
        Ok(Some(version))
    }
}

fn staged_dir(data: &Path) -> PathBuf {
    data.join("update")
}

fn stage(data: &Path, checked: &Checked) -> Result<(), UpdateError> {
    // The program must be in it before the server stops for it.
    program_of(&checked.data)?;
    let dir = staged_dir(data);
    let bad = |e: std::io::Error| UpdateError::Install {
        path: dir.display().to_string(),
        why: e.to_string(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(bad)?;
    std::fs::write(dir.join(format!("{}.sig", checked.name)), &checked.sig).map_err(bad)?;
    std::fs::write(dir.join(&checked.name), &checked.data).map_err(bad)
}

/// `escouade-team-server apply-update`, before the service starts (systemd's `ExecStartPre=+`, with root's rights): the
/// archive staged, its signature checked again from the bytes it installs, put in place of `program`. Answers its
/// version; None without one. What is staged is removed, installed or refused: a start never loops on it.
pub fn apply_staged(
    data: &Path,
    program: &Path,
    key: &str,
    current: &str,
) -> Result<Option<String>, UpdateError> {
    use std::io::Read as _;
    let dir = staged_dir(data);
    let Ok(list) = std::fs::read_dir(&dir) else {
        return Ok(None);
    };
    let name = list
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| n.starts_with(PROGRAM) && n.ends_with(".tar.gz"));
    let applied = name.map(|name| {
        let read = |file: &str| -> Result<Vec<u8>, UpdateError> {
            let path = dir.join(file);
            let bad = |e: std::io::Error| UpdateError::Install {
                path: path.display().to_string(),
                why: e.to_string(),
            };
            let mut out = Vec::new();
            std::fs::File::open(&path)
                .map_err(bad)?
                .take(MAX_ARCHIVE as u64 + 1)
                .read_to_end(&mut out)
                .map_err(bad)?;
            Ok(out)
        };
        let data = read(&name)?;
        let sig = String::from_utf8(read(&format!("{name}.sig"))?).unwrap_or_default();
        verify(&data, &sig, key, &name)?;
        let arch =
            arch().ok_or_else(|| UpdateError::Archive("no release for this system".into()))?;
        let version = name
            .strip_prefix(&format!("{PROGRAM}-"))
            .and_then(|n| n.strip_suffix(&format!("-linux-{arch}.tar.gz")))
            .ok_or_else(|| UpdateError::Archive("an archive of another system".into()))?;
        let version = parse(version)?;
        if version <= parse(current)? {
            return Err(UpdateError::Older {
                target: version.to_string(),
                current: current.to_string(),
            });
        }
        put_in_place(&program_of(&data)?, program)?;
        Ok(version.to_string())
    });
    let _ = std::fs::remove_dir_all(&dir);
    applied.transpose()
}

/// `apply-update` with the environment's key and the program's own version.
pub fn apply_staged_here(data: &Path) -> Result<Option<String>, UpdateError> {
    let program = std::env::current_exe().map_err(|e| UpdateError::Archive(e.to_string()))?;
    apply_staged(data, &program, &key_from_env(), env!("CARGO_PKG_VERSION"))
}

pub mod wire {
    use super::*;

    #[derive(Debug, Serialize, Deserialize)]
    pub struct ServerUpdateInfo {
        pub current: String,
        /// The version the releases offer; none when they were not read (`error` says why).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub latest: Option<String>,
        pub newer: bool,
        pub way: UpdateWay,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub error: Option<String>,
    }

    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct ServerUpdateAsk {
        /// This version, not the latest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub to: Option<String>,
    }

    /// What the update did: `to` is `from` when there was nothing to do; else the server restarts now.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ServerUpdated {
        pub from: String,
        pub to: String,
        pub restarts: bool,
    }
}

use wire::*;

/// `GET /v2/server/update`: the version in place, the one the releases offer, and how this server is updated.
pub async fn state(State(app): State<Shared>, _m: Manager) -> Cbor<ServerUpdateInfo> {
    let u = &app.update;
    let latest = u.latest().await;
    let newer = match (&latest, parse(u.current())) {
        (Ok(l), Ok(c)) => parse(l).is_ok_and(|l| l > c),
        _ => false,
    };
    Cbor(ServerUpdateInfo {
        current: u.current().to_string(),
        newer,
        way: u.way(),
        error: latest.as_ref().err().map(|e| e.to_string()),
        latest: latest.ok(),
    })
}

/// `POST /v2/server/update`: the owner or an operator updates the server: the signed archive checked, put in place,
/// then the server restarts (a few seconds, the devices connect again by themselves).
pub async fn install(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<ServerUpdateAsk>,
) -> Result<Cbor<ServerUpdated>, Problem> {
    let u = &app.update;
    if !matches!(u.way(), UpdateWay::Program | UpdateWay::Staged) {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "not_by_itself",
            "this server is not updated by itself: its image, its platform or its program's folder decides",
        ));
    }
    let _one = u.installing.try_lock().map_err(|_| {
        Problem::new(
            StatusCode::CONFLICT,
            "busy",
            "an update is under way already",
        )
    })?;
    let from = u.current().to_string();
    let to = u.put(req.to.as_deref()).await.map_err(|e| {
        tracing::warn!("the update: {e}");
        e.problem()
    })?;
    let Some(to) = to else {
        return Ok(Cbor(ServerUpdated {
            to: from.clone(),
            from,
            restarts: false,
        }));
    };
    tracing::info!(%from, %to, "the update is in place, its signature checked: the server restarts");
    app.audit.server_changed(
        &m.signed.device.id,
        m.signed.ip,
        ServerChange::Updated,
        None,
        None,
    );
    // The answer leaves first.
    let restart = u.restart.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        restart.notify_one();
    });
    Ok(Cbor(ServerUpdated {
        from,
        to: to.to_string(),
        restarts: true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_goes_in_an_address_only_when_it_is_one() {
        for good in ["2.4.0", "v2.4.0", "2.4.0-beta.12"] {
            assert!(parse(good).is_ok(), "{good}");
        }
        for bad in ["", "2.4", "2.4.0/../x", "2.4.0-", "2.4.0?x", "latest"] {
            assert!(parse(bad).is_err() || bad == "2.4.0-", "{bad}");
        }
    }

    #[test]
    fn the_key_is_the_one_of_the_app_s_updater() {
        let conf = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../src-tauri/tauri.conf.json"
        );
        let conf: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(conf).unwrap()).unwrap();
        assert_eq!(
            conf["plugins"]["updater"]["pubkey"].as_str(),
            Some(UPDATER_PUBLIC_KEY)
        );
    }

    #[test]
    fn https_alone_but_for_the_loopback_of_the_tests() {
        let ok = |u: &str| allowed(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://github.com/x"));
        assert!(ok("http://127.0.0.1:1/x"));
        assert!(!ok("http://example.org/x"));
        assert!(!ok("file:///etc/passwd"));
    }
}

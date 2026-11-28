//! The update of the connector (RP-6, § 4.7, R10): **by hand by default**, the IT decides; automatic on demand.
//!
//! - `escouade-connector update [--to X.Y.Z] [--check]`: the version of `escouade-connector.json` (the release's, at
//!   `…/releases/latest/download/escouade-connector.json`), or the one named; never an older one than the program's
//!   (a mirror or a changed file serving an old signed version). The file of this system
//!   (`escouade-connector-<version>-linux-<x64|arm64>.tar.gz`, `…-windows-x64.exe`, `…-macos-<arch>.tar.gz`) and its
//!   signature (`.sig`: the Tauri updater's, minisign in base64, by the key of the app's updater, as escouade-server's)
//!   downloaded; the signature checked before anything is touched, its trusted comment naming that very file (the
//!   signed file of another version served under this one's name is refused). Then the program put in place of the
//!   running one, the old one kept as `escouade-connector.old`, and the service started again (systemd, the Windows
//!   service).
//! - `auto_update = true` in `connector.toml`: the service reads `escouade-connector.json` once a day (the first time
//!   10 minutes after its start); a newer version is downloaded, checked and **staged** in its state folder
//!   (`update/`), then the service stops **once no stream is open** (an agent's `git clone` is never cut by an update),
//!   to be started again by its supervisor on the new program: under systemd, `ExecStartPre=+escouade-connector
//!   apply-update` (with the rights of root, out of the sandbox) checks the staged file's signature again and puts it
//!   in place; under Windows, the service puts it in place itself (its program's folder is LocalService's to write,
//!   `install` gives it).
//!
//! No other connection than these, through the company's proxy ([`crate::fetch`]); in the image
//! (`ESCOUADE_CONNECTOR_IMAGE`), nothing: a new image is the update.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::fetch::{Fetch, Way};

/// The releases of Escouade.
pub const RELEASES: &str = "https://github.com/guillaume-gagnaire/escouade/releases";
/// Another address of the releases (a mirror, the tests' fake release): the signature is checked all the same.
pub const URL_VAR: &str = "ESCOUADE_CONNECTOR_UPDATE_URL";
/// In a build of development only, another public key (the tests sign with a key of their own).
pub const KEY_VAR: &str = "ESCOUADE_CONNECTOR_UPDATE_PUBKEY";
/// In a build of development only, the automatic update's period in seconds (the tests'; once a day otherwise).
pub const EVERY_VAR: &str = "ESCOUADE_CONNECTOR_UPDATE_EVERY";
/// Set in the image: the update is a new image.
pub const IMAGE_VAR: &str = "ESCOUADE_CONNECTOR_IMAGE";
/// The connector's own `latest.json`, beside the app's in each release.
pub const LATEST: &str = "escouade-connector.json";
/// The program's name, in the files of the releases and on the disk.
pub const PROGRAM: &str = "escouade-connector";
/// The folder of the state where the automatic update stages a file.
pub const STAGED: &str = "update";
/// The note of the version the service stopped for, in the state folder.
pub const TRIED: &str = "update-tried";
/// Once a day.
pub const EVERY: Duration = Duration::from_secs(24 * 3600);
/// The first look, after the service's start.
pub const FIRST_AFTER: Duration = Duration::from_secs(10 * 60);

/// The public key of the app's updater (`plugins.updater.pubkey` of `tauri.conf.json`, the same: a test says so), which
/// signs the connector's files too.
pub const UPDATER_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU3NzMxM0UzRTI4MkZDRjYKUldUMi9JTGk0eE56Vi93TCs0dEUyL1hBOXEwOEU0RmYvUFgrbWpHa0tWNVFLR1lLdVltRXNvaHYK";

/// Why an update did not happen.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UpdateError {
    #[error("“{0}” is not a version (X.Y.Z)")]
    NotAVersion(String),
    #[error("{target} is older than this program ({current}): nothing is changed")]
    Older { target: String, current: String },
    #[error("the signature of {name} is refused: {why}; nothing is changed")]
    Signature { name: String, why: String },
    #[error("{0}")]
    Fetch(String),
    #[error("{0}")]
    Archive(String),
    #[error("{path}: {why}")]
    Install { path: String, why: String },
    #[error(
        "in the image, a new image is the update (docker compose pull && docker compose up -d)"
    )]
    Image,
    #[error("no release of the connector for this system ({0})")]
    NoPlatform(String),
}

/// The system a file of the releases is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    /// `linux`, `windows`, `macos`.
    pub os: &'static str,
    /// `x64`, `arm64`.
    pub arch: &'static str,
}

impl Platform {
    /// This program's.
    pub fn this() -> Result<Platform, UpdateError> {
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x64",
            "aarch64" => "arm64",
            other => return Err(UpdateError::NoPlatform(other.to_string())),
        };
        let os = match std::env::consts::OS {
            "linux" => "linux",
            "windows" if arch == "x64" => "windows",
            "macos" => "macos",
            other => return Err(UpdateError::NoPlatform(format!("{other} {arch}"))),
        };
        Ok(Platform { os, arch })
    }

    /// `escouade-connector-<version>-<os>-<arch>.tar.gz`, or `.exe` under Windows.
    pub fn file_name(&self, version: &str) -> String {
        let ext = if self.os == "windows" {
            "exe"
        } else {
            "tar.gz"
        };
        format!("{PROGRAM}-{version}-{}-{}.{ext}", self.os, self.arch)
    }

    /// The version a file's name says, when it is this system's.
    pub fn version_in(&self, name: &str) -> Option<String> {
        let ext = if self.os == "windows" {
            ".exe"
        } else {
            ".tar.gz"
        };
        let v = name
            .strip_prefix(&format!("{PROGRAM}-"))?
            .strip_suffix(ext)?
            .strip_suffix(&format!("-{}-{}", self.os, self.arch))?;
        parse(v).ok().map(|v| v.to_string())
    }
}

/// `X.Y.Z` or `X.Y.Z-beta.N`, nothing else (it goes in an address).
pub fn parse(v: &str) -> Result<semver::Version, UpdateError> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = v.split_once('-').unwrap_or((v, ""));
    let parts: Vec<&str> = core.split('.').collect();
    let shaped = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        && pre.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    if !shaped {
        return Err(UpdateError::NotAVersion(v.to_string()));
    }
    semver::Version::parse(v).map_err(|_| UpdateError::NotAVersion(v.to_string()))
}

/// The version an update aims at, the program being at `current`: `to`, else `latest`. `None` when it is the
/// program's own (nothing to do); an older one is refused, named or published.
pub fn target_of(
    current: &str,
    to: Option<&str>,
    latest: Option<&str>,
) -> Result<Option<String>, UpdateError> {
    let current_v = parse(current)?;
    let target = match to.or(latest) {
        Some(v) => parse(v)?,
        None => return Err(UpdateError::Fetch(format!("{LATEST}: no version"))),
    };
    if target < current_v {
        return Err(UpdateError::Older {
            target: target.to_string(),
            current: current.to_string(),
        });
    }
    Ok((target != current_v).then(|| target.to_string()))
}

/// `data` signed as the Tauri updater signs (`sig`: the minisign signature file in base64) by `key` (the minisign
/// public key file in base64, as `tauri.conf.json` holds it), and its trusted comment (signed too) naming `name`
/// (`file:<name>`, as the Tauri signer writes it).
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
        return Err(refused(format!("it does not name {name} (“{comment}”)")));
    }
    Ok(())
}

/// The program in a file of the releases: the `.exe` itself, or `escouade-connector` in the archive (at its top or in
/// its one folder).
pub fn program_of(data: &[u8], name: &str) -> Result<Vec<u8>, UpdateError> {
    if name.ends_with(".exe") {
        return Ok(data.to_vec());
    }
    let bad = |e: std::io::Error| UpdateError::Archive(format!("{name}: {e}"));
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
    for entry in archive.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        let path = entry.path().map_err(bad)?.into_owned();
        let parts: Vec<_> = path.components().collect();
        let named = path.file_name().is_some_and(|n| n == PROGRAM);
        if named && parts.len() <= 2 && entry.header().entry_type().is_file() {
            let mut out = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut out).map_err(bad)?;
            return Ok(out);
        }
    }
    Err(UpdateError::Archive(format!("{name} holds no {PROGRAM}")))
}

/// `program` put at `path`, the one there kept as `<path>.old` (the one before it removed). Answers the `.old`. The
/// new program is written beside first (`<path>.new`), so a disk that is full changes nothing; a running program is
/// renamed, never written over (Linux runs on from the file it opened; Windows lets a running `.exe` be renamed).
pub fn put_in_place(program: &[u8], path: &Path) -> Result<PathBuf, UpdateError> {
    let bad = |p: &Path, e: std::io::Error| UpdateError::Install {
        path: p.display().to_string(),
        why: e.to_string(),
    };
    let with = |ext: &str| {
        let mut s = path.as_os_str().to_owned();
        s.push(ext);
        PathBuf::from(s)
    };
    let new = with(".new");
    let old = with(".old");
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
    Ok(old)
}

/// The key that checks the files: the updater's; another in a build of development when `ESCOUADE_CONNECTOR_UPDATE_PUBKEY`
/// gives one (never in a release: a variable never weakens it).
pub fn key() -> String {
    if cfg!(debug_assertions) {
        if let Ok(k) = std::env::var(KEY_VAR) {
            if !k.trim().is_empty() {
                return k;
            }
        }
    }
    UPDATER_PUBLIC_KEY.to_string()
}

/// The releases' address: `ESCOUADE_CONNECTOR_UPDATE_URL`, else GitHub's.
pub fn base() -> String {
    std::env::var(URL_VAR)
        .ok()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| RELEASES.to_string())
}

/// Whether this program runs in the image.
pub fn in_image() -> bool {
    std::env::var_os(IMAGE_VAR).is_some_and(|v| !v.is_empty() && v != "0")
}

/// The releases, as an update reads them.
#[derive(Clone)]
pub struct Release {
    pub fetch: Arc<dyn Fetch>,
    pub base: String,
    pub key: String,
    pub platform: Platform,
}

/// A file of the releases, downloaded and its signature checked.
pub struct Checked {
    pub version: String,
    pub name: String,
    pub data: Vec<u8>,
    pub sig: String,
}

impl Release {
    fn url(&self, tail: &str) -> String {
        format!("{}/{tail}", self.base.trim_end_matches('/'))
    }

    /// The version of `escouade-connector.json`.
    pub async fn latest(&self, way: &Way) -> Result<String, UpdateError> {
        let url = self.url(&format!("latest/download/{LATEST}"));
        let bytes = self
            .fetch
            .get(way, &url)
            .await
            .map_err(UpdateError::Fetch)?;
        let json: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| UpdateError::Fetch(format!("{LATEST}: {e}")))?;
        json["version"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| UpdateError::Fetch(format!("{LATEST}: no version")))
    }

    /// The file of `version` for this system and its signature, downloaded and checked.
    pub async fn download(&self, way: &Way, version: &str) -> Result<Checked, UpdateError> {
        let name = self.platform.file_name(version);
        let url = self.url(&format!("download/v{version}/{name}"));
        let data = self
            .fetch
            .get(way, &url)
            .await
            .map_err(UpdateError::Fetch)?;
        let sig = self
            .fetch
            .get(way, &format!("{url}.sig"))
            .await
            .map_err(UpdateError::Fetch)?;
        let sig = String::from_utf8(sig).map_err(|_| UpdateError::Signature {
            name: name.clone(),
            why: "not text".into(),
        })?;
        verify(&data, &sig, &self.key, &name)?;
        Ok(Checked {
            version: version.to_string(),
            name,
            data,
            sig,
        })
    }
}

/// What `update` was asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// `--to`: this version, not the latest.
    pub to: Option<String>,
    /// `--check`: says what it would do, does nothing.
    pub check: bool,
}

/// What `update` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    UpToDate(String),
    Available {
        current: String,
        target: String,
    },
    Installed {
        from: String,
        to: String,
        old: PathBuf,
    },
}

/// `escouade-connector update`: the program at `program` (the running one) put at the version asked, checked.
pub async fn update(
    release: &Release,
    way: &Way,
    current: &str,
    asked: &Asked,
    program: &Path,
) -> Result<Done, UpdateError> {
    if in_image() {
        return Err(UpdateError::Image);
    }
    let latest = match &asked.to {
        Some(_) => None,
        None => Some(release.latest(way).await?),
    };
    let Some(target) = target_of(current, asked.to.as_deref(), latest.as_deref())? else {
        return Ok(Done::UpToDate(current.to_string()));
    };
    if asked.check {
        return Ok(Done::Available {
            current: current.to_string(),
            target,
        });
    }
    let checked = release.download(way, &target).await?;
    let new = program_of(&checked.data, &checked.name)?;
    let old = put_in_place(&new, program)?;
    Ok(Done::Installed {
        from: current.to_string(),
        to: target,
        old,
    })
}

/// The folder where the automatic update stages its file.
pub fn staged_dir(state: &Path) -> PathBuf {
    state.join(STAGED)
}

/// A checked file kept in `update/` of the state, with its signature, for [`apply_staged`].
pub fn stage(state: &Path, checked: &Checked) -> Result<PathBuf, UpdateError> {
    let dir = staged_dir(state);
    let bad = |p: &Path, e: std::io::Error| UpdateError::Install {
        path: p.display().to_string(),
        why: e.to_string(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| bad(&dir, e))?;
    let file = dir.join(&checked.name);
    std::fs::write(&file, &checked.data).map_err(|e| bad(&file, e))?;
    let sig = dir.join(format!("{}.sig", checked.name));
    std::fs::write(&sig, &checked.sig).map_err(|e| bad(&sig, e))?;
    Ok(file)
}

/// What [`apply_staged`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    /// Nothing staged.
    Nothing,
    /// The staged version put in place, the old program kept.
    Installed { to: String, old: PathBuf },
    /// Refused (its signature, an older version, another system's): the staged files removed, nothing changed.
    Refused(String),
    /// Not put in place, kept for one who may (the sandboxed service leaves it to systemd's `ExecStartPre=+`).
    Kept(String),
}

/// The staged file put in place of `program` (the one running, at `current`): its signature checked **again**, by
/// `key` (the state folder is the service's to write: what is there is believed for nothing), its version (said by
/// its name, which the signature covers) newer than `current`. Never fails the start of a service: the outcome says.
pub fn apply_staged(
    state: &Path,
    key: &str,
    platform: Platform,
    current: &str,
    program: &Path,
) -> Applied {
    let dir = staged_dir(state);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Applied::Nothing;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| !n.ends_with(".sig"))
        .collect();
    let refuse = |why: String| {
        let _ = std::fs::remove_dir_all(&dir);
        Applied::Refused(why)
    };
    let [name] = &names[..] else {
        return refuse(format!(
            "{} holds {} files, not one",
            dir.display(),
            names.len()
        ));
    };
    let Some(version) = platform.version_in(name) else {
        return refuse(format!("{name} is not a file of this system"));
    };
    let (Ok(data), Ok(sig)) = (
        std::fs::read(dir.join(name)),
        std::fs::read_to_string(dir.join(format!("{name}.sig"))),
    ) else {
        return refuse(format!("{name} or its signature does not read"));
    };
    if let Err(e) = verify(&data, &sig, key, name) {
        return refuse(e.to_string());
    }
    match target_of(current, Some(&version), None) {
        Ok(Some(_)) => {}
        Ok(None) => return refuse(format!("{version} is this program's version already")),
        Err(e) => return refuse(e.to_string()),
    }
    let new = match program_of(&data, name) {
        Ok(p) => p,
        Err(e) => return refuse(e.to_string()),
    };
    match put_in_place(&new, program) {
        Ok(old) => {
            let _ = std::fs::remove_dir_all(&dir);
            Applied::Installed { to: version, old }
        }
        Err(e) => Applied::Kept(e.to_string()),
    }
}

/// The automatic update of a running service (`auto_update = true`).
pub struct Auto {
    pub release: Release,
    /// Where it stages (the state folder).
    pub state: PathBuf,
    pub first_after: Duration,
    pub every: Duration,
    /// The version staged, once the service stopped for it.
    restart: Mutex<Option<String>>,
    /// A version that did not take ([`Auto::after_start`]).
    skip: Mutex<Option<String>>,
}

impl Auto {
    pub fn new(release: Release, state: PathBuf) -> Auto {
        let every = if cfg!(debug_assertions) {
            std::env::var(EVERY_VAR)
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|s| *s > 0)
                .map(Duration::from_secs)
        } else {
            None
        };
        Auto {
            release,
            state,
            first_after: every.unwrap_or(FIRST_AFTER),
            every: every.unwrap_or(EVERY),
            restart: Mutex::new(None),
            skip: Mutex::new(None),
        }
    }

    pub fn with_periods(mut self, first_after: Duration, every: Duration) -> Auto {
        self.first_after = first_after;
        self.every = every;
        self
    }

    /// The version the service stopped for, to start again on it.
    pub fn restart_for(&self) -> Option<String> {
        self.restart.lock().unwrap().clone()
    }

    /// The service stops for `version`: noted in the state (`update-tried`), so its next start says whether it took.
    pub(crate) fn set_restart(&self, version: String) {
        let _ = std::fs::write(self.state.join(TRIED), &version);
        *self.restart.lock().unwrap() = Some(version);
    }

    /// At the start: the version the service stopped for last, and whether this program is at it now (`true`: it took,
    /// the note removed). One that did not take (the supervisor did not put it in place, or the program says another
    /// version) is never staged again by itself: a loop of restarts is worse than an old connector, which `update`
    /// still sets right.
    pub fn after_start(&self, current: &str) -> Option<(String, bool)> {
        let tried = std::fs::read_to_string(self.state.join(TRIED)).ok()?;
        let tried = tried.trim().to_string();
        let took = matches!((parse(current), parse(&tried)), (Ok(c), Ok(t)) if c >= t);
        if took {
            let _ = std::fs::remove_file(self.state.join(TRIED));
        } else {
            *self.skip.lock().unwrap() = Some(tried.clone());
        }
        Some((tried, took))
    }

    /// A version that did not take, never staged again by the automatic update.
    pub fn skipped(&self) -> Option<String> {
        self.skip.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Platform = Platform {
        os: "linux",
        arch: "x64",
    };

    #[test]
    fn the_names_of_the_files() {
        assert_eq!(
            LINUX.file_name("2.3.0"),
            "escouade-connector-2.3.0-linux-x64.tar.gz"
        );
        let win = Platform {
            os: "windows",
            arch: "x64",
        };
        assert_eq!(
            win.file_name("2.3.0-beta.2"),
            "escouade-connector-2.3.0-beta.2-windows-x64.exe"
        );
        assert_eq!(
            LINUX.version_in("escouade-connector-2.3.1-linux-x64.tar.gz"),
            Some("2.3.1".into())
        );
        assert_eq!(
            LINUX.version_in("escouade-connector-2.3.1-linux-arm64.tar.gz"),
            None
        );
        assert_eq!(win.version_in("escouade-connector-x-windows-x64.exe"), None);
    }

    #[test]
    fn an_older_version_is_refused() {
        assert_eq!(
            target_of("2.3.0", None, Some("2.3.1")),
            Ok(Some("2.3.1".into()))
        );
        assert_eq!(target_of("2.3.0", None, Some("2.3.0")), Ok(None));
        assert!(matches!(
            target_of("2.3.0", None, Some("2.2.9")),
            Err(UpdateError::Older { .. })
        ));
        assert!(matches!(
            target_of("2.3.0", Some("2.2.0"), Some("2.4.0")),
            Err(UpdateError::Older { .. })
        ));
        assert_eq!(
            target_of("2.3.0-beta.1", Some("2.3.0"), None),
            Ok(Some("2.3.0".into()))
        );
        assert!(matches!(
            target_of("2.3.0", Some("2.3.0/../x"), None),
            Err(UpdateError::NotAVersion(_))
        ));
    }

    #[test]
    fn the_old_program_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(PROGRAM);
        std::fs::write(&p, b"one").unwrap();
        let old = put_in_place(b"two", &p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read(&old).unwrap(), b"one");
        assert_eq!(old, dir.path().join(format!("{PROGRAM}.old")));
        put_in_place(b"three", &p).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"two");
        assert!(!dir.path().join(format!("{PROGRAM}.new")).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
    }

    #[test]
    fn the_key_is_the_apps_updaters() {
        let conf = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/tauri.conf.json"),
        )
        .unwrap();
        let conf: serde_json::Value = serde_json::from_str(&conf).unwrap();
        assert_eq!(conf["plugins"]["updater"]["pubkey"], UPDATER_PUBLIC_KEY);
    }
}

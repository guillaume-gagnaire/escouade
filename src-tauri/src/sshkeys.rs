//! Réglages de l'espace › Clés SSH (ESC-4): the SSH keys of the machine the core runs on (`~/.ssh`, `/data/.ssh` in
//! the image), its known hosts and Escouade's own block of `~/.ssh/config`, without a terminal.
//!
//! - **The keys**: listed by their public half (`<name>.pub`), generated here (ed25519, no passphrase: a server runs
//!   alone) or imported (a private key pasted by a computer, written `0600`, one under a passphrase refused). **A
//!   private key never leaves this module**: nothing returns it, nothing reads it back once written, the journal never
//!   holds it.
//! - **The known hosts**: a host's keys read first (`ssh-keyscan`, or through the gate for a host of a private
//!   network) and shown by their fingerprint, with the ones GitHub and GitLab publish; written only once accepted,
//!   exactly as they were shown (a scan is kept by its id). Never accepted silently.
//! - **The config by host**: a form, written in a block of Escouade's between two markers; the user's own lines are
//!   never touched. A host of a private network may go through the gate (`ProxyCommand <escouade-server> via %h %p`).
//! - **« Tester »**: `ssh -v -T` to a host, its result said simply; a refusal says why (ESC-10): no key offered (ssh
//!   offers its default names alone, `id_ed25519`…, or the one a host of the config names), or a key offered and
//!   refused by the host, with its fingerprint.
//! - **« Utiliser pour… »** (ESC-10): a key of another name linked to a host in a gesture, a host of the block written.
//!
//! Every gesture is a computer's alone (`remoteapi/list.rs`, checked again by the commands) and goes in the journal
//! `ssh-keys.jsonl` of the data: when, who, what, never a key.

use base64::Engine as _;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const B64_NO_PAD: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD_NO_PAD;

/// The names `ssh` offers to every host by itself, when no config names a key (`IdentityFile`).
pub const DEFAULT_NAMES: &[&str] = &[
    "id_rsa",
    "id_ecdsa",
    "id_ecdsa_sk",
    "id_ed25519",
    "id_ed25519_sk",
    "id_xmss",
    "id_dsa",
];

/// The name a generated key takes while it is free: one ssh offers by itself.
pub const DEFAULT_NAME: &str = "id_ed25519";

/// Whether ssh offers a key of `name` to every host by itself.
pub fn offered_by_default(name: &str) -> bool {
    DEFAULT_NAMES.contains(&name)
}

/// The name « Générer une clé » proposes: `id_ed25519` while it is free (ssh then offers it everywhere), else
/// `escouade`, `escouade-2`… (a key a host of the config must name).
pub fn suggested_name(keys: &[Key]) -> String {
    let taken = |n: &str| keys.iter().any(|k| k.name == n);
    if !taken(DEFAULT_NAME) {
        return DEFAULT_NAME.to_string();
    }
    let mut n = "escouade".to_string();
    let mut i = 2;
    while taken(&n) {
        n = format!("escouade-{i}");
        i += 1;
    }
    n
}

/// The marks of Escouade's block in `~/.ssh/config`.
pub const BLOCK_START: &str = "# >>> Escouade: written by Settings › SSH keys, do not edit by hand";
pub const BLOCK_END: &str = "# <<< Escouade";

/// The most a pasted private key may weigh.
const MAX_KEY: usize = 32 * 1024;
/// How long a scan waits to be accepted.
const SCAN_KEPT: Duration = Duration::from_secs(15 * 60);
/// How long `ssh -T` and `ssh-keyscan` may take.
const RUN_LIMIT: Duration = Duration::from_secs(25);

/// Why a gesture was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A name that is no file name of `~/.ssh`.
    BadName,
    /// A key of that name is there already.
    Exists(String),
    /// No key of that name.
    Missing(String),
    /// A private key under a passphrase.
    Encrypted,
    /// Not a private key.
    NotAKey,
    /// The key is named by hosts of the config.
    InUse(Vec<String>),
    /// A field of the form that cannot be written.
    Invalid(String),
    /// A scan unknown, or too old.
    NoScan,
    /// The host gave no key.
    NoHostKey(String),
    /// A program that did not run (`ssh-keyscan`, `ssh`, `ssh-keygen`).
    Tool(String),
    /// The disk.
    Io(String),
}

impl Error {
    pub fn text(&self) -> String {
        match self {
            Self::BadName => tr!(
                "Nom refusé : des lettres, des chiffres, « . », « _ » ou « - », sans espace.",
                "Name refused: letters, digits, “.”, “_” or “-”, no space."
            ),
            Self::Exists(n) => tr!(
                "Une clé « {n} » existe déjà.",
                "A key “{n}” already exists."
            ),
            Self::Missing(n) => tr!("Aucune clé « {n} ».", "No key “{n}”."),
            Self::Encrypted => tr!(
                "Cette clé est protégée par une phrase de passe : un serveur ne peut pas la taper. Importe une clé sans phrase de passe.",
                "This key is protected by a passphrase: a server can't type it. Import a key without a passphrase."
            ),
            Self::NotAKey => tr!(
                "Ce n’est pas une clé privée SSH (elle commence par -----BEGIN … PRIVATE KEY-----).",
                "This isn't an SSH private key (it starts with -----BEGIN … PRIVATE KEY-----)."
            ),
            Self::InUse(hosts) => {
                let hosts = hosts.join(", ");
                tr!(
                    "Clé utilisée par {hosts} : retire-la d’abord de ces hôtes.",
                    "Key used by {hosts}: remove it from these hosts first."
                )
            }
            Self::Invalid(why) => why.clone(),
            Self::NoScan => tr!(
                "Cette lecture a expiré : lis l’hôte à nouveau.",
                "This scan expired: read the host again."
            ),
            Self::NoHostKey(h) => tr!(
                "{h} n’a rendu aucune clé : vérifie son nom et son port.",
                "{h} gave no key: check its name and port."
            ),
            Self::Tool(why) | Self::Io(why) => why.clone(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

/// The folder of the keys: `~/.ssh` of the account the core runs as (in a build of development, `ESCOUADE_SSH_DIR` for
/// the tests), and whether it is that one (its paths then written `~/.ssh/…` in the config).
pub fn ssh_dir() -> (PathBuf, bool) {
    if cfg!(debug_assertions) {
        if let Some(p) = std::env::var_os("ESCOUADE_SSH_DIR").filter(|v| !v.is_empty()) {
            return (PathBuf::from(p), false);
        }
    }
    let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
    (home.join(".ssh"), true)
}

/// The folder made when it is not there, `0700`.
fn make_dir(dir: &Path) -> Result<()> {
    if !dir.is_dir() {
        std::fs::create_dir_all(dir).map_err(io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io)?;
        }
    }
    Ok(())
}

/// Whether `name` may be a key's file in `~/.ssh`: no path, no hidden file, none of ssh's own files.
pub fn valid_name(name: &str) -> bool {
    let reserved = [
        "config",
        "known_hosts",
        "known_hosts.old",
        "authorized_keys",
        "authorized_keys2",
        "environment",
        "rc",
    ];
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.starts_with('-')
        && !name.ends_with(".pub")
        && !reserved.contains(&name)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

// ─── The keys ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// A key of `~/.ssh`, by its public half. Never its private half.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub name: String,
    /// `ed25519`, `rsa`, `ecdsa`…
    pub kind: String,
    /// `SHA256:…`, as `ssh-keygen -l` says it.
    pub fingerprint: String,
    pub comment: String,
    /// The public key, the line to copy.
    pub public: String,
    /// Whether its private half is there (a public key alone cannot sign).
    pub private: bool,
    /// When it was made (ms).
    pub created_at: i64,
    /// The hosts of Escouade's block that use it.
    pub used_by: Vec<String>,
    /// Whether ssh offers it to every host by itself (one of `DEFAULT_NAMES`); else only a host of the config that
    /// names it gets it.
    pub offered_by_default: bool,
}

/// The kind of a key as people say it.
pub fn kind_name(algo: &str) -> String {
    match algo {
        "ssh-ed25519" => "ed25519".into(),
        "sk-ssh-ed25519@openssh.com" => "ed25519-sk".into(),
        "ssh-rsa" => "rsa".into(),
        "ssh-dss" => "dsa".into(),
        a if a.starts_with("ecdsa-sha2-") => "ecdsa".into(),
        a if a.starts_with("sk-ecdsa-sha2-") => "ecdsa-sk".into(),
        a => a.to_string(),
    }
}

/// The fingerprint of a key's blob, as `ssh-keygen -l` says it: `SHA256:` and the base64 of its SHA-256, unpadded.
pub fn fingerprint(blob: &[u8]) -> String {
    format!("SHA256:{}", B64_NO_PAD.encode(sha2::Sha256::digest(blob)))
}

/// A public key's line read: its algorithm, its blob and its comment. The algorithm must be the blob's own.
pub fn parse_public(line: &str) -> Option<(String, Vec<u8>, String)> {
    let mut words = line.split_whitespace();
    let algo = words.next()?.to_string();
    let blob = B64.decode(words.next()?).ok()?;
    let comment = words.collect::<Vec<_>>().join(" ");
    let mut r = Reader(&blob);
    if r.string()? != algo.as_bytes() {
        return None;
    }
    Some((algo, blob, comment))
}

fn millis(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The keys of `dir`: each `<name>.pub` that is a public key, by name.
pub fn list_keys(dir: &Path, config: &[HostEntry]) -> Vec<Key> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys: Vec<Key> = read
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.strip_suffix(".pub")?.to_string();
            if !valid_name(&name) {
                return None;
            }
            let text = std::fs::read_to_string(e.path()).ok()?;
            let line = text.lines().find(|l| !l.trim().is_empty())?.trim();
            let (algo, blob, comment) = parse_public(line)?;
            let private = dir.join(&name);
            let meta = std::fs::metadata(&private).or_else(|_| e.metadata());
            let created_at = meta
                .map(|m| millis(m.created().or_else(|_| m.modified())))
                .unwrap_or(0);
            Some(Key {
                used_by: config
                    .iter()
                    .filter(|h| h.key.as_deref() == Some(name.as_str()))
                    .map(|h| h.alias.clone())
                    .collect(),
                private: private.is_file(),
                offered_by_default: offered_by_default(&name),
                fingerprint: fingerprint(&blob),
                kind: kind_name(&algo),
                public: line.to_string(),
                comment,
                created_at,
                name,
            })
        })
        .collect();
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    keys
}

/// A file written `0600` that is not there yet.
fn write_private(path: &Path, text: &str) -> Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path).map_err(io)?;
    f.write_all(text.as_bytes()).map_err(io)?;
    f.sync_all().map_err(io)
}

fn write_public(path: &Path, line: &str) -> Result<()> {
    std::fs::write(path, format!("{line}\n")).map_err(io)
}

/// A string of the SSH wire format.
fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

/// The blob of an ed25519 public key.
pub fn ed25519_blob(public: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::with_capacity(51);
    put_string(&mut b, b"ssh-ed25519");
    put_string(&mut b, public);
    b
}

/// An ed25519 private key in OpenSSH's own format, without a passphrase, as `ssh-keygen -t ed25519 -N ""` writes it.
pub fn openssh_ed25519(seed: &[u8; 32], comment: &str) -> (String, String) {
    let public = ed25519_dalek::SigningKey::from_bytes(seed)
        .verifying_key()
        .to_bytes();
    let blob = ed25519_blob(&public);
    let mut check = [0u8; 4];
    getrandom::fill(&mut check).expect("the system gives randomness");
    let mut private = Vec::new();
    private.extend_from_slice(&check);
    private.extend_from_slice(&check);
    put_string(&mut private, b"ssh-ed25519");
    put_string(&mut private, &public);
    let mut pair = seed.to_vec();
    pair.extend_from_slice(&public);
    put_string(&mut private, &pair);
    put_string(&mut private, comment.as_bytes());
    let mut pad = 1u8;
    while private.len() % 8 != 0 {
        private.push(pad);
        pad += 1;
    }
    let mut all = b"openssh-key-v1\0".to_vec();
    put_string(&mut all, b"none");
    put_string(&mut all, b"none");
    put_string(&mut all, b"");
    all.extend_from_slice(&1u32.to_be_bytes());
    put_string(&mut all, &blob);
    put_string(&mut all, &private);
    let body = B64.encode(&all);
    let mut text = String::from("-----BEGIN OPENSSH PRIVATE KEY-----\n");
    for chunk in body.as_bytes().chunks(70) {
        text.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        text.push('\n');
    }
    text.push_str("-----END OPENSSH PRIVATE KEY-----\n");
    let line = format!("ssh-ed25519 {}", B64.encode(&blob));
    let line = if comment.is_empty() {
        line
    } else {
        format!("{line} {comment}")
    };
    (text, line)
}

/// A comment for a key: one line, printable.
fn clean_comment(c: &str) -> String {
    c.chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect::<String>()
        .trim()
        .to_string()
}

/// « Générer une clé »: an ed25519 key `name` in `dir`, without a passphrase. Its public half is returned; its private
/// half stays in its file.
pub fn generate(dir: &Path, name: &str, comment: &str, config: &[HostEntry]) -> Result<Key> {
    if !valid_name(name) {
        return Err(Error::BadName);
    }
    make_dir(dir)?;
    let (private, public) = (dir.join(name), dir.join(format!("{name}.pub")));
    if private.exists() || public.exists() {
        return Err(Error::Exists(name.to_string()));
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| Error::Io(e.to_string()))?;
    let (text, line) = openssh_ed25519(&seed, &clean_comment(comment));
    seed.fill(0);
    write_private(&private, &text)?;
    write_public(&public, &line)?;
    find(dir, name, config)
}

fn find(dir: &Path, name: &str, config: &[HostEntry]) -> Result<Key> {
    list_keys(dir, config)
        .into_iter()
        .find(|k| k.name == name)
        .ok_or_else(|| Error::Missing(name.to_string()))
}

/// A reader of the SSH wire format.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn u32(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_at_checked(4)?;
        self.0 = rest;
        Some(u32::from_be_bytes(head.try_into().ok()?))
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
}

/// What a pasted private key is.
#[derive(Debug, PartialEq, Eq)]
pub enum Pasted {
    /// OpenSSH's own format, read: its public line.
    OpenSsh { public: String },
    /// An older PEM key without a passphrase: its public half asked of `ssh-keygen -y`.
    Pem,
}

/// The armour's body of a PEM text between `-----BEGIN <label>-----` and its end.
fn armour<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let start = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let from = text.find(&start)? + start.len();
    let to = text[from..].find(&end)? + from;
    Some(&text[from..to])
}

/// A pasted private key judged: refused under a passphrase, its public line read from OpenSSH's format.
pub fn judge(text: &str) -> Result<Pasted> {
    if let Some(body) = armour(text, "OPENSSH PRIVATE KEY") {
        let raw: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        let all = B64.decode(raw).map_err(|_| Error::NotAKey)?;
        let rest = all
            .strip_prefix(b"openssh-key-v1\0")
            .ok_or(Error::NotAKey)?;
        let mut r = Reader(rest);
        let cipher = r.string().ok_or(Error::NotAKey)?;
        let kdf = r.string().ok_or(Error::NotAKey)?;
        let _kdf_options = r.string().ok_or(Error::NotAKey)?;
        if cipher != b"none" || kdf != b"none" {
            return Err(Error::Encrypted);
        }
        if r.u32() != Some(1) {
            return Err(Error::NotAKey);
        }
        let blob = r.string().ok_or(Error::NotAKey)?;
        let private = r.string().ok_or(Error::NotAKey)?;
        let mut p = Reader(private);
        let (a, b) = (
            p.u32().ok_or(Error::NotAKey)?,
            p.u32().ok_or(Error::NotAKey)?,
        );
        if a != b {
            return Err(Error::NotAKey);
        }
        let algo = Reader(blob).string().ok_or(Error::NotAKey)?;
        if p.string() != Some(algo) {
            return Err(Error::NotAKey);
        }
        let algo = std::str::from_utf8(algo).map_err(|_| Error::NotAKey)?;
        // The comment, after the key's own fields: ed25519's are known (its public and its pair).
        let comment = if algo == "ssh-ed25519" {
            p.string();
            p.string();
            p.string()
                .and_then(|c| std::str::from_utf8(c).ok())
                .map(clean_comment)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let line = format!("{algo} {}", B64.encode(blob));
        let public = if comment.is_empty() {
            line
        } else {
            format!("{line} {comment}")
        };
        return Ok(Pasted::OpenSsh { public });
    }
    for label in [
        "RSA PRIVATE KEY",
        "EC PRIVATE KEY",
        "DSA PRIVATE KEY",
        "PRIVATE KEY",
    ] {
        if let Some(body) = armour(text, label) {
            if body.contains("ENCRYPTED") {
                return Err(Error::Encrypted);
            }
            return Ok(Pasted::Pem);
        }
    }
    if armour(text, "ENCRYPTED PRIVATE KEY").is_some() {
        return Err(Error::Encrypted);
    }
    Err(Error::NotAKey)
}

/// « Importer une clé »: a private key pasted, written `0600` as `name` with its public half beside it; never read
/// back. One under a passphrase is refused, said so.
pub fn import(dir: &Path, name: &str, text: &str, config: &[HostEntry]) -> Result<Key> {
    if !valid_name(name) {
        return Err(Error::BadName);
    }
    if text.len() > MAX_KEY {
        return Err(Error::NotAKey);
    }
    let text = text.replace("\r\n", "\n");
    let text = format!("{}\n", text.trim());
    let pasted = judge(&text)?;
    make_dir(dir)?;
    let (private, public) = (dir.join(name), dir.join(format!("{name}.pub")));
    if private.exists() || public.exists() {
        return Err(Error::Exists(name.to_string()));
    }
    write_private(&private, &text)?;
    let line = match pasted {
        Pasted::OpenSsh { public } => public,
        Pasted::Pem => match public_of_pem(&private) {
            Ok(l) => l,
            Err(e) => {
                let _ = std::fs::remove_file(&private);
                return Err(e);
            }
        },
    };
    write_public(&public, &line)?;
    find(dir, name, config)
}

/// The public half of an older PEM key, by `ssh-keygen -y` (an empty passphrase: one under a passphrase fails).
fn public_of_pem(private: &Path) -> Result<String> {
    let path = private.to_string_lossy().into_owned();
    let out = run(Tool::Keygen, &["-y", "-P", "", "-f", &path], &[])?;
    let line = out.stdout.lines().next().unwrap_or("").trim().to_string();
    if out.code == Some(0) && parse_public(&line).is_some() {
        return Ok(line);
    }
    if out.stderr.contains("passphrase") || out.stderr.contains("incorrect") {
        return Err(Error::Encrypted);
    }
    Err(Error::NotAKey)
}

/// « Supprimer »: the key `name` and its public half. Refused while a host of the config uses it.
pub fn delete(dir: &Path, name: &str, config: &[HostEntry]) -> Result<()> {
    if !valid_name(name) {
        return Err(Error::BadName);
    }
    let users: Vec<String> = config
        .iter()
        .filter(|h| h.key.as_deref() == Some(name))
        .map(|h| h.alias.clone())
        .collect();
    if !users.is_empty() {
        return Err(Error::InUse(users));
    }
    let (private, public) = (dir.join(name), dir.join(format!("{name}.pub")));
    if !private.exists() && !public.exists() {
        return Err(Error::Missing(name.to_string()));
    }
    for f in [private, public] {
        if f.exists() {
            std::fs::remove_file(&f).map_err(io)?;
        }
    }
    Ok(())
}

// ─── The known hosts ────────────────────────────────────────────────────────────────────────────────────────────────

/// A line of `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    /// Its line in the file (from 0), to remove it.
    pub line: usize,
    /// Its hosts as written (`github.com`, `[git.acme]:2222`); « hashed » ones cannot be read.
    pub hosts: String,
    pub hashed: bool,
    pub kind: String,
    pub fingerprint: String,
    /// `@cert-authority` or `@revoked`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
}

pub fn known_hosts_file(dir: &Path) -> PathBuf {
    dir.join("known_hosts")
}

/// A line of `known_hosts` read: its marker, its hosts, its algorithm and its blob.
fn parse_known(line: &str) -> Option<(Option<String>, String, String, Vec<u8>)> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let mut words = l.split_whitespace();
    let mut first = words.next()?;
    let marker = if first.starts_with('@') {
        let m = first.to_string();
        first = words.next()?;
        Some(m)
    } else {
        None
    };
    let algo = words.next()?;
    let key = words.next()?;
    let (algo, blob, _) = parse_public(&format!("{algo} {key}"))?;
    Some((marker, first.to_string(), algo, blob))
}

/// The hosts of `known_hosts`, in the file's order.
pub fn list_known(dir: &Path) -> Vec<KnownHost> {
    let text = std::fs::read_to_string(known_hosts_file(dir)).unwrap_or_default();
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let (marker, hosts, algo, blob) = parse_known(l)?;
            Some(KnownHost {
                line: i,
                hashed: hosts.starts_with("|1|"),
                hosts,
                kind: kind_name(&algo),
                fingerprint: fingerprint(&blob),
                marker,
            })
        })
        .collect()
}

/// How `known_hosts` names `host` on `port`: `host`, or `[host]:port` off 22.
pub fn host_field(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

/// Whether `host` may be given to `ssh-keyscan` and `ssh`: a name or an address, never an option.
pub fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c))
}

/// The fingerprints a forge publishes for its host keys, and the page that says them.
pub struct Published {
    pub host: &'static str,
    pub name: &'static str,
    pub page: &'static str,
    pub fingerprints: &'static [&'static str],
}

pub const PUBLISHED: &[Published] = &[
    Published {
        host: "github.com",
        name: "GitHub",
        page: "https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints",
        fingerprints: &[
            "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU",
            "SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM",
            "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
        ],
    },
    Published {
        host: "gitlab.com",
        name: "GitLab",
        page: "https://docs.gitlab.com/user/gitlab_com/#ssh-host-keys-fingerprints",
        fingerprints: &[
            "SHA256:eUXGGm1YGsMAS7vkcx6JOJdOGHPem5gQp4taiCfCLB8",
            "SHA256:HbW3g8zUjNSksFbqTiUWPWg2Bq1x8xdGUrliXFzSnUw",
            "SHA256:ROQFvPThGrW4RuWLoL9tq9I9zJ42fK4XywyRtbOz/EQ",
        ],
    },
];

/// A key a host gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedKey {
    pub kind: String,
    pub fingerprint: String,
    /// Whether it is among the ones its forge publishes (none: a host no forge publishes for).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<bool>,
    /// `new`, `known` (in `known_hosts` already) or `changed` (another key of its kind is there for this host).
    pub state: &'static str,
}

/// A host read, waiting to be accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub keys: Vec<ScannedKey>,
    /// The forge whose page says its fingerprints, to compare them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_page: Option<String>,
    /// Read through the gate of the private network.
    pub private_network: bool,
}

struct Pending {
    dir: PathBuf,
    field: String,
    lines: Vec<(String, Vec<u8>)>,
    at: Instant,
}

static SCANS: Mutex<Option<HashMap<String, Pending>>> = Mutex::new(None);

/// The lines a scan gave for `field`: `field algo key`, each a key whose blob says its algorithm.
pub fn parse_scan(text: &str, field: &str) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for l in text.lines() {
        let Some((None, hosts, algo, blob)) = parse_known(l) else {
            continue;
        };
        // A hashed line (HashKnownHosts of the system) names its host as well: the scan asked for it alone.
        if (hosts == field || hosts.starts_with("|1|")) && !out.iter().any(|(_, b)| *b == blob) {
            out.push((algo, blob));
        }
    }
    out
}

/// A scan kept for « Accepter », shown by its fingerprints.
pub fn hold_scan(
    dir: &Path,
    host: &str,
    port: u16,
    lines: Vec<(String, Vec<u8>)>,
    private_network: bool,
) -> Scan {
    let field = host_field(host, port);
    let known = list_known(dir);
    let published = PUBLISHED.iter().find(|p| p.host == host && port == 22);
    let keys = lines
        .iter()
        .map(|(algo, blob)| {
            let fp = fingerprint(blob);
            let kind = kind_name(algo);
            let mine: Vec<&KnownHost> = known
                .iter()
                .filter(|k| k.marker.is_none() && k.hosts.split(',').any(|h| h == field))
                .collect();
            let state = if mine.iter().any(|k| k.fingerprint == fp) {
                "known"
            } else if mine.iter().any(|k| k.kind == kind) {
                "changed"
            } else {
                "new"
            };
            ScannedKey {
                published: published.map(|p| p.fingerprints.contains(&fp.as_str())),
                fingerprint: fp,
                kind,
                state,
            }
        })
        .collect();
    let mut id = [0u8; 12];
    getrandom::fill(&mut id).expect("the system gives randomness");
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let mut held = SCANS.lock();
    let scans = held.get_or_insert_with(HashMap::new);
    scans.retain(|_, p| p.at.elapsed() < SCAN_KEPT);
    scans.insert(
        id.clone(),
        Pending {
            dir: dir.to_path_buf(),
            field,
            lines,
            at: Instant::now(),
        },
    );
    Scan {
        id,
        host: host.to_string(),
        port,
        keys,
        published_by: published.map(|p| p.name.to_string()),
        published_page: published.map(|p| p.page.to_string()),
        private_network,
    }
}

/// « Accepter » a scan: its keys written in `known_hosts`, exactly as they were shown; a key of the same kind that
/// changed taken out of this host's lines first. The host's field, for the journal.
pub fn accept_scan(id: &str) -> Result<(String, Vec<String>)> {
    let pending = SCANS
        .lock()
        .as_mut()
        .and_then(|s| s.remove(id))
        .filter(|p| p.at.elapsed() < SCAN_KEPT)
        .ok_or(Error::NoScan)?;
    let file = known_hosts_file(&pending.dir);
    make_dir(&pending.dir)?;
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let kinds: Vec<&str> = pending.lines.iter().map(|(a, _)| a.as_str()).collect();
    let blobs: Vec<&[u8]> = pending.lines.iter().map(|(_, b)| b.as_slice()).collect();
    let mut kept = Vec::new();
    let mut there: Vec<Vec<u8>> = Vec::new();
    for l in text.lines() {
        match parse_known(l) {
            Some((None, hosts, algo, blob)) if hosts.split(',').any(|h| h == pending.field) => {
                if blobs.contains(&blob.as_slice()) {
                    there.push(blob);
                    kept.push(l.to_string());
                } else if kinds.contains(&algo.as_str()) {
                    // The same kind, another key: this host's name taken out of the line.
                    let rest: Vec<&str> =
                        hosts.split(',').filter(|h| *h != pending.field).collect();
                    if !rest.is_empty() {
                        kept.push(l.replacen(&hosts, &rest.join(","), 1));
                    }
                } else {
                    kept.push(l.to_string());
                }
            }
            _ => kept.push(l.to_string()),
        }
    }
    let mut written = Vec::new();
    for (algo, blob) in &pending.lines {
        if !there.contains(blob) {
            kept.push(format!("{} {algo} {}", pending.field, B64.encode(blob)));
        }
        written.push(fingerprint(blob));
    }
    let mut out = kept.join("\n");
    out.push('\n');
    std::fs::write(&file, out).map_err(io)?;
    Ok((pending.field, written))
}

/// « Retirer » a line of `known_hosts`, named by its place and its fingerprint (a file changed since is refused).
pub fn remove_known(dir: &Path, line: usize, fp: &str) -> Result<String> {
    let file = known_hosts_file(dir);
    let text = std::fs::read_to_string(&file).map_err(io)?;
    let lines: Vec<&str> = text.lines().collect();
    let hosts = lines
        .get(line)
        .and_then(|l| parse_known(l))
        .filter(|(_, _, _, blob)| fingerprint(blob) == fp)
        .map(|(_, h, _, _)| h)
        .ok_or_else(|| {
            Error::Invalid(tr!(
                "Ce fichier a changé : relis la liste.",
                "This file changed: read the list again."
            ))
        })?;
    let mut out: Vec<&str> = lines.clone();
    out.remove(line);
    let mut out = out.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    std::fs::write(&file, out).map_err(io)?;
    Ok(hosts)
}

// ─── The config by host ─────────────────────────────────────────────────────────────────────────────────────────────

/// A host of Escouade's block of `~/.ssh/config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostEntry {
    /// What `ssh` and git are given (`git@<alias>:org/repo.git`).
    pub alias: String,
    pub host_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The key's name in `~/.ssh`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// A bastion (`ProxyJump`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_jump: Option<String>,
    /// Through the gate of the private network (`ProxyCommand <escouade-server> via %h %p`).
    #[serde(default)]
    pub private_network: bool,
}

pub fn config_file(dir: &Path) -> PathBuf {
    dir.join("config")
}

/// Escouade's block of `text`: its lines' range (the marks included), when there is one.
fn block_range(lines: &[&str]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| l.trim_end() == BLOCK_START)?;
    let end = lines[start..]
        .iter()
        .position(|l| l.trim_end() == BLOCK_END)?
        + start;
    Some((start, end))
}

/// The hosts of Escouade's block of `text`.
pub fn parse_block(text: &str) -> Vec<HostEntry> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = block_range(&lines) else {
        return Vec::new();
    };
    let mut out: Vec<HostEntry> = Vec::new();
    for l in &lines[start + 1..end] {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (k, v) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
        let v = v.trim().to_string();
        if k.eq_ignore_ascii_case("Host") {
            if v != "*" {
                out.push(HostEntry {
                    alias: v,
                    ..Default::default()
                });
            }
            continue;
        }
        let Some(h) = out.last_mut() else { continue };
        match k.to_ascii_lowercase().as_str() {
            "hostname" => h.host_name = v,
            "port" => h.port = v.parse().ok(),
            "user" => h.user = Some(v),
            "identityfile" => {
                let v = v.trim_matches('"');
                h.key = Some(v.rsplit(['/', '\\']).next().unwrap_or(v).to_string())
            }
            "proxyjump" => h.proxy_jump = Some(v),
            "proxycommand" => h.private_network = escouade_gate::env::is_ours(&v),
            _ => {}
        }
    }
    out
}

/// The hosts of Escouade's block of the config of `dir`.
pub fn read_config(dir: &Path) -> Vec<HostEntry> {
    parse_block(&std::fs::read_to_string(config_file(dir)).unwrap_or_default())
}

fn plain(v: &str, extra: &str) -> bool {
    !v.is_empty()
        && v.len() <= 253
        && !v.starts_with('-')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// A host of the form checked, its empty fields none.
pub fn check_entry(e: &HostEntry, keys: &[Key], gate: bool) -> Result<HostEntry> {
    let bad = |fr: &str, en: &str| {
        Error::Invalid(match crate::i18n::ui() {
            crate::i18n::Lang::En => en.to_string(),
            _ => fr.to_string(),
        })
    };
    let opt = |v: &Option<String>| {
        v.as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let e = HostEntry {
        alias: e.alias.trim().to_string(),
        host_name: e.host_name.trim().to_string(),
        port: e.port.filter(|p| *p != 22),
        user: opt(&e.user),
        key: opt(&e.key),
        proxy_jump: opt(&e.proxy_jump),
        private_network: e.private_network,
    };
    if !plain(&e.alias, "._-") {
        return Err(bad(
            "Alias refusé : des lettres, des chiffres, « . », « _ » ou « - ».",
            "Alias refused: letters, digits, “.”, “_” or “-”.",
        ));
    }
    if !valid_host(&e.host_name) {
        return Err(bad("Nom d’hôte refusé.", "Host name refused."));
    }
    if e.port == Some(0) {
        return Err(bad("Port refusé.", "Port refused."));
    }
    if e.user.as_deref().is_some_and(|u| !plain(u, "._-")) {
        return Err(bad("Utilisateur refusé.", "User refused."));
    }
    if let Some(k) = &e.key {
        if !keys.iter().any(|x| &x.name == k && x.private) {
            return Err(Error::Missing(k.clone()));
        }
    }
    if e.proxy_jump
        .as_deref()
        .is_some_and(|j| !plain(j, "._-@:,[]"))
    {
        return Err(bad("Bastion refusé.", "Jump host refused."));
    }
    if e.private_network && e.proxy_jump.is_some() {
        return Err(bad(
            "Choisis le bastion ou le réseau privé, pas les deux.",
            "Pick the jump host or the private network, not both.",
        ));
    }
    if e.private_network && !gate {
        return Err(bad(
            "La porte du réseau privé ne tourne pas sur ce serveur.",
            "The private network's gate isn't running on this server.",
        ));
    }
    Ok(e)
}

/// The lines of Escouade's block for `entries`. `key_path` writes a key's path; `proxy` is the gate's `ProxyCommand`.
pub fn render_block(
    entries: &[HostEntry],
    key_path: &dyn Fn(&str) -> String,
    proxy: &str,
) -> Vec<String> {
    let mut out = vec![BLOCK_START.to_string()];
    for e in entries {
        out.push(format!("Host {}", e.alias));
        out.push(format!("  HostName {}", e.host_name));
        if let Some(p) = e.port {
            out.push(format!("  Port {p}"));
        }
        if let Some(u) = &e.user {
            out.push(format!("  User {u}"));
        }
        if let Some(k) = &e.key {
            out.push(format!("  IdentityFile {}", key_path(k)));
            out.push("  IdentitiesOnly yes".into());
        }
        if let Some(j) = &e.proxy_jump {
            out.push(format!("  ProxyJump {j}"));
        }
        if e.private_network {
            out.push(format!("  ProxyCommand {proxy}"));
        }
    }
    // What follows the block (the user's own lines) applies to every host, as it did before it.
    out.push("Host *".into());
    out.push(BLOCK_END.to_string());
    out
}

/// `text` with Escouade's block made of `block` (empty: taken out), the user's own lines as they were: the block in
/// place, or at the top where its hosts come first.
pub fn with_block(text: &str, block: &[String]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bare: Vec<&str> = lines
        .iter()
        .map(|l| l.trim_end_matches(['\r', '\n']))
        .collect();
    let mut ours = String::new();
    for l in block {
        ours.push_str(l);
        ours.push_str(eol);
    }
    match block_range(&bare) {
        Some((start, end)) => {
            let mut out: String = lines[..start].concat();
            out.push_str(&ours);
            // Taken out: the blank line put after it at the top goes with it.
            let after = if block.is_empty()
                && start == 0
                && bare.get(end + 1).is_some_and(|l| l.is_empty())
            {
                end + 2
            } else {
                end + 1
            };
            out.push_str(&lines[after.min(lines.len())..].concat());
            out
        }
        None if block.is_empty() => text.to_string(),
        None => {
            if !text.is_empty() {
                ours.push_str(eol);
            }
            ours.push_str(text);
            ours
        }
    }
}

/// The config of `dir` written with `entries` in Escouade's block, `0600`.
pub fn write_config(dir: &Path, tilde: bool, entries: &[HostEntry], proxy: &str) -> Result<()> {
    make_dir(dir)?;
    let file = config_file(dir);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let key_path = |k: &str| {
        if tilde {
            format!("~/.ssh/{k}")
        } else {
            let p = dir.join(k).to_string_lossy().replace('\\', "/");
            if p.contains(' ') {
                format!("\"{p}\"")
            } else {
                p
            }
        }
    };
    let block = if entries.is_empty() {
        Vec::new()
    } else {
        render_block(entries, &key_path, proxy)
    };
    let out = with_block(&text, &block);
    let tmp = dir.join(".config.escouade.tmp");
    std::fs::write(&tmp, out).map_err(io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(io)?;
    }
    std::fs::rename(&tmp, &file).map_err(io)
}

/// The block's hosts with `entry` saved: in place of `previous` (its alias before), else added. An alias another host
/// has is refused.
pub fn save_entry(
    entries: &[HostEntry],
    entry: HostEntry,
    previous: Option<&str>,
) -> Result<Vec<HostEntry>> {
    let at = previous.and_then(|p| entries.iter().position(|e| e.alias == p));
    if entries
        .iter()
        .enumerate()
        .any(|(i, e)| e.alias == entry.alias && Some(i) != at)
    {
        return Err(Error::Invalid(tr!(
            "Un hôte « {} » existe déjà.",
            "A host “{}” already exists.",
            entry.alias
        )));
    }
    let mut out = entries.to_vec();
    match at {
        Some(i) => out[i] = entry,
        None => out.push(entry),
    }
    Ok(out)
}

/// « Utiliser pour {host} » (ESC-10): the block's hosts with `key` linked to `host`: the host of that alias given the
/// key (its other fields kept), else a host `host` added (`HostName host`, `User git`), so that `git@host:…` takes it.
pub fn use_for(
    entries: &[HostEntry],
    key: &str,
    host: &str,
    port: Option<u16>,
) -> Result<Vec<HostEntry>> {
    let host = host.trim().to_ascii_lowercase();
    if !valid_host(&host) || host.contains(':') {
        return Err(Error::Invalid(tr!("Hôte refusé.", "Host refused.")));
    }
    let mut out = entries.to_vec();
    match out.iter_mut().find(|e| e.alias.eq_ignore_ascii_case(&host)) {
        Some(e) => e.key = Some(key.to_string()),
        None => out.push(HostEntry {
            alias: host.clone(),
            host_name: host,
            port: port.filter(|p| *p != 22),
            user: Some("git".into()),
            key: Some(key.to_string()),
            ..Default::default()
        }),
    }
    Ok(out)
}

// ─── The programs ───────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub enum Tool {
    Ssh,
    Keyscan,
    Keygen,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Keyscan => "ssh-keyscan",
            Self::Keygen => "ssh-keygen",
        }
    }
}

/// What a program said.
#[derive(Debug, Clone)]
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

#[cfg(test)]
thread_local! {
    /// The fake of a unit test (`tests/fixtures/fake-ssh-tools.mjs`), for its thread alone: the others keep theirs.
    pub static FAKE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The program of `tool`: the system's (`ssh` beside Git for Windows' when the system has none), or in a build of
/// development the fake of the tests (`ESCOUADE_SSHKEYS_FAKE`, a script run by `node`, the tool's name first).
fn program(tool: Tool) -> (PathBuf, Vec<String>) {
    #[cfg(test)]
    if let Some(fake) = FAKE.with(|f| f.borrow().clone()) {
        return (
            PathBuf::from("node"),
            vec![fake.to_string_lossy().into_owned(), tool.name().to_string()],
        );
    }
    if cfg!(debug_assertions) {
        if let Some(fake) = std::env::var_os("ESCOUADE_SSHKEYS_FAKE").filter(|v| !v.is_empty()) {
            let node = std::env::var_os("ESCOUADE_SSHKEYS_NODE")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("node"));
            return (
                node,
                vec![fake.to_string_lossy().into_owned(), tool.name().to_string()],
            );
        }
    }
    // Beside the system's `ssh` (Windows's OpenSSH in System32), else by the PATH.
    let ssh = system_ssh();
    let found = match tool {
        Tool::Ssh => ssh,
        _ => {
            let exe = if cfg!(windows) {
                format!("{}.exe", tool.name())
            } else {
                tool.name().to_string()
            };
            ssh.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.join(&exe))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| PathBuf::from(tool.name()))
        }
    };
    (found, Vec::new())
}

/// OpenSSH of the system: under Windows, `System32\OpenSSH\ssh.exe` when it is there (not Git's, which a `PATH` would
/// put first); elsewhere `ssh` of the `PATH`. The same as the tunnel's (`servers::tunnel`), which a build without the
/// desktop (`escouade-server`) does not have.
fn system_ssh() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let p = PathBuf::from(root)
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("ssh")
}

/// `tool` run with `args` and the variables `env`, its input closed, stopped past 25 s.
pub fn run(tool: Tool, args: &[&str], env: &[(String, String)]) -> Result<Ran> {
    let (prog, prefix) = program(tool);
    let tmp = Scratch::new()?;
    let (out_path, err_path) = (tmp.path().join("out"), tmp.path().join("err"));
    let out = std::fs::File::create(&out_path).map_err(io)?;
    let err = std::fs::File::create(&err_path).map_err(io)?;
    let mut cmd = Command::new(&prog);
    cmd.args(&prefix)
        .args(args)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::proc::CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| {
        Error::Tool(tr!(
            "{} introuvable sur cette machine : {e}",
            "{} not found on this machine: {e}",
            tool.name()
        ))
    })?;
    let start = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().map_err(io)? {
            break status.code();
        }
        if start.elapsed() > RUN_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Tool(tr!(
                "{} n’a pas répondu en 25 s.",
                "{} didn't answer within 25 s.",
                tool.name()
            )));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    Ok(Ran {
        code,
        stdout: std::fs::read_to_string(&out_path).unwrap_or_default(),
        stderr: std::fs::read_to_string(&err_path).unwrap_or_default(),
    })
}

/// The empty file of the system (`-F` and the global known hosts when the tests give their own folder).
fn null_file() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

/// The options that point `ssh` at the files of `dir` (the same as its own in production).
fn files_options(dir: &Path, tilde: bool) -> Vec<String> {
    let mut o = Vec::new();
    let config = config_file(dir);
    if config.is_file() {
        o.push("-F".into());
        o.push(config.to_string_lossy().into_owned());
    } else if !tilde {
        o.push("-F".into());
        o.push(null_file().into());
    }
    o.push("-o".into());
    o.push(format!(
        "UserKnownHostsFile={}",
        known_hosts_file(dir).to_string_lossy().replace('\\', "/")
    ));
    o
}

/// A host's keys read by `ssh-keyscan`.
pub fn scan_direct(host: &str, port: u16) -> Result<Vec<(String, Vec<u8>)>> {
    let port_s = port.to_string();
    let ran = run(
        Tool::Keyscan,
        &[
            "-T",
            "8",
            "-p",
            &port_s,
            "-t",
            "ed25519,ecdsa,rsa",
            "--",
            host,
        ],
        &[],
    )?;
    let lines = parse_scan(&ran.stdout, &host_field(host, port));
    if lines.is_empty() {
        return Err(Error::NoHostKey(host_field(host, port)));
    }
    Ok(lines)
}

/// A host's key read through the gate (`ssh-keyscan` knows no proxy): `ssh` to it, its key written in a file of its
/// own and read back, no authentication made.
pub fn scan_through(
    host: &str,
    port: u16,
    proxy: &str,
    env: &[(String, String)],
) -> Result<Vec<(String, Vec<u8>)>> {
    let tmp = Scratch::new()?;
    let file = tmp.path().join("known_hosts");
    let file_s = file.to_string_lossy().replace('\\', "/");
    let port_s = port.to_string();
    let opts = [
        format!("UserKnownHostsFile={file_s}"),
        format!("GlobalKnownHostsFile={}", null_file()),
        "StrictHostKeyChecking=accept-new".into(),
        "HashKnownHosts=no".into(),
        "BatchMode=yes".into(),
        "PreferredAuthentications=none".into(),
        "ConnectTimeout=10".into(),
        format!("ProxyCommand={proxy}"),
    ];
    let mut args: Vec<&str> = vec!["-F", null_file(), "-p", &port_s];
    for o in &opts {
        args.push("-o");
        args.push(o);
    }
    let target = format!("escouade-scan@{host}");
    args.extend(["-T", "--", &target, "true"]);
    let ran = run(Tool::Ssh, &args, env)?;
    let lines = parse_scan(
        &std::fs::read_to_string(&file).unwrap_or_default(),
        &host_field(host, port),
    );
    if lines.is_empty() {
        let why = ran.stderr.lines().last().unwrap_or("").trim().to_string();
        return Err(if why.is_empty() {
            Error::NoHostKey(host_field(host, port))
        } else {
            Error::Tool(why)
        });
    }
    Ok(lines)
}

// ─── « Tester » ─────────────────────────────────────────────────────────────────────────────────────────────────────

/// What `ssh -T` said, simply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Outcome {
    /// Connected, as this account when the host says it.
    Connected {
        #[serde(skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    /// The host refused the keys ssh offered it (none listed when ssh did not say them).
    KeyRefused {
        offered: Vec<OfferedKey>,
    },
    /// The host refused, and ssh offered it no key: none of the default names was there, no host of the config names
    /// one. `unlinked`: the keys of the folder that could be linked to it (« Utiliser pour… »).
    NoKeyOffered {
        unlinked: Vec<String>,
    },
    /// The host is not in `known_hosts`.
    UnknownHost,
    /// Its key is not the one `known_hosts` has.
    HostChanged,
    /// Its name is unknown.
    NotFound,
    /// Nothing answers.
    Unreachable,
    Other,
}

/// A key `ssh -v` offered a host: its file's name and its fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferedKey {
    pub name: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub target: String,
    /// The host a key would be linked to (« Utiliser pour… »): the target's alias when the block has it, else its
    /// host.
    pub host: String,
    pub outcome: Outcome,
    /// What `ssh` said last, in a line or two (its `debug` lines left out).
    pub detail: String,
}

/// Whether `target` may be given to `ssh`: `alias`, `host` or `user@host`, never an option.
pub fn valid_target(target: &str) -> bool {
    match target.split_once('@') {
        Some((u, h)) => plain(u, "._-") && valid_host(h),
        None => valid_host(target),
    }
}

/// The keys `ssh -v` says it offered (`Offering public key: <file> ED25519 SHA256:… explicit`, or the older
/// `Offering public key: ED25519 SHA256:… <file>`, or `Trying private key: <file>` for a key without its public half),
/// in order, each once.
pub fn offered_keys(err: &str) -> Vec<OfferedKey> {
    let mut out: Vec<OfferedKey> = Vec::new();
    for l in err.lines() {
        let rest = ["Offering public key:", "Trying private key:"]
            .iter()
            .find_map(|m| l.find(m).map(|at| &l[at + m.len()..]));
        let Some(rest) = rest else { continue };
        let words: Vec<&str> = rest.split_whitespace().collect();
        let fingerprint = words
            .iter()
            .find(|w| w.starts_with("SHA256:"))
            .map(|w| w.to_string())
            .unwrap_or_default();
        let file = words
            .iter()
            .find(|w| w.contains('/') || w.contains('\\'))
            .or_else(|| words.first())
            .copied()
            .unwrap_or("");
        let name = file.rsplit(['/', '\\']).next().unwrap_or(file).to_string();
        if name.is_empty() || out.iter().any(|k| k.name == name) {
            continue;
        }
        out.push(OfferedKey { name, fingerprint });
    }
    out
}

/// `ssh -T`'s output judged. A refusal says why when ssh spoke in `-v` (its `debug1:` lines): the keys it offered, or
/// none.
pub fn judge_test(code: Option<i32>, out: &str, err: &str) -> Outcome {
    let said: Vec<&str> = err.lines().filter(|l| !l.starts_with("debug")).collect();
    let all = format!("{out}\n{}", said.join("\n"));
    let after = |mark: &str, ends: &[char]| -> Option<String> {
        let at = all.find(mark)? + mark.len();
        let rest = &all[at..];
        let end = rest.find(ends).unwrap_or(rest.len());
        let name = rest[..end].trim().trim_start_matches('@').to_string();
        (!name.is_empty()).then_some(name)
    };
    if all.contains("successfully authenticated") {
        return Outcome::Connected {
            account: after("Hi ", &['!', ' ', '\n']),
        };
    }
    if all.contains("Welcome to GitLab") {
        return Outcome::Connected {
            account: after("Welcome to GitLab, ", &['!', '\n']),
        };
    }
    if all.contains("logged in as ") {
        return Outcome::Connected {
            account: after("logged in as ", &['.', ' ', '\n']),
        };
    }
    if all.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        return Outcome::HostChanged;
    }
    if all.contains("Host key verification failed") || all.contains("host key is known") {
        return Outcome::UnknownHost;
    }
    if all.contains("Permission denied") {
        let offered = offered_keys(err);
        let verbose = err.lines().any(|l| l.starts_with("debug1:"));
        return if verbose && offered.is_empty() {
            Outcome::NoKeyOffered {
                unlinked: Vec::new(),
            }
        } else {
            Outcome::KeyRefused { offered }
        };
    }
    if all.contains("Could not resolve hostname") || all.contains("Name or service not known") {
        return Outcome::NotFound;
    }
    if [
        "Connection refused",
        "timed out",
        "Network is unreachable",
        "No route to host",
        "Connection closed by",
    ]
    .iter()
    .any(|m| all.contains(m))
    {
        return Outcome::Unreachable;
    }
    if code == Some(0) {
        return Outcome::Connected { account: None };
    }
    Outcome::Other
}

/// A refusal made whole with the keys of the folder: the ones to link when ssh offered none (those with their private
/// half that no host of the block named `host` uses), and the fingerprint of an offered key ssh did not say.
pub fn with_keys(outcome: Outcome, keys: &[Key], host: &str) -> Outcome {
    match outcome {
        Outcome::NoKeyOffered { .. } => Outcome::NoKeyOffered {
            unlinked: keys
                .iter()
                .filter(|k| k.private && !k.used_by.iter().any(|h| h.eq_ignore_ascii_case(host)))
                .map(|k| k.name.clone())
                .collect(),
        },
        Outcome::KeyRefused { offered } => Outcome::KeyRefused {
            offered: offered
                .into_iter()
                .map(|mut o| {
                    if o.fingerprint.is_empty() {
                        if let Some(k) = keys.iter().find(|k| k.name == o.name) {
                            o.fingerprint = k.fingerprint.clone();
                        }
                    }
                    o
                })
                .collect(),
        },
        o => o,
    }
}

/// « Tester »: `ssh -v -T` to `target` (on `port`, else its config's or 22), with the files of `dir` and the variables
/// `env` (the gate's, for a host of a private network); a refusal said with the keys offered, or the ones to link.
pub fn test(
    dir: &Path,
    tilde: bool,
    target: &str,
    port: Option<u16>,
    env: &[(String, String)],
) -> Result<Tested> {
    if !valid_target(target) {
        return Err(Error::Invalid(tr!("Hôte refusé.", "Host refused.")));
    }
    let mut args = files_options(dir, tilde);
    for o in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ConnectTimeout=10",
    ] {
        args.push("-o".into());
        args.push(o.into());
    }
    if let Some(p) = port.filter(|p| *p != 22) {
        args.extend(["-p".into(), p.to_string()]);
    }
    args.extend(["-v".into(), "-T".into(), "--".into(), target.to_string()]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = run(Tool::Ssh, &args, env)?;
    let text = format!("{}\n{}", ran.stdout, ran.stderr);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("debug")
                && !l.starts_with("OpenSSH_")
                && !l.starts_with("Warning: Permanently added")
        })
        .collect();
    let detail = lines[lines.len().saturating_sub(2)..]
        .join(" ")
        .chars()
        .take(400)
        .collect();
    let config = read_config(dir);
    let bare = target.rsplit('@').next().unwrap_or(target);
    let host = config
        .iter()
        .find(|h| h.alias == bare)
        .map(|h| h.alias.clone())
        .unwrap_or_else(|| bare.to_ascii_lowercase());
    let keys = list_keys(dir, &config);
    Ok(Tested {
        target: target.to_string(),
        outcome: with_keys(judge_test(ran.code, &ran.stdout, &ran.stderr), &keys, &host),
        host,
        detail,
    })
}

/// The ssh target of a repository's address: `[user@]host` and its port, for `ssh://[user@]host[:port]/…` and the
/// scp-like `[user@]host:path`; none for another scheme.
pub fn ssh_target_of(url: &str) -> Option<(String, Option<u16>)> {
    let url = url.trim();
    let (auth, port) = if let Some(rest) = url.strip_prefix("ssh://") {
        let auth = rest.split('/').next()?;
        match auth.rsplit_once(':') {
            Some((a, p)) => (a, Some(p.parse().ok()?)),
            None => (auth, None),
        }
    } else if url.contains("://") {
        return None;
    } else {
        (url.split_once(':')?.0, None)
    };
    valid_target(auth).then(|| (auth.to_string(), port))
}

/// What « Tester » found, in a sentence for a clone refused (ESC-10): a refusal said with its why and where to mend it;
/// none for another outcome.
pub fn refusal_text(t: &Tested) -> Option<String> {
    let host = &t.host;
    match &t.outcome {
        Outcome::NoKeyOffered { unlinked } if unlinked.is_empty() => Some(tr!(
            "Aucune clé proposée à {host} : cette machine n’a pas de clé. Génère-en une dans Réglages de l’espace › Clés SSH.",
            "No key offered to {host}: this machine has no key. Generate one in Space settings › SSH keys."
        )),
        Outcome::NoKeyOffered { unlinked } => {
            let keys = unlinked.join(", ");
            Some(tr!(
                "Aucune clé proposée à {host} : {keys} n’y est pas liée. Réglages de l’espace › Clés SSH › « Utiliser pour {host} ».",
                "No key offered to {host}: {keys} isn’t linked to it. Space settings › SSH keys › “Use for {host}”."
            ))
        }
        Outcome::KeyRefused { offered } if !offered.is_empty() => {
            let keys = offered
                .iter()
                .map(|k| format!("{} ({})", k.name, k.fingerprint))
                .collect::<Vec<_>>()
                .join(", ");
            Some(tr!(
                "Clé proposée, refusée par {host} : {keys}. Compare cette empreinte à celle collée chez l’hébergeur (Réglages de l’espace › Clés SSH).",
                "Key offered, refused by {host}: {keys}. Compare this fingerprint with the one pasted at the host (Space settings › SSH keys)."
            ))
        }
        Outcome::KeyRefused { .. } => Some(tr!(
            "Clé refusée par {host} : Réglages de l’espace › Clés SSH › « Tester » dit pourquoi.",
            "Key refused by {host}: Space settings › SSH keys › “Test” says why."
        )),
        _ => None,
    }
}

/// Why a clone of `url` was refused for want of a key, as « Tester » says it: `ssh -v -T` to its host with the keys
/// of this machine. None for an address that is no ssh one, or a test that says nothing of a refusal.
pub fn clone_refusal(url: &str) -> Option<String> {
    let (target, port) = ssh_target_of(url)?;
    let (dir, tilde) = ssh_dir();
    let tested = test(&dir, tilde, &target, port, &[]).ok()?;
    refusal_text(&tested)
}

// ─── The journal ────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn journal_file(data: &Path) -> PathBuf {
    data.join("ssh-keys.jsonl")
}

/// A line of the journal: `event` (`generate`, `import`, `delete`, `host-scan`, `host-accept`, `host-remove`,
/// `config-save`, `config-remove`, `test`, `refused`), who asked, what — names, hosts and fingerprints, never a key.
pub fn journal(data: &Path, event: &str, who: &str, what: serde_json::Value) {
    let line = serde_json::json!({
        "at": chrono::Utc::now().timestamp_millis(),
        "event": event,
        "who": who,
        "what": what,
    });
    let file = journal_file(data);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut f| writeln!(f, "{line}"));
    if let Err(e) = written {
        log::warn!("ssh keys: the journal {} not written: {e}", file.display());
    }
    log::info!("ssh keys: {event} by {who}: {what}");
}

/// A folder of the system's temporary files, removed with it: where a run's output and a scan's file go.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let mut id = [0u8; 8];
        getrandom::fill(&mut id).map_err(|e| Error::Io(e.to_string()))?;
        let name: String = id.iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("escouade-ssh-{name}"));
        std::fs::create_dir_all(&dir).map_err(io)?;
        Ok(Self(dir))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

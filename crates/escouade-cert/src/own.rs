//! The server's half (§4.5): its own certificate, drawn at its first start by `rcgen`, kept in its data folder, served
//! by rustls, and rotated by a statement its old key signs.
//!
//! In `<data>/tls/`:
//!
//! - `id`: the server's id (16 bytes, hexadecimal), drawn with the first certificate, kept through its rotations;
//! - `cert.pem`: the certificate, auto-signed, ECDSA P-256, 20 years, its common name `<brand> <id>`, its names those of
//!   `ESCOUADE_TLS_NAMES` (or the machine's name and its addresses);
//! - `key.pem`: its private key, `0600`. **It never leaves**: no route, no backup gives it ([`KEY_FILE`] for the
//!   backups to leave out);
//! - `rotations.json`: the chain of the signed rotations, which `/.well-known/escouade` carries.
//!
//! The names asked changed: the certificate is drawn again **with the same key**, so its fingerprint stays (it is the
//! key's). A rotation draws a new key.

use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use rcgen::{
    CertificateParams, DistinguishedName, DnType, KeyPair, PublicKeyData, SanType,
    PKCS_ECDSA_P256_SHA256,
};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};

use crate::{brand, Fingerprint, Kind, Rotation, ServerId};

/// The folder of the certificate, in the server's data folder.
pub const DIR: &str = "tls";
/// The private key's file, in [`DIR`]: never served, never in a backup.
pub const KEY_FILE: &str = "key.pem";
pub const CERT_FILE: &str = "cert.pem";
pub const ID_FILE: &str = "id";
pub const NAMES_FILE: &str = "names";
pub const ROTATIONS_FILE: &str = "rotations.json";
/// Its life: 20 years.
pub const YEARS: i64 = 20;
/// The variable of the names (and addresses) the certificate is for, separated by commas or spaces.
pub const NAMES_VAR: &str = "ESCOUADE_TLS_NAMES";

/// The names of the certificate: `ESCOUADE_TLS_NAMES` when it is set, else the machine's name, `localhost` and the
/// machine's addresses.
pub fn names_from_env() -> Vec<String> {
    match std::env::var(NAMES_VAR) {
        Ok(v) if !v.trim().is_empty() => names_of(&v),
        _ => machine_names(),
    }
}

/// A list of names, separated by commas or spaces, lower case, without doubles.
pub fn names_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in text.split([',', ' ', ';', '\n', '\t']) {
        let n = n
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// The machine's name, `localhost`, the loopback and the addresses it goes out by (v4 and v6, when it has them).
pub fn machine_names() -> Vec<String> {
    let mut text = gethostname::gethostname().to_string_lossy().into_owned();
    text.push_str(",localhost,127.0.0.1,::1");
    // The address the system would go out by, for the names of the certificate.
    // unspecified-bind: UDP, no packet ever sent (a « connect » of UDP only picks a route), the socket dropped at once:
    // the system chooses the local address it would go out by, read and nothing more.
    for (bind, to) in [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")] {
        if let Ok(s) = std::net::UdpSocket::bind(bind) {
            if s.connect(to).is_ok() {
                if let Ok(a) = s.local_addr() {
                    if !a.ip().is_unspecified() {
                        text.push(',');
                        text.push_str(&a.ip().to_string());
                    }
                }
            }
        }
    }
    names_of(&text)
}

/// The names that go in a `Host` (those of [`names_from_env`] that are names or IPv4 addresses).
pub fn host_names(names: &[String]) -> Vec<String> {
    names.iter().filter(|n| !n.contains(':')).cloned().collect()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The rustls resolver that serves the current certificate: a rotation changes it for the next connections.
#[derive(Debug)]
pub struct Resolver(RwLock<Arc<CertifiedKey>>);

impl ResolvesServerCert for Resolver {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.read().unwrap_or_else(|e| e.into_inner()).clone())
    }
}

fn certified(cert_der: &[u8], key_der: &[u8]) -> io::Result<Arc<CertifiedKey>> {
    let key = PrivateKeyDer::try_from(key_der.to_vec()).map_err(io::Error::other)?;
    let signing = rustls::crypto::ring::sign::any_ecdsa_type(&key)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    Ok(Arc::new(CertifiedKey::new(
        vec![CertificateDer::from(cert_der.to_vec())],
        signing,
    )))
}

/// The server's own certificate, loaded or drawn.
pub struct OwnCert {
    dir: PathBuf,
    kind: Kind,
    id: ServerId,
    names: Vec<String>,
    cert_der: Vec<u8>,
    fingerprint: Fingerprint,
    resolver: Arc<Resolver>,
    lock: std::sync::Mutex<()>,
}

fn draw_cert(kind: Kind, id: &ServerId, names: &[String], key: &KeyPair) -> io::Result<Vec<u8>> {
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, brand::common_name(kind, id));
    params.distinguished_name = dn;
    params.subject_alt_names = names
        .iter()
        .filter_map(|n| match n.parse::<IpAddr>() {
            Ok(ip) => Some(SanType::IpAddress(ip)),
            Err(_) => n.clone().try_into().ok().map(SanType::DnsName),
        })
        .collect();
    let now = time::OffsetDateTime::now_utc();
    // A day back, for a client whose clock is a little behind.
    params.not_before = now - time::Duration::days(1);
    params.not_after = now + time::Duration::days(365 * YEARS + YEARS / 4);
    let mut serial = [0u8; 16];
    getrandom::fill(&mut serial).map_err(|e| io::Error::other(e.to_string()))?;
    serial[0] &= 0x7f;
    params.serial_number = Some(rcgen::SerialNumber::from_slice(&serial));
    let cert = params
        .self_signed(key)
        .map_err(|e| io::Error::other(e.to_string()))?;
    Ok(cert.der().to_vec())
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

fn write_public(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The old key's bytes overwritten before its file goes: « effacer l'ancienne clé ».
fn wipe(path: &Path) -> io::Result<()> {
    if let Ok(meta) = std::fs::metadata(path) {
        let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
        io::Write::write_all(&mut f, &vec![0u8; meta.len() as usize])?;
        f.sync_all()?;
        drop(f);
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn pem(label: &str, der: &[u8]) -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap_or(""));
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

/// The chain of rotations kept in `data` (none when there is none, or it is unreadable: said in the log).
pub fn chain(data: &Path) -> Vec<Rotation> {
    let path = data.join(DIR).join(ROTATIONS_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("tls: {} not read: {e}", path.display());
            Vec::new()
        }),
        Err(_) => Vec::new(),
    }
}

fn write_chain(dir: &Path, chain: &[Rotation]) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(chain).map_err(io::Error::other)?;
    write_public(&dir.join(ROTATIONS_FILE), &bytes)
}

impl OwnCert {
    /// The certificate of `data` (its folder `tls/`), drawn when there is none; `names`, the names it is for (drawn
    /// again with the same key when they changed). The second value is true when a key was drawn now.
    pub fn load_or_create(data: &Path, kind: Kind, names: &[String]) -> io::Result<(Self, bool)> {
        let dir = data.join(DIR);
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let kept = match std::fs::read_to_string(dir.join(ID_FILE)) {
            Ok(t) => ServerId::from_hex(&t),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // There and not read (held by another program): never another id drawn over it (ESC-915).
            Err(e) => return Err(e),
        };
        let id = match kept {
            Some(id) => id,
            None => {
                let id = ServerId::draw();
                write_public(&dir.join(ID_FILE), id.hex().as_bytes())?;
                id
            }
        };
        let key_path = dir.join(KEY_FILE);
        let (key, drawn) = match std::fs::read_to_string(&key_path) {
            Ok(text) => (
                KeyPair::from_pem(&text)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?,
                false,
            ),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
                    .map_err(|e| io::Error::other(e.to_string()))?;
                write_private(&key_path, key.serialize_pem().as_bytes())?;
                (key, true)
            }
            Err(e) => return Err(e),
        };
        let names_now = names.join(",");
        let names_kept = std::fs::read_to_string(dir.join(NAMES_FILE)).unwrap_or_default();
        let cert_der = match CertificateDer::from_pem_file(dir.join(CERT_FILE)) {
            Ok(c)
                if !drawn
                    && names_kept.trim() == names_now
                    && brand::own_of(&c).is_some_and(|o| o.server == id && o.kind == kind)
                    && Fingerprint::of_cert(&c).ok()
                        == Some(Fingerprint::of_spki(&key.subject_public_key_info())) =>
            {
                c.to_vec()
            }
            _ => {
                let der = draw_cert(kind, &id, names, &key)?;
                write_public(&dir.join(CERT_FILE), pem("CERTIFICATE", &der).as_bytes())?;
                write_public(&dir.join(NAMES_FILE), names_now.as_bytes())?;
                der
            }
        };
        let fingerprint = Fingerprint::of_cert(&cert_der)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "certificate"))?;
        let resolver = Arc::new(Resolver(RwLock::new(certified(
            &cert_der,
            &key.serialize_der(),
        )?)));
        Ok((
            OwnCert {
                dir,
                kind,
                id,
                names: names.to_vec(),
                cert_der,
                fingerprint,
                resolver,
                lock: std::sync::Mutex::new(()),
            },
            drawn,
        ))
    }

    pub fn id(&self) -> ServerId {
        self.id
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The current fingerprint.
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of_cert(&self.cert_der()).unwrap_or(self.fingerprint)
    }

    /// The current certificate (DER): public.
    pub fn cert_der(&self) -> Vec<u8> {
        self.resolver
            .0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .cert
            .first()
            .map(|c| c.to_vec())
            .unwrap_or_else(|| self.cert_der.clone())
    }

    /// The chain of its rotations.
    pub fn chain(&self) -> Vec<Rotation> {
        chain(self.dir.parent().unwrap_or(&self.dir))
    }

    /// The configuration of rustls that serves it (ring, http/1.1), following its rotations.
    pub fn server_config(&self) -> Arc<rustls::ServerConfig> {
        let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("ring's protocol versions")
        .with_no_client_auth()
        .with_cert_resolver(self.resolver.clone());
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        // No resumption: every connection is a full handshake, the certificate of now presented and checked; a session
        // of before a rotation does not outlive the old key.
        config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
        config.send_tls13_tickets = 0;
        Arc::new(config)
    }

    /// The rotation (§4.5): a new key and a new certificate; the statement signed by the old key and added to the
    /// chain; the old key erased; the new certificate served to the next connections.
    pub fn rotate(&self) -> io::Result<Rotation> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let key_path = self.dir.join(KEY_FILE);
        let old_text = std::fs::read_to_string(&key_path)?;
        let old = KeyPair::from_pem(&old_text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        let new = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let names = {
            let kept = std::fs::read_to_string(self.dir.join(NAMES_FILE)).unwrap_or_default();
            names_of(&kept)
        };
        let der = draw_cert(self.kind, &self.id, &names, &new)?;
        let new_fp = Fingerprint::of_cert(&der)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "certificate"))?;
        let rotation = Rotation::sign(
            self.id,
            &old.serialize_der(),
            &old.subject_public_key_info(),
            new_fp,
            now_secs(),
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        // The chain first: a client that sees the new certificate finds the statement that leads to it.
        let mut chain = self.chain();
        chain.push(rotation.clone());
        write_chain(&self.dir, &chain)?;
        let next_key = self.dir.join("key.next.pem");
        write_private(&next_key, new.serialize_pem().as_bytes())?;
        write_public(
            &self.dir.join(CERT_FILE),
            pem("CERTIFICATE", &der).as_bytes(),
        )?;
        wipe(&key_path)?;
        std::fs::rename(&next_key, &key_path)?;
        *self.resolver.0.write().unwrap_or_else(|e| e.into_inner()) =
            certified(&der, &new.serialize_der())?;
        Ok(rotation)
    }
}

/// A server that leaves its own certificate for a given one (a public certificate, `--tls-cert`): the statement from
/// its own key to the given certificate's fingerprint is signed and added to the chain, then its own key is erased.
/// Clients that pinned it follow, and stop pinning. Nothing to do (None) when it holds no own key.
pub fn retire(data: &Path, to: &Fingerprint) -> io::Result<Option<Rotation>> {
    let dir = data.join(DIR);
    let key_path = dir.join(KEY_FILE);
    let Ok(text) = std::fs::read_to_string(&key_path) else {
        return Ok(None);
    };
    let Some(id) = std::fs::read_to_string(dir.join(ID_FILE))
        .ok()
        .and_then(|t| ServerId::from_hex(&t))
    else {
        return Ok(None);
    };
    let old = KeyPair::from_pem(&text)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    if Fingerprint::of_spki(&old.subject_public_key_info()) == *to {
        return Ok(None);
    }
    let rotation = Rotation::sign(
        id,
        &old.serialize_der(),
        &old.subject_public_key_info(),
        *to,
        now_secs(),
    )
    .map_err(|e| io::Error::other(e.to_string()))?;
    let mut kept = chain(data);
    kept.push(rotation.clone());
    write_chain(&dir, &kept)?;
    wipe(&key_path)?;
    let _ = std::fs::remove_file(dir.join(CERT_FILE));
    Ok(Some(rotation))
}

/// The fingerprint of the first certificate of a PEM file (a given certificate).
pub fn fingerprint_of_pem_file(path: &Path) -> io::Result<Fingerprint> {
    let cert = CertificateDer::from_pem_file(path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    Fingerprint::of_cert(&cert)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "certificate"))
}

/// The configuration of rustls (ring, http/1.1) of a certificate given: its chain (PEM) and its key (PEM).
pub fn given_config(cert: &Path, key: &Path) -> io::Result<Arc<rustls::ServerConfig>> {
    let invalid =
        |e: rustls_pki_types::pem::Error| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
    let chain = CertificateDer::pem_file_iter(cert)
        .map_err(invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let key = PrivateKeyDer::from_pem_file(key).map_err(invalid)?;
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| io::Error::other(e.to_string()))?
    .with_no_client_auth()
    .with_single_cert(chain, key)
    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

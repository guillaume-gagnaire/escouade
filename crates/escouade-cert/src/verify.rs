//! The client's half (§4.5): what it validates, never what the server says.
//!
//! 1. **A public certificate**: the chain validates for the name typed, with the authorities of the system and those of
//!    Réglages › Avancé › Réseau (the core's verifier, handed in as `public`). Nothing is pinned.
//! 2. **A server's own certificate**: the chain does not validate, and the certificate is auto-signed with the mark of
//!    Escouade ([`own_of`]). It is trusted pinned alone, after a proof of its fingerprint ([`crate::Proof`]).
//! 3. **Neither**: refused ([`Refusal::BadCertificate`]), never « continue anyway ».
//!
//! A connection is opened for one of three uses ([`Accept`]): the probe (it reads `/.well-known/escouade` and carries
//! nothing secret, so it accepts a server's own certificate to see it), and the two that carry secrets: public
//! validation alone for a server not pinned, the pinned fingerprint alone for a server pinned.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::{DigitallySignedStruct, SignatureScheme};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};

use crate::{
    own_of, rotation, Fingerprint, Kind, Own, Proof, ProofError, Proved, Refusal, Rotation,
    ServerId,
};

/// What the client saw of a server's certificate on a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Valid for the name, by a public authority (or one of the settings).
    Public { fingerprint: Fingerprint },
    /// A server's own certificate (auto-signed, with the mark of Escouade).
    Own(Own),
    /// Neither.
    Refused,
}

/// What a connection accepts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accept {
    /// The probe: a public certificate, or a server's own one seen (and noted); it carries nothing secret.
    Probe,
    /// A public certificate alone: a server not pinned.
    Public,
    /// This fingerprint alone: a server pinned.
    Pinned(Fingerprint),
}

/// The verifier of a connection to an Escouade server: the core's (`public`) first, then the rule of [`Accept`]. What
/// it saw is noted in `seen`.
#[derive(Debug)]
pub struct PinVerifier {
    public: Arc<dyn ServerCertVerifier>,
    accept: Accept,
    seen: Arc<Mutex<Option<Seen>>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinVerifier {
    pub fn new(
        public: Arc<dyn ServerCertVerifier>,
        accept: Accept,
        seen: Arc<Mutex<Option<Seen>>>,
    ) -> Self {
        PinVerifier {
            public,
            accept,
            seen,
            algorithms: rustls::crypto::ring::default_provider().signature_verification_algorithms,
        }
    }

    fn note(&self, seen: Seen) {
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(seen);
    }
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let presented = Fingerprint::of_cert(end).map_err(|_| {
            rustls::Error::InvalidCertificate(rustls::CertificateError::BadEncoding)
        })?;
        if let Accept::Pinned(pinned) = &self.accept {
            // The pin alone: neither a public certificate of another key, nor another server's own one.
            self.note(match own_of(end) {
                Some(own) => Seen::Own(own),
                None => Seen::Public {
                    fingerprint: presented,
                },
            });
            return if &presented == pinned {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::InvalidCertificate(
                    rustls::CertificateError::ApplicationVerificationFailure,
                ))
            };
        }
        match self
            .public
            .verify_server_cert(end, intermediates, name, ocsp, now)
        {
            Ok(ok) => {
                self.note(Seen::Public {
                    fingerprint: presented,
                });
                Ok(ok)
            }
            Err(e) => match own_of(end) {
                Some(own) => {
                    self.note(Seen::Own(own));
                    if self.accept == Accept::Probe {
                        Ok(ServerCertVerified::assertion())
                    } else {
                        Err(e)
                    }
                }
                None => {
                    self.note(Seen::Refused);
                    Err(e)
                }
            },
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// A client configuration of rustls (ring, http/1.1) that verifies by `accept`, noting what it saw in `seen`.
pub fn client_config(
    public: Arc<dyn ServerCertVerifier>,
    accept: Accept,
    seen: Arc<Mutex<Option<Seen>>>,
) -> rustls::ClientConfig {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut c = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring's protocol versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinVerifier::new(public, accept, seen)))
        .with_no_client_auth();
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    // No resumption: the pin (or the public validation) is checked at every connection, never skipped by a session
    // resumed from before a rotation.
    c.resumption = rustls::client::Resumption::disabled();
    c
}

/// The public verifier of a set of authorities (the servers' own tests, a client without the core's).
pub fn public_verifier(roots: rustls::RootCertStore) -> Arc<dyn ServerCertVerifier> {
    rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        Arc::new(rustls::crypto::ring::default_provider()),
    )
    .build()
    .expect("a verifier of these roots")
}

/// A server pinned.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub fingerprint: Fingerprint,
    pub server: ServerId,
    pub kind: Kind,
    /// Seconds since 1970, when it was pinned or last followed.
    pub since: u64,
}

/// What the client does with what it saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// A public certificate, nothing pinned: public validation alone.
    Public,
    /// The pinned certificate.
    Pinned(Fingerprint),
    /// A pinned server rotated, by statements signed from the pinned key: follow, without asking. `to` is the new
    /// pin, or None when it passed to a public certificate (nothing pinned any more).
    Followed {
        to: Option<Pin>,
    },
    /// A server's own certificate, not pinned: a proof is needed before any secret.
    NeedsProof(Own),
    Refused(Refusal),
}

/// What the client does, from what it saw (`seen`), the pin it holds (`pin`), and the chain of rotations the server
/// gave (`chain`, read from `/.well-known/escouade` on the probe). `host` names the server in a refusal.
pub fn decide(
    host: &str,
    pin: Option<&Pin>,
    seen: &Seen,
    chain: &[Rotation],
    now: u64,
) -> Decision {
    match (seen, pin) {
        (Seen::Refused, _) => Decision::Refused(Refusal::BadCertificate {
            host: host.to_string(),
        }),
        (Seen::Public { .. }, None) => Decision::Public,
        (Seen::Public { fingerprint }, Some(pin)) => {
            if rotation::follow(&pin.server, &pin.fingerprint, chain, fingerprint)
                && fingerprint != &pin.fingerprint
            {
                Decision::Followed { to: None }
            } else if fingerprint == &pin.fingerprint {
                Decision::Pinned(pin.fingerprint)
            } else {
                Decision::Refused(Refusal::ChangedUnsigned {
                    host: host.to_string(),
                })
            }
        }
        (Seen::Own(own), None) => Decision::NeedsProof(own.clone()),
        (Seen::Own(own), Some(pin)) => {
            if own.fingerprint == pin.fingerprint {
                Decision::Pinned(pin.fingerprint)
            } else if own.server == pin.server
                && rotation::follow(&pin.server, &pin.fingerprint, chain, &own.fingerprint)
            {
                Decision::Followed {
                    to: Some(Pin {
                        fingerprint: own.fingerprint,
                        server: own.server,
                        kind: own.kind,
                        since: now,
                    }),
                }
            } else {
                Decision::Refused(Refusal::ChangedUnsigned {
                    host: host.to_string(),
                })
            }
        }
    }
}

/// The key of a server in the pins: its host and its port (`team.acme.fr:443`, `[fd00::5]:8443`).
pub fn origin_of(url: &str) -> Option<String> {
    let scheme = url.split_once("://")?.0.to_ascii_lowercase();
    let host = crate::refusal::host_of(url)?;
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let port = match authority.rsplit_once(':') {
        Some((before, p))
            if !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (!authority.starts_with('[') || before.ends_with(']')) =>
        {
            p.parse::<u16>().ok()?
        }
        _ => match scheme.as_str() {
            "https" | "wss" => 443,
            "http" | "ws" => 80,
            _ => return None,
        },
    };
    Some(if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    })
}

/// The pinned fingerprints, by server ([`origin_of`]), in a file of the client's data.
///
/// **A file that is there and cannot be read is not « no pins »** (ESC-909): the servers that had their own certificate
/// are not known any more, and a public one in its place would pass. The store is then `lost`: a server is reached only
/// once proved again, by its fingerprint, or by the person's word that its certificate is public
/// ([`PinStore::doubts`]). It stays so over a restart, until each server used is proved.
#[derive(Debug)]
pub struct PinStore {
    path: Option<PathBuf>,
    kept: Mutex<Kept>,
}

#[derive(Clone, Debug, Default)]
struct Kept {
    pins: BTreeMap<String, Pin>,
    lost: bool,
    /// While lost: the servers the person said have a public certificate.
    public: BTreeSet<String>,
    /// The file on the disk is the one that cannot be read: put aside at the first writing, never erased.
    aside: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct PinsFile {
    #[serde(default)]
    servers: BTreeMap<String, Pin>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lost: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    public: BTreeSet<String>,
}

/// The file read: None when there is none. Another program holding it for an instant is waited for.
fn read_pins(path: &Path) -> std::io::Result<Option<PinsFile>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Ok(bytes) => {
                return serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(std::io::Error::other)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if tries == 5 => return Err(e),
            Err(_) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

impl PinStore {
    /// The pins kept in `path`: none when it is absent, lost when it cannot be read.
    pub fn open(path: &Path) -> Self {
        let kept = match read_pins(path) {
            Ok(file) => {
                let f = file.unwrap_or_default();
                Kept {
                    pins: f.servers,
                    lost: f.lost,
                    public: f.public,
                    aside: false,
                }
            }
            Err(e) => {
                log::error!(
                    "tls pins: {} cannot be read ({e}): each server is to be proved again",
                    path.display()
                );
                Kept {
                    lost: true,
                    aside: true,
                    ..Kept::default()
                }
            }
        };
        PinStore {
            path: Some(path.to_path_buf()),
            kept: Mutex::new(kept),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether `origin` is to be proved again before anything goes to it: the pins were lost, it has none since, and the
    /// person did not say its certificate is public.
    pub fn doubts(&self, origin: &str) -> bool {
        let k = self.lock();
        k.lost && !k.pins.contains_key(origin) && !k.public.contains(origin)
    }

    /// The person says `origin` has a public certificate: what a lost file of pins no longer tells.
    pub fn confirm_public(&self, origin: &str) -> std::io::Result<()> {
        self.change(|k| {
            if k.lost {
                k.public.insert(origin.to_string());
            }
        })
    }

    /// Pins in memory alone (tests).
    pub fn in_memory() -> Self {
        PinStore {
            path: None,
            kept: Mutex::new(Kept::default()),
        }
    }

    pub fn get(&self, origin: &str) -> Option<Pin> {
        self.lock().pins.get(origin).cloned()
    }

    pub fn all(&self) -> BTreeMap<String, Pin> {
        self.lock().pins.clone()
    }

    /// `origin` pinned to `pin` (None: no longer pinned), and the file written.
    pub fn set(&self, origin: &str, pin: Option<Pin>) -> std::io::Result<()> {
        self.change(|k| {
            k.public.remove(origin);
            match pin {
                Some(p) => k.pins.insert(origin.to_string(), p),
                None => k.pins.remove(origin),
            };
        })
    }

    fn change(&self, what: impl FnOnce(&mut Kept)) -> std::io::Result<()> {
        let mut k = self.lock();
        what(&mut k);
        let Some(path) = &self.path else {
            return Ok(());
        };
        let file = PinsFile {
            servers: k.pins.clone(),
            lost: k.lost,
            public: k.public.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes)?;
        if k.aside {
            let aside = path.with_extension("json.unreadable");
            // A copy first: at no moment is there no file, which would say « nothing lost ».
            std::fs::copy(path, &aside)
                .map(drop)
                .or_else(|_| std::fs::rename(path, &aside))?;
            k.aside = false;
        }
        std::fs::rename(&tmp, path)
    }

    /// What `decision` changes in the pins of `origin`: a rotation followed. Nothing else is pinned here: a pin is
    /// born of a proof alone ([`PinStore::prove`]).
    pub fn apply(&self, origin: &str, decision: &Decision) -> std::io::Result<()> {
        match decision {
            Decision::Followed { to } => {
                match to {
                    Some(p) => log::info!(
                        "tls pins: {origin} rotated its certificate, signed by the old key: now {}",
                        p.fingerprint
                    ),
                    None => log::info!(
                        "tls pins: {origin} passed to a public certificate, signed by its old key: no longer pinned"
                    ),
                }
                self.set(origin, to.clone())?;
                match to {
                    Some(_) => Ok(()),
                    // Its old key signed the passage: no doubt left on it, the pins lost or not.
                    None => self.confirm_public(origin),
                }
            }
            _ => Ok(()),
        }
    }

    /// The proof checked against the certificate presented (`own`, seen on this connection), then the server pinned:
    /// nothing is pinned when it does not hold.
    pub fn prove(
        &self,
        origin: &str,
        own: &Own,
        proof: &Proof<'_>,
        now: u64,
    ) -> Result<Proved, ProofError> {
        let proved = proof.check(own)?;
        self.set(
            origin,
            Some(Pin {
                fingerprint: own.fingerprint,
                server: own.server,
                kind: own.kind,
                since: now,
            }),
        )
        .map_err(|e| {
            log::warn!("tls pins: {origin} not written: {e}");
            ProofError::Unreadable
        })?;
        log::info!("tls pins: {origin} pinned to {}", own.fingerprint);
        Ok(proved)
    }

    /// What a connection that carries secrets to `origin` accepts: its pin, else a public certificate alone.
    pub fn accept_for(&self, origin: &str) -> Accept {
        match self.get(origin) {
            Some(pin) => Accept::Pinned(pin.fingerprint),
            None => Accept::Public,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ESC-909: a file of pins that cannot be read is not « no pins »: a server is doubted until it is proved again, over a
    /// restart too, and the file is put aside, never erased.
    #[test]
    fn a_file_of_pins_that_cannot_be_read_doubts_every_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server-pins.json");
        let (a, b) = ("team.acme.fr:443", "run.acme.fr:443");
        assert!(!PinStore::open(&path).doubts(a), "no file: nothing lost");
        std::fs::write(&path, b"{ \"servers\": { cut").unwrap();
        let store = PinStore::open(&path);
        assert!(store.doubts(a) && store.doubts(b));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{ \"servers\": { cut",
            "opening writes nothing"
        );
        let pin = Pin {
            fingerprint: crate::Fingerprint([7; 32]),
            server: crate::ServerId([1; 16]),
            kind: crate::Kind::Team,
            since: 1,
        };
        store.set(a, Some(pin.clone())).unwrap();
        assert!(!store.doubts(a), "proved again");
        assert!(store.doubts(b));
        assert_eq!(
            std::fs::read(path.with_extension("json.unreadable")).unwrap(),
            b"{ \"servers\": { cut"
        );
        // Over a restart: still lost for the other, until the person says its certificate is public.
        let store = PinStore::open(&path);
        assert_eq!(store.get(a), Some(pin));
        assert!(store.doubts(b));
        store.confirm_public(b).unwrap();
        assert!(!PinStore::open(&path).doubts(b));
        // Removed, then added again: to prove again.
        store.set(b, None).unwrap();
        assert!(store.doubts(b));
    }

    #[test]
    fn origins() {
        assert_eq!(
            origin_of("https://team.acme.fr").as_deref(),
            Some("team.acme.fr:443")
        );
        assert_eq!(
            origin_of("https://Team.Acme.fr:8443/v1?x").as_deref(),
            Some("team.acme.fr:8443")
        );
        assert_eq!(
            origin_of("wss://[fd00::5]:46480/remote").as_deref(),
            Some("[fd00::5]:46480")
        );
        assert_eq!(
            origin_of("https://[fd00::5]/").as_deref(),
            Some("[fd00::5]:443")
        );
        assert_eq!(
            origin_of("http://127.0.0.1:4120").as_deref(),
            Some("127.0.0.1:4120")
        );
        assert_eq!(origin_of("team.acme.fr"), None);
    }
}

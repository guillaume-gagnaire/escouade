//! EX-0 (docs/TEAM-MULTI.md § 4.5): the server's own certificate, its proofs, its rotation, the client's decision, and
//! the way to a server that sends nothing secret before a proof, on a TLS server that notes every request it reads.

use std::sync::{Arc, Mutex};

use escouade_cert::client::{prove, reach, secure, ProveError, ReachError, Reached, Way};
use escouade_cert::own::{self, OwnCert};
use escouade_cert::proof::{claim_line, claim_mac, read_claim_key};
use escouade_cert::verify::{origin_of, public_verifier};
use escouade_cert::{
    decide, own_of, rotation, Decision, Fingerprint, Kind, Pin, PinStore, Proof, ProofError,
    Refusal, Rotation, Seen, ServerId, TlsMode, WellKnown,
};
use rustls_pki_types::pem::PemObject;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A fictitious secret: what must never leave before a proof.
const SECRET: &str = "TEST-SECRET-0000";

fn names() -> Vec<String> {
    vec![
        "localhost".into(),
        "127.0.0.1".into(),
        "vm.tailnet.test".into(),
    ]
}

#[test]
fn the_own_certificate_is_drawn_once_kept_in_the_data_folder_and_marked() {
    let data = tempfile::tempdir().unwrap();
    let (cert, drawn) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    assert!(drawn);
    let dir = data.path().join(own::DIR);
    for f in [own::KEY_FILE, own::CERT_FILE, own::ID_FILE] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    // Auto-signed by ECDSA P-256 (own_of checks the signature with P-256), marked with its kind and its id.
    let der = cert.cert_der();
    let seen = own_of(&der).expect("a server's own certificate");
    assert_eq!(seen.kind, Kind::Team);
    assert_eq!(seen.server, cert.id());
    assert_eq!(seen.fingerprint, cert.fingerprint());
    let (_, parsed) = x509_parser::parse_x509_certificate(&der).unwrap();
    assert_eq!(
        parsed
            .subject()
            .iter_common_name()
            .next()
            .unwrap()
            .as_str()
            .unwrap(),
        format!("escouade-team-server {}", cert.id().hex())
    );
    // 20 years.
    let validity = parsed.validity();
    let days = (validity.not_after.timestamp() - validity.not_before.timestamp()) / 86_400;
    assert!(days >= 20 * 365, "{days} days");
    // Its names: those asked, DNS and addresses.
    let sans = format!(
        "{:?}",
        parsed.subject_alternative_name().unwrap().unwrap().value
    );
    assert!(
        sans.contains("DNSName(\"vm.tailnet.test\")") && sans.contains("IPAddress([127, 0, 0, 1])"),
        "{sans}"
    );
    // Kept: the same key at the next start; the names changed, the certificate drawn again with the same key.
    let (again, drawn) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    assert!(!drawn);
    assert_eq!(again.fingerprint(), cert.fingerprint());
    let (renamed, drawn) =
        OwnCert::load_or_create(data.path(), Kind::Team, &["other.test".to_string()]).unwrap();
    assert!(!drawn);
    assert_eq!(renamed.fingerprint(), cert.fingerprint());
    assert_ne!(renamed.cert_der(), der);
    // The execution server's mark.
    let run = tempfile::tempdir().unwrap();
    let (run, _) = OwnCert::load_or_create(run.path(), Kind::Run, &names()).unwrap();
    assert_eq!(own_of(&run.cert_der()).unwrap().kind, Kind::Run);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join(own::KEY_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn names_of_the_variable_or_of_the_machine() {
    assert_eq!(
        own::names_of(" Team.Acme.fr, 10.0.0.5 [fd00::5] team.acme.fr."),
        vec!["team.acme.fr", "10.0.0.5", "fd00::5"]
    );
    let machine = own::machine_names();
    assert!(machine.contains(&"localhost".to_string()));
    assert!(machine.contains(&"127.0.0.1".to_string()));
    assert_eq!(
        own::host_names(&machine)
            .iter()
            .filter(|n| n.contains(':'))
            .count(),
        0
    );
}

#[test]
fn a_certificate_without_the_mark_or_not_auto_signed_is_no_server_s_own() {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    params.distinguished_name.push(
        rcgen::DnType::CommonName,
        "some-server 00112233445566778899aabbccddeeff",
    );
    assert!(own_of(params.self_signed(&key).unwrap().der()).is_none());
    // The mark, signed by another key than its own (an issuer that is not its subject).
    let (ca, ca_key) = test_ca();
    let mut marked = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    marked.distinguished_name.push(
        rcgen::DnType::CommonName,
        "escouade-server 00112233445566778899aabbccddeeff",
    );
    let leaf_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let issuer = rcgen::Issuer::from_params(&ca, &ca_key);
    assert!(own_of(marked.signed_by(&leaf_key, &issuer).unwrap().der()).is_none());
}

#[test]
fn each_proof_true_and_false() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Run, &names()).unwrap();
    let own = own_of(&cert.cert_der()).unwrap();
    let other = Fingerprint::of_spki(b"another key");

    // The claim code of the log, with its short fingerprint.
    let line = format!(
        "Code de prise : {}",
        claim_line("H4NQ-7X2K-PM", &own.fingerprint)
    );
    let proved = Proof::LogLine(&line).check(&own).unwrap();
    assert_eq!(proved.code.as_deref(), Some("H4NQ-7X2K-PM"));
    let wrong = format!("Code de prise : {}", claim_line("H4NQ-7X2K-PM", &other));
    assert_eq!(
        Proof::LogLine(&wrong).check(&own),
        Err(ProofError::Mismatch)
    );
    assert_eq!(
        Proof::LogLine("Code de prise : H4NQ-7X2K-PM").check(&own),
        Err(ProofError::Unreadable)
    );

    // The MAC of ESCOUADE_CLAIM_KEY (a fictitious key of 32 bytes).
    let key = read_claim_key(&"ab".repeat(32)).unwrap();
    let mac = claim_mac(&key, &own.server, &own.fingerprint);
    assert!(Proof::ClaimMac {
        key: &key,
        mac: &mac
    }
    .check(&own)
    .is_ok());
    let other_key = read_claim_key(&"cd".repeat(32)).unwrap();
    assert_eq!(
        Proof::ClaimMac {
            key: &other_key,
            mac: &mac
        }
        .check(&own),
        Err(ProofError::Mismatch)
    );
    let of_other = claim_mac(&key, &own.server, &other);
    assert_eq!(
        Proof::ClaimMac {
            key: &key,
            mac: &of_other
        }
        .check(&own),
        Err(ProofError::Mismatch)
    );
    let of_another_server = claim_mac(&key, &ServerId([7; 16]), &own.fingerprint);
    assert_eq!(
        Proof::ClaimMac {
            key: &key,
            mac: &of_another_server
        }
        .check(&own),
        Err(ProofError::Mismatch)
    );
    assert_eq!(
        Proof::ClaimMac {
            key: b"short",
            mac: &mac
        }
        .check(&own),
        Err(ProofError::Unreadable)
    );
    assert!(read_claim_key("not a key").is_none());

    // The fingerprint pasted from the log, whole or short.
    let whole = own.fingerprint.display();
    assert!(Proof::Pasted(&whole).check(&own).is_ok());
    assert!(Proof::Pasted(&own.fingerprint.short()).check(&own).is_ok());
    assert_eq!(
        Proof::Pasted(&other.display()).check(&own),
        Err(ProofError::Mismatch)
    );
    assert_eq!(
        Proof::Pasted("hello").check(&own),
        Err(ProofError::Unreadable)
    );

    // A fingerprint known by an authenticated way (the team's card, an invitation).
    assert!(Proof::Known(own.fingerprint).check(&own).is_ok());
    assert_eq!(Proof::Known(other).check(&own), Err(ProofError::Mismatch));
}

#[test]
fn the_rotation_is_signed_by_the_old_key_and_the_old_key_erased() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    let old = cert.fingerprint();
    let old_key = std::fs::read(data.path().join(own::DIR).join(own::KEY_FILE)).unwrap();
    let r = cert.rotate().unwrap();
    assert!(r.verify());
    assert_eq!(r.old, old);
    assert_eq!(r.new, cert.fingerprint());
    assert_ne!(old, cert.fingerprint());
    assert_eq!(cert.chain(), vec![r.clone()]);
    let new_key = std::fs::read(data.path().join(own::DIR).join(own::KEY_FILE)).unwrap();
    assert_ne!(old_key, new_key);
    let left: Vec<_> = std::fs::read_dir(data.path().join(own::DIR))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !left
            .iter()
            .any(|f| f.contains("next") || f.ends_with(".tmp")),
        "{left:?}"
    );
    // Kept at the next start: the new key, the same id.
    let (again, _) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    assert_eq!(again.fingerprint(), cert.fingerprint());
    assert_eq!(again.id(), cert.id());
    // Followed from the old one, twice.
    let r2 = cert.rotate().unwrap();
    let chain = cert.chain();
    assert!(rotation::follow(&cert.id(), &old, &chain, &r2.new));
    assert!(rotation::follow(&cert.id(), &r.new, &chain, &r2.new));
    // Statements that do not hold: another signature, another server, another old key.
    let mut forged = chain.clone();
    forged[1].signature[10] ^= 1;
    assert!(!rotation::follow(&cert.id(), &old, &forged, &r2.new));
    assert!(!rotation::follow(&ServerId([1; 16]), &old, &chain, &r2.new));
    let stranger = Fingerprint::of_spki(b"a stranger");
    assert!(!rotation::follow(&cert.id(), &stranger, &chain, &r2.new));
    // A statement signed by an attacker's key for the pinned fingerprint: its key is not the pinned one.
    let attacker = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    use rcgen::PublicKeyData as _;
    let mut fake = Rotation::sign(
        cert.id(),
        &attacker.serialize_der(),
        &attacker.subject_public_key_info(),
        stranger,
        escouade_cert::now_secs(),
    )
    .unwrap();
    fake.old = r2.new;
    assert!(!fake.verify());
    assert!(!rotation::follow(&cert.id(), &r2.new, &[fake], &stranger));
}

#[test]
fn a_server_that_passes_to_a_given_certificate_signs_it_and_erases_its_own_key() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Run, &names()).unwrap();
    let old = cert.fingerprint();
    let public = Fingerprint::of_spki(b"the public certificate's key");
    let r = own::retire(data.path(), &public).unwrap().unwrap();
    assert!(r.verify());
    assert!(!data.path().join(own::DIR).join(own::KEY_FILE).exists());
    assert!(rotation::follow(
        &cert.id(),
        &old,
        &own::chain(data.path()),
        &public
    ));
    assert!(own::retire(data.path(), &public).unwrap().is_none());
}

fn pin_of(own: &escouade_cert::Own) -> Pin {
    Pin {
        fingerprint: own.fingerprint,
        server: own.server,
        kind: own.kind,
        since: 1,
    }
}

#[test]
fn the_decision_tells_public_own_and_refused() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    let own = own_of(&cert.cert_der()).unwrap();
    let public = Seen::Public {
        fingerprint: Fingerprint::of_spki(b"public"),
    };
    let host = "team.acme.fr";
    assert_eq!(decide(host, None, &public, &[], 0), Decision::Public);
    assert_eq!(
        decide(host, None, &Seen::Own(own.clone()), &[], 0),
        Decision::NeedsProof(own.clone())
    );
    let refused = decide(host, None, &Seen::Refused, &[], 0);
    assert_eq!(
        refused,
        Decision::Refused(Refusal::BadCertificate { host: host.into() })
    );
    if let Decision::Refused(r) = refused {
        assert_eq!(
            r.text(true),
            "Le certificat de team.acme.fr n’est pas valable : Escouade ne s’y connecte pas."
        );
    }
    let pin = pin_of(&own);
    assert_eq!(
        decide(host, Some(&pin), &Seen::Own(own.clone()), &[], 0),
        Decision::Pinned(own.fingerprint)
    );

    // Rotated and signed: followed without asking.
    let r = cert.rotate().unwrap();
    let rotated = own_of(&cert.cert_der()).unwrap();
    assert_eq!(
        decide(
            host,
            Some(&pin),
            &Seen::Own(rotated.clone()),
            std::slice::from_ref(&r),
            9
        ),
        Decision::Followed {
            to: Some(Pin {
                fingerprint: rotated.fingerprint,
                server: rotated.server,
                kind: Kind::Team,
                since: 9
            })
        }
    );
    // Changed without a signature: refused, with the words of § 4.4.
    let unsigned = decide(host, Some(&pin), &Seen::Own(rotated.clone()), &[], 9);
    assert_eq!(
        unsigned,
        Decision::Refused(Refusal::ChangedUnsigned { host: host.into() })
    );
    if let Decision::Refused(r) = unsigned {
        assert_eq!(
            r.text(true),
            "Le certificat de team.acme.fr a changé sans être signé par l’ancien. Ce n’est peut-être pas ton serveur. S’il a été réinstallé, retire-le et ajoute-le de nouveau."
        );
    }
    // A false chain: refused.
    let mut forged = r.clone();
    forged.signature[5] ^= 1;
    assert!(matches!(
        decide(host, Some(&pin), &Seen::Own(rotated.clone()), &[forged], 9),
        Decision::Refused(Refusal::ChangedUnsigned { .. })
    ));
    // Another server's own certificate (reinstalled: another id), even with a chain: refused.
    let other = tempfile::tempdir().unwrap();
    let (other, _) = OwnCert::load_or_create(other.path(), Kind::Team, &names()).unwrap();
    let stranger = own_of(&other.cert_der()).unwrap();
    assert!(matches!(
        decide(
            host,
            Some(&pin),
            &Seen::Own(stranger),
            std::slice::from_ref(&r),
            9
        ),
        Decision::Refused(Refusal::ChangedUnsigned { .. })
    ));
    // A pinned server passed to a public certificate, signed: no longer pinned. Unsigned: refused.
    let public_fp = Fingerprint::of_spki(b"public key of the domain");
    let to_public = own::retire(data.path(), &public_fp).unwrap().unwrap();
    let rotated_pin = pin_of(&rotated);
    assert_eq!(
        decide(
            host,
            Some(&rotated_pin),
            &Seen::Public {
                fingerprint: public_fp
            },
            &[r, to_public],
            9
        ),
        Decision::Followed { to: None }
    );
    assert!(matches!(
        decide(
            host,
            Some(&rotated_pin),
            &Seen::Public {
                fingerprint: public_fp
            },
            &[],
            9
        ),
        Decision::Refused(Refusal::ChangedUnsigned { .. })
    ));
}

#[test]
fn the_pins_are_kept_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server-pins.json");
    let pin = Pin {
        fingerprint: Fingerprint::of_spki(b"k"),
        server: ServerId([3; 16]),
        kind: Kind::Run,
        since: 5,
    };
    PinStore::open(&path)
        .set("vm.tailnet.test:46480", Some(pin.clone()))
        .unwrap();
    let again = PinStore::open(&path);
    assert_eq!(again.get("vm.tailnet.test:46480"), Some(pin));
    again.set("vm.tailnet.test:46480", None).unwrap();
    assert_eq!(PinStore::open(&path).get("vm.tailnet.test:46480"), None);
}

// ---- The way to a server, against a TLS server that notes what it reads. ----

fn test_ca() -> (rcgen::CertificateParams, rcgen::KeyPair) {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Test authority");
    (params, key)
}

/// An authority of the « system » and a certificate it signed for 127.0.0.1: a public certificate.
fn public_pair() -> (rustls::RootCertStore, Arc<rustls::ServerConfig>) {
    let (ca, ca_key) = test_ca();
    let ca_cert = ca.self_signed(&ca_key).unwrap();
    let leaf_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let leaf = rcgen::CertificateParams::new(vec!["127.0.0.1".into()]).unwrap();
    let issuer = rcgen::Issuer::from_params(&ca, &ca_key);
    let leaf = leaf.signed_by(&leaf_key, &issuer).unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(ca_cert.der().clone()).unwrap();
    let key = rustls_pki_types::PrivateKeyDer::from_pem_slice(leaf_key.serialize_pem().as_bytes())
        .unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![leaf.der().clone()], key)
    .unwrap();
    (roots, Arc::new(config))
}

/// Some authority of the « system » that signed none of the servers' own certificates.
fn some_roots() -> rustls::RootCertStore {
    public_pair().0
}

struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
    well_known: Arc<Mutex<WellKnown>>,
}

impl Server {
    fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.port)
    }
    fn requests(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

/// A TLS server of `config` that answers `/.well-known/escouade` and `ok` to anything else, and notes each request
/// whole (head and body) that it reads.
async fn serve(config: Arc<rustls::ServerConfig>, well_known: WellKnown) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let well_known = Arc::new(Mutex::new(well_known));
    let acceptor = tokio_rustls::TlsAcceptor::from(config);
    let (s, w) = (seen.clone(), well_known.clone());
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let (acceptor, s, w) = (acceptor.clone(), s.clone(), w.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let head_end = loop {
                    let Ok(n) = tls.read(&mut chunk).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
                let length = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                while buf.len() < head_end + length {
                    let Ok(n) = tls.read(&mut chunk).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let text = String::from_utf8_lossy(&buf).into_owned();
                s.lock().unwrap().push(text.clone());
                let body = if text.starts_with("GET /.well-known/escouade ") {
                    serde_json::to_string(&*w.lock().unwrap()).unwrap()
                } else {
                    "ok".to_string()
                };
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(answer.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    Server {
        port,
        seen,
        well_known,
    }
}

fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().no_proxy()
}

fn way<'a>(pins: &'a PinStore, roots: rustls::RootCertStore) -> Way<'a> {
    Way {
        pins,
        public: public_verifier(roots),
        builder: &builder,
    }
}

fn own_well_known(cert: &OwnCert) -> WellKnown {
    WellKnown {
        escouade: "run".into(),
        protocol: Some(3),
        min_protocol: Some(1),
        claimable: None,
        owner: None,
        features: Vec::new(),
        tls: Some(TlsMode::Own),
        rotations: cert.chain(),
    }
}

fn no_secret_in(requests: &[String]) {
    for r in requests {
        assert!(!r.contains(SECRET), "a secret left: {r}");
        assert!(!r.contains("authorization"), "a token left: {r}");
        assert!(!r.contains("cookie"), "a cookie left: {r}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_secret_leaves_for_a_server_s_own_certificate_before_a_proof() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Run, &names()).unwrap();
    let server = serve(cert.server_config(), own_well_known(&cert)).await;
    let pins = PinStore::in_memory();
    let way = way(&pins, some_roots());
    let url = server.url();

    // The probe: a server's own certificate, no proof yet.
    let Reached::NeedsProof {
        own,
        well_known,
        refusal,
    } = reach(&way, &url).await.unwrap()
    else {
        panic!("a proof is needed")
    };
    assert_eq!(own.fingerprint, cert.fingerprint());
    assert_eq!(well_known.unwrap().tls, Some(TlsMode::Own));
    assert_eq!(
        refusal,
        Refusal::NeedsProof {
            host: "127.0.0.1".into()
        }
    );
    // The client that carries secrets refuses the server not pinned: the secret does not leave.
    let secure_client = secure(&way, &url).unwrap().client;
    assert!(secure_client
        .post(format!("{url}/claim"))
        .body(SECRET)
        .send()
        .await
        .is_err());
    // A false proof: nothing pinned, nothing sent.
    let other = Fingerprint::of_spki(b"another key");
    let wrong = format!("Code de prise : {}", claim_line(SECRET, &other));
    assert!(matches!(
        prove(&way, &url, &Proof::LogLine(&wrong)).await,
        Err(ProveError::Proof(ProofError::Mismatch))
    ));
    assert!(pins.all().is_empty());
    let requests = server.requests();
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|r| r.starts_with("GET /.well-known/escouade ")),
        "{requests:?}"
    );
    no_secret_in(&requests);

    // The true proof: pinned, then the code leaves, on the pinned client alone.
    let line = format!(
        "Code de prise : {}",
        claim_line(SECRET, &cert.fingerprint())
    );
    let (ready, proved) = prove(&way, &url, &Proof::LogLine(&line)).await.unwrap();
    assert_eq!(proved.code.as_deref(), Some(SECRET));
    assert_eq!(
        pins.get(&origin_of(&url).unwrap()).unwrap().fingerprint,
        cert.fingerprint()
    );
    let answer = ready
        .client
        .post(format!("{url}/claim"))
        .body(proved.code.unwrap())
        .send()
        .await
        .unwrap();
    assert!(answer.status().is_success());
    assert!(server.requests().last().unwrap().contains(SECRET));
    // Next time, no proof: pinned.
    assert!(matches!(
        reach(&way, &url).await.unwrap(),
        Reached::Ready(_)
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_certificate_is_reached_without_a_pin_and_a_false_one_refused() {
    let (roots, config) = public_pair();
    let server = serve(
        config,
        WellKnown {
            escouade: "team".into(),
            tls: Some(TlsMode::Public),
            ..Default::default()
        },
    )
    .await;
    let pins = PinStore::in_memory();
    let url = server.url();
    let reached = reach(&way(&pins, roots), &url).await.unwrap();
    let Reached::Ready(ready) = reached else {
        panic!("public")
    };
    assert!(matches!(ready.seen, Some(Seen::Public { .. })));
    assert!(pins.all().is_empty());
    assert!(ready.client.get(format!("{url}/x")).send().await.is_ok());

    // The same certificate without its authority, and no mark of Escouade: refused, nothing sent but the probe.
    let reached = reach(&way(&pins, some_roots()), &url).await;
    let Err(ReachError::Refused(r)) = reached else {
        panic!("refused")
    };
    assert_eq!(
        r,
        Refusal::BadCertificate {
            host: "127.0.0.1".into()
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_rotation_is_followed_and_an_unsigned_change_refused() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    let server = serve(cert.server_config(), own_well_known(&cert)).await;
    let pins = PinStore::in_memory();
    let way = way(&pins, some_roots());
    let url = server.url();
    let origin = origin_of(&url).unwrap();
    let pasted = cert.fingerprint().display();
    prove(&way, &url, &Proof::Pasted(&pasted)).await.unwrap();

    // Rotated: the server serves the new certificate and its chain; the client follows without asking.
    cert.rotate().unwrap();
    *server.well_known.lock().unwrap() = own_well_known(&cert);
    let Reached::Ready(ready) = reach(&way, &url).await.unwrap() else {
        panic!("followed")
    };
    assert_eq!(pins.get(&origin).unwrap().fingerprint, cert.fingerprint());
    assert!(ready.client.get(format!("{url}/x")).send().await.is_ok());

    // Rotated again, the chain false: refused, the pin kept.
    let pinned = cert.fingerprint();
    let mut forged = cert.chain();
    cert.rotate().unwrap();
    let mut last = cert.chain().pop().unwrap();
    last.signature[3] ^= 1;
    forged.push(last);
    server.well_known.lock().unwrap().rotations = forged;
    let Err(ReachError::Refused(r)) = reach(&way, &url).await else {
        panic!("refused")
    };
    assert_eq!(
        r,
        Refusal::ChangedUnsigned {
            host: "127.0.0.1".into()
        }
    );
    assert_eq!(pins.get(&origin).unwrap().fingerprint, pinned);

    // Changed without a statement at all: refused, and the client that carries secrets does not connect.
    server.well_known.lock().unwrap().rotations = Vec::new();
    let Err(ReachError::Refused(r)) = reach(&way, &url).await else {
        panic!("refused")
    };
    assert!(r
        .text(true)
        .starts_with("Le certificat de 127.0.0.1 a changé sans être signé par l’ancien."));
    let before = server.requests().len();
    assert!(secure(&way, &url)
        .unwrap()
        .client
        .post(format!("{url}/x"))
        .body(SECRET)
        .send()
        .await
        .is_err());
    assert_eq!(server.requests().len(), before);
    no_secret_in(&server.requests());
}

/// A TLS server of `config` that gives `answer` to each request, and counts them.
async fn answering(config: Arc<rustls::ServerConfig>, answer: String) -> (String, Arc<Mutex<u32>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let count = Arc::new(Mutex::new(0));
    let (n, acceptor) = (count.clone(), tokio_rustls::TlsAcceptor::from(config));
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, n, answer) = (acceptor.clone(), n.clone(), answer.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut chunk = [0u8; 4096];
                if tls.read(&mut chunk).await.unwrap_or(0) > 0 {
                    *n.lock().unwrap() += 1;
                    let _ = tls.write_all(answer.as_bytes()).await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });
    (url, count)
}

/// An address that sends elsewhere is refused, with where it sends, its query left out; nothing is asked there, whether
/// the server is known or not. An answer too long is refused too (ESC-909).
#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_is_said_never_followed_and_an_answer_too_long_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let (cert, _) = OwnCert::load_or_create(data.path(), Kind::Team, &names()).unwrap();
    let ok = "HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok".to_string();
    let (elsewhere, asked) = answering(cert.server_config(), ok).await;
    let sends = format!(
        "HTTP/1.1 302 Found\r\nlocation: {elsewhere}/accueil?jeton=x\r\ncontent-length: 0\r\n\r\n"
    );
    let (url, first) = answering(cert.server_config(), sends).await;
    let pins = PinStore::in_memory();
    let way = way(&pins, some_roots());
    let refused = |r: Result<Reached, ReachError>| match r {
        Err(ReachError::Refused(Refusal::Redirects { to, .. })) => to,
        _ => panic!("not refused as a redirect"),
    };
    assert_eq!(
        refused(reach(&way, &url).await),
        format!("{elsewhere}/accueil")
    );
    pins.set(
        &origin_of(&url).unwrap(),
        Some(pin_of(&own_of(&cert.cert_der()).unwrap())),
    )
    .unwrap();
    assert_eq!(
        refused(reach(&way, &url).await),
        format!("{elsewhere}/accueil")
    );
    // The client that carries the secrets neither.
    let client = secure(&way, &url).unwrap().client;
    let reply = client.post(format!("{url}/v2/x")).send().await.unwrap();
    assert_eq!(reply.status(), 302);
    assert!(*first.lock().unwrap() >= 3);
    assert_eq!(*asked.lock().unwrap(), 0, "nothing asked where it sends");

    let long = "x".repeat(escouade_cert::client::MAX_ANSWER + 1);
    let long = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{long}",
        long.len()
    );
    let (url, _) = answering(cert.server_config(), long).await;
    assert!(matches!(reach(&way, &url).await, Err(ReachError::Net(e)) if e.contains("larger")));
}

#[tokio::test]
async fn http_is_refused_but_to_localhost() {
    let pins = PinStore::in_memory();
    let way = way(&pins, some_roots());
    for url in [
        "http://10.0.0.5:8443",
        "http://team.acme.fr",
        "ws://vm.tailnet.test/remote",
    ] {
        let Err(ReachError::Refused(r)) = reach(&way, url).await else {
            panic!("{url}")
        };
        assert_eq!(r, Refusal::Http);
        assert!(matches!(
            secure(&way, url),
            Err(ReachError::Refused(Refusal::Http))
        ));
    }
    assert!(secure(&way, "http://127.0.0.1:4120").is_ok());
    assert!(secure(&way, "http://localhost:4120").is_ok());
}

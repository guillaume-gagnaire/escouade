//! The names on the loopback (RP-7) against a fake connector: a client that ignores every proxy (it opens its socket
//! itself, to the address its « /etc/hosts » gives the name, as `extra_hosts` makes it in the image) speaks TLS to a
//! host of a fake company's network through the gate, which passes the bytes as they are: the certificate is checked
//! end to end, by the name. The addresses stay from one start to the next; a host taken out of the list is no longer
//! listened on, a new one is; a connector cut or a ceiling refuse, journaled. Nothing here leaves the machine.
//!
//! The listeners are on `127.77.x.y`: Linux and Windows route the whole of `127.0.0.0/8` to the loopback, macOS only
//! `127.0.0.1` (without an alias): there these tests say so and pass.

use escouade_gate::connectors::Opening;
use escouade_gate::*;
use parking_lot::Mutex;
use rustls_pki_types::ServerName;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const NEXUS: &str = "nexus.acme.internal";
const GITLAB: &str = "gitlab.acme.internal";

/// Whether this system listens on `127.77.x.y` (not macOS without an alias).
fn on_the_loopback() -> bool {
    let ok = std::net::TcpListener::bind("127.77.0.1:0").is_ok();
    if !ok {
        eprintln!("127.77.0.0/16 is not on the loopback here: skipped");
    }
    ok
}

/// A port free on the address of `name`.
fn free_port(name: &str) -> u16 {
    let l = std::net::TcpListener::bind((loopback::address(name), 0)).unwrap();
    l.local_addr().unwrap().port()
}

/// The fake company's network: a name is joined at the address the fake's DNS gives it.
struct Fake {
    known: Mutex<Known>,
    dns: Mutex<BTreeMap<String, SocketAddr>>,
    opened: Mutex<Vec<Ask>>,
}

impl Fake {
    fn new(ceiling: &[String]) -> Arc<Self> {
        Arc::new(Self {
            known: Mutex::new(Known {
                id: "acme".into(),
                name: "Acme".into(),
                reach: Reach::Up,
                ceiling: ceiling.iter().map(|p| Pattern::parse(p).unwrap()).collect(),
            }),
            dns: Mutex::default(),
            opened: Mutex::default(),
        })
    }
}

struct Plugged(Arc<Fake>);

impl Connectors for Plugged {
    fn known(&self) -> Vec<Known> {
        vec![self.0.known.lock().clone()]
    }

    fn open(&self, _: &str, ask: Ask) -> Opening {
        let me = self.0.clone();
        Box::pin(async move {
            if let Reach::Down { since_ms } = me.known.lock().reach {
                return Err(Failed::Down { since_ms });
            }
            let at = me.dns.lock().get(&ask.host).copied();
            me.opened.lock().push(ask);
            let at = at.ok_or_else(|| Failed::Broken("no such name".into()))?;
            let s = TcpStream::connect(at)
                .await
                .map_err(|e| Failed::Broken(e.to_string()))?;
            Ok(Box::new(s) as Flow)
        })
    }
}

/// A test authority, and a host in TLS for `name` signed by it, answering one HTTP request with its name.
struct Host {
    authority: rustls_pki_types::CertificateDer<'static>,
    addr: SocketAddr,
}

async fn tls_host(name: &str) -> Host {
    use rcgen::{
        BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair,
        KeyUsagePurpose,
    };
    let mut p = CertificateParams::new(Vec::<String>::new()).unwrap();
    p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    p.distinguished_name
        .push(DnType::CommonName, "Acme internal authority (test)");
    p.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let ca = CertifiedIssuer::self_signed(p, KeyPair::generate().unwrap()).unwrap();
    let key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec![name.to_string()])
        .unwrap()
        .signed_by(&key, &ca)
        .unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![leaf.der().clone()],
        rustls_pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let name = name.to_string();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let acceptor = acceptor.clone();
            let name = name.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(s).await else {
                    return;
                };
                let head = escouade_gate::pipe::read_head(&mut tls).await;
                if head.is_err() {
                    return;
                }
                let body = format!("hello from {name}");
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(answer.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    Host {
        authority: ca.der().clone(),
        addr,
    }
}

/// A client that ignores the proxies: it opens its socket itself, to `at` (what its hosts file gives `name`), and
/// checks the certificate against `authority`, for `name`. Its answer's body, or the TLS error.
async fn client(at: SocketAddr, name: &str, authority: &Host) -> Result<String, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(authority.authority.clone()).unwrap();
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let s = TcpStream::connect(at).await.map_err(|e| e.to_string())?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let mut tls = tokio::time::timeout(
        Duration::from_secs(10),
        connector.connect(ServerName::try_from(name.to_string()).unwrap(), s),
    )
    .await
    .map_err(|_| "timed out".to_string())?
    .map_err(|e| e.to_string())?;
    tls.write_all(format!("GET / HTTP/1.1\r\nHost: {name}\r\n\r\n").as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut got = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(10), tls.read_to_end(&mut got)).await;
    let got = String::from_utf8_lossy(&got).into_owned();
    Ok(got.split("\r\n\r\n").nth(1).unwrap_or_default().to_string())
}

fn lists(hosts: &[(&str, &str, u16)]) -> Lists {
    let mut l = Lists::default();
    for (p, h, port) in hosts {
        l.projects
            .entry(p.to_string())
            .or_default()
            .hosts
            .push(Allowed {
                host: h.to_string(),
                port: *port,
                connector: "acme".into(),
            });
    }
    l
}

async fn gate(fake: &Arc<Fake>, lists: Lists) -> Gate {
    let g = Gate::start(Config {
        lang: Lang::Fr,
        connectors: Arc::new(Plugged(fake.clone())),
        lists,
        outside: Outside::default(),
        port: 0,
    })
    .await
    .unwrap();
    g.set_loopback(true);
    g
}

async fn journal(gate: &Gate, n: usize) -> Vec<Entry> {
    for _ in 0..300 {
        let j = gate.journal();
        if j.len() >= n {
            return j;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the journal has {:?}", gate.journal());
}

fn target(host: &str, port: u16) -> Target {
    Target::new(host, port).unwrap()
}

#[tokio::test]
async fn a_client_that_ignores_proxies_speaks_tls_end_to_end_through_the_loopback() {
    if !on_the_loopback() {
        return;
    }
    let port = free_port(NEXUS);
    let host = tls_host(NEXUS).await;
    let fake = Fake::new(&[format!("{NEXUS}:{port}")]);
    fake.dns.lock().insert(NEXUS.into(), host.addr);
    let gate = gate(&fake, lists(&[("p1", "Nexus.Acme.Internal", port)])).await;
    // Where the gate listens is what extra_hosts says.
    let at = gate.loopback()[&target(NEXUS, port)];
    assert_eq!(at, SocketAddr::from((loopback::address(NEXUS), port)));
    assert_eq!(
        loopback::extra_hosts(&lists(&[("p1", NEXUS, port)])),
        vec![format!("{NEXUS}:{}", at.ip())]
    );
    let body = client(at, NEXUS, &host).await.unwrap();
    assert_eq!(body, format!("hello from {NEXUS}"));
    let opened = fake.opened.lock().clone();
    assert_eq!(
        opened,
        vec![Ask {
            host: NEXUS.into(),
            port,
            agent: "loopback".into(),
            project: "p1".into(),
        }]
    );
    let j = journal(&gate, 1).await;
    let e = &j[0];
    assert!(e.allowed, "{e:?}");
    assert_eq!((e.by, e.route), ("loopback", Route::Connector));
    assert_eq!((e.agent.as_str(), e.project.as_str()), ("loopback", "p1"));
    assert!(e.up > 0 && e.down > 0, "{e:?}");
    // The bytes went as they are: what the journal holds is no content, and the host's answer was in TLS.
    let shown = serde_json::to_string(&j).unwrap();
    assert!(!shown.contains("hello from"), "{shown}");
}

#[tokio::test]
async fn the_certificate_is_checked_by_the_name_not_by_the_gate() {
    if !on_the_loopback() {
        return;
    }
    let port = free_port(NEXUS);
    let host = tls_host(NEXUS).await;
    let fake = Fake::new(&[format!("{NEXUS}:{port}")]);
    fake.dns.lock().insert(NEXUS.into(), host.addr);
    let gate = gate(&fake, lists(&[("p1", NEXUS, port)])).await;
    let at = gate.loopback()[&target(NEXUS, port)];
    // A client that asks for another name at that address: the host's certificate is not for it, the client refuses.
    let err = client(at, "evil.example", &host).await.unwrap_err();
    assert!(
        err.to_lowercase().contains("certificate"),
        "refused by the certificate: {err}"
    );
}

#[tokio::test]
async fn the_addresses_stay_from_one_start_to_the_next() {
    if !on_the_loopback() {
        return;
    }
    let (pn, pg) = (free_port(NEXUS), free_port(GITLAB));
    let l = lists(&[("p1", NEXUS, pn), ("p2", GITLAB, pg)]);
    let fake = Fake::new(&[]);
    // The first gate, dropped at once: its ports closed, a new start listens at the same addresses.
    let first = gate(&fake, l.clone()).await.loopback();
    assert_eq!(first.len(), 2);
    for _ in 0..50 {
        let g = Gate::start(Config {
            lang: Lang::Fr,
            connectors: Arc::new(Plugged(fake.clone())),
            lists: l.clone(),
            outside: Outside::default(),
            port: 0,
        })
        .await
        .unwrap();
        let again = g.set_loopback(true);
        if again.len() == 2 {
            assert_eq!(again, first);
            assert_eq!(first[&target(NEXUS, pn)].ip(), loopback::address(NEXUS));
            assert_eq!(first[&target(GITLAB, pg)].ip(), loopback::address(GITLAB));
            return;
        }
        // The first gate's listeners are still closing: try again.
        drop(g);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never listened again at the same addresses");
}

#[tokio::test]
async fn a_host_taken_out_of_the_list_is_no_longer_listened_on_a_new_one_is() {
    if !on_the_loopback() {
        return;
    }
    let (pn, pg) = (free_port(NEXUS), free_port(GITLAB));
    let host = tls_host(GITLAB).await;
    let fake = Fake::new(&[]);
    fake.dns.lock().insert(GITLAB.into(), host.addr);
    let gate = gate(&fake, lists(&[("p1", NEXUS, pn)])).await;
    let nexus = gate.loopback()[&target(NEXUS, pn)];
    TcpStream::connect(nexus).await.expect("listened on");
    // The list changes: nexus out, gitlab in.
    gate.set_lists(lists(&[("p1", GITLAB, pg)]));
    let now = gate.loopback();
    assert!(!now.contains_key(&target(NEXUS, pn)));
    let gitlab = now[&target(GITLAB, pg)];
    let mut closed = false;
    for _ in 0..100 {
        if TcpStream::connect(nexus).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(closed, "the listener of a host out of the list is closed");
    assert_eq!(
        client(gitlab, GITLAB, &host).await.unwrap(),
        format!("hello from {GITLAB}")
    );
    // Turned off, nothing is listened on.
    assert!(gate.set_loopback(false).is_empty());
}

#[tokio::test]
async fn a_connector_cut_or_its_ceiling_refuse_journaled_as_the_gate_does() {
    if !on_the_loopback() {
        return;
    }
    let (pn, pg) = (free_port(NEXUS), free_port(GITLAB));
    // GitLab in the list, out of the ceiling.
    let fake = Fake::new(&[format!("{NEXUS}:{pn}")]);
    let gate = gate(&fake, lists(&[("p1", NEXUS, pn), ("p1", GITLAB, pg)])).await;
    let at = gate.loopback();
    let mut s = TcpStream::connect(at[&target(GITLAB, pg)]).await.unwrap();
    let mut got = Vec::new();
    let n = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut got))
        .await
        .expect("closed at once");
    assert!(n.map(|n| n == 0).unwrap_or(true), "nothing said in clear");
    let j = journal(&gate, 1).await;
    assert!(!j[0].allowed);
    assert_eq!(j[0].by, "loopback");
    assert_eq!(j[0].refusal, Some("not-in-ceiling"));
    // The connector cut: refused at once, said in the journal.
    fake.known.lock().reach = Reach::Down {
        since_ms: chrono::Utc::now().timestamp_millis() as u64,
    };
    let started = std::time::Instant::now();
    let mut s = TcpStream::connect(at[&target(NEXUS, pn)]).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut got)).await;
    assert!(started.elapsed() < Duration::from_secs(2), "at once");
    let j = journal(&gate, 2).await;
    assert_eq!(j[1].refusal, Some("connector-down"));
    assert!(j[1].reason.as_deref().unwrap().contains("injoignable"));
    assert!(fake.opened.lock().is_empty());
}

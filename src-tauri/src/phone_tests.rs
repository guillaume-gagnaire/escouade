//! The phone's tunnel (ESC-567, MO-2): a WireGuard peer of test, in Rust (the same stack the phone's side will use),
//! against the core without a window: the handshake, the API reached in the tunnel and refused out of it, an unknown
//! key unanswered, the key turned, the public address read again, the policy that turns it off, Tailscale. Every
//! address is the loopback: no test reaches the user's box (its gateway and STUN server are fakes here).

use crate::headless::Headless;
use crate::headless_tests::{data, wait};
use crate::phone::{nat, stack, tailscale, API_PORT, TUNNEL_ADDRESS};
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::remoteapi::server::{Limits, Listen, RemoteApi};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A free UDP port of the loopback (taken, then let go).
/// Free in TCP too: Tailscale's API takes the same number (another test of the suite may hold it).
fn free_udp() -> u16 {
    loop {
        let port = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        if std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok() {
            return port;
        }
    }
}

/// A core without a window, its API served as `listen` says, the phone's access attached to it, the network's
/// probes off; and a device « Téléphone » and its token.
async fn core(name: &str, listen: Listen) -> (Headless, Arc<RemoteApi>, String) {
    let (_dir, data) = data(name);
    let h = Headless::start(data).unwrap();
    let api = h.serve_remote_on(listen, Limits::default()).await.unwrap();
    h.core.phone.set_probes(nat::Probes::off());
    h.core
        .phone
        .set_tailscale_probe(tailscale::Probe::Given(None));
    h.core.phone.attach(&api);
    let (_, token) = api.devices().add("Téléphone").unwrap();
    (h, api, token)
}

/// The access turned on, on a free port: where its UDP socket is.
pub(crate) async fn turn_on(h: &Headless) -> SocketAddr {
    let port = free_udp();
    h.core
        .phone
        .set(&h.core, Some(true), Some(port), None)
        .await
        .unwrap();
    assert!(h.core.phone.running());
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// The core's public key, as the phone's config gives it.
fn core_key(h: &Headless) -> [u8; 32] {
    let key = crate::phone::stack::key_of(
        &std::fs::read_to_string(h.core.data.root().join(crate::phone::FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["publicKey"].as_str().map(str::to_string))
            .expect("the tunnel's public key"),
    );
    key.expect("a key of 32 bytes")
}

/// A phone of test: its own tunnel on a socket of the loopback, the core as its one peer.
struct Phone {
    tunnel: stack::Tunnel,
    public: [u8; 32],
}

impl Phone {
    fn new(core: SocketAddr, core_public: [u8; 32], address: Ipv4Addr) -> Self {
        let (private, public) = stack::new_key();
        Self::with_key(core, core_public, address, private, public)
    }

    fn with_key(
        core: SocketAddr,
        core_public: [u8; 32],
        address: Ipv4Addr,
        private: boringtun::x25519::StaticSecret,
        public: [u8; 32],
    ) -> Self {
        let std_socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        std_socket.set_nonblocking(true).unwrap();
        stack::tune_udp(&std_socket);
        let socket = tokio::net::UdpSocket::from_std(std_socket).unwrap();
        let tunnel = stack::Tunnel::start(
            socket,
            stack::Config {
                private,
                address,
                prefix: 24,
                listen: None,
                peers: vec![stack::PeerConfig {
                    id: "core".into(),
                    public: core_public,
                    address: TUNNEL_ADDRESS,
                    endpoint: Some(core),
                    keepalive: Some(25),
                }],
            },
            None,
        )
        .unwrap();
        Self { tunnel, public }
    }

    fn key(&self) -> String {
        stack::key_text(&self.public)
    }

    /// A TCP connection to the API in the tunnel, in `secs` at most.
    async fn reach(&self, secs: u64) -> Option<stack::TunnelStream> {
        tokio::time::timeout(
            Duration::from_secs(secs),
            self.tunnel
                .connect(SocketAddrV4::new(TUNNEL_ADDRESS, API_PORT)),
        )
        .await
        .ok()?
        .ok()
    }
}

type Ws = tokio_tungstenite::WebSocketStream<stack::TunnelStream>;

/// The WebSocket opened on `stream`, its `Host` and `Origin` as given: the socket, or the HTTP status of the refusal.
async fn open(stream: stack::TunnelStream, host: &str, origin: Option<&str>) -> Result<Ws, u16> {
    let mut req = format!("ws://{TUNNEL_ADDRESS}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    req.headers_mut().insert("host", host.parse().unwrap());
    if let Some(o) = origin {
        req.headers_mut().insert("origin", o.parse().unwrap());
    }
    tokio::time::timeout(
        Duration::from_secs(20),
        tokio_tungstenite::client_async(req, stream),
    )
    .await
    .expect("the WebSocket's handshake in 20 s")
    .map(|(ws, _)| ws)
    .map_err(|e| match e {
        tokio_tungstenite::tungstenite::Error::Http(resp) => resp.status().as_u16(),
        other => panic!("{other}"),
    })
}

async fn send(ws: &mut Ws, message: &ToServer) {
    ws.send(Message::text(serde_json::to_string(message).unwrap()))
        .await
        .unwrap();
}

async fn next(ws: &mut Ws) -> Option<ToClient> {
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return serde_json::from_str(&t).ok(),
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => return None,
            Ok(Some(Ok(_))) => continue,
            Err(_) => panic!("nothing came in 30 s"),
        }
    }
}

/// The handshake of the API through the tunnel: its first answer.
async fn hello(ws: &mut Ws, token: &str) -> ToClient {
    send(
        ws,
        &ToServer::Hello {
            version: VERSION.into(),
            token: token.into(),
            session: None,
            protocol: None,
            min_protocol: None,
        },
    )
    .await;
    next(ws).await.expect("an answer to the handshake")
}

fn refused_code(told: &ToClient) -> Option<&str> {
    match told {
        ToClient::Refused { code, .. } => Some(code),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_shakes_hands_with_the_core_and_reaches_the_api_in_the_tunnel_only() {
    // The desktop's way: the API has no socket of its own, it is served in the tunnel alone.
    let (h, api, token) = core("phone-handshake", Listen::Nothing).await;
    assert_eq!(api.addr().port(), 0, "no TCP port of the machine");
    let udp = turn_on(&h).await;
    let phone = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    let peer = h
        .core
        .phone
        .add_peer("Pixel de test", &phone.key())
        .unwrap();
    assert_eq!(peer.address, Ipv4Addr::new(10, 77, 0, 2));

    let stream = phone
        .reach(20)
        .await
        .expect("the API reached in the tunnel");
    let tunnel = h.core.phone.tunnel().unwrap();
    assert!(tunnel.counts().handshakes.load(Ordering::Relaxed) >= 1);
    let mut ws = open(
        stream,
        &TUNNEL_ADDRESS.to_string(),
        Some("capacitor://localhost"),
    )
    .await
    .expect("the WebSocket opens in the tunnel");
    let welcome = hello(&mut ws, &token).await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    send(
        &mut ws,
        &ToServer::Call {
            id: 1,
            cmd: "phone_status".into(),
            args: Default::default(),
            body: None,
            headers: Default::default(),
        },
    )
    .await;
    let reply = loop {
        match next(&mut ws).await.expect("a reply") {
            ToClient::Reply { id: 1, ok, .. } => break ok.unwrap(),
            _ => continue,
        }
    };
    assert_eq!(reply["state"], "on");
    assert_eq!(reply["peers"][0]["name"], "Pixel de test");
    assert!(reply["peers"][0]["sinceHandshake"].is_u64(), "{reply}");
    // Its last contact too (ESC-91): a datagram of its session came.
    assert!(reply["peers"][0]["sinceContact"].is_u64(), "{reply}");
    // The peer, linked to nothing yet (paired by code in MO-4), sees its last handshake.
    let status = h.core.phone.status(&h.core).await;
    assert_eq!(status.handshakes, 1);
    assert!(status.bound.is_some());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn out_of_the_tunnel_nothing_answers_and_in_it_a_host_or_a_page_of_elsewhere_is_refused() {
    let (h, _api, token) = core("phone-outside", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    // No TCP port where the tunnel listens: the API is on no address of the machine.
    assert!(
        tokio::net::TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, udp.port())))
            .await
            .is_err()
    );
    // A datagram that is not WireGuard: no answer, counted.
    let probe = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    probe.send_to(b"GET / HTTP/1.1\r\n\r\n", udp).await.unwrap();
    let mut buf = [0u8; 256];
    assert!(
        tokio::time::timeout(Duration::from_secs(1), probe.recv_from(&mut buf))
            .await
            .is_err(),
        "a scan sees nothing"
    );
    let tunnel = h.core.phone.tunnel().unwrap();
    wait("the bad datagram counted", || {
        tunnel.counts().invalid.load(Ordering::Relaxed) >= 1
    })
    .await;
    // In the tunnel: a Host of elsewhere (DNS rebinding through the tunnel) and a web page are refused; a web page with
    // a Host of the loopback too (ESC-97: that Host is the phone app's proxy's, its Origin never a page's).
    let phone = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    h.core.phone.add_peer("Téléphone", &phone.key()).unwrap();
    for host in [
        "evil.example",
        "evil.example:80",
        "10.77.0.2",
        "100.100.7.1",
    ] {
        let s = phone.reach(20).await.unwrap();
        assert_eq!(open(s, host, None).await.err(), Some(403), "{host}");
    }
    let s = phone.reach(20).await.unwrap();
    assert_eq!(
        open(s, "127.0.0.1:43601", Some("https://evil.example"))
            .await
            .err(),
        Some(403)
    );
    let s = phone.reach(20).await.unwrap();
    assert_eq!(
        open(s, &TUNNEL_ADDRESS.to_string(), Some("https://example.com"))
            .await
            .err(),
        Some(403)
    );
    // The device token is asked in the tunnel too.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    let told = hello(&mut ws, "not-a-token").await;
    assert_eq!(refused_code(&told), Some("token"), "{told:?}");
    // The token of the device is taken there.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    assert!(matches!(
        hello(&mut ws, &token).await,
        ToClient::Welcome { .. }
    ));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn on_the_loopback_the_origin_of_the_phones_app_is_refused() {
    // A page of the machine that says it is Capacitor's: refused on the loopback, the phone's origins being for the
    // tunnel and Tailscale alone.
    let (h, api, _token) = core("phone-loopback-origin", Listen::Port(0)).await;
    let mut req = format!("ws://{}{}", api.addr(), proto::PATH)
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("origin", "capacitor://localhost".parse().unwrap());
    let tcp = tokio::net::TcpStream::connect(api.addr()).await.unwrap();
    let refused = tokio_tungstenite::client_async(req, tcp).await;
    assert!(
        matches!(refused, Err(tokio_tungstenite::tungstenite::Error::Http(ref r)) if r.status() == 403),
        "{refused:?}"
    );
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_of_an_unknown_key_gets_no_answer() {
    let (h, _api, _token) = core("phone-unknown", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let known = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    h.core.phone.add_peer("Téléphone", &known.key()).unwrap();
    // A key the core does not know, at the same address.
    let stranger = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    assert!(
        stranger.reach(3).await.is_none(),
        "no session for a stranger"
    );
    let tunnel = h.core.phone.tunnel().unwrap();
    assert!(tunnel.counts().unknown.load(Ordering::Relaxed) >= 1);
    assert_eq!(tunnel.counts().handshakes.load(Ordering::Relaxed), 0);
    // The known phone still gets in; then removed, it no longer does.
    assert!(known.reach(20).await.is_some());
    let id = h.core.phone.peers()[0].id.clone();
    assert!(h.core.phone.remove_peer(&id).unwrap());
    // Its session gone with it: neither its packets nor a new handshake are answered.
    assert!(known.reach(3).await.is_none());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_turned_a_phone_of_the_old_key_is_no_longer_answered() {
    let (h, _api, token) = core("phone-rotate", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let old = core_key(&h);
    let (private, public) = stack::new_key();
    h.core
        .phone
        .add_peer("Téléphone", &stack::key_text(&public))
        .unwrap();
    let before = Phone::with_key(
        udp,
        old,
        Ipv4Addr::new(10, 77, 0, 2),
        private.clone(),
        public,
    );
    assert!(before.reach(20).await.is_some());
    drop(before);
    let new = h.core.phone.rotate_key().unwrap();
    let new = stack::key_of(&new).unwrap();
    assert_ne!(new, old);
    assert_eq!(core_key(&h), new, "the new public key kept");
    // The same phone with the old key of the core: its handshake is to a key no longer there.
    let stale = Phone::with_key(
        udp,
        old,
        Ipv4Addr::new(10, 77, 0, 2),
        private.clone(),
        public,
    );
    assert!(stale.reach(3).await.is_none());
    // With the new one (its QR code made again), it gets in.
    let fresh = Phone::with_key(udp, new, Ipv4Addr::new(10, 77, 0, 2), private, public);
    let s = fresh.reach(20).await.expect("in with the new key");
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    assert!(matches!(
        hello(&mut ws, &token).await,
        ToClient::Welcome { .. }
    ));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_paired_as_a_device_takes_that_devices_token_alone() {
    let (h, api, token) = core("phone-bound", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let phone = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    h.core.phone.add_peer("Téléphone", &phone.key()).unwrap();
    // Paired through the tunnel (the QR code's code, MO-4): the peer belongs to the new device.
    let code = crate::remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    send(
        &mut ws,
        &ToServer::Pair {
            code: code.text.clone(),
            name: "Pixel".into(),
            key: None,
            public_key: None,
            browser: None,
            desk: None,
            scope: None,
        },
    )
    .await;
    let Some(ToClient::Paired {
        device, token: own, ..
    }) = next(&mut ws).await
    else {
        panic!("paired")
    };
    assert_eq!(
        h.core.phone.peers()[0].device.as_deref(),
        Some(device.id.as_str())
    );
    // Another device's token through this peer: refused; its own: taken.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    assert_eq!(refused_code(&hello(&mut ws, &token).await), Some("token"));
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    assert!(matches!(
        hello(&mut ws, &own).await,
        ToClient::Welcome { .. }
    ));
    // The device revoked: its peer goes with it.
    api.revoke(&device.id).unwrap();
    wait("the peer of the revoked device removed", || {
        h.core.phone.peers().is_empty()
    })
    .await;
    h.stop();
}

/// A fake STUN server on the loopback: it says the address `seen` holds.
fn fake_stun(seen: Arc<parking_lot::Mutex<SocketAddrV4>>) -> SocketAddr {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            if n < 20 {
                continue;
            }
            let at = *seen.lock();
            let magic: u32 = 0x2112_A442;
            let mut out = vec![0x01, 0x01, 0, 12];
            out.extend_from_slice(&buf[4..20]);
            out.extend_from_slice(&[0x00, 0x20, 0, 8, 0, 1]);
            out.extend_from_slice(&(at.port() ^ (magic >> 16) as u16).to_be_bytes());
            out.extend_from_slice(&(u32::from(*at.ip()) ^ magic).to_be_bytes());
            let _ = socket.send_to(&out, from);
        }
    });
    addr
}

/// A fake box speaking NAT-PMP on the loopback, whose address on the Internet is `wan`: it maps what it is asked.
fn fake_natpmp(wan: Ipv4Addr, mapped: Arc<parking_lot::Mutex<Vec<(u16, u32)>>>) -> SocketAddr {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            let mut out = vec![0u8, 128 + buf[1], 0, 0, 0, 0, 0, 1];
            match (n, buf[1]) {
                (2, 0) => out.extend_from_slice(&wan.octets()),
                (12, 1) => {
                    let internal = u16::from_be_bytes([buf[4], buf[5]]);
                    let lifetime = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
                    mapped.lock().push((internal, lifetime));
                    out.extend_from_slice(&buf[4..6]);
                    out.extend_from_slice(&buf[4..6]);
                    out.extend_from_slice(&lifetime.to_be_bytes());
                }
                _ => continue,
            }
            let _ = socket.send_to(&out, from);
        }
    });
    addr
}

#[tokio::test(flavor = "multi_thread")]
async fn the_box_opens_the_port_and_the_public_address_read_again_says_it_changed_and_a_cgnat() {
    let (h, _api, _token) = core("phone-net", Listen::Nothing).await;
    let seen = Arc::new(parking_lot::Mutex::new(SocketAddrV4::new(
        Ipv4Addr::new(203, 0, 113, 7),
        40000,
    )));
    let stun = fake_stun(seen.clone());
    let mapped = Arc::new(parking_lot::Mutex::new(Vec::new()));
    // The box's own address is in the operators' shared space: a CGNAT.
    let natpmp = fake_natpmp(Ipv4Addr::new(100, 72, 3, 9), mapped.clone());
    h.core.phone.set_probes(nat::Probes {
        upnp: None,
        natpmp: Some(natpmp),
        natpmp_on: true,
        stun: vec![stun.to_string()],
        wait: Duration::from_secs(2),
        local: Some(Ipv4Addr::new(192, 168, 1, 20).into()),
    });
    let udp = turn_on(&h).await;
    wait("the first look at the network", || {
        h.core.phone.checked_at().is_some()
    })
    .await;
    let status = h.core.phone.status(&h.core).await;
    let net = status.net.clone().unwrap();
    assert_eq!(net.opened.as_ref().map(|o| o.by), Some(nat::Opener::Natpmp));
    assert_eq!(
        net.opened.as_ref().map(|o| o.external_port),
        Some(udp.port())
    );
    assert_eq!(net.wan, Some(Ipv4Addr::new(100, 72, 3, 9).into()));
    assert_eq!(net.public, Some(Ipv4Addr::new(203, 0, 113, 7).into()));
    assert!(net.cgnat, "{net:?}");
    assert!(!net.direct);
    assert_eq!(mapped.lock().first(), Some(&(udp.port(), nat::LEASE)));
    let first = status.public.clone().unwrap();
    assert_eq!(first.address, "203.0.113.7");
    assert!(first.changed_at.is_none());
    // The public address changes (a new lease of the operator): read again, it is said.
    *seen.lock() = SocketAddrV4::new(Ipv4Addr::new(198, 51, 100, 23), 40000);
    h.core.phone.check().await;
    let public = h.core.phone.status(&h.core).await.public.unwrap();
    assert_eq!(public.address, "198.51.100.23");
    assert_eq!(public.previous.as_deref(), Some("203.0.113.7"));
    assert!(public.changed_at.is_some());
    // Kept in the file: read again after a restart.
    let saved = std::fs::read_to_string(h.core.data.root().join(crate::phone::FILE)).unwrap();
    assert!(saved.contains("198.51.100.23"), "{saved}");
    // Off: the mapping removed from the box (a lifetime of 0).
    h.core
        .phone
        .set(&h.core, Some(false), None, None)
        .await
        .unwrap();
    assert!(!h.core.phone.running());
    assert_eq!(mapped.lock().last(), Some(&(udp.port(), 0)));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn stun_turned_off_sends_nothing_to_its_servers_and_the_box_still_says_the_address() {
    let (h, _api, _token) = core("phone-stun-off", Listen::Nothing).await;
    // A STUN server that only listens: what it receives is read after.
    let stun = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    stun.set_nonblocking(true).unwrap();
    let mapped = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let natpmp = fake_natpmp(Ipv4Addr::new(198, 51, 100, 40), mapped.clone());
    h.core.phone.set_probes(nat::Probes {
        upnp: None,
        natpmp: Some(natpmp),
        natpmp_on: true,
        stun: vec![stun.local_addr().unwrap().to_string()],
        wait: Duration::from_millis(500),
        local: Some(Ipv4Addr::new(192, 168, 1, 20).into()),
    });
    assert!(h.core.phone.status(&h.core).await.stun_on, "on by default");
    h.core.phone.set_stun(false).unwrap();
    let udp = turn_on(&h).await;
    wait("the first look at the network", || {
        h.core.phone.checked_at().is_some()
    })
    .await;
    h.core.phone.check().await;
    let mut buf = [0u8; 64];
    assert_eq!(
        stun.recv_from(&mut buf).map_err(|e| e.kind()).err(),
        Some(std::io::ErrorKind::WouldBlock),
        "nothing sent to the STUN server"
    );
    let status = h.core.phone.status(&h.core).await;
    assert!(!status.stun_on);
    let net = status.net.unwrap();
    assert_eq!(net.public, None);
    // The box still opens the port, and its own address on the Internet is the one kept.
    assert_eq!(
        net.opened.as_ref().map(|o| o.external_port),
        Some(udp.port())
    );
    assert_eq!(status.public.unwrap().address, "198.51.100.40");
    // Kept in the file.
    let saved = std::fs::read_to_string(h.core.data.root().join(crate::phone::FILE)).unwrap();
    assert!(saved.contains("\"stun\": false"), "{saved}");
    // On again: asked again at the next look.
    h.core.phone.set_stun(true).unwrap();
    h.core.phone.check().await;
    assert!(stun.recv_from(&mut buf).is_ok(), "asked once on again");
    h.stop();
}

#[test]
fn a_stun_answer_reads_back_and_the_cgnat_is_told_from_what_was_seen() {
    let id = [3u8; 12];
    let magic: u32 = 0x2112_A442;
    let mut answer = vec![0x01, 0x01, 0, 12, 0x21, 0x12, 0xA4, 0x42];
    answer.extend_from_slice(&id);
    answer.extend_from_slice(&[0x00, 0x20, 0, 8, 0, 1]);
    answer.extend_from_slice(&(51820u16 ^ (magic >> 16) as u16).to_be_bytes());
    answer.extend_from_slice(&(u32::from(Ipv4Addr::new(203, 0, 113, 7)) ^ magic).to_be_bytes());
    assert_eq!(
        nat::stun_answer(&answer, &id),
        Some(SocketAddr::from(([203, 0, 113, 7], 51820)))
    );
    assert_eq!(
        nat::stun_answer(&answer, &[4u8; 12]),
        None,
        "another request's"
    );
    // The box says the public address: no CGNAT.
    let mut net = nat::NetState {
        local: Some(Ipv4Addr::new(192, 168, 1, 20).into()),
        wan: Some(Ipv4Addr::new(203, 0, 113, 7).into()),
        public: Some(Ipv4Addr::new(203, 0, 113, 7).into()),
        ..Default::default()
    };
    nat::classify(&mut net);
    assert!(!net.cgnat && !net.direct);
    // The box's address is private (a box behind a box): a double NAT, said like a CGNAT.
    net.wan = Some(Ipv4Addr::new(192, 168, 0, 2).into());
    nat::classify(&mut net);
    assert!(net.cgnat);
    // A VPS: the machine has the public address itself.
    let mut vps = nat::NetState {
        local: Some(Ipv4Addr::new(203, 0, 113, 50).into()),
        public: Some(Ipv4Addr::new(203, 0, 113, 50).into()),
        ..Default::default()
    };
    nat::classify(&mut vps);
    assert!(vps.direct && !vps.cgnat);
    assert!(nat::shared(Ipv4Addr::new(100, 64, 0, 1)));
    assert!(!nat::shared(Ipv4Addr::new(100, 128, 0, 1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_turns_the_tunnel_off_at_once_and_refuses_to_turn_it_on() {
    let (h, _api, _token) = core("phone-policy", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let phone = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    h.core.phone.add_peer("Téléphone", &phone.key()).unwrap();
    assert!(phone.reach(20).await.is_some());
    h.core.set_managed(crate::locks::Managed {
        values: [(
            escouade_policy::list::PHONE.to_string(),
            (Value::Bool(false), "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    });
    assert!(!h.core.phone.running(), "off at once");
    let later = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 3));
    assert!(later.reach(3).await.is_none());
    let status = h.core.phone.status(&h.core).await;
    assert!(status.denied.unwrap().contains("servers.phone"));
    let err = h
        .core
        .phone
        .set(&h.core, Some(true), None, None)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("servers.phone"), "{err}");
    // The remote API denied: the phone with it.
    h.core.set_managed(crate::locks::Managed {
        values: [(
            escouade_policy::list::REMOTE_API.to_string(),
            (Value::Bool(false), "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    });
    assert!(h.core.locks.read().check_phone().is_err());
    // Lifted: on again, as it was left.
    h.core.set_managed(crate::locks::Managed::default());
    wait("on again", || h.core.phone.running()).await;
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn tailscale_found_the_api_is_served_on_its_address_to_the_tailnet_alone() {
    let (h, _api, _token) = core("phone-tailscale", Listen::Nothing).await;
    // The tests' Tailscale is the loopback: a connection from it is not of a tailnet, so it is dropped.
    h.core
        .phone
        .set_tailscale_probe(tailscale::Probe::Given(Some(tailscale::Found {
            address: Ipv4Addr::LOCALHOST,
            name: Some("poste.tail1234.ts.net".into()),
        })));
    let udp = turn_on(&h).await;
    h.core.phone.check().await;
    // Found, but not served until the user turns it on (SR1-05).
    let status = h.core.phone.status(&h.core).await;
    assert!(status.tailscale.is_some());
    assert!(!status.tailscale_on);
    assert!(status.tailscale_served.is_none());
    h.core
        .phone
        .set(&h.core, None, None, Some(true))
        .await
        .unwrap();
    let status = h.core.phone.status(&h.core).await;
    assert_eq!(
        status.tailscale.as_ref().unwrap().address,
        Ipv4Addr::LOCALHOST
    );
    let served = status
        .tailscale_served
        .clone()
        .expect("served on Tailscale");
    assert_eq!(served, format!("127.0.0.1:{}", udp.port()));
    let mut tcp = tokio::net::TcpStream::connect(served.as_str())
        .await
        .unwrap();
    let mut buf = [0u8; 16];
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _ = tcp.write_all(b"GET /remote HTTP/1.1\r\n\r\n").await;
    let read = tokio::time::timeout(Duration::from_secs(5), tcp.read(&mut buf)).await;
    assert!(matches!(read, Ok(Ok(0)) | Ok(Err(_))), "closed: {read:?}");
    assert!(tailscale::tailnet(Ipv4Addr::new(100, 101, 102, 103).into()));
    assert!(!tailscale::tailnet(Ipv4Addr::LOCALHOST.into()));
    // Turned off in Réglages › Téléphone: no longer served there.
    h.core
        .phone
        .set(&h.core, None, None, Some(false))
        .await
        .unwrap();
    assert!(h
        .core
        .phone
        .status(&h.core)
        .await
        .tailscale_served
        .is_none());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_already_taken_is_said_and_the_access_stays_off() {
    let (h, _api, _token) = core("phone-port-taken", Listen::Nothing).await;
    // The loopback, where the tests' tunnel listens (ESC-77).
    let taken = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let err = h
        .core
        .phone
        .set(&h.core, Some(true), Some(port), None)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains(&port.to_string()), "{err}");
    let status = h.core.phone.status(&h.core).await;
    assert_eq!(status.state, crate::phone::State::Error);
    assert!(!h.core.phone.running());
    drop(taken);
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tunnel_listens_where_it_is_told_the_loopback_in_the_tests() {
    // ESC-77: every address (`[::]`) for a real phone, the loopback in the tests, never asked of the firewall.
    assert_eq!(stack::EVERYWHERE.to_string(), "::");
    let (h, _api, _token) = core("phone-udp-at", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let status = h.core.phone.status(&h.core).await;
    assert_eq!(status.bound, Some(format!("127.0.0.1:{}", udp.port())));
    h.core
        .phone
        .set(&h.core, Some(false), None, None)
        .await
        .unwrap();
    // Told IPv6's loopback (where the machine has it): there alone.
    if std::net::UdpSocket::bind((std::net::Ipv6Addr::LOCALHOST, 0)).is_ok() {
        h.core
            .phone
            .set_udp_at(std::net::Ipv6Addr::LOCALHOST.into());
        let port = free_udp();
        h.core
            .phone
            .set(&h.core, Some(true), Some(port), None)
            .await
            .unwrap();
        let status = h.core.phone.status(&h.core).await;
        assert_eq!(status.bound, Some(format!("[::1]:{port}")));
    }
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stack_carries_megabytes_each_way_in_order() {
    // Two tunnels of the stack alone, face to face: the bytes cross whole and in order, the slow reader holding the
    // writer back (the channels' bounds, then TCP's window).
    let (core_private, core_public) = stack::new_key();
    let (phone_private, phone_public) = stack::new_key();
    let std_udp = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    std_udp.set_nonblocking(true).unwrap();
    stack::tune_udp(&std_udp);
    let core_udp = tokio::net::UdpSocket::from_std(std_udp).unwrap();
    let core_addr = core_udp.local_addr().unwrap();
    let (tx, mut accepted) = tokio::sync::mpsc::channel(4);
    let core = stack::Tunnel::start(
        core_udp,
        stack::Config {
            private: core_private,
            address: TUNNEL_ADDRESS,
            prefix: 24,
            listen: Some(API_PORT),
            peers: vec![stack::PeerConfig {
                id: "phone".into(),
                public: phone_public,
                address: Ipv4Addr::new(10, 77, 0, 2),
                endpoint: None,
                keepalive: None,
            }],
        },
        Some(tx),
    )
    .unwrap();
    let phone = Phone::with_key(
        core_addr,
        core_public,
        Ipv4Addr::new(10, 77, 0, 2),
        phone_private,
        phone_public,
    );
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let echo = tokio::spawn(async move {
        let a = accepted.recv().await.unwrap();
        assert_eq!(a.peer, "phone");
        assert_eq!(a.local, SocketAddrV4::new(TUNNEL_ADDRESS, API_PORT));
        let (mut r, mut w) = tokio::io::split(a.stream);
        // Slow at first: the writer is held back meanwhile.
        tokio::time::sleep(Duration::from_millis(300)).await;
        tokio::io::copy(&mut r, &mut w).await.unwrap();
        w.shutdown().await.unwrap();
    });
    let stream = phone.reach(20).await.expect("connected");
    let (mut r, mut w) = tokio::io::split(stream);
    let sent: Vec<u8> = (0..2 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let expected = sent.clone();
    let writer = tokio::spawn(async move {
        w.write_all(&sent).await.unwrap();
        w.shutdown().await.unwrap();
    });
    let mut got = Vec::new();
    tokio::time::timeout(Duration::from_secs(60), r.read_to_end(&mut got))
        .await
        .expect("all back in 60 s")
        .unwrap();
    writer.await.unwrap();
    echo.await.unwrap();
    assert_eq!(got.len(), expected.len());
    assert!(got == expected, "the bytes in order");
    assert_eq!(core.counts().accepted.load(Ordering::Relaxed), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_added_by_the_servers_command_reaches_the_core_that_runs() {
    // `escouade-server phone add` from another process: the running core reads the file again and takes the peer.
    let (h, _api, token) = core("phone-cli", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let other = crate::phone::Phone::load(&h.core.data, h.core.secrets.clone());
    let (config, peer) = other
        .add_phone("Pixel de l'essai", Some("vps.example.net"))
        .unwrap();
    assert!(config.contains("[Interface]\nPrivateKey = "), "{config}");
    assert!(config.contains(&format!("Address = {}/32", peer.address)));
    assert!(config.contains("AllowedIPs = 10.77.0.1/32"));
    assert!(config.contains(&format!("Endpoint = vps.example.net:{}", udp.port())));
    assert!(config.contains("PersistentKeepalive = 25"));
    let field = |name: &str| {
        config
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name} = ")))
            .map(str::to_string)
            .unwrap()
    };
    assert_eq!(stack::key_of(&field("PublicKey")), Some(core_key(&h)));
    assert!(
        h.core.phone.reload_if_changed(),
        "the file changed by another process"
    );
    assert!(!h.core.phone.reload_if_changed(), "read once");
    assert_eq!(h.core.phone.peers().len(), 1);
    let private = stack::key_of(&field("PrivateKey")).unwrap();
    let private = boringtun::x25519::StaticSecret::from(private);
    let public = boringtun::x25519::PublicKey::from(&private).to_bytes();
    let phone = Phone::with_key(udp, core_key(&h), peer.address, private, public);
    let s = phone
        .reach(20)
        .await
        .expect("the peer of the command gets in");
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    assert!(matches!(
        hello(&mut ws, &token).await,
        ToClient::Welcome { .. }
    ));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_kept_in_the_keychain_is_read_again_never_made_anew() {
    // The file lost (or written before its public key): the key of the keychain stays the tunnel's.
    let (h, _api, _token) = core("phone-key-again", Listen::Nothing).await;
    let _ = turn_on(&h).await;
    let key = core_key(&h);
    h.core
        .phone
        .set(&h.core, Some(false), None, None)
        .await
        .unwrap();
    std::fs::remove_file(h.core.data.root().join(crate::phone::FILE)).unwrap();
    let again = crate::phone::Phone::load(&h.core.data, h.core.secrets.clone());
    again.set_saved(Some(true), None).unwrap();
    assert_eq!(
        again
            .summary()
            .public_key
            .as_deref()
            .and_then(stack::key_of),
        Some(key)
    );
    let (config, _) = again.add_phone("Pixel", None).unwrap();
    assert!(
        config.contains(&format!("PublicKey = {}", stack::key_text(&key))),
        "{config}"
    );
    h.stop();
}

// ---------- « Retirer » a phone, Unpair through a peer (SR1-03, SR1-10) ----------

/// The handshake of `token` on a connection handed to the API as Tailscale's listener hands one: its first answer.
async fn hello_by_tailscale(api: &Arc<RemoteApi>, token: &str) -> ToClient {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let names = Arc::new(vec!["100.101.102.103".to_string()]);
    assert!(api.serve_stream(
        Box::new(theirs),
        crate::remoteapi::server::Via::Tailscale(names)
    ));
    let req = format!("ws://100.101.102.103{}", proto::PATH)
        .into_client_request()
        .unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(req, ours).await.unwrap();
    ws.send(Message::text(
        serde_json::to_string(&ToServer::Hello {
            version: VERSION.into(),
            token: token.into(),
            session: None,
            protocol: None,
            min_protocol: None,
        })
        .unwrap(),
    ))
    .await
    .unwrap();
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return serde_json::from_str(&t).unwrap(),
            Ok(Some(Ok(_))) => continue,
            other => panic!("no answer to the handshake: {other:?}"),
        }
    }
}

/// A phone paired through the tunnel (its peer linked to the new device): the peer's id, the device and its token.
async fn paired_phone(h: &Headless, name: &str) -> (Phone, String, String, String) {
    let udp = turn_on(h).await;
    let phone = Phone::new(udp, core_key(h), Ipv4Addr::new(10, 77, 0, 2));
    let peer = h.core.phone.add_peer(name, &phone.key()).unwrap();
    let code = crate::remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    send(
        &mut ws,
        &ToServer::Pair {
            code: code.text,
            name: name.into(),
            key: None,
            public_key: None,
            browser: None,
            desk: None,
            scope: None,
        },
    )
    .await;
    let Some(ToClient::Paired { device, token, .. }) = next(&mut ws).await else {
        panic!("paired")
    };
    (phone, peer.id, device.id, token)
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_phone_revokes_its_device_and_its_token_passes_no_other_way() {
    let (h, api, _token) = core("phone-remove-revokes", Listen::Nothing).await;
    let (_phone, peer, device, token) = paired_phone(&h, "Pixel").await;
    assert!(matches!(
        hello_by_tailscale(&api, &token).await,
        ToClient::Welcome { .. }
    ));
    // « Retirer » in Réglages › Téléphone: the peer gone, and its device's token revoked, signed by the window.
    let state = crate::remoteapi::State::of_test(&h.core);
    let removed = crate::commands::phone_remove(state, peer).unwrap();
    assert!(
        removed.removed && removed.revoked && !removed.never_linked,
        "{removed:?}"
    );
    assert!(h.core.phone.peers().is_empty());
    api.devices().refresh();
    assert!(!api.devices().list().iter().any(|d| d.id == device));
    // Its token no longer passes by Tailscale; it is told revoked, by whom.
    match hello_by_tailscale(&api, &token).await {
        ToClient::Refused { code, revoked, .. } => {
            assert_eq!(code, "token");
            let window = tr!("la fenêtre d’Escouade", "Escouade’s window");
            assert_eq!(revoked.and_then(|r| r.by), Some(window));
        }
        other => panic!("a removed phone's token still welcome: {other:?}"),
    }
    // The other device stays.
    assert!(api.devices().list().iter().any(|d| d.name == "Téléphone"));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_phone_never_paired_as_a_device_says_so_and_revokes_nothing() {
    let (h, api, _token) = core("phone-remove-unlinked", Listen::Nothing).await;
    let (_, public) = stack::new_key();
    let peer = h
        .core
        .phone
        .add_peer("iPhone", &stack::key_text(&public))
        .unwrap();
    let state = crate::remoteapi::State::of_test(&h.core);
    let removed = crate::commands::phone_remove(state.clone(), peer.id.clone()).unwrap();
    assert!(
        removed.removed && !removed.revoked && removed.never_linked,
        "{removed:?}"
    );
    assert_eq!(api.devices().list().len(), 1);
    // None any more: nothing done.
    let again = crate::commands::phone_remove(state, peer.id).unwrap();
    assert!(!again.removed && !again.revoked && !again.never_linked);
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn unpair_through_the_peer_of_another_device_is_refused_as_the_handshake_is() {
    let (h, api, other) = core("phone-unpair-bound", Listen::Nothing).await;
    let (phone, _peer, device, own) = paired_phone(&h, "Pixel").await;
    // Another device's token through this phone's peer: refused, that device kept.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    send(
        &mut ws,
        &ToServer::Unpair {
            token: other.clone(),
        },
    )
    .await;
    assert_eq!(refused_code(&next(&mut ws).await.unwrap()), Some("token"));
    assert!(
        api.devices().find(&other).is_some(),
        "another device unpaired through this peer"
    );
    // Its own: unpaired.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    send(&mut ws, &ToServer::Unpair { token: own }).await;
    assert!(matches!(next(&mut ws).await, Some(ToClient::Unpaired {})));
    assert!(!api.devices().holds(&device));
    h.stop();
}

// ---------- the QR code, the scope of a phone, the revocation (ESC-570, MO-4) ----------

/// The WebSocket opened on `stream` with the device's token in the header a phone's native proxy writes
/// (`proto::DEVICE_HEADER`): its JavaScript never holds it.
async fn open_with_header(stream: stack::TunnelStream, token: &str) -> Ws {
    let mut req = format!("ws://{TUNNEL_ADDRESS}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("host", TUNNEL_ADDRESS.to_string().parse().unwrap());
    req.headers_mut()
        .insert(proto::DEVICE_HEADER, token.parse().unwrap());
    tokio::time::timeout(
        Duration::from_secs(20),
        tokio_tungstenite::client_async(req, stream),
    )
    .await
    .expect("the WebSocket's handshake in 20 s")
    .map(|(ws, _)| ws)
    .unwrap()
}

/// A call through `ws`: its answer's error code (none when it went well).
async fn call_code(ws: &mut Ws, id: u64, cmd: &str, args: Value) -> Option<String> {
    let Value::Object(args) = args else {
        panic!("an object")
    };
    send(
        ws,
        &ToServer::Call {
            id,
            cmd: cmd.into(),
            args,
            body: None,
            headers: Default::default(),
        },
    )
    .await;
    loop {
        match next(ws).await.expect("an answer") {
            ToClient::Reply { id: got, code, .. } if got == id => return code,
            _ => continue,
        }
    }
}

/// A phone paired by the QR code of the window: the QR read, its tunnel up with the QR's key, the code given with
/// a key of the phone's; the payload, the device, the token the phone derived and its tunnel.
async fn paired_by_qr(h: &Headless) -> (crate::phone::QrPayload, String, String, Phone) {
    let state = crate::remoteapi::State::of_test(&h.core);
    let qr = crate::commands::phone_pair_qr(state).unwrap();
    let payload: crate::phone::QrPayload = serde_json::from_str(&qr.text).unwrap();
    assert_eq!(payload.escouade, crate::phone::QR_VERSION);
    let private = stack::key_of(&payload.tunnel.private_key).expect("the phone's key in the QR");
    let private = boringtun::x25519::StaticSecret::from(private);
    let public = boringtun::x25519::PublicKey::from(&private).to_bytes();
    let address: Ipv4Addr = payload
        .tunnel
        .address
        .trim_end_matches("/32")
        .parse()
        .unwrap();
    let port: u16 = payload
        .tunnel
        .endpoint
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let core_public = stack::key_of(&payload.tunnel.peer_public_key).unwrap();
    let phone = Phone::with_key(
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        core_public,
        address,
        private,
        public,
    );
    // The phone's native side: a key pair of its own, its public half given with the code.
    let mut seed = [7u8; 32];
    getrandom::fill(&mut seed).unwrap();
    let mine = boringtun::x25519::StaticSecret::from(seed);
    let mine_public = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .encode(boringtun::x25519::PublicKey::from(&mine).as_bytes())
    };
    let s = phone
        .reach(20)
        .await
        .expect("the tunnel of the QR's config");
    let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
    send(
        &mut ws,
        &ToServer::Pair {
            code: payload.code.clone(),
            name: "Pixel 8".into(),
            key: Some(mine_public),
            public_key: None,
            browser: None,
            desk: None,
            scope: None,
        },
    )
    .await;
    let Some(ToClient::Paired { device, token, key }) = next(&mut ws).await else {
        panic!("paired")
    };
    // The token never sent: the phone derives it from the core's public half.
    assert_eq!(token, "", "a phone's token sent in the pairing's answer");
    let core_half: [u8; 32] = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(key.expect("the core's public half"))
            .unwrap()
            .try_into()
            .unwrap()
    };
    let (derived, _) = crate::remoteapi::pairing::derive_from(&mine, &core_half).unwrap();
    assert_eq!(device.scope, crate::remoteapi::Scope::Phone);
    (payload, device.id, derived, phone)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_qr_code_holds_ten_minutes_one_phone_and_its_peer_waits_for_it_alone() {
    let (h, _api, _token) = core("phone-qr", Listen::Nothing).await;
    // Off: no QR.
    let state = crate::remoteapi::State::of_test(&h.core);
    assert!(crate::commands::phone_pair_qr(state.clone()).is_err());
    turn_on(&h).await;
    let before = crate::model::now_ms();
    let first = crate::commands::phone_pair_qr(state.clone()).unwrap();
    let payload: crate::phone::QrPayload = serde_json::from_str(&first.text).unwrap();
    // Ten minutes, the code beside it (8 characters in two groups), what the phone shows.
    let lifetime = first.expires_at - before;
    assert!(
        (crate::remoteapi::pairing::LIFETIME_MS..=crate::remoteapi::pairing::LIFETIME_MS + 2_000)
            .contains(&lifetime),
        "{lifetime}"
    );
    assert_eq!(crate::remoteapi::pairing::LIFETIME_MS, 10 * 60_000);
    assert_eq!(first.code, payload.code);
    assert_eq!(first.code.len(), 9);
    assert_eq!(first.code.chars().filter(|c| *c != '-').count(), 8);
    assert!(payload.here);
    assert!(payload.tunnel.address.ends_with("/32"));
    assert_eq!(payload.tunnel.api, format!("{TUNNEL_ADDRESS}:{API_PORT}"));
    assert!(first.svg.contains("<svg"));
    // Never in what is serialized to the window but the SVG and the code: the QR's text stays out.
    let shown = serde_json::to_string(&first).unwrap();
    assert!(!shown.contains(&payload.tunnel.private_key), "{shown}");
    // Its peer waits.
    let peers = h.core.phone.peers();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].pending_until, Some(first.expires_at));
    // A second QR takes the place of the first, and of its peer.
    let second = crate::commands::phone_pair_qr(state).unwrap();
    let peers = h.core.phone.peers();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].id, second.peer);
    assert_eq!(
        crate::remoteapi::pairing::redeem(&h.core.data, &first.code, crate::model::now_ms()),
        Err(crate::remoteapi::pairing::Refusal::Wrong)
    );
    // Past its ten minutes: the code refused as expired, its peer gone.
    assert!(!h.core.phone.drop_expired(second.expires_at - 1));
    assert!(h.core.phone.drop_expired(second.expires_at));
    assert!(h.core.phone.peers().is_empty());
    assert_eq!(
        crate::remoteapi::pairing::redeem(&h.core.data, &second.code, second.expires_at),
        Err(crate::remoteapi::pairing::Refusal::Expired)
    );
    h.stop();
}

/// The head of the WebSocket as the phone app's local proxy sends it into the tunnel: what Android's WebView wrote
/// (`ws://127.0.0.1:<port>/<secret>/remote`), the secret taken out of the path and the device's token written after the
/// first line (`crates/escouade-mobile/src/tunnel/gate.rs`), its `Host` the WebView's (`127.0.0.1:43601`, the app up to
/// its 1.0) or the API's (`10.77.0.1`, since ESC-97).
fn proxied_head(token: &str, host: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\n{device}: {token}\r\nHost: {host}\r\nConnection: Upgrade\r\nPragma: no-cache\r\n\
         Cache-Control: no-cache\r\nUser-Agent: Mozilla/5.0 (Linux; Android 16; Pixel 9 Pro XL) Chrome/143.0 Mobile\r\n\
         Upgrade: websocket\r\nOrigin: {origin}\r\nSec-WebSocket-Version: 13\r\nAccept-Encoding: gzip, deflate, br\r\n\
         Accept-Language: fr-FR,fr;q=0.9\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n\r\n",
        path = proto::PATH,
        device = proto::DEVICE_HEADER,
        origin = proto::ANDROID_ORIGIN,
    )
}

/// The WebSocket opened by `head` written as it is on `stream`: the socket, or the HTTP status of the refusal.
async fn open_raw(mut stream: stack::TunnelStream, head: &str) -> Result<Ws, u16> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    stream.write_all(head.as_bytes()).await.unwrap();
    // The answer's head byte by byte: nothing of what follows it is taken.
    let mut answer = Vec::new();
    let mut byte = [0u8; 1];
    while !answer.ends_with(b"\r\n\r\n") {
        let n = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut byte))
            .await
            .expect("an answer in 20 s")
            .unwrap();
        assert_eq!(n, 1, "closed: {}", String::from_utf8_lossy(&answer));
        answer.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&answer);
    let status: u16 = text.split(' ').nth(1).unwrap().parse().unwrap();
    if status != 101 {
        return Err(status);
    }
    Ok(tokio_tungstenite::WebSocketStream::from_raw_socket(
        stream,
        tokio_tungstenite::tungstenite::protocol::Role::Client,
        None,
    )
    .await)
}

/// ESC-97: a phone already installed, whose proxy keeps the WebView's `Host: 127.0.0.1:<port>`, opens the WebSocket
/// through the tunnel and is welcome; the proxy of now, its `Host` the API's, too; a `Host` of elsewhere is refused.
#[tokio::test(flavor = "multi_thread")]
async fn the_proxy_of_an_installed_phone_with_the_host_of_its_webview_opens_the_websocket_in_the_tunnel(
) {
    let (h, _api, _token) = core("phone-proxy-host", Listen::Nothing).await;
    turn_on(&h).await;
    let (_payload, _device, token, phone) = paired_by_qr(&h).await;
    for host in [
        "127.0.0.1:43601",
        "127.0.0.1:40765",
        "localhost:43517",
        "[::1]:43601",
    ] {
        let s = phone.reach(20).await.unwrap();
        let mut ws = open_raw(s, &proxied_head(&token, host))
            .await
            .unwrap_or_else(|status| panic!("{host}: HTTP {status}"));
        assert!(
            matches!(hello(&mut ws, "").await, ToClient::Welcome { .. }),
            "{host}"
        );
    }
    let s = phone.reach(20).await.unwrap();
    let mut ws = open_raw(s, &proxied_head(&token, &TUNNEL_ADDRESS.to_string()))
        .await
        .unwrap();
    assert!(matches!(hello(&mut ws, "").await, ToClient::Welcome { .. }));
    for host in [
        "evil.example",
        "evil.example:43601",
        "127.0.0.1.evil.example",
    ] {
        let s = phone.reach(20).await.unwrap();
        assert_eq!(
            open_raw(s, &proxied_head(&token, host)).await.err(),
            Some(403),
            "{host}"
        );
    }
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_paired_by_its_qr_code_derives_its_token_and_answers_but_touches_nothing_else() {
    let (h, api, _token) = core("phone-qr-scope", Listen::Nothing).await;
    turn_on(&h).await;
    let (_payload, device, token, phone) = paired_by_qr(&h).await;
    // Its peer is its device's from now on, waiting no more.
    let peer = h.core.phone.peers().into_iter().next().unwrap();
    assert_eq!(peer.device.as_deref(), Some(device.as_str()));
    assert_eq!(peer.pending_until, None);
    assert!(api.devices().find(&token).is_some());
    // The token in the proxy's header, an empty one in the handshake: welcome.
    let s = phone.reach(20).await.unwrap();
    let mut ws = open_with_header(s, &token).await;
    assert!(matches!(hello(&mut ws, "").await, ToClient::Welcome { .. }));
    // What a phone does: answered.
    assert_eq!(
        call_code(&mut ws, 1, "space_glance", serde_json::json!({})).await,
        None
    );
    // The terminal, the files, the secrets, the plugins, the devices, the network: refused by its scope, never run.
    for (i, (cmd, args)) in [
        (
            "term_spawn",
            serde_json::json!({ "cwd": ".", "cols": 80, "rows": 24 }),
        ),
        (
            "fs_write",
            serde_json::json!({ "root": ".", "path": "x", "text": "x" }),
        ),
        ("fs_read", serde_json::json!({ "root": ".", "path": "x" })),
        (
            "plugin_set_secret",
            serde_json::json!({ "id": "x", "key": "k", "value": "v" }),
        ),
        ("plugin_install", serde_json::json!({})),
        ("remote_pair_code", serde_json::json!({})),
        ("phone_pair_qr", serde_json::json!({})),
        ("remote_devices", serde_json::json!({})),
        ("remote_device_revoke", serde_json::json!({ "id": device })),
        ("phone_set", serde_json::json!({ "enabled": false })),
        ("phone_remove", serde_json::json!({ "id": "x" })),
        ("set_remote_control", serde_json::json!({ "enabled": true })),
        ("save_settings", serde_json::json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            call_code(&mut ws, 10 + i as u64, cmd, args)
                .await
                .as_deref(),
            Some(crate::remoteapi::codes::SCOPE),
            "{cmd}"
        );
    }
    // Nothing of it ran: the access is on, the device is there, no code waits.
    assert!(h.core.phone.running());
    assert!(api.devices().holds(&device));
    assert!(
        crate::remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_none()
    );
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn revoking_a_phone_takes_its_peer_its_token_its_key_and_its_push_and_it_is_told_so() {
    let (h, api, _token) = core("phone-qr-revoke", Listen::Nothing).await;
    turn_on(&h).await;
    let (_payload, device, token, phone) = paired_by_qr(&h).await;
    let entries = [
        crate::remoteapi::devices::key_entry(&device),
        crate::remoteapi::devices::push_entry(&device),
    ];
    // Its pairing key kept at the pairing; its registration to the push as MO-6 will keep it.
    assert!(h.core.secrets.get(&entries[0]).unwrap().is_some());
    h.core
        .secrets
        .set(&entries[1], "push-token-of-test")
        .unwrap();
    let s = phone.reach(20).await.unwrap();
    let mut ws = open_with_header(s, &token).await;
    assert!(matches!(hello(&mut ws, "").await, ToClient::Welcome { .. }));
    // Revoked from the window (Réglages › Téléphone, Réglages de l'espace › Appareils).
    let state = crate::remoteapi::State::of_test(&h.core);
    assert!(crate::commands::remote_device_revoke(state, device.clone()).unwrap());
    // Its peer at once, its token, its key and its push.
    assert!(h.core.phone.peers().is_empty());
    for entry in &entries {
        assert_eq!(h.core.secrets.get(entry).unwrap(), None, "{entry}");
    }
    api.devices().refresh();
    assert!(!api.devices().holds(&device));
    // Its connection put out on the core's side (its peer gone, nothing reaches the phone any more).
    wait("the revoked phone's connection closed", || {
        api.clients() == 0
    })
    .await;
    drop(ws);
    // Its token, by any other way, is told revoked, and by whom: what the phone's screen says.
    match hello_by_tailscale(&api, &token).await {
        ToClient::Refused { code, revoked, .. } => {
            assert_eq!(code, "token");
            let r = revoked.expect("told revoked");
            assert_eq!(r.device, "Pixel 8");
            assert_eq!(
                r.by,
                Some(tr!("la fenêtre d’Escouade", "Escouade’s window"))
            );
        }
        other => panic!("a revoked phone welcome: {other:?}"),
    }
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_s_key_that_is_none_leaves_the_code_waiting() {
    let (h, _api, _token) = core("phone-qr-badkey", Listen::Nothing).await;
    turn_on(&h).await;
    let state = crate::remoteapi::State::of_test(&h.core);
    let qr = crate::commands::phone_pair_qr(state).unwrap();
    let payload: crate::phone::QrPayload = serde_json::from_str(&qr.text).unwrap();
    let private =
        boringtun::x25519::StaticSecret::from(stack::key_of(&payload.tunnel.private_key).unwrap());
    let public = boringtun::x25519::PublicKey::from(&private).to_bytes();
    let port: u16 = payload
        .tunnel
        .endpoint
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let address: Ipv4Addr = payload
        .tunnel
        .address
        .trim_end_matches("/32")
        .parse()
        .unwrap();
    let phone = Phone::with_key(
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        stack::key_of(&payload.tunnel.peer_public_key).unwrap(),
        address,
        private,
        public,
    );
    // A key of none (all zeros: a point of small order) and one that is not 32 bytes.
    for key in ["AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=", "bm9wZQ=="] {
        let s = phone.reach(20).await.unwrap();
        let mut ws = open(s, &TUNNEL_ADDRESS.to_string(), None).await.unwrap();
        send(
            &mut ws,
            &ToServer::Pair {
                code: payload.code.clone(),
                name: "Pixel".into(),
                key: Some(key.into()),
                public_key: None,
                browser: None,
                desk: None,
                scope: None,
            },
        )
        .await;
        assert_eq!(refused_code(&next(&mut ws).await.unwrap()), Some("pairing"));
    }
    assert!(
        crate::remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some(),
        "the code ended by a key of none"
    );
    h.stop();
}

/// A fake SSDP listener on the loopback that never answers: it keeps the address each M-SEARCH came from.
fn fake_ssdp(seen: Arc<parking_lot::Mutex<Vec<SocketAddr>>>) -> SocketAddr {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 1024];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            if buf[..n].starts_with(b"M-SEARCH") {
                seen.lock().push(from);
            }
        }
    });
    addr
}

#[tokio::test(flavor = "multi_thread")]
async fn upnp_searches_from_the_machines_address_and_the_error_says_it() {
    // ESC-91: the search leaves from the address of the default route (`Probes::local` here), not from `0.0.0.0`
    // (Windows then sends the multicast by a virtual card: WSL, Hyper-V). Another address of the loopback stands for
    // it, where the system has one (Windows, Linux; macOS only 127.0.0.1).
    let local = if std::net::UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), 0)).is_ok() {
        Ipv4Addr::new(127, 0, 0, 2)
    } else {
        Ipv4Addr::LOCALHOST
    };
    let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let ssdp = fake_ssdp(seen.clone());
    let probes = nat::Probes {
        upnp: Some(ssdp),
        natpmp: None,
        natpmp_on: false,
        stun: Vec::new(),
        wait: Duration::from_millis(400),
        local: Some(local.into()),
    };
    let net = nat::probe(&probes, 43288, true).await;
    let from = seen.lock().clone();
    assert!(!from.is_empty(), "the M-SEARCH received");
    assert!(
        from.iter().all(|f| f.ip() == std::net::IpAddr::V4(local)),
        "searched from {local}: {from:?}"
    );
    // No box answered: the error says from where the search left, and that UPnP failed.
    assert!(net.opened.is_none());
    let error = net.open_error.unwrap();
    assert!(error.contains(&local.to_string()), "{error}");
    assert!(error.contains("UPnP"), "{error}");
    // The real search, toward the multicast group, is bound on the machine's address; a fake of the tests on the
    // loopback, on the loopback.
    let multicast = SocketAddr::from(([239, 255, 255, 250], 1900));
    assert_eq!(
        nat::search_bind(multicast, Ipv4Addr::new(192, 168, 1, 42)),
        SocketAddr::from(([192, 168, 1, 42], 0))
    );
    assert_eq!(
        nat::search_bind(ssdp, Ipv4Addr::new(192, 168, 1, 42)),
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_box_the_error_says_where_the_search_left_from() {
    // Nothing to ask (no UPnP, NAT-PMP off): « aucune box », with the address searched from, and nothing else.
    let probes = nat::Probes {
        upnp: None,
        natpmp: None,
        natpmp_on: true,
        stun: Vec::new(),
        wait: Duration::from_millis(200),
        local: Some(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)),
    };
    let net = nat::probe(&probes, 43288, true).await;
    let error = net.open_error.unwrap();
    assert!(error.contains("::1"), "{error}");
    assert!(
        error.contains("aucune box") || error.contains("no box"),
        "{error}"
    );
}

#[test]
fn natpmp_asks_the_default_gateway_of_the_system_and_guesses_the_dot_one_last() {
    let local = Some(std::net::IpAddr::from([192, 168, 1, 42]));
    let freebox = Ipv4Addr::new(192, 168, 1, 254);
    let at = |ip: [u8; 4]| Some(SocketAddr::from((ip, nat::NATPMP_PORT)));
    // The default route's gateway (a Freebox at .254), not a .1 guessed.
    assert_eq!(
        nat::natpmp_target(None, None, Some(freebox), local),
        at([192, 168, 1, 254])
    );
    // The box UPnP found first; the one given (the tests) before all.
    assert_eq!(
        nat::natpmp_target(None, Some([192, 168, 1, 253].into()), Some(freebox), local),
        at([192, 168, 1, 253])
    );
    let given = SocketAddr::from((Ipv4Addr::LOCALHOST, 5999));
    assert_eq!(
        nat::natpmp_target(
            Some(given),
            Some([192, 168, 1, 253].into()),
            Some(freebox),
            local
        ),
        Some(given)
    );
    // No route known: the .1, the last resort; no IPv4 address at all: nothing.
    assert_eq!(
        nat::natpmp_target(None, None, None, local),
        at([192, 168, 1, 1])
    );
    assert_eq!(nat::natpmp_target(None, None, None, None), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_that_refuses_the_port_is_said_in_clear_with_what_to_do() {
    // A box that says its address but refuses every mapping (NAT-PMP « out of resources »).
    let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let natpmp = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            let out: Vec<u8> = match (n, buf[1]) {
                (2, 0) => vec![0, 128, 0, 0, 0, 0, 0, 1, 100, 72, 3, 9],
                (12, 1) => vec![0, 129, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
                _ => continue,
            };
            let _ = socket.send_to(&out, from);
        }
    });
    let probes = nat::Probes {
        upnp: None,
        natpmp: Some(natpmp),
        natpmp_on: true,
        stun: Vec::new(),
        wait: Duration::from_millis(800),
        local: Some(Ipv4Addr::new(192, 168, 1, 42).into()),
    };
    let net = nat::probe(&probes, 51820, true).await;
    assert!(net.opened.is_none());
    assert_eq!(net.gateway, Some(Ipv4Addr::LOCALHOST.into()));
    let error = net.open_error.unwrap();
    assert!(error.contains("192.168.1.42"), "{error}");
    assert!(error.contains("NAT-PMP"), "{error}");
    assert!(error.contains("51820"), "{error}");
    assert!(
        error.contains("choisissez un autre port") || error.contains("choose another port"),
        "{error}"
    );
    // The box's own address on the Internet is not said in the error.
    assert!(!error.contains("100.72.3.9"), "{error}");
}

// ---------- a big state read by pages (ESC-99) ----------

/// A conversation as an agent leaves it after days of work: its tools' results (some of them images read, in base64),
/// its thinking, its answers, a permission at its end. `tools` calls, about `tools` × 2.6 KB of log.
fn long_conversation(tools: usize) -> Vec<Value> {
    use serde_json::json;
    let image = "iVBORw0KGgo".repeat(100 << 10 >> 4);
    let mut items = Vec::new();
    for n in 0..tools {
        if n % 10 == 0 {
            items.push(json!({ "id": format!("u{n}"), "kind": "user", "text": format!("message {n}"), "images": 0,
                               "ts": n, "queued": false }));
        }
        items.push(json!({ "id": format!("h{n}"), "kind": "thinking", "text": "réflexion ".repeat(60), "streaming": false }));
        let result = if n % 50 == 0 {
            json!({ "content": [{ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": image } }] })
        } else {
            json!({ "content": "sortie de l'outil, ligne après ligne\n".repeat(60) })
        };
        items.push(json!({ "id": format!("t{n}"), "kind": "tool", "name": "Bash", "status": "ok", "ts": n,
                           "input": { "command": format!("cargo nextest run -p escouade {n}"), "description": "tests" },
                           "result": result }));
        items.push(json!({ "id": format!("s{n}"), "kind": "text", "parent": format!("t{n}"), "text": "sous-agent" }));
        if n % 4 == 0 {
            items.push(json!({ "id": format!("x{n}"), "kind": "text", "text": "Fait. ".repeat(80), "streaming": false }));
        }
    }
    items.push(
        json!({ "id": "perm", "kind": "permission", "toolUseId": "perm", "toolName": "Bash",
                       "input": { "command": "git push origin main" }, "canAlways": false }),
    );
    items
}

/// An agent of the core, its conversation `items` on disk, kept as the app keeps one, without a process.
fn put_agent(h: &Headless, id: &str, items: &[Value]) {
    let conversations = h.core.data.conversations();
    crate::conv::write_log(&conversations, id, items).unwrap();
    let meta = crate::model::AgentMeta {
        id: id.into(),
        project_id: "p-big".into(),
        name: id.into(),
        account: crate::accounts::PRINCIPAL.into(),
        ..Default::default()
    };
    let rt = crate::agent::AgentRt::new(meta, &conversations);
    h.core
        .agents
        .write()
        .insert(id.into(), Arc::new(parking_lot::Mutex::new(rt)));
}

/// A call through `ws`, its answer's text and value read: the length of what came, the value, the error's code.
async fn call_sized(
    ws: &mut Ws,
    id: u64,
    cmd: &str,
    args: Value,
) -> (usize, Option<Value>, Option<String>) {
    let Value::Object(args) = args else {
        panic!("an object")
    };
    send(
        ws,
        &ToServer::Call {
            id,
            cmd: cmd.into(),
            args,
            body: None,
            headers: Default::default(),
        },
    )
    .await;
    loop {
        match tokio::time::timeout(Duration::from_secs(60), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => {
                if let Ok(ToClient::Reply {
                    id: got, ok, code, ..
                }) = serde_json::from_str(&t)
                {
                    if got == id {
                        return (t.len(), ok, code);
                    }
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                panic!("closed before the answer to {cmd}")
            }
            Ok(Some(Ok(_))) => {}
            Err(_) => panic!("no answer to {cmd} in 60 s"),
        }
    }
}

/// ESC-99: a phone paired on a core of tens of agents, one of them of a conversation of tens of megabytes (its tools'
/// results, images among them), reads through its tunnel the glance, then that conversation by pages, each bounded,
/// down to its start; the whole conversation, asked as the app of before asked it again and again, is refused at once
/// (`too-large`) and never fills its queue; it is never closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_reads_a_big_state_by_pages_through_the_tunnel_and_is_never_closed() {
    let (h, api, _token) = core("phone-big-state", Listen::Nothing).await;
    let chef = long_conversation(16_000);
    let log =
        std::fs::metadata(h.core.data.conversations().join("chef.jsonl")).map_or(0, |m| m.len());
    assert_eq!(log, 0);
    put_agent(&h, "chef", &chef);
    let log = std::fs::metadata(h.core.data.conversations().join("chef.jsonl"))
        .unwrap()
        .len();
    assert!(log > 40 << 20, "a conversation of {log} bytes only");
    for n in 0..40 {
        put_agent(&h, &format!("agent-{n}"), &long_conversation(300));
    }
    turn_on(&h).await;
    let (_payload, _device, token, phone) = paired_by_qr(&h).await;
    let s = phone.reach(20).await.unwrap();
    let mut ws = open_raw(s, &proxied_head(&token, &TUNNEL_ADDRESS.to_string()))
        .await
        .unwrap();
    assert!(matches!(hello(&mut ws, "").await, ToClient::Welcome { .. }));

    let (size, glance, code) = call_sized(
        &mut ws,
        1,
        "space_glance",
        serde_json::json!({ "counts": false }),
    )
    .await;
    assert_eq!(code, None);
    assert!(glance.is_some());
    assert!(size < 1 << 20, "a glance of {size} bytes");

    // The app of before: the whole conversation, asked again before its answer came. Refused at once, each.
    for id in 10..14u64 {
        send(
            &mut ws,
            &ToServer::Call {
                id,
                cmd: "get_conversation".into(),
                args: serde_json::json!({ "id": "chef" })
                    .as_object()
                    .unwrap()
                    .clone(),
                body: None,
                headers: Default::default(),
            },
        )
        .await;
    }
    let mut refused = 0;
    while refused < 4 {
        match next(&mut ws).await.expect("an answer, never a close") {
            ToClient::Reply { id, code, .. } if (10..14).contains(&id) => {
                assert_eq!(code.as_deref(), Some(crate::remoteapi::codes::TOO_LARGE));
                refused += 1;
            }
            _ => {}
        }
    }

    // The last page, then the earlier ones down to the start, each bounded.
    let shown = chef
        .iter()
        .filter(|i| i["parent"].is_null() && i["kind"] != "thinking")
        .count();
    let (size, page, code) = call_sized(
        &mut ws,
        20,
        "conversation_page",
        serde_json::json!({ "id": "chef" }),
    )
    .await;
    assert_eq!(code, None);
    let page = page.unwrap();
    assert!(
        size <= crate::convpage::PAGE_BYTES + (4 << 10),
        "a page of {size} bytes"
    );
    assert_eq!(page["total"], shown);
    assert_eq!(
        page["items"].as_array().unwrap().len(),
        crate::convpage::PAGE
    );
    assert_eq!(
        page["items"].as_array().unwrap().last().unwrap()["id"],
        "perm"
    );
    let mut before = page["start"].as_u64().unwrap();
    let mut read = page["items"].as_array().unwrap().len() as u64;
    let mut id = 21;
    let mut largest = size;
    while before > 0 {
        let (size, page, code) = call_sized(
            &mut ws,
            id,
            "conversation_page",
            serde_json::json!({ "id": "chef", "before": before, "limit": crate::convpage::MAX_PAGE }),
        )
        .await;
        assert_eq!(code, None);
        let page = page.unwrap();
        let items = page["items"].as_array().unwrap();
        assert!(!items.is_empty());
        assert!(items
            .iter()
            .all(|i| i.get("result").is_none() && i["kind"] != "thinking"));
        largest = largest.max(size);
        read += items.len() as u64;
        before = page["start"].as_u64().unwrap();
        id += 1;
    }
    assert_eq!(read as usize, shown);
    assert!(
        largest <= crate::convpage::PAGE_BYTES + (4 << 10),
        "a page of {largest} bytes"
    );
    // The page that ends on the request: the permission whole, what the agent wrote before it.
    let (_, page, _) = call_sized(
        &mut ws,
        id,
        "conversation_page",
        serde_json::json!({ "id": "chef", "until": "perm", "limit": 20 }),
    )
    .await;
    let page = page.unwrap();
    let last = page["items"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["input"]["command"], "git push origin main");
    assert!(last.get("cut").is_none());

    // Never closed, and never much waiting for it.
    assert_eq!(api.counts().closed_slow.load(Ordering::Relaxed), 0);
    assert_eq!(api.clients(), 1);
    let (_, glance, code) =
        call_sized(&mut ws, id + 1, "space_glance", serde_json::json!({})).await;
    assert!(code.is_none() && glance.is_some());
    h.stop();
}

/// SR8G-06: the connections of the tunnel are shared by peer. A phone that opens all it can keeps a part of them alone;
/// another phone still reaches the API and shakes hands.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_opens_all_it_can_leaves_room_to_another_phone() {
    let (h, _api, token) = core("phone-share", Listen::Nothing).await;
    let udp = turn_on(&h).await;
    let greedy = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 2));
    h.core.phone.add_peer("Pixel avide", &greedy.key()).unwrap();
    let other = Phone::new(udp, core_key(&h), Ipv4Addr::new(10, 77, 0, 3));
    h.core.phone.add_peer("Pixel", &other.key()).unwrap();
    // All it can at once: held open, nothing sent (the API waits 10 s for a handshake).
    let tries = (0..stack::MAX_CONNECTIONS).map(|_| greedy.reach(5));
    let held: Vec<_> = futures_util::future::join_all(tries)
        .await
        .into_iter()
        .flatten()
        .collect();
    assert!(!held.is_empty());
    let tunnel = h.core.phone.tunnel().unwrap();
    // Let the core take or refuse each of them.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let accepted = tunnel.counts().accepted.load(Ordering::Relaxed);
    assert!(
        accepted <= stack::PEER_CONNECTIONS as u64,
        "{accepted} connections of one peer taken"
    );
    let stream = other
        .reach(10)
        .await
        .expect("the other phone reaches the API");
    let mut ws = open(
        stream,
        &TUNNEL_ADDRESS.to_string(),
        Some("capacitor://localhost"),
    )
    .await
    .expect("the other phone's WebSocket opens");
    let welcome = hello(&mut ws, &token).await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    drop(held);
    h.stop();
}

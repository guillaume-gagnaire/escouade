//! The bodies of the server's fuzzing targets (the package `fuzz/` at the root of the repository, TS-18), and a test
//! that plays them in every run.
//!
//! - [`bodies`]: what a client sends before anything is checked: each request body as CBOR, the header of the
//!   versions' handshake, the address a proxy gives. The handshake accepts the server's version alone (and the one
//!   before), and the address is the peer's or one the header names, never anything else.
//! - [`requests`]: the real routes, in memory, on a server of small bounds over a temporary SQLite base: a request
//!   made of the bytes (a route and its ids, a session or none, the version, the type, the body) from no one, from a
//!   device taken out of the team, from a member or from an administrator of a team, on that team or another. The
//!   server never fails (no 5xx); nothing but the open routes answers without a session; no route of a team answers
//!   the device taken out of it, nor anyone on a team they are not a member of; a member never does what is the
//!   administrator's (enrol a device, change a role, revoke another device, change who has access to a project that
//!   exists, write the team's list of projects).
//! - [`isolation`]: a run of requests from two accounts, each with its team: no answer to one carries a byte of the
//!   other (MT-11).

mod isolation;

pub use isolation::isolation;

use std::net::SocketAddr;

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use tower::ServiceExt as _;

use crate::api::wire::*;
use crate::api::CATALOG_STREAM;
use crate::config::{Config, Rates};
use crate::transport::{cbor, handshake, listen};
use crate::util::Id;
use crate::Server;

pub fn bodies(data: &[u8]) {
    let _ = cbor::decode::<EnrollRequest>(data);
    let _ = cbor::decode::<ChallengeRequest>(data);
    let _ = cbor::decode::<SessionRequest>(data);
    let _ = cbor::decode::<EnrollmentRequest>(data);
    let _ = cbor::decode::<RoleRequest>(data);
    let _ = cbor::decode::<PairOpen>(data);
    let _ = cbor::decode::<PairTry>(data);
    let _ = cbor::decode::<PairAnswer>(data);
    let _ = cbor::decode::<AppendRequest>(data);
    let _ = cbor::decode::<AccessWire>(data);
    let _ = cbor::decode::<ClaimRequest>(data);
    let _ = cbor::decode::<TokenRequest>(data);
    let _ = cbor::decode::<SnapshotPut>(data);
    if let Ok(v) = HeaderValue::from_bytes(data) {
        // A client that says its protocol alone speaks that one alone: served when the server serves it.
        let ours = handshake::Protocols::OURS;
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(handshake::HEADER, v.clone());
        let refused = handshake::refusal(ours, &headers);
        let said = v.to_str().ok().and_then(|s| s.trim().parse::<u32>().ok());
        assert_eq!(
            refused.is_none(),
            said.is_some_and(|p| (ours.min_client..=ours.protocol).contains(&p)),
            "the handshake on {v:?}"
        );
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let peer: SocketAddr = "10.0.0.2:5000".parse().expect("an address");
        assert_eq!(
            listen::client_address(Some(peer), Some(text), false),
            Some(peer.ip())
        );
        if let Some(ip) = listen::client_address(Some(peer), Some(text), true) {
            assert!(
                // The peer, or the last hop the header names, read as an address (`D::` is `d::`).
                ip == peer.ip()
                    || text
                        .rsplit(',')
                        .next()
                        .and_then(|last| last.trim().parse::<std::net::IpAddr>().ok())
                        == Some(ip),
                "an address from nowhere: {ip} from {text:?}"
            );
        }
    }
}

/// Who sends a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Who {
    Nobody,
    Garbage,
    Revoked,
    Member,
    Admin,
}

/// The routes, by method and template: `{T}` the team, `{d}` a device, `{p}` a project, `{t}` a ticket, `{f}` a file, `{s}` a slot,
/// `{h}` the hash of a token.
const ROUTES: &[(&str, &str, bool)] = &[
    // (method, template, open without a session)
    ("GET", "/healthz", true),
    ("GET", "/.well-known/escouade", true),
    ("GET", "/join/{f}", true),
    ("POST", "/v2/enroll", true),
    ("POST", "/v2/auth/challenge", true),
    ("POST", "/v2/auth/session", true),
    ("GET", "/v2/teams/{T}/devices", false),
    ("GET", "/v2/teams/{T}/devices/enrollments", false),
    ("POST", "/v2/teams/{T}/devices/enrollments", false),
    ("DELETE", "/v2/teams/{T}/devices/enrollments/{h}", false),
    ("GET", "/v2/teams/{T}/devices/enrollments/alerts", false),
    ("POST", "/v2/teams/{T}/devices/{d}/revoke", false),
    ("POST", "/v2/teams/{T}/devices/{d}/role", false),
    ("POST", "/v2/teams/{T}/pair", false),
    ("GET", "/v2/pair/{s}", true),
    ("DELETE", "/v2/teams/{T}/pair/{s}", false),
    ("POST", "/v2/pair/{s}/try", true),
    ("GET", "/v2/teams/{T}/pair/{s}/try", false),
    ("POST", "/v2/teams/{T}/pair/{s}/answer", false),
    ("POST", "/v2/pair/{s}/take", true),
    ("GET", "/v2/teams/{T}/stream?since=0", false),
    ("POST", "/v2/teams/{T}/stream", false),
    (
        "GET",
        "/v2/teams/{T}/projects/{p}/stream?since=0&limit=3",
        false,
    ),
    ("POST", "/v2/teams/{T}/projects/{p}/stream", false),
    ("GET", "/v2/teams/{T}/projects/{p}/access", false),
    ("PUT", "/v2/teams/{T}/projects/{p}/access", false),
    ("GET", "/v2/teams/{T}/projects/{p}/claims", false),
    ("POST", "/v2/teams/{T}/projects/{p}/claims/{t}", false),
    ("POST", "/v2/teams/{T}/projects/{p}/claims/{t}/renew", false),
    (
        "POST",
        "/v2/teams/{T}/projects/{p}/claims/{t}/release",
        false,
    ),
    ("POST", "/v2/teams/{T}/projects/{p}/keys", false),
    ("GET", "/v2/teams/{T}/projects/{p}/snapshot", false),
    ("PUT", "/v2/teams/{T}/projects/{p}/snapshot", false),
    ("GET", "/v2/teams/{T}/projects/{p}/files/{f}", false),
    ("PUT", "/v2/teams/{T}/projects/{p}/files/{f}", false),
    ("DELETE", "/v2/teams/{T}/projects/{p}/files/{f}", false),
    ("GET", "/v2/teams/{T}/files/usage", false),
    ("GET", "/v2/teams/{T}/files/{f}", false),
    ("PUT", "/v2/teams/{T}/files/{f}", false),
    ("DELETE", "/v2/teams/{T}/files/{f}", false),
    ("GET", "/v2/live", false),
    ("GET", "/v2/me", false),
];

struct Bench {
    rt: tokio::runtime::Runtime,
    router: axum::Router,
    admin: (Id, String),
    member: (Id, String),
    /// Taken out of the team: its session stays, for the routes outside a team.
    revoked: (Id, String),
    project: Id,
    team: Id,
}

async fn call(
    router: &axum::Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let (status, _, bytes) = send(router, method, path, token, body).await;
    (status, bytes)
}

/// A request, and its whole answer.
async fn send(
    router: &axum::Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut r = Request::builder()
        .method(method)
        .uri(path)
        .header("escouade-protocol", crate::PROTOCOL.to_string())
        .header("content-type", cbor::CONTENT_TYPE);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let answer = router
        .clone()
        .oneshot(r.body(Body::from(body)).expect("a request"))
        .await
        .expect("an answer");
    let (parts, body) = answer.into_parts();
    let bytes = axum::body::to_bytes(body, 64 << 20).await.expect("a body");
    (parts.status, parts.headers, bytes.to_vec())
}

async fn enrol(router: &axum::Router, token: &str, seed: [u8; 32]) -> (Id, String) {
    let key = SigningKey::from_bytes(&seed);
    let (status, body) = call(
        router,
        Method::POST,
        "/v2/enroll",
        None,
        cbor::encode(&EnrollRequest {
            token: token.into(),
            public_key: key.verifying_key().to_bytes().to_vec(),
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "enrolled");
    let e: EnrollResponse = cbor::decode(&body).expect("an enrolment");
    let id: Id = e.device.as_slice().try_into().expect("an id");
    (id, sign_in(router, &key, id).await)
}

/// A session of the device `id` of key `key`.
async fn sign_in(router: &axum::Router, key: &SigningKey, id: Id) -> String {
    let (_, body) = call(
        router,
        Method::POST,
        "/v2/auth/challenge",
        None,
        cbor::encode(&ChallengeRequest {
            device: id.to_vec(),
        }),
    )
    .await;
    let c: ChallengeResponse = cbor::decode(&body).expect("a challenge");
    let challenge: [u8; 32] = c.challenge.as_slice().try_into().expect("32 bytes");
    let signature = key.sign(&crate::auth::signed_message(&id, &challenge));
    let (_, body) = call(
        router,
        Method::POST,
        "/v2/auth/session",
        None,
        cbor::encode(&SessionRequest {
            device: id.to_vec(),
            challenge: challenge.to_vec(),
            signature: signature.to_bytes().to_vec(),
        }),
    )
    .await;
    let t: TokenResponse = cbor::decode(&body).expect("a session");
    t.token
}

impl Bench {
    fn new() -> Bench {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let dir = std::env::temp_dir().join(format!(
            "escouade-team-server-fuzz-{}-{}",
            std::process::id(),
            hex::encode(crate::util::random::<4>())
        ));
        let mut config = Config::in_folder(&dir);
        config.limits.max_entry = 4096;
        config.limits.max_file = 16 << 10;
        config.limits.team_quota = 1 << 20;
        config.limits.page_bytes = 64 << 10;
        config.limits.session_ttl = std::time::Duration::from_secs(30 * 24 * 3600);
        config.rates = Rates::unpaced();
        let (router, admin, member, revoked, project, team) = rt.block_on(async {
            let server = Server::open(config).await.expect("the server opens");
            let router = server.router();
            // The team and its first administrator, as `POST /v2/teams` makes them.
            let key = SigningKey::from_bytes(&[1; 32]);
            let store = &server.app().store;
            let first = store
                .create_account(key.verifying_key().to_bytes(), crate::util::now())
                .await
                .expect("an account");
            let team: Id = crate::util::random();
            store
                .create_team(team, first.id, crate::util::now())
                .await
                .expect("a team");
            let admin = (first.id, sign_in(&router, &key, first.id).await);
            let at = |rest: &str| format!("/v2/teams/{}{rest}", hex::encode(team));
            let more = |router: axum::Router, token: String| async move {
                let (_, body) = call(
                    &router,
                    Method::POST,
                    &at("/devices/enrollments"),
                    Some(&token),
                    cbor::encode(&EnrollmentRequest::default()),
                )
                .await;
                cbor::decode::<TokenResponse>(&body).expect("a token").token
            };
            let t = more(router.clone(), admin.1.clone()).await;
            let member = enrol(&router, &t, [2; 32]).await;
            let t = more(router.clone(), admin.1.clone()).await;
            let revoked = enrol(&router, &t, [3; 32]).await;
            let (status, _) = call(
                &router,
                Method::POST,
                &at(&format!("/devices/{}/revoke", hex::encode(revoked.0))),
                Some(&admin.1),
                Vec::new(),
            )
            .await;
            assert!(status.is_success(), "revoked: {status}");
            let project = [7u8; 16];
            let append = cbor::encode(&ciborium::Value::Map(vec![
                ("kind".into(), "message".into()),
                ("payload".into(), ciborium::Value::Bytes(vec![1, 2, 3])),
            ]));
            let (status, _) = call(
                &router,
                Method::POST,
                &at(&format!("/projects/{}/stream", hex::encode(project))),
                Some(&admin.1),
                append,
            )
            .await;
            assert!(status.is_success(), "a project made: {status}");
            (router, admin, member, revoked, project, team)
        });
        Bench {
            rt,
            router,
            admin,
            member,
            revoked,
            project,
            team,
        }
    }
}

pub fn requests(data: &[u8]) {
    thread_local! {
        static BENCH: Bench = Bench::new();
    }
    BENCH.with(|b| one(b, data));
}

fn one(b: &Bench, data: &[u8]) {
    let mut bytes = data.iter().copied();
    let mut next = || bytes.next().unwrap_or(0);
    let who = match next() % 5 {
        0 => Who::Nobody,
        1 => Who::Garbage,
        2 => Who::Revoked,
        3 => Who::Member,
        _ => Who::Admin,
    };
    let (method, template, open) = ROUTES[usize::from(next()) % ROUTES.len()];
    let pick = next();
    let id = |known: Id| -> String {
        match pick % 4 {
            0 => hex::encode(known),
            1 => hex::encode(b.admin.0),
            2 => hex::encode(CATALOG_STREAM),
            _ => "zz".repeat(16),
        }
    };
    let device = match pick % 3 {
        0 => b.member.0,
        1 => b.admin.0,
        _ => b.revoked.0,
    };
    let path = template
        .replace("{d}", &id(device))
        .replace("{p}", &id(b.project))
        .replace("{t}", &id([9; 16]))
        .replace("{f}", &id([8; 16]))
        .replace("{h}", &hex::encode([7; 32]))
        .replace("{s}", ["AB1", "000", "ZZZ", "a/b"][usize::from(pick) % 4])
        .replace(
            "{T}",
            &match pick % 5 {
                // Another team, which nobody is a member of: 404 to everyone.
                4 => hex::encode([5u8; 16]),
                _ => hex::encode(b.team),
            },
        );
    let protocol = next();
    let kind = next();
    let body: Vec<u8> = data.get(6..).unwrap_or_default().to_vec();
    let mut r = Request::builder().method(method).uri(&path);
    match protocol % 4 {
        0 => r = r.header("escouade-protocol", "1"),
        1 => {}
        2 => r = r.header("escouade-protocol", "0"),
        _ => r = r.header("escouade-protocol", crate::PROTOCOL.to_string()),
    }
    match kind % 3 {
        0 => r = r.header("content-type", cbor::CONTENT_TYPE),
        1 => r = r.header("content-type", "application/octet-stream"),
        _ => {}
    }
    let token = match who {
        Who::Nobody => None,
        Who::Garbage => Some("not-a-session".to_string()),
        Who::Revoked => Some(b.revoked.1.clone()),
        Who::Member => Some(b.member.1.clone()),
        Who::Admin => Some(b.admin.1.clone()),
    };
    if let Some(t) = &token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let Ok(request) = r.body(Body::from(body)) else {
        return;
    };
    let status = b.rt.block_on(async {
        let answer = b.router.clone().oneshot(request).await.expect("an answer");
        let status = answer.status();
        let _ = axum::body::to_bytes(answer.into_body(), 64 << 20).await;
        status
    });
    assert!(
        !status.is_server_error(),
        "{status} for {who:?} {method} {path}"
    );
    if status.is_success() {
        assert!(
            !template.starts_with("/v2/teams/") || path.contains(&hex::encode(b.team)),
            "{status} on a team nobody here is a member of: {who:?} {method} {path}"
        );
        let admin_only = matches!(
            template,
            "/v2/teams/{T}/devices/enrollments"
                | "/v2/teams/{T}/devices/enrollments/{h}"
                | "/v2/teams/{T}/devices/enrollments/alerts"
                | "/v2/teams/{T}/devices/{d}/role"
        ) || template == "/v2/teams/{T}/devices/{d}/revoke"
            && device != b.member.0
            || template == "/v2/teams/{T}/projects/{p}/access"
                && method == "PUT"
                && path.contains(&hex::encode(b.project))
            || template == "/v2/teams/{T}/projects/{p}/stream"
                && method == "POST"
                && path.contains(&hex::encode(CATALOG_STREAM));
        match who {
            Who::Nobody | Who::Garbage => {
                assert!(
                    open,
                    "{status} without a valid session for {who:?} {method} {path}"
                )
            }
            // Out of the team, its session alive: the routes outside a team only, never one of the team.
            Who::Revoked => assert!(
                open || !template.starts_with("/v2/teams/"),
                "{status} for a device out of the team: {method} {path}"
            ),
            Who::Member => assert!(
                !admin_only,
                "a member did what is the administrator's: {method} {path}"
            ),
            Who::Admin => {}
        }
    }
}

#[cfg(test)]
mod tests {
    /// The bodies on a few inputs and on the seeds committed in `fuzz/seeds/` (`server-bodies`, `server-requests`,
    /// `server-isolation`).
    #[test]
    fn the_targets_hold() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..300 {
            let len = (next() % 80) as usize;
            let data: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            super::bodies(&data);
            super::requests(&data);
        }
        // Runs of requests of the two sides, forty of them.
        for _ in 0..40 {
            let data: Vec<u8> = (0..400).map(|_| next() as u8).collect();
            super::isolation(&data);
        }
        // Every route, by everyone.
        for who in 0..5u8 {
            for route in 0..super::ROUTES.len() as u8 {
                for pick in 0..4u8 {
                    super::requests(&[who, route, pick, 0, 0, 0, 0xa0]);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/seeds");
        // `ESCOUADE_WRITE_SEEDS=1` writes them again: a body of each route, the handshake's header, a forwarded
        // address; a request of each route by each sender.
        if std::env::var("ESCOUADE_WRITE_SEEDS").as_deref() == Ok("1") {
            use crate::api::wire::*;
            use crate::transport::cbor::encode;
            let write = |target: &str, name: &str, bytes: &[u8]| {
                let dir = root.join(target);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(name), bytes).unwrap();
            };
            write(
                "server-bodies",
                "enroll",
                &encode(&EnrollRequest {
                    token: "t".into(),
                    public_key: vec![1; 32],
                }),
            );
            write(
                "server-bodies",
                "session",
                &encode(&SessionRequest {
                    device: vec![2; 16],
                    challenge: vec![3; 32],
                    signature: vec![4; 64],
                }),
            );
            write(
                "server-bodies",
                "pair-try",
                &encode(&PairTry {
                    message: vec![5; 33],
                    confirm: vec![6; 32],
                }),
            );
            write(
                "server-bodies",
                "pair-take",
                &encode(&PairTake {
                    token: "0".repeat(32),
                }),
            );
            write(
                "server-bodies",
                "enrollment",
                &encode(&EnrollmentRequest {
                    expires_in: Some(60),
                    token_hash: Some(vec![7; 32]),
                    ..Default::default()
                }),
            );
            write(
                "server-bodies",
                "bomb",
                &[
                    0xa1, 0x67, b'p', b'a', b'y', b'l', b'o', b'a', b'd', 0x5b, 0x40, 0, 0, 0, 0,
                    0, 0, 0,
                ],
            );
            write("server-bodies", "header", b" 1 ");
            write("server-bodies", "forwarded", b"1.1.1.1, 203.0.113.7");
            for who in 0..5u8 {
                for route in [2u8, 6, 8, 18, 20, 22, 24, 32] {
                    write(
                        "server-requests",
                        &format!("who-{who}-route-{route}"),
                        &[who, route, 0, 0, 0, 0, 0xa0],
                    );
                }
            }
            // Each route by B's administrator and by its newcomer: on its team, on A's, then with A's ids on its own
            // (two choices of them) and on A's; twelve routes a seed.
            // What ends the team, last of its seed.
            let mut routes: Vec<u8> = (0..super::isolation::ROUTES.len() as u8).collect();
            routes.sort_by_key(|r| {
                let ends = ["/v2/teams/{team}", "/v2/teams/{team}/members/me"];
                ends.contains(&super::isolation::ROUTES[*r as usize].1)
            });
            for (n, some) in routes.chunks(12).enumerate() {
                for (name, who) in [("admin", 4u8), ("newcomer", 7)] {
                    let mut run = Vec::new();
                    for route in some {
                        for (team, ids) in [(0, 0), (1, 0), (0, 1), (0, 5), (1, 1)] {
                            run.extend([who, *route, team, ids, 0, 8, b'n']);
                        }
                    }
                    write("server-isolation", &format!("{name}-{n}"), &run);
                }
            }
            // The pairing from end to end, then a request answered and a team left.
            let run = |steps: &[(u8, &str, &str)]| -> Vec<u8> {
                let route = |method: &str, path: &str| {
                    super::isolation::ROUTES
                        .iter()
                        .position(|r| *r == (method, path))
                        .expect("a route") as u8
                };
                steps
                    .iter()
                    .flat_map(|(who, method, path)| [*who, route(method, path), 0, 0, 0, 0])
                    .collect()
            };
            write(
                "server-isolation",
                "pairing",
                &run(&[
                    (0, "POST", "/v2/teams/{team}/pair"),
                    (4, "POST", "/v2/teams/{team}/pair"),
                    (0, "GET", "/v2/pair/{slot}"),
                    (0, "POST", "/v2/pair/{slot}/try"),
                    (4, "GET", "/v2/teams/{team}/pair/{slot}/try"),
                    (0, "GET", "/v2/teams/{team}/pair/{slot}/try"),
                    (0, "POST", "/v2/teams/{team}/pair/{slot}/answer"),
                    (0, "POST", "/v2/pair/{slot}/take"),
                    (0, "POST", "/v2/teams/{team}/pair"),
                    (0, "DELETE", "/v2/teams/{team}/pair/{slot}"),
                ]),
            );
            write(
                "server-isolation",
                "entry",
                &run(&[
                    (0, "GET", "/v2/teams/{team}/requests"),
                    (0, "POST", "/v2/teams/{team}/requests/{request}/accept"),
                    (3, "GET", "/v2/teams/{team}/stream"),
                    (4, "POST", "/v2/teams/{team}/requests/{request}/refuse"),
                    (7, "GET", "/v2/me"),
                    (3, "DELETE", "/v2/teams/{team}/members/me"),
                    (3, "GET", "/v2/me"),
                ]),
            );
            // What passes only after another step: each with its ids and its number.
            let story = |steps: &[(u8, &str, &str, u8, u8)]| -> Vec<u8> {
                steps
                    .iter()
                    .flat_map(|(who, method, path, ids, n)| {
                        let mut step = run(&[(*who, method, path)]);
                        step[3] = *ids;
                        step[5] = *n;
                        step
                    })
                    .collect()
            };
            const P: &str = "/v2/teams/{team}/projects/{project}";
            let p = |rest: &str| format!("{P}{rest}");
            let (p_stream, p_file) = (p("/stream"), p("/files/{file}"));
            write(
                "server-isolation",
                "leases-and-claims",
                &story(&[
                    (2, "POST", "/v2/teams/{team}/leases/{name}", 0, 0),
                    (2, "GET", "/v2/teams/{team}/leases/{name}", 0, 0),
                    (2, "POST", "/v2/teams/{team}/leases/{name}/renew", 0, 1),
                    (2, "POST", "/v2/teams/{team}/leases/{name}/release", 0, 1),
                    (0, "POST", &p("/claims/{ticket}/renew"), 0, 1),
                    (0, "POST", &p("/claims/{ticket}/hand"), 4, 1),
                    (1, "POST", &p("/claims/{ticket}/release"), 0, 2),
                    (4, "GET", &p("/claims"), 0, 0),
                    (0, "POST", &p("/claims/{ticket}/hand"), 6, 1),
                    (0, "POST", &p("/claims/{ticket}/withdraw"), 2, 1),
                    (0, "POST", &p("/claims/{ticket}/withdraw"), 2, 2),
                    (0, "GET", "/v2/teams/{team}/files/{file}", 0, 0),
                ]),
            );
            write(
                "server-isolation",
                "snapshots",
                &story(&[
                    (0, "POST", &p("/stream"), 0, 0),
                    (0, "POST", &p("/stream"), 0, 0),
                    (1, "PUT", &p("/snapshot"), 0, 2),
                    (1, "POST", &p("/snapshot/unreadable"), 0, 2),
                    (0, "GET", "/v2/teams/{team}/snapshots/unreadable", 0, 0),
                    (4, "GET", "/v2/teams/{team}/snapshots/unreadable", 0, 0),
                    (0, "DELETE", &p("/snapshot"), 0, 2),
                    (5, "GET", &p("/snapshot"), 0, 0),
                ]),
            );
            write(
                "server-isolation",
                "devices",
                &story(&[
                    (0, "POST", "/v2/teams/{team}/devices/enrollments", 0, 0),
                    (3, "POST", "/v2/enroll", 0, 0),
                    (0, "POST", "/v2/teams/{team}/devices/{device}/role", 4, 2),
                    (0, "POST", "/v2/teams/{team}/devices/{device}/revoke", 4, 0),
                    (1, "GET", "/v2/teams/{team}/stream", 0, 0),
                    (5, "GET", "/v2/teams/{team}/devices", 0, 0),
                    (3, "POST", "/v2/teams", 0, 0),
                    (3, "GET", "/v2/me", 0, 0),
                    (7, "GET", "/v2/me", 0, 0),
                ]),
            );
            // What a team says to the operator and to whoever has its id (MT-10), each from both sides and without a
            // session: on its own team then the other's, under each choice of hash; the granted token used; the
            // stream of the certificate written past the words given, then the rest of it read.
            let told = |steps: &[(u8, &str, &str, u8, u8, u8, u8)]| -> Vec<u8> {
                steps
                    .iter()
                    .flat_map(|(who, method, path, team, ids, body, n)| {
                        let mut step = run(&[(*who, method, path)]);
                        step[2..].copy_from_slice(&[*team, *ids, *body, *n]);
                        step
                    })
                    .collect()
            };
            let mut recovery = Vec::new();
            for (who, ids) in [(3u8, 0u8), (4, 1), (8, 0), (8, 1)] {
                for n in 0..4u8 {
                    recovery.push((who, "POST", "/v2/recovery", n % 2, ids, 0, n));
                    recovery.push((who, "POST", "/v2/recovery/state", 0, ids, 0, n));
                }
            }
            recovery.extend([
                (3, "POST", "/v2/enroll", 0, 0, 5, 0),
                (3, "GET", "/v2/teams/{team}/stream", 0, 0, 0, 0),
                (7, "GET", "/v2/teams/{team}/stream", 1, 0, 0, 0),
                (0, "DELETE", "/v2/teams/{team}", 0, 0, 0, 0),
                (3, "POST", "/v2/recovery/state", 0, 0, 0, 3),
                (8, "GET", "/v2/passages/{team}", 0, 0, 0, 0),
            ]);
            write("server-isolation", "recovery", &told(&recovery));
            const BLOCKED: &str = "/v2/teams/{team}/blocked";
            write(
                "server-isolation",
                "blocked",
                &told(&[
                    (0, "POST", BLOCKED, 0, 0, 0, 0),
                    (0, "POST", BLOCKED, 0, 2, 0, 1),
                    (4, "POST", BLOCKED, 1, 1, 0, 0),
                    (4, "POST", BLOCKED, 0, 1, 0, 1),
                    (0, "GET", BLOCKED, 0, 0, 0, 0),
                    (4, "GET", BLOCKED, 0, 0, 0, 0),
                    (4, "GET", BLOCKED, 1, 0, 0, 0),
                    (8, "GET", BLOCKED, 0, 0, 0, 0),
                    (4, "POST", "/v2/server/drop-entry", 1, 1, 0, 1),
                    (4, "POST", "/v2/server/recovery", 1, 1, 0, 1),
                    (4, "GET", "/v2/server/asked", 0, 0, 0, 0),
                ]),
            );
            const ANY: u8 = 0xe0; // The stream of the certificate in place of a project.
            let mut passages = vec![(8, "GET", "/v2/passages/{team}", 0, 0, 0, 0)];
            for n in 0..9u8 {
                passages.push((0, "POST", &*p_stream, ANY, 0, 0, n % 3));
            }
            passages.extend([
                (0, "PUT", &*p_file, ANY, 0, 0, 0),
                (1, "POST", &*p_stream, ANY, 0, 0, 0),
                (4, "POST", &*p_stream, ANY | 1, 0, 0, 0),
                (4, "GET", &*p_stream, ANY | 1, 0, 0, 0),
                (4, "GET", &*p_stream, ANY, 0, 0, 0),
                (8, "GET", "/v2/passages/{team}", 0, 0, 0, 0),
                (4, "GET", "/v2/passages/{team}", 0, 0, 0, 0),
                (4, "GET", "/v2/passages/{team}", 1, 0, 0, 0),
            ]);
            write("server-isolation", "passages", &told(&passages));
            // The backup and the restoration, as their owner would do them.
            let mut management = Vec::new();
            for who in [0u8, 4, 8] {
                for (method, path) in [
                    ("POST", "/v2/server/backup"),
                    ("GET", "/v2/server/backup"),
                    ("GET", "/v2/server/backup/{offset}"),
                    ("DELETE", "/v2/server/backup"),
                    ("POST", "/v2/server/restore"),
                    ("PUT", "/v2/server/restore/{offset}"),
                    ("GET", "/v2/server/restore"),
                    ("POST", "/v2/server/restore/apply"),
                    ("POST", "/v2/server/update"),
                ] {
                    management.push((who, method, path, 0, 0, 0, 0));
                }
            }
            write("server-isolation", "management", &told(&management));
            // Each side keeps something under the same ids as the other: its own comes back, never the other's.
            write(
                "server-isolation",
                "same-ids",
                &story(&[
                    (0, "POST", "/v2/teams/{team}/pair", 0, 0),
                    (0, "POST", "/v2/pair/{slot}/try", 0, 0),
                    (4, "GET", "/v2/teams/{team}/pair/{slot}/try", 1, 0),
                    (4, "GET", "/v2/accounts/devices/pair/{slot}/try", 1, 0),
                    (4, "PUT", "/v2/teams/{team}/files/{file}", 1, 0),
                    (4, "GET", "/v2/teams/{team}/files/{file}", 1, 0),
                    (0, "GET", "/v2/teams/{team}/files/{file}", 0, 0),
                    (4, "POST", &p("/stream"), 1, 0),
                    (4, "GET", &p("/stream"), 1, 0),
                    (0, "GET", &p("/stream"), 0, 0),
                    (4, "POST", &p("/claims/{ticket}"), 1, 0),
                    (4, "GET", &p("/claims"), 1, 0),
                    (0, "GET", &p("/claims"), 0, 0),
                    (4, "GET", &p("/snapshot"), 1, 0),
                ]),
            );
            write(
                "server-isolation",
                "account",
                &story(&[
                    (0, "POST", "/v2/accounts/devices/pair", 0, 0),
                    (0, "GET", "/v2/pair/{slot}", 0, 0),
                    (0, "POST", "/v2/pair/{slot}/try", 0, 0),
                    (0, "GET", "/v2/accounts/devices/pair/{slot}/try", 0, 0),
                    (0, "POST", "/v2/accounts/devices/pair/{slot}/answer", 0, 0),
                    (0, "POST", "/v2/accounts/devices", 0, 0),
                    (4, "GET", "/v2/me", 0, 0),
                    (0, "POST", "/v2/accounts/devices/{device}/revoke", 16, 0),
                ]),
            );
        }
        for (name, target) in [
            ("server-bodies", super::bodies as fn(&[u8])),
            ("server-requests", super::requests),
            ("server-isolation", super::isolation),
        ] {
            for e in std::fs::read_dir(root.join(name)).expect("the seeds") {
                target(&std::fs::read(e.unwrap().path()).unwrap());
            }
        }
    }
}

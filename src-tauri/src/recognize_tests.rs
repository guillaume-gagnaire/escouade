//! « Ajouter un serveur » (EX-1, ESC-873): each outcome of the recognition against a server of each kind — the real
//! team server and escouade-server's remote API, and fake ones for the servers published before
//! `/.well-known/escouade` (a team server of protocol 1, `--browser`, the handshake alone) and for what is not
//! Escouade; the probe carrying nothing secret; SSH and http refused before any request; the kind retained.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;

use crate::headless::Headless;
use crate::headless_tests::data;
use crate::model::Settings;
use crate::servers::recognize::{read_input, recognize, AddProblem, By, Input, Recognition, Step};
use crate::servertrust::{self, ServerKind};

/// What a fake server saw: the heads of its requests, the frames of its WebSockets.
#[derive(Default, Clone)]
struct Seen {
    heads: Arc<Mutex<Vec<String>>>,
    frames: Arc<Mutex<Vec<String>>>,
}

impl Seen {
    fn heads(&self) -> Vec<String> {
        self.heads.lock().unwrap().clone()
    }
    fn frames(&self) -> Vec<String> {
        self.frames.lock().unwrap().clone()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fake {
    /// `/.well-known/escouade` says `team`, of the protocol this build speaks (2, MT).
    WellKnownTeam,
    /// `/.well-known/escouade` says `team` of protocol 1: a team server of before MT, to install again (ESC-862).
    WellKnownTeamV1,
    /// `/.well-known/escouade` says `run`, of a protocol this build does not speak yet.
    WellKnownRunTooNew,
    /// A team server of before `/.well-known/escouade`, its protocol said (ESC-856).
    TeamBefore(u32),
    /// escouade-server served with `--browser`, of before `/.well-known/escouade`.
    Browser,
    /// escouade-server's remote API alone, behind a domain, of before `/.well-known/escouade`.
    Hello,
    /// A web server, not Escouade.
    Other,
    /// One that sends elsewhere.
    Redirects(SocketAddr),
    /// One whose answer does not end.
    Endless,
}

fn answer(status: &str, content_type: &str, extra: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn not_found() -> Vec<u8> {
    answer("404 Not Found", "text/plain", "", b"not found")
}

/// A fake server of the kind `fake`, in http on the loopback: its address and what it saw.
async fn fake(fake: Fake) -> (SocketAddr, Seen) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Seen::default();
    let s = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let seen = s.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut b = [0u8; 1];
                    if stream.read(&mut b).await.unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                seen.heads.lock().unwrap().push(head.clone());
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                let lower = head.to_ascii_lowercase();
                if lower.contains("upgrade: websocket") {
                    if fake != Fake::Hello {
                        let _ = stream.write_all(&not_found()).await;
                        return;
                    }
                    let key = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .starts_with("sec-websocket-key:")
                                .then(|| l.split_once(':').unwrap().1.trim().to_string())
                        })
                        .unwrap();
                    let accept = tokio_tungstenite::tungstenite::handshake::derive_accept_key(
                        key.as_bytes(),
                    );
                    let _ = stream
                        .write_all(
                            format!(
                                "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {accept}\r\n\r\n"
                            )
                            .as_bytes(),
                        )
                        .await;
                    let mut ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
                        stream,
                        Role::Server,
                        None,
                    )
                    .await;
                    if let Some(Ok(Message::Text(t))) = ws.next().await {
                        seen.frames.lock().unwrap().push(t.to_string());
                    }
                    let refused = serde_json::json!({
                        "t": "refused", "code": "token", "error": "no token",
                        "serverVersion": "2.3.0", "protocol": 2, "minProtocol": 1
                    });
                    let _ = ws.send(Message::text(refused.to_string())).await;
                    let _ = ws.close(None).await;
                    return;
                }
                let well_known = path == escouade_cert::wellknown::PATH;
                let bytes = match (fake, path.as_str()) {
                    (Fake::WellKnownTeam, _) if well_known => answer(
                        "200 OK",
                        "application/json",
                        "",
                        br#"{"escouade":"team","protocol":2,"minProtocol":2,"claimable":false,"tls":"public"}"#,
                    ),
                    (Fake::WellKnownTeamV1, _) if well_known => answer(
                        "200 OK",
                        "application/json",
                        "",
                        br#"{"escouade":"team","protocol":1,"minProtocol":1,"claimable":false,"tls":"public"}"#,
                    ),
                    (Fake::WellKnownRunTooNew, _) if well_known => answer(
                        "200 OK",
                        "application/json",
                        "",
                        br#"{"escouade":"run","protocol":99,"minProtocol":99}"#,
                    ),
                    (Fake::TeamBefore(_), "/healthz") => answer("200 OK", "text/plain", "", b"ok\n"),
                    (Fake::TeamBefore(p), v1) if v1.starts_with("/v1/") => answer(
                        "404 Not Found",
                        "application/cbor",
                        &format!("escouade-protocol: {p}\r\n"),
                        &[0xa1, 0x65, b'e', b'r', b'r', b'o', b'r', 0x61, b'x'],
                    ),
                    (Fake::Browser, "/") => answer(
                        "200 OK",
                        "text/html",
                        "",
                        br#"<!doctype html><html><head><meta name="escouade-served" content="escouade-server" /></head></html>"#,
                    ),
                    (Fake::Redirects(to), _) => answer(
                        "302 Found",
                        "text/html",
                        &format!("location: http://{to}/accueil?q=1\r\n"),
                        b"",
                    ),
                    (Fake::Endless, _) => {
                        let _ = stream
                            .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/html\r\nconnection: close\r\n\r\n")
                            .await;
                        let piece = vec![b'x'; 64 << 10];
                        for _ in 0..1024 {
                            if stream.write_all(&piece).await.is_err() {
                                break;
                            }
                            seen.frames.lock().unwrap().push(String::new());
                        }
                        return;
                    }
                    (Fake::Other, "/") => answer("200 OK", "text/html", "", b"<html>intranet</html>"),
                    _ => not_found(),
                };
                let _ = stream.write_all(&bytes).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, seen)
}

fn allow(_: &str) -> anyhow::Result<()> {
    Ok(())
}

async fn recognized(data: &Path, typed: &str) -> Recognition {
    recognize(&Settings::default(), data, &allow, typed).await
}

/// The probe carried nothing secret: no token, no cookie, no name; the handshake's token empty.
fn nothing_secret(seen: &Seen) {
    for head in seen.heads() {
        let lower = head.to_ascii_lowercase();
        for header in [
            "authorization:",
            "cookie:",
            "proxy-authorization:",
            "x-escouade",
        ] {
            assert!(!lower.contains(header), "{header} in {head}");
        }
        let path = head.split_whitespace().nth(1).unwrap_or("");
        assert!(!path.contains('?') && !path.contains("token"), "{head}");
    }
    for frame in seen.frames() {
        let hello: serde_json::Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(hello["t"], "hello", "{frame}");
        assert_eq!(hello["token"], "", "{frame}");
        assert!(hello.get("session").is_none(), "{frame}");
    }
}

#[test]
fn the_field_takes_an_address_or_a_team_link_and_refuses_ssh_and_http_before_any_request() {
    for (typed, url, host) in [
        ("team.acme.fr", "https://team.acme.fr", "team.acme.fr"),
        (
            "  https://Team.Acme.fr/join/x  ",
            "https://team.acme.fr",
            "team.acme.fr",
        ),
        (
            "escouade.acme.fr:8443",
            "https://escouade.acme.fr:8443",
            "escouade.acme.fr:8443",
        ),
        (
            "wss://vm.tailnet.ts.net/remote",
            "https://vm.tailnet.ts.net",
            "vm.tailnet.ts.net",
        ),
        (
            "http://127.0.0.1:4120",
            "http://127.0.0.1:4120",
            "127.0.0.1:4120",
        ),
        (
            "http://localhost:4121/",
            "http://localhost:4121",
            "localhost:4121",
        ),
    ] {
        assert_eq!(
            read_input(typed),
            Input::Address {
                url: url.into(),
                host: host.into()
            },
            "{typed}"
        );
    }
    let link = "escouade://team/join/team.acme.fr/0a1b#s=x&t=y";
    assert_eq!(read_input(link), Input::Link(link.into()));
    for (typed, refused) in [
        ("moi@machine", AddProblem::Ssh),
        ("ssh moi@machine", AddProblem::Ssh),
        ("ssh://machine:22", AddProblem::Ssh),
        ("escouade@vps.example.net:2222", AddProblem::Ssh),
        ("https://moi@team.acme.fr", AddProblem::Ssh),
        ("http://team.acme.fr", AddProblem::Http),
        ("http://10.0.0.5:46480", AddProblem::Http),
        ("ftp://team.acme.fr", AddProblem::Http),
        ("escouade://autre/chose", AddProblem::Link),
        ("", AddProblem::Empty),
        ("https://", AddProblem::Empty),
    ] {
        assert_eq!(read_input(typed), Input::Refused(refused), "{typed}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_a_form_of_ssh_http_and_the_policy_send_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (addr, seen) = fake(Fake::WellKnownTeam).await;
    let link = format!(
        "escouade://team/join/127.0.0.1:{}/0a1b#s=x&t=y",
        addr.port()
    );
    assert_eq!(
        recognized(dir.path(), &link).await,
        Recognition::Link { link: link.clone() }
    );
    for (typed, expected) in [
        (format!("moi@127.0.0.1:{}", addr.port()), AddProblem::Ssh),
        ("http://team.acme.fr".into(), AddProblem::Http),
    ] {
        let Recognition::Problem { problem, tried } = recognized(dir.path(), &typed).await else {
            panic!("{typed}")
        };
        assert_eq!(problem, expected);
        assert!(tried.is_empty());
    }
    // This computer's policy, before any request.
    let refuse = |_: &str| -> anyhow::Result<()> { anyhow::bail!("refusé par la stratégie") };
    let r = recognize(
        &Settings::default(),
        dir.path(),
        &refuse,
        &format!("http://127.0.0.1:{}", addr.port()),
    )
    .await;
    assert!(
        matches!(r, Recognition::Problem { problem: AddProblem::Policy { ref message }, .. } if message.contains("stratégie")),
        "{r:?}"
    );
    assert!(
        seen.heads().is_empty(),
        "nothing reached the server: {:?}",
        seen.heads()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_real_team_server_and_escouade_server_are_recognized_by_well_known() {
    // The team server, as published (EX-0 gave it /.well-known/escouade).
    let (_server, host, task, _dir) = crate::teams_tests::server().await;
    let dir = tempfile::tempdir().unwrap();
    let Recognition::Recognized(team) = recognized(dir.path(), &format!("http://{host}")).await
    else {
        panic!("the team server not recognized")
    };
    assert_eq!(team.kind, ServerKind::Team);
    assert_eq!(team.by, By::WellKnown);
    assert_eq!(team.protocol, Some(escouade_team::wire::PROTOCOL));
    assert_eq!(team.certificate, "local");
    assert_eq!(team.host, host);
    let steps: Vec<_> = team.tried.iter().map(|t| (t.step, t.ok)).collect();
    assert_eq!(steps, [(Step::Reach, true), (Step::WellKnown, true)]);
    task.abort();

    // escouade-server's remote API.
    let (_d, data_dir) = data("esc873-run");
    let h = Headless::start(data_dir).unwrap();
    let api = h.serve_remote(0).await.unwrap();
    let Recognition::Recognized(run) =
        recognized(dir.path(), &format!("http://{}", api.addr())).await
    else {
        panic!("escouade-server not recognized")
    };
    assert_eq!(run.kind, ServerKind::Run);
    assert_eq!(run.by, By::WellKnown);
    assert_eq!(run.protocol, Some(crate::remoteapi::proto::PROTOCOL));
    // Recognizing it added nothing: no device on the server, no kind retained here.
    assert!(servertrust::kind_retained(dir.path(), &run.url).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_servers_published_before_well_known_are_recognized_by_their_marks() {
    let dir = tempfile::tempdir().unwrap();

    let (addr, seen) = fake(Fake::WellKnownTeam).await;
    let Recognition::Recognized(r) = recognized(dir.path(), &format!("http://{addr}")).await else {
        panic!()
    };
    assert_eq!(
        (r.kind, r.by, r.claimable),
        (ServerKind::Team, By::WellKnown, Some(false))
    );
    nothing_secret(&seen);

    // A team server of before `/.well-known/escouade` is one of protocol 1: known by its marks, and refused since
    // MT (ESC-862), to install again, as one that says protocol 1 by `/.well-known/escouade`.
    for before in [Fake::TeamBefore(1), Fake::WellKnownTeamV1] {
        let (addr, seen) = fake(before).await;
        let Recognition::Problem { problem, tried } =
            recognized(dir.path(), &format!("http://{addr}")).await
        else {
            panic!()
        };
        assert_eq!(
            problem,
            AddProblem::TeamBefore {
                host: addr.to_string(),
                protocol: 1
            }
        );
        let wk = tried.iter().find(|t| t.step == Step::WellKnown).unwrap();
        if before == Fake::WellKnownTeamV1 {
            assert!(wk.ok, "its protocol read by /.well-known/escouade");
        } else {
            assert_eq!((wk.ok, wk.detail.as_deref()), (false, Some("404")));
        }
        nothing_secret(&seen);
    }

    let (addr, seen) = fake(Fake::Browser).await;
    let Recognition::Recognized(r) = recognized(dir.path(), &format!("http://{addr}")).await else {
        panic!()
    };
    assert_eq!((r.kind, r.by), (ServerKind::Run, By::Page));
    nothing_secret(&seen);

    let (addr, seen) = fake(Fake::Hello).await;
    let Recognition::Recognized(r) = recognized(dir.path(), &format!("http://{addr}")).await else {
        panic!()
    };
    assert_eq!(
        (r.kind, r.by, r.protocol),
        (ServerKind::Run, By::Hello, Some(2))
    );
    assert_eq!(seen.frames().len(), 1, "one handshake");
    nothing_secret(&seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_failure_says_what_happened() {
    let dir = tempfile::tempdir().unwrap();

    // It answers, but it is not Escouade: and what was tried.
    let (addr, seen) = fake(Fake::Other).await;
    let Recognition::Problem { problem, tried } =
        recognized(dir.path(), &format!("http://{addr}")).await
    else {
        panic!()
    };
    assert_eq!(
        problem,
        AddProblem::NotEscouade {
            host: addr.to_string()
        }
    );
    let steps: Vec<_> = tried.iter().map(|t| (t.step, t.ok)).collect();
    assert_eq!(
        steps,
        [
            (Step::Reach, true),
            (Step::WellKnown, false),
            (Step::Hello, false)
        ]
    );
    nothing_secret(&seen);

    // A team server of a protocol this Escouade no longer speaks: to install again.
    let (addr, _) = fake(Fake::TeamBefore(0)).await;
    let Recognition::Problem { problem, .. } =
        recognized(dir.path(), &format!("http://{addr}")).await
    else {
        panic!()
    };
    assert_eq!(
        problem,
        AddProblem::TeamBefore {
            host: addr.to_string(),
            protocol: 0
        }
    );

    // A server of a protocol too new: this Escouade to update.
    let (addr, _) = fake(Fake::WellKnownRunTooNew).await;
    let Recognition::Problem { problem, .. } =
        recognized(dir.path(), &format!("http://{addr}")).await
    else {
        panic!()
    };
    assert_eq!(
        problem,
        AddProblem::Version {
            host: addr.to_string(),
            server_kind: ServerKind::Run,
            update: "client".into()
        }
    );

    // Nothing listens there.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let Recognition::Problem { problem, tried } =
        recognized(dir.path(), &format!("http://127.0.0.1:{port}")).await
    else {
        panic!()
    };
    assert!(
        matches!(problem, AddProblem::Unreachable { ref host, .. } if host == &format!("127.0.0.1:{port}")),
        "{problem:?}"
    );
    assert_eq!(tried.len(), 1);
    assert!(!tried[0].ok);

    // A name that does not resolve (`.invalid` never does, RFC 6761).
    let Recognition::Problem { problem, .. } = recognized(dir.path(), "nothing-here.invalid").await
    else {
        panic!()
    };
    assert_eq!(
        problem,
        AddProblem::NoName {
            host: "nothing-here.invalid".into()
        }
    );
}

/// An address that sends elsewhere is said, with where, and nothing is asked there (ESC-909). The app's other clients (the
/// updates, the voice models, the store…) keep following theirs: a download goes through one.
#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_is_said_and_not_followed_the_apps_other_clients_follow_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let (elsewhere, asked) = fake(Fake::WellKnownTeam).await;
    let (addr, _) = fake(Fake::Redirects(elsewhere)).await;
    let Recognition::Problem { problem, .. } =
        recognized(dir.path(), &format!("http://{addr}")).await
    else {
        panic!("followed")
    };
    assert_eq!(
        problem,
        AddProblem::Redirect {
            host: addr.to_string(),
            to: format!("http://{elsewhere}/accueil"),
        }
    );
    assert!(asked.heads().is_empty(), "{:?}", asked.heads());

    let app = crate::tls::app_builder(&Settings::default())
        .unwrap()
        .build()
        .unwrap();
    let reply = app.get(format!("http://{addr}/file")).send().await.unwrap();
    assert_eq!(reply.url().port(), Some(elsewhere.port()));
    assert_eq!(asked.heads().len(), 1);
}

/// A server whose answer does not end: the recognition reads the head of it and stops (ESC-909).
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_an_end_is_read_at_its_head_only() {
    let dir = tempfile::tempdir().unwrap();
    let (addr, seen) = fake(Fake::Endless).await;
    let found = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        recognized(dir.path(), &format!("http://{addr}")),
    )
    .await
    .expect("it ends");
    assert!(
        matches!(
            &found,
            Recognition::Problem {
                problem: AddProblem::NotEscouade { .. },
                ..
            }
        ),
        "{found:?}"
    );
    // What the system's buffers took, not the 64 MiB of each answer.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(seen.frames().len() < 1024, "{}", seen.frames().len());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kind_is_retained_and_a_change_of_kind_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (addr, _) = fake(Fake::WellKnownTeam).await;
    let url = format!("http://{addr}");
    servertrust::retain_kind(dir.path(), &url, ServerKind::Run).unwrap();
    let Recognition::Problem { problem, .. } = recognized(dir.path(), &url).await else {
        panic!("a server added as an execution server taken as a team's")
    };
    let AddProblem::KindChanged {
        was, now, message, ..
    } = problem
    else {
        panic!("{problem:?}")
    };
    assert_eq!((was, now), (ServerKind::Run, ServerKind::Team));
    assert!(
        message.contains("serveur d’équipe") || message.contains("team server"),
        "{message}"
    );

    // Retained the same: fine; another: refused, the first kept.
    assert!(servertrust::retain_kind(dir.path(), &url, ServerKind::Run).is_ok());
    assert!(servertrust::retain_kind(dir.path(), &url, ServerKind::Team).is_err());
    assert_eq!(
        servertrust::kind_retained(dir.path(), &url),
        Some(ServerKind::Run)
    );
    // Removed, then added again as it answers now.
    servertrust::forget_kind(dir.path(), &url).unwrap();
    let Recognition::Recognized(r) = recognized(dir.path(), &url).await else {
        panic!()
    };
    assert_eq!(r.kind, ServerKind::Team);

    // The team client retains its servers' kind: a team opened on a server added as an execution server is refused.
    let other = "https://team.acme.fr".to_string();
    servertrust::retain_kind(dir.path(), &other, ServerKind::Run).unwrap();
    assert!(
        servertrust::retain_kind(dir.path(), "https://team.acme.fr:443/v1", ServerKind::Team)
            .is_err()
    );
}

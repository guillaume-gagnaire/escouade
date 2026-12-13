//! A server reached by its https address (EX-3, ESC-875, `docs/TEAM-MULTI.md` § 4.5, § 10.2, § 12.5): no SSH, no
//! account on its host. The window speaks to a **door** of this computer's core, on its 127.0.0.1, as it spoke to the
//! end of an SSH tunnel; the door goes on to the server in wss and proves this computer there.
//!
//! - **The certificate** (EX-0): each connection reaches the server by `servertrust::reach_why` first. A public
//!   certificate is validated as any site's; a server's own one is accepted pinned alone, its signed rotation followed
//!   without asking; a certificate changed without it, or one never proved, is refused, and **nothing is sent**: the
//!   door stops there and says it (`certificate`), as a host key of SSH would.
//! - **The device** (the motive of the browser's proof, BC-2): this computer's key (Ed25519, its seed in the keychain,
//!   the key `ESCOUADE_OWNER` names) signs the server's challenge, bound to the address reached, to the fingerprint of
//!   the server's own certificate, to the device and to what it is for (`remoteapi::claim::desk_message`). No token
//!   crosses the network. A server claimed before EX-3 (its device one of a token) is reached with its token, over
//!   the same pinned TLS.
//! - **The window's side**: the door takes a `Host` of its own port on the loopback alone, and an `Origin` of
//!   Escouade's window alone (DNS rebinding, a page of the machine); its first message carries the door's secret, drawn
//!   for this run (the window reads it with the link, `server_link`): another program of this computer reaches nothing
//!   without it. `hello`, `updateServer`, `unpair` and `rotateCertificate` are what the window and the poste's dialogs
//!   send; the door makes each a proof of the key (`prove` with `update`, `forget`, `rotate`), then relays every
//!   message both ways as it comes.
//! - **http**: to the loopback alone (`check_url`), for the development; anywhere else, refused before anything leaves.
//!
//! What the server says is data: relayed, never run here.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use escouade_cert::client::{ReachError, Reached};
use escouade_cert::Seen;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::Message;

use crate::model::Settings;
use crate::remoteapi::claim as c;
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::servertrust;

use super::recognize::Io;

/// The door's refusal when the server's certificate is not one to trust: nothing was sent.
pub const CERTIFICATE: &str = "certificate";
/// The door's refusal when the server does not answer (the window tries again).
pub const UNREACHABLE: &str = "unreachable";

/// Where the door goes, read again at each connection (the device or the token may change): the server's address, this
/// computer's device of a key there (none: a device of a token, claimed before EX-3, and its token), and the seed of
/// this computer's key.
#[derive(Clone)]
pub struct Upstream {
    pub url: String,
    pub device: Option<String>,
    pub token: Option<String>,
    pub seed: [u8; 32],
}

/// What the door reads at each connection: where it goes, and this computer's settings (its proxy, its authorities).
pub type Fetch = Arc<dyn Fn() -> Option<(Upstream, Settings)> + Send + Sync>;

/// What the door says of a server it will not reach until the user does something (a certificate refused).
pub type OnProblem = Arc<dyn Fn(String) + Send + Sync>;

/// A door of this computer's loopback to a server reached over https.
pub struct Door {
    pub port: u16,
    secret: String,
    stop: Arc<Notify>,
    stopped: Arc<Mutex<bool>>,
}

impl Door {
    /// The door on 127.0.0.1:`port` (the same one when it is free, else another), for the server `fetch` reads; data,
    /// the folder of the pins.
    pub async fn start(
        port: Option<u16>,
        fetch: Fetch,
        data: PathBuf,
        on_problem: OnProblem,
    ) -> std::io::Result<Arc<Door>> {
        let listener = match port.filter(|p| *p != 0) {
            Some(p) => match TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).await {
                Ok(l) => l,
                Err(_) => TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?,
            },
            None => TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?,
        };
        let port = listener.local_addr()?.port();
        let door = Arc::new(Door {
            port,
            secret: escouade_mcp::new_token(),
            stop: Arc::new(Notify::new()),
            stopped: Arc::new(Mutex::new(false)),
        });
        let me = door.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    a = listener.accept() => a,
                    _ = me.stop.notified() => return,
                };
                let Ok((tcp, from)) = accepted else { continue };
                if !from.ip().is_loopback() {
                    continue;
                }
                let one = Connection {
                    port,
                    secret: me.secret.clone(),
                    fetch: fetch.clone(),
                    data: data.clone(),
                    on_problem: on_problem.clone(),
                    stop: me.stop.clone(),
                    stopped: me.stopped.clone(),
                };
                tauri::async_runtime::spawn(async move { one.serve(tcp).await });
            }
        });
        Ok(door)
    }

    /// The secret the window's first message carries (with the link, never in the log).
    pub fn secret(&self) -> &str {
        &self.secret
    }

    /// No more connections, and the ones relayed closed.
    pub fn stop(&self) {
        *self.stopped.lock() = true;
        self.stop.notify_one();
        self.stop.notify_waiters();
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the window asked in its first message, and of what client.
enum Asked {
    Connect {
        session: Option<String>,
        protocol: Option<u32>,
        min_protocol: Option<u32>,
    },
    Update(String),
    Forget,
    Rotate,
}

struct Connection {
    port: u16,
    secret: String,
    fetch: Fetch,
    data: PathBuf,
    on_problem: OnProblem,
    stop: Arc<Notify>,
    stopped: Arc<Mutex<bool>>,
}

type Window = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;
type Upward = tokio_tungstenite::WebSocketStream<Box<dyn Io>>;

/// A refusal said to the window, in the protocol's words, then its socket closed.
async fn refuse(window: &mut Window, code: &str, error: String) {
    if let Ok(text) = serde_json::to_string(&ToClient::Refused {
        code: code.into(),
        error,
        server_version: None,
        protocol: None,
        min_protocol: None,
        update: None,
        reason: None,
        revoked: None,
        server_update: None,
    }) {
        let _ = window.send(Message::text(text)).await;
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), window.close(None)).await;
}

/// `127.0.0.1:<port>`, `localhost:<port>` or `[::1]:<port>`: the door's own `Host`, nothing else.
fn own_host(host: &str, port: u16) -> bool {
    let host = host.to_ascii_lowercase();
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}"))
}

impl Connection {
    async fn serve(self, tcp: tokio::net::TcpStream) {
        let port = self.port;
        // The window's WebSocket: the path of the API, a `Host` of this port on the loopback, no `Origin` but the
        // window's.
        #[allow(clippy::result_large_err)]
        let guard = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
            use tauri::http::StatusCode;
            let host = req
                .headers()
                .get("host")
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            let origin = req.headers().get("origin").and_then(|h| h.to_str().ok());
            let refused = |status: StatusCode, why: &str| {
                log::warn!("servers: the https door refused a connection: {why}");
                let mut r = ErrorResponse::new(Some(why.to_string()));
                *r.status_mut() = status;
                Err(r)
            };
            if req.uri().path() != proto::PATH {
                return refused(StatusCode::NOT_FOUND, "another path");
            }
            if !own_host(host, port) {
                return refused(StatusCode::FORBIDDEN, "a Host that is not the door's");
            }
            if origin.is_some_and(|o| !proto::ORIGINS.contains(&o)) {
                return refused(StatusCode::FORBIDDEN, "the Origin of a web page");
            }
            Ok(resp)
        };
        let accepted = tokio::time::timeout(
            proto::HELLO_WAIT,
            tokio_tungstenite::accept_hdr_async(tcp, guard),
        )
        .await;
        let Ok(Ok(mut window)) = accepted else {
            return;
        };
        let first = tokio::time::timeout(proto::HELLO_WAIT, window.next()).await;
        let Ok(Some(Ok(Message::Text(first)))) = first else {
            return;
        };
        let (version, token, asked) = match serde_json::from_str::<ToServer>(&first) {
            Ok(ToServer::Hello {
                version,
                token,
                session,
                protocol,
                min_protocol,
            }) => (
                version,
                token,
                Asked::Connect {
                    session,
                    protocol,
                    min_protocol,
                },
            ),
            Ok(ToServer::UpdateServer { token, version }) => (
                env!("CARGO_PKG_VERSION").to_string(),
                token,
                Asked::Update(version),
            ),
            Ok(ToServer::Unpair { token }) => {
                (env!("CARGO_PKG_VERSION").to_string(), token, Asked::Forget)
            }
            Ok(ToServer::RotateCertificate { token }) => {
                (env!("CARGO_PKG_VERSION").to_string(), token, Asked::Rotate)
            }
            _ => {
                refuse(
                    &mut window,
                    crate::remoteapi::codes::HANDSHAKE,
                    tr!(
                        "Ce poste n’attend ici que la fenêtre d’Escouade.",
                        "This computer waits for Escouade's window alone here."
                    ),
                )
                .await;
                return;
            }
        };
        // The door's secret: another program of this computer reaches nothing without it.
        if !escouade_mcp::same_token(&self.secret, &token) {
            log::warn!("servers: the https door refused a connection: not the door's secret");
            refuse(
                &mut window,
                crate::remoteapi::codes::TOKEN,
                tr!(
                    "Cette porte de ce poste attend la fenêtre d’Escouade.",
                    "This door of this computer waits for Escouade's window."
                ),
            )
            .await;
            return;
        }
        let Some((up, settings)) = (self.fetch)() else {
            refuse(
                &mut window,
                crate::remoteapi::codes::TOKEN,
                tr!(
                    "Ce serveur n’est plus connu de ce poste.",
                    "This server is no longer known to this computer."
                ),
            )
            .await;
            return;
        };
        let mut server = match self.reach(&settings, &up).await {
            Ok(s) => s,
            Err((code, error)) => {
                if code == CERTIFICATE {
                    (self.on_problem)(error.clone());
                }
                refuse(&mut window, code, error).await;
                return;
            }
        };
        let (server_ws, fingerprint) = (&mut server.0, server.1.as_deref());
        // The first message: the proof of this computer's key, or the token of a device claimed before EX-3.
        let sent = match (&up.device, &asked) {
            (Some(device), _) => {
                let (session, protocol, min_protocol) = match &asked {
                    Asked::Connect {
                        session,
                        protocol,
                        min_protocol,
                    } => (session.clone(), *protocol, *min_protocol),
                    _ => (
                        None,
                        Some(proto::PROTOCOL),
                        Some(proto::MIN_SERVER_PROTOCOL),
                    ),
                };
                ToServer::Prove {
                    version: version.clone(),
                    device: device.clone(),
                    session,
                    forget: matches!(asked, Asked::Forget),
                    protocol,
                    min_protocol,
                    address: Some(up.url.clone()),
                    update: match &asked {
                        Asked::Update(v) => Some(v.clone()),
                        _ => None,
                    },
                    rotate: matches!(asked, Asked::Rotate),
                }
            }
            (None, _) => {
                let token = up.token.clone().unwrap_or_default();
                match &asked {
                    Asked::Connect {
                        session,
                        protocol,
                        min_protocol,
                    } => ToServer::Hello {
                        version: version.clone(),
                        token,
                        session: session.clone(),
                        protocol: *protocol,
                        min_protocol: *min_protocol,
                    },
                    Asked::Update(v) => ToServer::UpdateServer {
                        token,
                        version: v.clone(),
                    },
                    Asked::Forget => ToServer::Unpair { token },
                    Asked::Rotate => ToServer::RotateCertificate { token },
                }
            }
        };
        if super::claim::send(server_ws, &sent).await.is_err() {
            refuse(&mut window, UNREACHABLE, unreachable_text(&up.url)).await;
            return;
        }
        if let (Some(device), ToServer::Prove { .. }) = (&up.device, &sent) {
            let purpose = match &asked {
                Asked::Connect { .. } => "connect",
                Asked::Update(_) => "update",
                Asked::Forget => "forget",
                Asked::Rotate => "rotate",
            };
            // Its challenge signed: anything else (a refusal) goes to the window as it came.
            match tokio::time::timeout(proto::HELLO_WAIT, server_ws.next()).await {
                Ok(Some(Ok(Message::Text(text)))) => {
                    match serde_json::from_str::<ToClient>(&text) {
                        Ok(ToClient::Challenge { challenge }) => {
                            let message = c::desk_message(
                                purpose,
                                &challenge,
                                &up.url,
                                fingerprint,
                                device,
                                &version,
                            );
                            let proof = ToServer::Proof {
                                challenge,
                                signature: c::sign(&up.seed, &message),
                            };
                            if super::claim::send(server_ws, &proof).await.is_err() {
                                refuse(&mut window, UNREACHABLE, unreachable_text(&up.url)).await;
                                return;
                            }
                        }
                        _ => {
                            let _ = window.send(Message::text(text)).await;
                            let _ =
                                tokio::time::timeout(Duration::from_secs(2), window.close(None))
                                    .await;
                            return;
                        }
                    }
                }
                _ => {
                    refuse(&mut window, UNREACHABLE, unreachable_text(&up.url)).await;
                    return;
                }
            }
        }
        relay(window, server.0, self.stop, self.stopped).await;
    }

    /// The server at `up.url`, its certificate validated, pinned or followed (EX-0): the WebSocket of its API and the
    /// fingerprint of its own certificate (hexadecimal), or why not (`certificate`: nothing sent; `unreachable`).
    async fn reach(
        &self,
        settings: &Settings,
        up: &Upstream,
    ) -> Result<(Upward, Option<String>), (&'static str, String)> {
        let ready = match servertrust::reach_why(settings, &self.data, &up.url).await {
            Ok(Reached::Ready(ready)) => ready,
            Ok(Reached::NeedsProof { refusal, .. }) => {
                return Err((CERTIFICATE, servertrust::said(&refusal)))
            }
            Err(ReachError::Refused(r)) => return Err((CERTIFICATE, servertrust::said(&r))),
            Err(ReachError::Net(e)) => {
                log::info!("servers: {} not reached: {e}", host_of(&up.url));
                return Err((UNREACHABLE, unreachable_text(&up.url)));
            }
        };
        let fingerprint = match &ready.seen {
            Some(Seen::Own(own)) => Some(own.fingerprint.hex()),
            _ => None,
        };
        let ws = super::claim::open(settings, &up.url, ready.tls.clone())
            .await
            .map_err(|e| {
                log::info!("servers: {} not reached: {}", host_of(&up.url), e.message);
                (UNREACHABLE, unreachable_text(&up.url))
            })?;
        Ok((ws, fingerprint))
    }
}

fn host_of(url: &str) -> String {
    escouade_cert::refusal::host_of(url).unwrap_or_else(|| url.to_string())
}

fn unreachable_text(url: &str) -> String {
    let host = host_of(url);
    tr!(
        "{host} ne répond pas. Le serveur est peut-être arrêté, ou derrière un VPN.",
        "{host} does not answer. The server may be stopped, or behind a VPN."
    )
}

/// Every message relayed both ways as it comes, until one side closes or the door stops.
async fn relay(window: Window, server: Upward, stop: Arc<Notify>, stopped: Arc<Mutex<bool>>) {
    let (mut to_window, mut from_window) = window.split();
    let (mut to_server, mut from_server) = server.split();
    loop {
        if *stopped.lock() {
            break;
        }
        tokio::select! {
            m = from_window.next() => match m {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => {
                    if to_server.send(m).await.is_err() { break; }
                }
                Some(Ok(Message::Close(frame))) => {
                    let _ = to_server.send(Message::Close(frame)).await;
                    break;
                }
                Some(Ok(_)) => {}
                _ => break,
            },
            m = from_server.next() => match m {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => {
                    if to_window.send(m).await.is_err() { break; }
                }
                Some(Ok(Message::Close(frame))) => {
                    let _ = to_window.send(Message::Close(frame)).await;
                    break;
                }
                Some(Ok(_)) => {}
                _ => break,
            },
            _ = stop.notified() => break,
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), to_window.close()).await;
    let _ = tokio::time::timeout(Duration::from_secs(1), to_server.close()).await;
}

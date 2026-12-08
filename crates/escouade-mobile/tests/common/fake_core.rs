//! A core of test for the car's calls (CAR-2), behind the peer of test of MO-3: the remote API's WebSocket as
//! `src-tauri/src/remoteapi/proto.rs` speaks it (`hello`, `welcome`, `refused`, `call`, `reply`, `ping`, `pong`, the
//! messages and binary frames of a channel), and the voice flow as `docs/CAR.md` § 8.6 says it. CAR-3 makes the real
//! one. Written plainly, apart from the crate: it notes what it was sent, and can cut, revoke and hang up.

use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket};

/// A handshake the core received.
#[derive(Debug, Clone)]
pub struct Hello {
    /// The token in the header the proxy writes.
    pub header: Option<String>,
    /// The token in the message (empty from the car's client).
    pub token: String,
    /// The protocol it said (ESC-834), none from a client of before.
    pub protocol: Option<u64>,
    pub session: Option<String>,
}

#[derive(Default)]
pub struct CoreState {
    pub token: String,
    pub version: String,
    /// The oldest protocol of a client it serves (ESC-834; 0: any). It speaks the protocol 1.
    pub min_client: u64,
    pub revoked: bool,
    pub hellos: Vec<Hello>,
    /// The calls, in order: their command and their arguments.
    pub calls: Vec<(String, Value)>,
    /// The sound that came up: the channel and the packet.
    pub up: Vec<(u64, Vec<u8>)>,
    pub agents: Value,
    /// The reason the core hangs up with, at the next turn of the connection that holds a flow.
    hang: Option<String>,
    /// The connections open, to cut them: a clone of each, taken out when it ends (a clone kept would keep it open).
    conns: Vec<(usize, TcpStream)>,
    next_conn: usize,
    sessions: usize,
}

pub struct FakeCore {
    pub addr: SocketAddr,
    pub state: Arc<Mutex<CoreState>>,
}

impl FakeCore {
    /// A core that knows the device of `token`, at `version`.
    pub fn start(token: &str, version: &str) -> FakeCore {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(CoreState {
            token: token.into(),
            version: version.into(),
            agents: json!({ "agents": [
                { "id": "overseer", "kind": "overseer", "name": "Chef d'escouade" },
                { "id": "a1", "kind": "agent", "name": "tests-e2e", "project": "Atlas", "state": "waiting" },
                { "id": "a2", "kind": "agent", "name": "api", "project": "Atlas", "state": "working" },
            ]}),
            ..CoreState::default()
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let shared = shared.clone();
                std::thread::spawn(move || serve(stream, &shared));
            }
        });
        FakeCore { addr, state }
    }

    pub fn state(&self) -> std::sync::MutexGuard<'_, CoreState> {
        self.state.lock().unwrap()
    }

    /// Cuts every connection, both ways.
    pub fn cut(&self) {
        for (_, c) in self.state().conns.drain(..) {
            let _ = c.shutdown(Shutdown::Both);
        }
    }

    /// Revokes the device: its connections cut, its handshakes refused from now on.
    pub fn revoke(&self) {
        self.state().revoked = true;
        self.cut();
    }

    /// The core hangs up the flow.
    pub fn hang_up(&self, reason: &str) {
        self.state().hang = Some(reason.into());
    }

    /// The commands called, in order.
    pub fn commands(&self) -> Vec<String> {
        self.state().calls.iter().map(|(c, _)| c.clone()).collect()
    }

    /// The arguments of the calls of `cmd`.
    pub fn args_of(&self, cmd: &str) -> Vec<Value> {
        self.state()
            .calls
            .iter()
            .filter(|(c, _)| c == cmd)
            .map(|(_, a)| a.clone())
            .collect()
    }

    /// The packets that came up, without their channel.
    pub fn packets(&self) -> Vec<Vec<u8>> {
        self.state().up.iter().map(|(_, p)| p.clone()).collect()
    }
}

fn frame(kind: u8, id: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(bytes);
    out
}

fn channel_of(args: &Value) -> Option<u64> {
    args.get("channel")?
        .as_str()?
        .strip_prefix("__CHANNEL__:")?
        .parse()
        .ok()
}

fn send(ws: &mut WebSocket<TcpStream>, v: Value) -> bool {
    ws.send(Message::text(v.to_string())).is_ok()
}

fn serve(stream: TcpStream, shared: &Mutex<CoreState>) {
    stream.set_nonblocking(false).unwrap();
    let header = Arc::new(Mutex::new(None::<String>));
    let seen = header.clone();
    #[allow(clippy::result_large_err)]
    let callback = |req: &tungstenite::handshake::server::Request,
                    resp: tungstenite::handshake::server::Response| {
        *seen.lock().unwrap() = req
            .headers()
            .get("x-escouade-device")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        Ok(resp)
    };
    let Ok(ws) = tungstenite::accept_hdr(stream, callback) else {
        return;
    };
    let header = header.lock().unwrap().clone();
    let mut s = shared.lock().unwrap();
    s.next_conn += 1;
    let me = s.next_conn;
    if let Ok(c) = ws.get_ref().try_clone() {
        s.conns.push((me, c));
    }
    drop(s);
    serve_ws(ws, header, shared);
    shared.lock().unwrap().conns.retain(|(id, _)| *id != me);
}

fn serve_ws(mut ws: WebSocket<TcpStream>, header: Option<String>, shared: &Mutex<CoreState>) {
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(10)))
        .unwrap();
    let mut welcomed = false;
    let mut voice: Option<u64> = None;
    loop {
        if voice.is_some() {
            let hang = shared.lock().unwrap().hang.take();
            if let Some(reason) = hang {
                send(
                    &mut ws,
                    json!({ "t": "channel", "channel": voice.unwrap(), "data": { "state": "closed", "reason": reason } }),
                );
                voice = None;
            }
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(_) => return,
        };
        match msg {
            Message::Text(t) => {
                let m: Value = serde_json::from_str(t.as_str()).unwrap();
                match m["t"].as_str().unwrap_or_default() {
                    "hello" => {
                        let token = m["token"].as_str().unwrap_or_default().to_string();
                        let session = m["session"].as_str().map(str::to_string);
                        let protocol = m["protocol"].as_u64();
                        let mut s = shared.lock().unwrap();
                        s.hellos.push(Hello {
                            header: header.clone(),
                            token: token.clone(),
                            protocol,
                            session: session.clone(),
                        });
                        let given = if token.is_empty() {
                            header.clone().unwrap_or_default()
                        } else {
                            token
                        };
                        let answer = if s.revoked || given != s.token {
                            json!({ "t": "refused", "code": "token", "error": "this device was revoked",
                                    "revoked": { "device": "Téléphone", "at": 0 } })
                        } else if match protocol {
                            // As the core's `proto::verdict`: by the protocol, else by the same version.
                            Some(p) => p < s.min_client,
                            None => m["version"].as_str() != Some(s.version.as_str()),
                        } {
                            json!({ "t": "refused", "code": "version", "error": "not the same version",
                                    "serverVersion": s.version, "update": "client" })
                        } else {
                            s.sessions += 1;
                            welcomed = true;
                            let resumed = session.is_some();
                            let session = session.unwrap_or_else(|| format!("s{}", s.sessions));
                            json!({ "t": "welcome", "version": s.version, "client": "c", "device": "Téléphone",
                                    "session": session, "resumed": resumed, "protocol": 1,
                                    "minProtocol": s.min_client.max(1) })
                        };
                        drop(s);
                        let refused = !welcomed;
                        send(&mut ws, answer);
                        if refused {
                            let _ = ws.close(None);
                            let _ = ws.flush();
                            return;
                        }
                    }
                    _ if !welcomed => return,
                    "ping" => {
                        send(&mut ws, json!({ "t": "pong", "id": m["id"] }));
                    }
                    "call" => {
                        let id = m["id"].clone();
                        let cmd = m["cmd"].as_str().unwrap_or_default().to_string();
                        let args = m["args"].clone();
                        let mut s = shared.lock().unwrap();
                        s.calls.push((cmd.clone(), args.clone()));
                        let agents = s.agents.clone();
                        drop(s);
                        let answer = match cmd.as_str() {
                            "device_car_state" | "send_message" => {
                                json!({ "t": "reply", "id": id, "ok": null })
                            }
                            "car_agents" => json!({ "t": "reply", "id": id, "ok": agents }),
                            "car_voice_open" if args["agent"] == "inconnu" => {
                                json!({ "t": "reply", "id": id, "error": "no such agent", "code": "unknown-agent" })
                            }
                            "car_voice_open" => {
                                voice = channel_of(&args);
                                json!({ "t": "reply", "id": id, "ok": { "voice": "v1" } })
                            }
                            "car_voice_close" => {
                                voice = None;
                                json!({ "t": "reply", "id": id, "ok": null })
                            }
                            // « Arrêter »: the reading stops, it listens again.
                            "car_voice_interrupt" => {
                                if let Some(channel) = voice {
                                    send(
                                        &mut ws,
                                        json!({ "t": "channel", "channel": channel, "data": { "state": "listening" } }),
                                    );
                                }
                                json!({ "t": "reply", "id": id, "ok": null })
                            }
                            _ => {
                                json!({ "t": "reply", "id": id, "error": "unknown", "code": "unknown-command" })
                            }
                        };
                        send(&mut ws, answer);
                    }
                    _ => {}
                }
            }
            Message::Binary(b) if b.len() >= 9 && b[0] == 6 && welcomed => {
                let channel = u64::from_be_bytes(b[1..9].try_into().unwrap());
                let packet = b[9..].to_vec();
                shared.lock().unwrap().up.push((channel, packet.clone()));
                if packet == b"fin" && voice == Some(channel) {
                    // The phrase is over: the core heard it, the agent answers.
                    send(
                        &mut ws,
                        json!({ "t": "channel", "channel": channel, "data": { "state": "thinking", "text": "tu as dit fin" } }),
                    );
                    send(
                        &mut ws,
                        json!({ "t": "channel", "channel": channel, "data": { "state": "speaking" } }),
                    );
                    for p in [&b"opus-1"[..], b"opus-2"] {
                        let _ = ws.send(Message::binary(frame(1, channel, p)));
                    }
                    // A frame of another channel is not this flow's.
                    let _ = ws.send(Message::binary(frame(1, channel + 100, b"autre")));
                    send(
                        &mut ws,
                        json!({ "t": "channel", "channel": channel, "data": { "state": "listening" } }),
                    );
                }
            }
            Message::Close(_) => return,
            _ => {}
        }
    }
}

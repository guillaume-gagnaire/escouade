//! A WebSocket of the remote API through the local proxy: the handshake (`Hello`, an empty token: the proxy writes the
//! device's), calls and their answers, the frames of a voice flow. Blocking, with timeouts: one thread holds it.

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use tungstenite::{Message, WebSocket};

use super::{CarError, Route};

/// The protocol of the remote API this client speaks, and the oldest of a core it speaks to (ESC-834): the core's
/// `remoteapi::proto::PROTOCOL` and `MIN_SERVER_PROTOCOL`, which `remoteapi_protocol_tests` checks these follow. A core
/// takes it by them, whatever its version of Escouade.
pub const PROTOCOL: u32 = 2;
pub const MIN_SERVER_PROTOCOL: u32 = 1;

/// What a connection reads at once before it looks at the clock again (a voice flow's turn).
pub(crate) const TICK: Duration = Duration::from_millis(10);

/// A message read, for the caller.
pub(crate) enum Read {
    /// Nothing within the time given.
    Nothing,
    Text(Value),
    Binary(Vec<u8>),
}

pub(crate) struct Conn {
    ws: WebSocket<TcpStream>,
}

/// Whether an error of a read is only its timeout.
fn timed_out(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

fn unreachable(e: impl std::fmt::Display) -> CarError {
    CarError::Unreachable(e.to_string())
}

impl Conn {
    /// Connects to the proxy, then the handshake; `session`: the one before a cut. Gives the connection and its session.
    pub(crate) fn open(
        route: &Route,
        version: &str,
        session: Option<&str>,
        wait: Duration,
    ) -> Result<(Conn, String), CarError> {
        if !route.is_live() {
            return Err(CarError::Stopped);
        }
        let until = Instant::now() + wait;
        let stream = TcpStream::connect_timeout(&route.proxy(), wait).map_err(|e| {
            if route.is_live() {
                unreachable(e)
            } else {
                CarError::Stopped
            }
        })?;
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(wait)).map_err(unreachable)?;
        stream.set_write_timeout(Some(wait)).map_err(unreachable)?;
        let (ws, _) = tungstenite::client(route.url(), stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r))
                if r.status().as_u16() == 403 =>
            {
                CarError::Stopped
            }
            other => unreachable(other),
        })?;
        let mut c = Conn { ws };
        let mut hello = json!({ "t": "hello", "version": version, "token": "",
                                "protocol": PROTOCOL, "minProtocol": MIN_SERVER_PROTOCOL });
        if let Some(s) = session.filter(|s| !s.is_empty()) {
            hello["session"] = Value::String(s.into());
        }
        c.send_json(&hello)?;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(CarError::Unreachable("no answer to the handshake".into()));
            }
            let Read::Text(m) = c.read(left)? else {
                continue;
            };
            match m.get("t").and_then(Value::as_str) {
                // A core of a protocol too old for this app (none said: a core of before them, which took it by its
                // version): refused here, as a core refuses an app too old.
                Some("welcome")
                    if m.get("protocol")
                        .and_then(Value::as_u64)
                        .is_some_and(|p| p > 0 && p < u64::from(MIN_SERVER_PROTOCOL)) =>
                {
                    c.close();
                    let server = m
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    return Err(CarError::Version {
                        text: format!(
                            "the core runs {server}, too old for this app: update the core"
                        ),
                        server,
                    });
                }
                Some("welcome") => {
                    let session = m
                        .get("session")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    return Ok((c, session));
                }
                Some("refused") => {
                    c.close();
                    return Err(refusal(&m));
                }
                _ => continue,
            }
        }
    }

    pub(crate) fn send_json(&mut self, v: &Value) -> Result<(), CarError> {
        self.ws
            .send(Message::text(v.to_string()))
            .map_err(unreachable)
    }

    /// Writes a binary frame without flushing it ([`flush`](Self::flush) sends what was written).
    pub(crate) fn write_binary(&mut self, bytes: Vec<u8>) -> Result<(), CarError> {
        self.ws.write(Message::binary(bytes)).map_err(unreachable)
    }

    pub(crate) fn flush(&mut self) -> Result<(), CarError> {
        self.ws.flush().map_err(unreachable)
    }

    /// Reads one message, waiting up to `wait`. A connection closed is [`CarError::Unreachable`].
    pub(crate) fn read(&mut self, wait: Duration) -> Result<Read, CarError> {
        let _ = self
            .ws
            .get_ref()
            .set_read_timeout(Some(wait.max(Duration::from_millis(1))));
        match self.ws.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str())
                .map(Read::Text)
                .unwrap_or(Read::Nothing)),
            Ok(Message::Binary(b)) => Ok(Read::Binary(b.to_vec())),
            Ok(Message::Close(_)) => Err(CarError::Unreachable("the core closed".into())),
            Ok(_) => Ok(Read::Nothing),
            Err(e) if timed_out(&e) => Ok(Read::Nothing),
            Err(e) => Err(unreachable(e)),
        }
    }

    /// Sends the call `id` and waits for its answer; what else comes meanwhile is left.
    pub(crate) fn call(
        &mut self,
        id: u64,
        cmd: &str,
        args: Map<String, Value>,
        wait: Duration,
    ) -> Result<Value, CarError> {
        self.send_json(&json!({ "t": "call", "id": id, "cmd": cmd, "args": args }))?;
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(CarError::Unreachable(format!("no answer to {cmd}")));
            }
            if let Read::Text(m) = self.read(left)? {
                if let Some(answer) = reply(&m, id) {
                    return answer;
                }
            }
        }
    }

    /// Closes, without waiting for the core's close.
    pub(crate) fn close(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
        let _ = self.ws.get_ref().shutdown(std::net::Shutdown::Both);
    }
}

/// What the core's `refused` says, for the native side. A refusal of the versions without a protocol (or protocol 0)
/// comes from a core of before the protocols, which took only its own version: whatever it said, the core is the one to
/// update, once, never this app (ESC-855).
pub(crate) fn refusal(m: &Value) -> CarError {
    let field = |k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let code = field("code");
    match code.as_str() {
        "token" => CarError::Revoked,
        "version"
            if !m
                .get("protocol")
                .and_then(Value::as_u64)
                .is_some_and(|p| p > 0) =>
        {
            let server = field("serverVersion");
            CarError::Version {
                text: format!(
                    "the core runs {server}, from before the protocols: update the core once"
                ),
                server,
            }
        }
        "version" => CarError::Version {
            server: field("serverVersion"),
            text: field("error"),
        },
        _ => CarError::Refused {
            code,
            text: field("error"),
        },
    }
}

/// The answer to the call `id` in `m`, if it is one.
pub(crate) fn reply(m: &Value, id: u64) -> Option<Result<Value, CarError>> {
    if m.get("t").and_then(Value::as_str) != Some("reply")
        || m.get("id").and_then(Value::as_u64) != Some(id)
    {
        return None;
    }
    Some(match m.get("error") {
        Some(e) if !e.is_null() => Err(CarError::Failed {
            code: m
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            text: e
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| e.to_string()),
        }),
        _ => Ok(m.get("ok").cloned().unwrap_or(Value::Null)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer_and_its_error() {
        let ok = json!({ "t": "reply", "id": 3, "ok": [1] });
        assert_eq!(reply(&ok, 3), Some(Ok(json!([1]))));
        assert_eq!(reply(&ok, 4), None);
        assert_eq!(
            reply(&json!({ "t": "reply", "id": 3 }), 3),
            Some(Ok(Value::Null))
        );
        assert_eq!(
            reply(
                &json!({ "t": "reply", "id": 3, "error": "non", "code": "scope" }),
                3
            ),
            Some(Err(CarError::Failed {
                code: "scope".into(),
                text: "non".into()
            }))
        );
        assert_eq!(reply(&json!({ "t": "channel", "id": 3 }), 3), None);
    }

    #[test]
    fn a_core_of_before_the_protocols_is_the_one_to_update_never_this_app() {
        // ESC-855: a core of before the protocols (none said, or 0) took only its own version, and may say to update
        // the app: the core is the one to update, once.
        for protocol in [None, Some(0)] {
            let mut m = json!({ "t": "refused", "code": "version", "serverVersion": "2.3.0-beta.13",
                                "error": "Mets à jour l'app" });
            if let Some(p) = protocol {
                m["protocol"] = json!(p);
            }
            let CarError::Version { server, text } = refusal(&m) else {
                panic!("{m}");
            };
            assert_eq!(server, "2.3.0-beta.13");
            assert!(text.contains("update the core"), "{text}");
            assert!(!text.contains("app"), "{text}");
        }
        // A core of a protocol says its own words.
        let m = json!({ "t": "refused", "code": "version", "serverVersion": "2.4.0", "protocol": 3,
                        "minProtocol": 3, "error": "update the app" });
        assert_eq!(
            refusal(&m),
            CarError::Version {
                server: "2.4.0".into(),
                text: "update the app".into()
            }
        );
        assert_eq!(
            refusal(&json!({ "t": "refused", "code": "token" })),
            CarError::Revoked
        );
        assert_eq!(
            refusal(&json!({ "t": "refused", "code": "policy", "error": "non" })),
            CarError::Refused {
                code: "policy".into(),
                text: "non".into()
            }
        );
    }
}

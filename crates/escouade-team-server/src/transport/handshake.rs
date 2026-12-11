//! The handshake of the protocols (`docs/TEAM-SERVER.md` §14, ESC-856). Every request of `/v1` says, in
//! `Escouade-Protocol`, the protocol it is spoken in, and in `Escouade-Protocol-Min` the oldest protocol of a server its
//! client still speaks (none: that one alone, as the clients of before ESC-856 say). A client and a server go together
//! as soon as their ranges meet, whatever their versions of Escouade:
//!
//! - its protocol older than the oldest this server serves ([`MIN_CLIENT_PROTOCOL`](crate::MIN_CLIENT_PROTOCOL)): 426
//!   `client_too_old`, « Mets Escouade à jour » (and `client.too_old` in the audit);
//! - the oldest server it speaks newer than this one: 400 `server_too_old`, its administrator updates it (and
//!   `server.too_old` in the audit);
//! - a request in a protocol newer than this server's, from a client that still speaks this one: 400
//!   `protocol_too_new`, before any route; the client sends it again in the protocol of the answer's header. The
//!   servers of before ESC-856 refuse it as `server_too_old`, with their protocol in the same header: the client does
//!   the same.
//!
//! Every answer says the server's protocol in `Escouade-Protocol` and the oldest of a client it serves in
//! `Escouade-Protocol-Min`, a refusal too.

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use super::Problem;

/// The protocol of a request, and of every answer the server's.
pub const HEADER: &str = "escouade-protocol";
/// The oldest protocol of a server the client speaks; of every answer, the oldest of a client the server serves.
pub const MIN_HEADER: &str = "escouade-protocol-min";

/// The protocols a server speaks: its own, and the oldest of a client it serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocols {
    pub protocol: u32,
    pub min_client: u32,
}

impl Protocols {
    pub const OURS: Protocols = Protocols {
        protocol: crate::PROTOCOL,
        min_client: crate::MIN_CLIENT_PROTOCOL,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Served, in this protocol (the client's, never newer than the server's).
    Accepted(u32),
    /// Its protocol older than the oldest the server serves.
    ClientTooOld,
    /// The oldest server it speaks newer than this one.
    ServerTooOld,
    /// Spoken in a newer protocol than the server's, by a client that also speaks the server's: to send again in it.
    SpeakOlder,
}

/// The server's protocols, and what the client says: the protocol of its request and the oldest of a server it speaks
/// (none: its own alone).
pub fn check(server: Protocols, client: u32, client_min: Option<u32>) -> Verdict {
    // A minimum past its own protocol is none a client can keep: its own is the most it may ask.
    let min = client_min.unwrap_or(client).min(client);
    if client < server.min_client {
        Verdict::ClientTooOld
    } else if min > server.protocol {
        Verdict::ServerTooOld
    } else if client > server.protocol {
        Verdict::SpeakOlder
    } else {
        Verdict::Accepted(client)
    }
}

/// What a refusal says beside its message: the server's protocol and the oldest of a client it serves (`oldest`, its
/// name since protocol 1).
#[derive(Serialize)]
struct Versions {
    server: u32,
    oldest: u32,
}

/// A refusal of the handshake, kept in its answer for the audit (`observe`): the client too old, its protocol; the
/// server too old, the oldest the client speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    ClientTooOld(u32),
    ServerTooOld(u32),
}

/// The protocol a request is served in (`Accepted`), for a route that answers each protocol it serves its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spoken(pub u32);

fn number(header: Option<&HeaderValue>) -> Option<u32> {
    header
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u32>().ok())
}

/// The verdict on a request's headers; a request without its protocol predates the protocol, too old.
pub fn verdict(server: Protocols, headers: &HeaderMap) -> Verdict {
    match number(headers.get(HEADER)) {
        Some(client) => check(server, client, number(headers.get(MIN_HEADER))),
        None => Verdict::ClientTooOld,
    }
}

/// The refusal of a client, or `None`.
pub fn refusal(server: Protocols, headers: &HeaderMap) -> Option<(Problem, Option<Refused>)> {
    let versions = Versions {
        server: server.protocol,
        oldest: server.min_client,
    };
    let client = number(headers.get(HEADER)).unwrap_or(0);
    match verdict(server, headers) {
        Verdict::Accepted(_) => None,
        Verdict::ClientTooOld => Some((
            Problem::new(StatusCode::UPGRADE_REQUIRED, "client_too_old", "Mets Escouade à jour")
                .with_detail(&versions),
            Some(Refused::ClientTooOld(client)),
        )),
        Verdict::ServerTooOld => Some((
            Problem::new(
                StatusCode::BAD_REQUEST,
                "server_too_old",
                "Le serveur d'équipe est plus ancien que cet Escouade : son administrateur doit le mettre à jour",
            )
            .with_detail(&versions),
            Some(Refused::ServerTooOld(
                number(headers.get(MIN_HEADER)).unwrap_or(client).min(client),
            )),
        )),
        Verdict::SpeakOlder => Some((
            Problem::new(
                StatusCode::BAD_REQUEST,
                "protocol_too_new",
                format!(
                    "this server speaks protocol {}: send the request again in it",
                    server.protocol
                ),
            )
            .with_detail(&versions),
            None,
        )),
    }
}

/// Says the server's protocols in an answer's headers.
pub fn say(server: Protocols, response: &mut Response) {
    let headers = response.headers_mut();
    headers.insert(HEADER, HeaderValue::from(server.protocol));
    headers.insert(MIN_HEADER, HeaderValue::from(server.min_client));
}

/// The middleware: `axum::middleware::from_fn_with_state(protocols, handshake::layer)`.
pub async fn layer(State(server): State<Protocols>, mut req: Request, next: Next) -> Response {
    let mut response = match refusal(server, req.headers()) {
        Some((problem, refused)) => {
            let mut response = problem.into_response();
            if let Some(r) = refused {
                response.extensions_mut().insert(r);
            }
            response
        }
        None => {
            if let Verdict::Accepted(p) = verdict(server, req.headers()) {
                req.extensions_mut().insert(Spoken(p));
            }
            next.run(req).await
        }
    };
    say(server, &mut response);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Protocols = Protocols {
        protocol: 1,
        min_client: 1,
    };

    fn at(protocol: u32, min_client: u32) -> Protocols {
        Protocols {
            protocol,
            min_client,
        }
    }

    #[test]
    fn a_client_and_a_server_go_together_as_soon_as_their_ranges_meet() {
        let server = at(5, 3);
        // Its own protocol, and every older one it still serves.
        assert_eq!(check(server, 5, Some(1)), Verdict::Accepted(5));
        assert_eq!(check(server, 3, Some(3)), Verdict::Accepted(3));
        assert_eq!(check(server, 4, None), Verdict::Accepted(4));
        // Older than it serves: the client to update.
        assert_eq!(check(server, 2, Some(1)), Verdict::ClientTooOld);
        assert_eq!(check(server, 0, None), Verdict::ClientTooOld);
        // A newer client that still speaks down to it: to send again in its protocol, never refused for good.
        assert_eq!(check(server, 7, Some(5)), Verdict::SpeakOlder);
        assert_eq!(check(server, 7, Some(2)), Verdict::SpeakOlder);
        // A newer client that no longer speaks it: the server to update.
        assert_eq!(check(server, 7, Some(6)), Verdict::ServerTooOld);
        // A client that says its protocol alone (before ESC-856) speaks that one alone.
        assert_eq!(check(server, 6, None), Verdict::ServerTooOld);
        // A minimum past its own protocol is its own.
        assert_eq!(check(server, 5, Some(9)), Verdict::Accepted(5));
    }

    #[test]
    fn the_first_protocol_keeps_the_answers_of_before() {
        // The rule of the servers of protocol 1 before ESC-856, for the clients they knew (one number, no minimum).
        assert_eq!(check(ONE, 1, None), Verdict::Accepted(1));
        assert_eq!(check(ONE, 0, None), Verdict::ClientTooOld);
        assert_eq!(check(ONE, 2, None), Verdict::ServerTooOld);
    }

    #[test]
    fn no_header_is_too_old_and_each_answer_says_the_server_s_protocols() {
        let headers = |pairs: &[(&'static str, &'static str)]| {
            let mut h = HeaderMap::new();
            for (k, v) in pairs {
                h.insert(*k, HeaderValue::from_static(v));
            }
            h
        };
        let (p, refused) = refusal(ONE, &headers(&[])).unwrap();
        assert_eq!(p.status, StatusCode::UPGRADE_REQUIRED);
        assert_eq!(p.message, "Mets Escouade à jour");
        assert_eq!(refused, Some(Refused::ClientTooOld(0)));
        assert!(refusal(ONE, &headers(&[(HEADER, "1")])).is_none());
        assert_eq!(
            refusal(ONE, &headers(&[(HEADER, "x")])).unwrap().0.error,
            "client_too_old"
        );
        let (p, refused) = refusal(ONE, &headers(&[(HEADER, "3"), (MIN_HEADER, "2")])).unwrap();
        assert_eq!(
            (p.status, p.error),
            (StatusCode::BAD_REQUEST, "server_too_old")
        );
        assert_eq!(refused, Some(Refused::ServerTooOld(2)));
        let (p, refused) = refusal(ONE, &headers(&[(HEADER, "3"), (MIN_HEADER, "1")])).unwrap();
        assert_eq!(
            (p.status, p.error),
            (StatusCode::BAD_REQUEST, "protocol_too_new")
        );
        // Not a refusal for the audit: the client sends it again.
        assert_eq!(refused, None);

        let mut response = StatusCode::OK.into_response();
        say(at(4, 2), &mut response);
        assert_eq!(response.headers()[HEADER], "4");
        assert_eq!(response.headers()[MIN_HEADER], "2");
    }
}

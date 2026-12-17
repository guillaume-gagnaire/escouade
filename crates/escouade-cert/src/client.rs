//! The client's way to a server (§4.3, §4.5), for both kinds: the rule of the addresses, the probe that carries nothing
//! secret, the decision on what was validated, the rotation followed without asking, and the client that alone
//! carries secrets: pinned, or public. The tickets that claim a server, join a team or pair a device (MT-2, MT-5,
//! MT-8, EX-2) go through [`reach`] and [`prove`]; a connection to a server already known through [`secure`].

use std::sync::{Arc, Mutex};

use rustls::client::danger::ServerCertVerifier;

use crate::verify::{client_config, origin_of};
use crate::{
    check_url, decide, refusal, Accept, Decision, Own, PinStore, Proof, ProofError, Proved,
    Refusal, Seen, WellKnown,
};

/// What the client brings: its pins, its public verifier (the authorities of the system and of the settings, the
/// proxy's inspection: the core's), and the builder of its HTTP clients (its proxy, its timeouts).
pub struct Way<'a> {
    pub pins: &'a PinStore,
    pub public: Arc<dyn ServerCertVerifier>,
    pub builder: &'a (dyn Fn() -> reqwest::ClientBuilder + Send + Sync),
}

/// A server the client may send secrets to: by this client alone (and this TLS configuration, for a WebSocket).
pub struct Ready {
    pub client: reqwest::Client,
    /// None on `http://localhost`.
    pub tls: Option<Arc<rustls::ClientConfig>>,
    pub well_known: Option<WellKnown>,
    /// What the probe saw (None without one).
    pub seen: Option<Seen>,
}

/// Where the probe leads.
pub enum Reached {
    Ready(Ready),
    /// A server's own certificate, no proof yet: nothing secret was sent, and nothing may be ([`prove`]).
    NeedsProof {
        own: Own,
        well_known: Option<WellKnown>,
        refusal: Refusal,
    },
}

#[derive(Debug)]
pub enum ReachError {
    Refused(Refusal),
    /// The network, the proxy, a name that does not resolve: its text.
    Net(String),
}

impl std::fmt::Display for ReachError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReachError::Refused(r) => write!(f, "{r}"),
            ReachError::Net(e) => f.write_str(e),
        }
    }
}

#[derive(Debug)]
pub enum ProveError {
    Reach(ReachError),
    Proof(ProofError),
    /// The certificate presented is not a server's own (public, or pinned already): there is nothing to prove.
    NotOwn,
}

/// `scheme://authority` of `url`, in http(s): the probe's origin.
fn http_origin(url: &str) -> Option<(bool, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let tls = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return None,
    };
    Some((
        tls,
        format!("{}://{authority}", if tls { "https" } else { "http" }),
    ))
}

/// The error with its causes (a name that does not resolve, a connection refused, the proxy's refusal are in them):
/// what the client tells the user from.
fn net(e: reqwest::Error) -> ReachError {
    let mut text = e.to_string();
    let mut cause = std::error::Error::source(&e);
    while let Some(c) = cause {
        let said = c.to_string();
        if !text.contains(&said) {
            text.push_str(": ");
            text.push_str(&said);
        }
        cause = c.source();
    }
    ReachError::Net(text)
}

impl Way<'_> {
    /// The builder of a client to a server of Escouade: **it follows no redirect** (ESC-909). A server never sends
    /// elsewhere; an address that does is said to the person ([`redirected`]), and nothing goes where it points.
    pub fn client_builder(&self) -> reqwest::ClientBuilder {
        (self.builder)().redirect(reqwest::redirect::Policy::none())
    }
}

/// The longest address shown from a redirect.
const SHOWN: usize = 120;

/// Where an answer that redirects points, as the person is shown it: its origin and its path, never its query; empty
/// when it names none. None for an answer that does not redirect.
pub fn redirected(reply: &reqwest::Response) -> Option<String> {
    if !matches!(reply.status().as_u16(), 300..=303 | 305..=308) {
        return None;
    }
    let to = reply
        .headers()
        .get("location")
        .and_then(|l| l.to_str().ok())
        .and_then(|l| reply.url().join(l).ok());
    let Some(to) = to else {
        return Some(String::new());
    };
    let Some(host) = to.host_str() else {
        return Some(format!("{}:", to.scheme()).chars().take(SHOWN).collect());
    };
    let port = to.port().map(|p| format!(":{p}")).unwrap_or_default();
    let shown = format!("{}://{host}{port}{}", to.scheme(), to.path());
    Some(shown.chars().take(SHOWN).collect())
}

/// The body of an answer, `max` bytes at most, and whether there was more: what is past is never read (ESC-909), so a
/// server never makes the app take more than it asked.
pub async fn read_at_most(
    mut reply: reqwest::Response,
    max: usize,
) -> Result<(Vec<u8>, bool), reqwest::Error> {
    let mut body = Vec::new();
    while let Some(piece) = reply.chunk().await? {
        let room = max - body.len();
        if piece.len() > room {
            body.extend_from_slice(&piece[..room]);
            return Ok((body, true));
        }
        body.extend_from_slice(&piece);
    }
    Ok((body, false))
}

/// The largest answer of a server before it is known: `/.well-known/escouade`, with its chain of rotations.
pub const MAX_ANSWER: usize = 64 << 10;

/// The probe: `GET /.well-known/escouade`, with a client that accepts a server's own certificate to see it, and sends
/// nothing but this request (no token, no code, no cookie). What it saw, and the answer when there is one.
async fn probe(way: &Way<'_>, origin: &str) -> Result<(Seen, Option<WellKnown>), ReachError> {
    let seen = Arc::new(Mutex::new(None));
    let config = client_config(way.public.clone(), Accept::Probe, seen.clone());
    let client = way
        .client_builder()
        .use_preconfigured_tls(config)
        .build()
        .map_err(net)?;
    let answer = client
        .get(format!("{origin}{}", crate::wellknown::PATH))
        .send()
        .await;
    let seen_now = seen.lock().unwrap_or_else(|e| e.into_inner()).take();
    let host = refusal::host_of(origin).unwrap_or_default();
    match (answer, seen_now) {
        (_, Some(Seen::Refused)) => Err(ReachError::Refused(Refusal::BadCertificate { host })),
        (Ok(reply), Some(seen)) => {
            if let Some(to) = redirected(&reply) {
                return Err(ReachError::Refused(Refusal::Redirects { host, to }));
            }
            let ok = reply.status().is_success();
            let (bytes, more) = read_at_most(reply, MAX_ANSWER).await.map_err(net)?;
            if more {
                return Err(ReachError::Net(format!(
                    "the server's answer is larger than {MAX_ANSWER} bytes"
                )));
            }
            Ok((seen, ok.then(|| WellKnown::read(&bytes)).flatten()))
        }
        (Err(e), _) => Err(net(e)),
        (Ok(_), None) => Err(ReachError::Net("no certificate seen".into())),
    }
}

/// The client that carries secrets to `url`: pinned when the server is, public validation alone else (refused while the
/// pins are lost, [`PinStore::doubts`]). No probe.
pub fn secure(way: &Way<'_>, url: &str) -> Result<Ready, ReachError> {
    check_url(url).map_err(ReachError::Refused)?;
    let (tls, _) = http_origin(url).ok_or(ReachError::Refused(Refusal::Http))?;
    if !tls {
        let client = way.client_builder().build().map_err(net)?;
        return Ok(Ready {
            client,
            tls: None,
            well_known: None,
            seen: None,
        });
    }
    let origin = origin_of(url).ok_or(ReachError::Refused(Refusal::Http))?;
    if way.pins.doubts(&origin) {
        return Err(ReachError::Refused(Refusal::PinsUnreadable {
            host: refusal::host_of(url).unwrap_or_default(),
        }));
    }
    let config = Arc::new(client_config(
        way.public.clone(),
        way.pins.accept_for(&origin),
        Arc::new(Mutex::new(None)),
    ));
    let client = way
        .client_builder()
        .use_preconfigured_tls((*config).clone())
        .build()
        .map_err(net)?;
    Ok(Ready {
        client,
        tls: Some(config),
        well_known: None,
        seen: None,
    })
}

/// The way to `url` (§4.5): refused in http elsewhere than the loopback; then the probe, and the decision on what it
/// validated: a public certificate, the pinned one, a rotation followed without asking (the pins written), or a
/// server's own certificate that needs a proof (nothing secret sent), or refused.
pub async fn reach(way: &Way<'_>, url: &str) -> Result<Reached, ReachError> {
    check_url(url).map_err(ReachError::Refused)?;
    let (tls, http) = http_origin(url).ok_or(ReachError::Refused(Refusal::Http))?;
    if !tls {
        return secure(way, url).map(Reached::Ready);
    }
    let origin = origin_of(url).ok_or(ReachError::Refused(Refusal::Http))?;
    let host = refusal::host_of(url).unwrap_or_default();
    let (seen, well_known) = probe(way, &http).await?;
    let chain = well_known
        .as_ref()
        .map(|w| w.rotations.clone())
        .unwrap_or_default();
    let pin = way.pins.get(&origin);
    match decide(&host, pin.as_ref(), &seen, &chain, crate::now_secs()) {
        Decision::Refused(r) => Err(ReachError::Refused(r)),
        Decision::NeedsProof(own) => Ok(Reached::NeedsProof {
            own,
            well_known,
            refusal: Refusal::NeedsProof { host },
        }),
        d @ Decision::Followed { .. } => {
            way.pins
                .apply(&origin, &d)
                .map_err(|e| ReachError::Net(e.to_string()))?;
            let mut ready = secure(way, url)?;
            ready.well_known = well_known;
            ready.seen = Some(seen);
            Ok(Reached::Ready(ready))
        }
        Decision::Public | Decision::Pinned(_) => {
            let mut ready = secure(way, url)?;
            ready.well_known = well_known;
            ready.seen = Some(seen);
            Ok(Reached::Ready(ready))
        }
    }
}

/// A proof of the fingerprint of the certificate `url` presents **now** (probed again): checked, then the server
/// pinned, then the client that carries secrets, pinned to it. With a log line, its claim code, to send by this client
/// alone. Nothing is pinned, nothing sent, when the proof does not hold.
pub async fn prove(
    way: &Way<'_>,
    url: &str,
    proof: &Proof<'_>,
) -> Result<(Ready, Proved), ProveError> {
    let own = match reach(way, url).await.map_err(ProveError::Reach)? {
        Reached::NeedsProof { own, .. } => own,
        Reached::Ready(_) => return Err(ProveError::NotOwn),
    };
    let origin = origin_of(url).ok_or(ProveError::Reach(ReachError::Refused(Refusal::Http)))?;
    let proved = way
        .pins
        .prove(&origin, &own, proof, crate::now_secs())
        .map_err(ProveError::Proof)?;
    let ready = secure(way, url).map_err(ProveError::Reach)?;
    Ok((ready, proved))
}

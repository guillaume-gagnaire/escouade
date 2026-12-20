//! « Ajouter un serveur » (EX-1, ESC-873, `docs/TEAM-MULTI.md` § 4): one field, the address; the kind recognized by
//! Escouade alone, in the order of § 4.2, never asked of the user.
//!
//! 1. **A link `escouade://team/…`**: a team server, « Rejoindre » opens on it. Nothing leaves before the user's gesture.
//! 2. **A web address**: `GET https://<host>/.well-known/escouade` (`servertrust::reach`: the app's proxy, the
//!    validation of § 4.5), http to the loopback alone. Its `escouade` says the kind.
//! 3. **The servers published before it**, that have no such answer: a team server of protocol 1 (`/healthz`, then a
//!    `/v1/…` route that answers a CBOR refusal, with `escouade-protocol` since ESC-856), an escouade-server served
//!    with `--browser` (`<meta name="escouade-served">` on `/`), the remote API's handshake without a token (`hello`).
//! 4. **None of these**: not a server of Escouade.
//!
//! **The probe carries nothing** (§ 4.3): no token, no code, no cookie, no name (the handshake's token is empty, its
//! version the app's). A form of SSH or an address in http elsewhere than the loopback is refused before any request.
//! **The kind is retained** (`servertrust::retain_kind`): a server that answers another kind than the one this computer
//! added it as is refused, never switched in silence. Each failure says what happened and the gesture after (§ 4.4);
//! the window shows « Ce qu'Escouade a essayé » from [`Tried`].

use std::path::Path;
use std::time::{Duration, Instant};

use escouade_cert::client::{Reached, Ready};
use escouade_cert::{Refusal, Seen};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::model::Settings;
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::servertrust::{self, ServerKind};

/// How long each request of the recognition may take.
const WAIT: Duration = Duration::from_secs(10);

/// What a step of the recognition found: shown under « Ce qu'Escouade a essayé ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tried {
    pub step: Step,
    pub ok: bool,
    /// What it measured or got: « 41 ms », « 404 », the kind of certificate (`public`, `own`, `pinned`, `local`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// The name resolves, the machine answers.
    Reach,
    /// The certificate: public, the server's own, pinned (or none, on the loopback in http).
    Certificate,
    /// `/.well-known/escouade`.
    WellKnown,
    /// A team server of before `/.well-known/escouade` (`/healthz`, `/v1`).
    TeamBefore,
    /// The page of `escouade-server --browser`.
    Page,
    /// The remote API's handshake without a token.
    Hello,
}

fn tried(step: Step, ok: bool, detail: Option<String>) -> Tried {
    Tried { step, ok, detail }
}

/// By what the kind was told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    WellKnown,
    TeamBefore,
    Page,
    Hello,
}

/// A server recognized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recognized {
    pub kind: ServerKind,
    /// The address the recognition reached: `https://team.acme.fr`, `http://127.0.0.1:4120`.
    pub url: String,
    /// The host as the screens say it: `team.acme.fr`, `127.0.0.1:4120`.
    pub host: String,
    pub by: By,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_protocol: Option<u32>,
    /// Not taken yet by an owner (§ 5): what the next step (EX-2, MT-2) does with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claimable: Option<bool>,
    /// The owner's key a new server waits for (EX-2, `ESCOUADE_OWNER`): no secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// That key is this computer's: « Ce serveur t'attend » (set by the command, which holds the keychain).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_mine: Option<bool>,
    /// It waits for its setup key (ESC-977, `setup` in `/.well-known/escouade`'s `features`): « en attente
    /// d'installation », the screen asks the key. Never the key.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub setup: bool,
    /// `public`, `own` (its own certificate, not proved yet), `pinned`, `local` (http on the loopback).
    pub certificate: String,
    /// Its own certificate, no proof of it yet: nothing secret may leave before (§ 4.5). The words of § 4.4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_proof: Option<String>,
    pub tried: Vec<Tried>,
}

/// `/.well-known/escouade` says a new server waits for its setup key (ESC-977): while it may be taken alone.
fn waits_for_setup(w: &escouade_cert::WellKnown) -> bool {
    w.claimable == Some(true)
        && w.features
            .iter()
            .any(|f| f == escouade_cert::setup::FEATURE)
}

/// Why the address is not added (§ 4.4): each says what happened, the window the gesture after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AddProblem {
    /// Nothing typed, or no address in it.
    Empty,
    /// A form of SSH (`moi@machine`, `ssh://…`).
    Ssh,
    /// `http://` elsewhere than the loopback, or another scheme.
    Http,
    /// A link `escouade://` that is not a team's.
    Link,
    /// This computer's policy (`servers.allowed`), before any request.
    Policy { message: String },
    /// The name does not resolve.
    NoName { host: String },
    /// The connection refused, or no answer in time.
    Unreachable { host: String, detail: String },
    /// The proxy of the settings refused: its reason.
    Proxy { host: String, reason: String },
    /// Neither a valid public certificate, nor a server's own.
    Certificate { host: String },
    /// A pinned certificate changed without being signed by the old one.
    CertificateChanged { host: String },
    /// The address sends elsewhere, which is not followed (ESC-909): `to`, its origin and path, empty when it names none.
    Redirect { host: String, to: String },
    /// The file of the fingerprints was lost (ESC-909): this server is proved again first, by the fingerprint of its own
    /// certificate (`own`), or by the person's word that it has a public one.
    PinsLost { host: String, own: bool },
    /// It answers, but it is not Escouade.
    NotEscouade { host: String },
    /// A team server of a protocol this Escouade no longer speaks (protocol 1 once MT is there): to install again.
    TeamBefore { host: String, protocol: u32 },
    /// A protocol out of this computer's range: `update` is `client` (« Mets Escouade à jour ») or `server`.
    Version {
        host: String,
        server_kind: ServerKind,
        update: String,
    },
    /// The server answers as another kind than the one it was added as: refused, never switched in silence.
    KindChanged {
        host: String,
        was: ServerKind,
        now: ServerKind,
        message: String,
    },
}

/// The outcome of « Ajouter un serveur ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum Recognition {
    /// A team link: « Rejoindre » opens on it, prefilled. Nothing was sent.
    Link {
        link: String,
    },
    Recognized(Recognized),
    Problem {
        problem: AddProblem,
        tried: Vec<Tried>,
    },
}

fn problem(problem: AddProblem, tried: Vec<Tried>) -> Recognition {
    Recognition::Problem { problem, tried }
}

/// What the field holds, read before any request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Link(String),
    /// The origin to reach (`https://host[:port]`, or `http://` on the loopback) and its host as said.
    Address {
        url: String,
        host: String,
    },
    Refused(AddProblem),
}

/// The field read (§ 4.1): `team.acme.fr`, `https://…`, a link `escouade://team/…`; a form of SSH and http elsewhere
/// than the loopback refused, with the words of § 4.4. A path, a query or a fragment typed after the host is dropped:
/// the probe asks the server's origin alone.
pub fn read_input(typed: &str) -> Input {
    let text = typed.trim();
    if text.is_empty() {
        return Input::Refused(AddProblem::Empty);
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("escouade://") {
        return if lower.starts_with("escouade://team/") {
            Input::Link(text.to_string())
        } else {
            Input::Refused(AddProblem::Link)
        };
    }
    if lower.starts_with("ssh ") || lower.starts_with("ssh://") || lower.starts_with("sftp://") {
        return Input::Refused(AddProblem::Ssh);
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => (String::new(), text),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // `moi@machine`, `https://moi@machine`: a name before the host is SSH's, and the probe carries no name.
    if authority.contains('@') {
        return Input::Refused(AddProblem::Ssh);
    }
    if authority.is_empty()
        || authority
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Input::Refused(AddProblem::Empty);
    }
    let scheme = match scheme.as_str() {
        "" | "https" | "wss" => "https",
        "http" | "ws" => "http",
        _ => return Input::Refused(AddProblem::Http),
    };
    let url = format!("{scheme}://{authority}");
    let Ok(parsed) = reqwest::Url::parse(&url) else {
        return Input::Refused(AddProblem::Empty);
    };
    let Some(host) = parsed.host_str().map(str::to_string) else {
        return Input::Refused(AddProblem::Empty);
    };
    if escouade_cert::check_url(&url).is_err() {
        return Input::Refused(AddProblem::Http);
    }
    let said = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host,
    };
    Input::Address {
        url: parsed.origin().ascii_serialization(),
        host: said,
    }
}

/// What a failure of the network says: a name that does not resolve, the proxy's refusal, or no answer.
fn net_problem(host: &str, text: &str) -> AddProblem {
    let lower = text.to_ascii_lowercase();
    let no_name = [
        "dns error",
        "failed to lookup address",
        "no such host",
        "name or service not known",
        "nodename nor servname",
        "name does not resolve",
        "no address associated",
        "temporary failure in name resolution",
    ];
    if no_name.iter().any(|m| lower.contains(m)) {
        return AddProblem::NoName {
            host: host.to_string(),
        };
    }
    if lower.contains("tunnel") || lower.contains("proxy") {
        return AddProblem::Proxy {
            host: host.to_string(),
            reason: text.to_string(),
        };
    }
    AddProblem::Unreachable {
        host: host.to_string(),
        detail: text.to_string(),
    }
}

fn ms(since: Instant) -> Option<String> {
    Some(format!("{} ms", since.elapsed().as_millis()))
}

/// Whether this build goes with a server of `kind` saying `protocol` and `min_client`: None, or which side to update.
fn verdict(
    kind: ServerKind,
    protocol: Option<u32>,
    min_client: Option<u32>,
) -> Option<&'static str> {
    let protocol = protocol?;
    let (ours, oldest) = match kind {
        ServerKind::Run => (proto::PROTOCOL, proto::MIN_SERVER_PROTOCOL),
        ServerKind::Team => (
            escouade_team::wire::PROTOCOL,
            escouade_team::wire::MIN_SERVER_PROTOCOL,
        ),
    };
    if protocol < oldest {
        return Some("server");
    }
    if ours < min_client.unwrap_or(protocol) {
        return Some("client");
    }
    None
}

/// The kind of a server `found` refused when this computer added it as another, else the protocols' verdict.
fn checked(data: &Path, found: Recognized) -> Recognition {
    let mut found = found;
    if let Some(was) = servertrust::kind_retained(data, &found.url) {
        if was != found.kind {
            return problem(
                AddProblem::KindChanged {
                    host: found.host.clone(),
                    was,
                    now: found.kind,
                    message: servertrust::kind_changed(found.kind),
                },
                found.tried,
            );
        }
    }
    match verdict(found.kind, found.protocol, found.min_protocol) {
        Some("server") if found.kind == ServerKind::Team => problem(
            AddProblem::TeamBefore {
                host: found.host.clone(),
                protocol: found.protocol.unwrap_or(1),
            },
            std::mem::take(&mut found.tried),
        ),
        Some(update) => problem(
            AddProblem::Version {
                host: found.host.clone(),
                server_kind: found.kind,
                update: update.to_string(),
            },
            std::mem::take(&mut found.tried),
        ),
        None => Recognition::Recognized(found),
    }
}

/// « Ajouter un serveur »: `typed` read, this computer's `policy` asked, then the kind recognized in the order of
/// § 4.2. `data` is the app's data folder (the pins, the kinds retained).
pub async fn recognize(
    settings: &Settings,
    data: &Path,
    policy: &(dyn Fn(&str) -> anyhow::Result<()> + Send + Sync),
    typed: &str,
) -> Recognition {
    let (url, host) = match read_input(typed) {
        Input::Link(link) => return Recognition::Link { link },
        Input::Refused(p) => return problem(p, vec![]),
        Input::Address { url, host } => (url, host),
    };
    let name = escouade_cert::refusal::host_of(&url).unwrap_or_default();
    if let Err(e) = policy(&name) {
        return problem(
            AddProblem::Policy {
                message: e.to_string(),
            },
            vec![],
        );
    }
    let mut steps = Vec::new();
    let started = Instant::now();
    let reached =
        tokio::time::timeout(WAIT * 2, servertrust::reach_why(settings, data, &url)).await;
    let reached = match reached {
        Err(_) => {
            steps.push(tried(Step::Reach, false, None));
            return problem(
                AddProblem::Unreachable {
                    host: host.clone(),
                    detail: tr!("pas de réponse à temps", "no answer in time"),
                },
                steps,
            );
        }
        Ok(Err(escouade_cert::client::ReachError::Refused(r))) => {
            // A team server installed again that waits for its owner (MT-10): taken as a new one, its proof asked.
            if matches!(r, Refusal::ChangedUnsigned { .. }) {
                if let Some(again) = servertrust::installed_again(settings, data, &url).await {
                    steps.push(tried(Step::Reach, true, ms(started)));
                    return recognized(settings, data, url, host, again, steps).await;
                }
            }
            steps.push(tried(Step::Reach, true, ms(started)));
            steps.push(tried(Step::Certificate, false, None));
            let p = match r {
                Refusal::Http => AddProblem::Http,
                Refusal::ChangedUnsigned { .. } => {
                    AddProblem::CertificateChanged { host: host.clone() }
                }
                Refusal::Redirects { to, .. } => AddProblem::Redirect {
                    host: host.clone(),
                    to,
                },
                Refusal::PinsUnreadable { .. } => AddProblem::PinsLost {
                    host: host.clone(),
                    own: false,
                },
                Refusal::BadCertificate { .. } | Refusal::NeedsProof { .. } => {
                    AddProblem::Certificate { host: host.clone() }
                }
            };
            return problem(p, steps);
        }
        Ok(Err(escouade_cert::client::ReachError::Net(text))) => {
            let p = net_problem(&host, &text);
            steps.push(tried(Step::Reach, false, None));
            return problem(p, steps);
        }
        Ok(Ok(r)) => r,
    };
    steps.push(tried(Step::Reach, true, ms(started)));
    recognized(settings, data, url, host, reached, steps).await
}

/// The server reached: what it says of itself, by the certificate it presents.
async fn recognized(
    settings: &Settings,
    data: &Path,
    url: String,
    host: String,
    reached: Reached,
    mut steps: Vec<Tried>,
) -> Recognition {
    match reached {
        Reached::NeedsProof {
            well_known,
            refusal,
            ..
        } => {
            steps.push(tried(Step::Certificate, true, Some("own".into())));
            // One this computer knew, whose pin was lost: proved again, not taken as a new one.
            if servertrust::doubts(data, &url) && servertrust::kind_retained(data, &url).is_some() {
                return problem(AddProblem::PinsLost { host, own: true }, steps);
            }
            // Its own certificate is Escouade's mark, which proves nothing: its kind is read from its answer, and
            // nothing more is asked of it before a proof (§ 4.5).
            let Some((kind, w)) =
                well_known.and_then(|w| ServerKind::of(&w.escouade).map(|k| (k, w)))
            else {
                steps.push(tried(Step::WellKnown, false, None));
                return problem(AddProblem::NotEscouade { host }, steps);
            };
            steps.push(tried(Step::WellKnown, true, Some(w.escouade.clone())));
            checked(
                data,
                Recognized {
                    kind,
                    url,
                    host,
                    by: By::WellKnown,
                    protocol: w.protocol,
                    min_protocol: w.min_protocol,
                    claimable: w.claimable,
                    owner: w.owner.clone(),
                    owner_mine: None,
                    setup: waits_for_setup(&w),
                    certificate: "own".into(),
                    needs_proof: Some(servertrust::said(&refusal)),
                    tried: steps,
                },
            )
        }
        Reached::Ready(ready) => {
            let certificate = match &ready.seen {
                None => "local",
                Some(Seen::Own(_)) => "pinned",
                Some(_) => "public",
            };
            if certificate != "local" {
                steps.push(tried(Step::Certificate, true, Some(certificate.into())));
            }
            recognize_ready(settings, data, url, host, certificate, ready, steps).await
        }
    }
}

async fn recognize_ready(
    settings: &Settings,
    data: &Path,
    url: String,
    host: String,
    certificate: &str,
    ready: Ready,
    mut steps: Vec<Tried>,
) -> Recognition {
    let found = |kind, by, protocol, min_protocol, claimable, steps| Recognized {
        kind,
        url: url.clone(),
        host: host.clone(),
        by,
        protocol,
        min_protocol,
        claimable,
        owner: None,
        owner_mine: None,
        setup: false,
        certificate: certificate.to_string(),
        needs_proof: None,
        tried: steps,
    };
    // The probe's answer; in http on the loopback there was no probe (nothing to validate): read it now, the same
    // request without anything secret.
    let mut status = None;
    let well_known = match ready.well_known.clone() {
        Some(w) => Some(w),
        None => match fetch(
            &ready.client,
            &format!("{url}{}", escouade_cert::wellknown::PATH),
        )
        .await
        {
            Ok(Reply {
                redirect: Some(to), ..
            }) => {
                steps.push(tried(Step::WellKnown, false, None));
                return problem(AddProblem::Redirect { host, to }, steps);
            }
            Ok(reply) => {
                status = Some(reply.status.to_string());
                (reply.status == 200)
                    .then(|| escouade_cert::WellKnown::read(reply.body.as_bytes()))
                    .flatten()
            }
            // Nothing answered this first request (in http on the loopback, reaching sent nothing): the address
            // is not reached.
            Err(text) => {
                if let Some(last) = steps.last_mut() {
                    if matches!(last.step, Step::Reach) {
                        last.ok = false;
                        last.detail = None;
                    }
                }
                return problem(net_problem(&host, &text), steps);
            }
        },
    };
    if let Some(w) = &well_known {
        if let Some(kind) = ServerKind::of(&w.escouade) {
            steps.push(tried(Step::WellKnown, true, Some(w.escouade.clone())));
            let mut recognized = found(
                kind,
                By::WellKnown,
                w.protocol,
                w.min_protocol,
                w.claimable,
                steps,
            );
            recognized.owner = w.owner.clone();
            recognized.setup = waits_for_setup(w);
            return checked(data, recognized);
        }
    }
    // No answer of Escouade there: the status it gave, for the screen (« 404 »).
    if status.is_none() {
        status = get(
            &ready.client,
            &format!("{url}{}", escouade_cert::wellknown::PATH),
        )
        .await
        .map(|r| r.status.to_string());
    }
    steps.push(tried(Step::WellKnown, false, status));

    // A team server of before: /healthz says ok, and a route of /v1 answers a CBOR refusal (with its protocol, since
    // ESC-856; protocol 1 before).
    if let Some(protocol) = team_before(&ready.client, &url).await {
        steps.push(tried(Step::TeamBefore, true, Some(protocol.to_string())));
        return checked(
            data,
            found(
                ServerKind::Team,
                By::TeamBefore,
                Some(protocol),
                Some(protocol),
                None,
                steps,
            ),
        );
    }
    // escouade-server served with --browser: its page's mark.
    if let Some(page) = get(&ready.client, &format!("{url}/")).await {
        if page.status == 200 && page.body.contains("name=\"escouade-served\"") {
            steps.push(tried(Step::Page, true, None));
            return checked(
                data,
                found(ServerKind::Run, By::Page, None, None, None, steps),
            );
        }
    }
    // The remote API's handshake, without a token.
    if let Some((protocol, min)) = hello(settings, &ready, &url).await {
        steps.push(tried(Step::Hello, true, None));
        let some = |p: u32| (p > 0).then_some(p);
        return checked(
            data,
            found(
                ServerKind::Run,
                By::Hello,
                protocol.and_then(some),
                min.and_then(some),
                None,
                steps,
            ),
        );
    }
    steps.push(tried(Step::Hello, false, None));
    problem(AddProblem::NotEscouade { host }, steps)
}

/// What a `GET` of the recognition got.
struct Reply {
    status: u16,
    /// Where it sends, when it does (ESC-909).
    redirect: Option<String>,
    content_type: String,
    /// `escouade-protocol`, a team server's (since ESC-856).
    protocol: Option<String>,
    body: String,
}

/// The most the recognition reads of an answer: the rest is left unread (ESC-909).
const READ: usize = 16 << 10;

/// `GET url` by the client of the recognition: its status, its content type, its protocol header and its body (the head
/// of it, [`READ`] at most), or None when nothing answered. Nothing but the request is sent.
async fn get(client: &reqwest::Client, url: &str) -> Option<Reply> {
    fetch(client, url).await.ok()
}

/// `get`, saying why nothing answered: the error and its causes.
async fn fetch(client: &reqwest::Client, url: &str) -> Result<Reply, String> {
    let reply = match tokio::time::timeout(WAIT, client.get(url).send()).await {
        Err(_) => return Err("timed out".into()),
        Ok(Err(e)) => {
            let mut text = e.to_string();
            let mut source = std::error::Error::source(&e);
            while let Some(cause) = source {
                text.push_str(": ");
                text.push_str(&cause.to_string());
                source = cause.source();
            }
            return Err(text);
        }
        Ok(Ok(reply)) => reply,
    };
    let status = reply.status().as_u16();
    let redirect = escouade_cert::client::redirected(&reply);
    let header = |name: &str| {
        reply
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let content_type = header(reqwest::header::CONTENT_TYPE.as_str()).unwrap_or_default();
    let protocol = header(escouade_team::wire::PROTOCOL_HEADER);
    let (bytes, _) = tokio::time::timeout(WAIT, escouade_cert::client::read_at_most(reply, READ))
        .await
        .map_err(|_| "timed out".to_string())?
        .map_err(|e| e.to_string())?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    Ok(Reply {
        status,
        redirect,
        content_type,
        protocol,
        body,
    })
}

/// A team server of before `/.well-known/escouade`: its protocol (1 when it does not say it).
async fn team_before(client: &reqwest::Client, url: &str) -> Option<u32> {
    let health = get(client, &format!("{url}/healthz")).await?;
    if health.status != 200 || health.body.trim() != "ok" {
        return None;
    }
    let refused = get(client, &format!("{url}/v1/escouade-probe")).await?;
    if !refused.content_type.contains("application/cbor") {
        return None;
    }
    Some(
        refused
            .protocol
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or(1),
    )
}

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// The remote API's handshake without a token on `url`'s `/remote`: the server's protocols when Escouade answers.
async fn hello(
    settings: &Settings,
    ready: &Ready,
    url: &str,
) -> Option<(Option<u32>, Option<u32>)> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_string();
    let port = parsed.port_or_known_default()?;
    let tcp = tokio::time::timeout(WAIT, connect(settings, &host, port))
        .await
        .ok()??;
    let stream: Box<dyn Io> = match &ready.tls {
        Some(config) => {
            let name = rustls::pki_types::ServerName::try_from(host.clone()).ok()?;
            let tls = tokio::time::timeout(
                WAIT,
                tokio_rustls::TlsConnector::from(config.clone()).connect(name, tcp),
            )
            .await
            .ok()?
            .ok()?;
            Box::new(tls)
        }
        None => Box::new(tcp),
    };
    let ws_url = format!(
        "{}{}",
        url.replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1),
        proto::PATH
    );
    let request = ws_url.into_client_request().ok()?;
    let (mut ws, _) = tokio::time::timeout(WAIT, tokio_tungstenite::client_async(request, stream))
        .await
        .ok()?
        .ok()?;
    let hello = ToServer::Hello {
        version: env!("CARGO_PKG_VERSION").to_string(),
        // No token: the probe carries nothing secret (§ 4.3).
        token: String::new(),
        session: None,
        protocol: Some(proto::PROTOCOL),
        min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
    };
    ws.send(Message::text(serde_json::to_string(&hello).ok()?))
        .await
        .ok()?;
    let answer = loop {
        match tokio::time::timeout(WAIT, ws.next()).await.ok()?? {
            Ok(Message::Text(t)) => match serde_json::from_str::<ToClient>(&t) {
                Ok(m) => break m,
                Err(_) => return None,
            },
            Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            _ => return None,
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
    match answer {
        ToClient::Welcome {
            protocol,
            min_protocol,
            ..
        } => Some((Some(protocol), Some(min_protocol))),
        ToClient::Refused {
            protocol,
            min_protocol,
            ..
        } => Some((protocol, min_protocol)),
        ToClient::Challenge { .. } => Some((None, None)),
        _ => None,
    }
}

/// A TCP connection to `host:port`, through the proxy of the settings when it routes there (CONNECT).
pub(crate) async fn connect(settings: &Settings, host: &str, port: u16) -> Option<Box<dyn Io>> {
    let net = crate::tls::Net::of(settings);
    match crate::tls::proxy_for(&net, host) {
        Some(proxy) => through(&proxy, host, port)
            .await
            .map(|t| Box::new(t) as Box<dyn Io>),
        None => {
            let tcp = tokio::net::TcpStream::connect((host, port)).await.ok()?;
            Some(Box::new(tcp))
        }
    }
}

/// A tunnel to `host:port` through the HTTP proxy `proxy`, its user and password sent when it has them.
async fn through(proxy: &reqwest::Url, host: &str, port: u16) -> Option<tokio::net::TcpStream> {
    use base64::Engine as _;
    let mut tcp =
        tokio::net::TcpStream::connect((proxy.host_str()?, proxy.port_or_known_default()?))
            .await
            .ok()?;
    let mut head = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if !proxy.username().is_empty() {
        let user = format!(
            "{}:{}",
            proxy.username(),
            proxy.password().unwrap_or_default()
        );
        head.push_str(&format!(
            "Proxy-Authorization: Basic {}\r\n",
            base64::engine::general_purpose::STANDARD.encode(user)
        ));
    }
    head.push_str("\r\n");
    tcp.write_all(head.as_bytes()).await.ok()?;
    // The answer's head, byte by byte: nothing of the tunnel's own bytes is read past it.
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        if answer.len() > 16 << 10 {
            return None;
        }
        let mut b = [0u8; 1];
        if tcp.read(&mut b).await.ok()? == 0 {
            return None;
        }
        answer.push(b[0]);
    }
    let line = String::from_utf8_lossy(&answer);
    (line.split_whitespace().nth(1) == Some("200")).then_some(tcp)
}

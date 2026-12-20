//! The claim of a new execution server from this computer (EX-2, ESC-874, `docs/TEAM-MULTI.md` § 5), over the
//! connection « Ajouter un serveur » reached: the first device gets its token without `escouade-server pair`.
//!
//! - **This computer's owner key** (Ed25519, its seed in the keychain, `server-owner-key`): its public half is the
//!   line `ESCOUADE_OWNER=escouade-owner:ed25519:…` « Ajouter un serveur » gives. No secret.
//! - **The claim key** (`server-claim-key`, 32 bytes drawn here, kept until a claim used it): the line
//!   `ESCOUADE_CLAIM_KEY=…`, a secret of one use that binds the first contact to the certificate. The challenge of a
//!   server that holds its own certificate carries the MAC of its fingerprint under it: checked against the
//!   certificate **this connection** presents before anything is signed or pinned, then forgotten. « Installer un
//!   serveur » has its own for each resource it creates (`server-install-claim-key`, ESC-909): the machine one server is
//!   installed on never holds what proves another.
//! - **The claim code of the log**: its line pasted whole carries the short fingerprint; compared with the certificate
//!   presented before the code leaves, which leaves on that connection alone (`servertrust::prove`).
//! - **The setup key** the user posed (`ESCOUADE_SETUP_KEY`, a UUID v4, ESC-977): typed in « Ajouter un serveur »,
//!   never sent nor kept. The challenge of a server that holds its own certificate carries the MAC of its fingerprint
//!   under it, checked against the certificate **this connection** presents before the proof leaves: the HMAC-SHA-256
//!   under the key of `escouade/setup/v1`, the address, `run`, the server's id, the challenge, the fingerprint and this
//!   computer's key.
//! - **Nothing blind**: a server's own certificate is pinned on one of these proofs (or the fingerprint pasted), never
//!   on its first sight; a public certificate is validated as any site's; http to the loopback alone.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use escouade_cert::{Proof, Seen};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::integrations::secrets::SecretStore;
use crate::model::Settings;
use crate::remoteapi::claim as c;
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::servertrust;

use super::recognize::Io;

/// This computer's owner key: its seed, in the keychain.
pub const OWNER_SECRET: &str = "server-owner-key";
/// The claim key that waits for its claim, in the keychain.
pub const CLAIM_SECRET: &str = "server-claim-key";
/// The claim key of the installation under way, with the resource it was drawn for: `<resource> <key>`.
pub const INSTALL_SECRET: &str = "server-install-claim-key";
/// How long each step of a claim may take.
const WAIT: Duration = Duration::from_secs(20);

/// The two lines « Ajouter un serveur » and « Installer un serveur » give (§ 4.5): `ESCOUADE_OWNER`, public, and
/// `ESCOUADE_CLAIM_KEY`, a secret of one use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimLines {
    /// `escouade-owner:ed25519:…`.
    pub owner: String,
    /// 64 hexadecimal digits.
    pub claim_key: String,
}

fn seed_of(text: &str) -> Option<[u8; 32]> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text.trim())
        .ok()?
        .try_into()
        .ok()
}

fn draw() -> anyhow::Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    Ok(bytes)
}

/// The secret `name` of 32 bytes, drawn and kept the first time.
fn kept(store: &dyn SecretStore, name: &str) -> anyhow::Result<[u8; 32]> {
    if let Some(seed) = store.get(name)?.as_deref().and_then(seed_of) {
        return Ok(seed);
    }
    let seed = draw()?;
    store.set(
        name,
        &base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(seed),
    )?;
    Ok(seed)
}

/// This computer's owner key (its seed), drawn the first time.
pub fn owner_seed(store: &dyn SecretStore) -> anyhow::Result<[u8; 32]> {
    kept(store, OWNER_SECRET)
}

/// The claim key that waits, if one does.
pub fn claim_key(store: &dyn SecretStore) -> Option<[u8; 32]> {
    store
        .get(CLAIM_SECRET)
        .ok()
        .flatten()
        .as_deref()
        .and_then(seed_of)
}

/// The two lines to inscribe this computer in a server's configuration: the claim key drawn when none waits.
pub fn lines(store: &dyn SecretStore) -> anyhow::Result<ClaimLines> {
    let owner = c::OwnerKey::of_seed(&owner_seed(store)?).line();
    let key = kept(store, CLAIM_SECRET)?;
    Ok(ClaimLines {
        owner,
        claim_key: hex::encode(key),
    })
}

/// The claim key of the installation of `service`, if it has one.
pub fn install_key(store: &dyn SecretStore, service: &str) -> Option<[u8; 32]> {
    let kept = store.get(INSTALL_SECRET).ok().flatten()?;
    let (of, key) = kept.split_once(' ')?;
    (of == service).then(|| seed_of(key)).flatten()
}

/// The two lines that inscribe this computer in the resource `service` an installation made: its claim key is its own,
/// drawn the first time, the same when the installation is tried again on it (ESC-909).
pub fn install_lines(store: &dyn SecretStore, service: &str) -> anyhow::Result<ClaimLines> {
    let owner = c::OwnerKey::of_seed(&owner_seed(store)?).line();
    let key = match install_key(store, service) {
        Some(k) => k,
        None => {
            let k = draw()?;
            let text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(k);
            store.set(INSTALL_SECRET, &format!("{service} {text}"))?;
            k
        }
    };
    Ok(ClaimLines {
        owner,
        claim_key: hex::encode(key),
    })
}

/// The claim key of an installation forgotten: it passed, or another takes its place.
pub fn forget_install_key(store: &dyn SecretStore) {
    if let Err(e) = store.delete(INSTALL_SECRET) {
        log::warn!(
            "servers: the claim key of an installation not forgotten by the keychain: {e:#}"
        );
    }
}

/// The claim key forgotten: it bound one first contact, and is worth nothing after.
pub fn forget_claim_key(store: &dyn SecretStore) {
    if let Err(e) = store.delete(CLAIM_SECRET) {
        log::warn!("servers: the claim key not forgotten by the keychain: {e:#}");
    }
}

/// How this computer claims the server.
#[derive(Debug, Clone)]
pub enum ClaimWay {
    /// By its owner key inscribed in `ESCOUADE_OWNER`; `pasted`, the fingerprint (or its line) of the server's log when
    /// no claim key proves it.
    Owner {
        seed: [u8; 32],
        claim_key: Option<[u8; 32]>,
        pasted: Option<String>,
    },
    /// By the line of the server's log: the claim code and the short fingerprint.
    Code { line: String },
    /// By the setup key posed in its configuration (ESC-977): its device one of this computer's key (`desk`).
    Setup { key: escouade_cert::setup::SetupKey },
}

/// The key a MAC of the challenge is checked by.
enum MacKey {
    Claim([u8; 32]),
    Setup(escouade_cert::setup::SetupKey),
}

/// A claim that passed: the device's token (to the keychain, never shown; empty for a device of this computer's key,
/// EX-3), its id and its name there, the fingerprint pinned.
#[derive(Debug, Clone)]
pub struct Claimed {
    pub token: String,
    pub device_id: String,
    pub device: String,
    /// The fingerprint pinned (its own certificate), as the screen shows it; None for a public certificate or the
    /// loopback.
    pub fingerprint: Option<String>,
    /// The claim key proved the fingerprint: forget it.
    pub used_claim_key: bool,
}

/// Why a claim did not pass: `reason` (`proof`, `fingerprint`, `mac`, `net`, and the server's: `taken`, `owner`,
/// `code`, `wait`, `paused`, `address`, `signature`, `way`, `challenge`) and its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotClaimed {
    pub reason: String,
    pub message: String,
}

fn not(reason: &str, message: String) -> NotClaimed {
    NotClaimed {
        reason: reason.into(),
        message,
    }
}

fn net(e: impl std::fmt::Display) -> NotClaimed {
    not("net", e.to_string())
}

/// The WebSocket of the remote API at `url` (`https://host[:port]`, or `http://` on the loopback), over `tls` when
/// given.
pub(crate) async fn open(
    settings: &Settings,
    url: &str,
    tls: Option<Arc<rustls::ClientConfig>>,
) -> Result<tokio_tungstenite::WebSocketStream<Box<dyn Io>>, NotClaimed> {
    let parsed = reqwest::Url::parse(url).map_err(net)?;
    let host = parsed.host_str().unwrap_or_default().to_string();
    let port = parsed.port_or_known_default().unwrap_or(443);
    let tcp = tokio::time::timeout(WAIT, super::recognize::connect(settings, &host, port))
        .await
        .ok()
        .flatten()
        .ok_or_else(|| net(tr!("{host} ne répond pas.", "{host} does not answer.")))?;
    let stream: Box<dyn Io> = match tls {
        Some(config) => {
            let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(net)?;
            let tls = tokio::time::timeout(
                WAIT,
                tokio_rustls::TlsConnector::from(config).connect(name, tcp),
            )
            .await
            .map_err(net)?
            .map_err(net)?;
            Box::new(tls)
        }
        None => tcp,
    };
    let ws_url = format!(
        "{}{}",
        url.trim_end_matches('/')
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1),
        proto::PATH
    );
    let request = ws_url.into_client_request().map_err(net)?;
    let (ws, _) = tokio::time::timeout(WAIT, tokio_tungstenite::client_async(request, stream))
        .await
        .map_err(net)?
        .map_err(net)?;
    Ok(ws)
}

pub(crate) async fn next(
    ws: &mut tokio_tungstenite::WebSocketStream<Box<dyn Io>>,
) -> Result<ToClient, NotClaimed> {
    loop {
        match tokio::time::timeout(WAIT, ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => {
                return serde_json::from_str::<ToClient>(&t).map_err(net)
            }
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
            Ok(_) => {
                return Err(net(tr!(
                    "Le serveur a fermé la connexion.",
                    "The server closed the connection."
                )))
            }
            Err(_) => {
                return Err(net(tr!(
                    "Le serveur n’a pas répondu à temps.",
                    "The server did not answer in time."
                )))
            }
        }
    }
}

pub(crate) async fn send(
    ws: &mut tokio_tungstenite::WebSocketStream<Box<dyn Io>>,
    m: &ToServer,
) -> Result<(), NotClaimed> {
    ws.send(Message::text(serde_json::to_string(m).map_err(net)?))
        .await
        .map_err(net)
}

fn proof_words(e: escouade_cert::ProofError) -> NotClaimed {
    match e {
        escouade_cert::ProofError::Unreadable => not(
            "fingerprint",
            tr!(
                "Ce n’est ni la ligne du code de prise, ni une empreinte : colle la ligne entière du journal du serveur.",
                "This is neither the claim code's line nor a fingerprint: paste the whole line of the server's log."
            ),
        ),
        escouade_cert::ProofError::Mismatch => not(
            "fingerprint",
            tr!(
                "Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. Vérifie que c’est bien ton serveur.",
                "This fingerprint is not the one of the certificate the server presents: nothing was sent. Check that it is your server."
            ),
        ),
    }
}

/// A connection that accepts the server's own certificate to see it, for the MAC of its challenge: nothing is signed,
/// proved nor pinned before the MAC holds for the very certificate it presents.
fn probe(settings: &Settings) -> (Arc<rustls::ClientConfig>, Arc<Mutex<Option<Seen>>>) {
    let seen = Arc::new(Mutex::new(None));
    let net_of = crate::tls::Net::of(settings);
    let config = escouade_cert::verify::client_config(
        crate::tls::verifier(&net_of),
        escouade_cert::Accept::Probe,
        seen.clone(),
    );
    (Arc::new(config), seen)
}

/// The claim of the server at `url` (its origin, as « Ajouter un serveur » reached it), this computer named `name`
/// there, by `way`. Nothing secret leaves, nothing is signed nor pinned, before the server's certificate is proved.
/// Its device has a token (EX-2's way, kept for the tests of the claim).
#[cfg_attr(not(test), allow(dead_code))]
pub async fn claim(
    settings: &Settings,
    data: &Path,
    url: &str,
    name: &str,
    way: ClaimWay,
) -> Result<Claimed, NotClaimed> {
    claim_with(settings, data, url, name, way, None).await
}

/// [`claim`], its device one of this computer's key when `desk` is given (EX-3: `escouade-owner:ed25519:…`, the public
/// half of the key the keychain keeps): no token then, the device proves itself over https at each connection.
pub async fn claim_with(
    settings: &Settings,
    data: &Path,
    url: &str,
    name: &str,
    way: ClaimWay,
    desk: Option<String>,
) -> Result<Claimed, NotClaimed> {
    let keyed = desk.is_some();
    let origin = escouade_cert::verify::origin_of(url)
        .ok_or_else(|| not("net", tr!("Adresse illisible.", "Unreadable address.")))?;
    let address = url.trim().trim_end_matches('/').to_string();
    let reached = servertrust::reach_why(settings, data, url)
        .await
        .map_err(|e| match e {
            escouade_cert::client::ReachError::Refused(r) => not("net", servertrust::said(&r)),
            escouade_cert::client::ReachError::Net(e) => net(e),
        })?;
    // What this connection goes over, the fingerprint it signs, and the code to send.
    let pins = servertrust::pins(data);
    let mut used_claim_key = false;
    let (tls, fingerprint, code, mac_check) = match (reached, &way) {
        (escouade_cert::client::Reached::Ready(ready), _) => {
            let fingerprint = match &ready.seen {
                Some(Seen::Own(own)) => Some(own.fingerprint),
                _ => None,
            };
            let code = match &way {
                ClaimWay::Code { line } => Some(c::normalize_code(line).ok_or_else(|| {
                    not(
                        "code",
                        tr!(
                            "Ce n’est pas un code de prise : colle la ligne entière du journal du serveur.",
                            "This is not a claim code: paste the whole line of the server's log."
                        ),
                    )
                })?),
                ClaimWay::Owner { .. } | ClaimWay::Setup { .. } => None,
            };
            (ready.tls.clone(), fingerprint, code, None)
        }
        (escouade_cert::client::Reached::NeedsProof { own, .. }, ClaimWay::Code { line }) => {
            // The fingerprint of the line, compared with the certificate presented, before the code leaves.
            let (ready, proved) = servertrust::prove(settings, data, url, &Proof::LogLine(line))
                .await
                .map_err(|e| not("fingerprint", e))?;
            let code = proved.code.as_deref().and_then(c::normalize_code);
            (ready.tls, Some(own.fingerprint), code, None)
        }
        (
            escouade_cert::client::Reached::NeedsProof { own, .. },
            ClaimWay::Owner {
                pasted: Some(p), ..
            },
        ) => {
            let (ready, _) = servertrust::prove(settings, data, url, &Proof::Pasted(p))
                .await
                .map_err(|e| not("fingerprint", e))?;
            (ready.tls, Some(own.fingerprint), None, None)
        }
        (escouade_cert::client::Reached::NeedsProof { own, .. }, ClaimWay::Setup { key }) => {
            let (config, seen) = probe(settings);
            (
                Some(config),
                Some(own.fingerprint),
                None,
                Some((MacKey::Setup(key.clone()), own, seen)),
            )
        }
        (
            escouade_cert::client::Reached::NeedsProof { own, .. },
            ClaimWay::Owner {
                claim_key: Some(key),
                ..
            },
        ) => {
            let (config, seen) = probe(settings);
            used_claim_key = true;
            (
                Some(config),
                Some(own.fingerprint),
                None,
                Some((MacKey::Claim(*key), own, seen)),
            )
        }
        (escouade_cert::client::Reached::NeedsProof { refusal, .. }, ClaimWay::Owner { .. }) => {
            return Err(not("proof", servertrust::said(&refusal)))
        }
    };
    // The setup key binds the claim to this computer's key: none, nothing leaves.
    let setup_device = match (&way, &desk) {
        (ClaimWay::Setup { .. }, Some(d)) => Some(c::OwnerKey::parse(d).ok_or_else(|| {
            not(
                "key",
                tr!(
                    "La clé de ce poste est illisible.",
                    "This computer's key is unreadable."
                ),
            )
        })?),
        (ClaimWay::Setup { .. }, None) => {
            return Err(not(
                "key",
                tr!(
                    "La clé de ce poste manque.",
                    "This computer's key is missing."
                ),
            ))
        }
        _ => None,
    };
    let mut ws = open(settings, &address, tls).await?;
    let key = match &way {
        ClaimWay::Owner { seed, .. } => Some(c::OwnerKey::of_seed(seed).line()),
        ClaimWay::Code { .. } | ClaimWay::Setup { .. } => None,
    };
    send(
        &mut ws,
        &ToServer::Claim {
            version: env!("CARGO_PKG_VERSION").into(),
            address: address.clone(),
            name: name.to_string(),
            key,
            code: code
                .map(|letters| format!("{}-{}-{}", &letters[..4], &letters[4..8], &letters[8..])),
            desk,
            setup: matches!(way, ClaimWay::Setup { .. }),
            protocol: Some(proto::PROTOCOL),
            min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
        },
    )
    .await?;
    let mut answer = next(&mut ws).await?;
    if let ToClient::ClaimChallenge {
        challenge,
        server,
        mac,
        setup_mac,
        ..
    } = &answer
    {
        if matches!(way, ClaimWay::Code { .. }) {
            return Err(net("a challenge to a claim by a code"));
        }
        if let Some((key, own, seen)) = &mac_check {
            // The certificate of this very connection, then the MAC of its fingerprint under the claim key.
            let on_this = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let Some(Seen::Own(this)) = on_this else {
                return Err(proof_words(escouade_cert::ProofError::Mismatch));
            };
            if this != *own || server != &this.server.hex() {
                return Err(proof_words(escouade_cert::ProofError::Mismatch));
            }
            let setup = matches!(key, MacKey::Setup(_));
            let given = if setup { setup_mac } else { mac };
            let mac = given.as_deref().and_then(|m| hex::decode(m).ok()).ok_or_else(|| {
                if setup {
                    not(
                        "setup-mac",
                        tr!(
                            "Le serveur ne prouve pas son certificat par la clé d’installation : rien n’a été envoyé. Vérifie que c’est bien ton serveur, ou prends-le par le code de prise de son journal.",
                            "The server does not prove its certificate with the setup key: nothing was sent. Check that it is your server, or claim it with the claim code of its log."
                        ),
                    )
                } else {
                    not(
                        "mac",
                        tr!(
                            "Le serveur ne prouve pas son certificat par la clé de prise : ESCOUADE_CLAIM_KEY n’y est pas posée. Colle l’empreinte de son journal.",
                            "The server does not prove its certificate with the claim key: ESCOUADE_CLAIM_KEY is not set there. Paste the fingerprint of its log."
                        ),
                    )
                }
            })?;
            let proof = match key {
                MacKey::Claim(k) => Proof::ClaimMac { key: k, mac: &mac },
                MacKey::Setup(k) => Proof::SetupMac { key: k, mac: &mac },
            };
            pins.prove(&origin, &this, &proof, escouade_cert::now_secs())
                .map_err(|e| match e {
                    escouade_cert::ProofError::Mismatch if setup => not(
                        "setup-mac",
                        tr!(
                            "La preuve du certificat ne tient pas : ce n’est pas la clé d’installation de ce serveur, ou pas le serveur attendu. Rien n’a été envoyé.",
                            "The certificate's proof does not hold: not this server's setup key, or not the server expected. Nothing was sent."
                        ),
                    ),
                    escouade_cert::ProofError::Mismatch => not(
                        "mac",
                        tr!(
                            "La preuve du certificat ne tient pas : ce n’est pas la clé de prise de ce poste, ou pas le serveur attendu. Rien n’a été signé.",
                            "The certificate's proof does not hold: not this computer's claim key, or not the server expected. Nothing was signed."
                        ),
                    ),
                    other => proof_words(other),
                })?;
        }
        let signature = match (&way, setup_device) {
            (ClaimWay::Owner { seed, .. }, _) => c::sign(
                seed,
                &c::message(
                    &address,
                    server,
                    challenge,
                    fingerprint.map(|f| f.hex()).as_deref(),
                ),
            ),
            (ClaimWay::Setup { key }, Some(device)) => {
                let message = escouade_cert::setup::message(
                    c::KIND,
                    &address,
                    server,
                    challenge,
                    fingerprint.map(|f| f.hex()).as_deref(),
                    &hex::encode(device.0),
                );
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(escouade_cert::setup::prove(key, &message))
            }
            _ => return Err(net("a challenge to a claim by a code")),
        };
        send(
            &mut ws,
            &ToServer::Proof {
                challenge: challenge.clone(),
                signature,
            },
        )
        .await?;
        answer = next(&mut ws).await?;
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
    match answer {
        ToClient::Paired { device, token, .. } if keyed || !token.is_empty() => Ok(Claimed {
            token,
            device_id: device.id,
            device: device.name,
            fingerprint: fingerprint.map(|f| f.display()),
            used_claim_key,
        }),
        ToClient::Refused {
            reason,
            error,
            code,
            ..
        } => Err(not(reason.as_deref().unwrap_or(&code), error)),
        other => Err(net(format!("unexpected answer: {other:?}"))),
    }
}

/// « Appairer ce poste » (EX-3) on the server at `url`, already taken: by the pairing code its owner made, this computer
/// named `name` there, its device one of this computer's key (`desk`, `escouade-owner:ed25519:…`): no token. The code
/// leaves only once the server's certificate is validated, pinned, or proved by `pasted` (the fingerprint shown with
/// the code).
pub async fn pair(
    settings: &Settings,
    data: &Path,
    url: &str,
    code: &str,
    name: &str,
    desk: &str,
    pasted: Option<String>,
) -> Result<Claimed, NotClaimed> {
    let address = url.trim().trim_end_matches('/').to_string();
    let reached = servertrust::reach_why(settings, data, url)
        .await
        .map_err(|e| match e {
            escouade_cert::client::ReachError::Refused(r) => not("net", servertrust::said(&r)),
            escouade_cert::client::ReachError::Net(e) => net(e),
        })?;
    let (tls, fingerprint) = match reached {
        escouade_cert::client::Reached::Ready(ready) => {
            let fingerprint = match &ready.seen {
                Some(Seen::Own(own)) => Some(own.fingerprint),
                _ => None,
            };
            (ready.tls.clone(), fingerprint)
        }
        escouade_cert::client::Reached::NeedsProof { own, refusal, .. } => match pasted {
            Some(p) => {
                let (ready, _) = servertrust::prove(settings, data, url, &Proof::Pasted(&p))
                    .await
                    .map_err(|e| not("fingerprint", e))?;
                (ready.tls, Some(own.fingerprint))
            }
            None => return Err(not("proof", servertrust::said(&refusal))),
        },
    };
    let mut ws = open(settings, &address, tls).await?;
    send(
        &mut ws,
        &ToServer::Pair {
            code: code.trim().to_string(),
            name: name.to_string(),
            key: None,
            public_key: None,
            browser: None,
            scope: None,
            desk: Some(desk.to_string()),
        },
    )
    .await?;
    let answer = next(&mut ws).await?;
    let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
    match answer {
        ToClient::Paired { device, .. } => Ok(Claimed {
            token: String::new(),
            device_id: device.id,
            device: device.name,
            fingerprint: fingerprint.map(|f| f.display()),
            used_claim_key: false,
        }),
        ToClient::Refused {
            reason,
            error,
            code,
            ..
        } => Err(not(reason.as_deref().unwrap_or(&code), error)),
        other => Err(net(format!("unexpected answer: {other:?}"))),
    }
}

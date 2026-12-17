//! https to Escouade's servers, from the core (EX-0, `docs/TEAM-MULTI.md` § 4.5), for both kinds.
//!
//! The pins of the servers' own certificates are kept in the data folder (`server-pins.json`: by `host:port`, the
//! SHA-256 of the key, the server's id and kind). A connection that carries secrets goes through [`client_for`]: a
//! public certificate validated by the authorities of the system and of Réglages › Avancé › Réseau (the proxy's
//! inspection included), or the pinned key alone; http to `localhost` alone. The tickets that claim a server, join a
//! team, add a device or pair one (MT-2, MT-5, MT-8, EX-2) call [`reach`] then [`prove`]: the probe sends nothing
//! secret, and nothing is pinned without a proof of the fingerprint. A signed rotation is followed by [`reach`]
//! without asking; a certificate changed without one is refused, with the words of § 4.4.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use escouade_cert::client::{self, ProveError, ReachError, Reached, Ready, Way};
use escouade_cert::{PinStore, Proof, Proved, Refusal};

use crate::model::Settings;

/// The file of the pins, in the data folder.
pub const PINS_FILE: &str = "server-pins.json";

/// The pins of the data folder `data` (one store per folder for the process).
pub fn pins(data: &Path) -> Arc<PinStore> {
    static STORES: OnceLock<Mutex<HashMap<PathBuf, Arc<PinStore>>>> = OnceLock::new();
    let path = data.join(PINS_FILE);
    STORES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.clone())
        .or_insert_with(|| Arc::new(PinStore::open(&path)))
        .clone()
}

/// A refusal of § 4.4 in the interface's language.
pub fn said(refusal: &Refusal) -> String {
    refusal.text(escouade_base::i18n::ui() == escouade_base::i18n::Lang::Fr)
}

fn reach_said(e: ReachError) -> String {
    match e {
        ReachError::Refused(r) => said(&r),
        ReachError::Net(e) => e,
    }
}

/// The builder of the HTTP clients to the servers of Escouade for `settings`: the app's proxy, a time limit. Every
/// client made of it goes through [`Way`], which follows no redirect (ESC-909); the app's other clients, which are none
/// of these servers', keep following theirs.
pub(crate) fn builder_of(settings: &Settings) -> impl Fn() -> reqwest::ClientBuilder + Send + Sync {
    let settings = settings.clone();
    move || {
        crate::tls::app_builder(&settings)
            .unwrap_or_else(|_| reqwest::Client::builder())
            .timeout(Duration::from_secs(30))
    }
}

/// The client that carries secrets to `url` (and its TLS configuration, for a WebSocket): pinned when the server is,
/// a public certificate alone else; refused in http elsewhere than the loopback. No probe: for a server known.
pub fn client_for(settings: &Settings, data: &Path, url: &str) -> Result<Ready, String> {
    crate::tls::app_builder(settings).map(drop).map_err(|e| {
        tr!(
            "Le proxy des réglages : {e}",
            "The proxy of the settings: {e}"
        )
    })?;
    let pins = pins(data);
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &pins,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::secure(&way, url).map_err(reach_said)
}

/// The probe of `url` and its decision: ready (public, pinned, a rotation followed and its pin written), or a server's
/// own certificate that waits for a proof (`Err` carries no secret: none was sent), or refused.
// Branched by the tickets that claim, join, add or pair (MT-2, MT-5, MT-8, EX-2) and by Réglages › Serveurs.
#[cfg_attr(not(test), allow(dead_code))]
pub async fn reach(settings: &Settings, data: &Path, url: &str) -> Result<Reached, String> {
    let pins = pins(data);
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &pins,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::reach(&way, url).await.map_err(reach_said)
}

/// A proof of the fingerprint of `url`'s certificate (the claim line of its log, the claim key's MAC, the fingerprint
/// pasted, one known by an authenticated way): checked against the certificate presented now, then pinned; the
/// client that carries secrets, pinned, and the claim code of a log line.
// Branched by the tickets that claim, join, add or pair (MT-2, MT-5, MT-8, EX-2) and by Réglages › Serveurs.
#[cfg_attr(not(test), allow(dead_code))]
pub async fn prove(
    settings: &Settings,
    data: &Path,
    url: &str,
    proof: &Proof<'_>,
) -> Result<(Ready, Proved), String> {
    let pins = pins(data);
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &pins,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::prove(&way, url, proof).await.map_err(prove_said)
}

fn prove_said(e: ProveError) -> String {
    match e {
        ProveError::Reach(e) => reach_said(e),
        ProveError::Proof(escouade_cert::ProofError::Unreadable) => tr!(
            "Ce n’est ni la ligne du code de prise, ni une empreinte : colle la ligne entière du journal du serveur.",
            "This is neither the claim code's line nor a fingerprint: paste the whole line of the server's log."
        ),
        ProveError::Proof(escouade_cert::ProofError::Mismatch) => tr!(
            "Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. Vérifie que c’est bien ton serveur.",
            "This fingerprint is not the one of the certificate the server presents: nothing was sent. Check that it is your server."
        ),
        ProveError::NotOwn => tr!(
            "Ce serveur a un certificat public, ou est déjà épinglé : il n’y a rien à prouver.",
            "This server has a public certificate, or is pinned already: there is nothing to prove."
        ),
    }
}

/// Whether the file of the pins was lost and `url`'s server is to be proved again (ESC-909).
pub fn doubts(data: &Path, url: &str) -> bool {
    url.to_ascii_lowercase().starts_with("https://")
        && escouade_cert::verify::origin_of(url).is_some_and(|o| pins(data).doubts(&o))
}

/// `url`'s server proved again once the pins were lost: its own certificate by what is `pasted` of its log, a public
/// one by the person's gesture alone (validated as any site's, at this very moment).
pub async fn prove_again(
    settings: &Settings,
    data: &Path,
    url: &str,
    pasted: Option<&str>,
) -> Result<(), String> {
    let pasted = pasted.map(str::trim).filter(|p| !p.is_empty());
    match seen_new(settings, url).await.map_err(reach_said)? {
        Reached::NeedsProof { refusal, .. } => {
            let Some(pasted) = pasted else {
                return Err(said(&refusal));
            };
            prove(settings, data, url, &proof_of(pasted))
                .await
                .map(drop)
        }
        Reached::Ready(_) => {
            let origin =
                escouade_cert::verify::origin_of(url).ok_or_else(|| said(&Refusal::Http))?;
            pins(data)
                .confirm_public(&origin)
                .map_err(|e| e.to_string())
        }
    }
}

/// What is pasted of a server's log: its line of the claim code, or its fingerprint.
fn proof_of(pasted: &str) -> Proof<'_> {
    if pasted.contains('·') {
        Proof::LogLine(pasted)
    } else {
        Proof::Pasted(pasted)
    }
}

/// The fingerprint pinned for `url`, as the screen shows it (Réglages › Serveurs › the server › Certificat), to compare
/// with what a browser shows of a server's own certificate.
// Branched by the tickets that claim, join, add or pair (MT-2, MT-5, MT-8, EX-2) and by Réglages › Serveurs.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pinned_fingerprint(data: &Path, url: &str) -> Option<String> {
    let origin = escouade_cert::verify::origin_of(url)?;
    pins(data).get(&origin).map(|p| p.fingerprint.display())
}

/// The key pinned for `url` (the SHA-256 of its public key): what the team's card carries (MT-5, `TEAM-MULTI.md`
/// §7.1), so that a newcomer pins it from the code. None for a server with a public certificate.
pub fn pinned_key(data: &Path, url: &str) -> Option<[u8; 32]> {
    let origin = escouade_cert::verify::origin_of(url)?;
    pins(data).get(&origin).map(|p| p.fingerprint.0)
}

/// The file of the kinds retained, in the data folder (EX-1, § 4.3): by origin (`host:port`), `team` or `run`.
pub const KINDS_FILE: &str = "server-kinds.json";

/// The kind of a server, as « Ajouter un serveur » recognized it and the list keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerKind {
    Team,
    Run,
}

impl ServerKind {
    /// From what `/.well-known/escouade` says (`team`, `run`).
    pub fn of(said: &str) -> Option<Self> {
        match said {
            "team" => Some(ServerKind::Team),
            "run" => Some(ServerKind::Run),
            _ => None,
        }
    }
}

fn kinds_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(Default::default)
}

fn write_kinds(data: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = data.join(KINDS_FILE);
    let tmp = data.join(format!("{KINDS_FILE}.tmp"));
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| e.to_string())
}

fn read_kinds(data: &Path) -> std::collections::BTreeMap<String, ServerKind> {
    std::fs::read(data.join(KINDS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The kind retained for `url`'s server, if it was added.
pub fn kind_retained(data: &Path, url: &str) -> Option<ServerKind> {
    let origin = escouade_cert::verify::origin_of(url)?;
    let _held = kinds_lock().lock().unwrap_or_else(|e| e.into_inner());
    read_kinds(data).get(&origin).copied()
}

/// The origins (`host:port`) of the servers of `kind` this computer added.
pub fn origins_of(data: &Path, kind: ServerKind) -> Vec<String> {
    let _held = kinds_lock().lock().unwrap_or_else(|e| e.into_inner());
    read_kinds(data)
        .into_iter()
        .filter(|(_, k)| *k == kind)
        .map(|(o, _)| o)
        .collect()
}

/// What a server that changed its kind is told (§ 4.3): refused, never switched in silence.
pub fn kind_changed(now: ServerKind) -> String {
    match now {
        ServerKind::Run => tr!(
            "Ce serveur répond maintenant comme un serveur d’exécution : retire-le et ajoute-le de nouveau si c’est voulu.",
            "This server now answers as an execution server: remove it and add it again if that is intended."
        ),
        ServerKind::Team => tr!(
            "Ce serveur répond maintenant comme un serveur d’équipe : retire-le et ajoute-le de nouveau si c’est voulu.",
            "This server now answers as a team server: remove it and add it again if that is intended."
        ),
    }
}

/// `url`'s server added as `kind`: kept from now on. Refused with [`kind_changed`] when another kind was retained.
pub fn retain_kind(data: &Path, url: &str, kind: ServerKind) -> Result<(), String> {
    let Some(origin) = escouade_cert::verify::origin_of(url) else {
        return Ok(());
    };
    let _held = kinds_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut kinds = read_kinds(data);
    match kinds.get(&origin) {
        Some(was) if *was == kind => Ok(()),
        Some(_) => Err(kind_changed(kind)),
        None => {
            kinds.insert(origin, kind);
            let bytes = serde_json::to_vec_pretty(&kinds).map_err(|e| e.to_string())?;
            write_kinds(data, &bytes)
        }
    }
}

/// `url`'s server removed from this computer (EX-3): its pin and its kind forgotten; added again, its certificate is
/// proved again.
pub fn forget_pin(data: &Path, url: &str) {
    if let Some(origin) = escouade_cert::verify::origin_of(url) {
        if let Err(e) = pins(data).set(&origin, None) {
            log::warn!("servers: a pin not forgotten: {e}");
        }
    }
    if let Err(e) = forget_kind(data, url) {
        log::warn!("servers: a server's kind not forgotten: {e}");
    }
}

/// `url`'s server removed from this computer: its kind forgotten, a server of the other kind may be added there.
pub fn forget_kind(data: &Path, url: &str) -> Result<(), String> {
    let Some(origin) = escouade_cert::verify::origin_of(url) else {
        return Ok(());
    };
    let _held = kinds_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut kinds = read_kinds(data);
    if kinds.remove(&origin).is_some() {
        let bytes = serde_json::to_vec_pretty(&kinds).map_err(|e| e.to_string())?;
        write_kinds(data, &bytes)?;
    }
    Ok(())
}

/// [`reach`], its failure kept as it is: « Ajouter un serveur » tells a certificate refused from the network (EX-1).
pub async fn reach_why(settings: &Settings, data: &Path, url: &str) -> Result<Reached, ReachError> {
    let pins = pins(data);
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &pins,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::reach(&way, url).await
}

/// A client pinned to `own`, the certificate `url` presented to a probe, kept in memory alone (MT-8): for the steps of
/// a short code (the PAKE's messages, which carry nothing secret), before the pin comes by the PAKE itself. Nothing is
/// written: the pin of the data folder is born of a proof alone ([`prove`]).
pub fn client_seen(
    settings: &Settings,
    url: &str,
    own: &escouade_cert::Own,
) -> Result<Ready, String> {
    let origin = escouade_cert::verify::origin_of(url).ok_or_else(|| said(&Refusal::Http))?;
    let seen = PinStore::in_memory();
    seen.set(
        &origin,
        Some(escouade_cert::Pin {
            fingerprint: own.fingerprint,
            server: own.server,
            kind: own.kind,
            since: escouade_cert::now_secs(),
        }),
    )
    .map_err(|e| e.to_string())?;
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &seen,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::secure(&way, url).map_err(reach_said)
}

/// The own certificate `url` presents now, whatever this data folder pins (MT-10): a probe that trusts nothing and carries
/// nothing secret. None for a public one.
pub async fn presented(
    settings: &Settings,
    url: &str,
) -> Result<Option<escouade_cert::Own>, String> {
    match seen_new(settings, url).await.map_err(reach_said)? {
        Reached::NeedsProof { own, .. } => Ok(Some(own)),
        Reached::Ready(_) => Ok(None),
    }
}

/// A team server installed again at an address this data folder pins (MT-10), which waits for its owner: what a server
/// never seen would be, to prove by the line of its log before anything is sent. None for any other: the change stays
/// refused.
pub async fn installed_again(settings: &Settings, data: &Path, url: &str) -> Option<Reached> {
    if kind_retained(data, url) == Some(ServerKind::Run) {
        return None;
    }
    let seen = seen_new(settings, url).await.ok()?;
    match &seen {
        Reached::NeedsProof {
            well_known: Some(w),
            ..
        } if w.claimable == Some(true) && ServerKind::of(&w.escouade) == Some(ServerKind::Team) => {
            Some(seen)
        }
        _ => None,
    }
}

/// `url` reached as if nothing were pinned: a probe, nothing written.
async fn seen_new(settings: &Settings, url: &str) -> Result<Reached, ReachError> {
    let none = PinStore::in_memory();
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &none,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::reach(&way, url).await
}

/// [`prove`] for a server already pinned, whose certificate changed unsigned (installed again, MT-10): checked apart
/// from the pins of the data folder, which the caller moves once the proof holds. The pin it makes.
pub async fn prove_apart(
    settings: &Settings,
    url: &str,
    pasted: &str,
) -> Result<escouade_cert::Pin, String> {
    let store = PinStore::in_memory();
    let net = crate::tls::Net::of(settings);
    let builder = builder_of(settings);
    let way = Way {
        pins: &store,
        public: crate::tls::verifier(&net),
        builder: &builder,
    };
    client::prove(&way, url, &proof_of(pasted.trim()))
        .await
        .map_err(prove_said)?;
    escouade_cert::verify::origin_of(url)
        .and_then(|o| store.get(&o))
        .ok_or_else(|| said(&Refusal::Http))
}

/// The pins of this data folder, as « Ajouter un appareil à mon compte » gives them to the new device (MT-8, § 4.5).
pub fn pins_to_give(data: &Path) -> Vec<escouade_team::account::ServerPin> {
    pins(data)
        .all()
        .into_iter()
        .map(|(origin, p)| escouade_team::account::ServerPin {
            origin,
            fingerprint: p.fingerprint.0,
            server: p.server.0,
            kind: match p.kind {
                escouade_cert::Kind::Team => "team".into(),
                escouade_cert::Kind::Run => "run".into(),
            },
        })
        .collect()
}

/// The pins the other device of the account gave (MT-8), for servers other than the one being joined: kept where this
/// data folder pins nothing yet (a pin it holds is never replaced from afar). Answers how many were kept.
pub fn keep_given_pins(
    data: &Path,
    given: &[escouade_team::account::ServerPin],
    except: &str,
) -> usize {
    let store = pins(data);
    let mut kept = 0;
    for p in given {
        if p.origin == except || store.get(&p.origin).is_some() {
            continue;
        }
        let kind = match p.kind.as_str() {
            "team" => escouade_cert::Kind::Team,
            "run" => escouade_cert::Kind::Run,
            _ => continue,
        };
        let pin = escouade_cert::Pin {
            fingerprint: escouade_cert::Fingerprint(p.fingerprint),
            server: escouade_cert::ServerId(p.server),
            kind,
            since: escouade_cert::now_secs(),
        };
        match store.set(&p.origin, Some(pin)) {
            Ok(()) => kept += 1,
            Err(e) => log::warn!("servers: a pin given by the account not kept: {e}"),
        }
    }
    kept
}

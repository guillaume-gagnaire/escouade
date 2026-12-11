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

/// The builder of the core's HTTP clients for `settings`: its proxy, a time limit.
fn builder_of(settings: &Settings) -> impl Fn() -> reqwest::ClientBuilder + Send + Sync {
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
    client::prove(&way, url, proof).await.map_err(|e| match e {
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
    })
}

/// The fingerprint pinned for `url`, as the screen shows it (Réglages › Serveurs › the server › Certificat), to compare
/// with what a browser shows of a server's own certificate.
// Branched by the tickets that claim, join, add or pair (MT-2, MT-5, MT-8, EX-2) and by Réglages › Serveurs.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pinned_fingerprint(data: &Path, url: &str) -> Option<String> {
    let origin = escouade_cert::verify::origin_of(url)?;
    pins(data).get(&origin).map(|p| p.fingerprint.display())
}

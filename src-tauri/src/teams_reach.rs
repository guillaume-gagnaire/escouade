//! How this device keeps reaching its team servers when their certificate changes (MT-10, `docs/TEAM-MULTI.md` §4.5):
//!
//! - **a rotation** (« Renouveler le certificat ») is signed by the old key: [`Following`], the transport of every call,
//!   probes the server when a call fails, follows it and sends the call again. Nothing is asked, nothing is shown;
//! - **a server installed again or restored** presents a certificate the old key did not sign: the pin refuses it. This
//!   device then reads, over a connection that trusts nothing and carries nothing secret, what the administrators of its
//!   teams signed of their server ([`Teams::follow_passage`]), and follows the certificate one of them vouches for;
//! - **an administrator** proves the new certificate first, by the fingerprint of the server's log
//!   ([`Teams::reprove`]); their device then signs it in each of its teams ([`Teams::say_certificate`]).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use escouade_cert::client::ReachError;
use escouade_cert::{Pin, Refusal};
use escouade_team::client::{Call, LiveSocket, Reply};
use escouade_team::server::{self, Presented};
use escouade_team::{ClientError, Error as TeamError, HttpTransport, Team, Transport};

use super::{now, say, Teams};
use crate::model::Settings;
use crate::servertrust;

/// Between two probes of a server that does not answer.
const PROBE_EVERY: Duration = Duration::from_secs(5);

/// The longest a probe holds a call that failed.
const PROBE: Duration = Duration::from_secs(10);

/// The core's transport to `base`, over a client that may carry secrets there.
fn over(
    settings: &Settings,
    base: &str,
    ready: escouade_cert::client::Ready,
) -> Result<HttpTransport, String> {
    let net = crate::tls::Net::of(settings);
    let url = reqwest::Url::parse(base).map_err(|e| e.to_string())?;
    HttpTransport::new(
        base,
        ready.client,
        Some(ready.tls.unwrap_or_else(|| crate::tls::config(&net))),
        crate::tls::proxy_for(&net, url.host_str().unwrap_or_default()),
    )
    .map_err(|e| e.to_string())
}

type SettingsOf = Arc<dyn Fn() -> Settings + Send + Sync>;

/// The transport of a server that follows its signed rotations: a call that fails on the network while the server is
/// pinned probes it ([`servertrust::reach_why`] follows the rotation and moves the pin), then goes again over the new
/// pin. Without a pin (a public certificate, http on this machine), it is the plain transport.
pub(super) struct Following {
    base: String,
    data: PathBuf,
    settings: SettingsOf,
    held: parking_lot::Mutex<Held>,
    probed: tokio::sync::Mutex<Option<Instant>>,
}

#[derive(Clone)]
struct Held {
    /// None while the file of the pins is lost and this server is not proved again (ESC-909): nothing goes to it.
    transport: Option<Arc<HttpTransport>>,
    /// The key it is pinned to.
    key: Option<[u8; 32]>,
}

impl Following {
    pub(super) fn new(base: &str, data: PathBuf, settings: SettingsOf) -> Result<Self, String> {
        let key = servertrust::pinned_key(&data, base);
        let now = settings();
        let transport = if servertrust::doubts(&data, base) {
            None
        } else {
            let ready = servertrust::client_for(&now, &data, base)?;
            Some(Arc::new(over(&now, base, ready)?))
        };
        Ok(Self {
            base: base.to_string(),
            data,
            settings,
            held: parking_lot::Mutex::new(Held { transport, key }),
            probed: tokio::sync::Mutex::new(None),
        })
    }

    /// The transport as it is, and the key it is pinned to; made now when the server has just been proved again.
    fn held(&self) -> Result<(Arc<HttpTransport>, Option<[u8; 32]>), ClientError> {
        let mut held = self.held.lock();
        if let Some(t) = &held.transport {
            return Ok((t.clone(), held.key));
        }
        let key = servertrust::pinned_key(&self.data, &self.base);
        let settings = (self.settings)();
        let t = servertrust::client_for(&settings, &self.data, &self.base)
            .and_then(|ready| over(&settings, &self.base, ready))
            .map(Arc::new)
            .map_err(ClientError::Net)?;
        *held = Held {
            transport: Some(t.clone()),
            key,
        };
        Ok((t, key))
    }

    /// The transport over the pin as it is now, when it moved since `used`.
    fn moved(&self, used: Option<[u8; 32]>) -> Option<Arc<HttpTransport>> {
        let key = servertrust::pinned_key(&self.data, &self.base);
        if key == used {
            return None;
        }
        let mut held = self.held.lock();
        if held.key != key {
            let settings = (self.settings)();
            let made = servertrust::client_for(&settings, &self.data, &self.base)
                .and_then(|ready| over(&settings, &self.base, ready));
            match made {
                Ok(t) => {
                    let transport = Some(Arc::new(t));
                    *held = Held { transport, key };
                }
                Err(e) => {
                    log::warn!("teams: the server's new certificate not taken: {e}");
                    return None;
                }
            }
        }
        held.transport.clone()
    }

    /// After a failure over the pin `used`: the transport to try again by, if the server's certificate moved.
    async fn follow(&self, used: Option<[u8; 32]>) -> Option<Arc<HttpTransport>> {
        if let Some(t) = self.moved(used) {
            return Some(t);
        }
        used?;
        let mut probed = self.probed.lock().await;
        // Another call probed while this one waited.
        if let Some(t) = self.moved(used) {
            return Some(t);
        }
        if probed.is_some_and(|at| at.elapsed() < PROBE_EVERY) {
            return None;
        }
        *probed = Some(Instant::now());
        let settings = (self.settings)();
        let probe = servertrust::reach_why(&settings, &self.data, &self.base);
        let _ = tokio::time::timeout(PROBE, probe).await;
        self.moved(used)
    }
}

#[async_trait]
impl Transport for Following {
    async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let (transport, key) = self.held()?;
        match transport.call(call.clone()).await {
            Err(ClientError::Net(e)) => match self.follow(key).await {
                Some(t) => t.call(call).await,
                None => Err(ClientError::Net(e)),
            },
            r => r,
        }
    }

    async fn live(&self, path: &str, token: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        let (transport, key) = self.held()?;
        match transport.live(path, token).await {
            Err(ClientError::Net(e)) => match self.follow(key).await {
                Some(t) => t.live(path, token).await,
                None => Err(ClientError::Net(e)),
            },
            r => r,
        }
    }

    fn protocol(&self) -> u32 {
        self.held()
            .map_or(escouade_team::wire::PROTOCOL, |(t, _)| t.protocol())
    }
}

/// What became of a server's certificate, after a reading that failed.
pub(super) enum Passage {
    /// The pin moved: read again.
    Followed,
    /// The server presents another certificate, and no administrator vouched for it: what to say.
    Refused(String),
    /// Nothing of the certificate: the failure stays what it was.
    Same,
}

impl Teams {
    /// The data folder.
    pub(super) fn data(&self) -> PathBuf {
        self.root.parent().unwrap_or(&self.root).to_path_buf()
    }

    fn pin_of(&self, base: &str) -> Option<(String, Pin)> {
        let origin = escouade_cert::verify::origin_of(base)?;
        let pin = servertrust::pins(&self.data()).get(&origin)?;
        Some((origin, pin))
    }

    /// Whether `base`'s server presents a certificate its pin refuses, unsigned by the old one.
    pub(super) async fn refused_now(&self, base: &str) -> Result<bool, String> {
        if self.pin_of(base).is_none() {
            return Ok(false);
        }
        let settings = (self.settings)();
        match servertrust::reach_why(&settings, &self.data(), base).await {
            Err(ReachError::Refused(Refusal::ChangedUnsigned { .. })) => Ok(true),
            Err(ReachError::Refused(r)) => Err(servertrust::said(&r)),
            Err(ReachError::Net(_)) | Ok(_) => Ok(false),
        }
    }

    /// A reading of the team `id` failed on the network: whether the server's certificate is why, and whether an
    /// administrator of the team vouched for the new one. The team is not held while the server is asked.
    pub(super) async fn follow_passage(&self, id: &str) -> Passage {
        let Ok(known) = self.known(id) else {
            return Passage::Same;
        };
        if servertrust::doubts(&self.data(), &known.base) {
            return Passage::Refused(servertrust::said(&Refusal::PinsUnreadable {
                host: known.host,
            }));
        }
        let Some((origin, pin)) = self.pin_of(&known.base) else {
            return Passage::Same;
        };
        match self.refused_now(&known.base).await {
            Ok(true) => {}
            Ok(false) => {
                let now = self.pin_of(&known.base).map(|(_, p)| p.fingerprint);
                return match now {
                    Some(f) if f == pin.fingerprint => Passage::Same,
                    _ => Passage::Followed,
                };
            }
            Err(said) => return Passage::Refused(said),
        }
        match self.vouched(id, &known.base, &pin).await {
            Ok(Some(new)) => {
                if let Err(e) = servertrust::pins(&self.data()).set(&origin, Some(new)) {
                    return Passage::Refused(e.to_string());
                }
                log::info!("teams: {origin} has a new certificate, signed by an administrator");
                self.changed_certs.lock().remove(&known.host);
                return Passage::Followed;
            }
            Ok(None) => {}
            Err(e) => {
                log::info!("teams: the certificate an administrator vouches for not read: {e}")
            }
        }
        self.changed_certs.lock().insert(known.host.clone());
        Passage::Refused(servertrust::said(&Refusal::ChangedUnsigned {
            host: known.host,
        }))
    }

    /// The pin of the certificate `base` presents now, if an administrator of the team `id` signed it since `pin`.
    async fn vouched(&self, id: &str, base: &str, pin: &Pin) -> Result<Option<Pin>, String> {
        let settings = (self.settings)();
        let Some(own) = servertrust::presented(&settings, base).await? else {
            return Ok(None);
        };
        if own.kind != pin.kind {
            return Ok(None);
        }
        // Trusting nothing, carrying nothing secret: the id of the team alone.
        let seen = servertrust::client_seen(&settings, base, &own)?;
        let transport = over(&settings, base, seen)?;
        let given = server::passages(&transport, &super::hex_id(id)?)
            .await
            .map_err(|e| e.to_string())?;
        let presented = Presented {
            server: own.server.0,
            fingerprint: own.fingerprint.0,
        };
        let held = self.team(id)?;
        let t = held.lock().await;
        let named = t
            .server_cert_in(&given, &presented, pin.since)
            .map_err(|e| say(&e))?;
        Ok(named.then(|| Pin {
            fingerprint: own.fingerprint,
            server: own.server,
            kind: own.kind,
            since: now(),
        }))
    }

    /// An administrator's device says to its team the certificate it pins and speaks to, when it is another than the last
    /// one said: the devices a server installed again keeps away follow it. Once per certificate, team and launch.
    pub(super) async fn say_certificate(&self, id: &str, t: &Team) {
        let Some((_, pin)) = self.known(id).ok().and_then(|k| self.pin_of(&k.base)) else {
            return;
        };
        let key = pin.fingerprint.0;
        if self.said_certs.lock().get(id) == Some(&key) || !t.is_admin().unwrap_or(false) {
            return;
        }
        let presented = Presented {
            server: pin.server.0,
            fingerprint: key,
        };
        match server::publish_cert(t, &presented, now()).await {
            // A server of before MT-10 has nowhere to keep it.
            Ok(_) | Err(TeamError::Client(ClientError::NotServed)) => {
                self.said_certs.lock().insert(id.to_string(), key);
            }
            Err(e) => log::info!("teams: the server's certificate not said: {}", say(&e)),
        }
    }

    /// The new certificate of a server installed again, proved by what its log says (the fingerprint, or the claim line):
    /// pinned in place of the old one. The old pin stays when the proof does not hold. Its teams are then read, and an
    /// administrator's device says the certificate to each. The same gesture proves a server again once the file of the
    /// pins was lost (ESC-909), nothing pasted for a public certificate.
    pub async fn reprove(&self, server: &str, pasted: &str) -> Result<(), String> {
        let (base, host) = self.base_for(server)?;
        let settings = (self.settings)();
        if servertrust::doubts(&self.data(), &base) {
            servertrust::prove_again(&settings, &self.data(), &base, Some(pasted)).await?;
        } else {
            let pin = servertrust::prove_apart(&settings, &base, pasted).await?;
            let origin = escouade_cert::verify::origin_of(&base)
                .ok_or_else(|| servertrust::said(&Refusal::Http))?;
            if pin.kind != escouade_cert::Kind::Team {
                return Err(servertrust::kind_changed(servertrust::ServerKind::Run));
            }
            servertrust::pins(&self.data())
                .set(&origin, Some(pin))
                .map_err(|e| e.to_string())?;
        }
        self.changed_certs.lock().remove(&host);
        let ids: Vec<String> = self
            .known
            .lock()
            .iter()
            .filter(|k| k.host.eq_ignore_ascii_case(&host) && k.alarm.is_none())
            .map(|k| k.id.clone())
            .collect();
        for id in ids {
            let _ = self.sync(&id).await;
        }
        self.read_managed(true).await;
        (self.changed)();
        Ok(())
    }
}

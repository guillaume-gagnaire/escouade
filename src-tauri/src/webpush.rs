//! The notifications of the phone's PWA by Web Push (ESC-6, `docs/REMOTE.md`, « Les notifications de la PWA »): the
//! server sends them itself, without a relay of Escouade, to the push service of the phone's browser (Google's,
//! Mozilla's, Apple's), which sees only a wake-up it cannot read.
//!
//! - **The subscription** (`push_web_subscribe`, a phone's command): the endpoint the browser's push service gave, and
//!   the browser's keys (`p256dh`, `auth`), kept beside the device's token as the app of the stores' registration
//!   (`devices::push_entry`, in the keychain or the server's file of secrets): one per device, forgotten with it at its
//!   revocation. Only a browser's device (BC-2) subscribes, never the window nor a device of a token.
//! - **The known services alone** ([`known_service`]): `https` on its own port, to a host of Google (FCM), Mozilla
//!   (autopush) or Apple (Web Push of Safari); never an address the page would choose (no SSRF: no other host, no IP,
//!   no port, no redirect followed).
//! - **The sending** (RFC 8030): the text encrypted for the browser alone (RFC 8291, `aes128gcm`, [`encrypt`]), the
//!   server known by its VAPID key (RFC 8292, [`Vapid`]); a subscription the service says gone (404, 410) is erased.
//! - **The text** ([`Notice`]): M5 of `docs/MOBILE.md`, as the app of the stores: what waits (« Un agent attend ta
//!   réponse »), the project and the agent, never the text of a question, of a command, a path or a secret; nothing but
//!   « Un agent attend » under `servers.contentlessNotifications`. The browser decrypts it; the push service never can.
//! - **The VAPID key**: made at the server's first start ([`Vapid::ensure`]), kept as its other secrets
//!   (`remote-vapid-key`), never written in the log (its `Debug` says its public half alone).

use crate::integrations::secrets::{keep_secret, SecretStore};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use serde::{Deserialize, Serialize};

/// The keychain's entry of the server's VAPID key (its private scalar, base64url).
pub const VAPID_ENTRY: &str = "remote-vapid-key";

/// Who the push services may reach about this server (RFC 8292 `sub`): Apple refuses a JWT without one. The project's
/// site, never the user's address.
pub const SUBJECT: &str = "https://escouade.dev";

/// The record size of the encrypted body (RFC 8188): one record holds every notice.
pub const RECORD_SIZE: u32 = 4096;

/// The longest text sent: under the 4 096 bytes every push service takes, header and tag included.
pub const MAX_PLAIN: usize = 3000;

/// The longest endpoint taken.
pub const MAX_ENDPOINT: usize = 2048;

/// How long a push service keeps a notice for a phone out of reach.
pub const TTL_SECONDS: u32 = 24 * 3600;

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

/// base64url, with or without its padding (browsers give it without; some libraries with).
fn unb64(text: &str) -> Result<Vec<u8>> {
    b64()
        .decode(text.trim().trim_end_matches('='))
        .map_err(|e| anyhow!("base64url: {e}"))
}

// ---------- the known push services ----------

/// The hosts of the push services the server sends to: exact, or (starting with a dot) a suffix.
pub const KNOWN_HOSTS: &[&str] = &[
    // Google: Chrome, Edge and Samsung Internet under Android, Chrome elsewhere.
    "fcm.googleapis.com",
    // Mozilla: Firefox.
    "updates.push.services.mozilla.com",
    // Apple: Safari and the PWA installed under iOS 16.4 and later (web.push.apple.com).
    ".push.apple.com",
];

/// Whether `endpoint` is a known push service's: `https`, its default port, no user nor password, a host of
/// [`KNOWN_HOSTS`] (a name, never an IP). Anything else is refused before any request.
pub fn known_service(endpoint: &reqwest::Url) -> bool {
    if endpoint.scheme() != "https"
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.port().is_some_and(|p| p != 443)
        || endpoint.as_str().len() > MAX_ENDPOINT
    {
        return false;
    }
    // `domain` is none for an IP: an address is never a known service.
    let Some(host) = endpoint.domain() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    KNOWN_HOSTS
        .iter()
        .any(|known| match known.strip_prefix('.') {
            Some(suffix) => {
                host.len() > suffix.len() + 1
                    && host.ends_with(known)
                    && !host[..host.len() - known.len()].is_empty()
            }
            None => host == *known,
        })
}

// ---------- the subscription ----------

/// What the browser's `PushSubscription` gives (`toJSON()`): its endpoint and its keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub endpoint: String,
    /// The browser's public key, P-256 uncompressed (65 bytes), base64url.
    pub p256dh: String,
    /// Its authentication secret (16 bytes), base64url.
    pub auth: String,
}

/// A subscription read and checked: a known service, a point of the curve, 16 bytes of secret.
pub struct Checked {
    pub endpoint: reqwest::Url,
    pub p256dh: [u8; 65],
    pub auth: [u8; 16],
}

impl Subscription {
    /// Checked: refused when its service is not a known one or a key is not what RFC 8291 says.
    pub fn check(&self) -> Result<Checked> {
        let endpoint = reqwest::Url::parse(self.endpoint.trim()).context("the endpoint")?;
        if !known_service(&endpoint) {
            bail!(tr!(
                "Ce service de push n’est pas l’un de ceux que le serveur connaît (Google, Mozilla, Apple).",
                "This push service is not one the server knows (Google, Mozilla, Apple)."
            ));
        }
        let p256dh: [u8; 65] = unb64(&self.p256dh)?
            .try_into()
            .map_err(|_| anyhow!("p256dh: not 65 bytes"))?;
        p256::PublicKey::from_sec1_bytes(&p256dh)
            .map_err(|_| anyhow!("p256dh: not a point of P-256"))?;
        let auth: [u8; 16] = unb64(&self.auth)?
            .try_into()
            .map_err(|_| anyhow!("auth: not 16 bytes"))?;
        Ok(Checked {
            endpoint,
            p256dh,
            auth,
        })
    }
}

/// A subscription as the keychain keeps it, under the device's push entry (`kind`: `web`, apart from the app of the
/// stores' registration of MO-6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    kind: String,
    #[serde(flatten)]
    subscription: Subscription,
    at: i64,
}

const WEB: &str = "web";

/// The Web Push subscription of the device `id`, if it has one.
pub fn subscription_of(store: &dyn SecretStore, id: &str) -> Option<Subscription> {
    let text = store
        .get(&crate::remoteapi::devices::push_entry(id))
        .ok()
        .flatten()?;
    let kept: Kept = serde_json::from_str(&text).ok()?;
    (kept.kind == WEB).then_some(kept.subscription)
}

/// The subscription of the browser's device `id` kept, in place of the one it had (one per device), after its check;
/// the same endpoint forgotten for any other device (one device per subscription: a browser paired again).
pub fn subscribe(
    devices: &crate::remoteapi::devices::Devices,
    store: &dyn SecretStore,
    id: &str,
    subscription: Subscription,
) -> Result<()> {
    let Some(device) = devices.browser(id) else {
        bail!(tr!(
            "Seul l’appareil d’un navigateur s’abonne aux notifications Web Push.",
            "Only a browser's device subscribes to Web Push notifications."
        ));
    };
    subscription.check()?;
    for other in devices.list() {
        if other.id != device.id
            && subscription_of(store, &other.id)
                .is_some_and(|s| s.endpoint == subscription.endpoint)
        {
            let _ = store.delete(&crate::remoteapi::devices::push_entry(&other.id));
        }
    }
    let kept = Kept {
        kind: WEB.into(),
        subscription,
        at: crate::model::now_ms(),
    };
    keep_secret(
        store,
        &crate::remoteapi::devices::push_entry(&device.id),
        &serde_json::to_string(&kept)?,
    )
    .context("the subscription not kept")
}

/// The Web Push subscription of the device `id` forgotten (« Couper les notifications »); the app of the stores'
/// registration, should one be there, is left.
pub fn unsubscribe(store: &dyn SecretStore, id: &str) -> Result<bool> {
    if subscription_of(store, id).is_none() {
        return Ok(false);
    }
    store.delete(&crate::remoteapi::devices::push_entry(id))?;
    Ok(true)
}

// ---------- VAPID (RFC 8292) ----------

/// The server's VAPID key: ECDSA P-256, made once, kept as its other secrets.
pub struct Vapid {
    secret: p256::SecretKey,
    public: [u8; 65],
}

impl std::fmt::Debug for Vapid {
    /// Its public half alone: the private key is never written anywhere but in its store.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vapid({})", self.public_key())
    }
}

impl Vapid {
    /// The key of the private scalar `bytes` (32 bytes).
    pub fn from_private(bytes: &[u8]) -> Result<Self> {
        let secret =
            p256::SecretKey::from_slice(bytes).map_err(|_| anyhow!("not a P-256 private key"))?;
        let public: [u8; 65] = secret
            .public_key()
            .to_encoded_point(false)
            .as_bytes()
            .try_into()
            .map_err(|_| anyhow!("the public key is not 65 bytes"))?;
        Ok(Self { secret, public })
    }

    /// A new key, from the system's random generator.
    pub fn generate() -> Result<Self> {
        loop {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes).map_err(|e| anyhow!("random: {e}"))?;
            if let Ok(key) = Self::from_private(&bytes) {
                return Ok(key);
            }
        }
    }

    /// The key kept in `store`, if there is one.
    pub fn load(store: &dyn SecretStore) -> Result<Option<Self>> {
        match store.get(VAPID_ENTRY)? {
            Some(text) if !text.is_empty() => Self::from_private(&unb64(&text)?).map(Some),
            _ => Ok(None),
        }
    }

    /// The key kept in `store`, made and kept the first time.
    pub fn ensure(store: &dyn SecretStore) -> Result<Self> {
        if let Some(key) = Self::load(store)? {
            return Ok(key);
        }
        let key = Self::generate()?;
        keep_secret(store, VAPID_ENTRY, &b64().encode(key.secret.to_bytes()))
            .context("the VAPID key not kept")?;
        Ok(key)
    }

    /// Its public key as the browser's `applicationServerKey` takes it: uncompressed, base64url.
    pub fn public_key(&self) -> String {
        b64().encode(self.public)
    }

    /// The signed JWT (ES256) for the push service of `endpoint`, valid until `exp` (seconds).
    pub fn jwt(&self, endpoint: &reqwest::Url, exp: i64) -> Result<String> {
        let audience = endpoint.origin().ascii_serialization();
        let header = b64().encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = b64().encode(serde_json::to_vec(&serde_json::json!({
            "aud": audience,
            "exp": exp,
            "sub": SUBJECT,
        }))?);
        let signing = format!("{header}.{claims}");
        let rng = ring::rand::SystemRandom::new();
        let pair = ring::signature::EcdsaKeyPair::from_private_key_and_public_key(
            &ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &self.secret.to_bytes(),
            &self.public,
            &rng,
        )
        .map_err(|_| anyhow!("the VAPID key refused"))?;
        let signature = pair
            .sign(&rng, signing.as_bytes())
            .map_err(|_| anyhow!("the VAPID signature failed"))?;
        Ok(format!("{signing}.{}", b64().encode(signature.as_ref())))
    }

    /// The `Authorization` header of RFC 8292 for `endpoint`, valid 12 hours from `now` (seconds).
    pub fn authorization(&self, endpoint: &reqwest::Url, now: i64) -> Result<String> {
        Ok(format!(
            "vapid t={}, k={}",
            self.jwt(endpoint, now + 12 * 3600)?,
            self.public_key()
        ))
    }
}

// ---------- the encryption (RFC 8291, aes128gcm of RFC 8188) ----------

struct Len(usize);

impl ring::hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

fn hkdf(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<()> {
    let prk = ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, salt).extract(ikm);
    let info = [info];
    prk.expand(&info, Len(out.len()))
        .and_then(|okm| okm.fill(out))
        .map_err(|_| anyhow!("HKDF"))
}

/// `plain` encrypted for the browser of the keys `ua_public` and `auth` (RFC 8291), by the ephemeral key `as_secret`
/// and the `salt`: the body of the push, its header (salt, record size, the ephemeral public key) then one record.
pub fn encrypt_with(
    ua_public: &[u8; 65],
    auth: &[u8; 16],
    plain: &[u8],
    as_secret: &p256::SecretKey,
    salt: &[u8; 16],
    record_size: u32,
) -> Result<Vec<u8>> {
    if plain.len() + 1 + 16 > record_size as usize {
        bail!("the notice does not fit in one record");
    }
    let ua = p256::PublicKey::from_sec1_bytes(ua_public)
        .map_err(|_| anyhow!("p256dh: not a point of P-256"))?;
    let as_public = as_secret.public_key().to_encoded_point(false);
    let as_public = as_public.as_bytes();
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua.as_affine());
    // IKM = HKDF(auth, ecdh_secret, "WebPush: info" ‖ 0 ‖ ua_public ‖ as_public, 32).
    let mut key_info = Vec::with_capacity(14 + 130);
    key_info.extend_from_slice(b"WebPush: info\0");
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public);
    let mut ikm = [0u8; 32];
    hkdf(auth, shared.raw_secret_bytes(), &key_info, &mut ikm)?;
    let mut cek = [0u8; 16];
    hkdf(salt, &ikm, b"Content-Encoding: aes128gcm\0", &mut cek)?;
    let mut nonce = [0u8; 12];
    hkdf(salt, &ikm, b"Content-Encoding: nonce\0", &mut nonce)?;
    // One record, the last: the text, then its delimiter 2 (no padding).
    let mut record = Vec::with_capacity(plain.len() + 17);
    record.extend_from_slice(plain);
    record.push(2);
    let key = ring::aead::LessSafeKey::new(
        ring::aead::UnboundKey::new(&ring::aead::AES_128_GCM, &cek)
            .map_err(|_| anyhow!("AES key"))?,
    );
    key.seal_in_place_append_tag(
        ring::aead::Nonce::assume_unique_for_key(nonce),
        ring::aead::Aad::empty(),
        &mut record,
    )
    .map_err(|_| anyhow!("AES-GCM"))?;
    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + record.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&record_size.to_be_bytes());
    body.push(as_public.len() as u8);
    body.extend_from_slice(as_public);
    body.extend_from_slice(&record);
    Ok(body)
}

/// `plain` encrypted for the subscription `to`, by a new ephemeral key and a new salt.
pub fn encrypt(to: &Checked, plain: &[u8]) -> Result<Vec<u8>> {
    let as_secret = Vapid::generate()?.secret;
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| anyhow!("random: {e}"))?;
    encrypt_with(&to.p256dh, &to.auth, plain, &as_secret, &salt, RECORD_SIZE)
}

// ---------- the text ----------

/// What the notification opens once touched: the agent's conversation, or the project's board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "open")]
pub enum Target {
    #[serde(rename_all = "camelCase")]
    Agent {
        project_id: String,
        agent_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Board { project_id: String },
    /// The box « À toi », on the line of this key when there is one (a request to enter a team, MT-6).
    #[serde(rename_all = "camelCase")]
    Inbox {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
}

/// The text of a notification (M5): what waits, the project and the agent; never what was asked nor answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// Its version (1).
    pub v: u8,
    /// `question`, `done`, `error`, `ticket`, `entry` (a request to enter a team).
    pub kind: String,
    pub title: String,
    /// The project and the agent (« Escouade · tests-e2e »), or nothing.
    pub body: String,
    /// What it opens, by ids alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// The only gesture the notification offers, by its label (« Refuser »): a request to enter a team is refused from
    /// the phone, never let in (M7-C). None: it only opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refuse: Option<String>,
    /// When it was sent (ms).
    pub at: i64,
}

/// The notice of an alert of the core (`Core::alert`): `title` is « projet · agent » (or the project's name for a
/// ticket); its `body` (a question's text, an error's) is never taken. None for a code host's news, which stays the
/// computer's. `contentless`: « Un agent attend » and nothing more.
pub fn notice_of(
    kind: crate::agent::NotifyKind,
    title: &str,
    focus: &crate::model::UiEvent,
    contentless: bool,
    lang: crate::i18n::Lang,
) -> Option<Notice> {
    use crate::agent::NotifyKind as K;
    let (kind, said) = match kind {
        K::Question => (
            "question",
            tr_in!(
                lang,
                "Un agent attend ta réponse",
                "An agent waits for your answer"
            ),
        ),
        K::Done => (
            "done",
            tr_in!(
                lang,
                "Un agent a fini son tour",
                "An agent finished its turn"
            ),
        ),
        K::Error => (
            "error",
            tr_in!(
                lang,
                "Un agent s’est arrêté sur une erreur",
                "An agent stopped on an error"
            ),
        ),
        K::Ticket => (
            "ticket",
            tr_in!(
                lang,
                "Un ticket attend ton regard",
                "A ticket waits for you"
            ),
        ),
        _ => return None,
    };
    let target = match focus {
        crate::model::UiEvent::Focus {
            project_id,
            agent_id: Some(agent_id),
        } => Some(Target::Agent {
            project_id: project_id.clone(),
            agent_id: agent_id.clone(),
        }),
        crate::model::UiEvent::Focus { project_id, .. }
        | crate::model::UiEvent::FocusBoard { project_id } => Some(Target::Board {
            project_id: project_id.clone(),
        }),
        _ => None,
    };
    let (title, body) = if contentless {
        (
            tr_in!(lang, "Un agent attend", "An agent waits"),
            String::new(),
        )
    } else {
        (said, title.chars().take(120).collect())
    };
    Some(Notice {
        v: 1,
        kind: kind.into(),
        title,
        body,
        target,
        refuse: None,
        at: crate::model::now_ms(),
    })
}

/// The notice of a request to enter a team by its code (MT-6, M7-C): the team's name, never who asks nor their
/// message. `key` names the line of « À toi » when one request came; « Refuser » is its only gesture.
pub fn entry_notice(
    team: &str,
    key: Option<String>,
    contentless: bool,
    lang: crate::i18n::Lang,
) -> Notice {
    let (title, body) = if contentless {
        (
            tr_in!(lang, "Une demande attend", "A request waits"),
            String::new(),
        )
    } else {
        (
            tr_in!(
                lang,
                "Une demande d’entrée attend",
                "A request to enter waits"
            ),
            team.chars().take(120).collect(),
        )
    };
    Notice {
        v: 1,
        kind: "entry".into(),
        title,
        body,
        refuse: key.is_some().then(|| tr_in!(lang, "Refuser", "Refuse")),
        target: Some(Target::Inbox { key }),
        at: crate::model::now_ms(),
    }
}

// ---------- the sending (RFC 8030) ----------

/// The client of the push services: no redirect followed (an endpoint never leads elsewhere), short timeouts.
pub fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .context("the client of the push services")
}

/// The request of RFC 8030 that pushes `notice` to `to`, signed by `vapid`, at `now` (seconds).
pub fn request(
    client: &reqwest::Client,
    vapid: &Vapid,
    to: &Checked,
    notice: &Notice,
    now: i64,
) -> Result<reqwest::Request> {
    if !known_service(&to.endpoint) {
        bail!("an unknown push service");
    }
    let plain = serde_json::to_vec(notice)?;
    if plain.len() > MAX_PLAIN {
        bail!("the notice is too long");
    }
    let urgency = if notice.kind == "question" {
        "high"
    } else {
        "normal"
    };
    client
        .post(to.endpoint.clone())
        .header("TTL", TTL_SECONDS.to_string())
        .header("Urgency", urgency)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", vapid.authorization(&to.endpoint, now)?)
        .body(encrypt(to, &plain)?)
        .build()
        .context("the push request")
}

/// What became of one sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Delivered,
    /// The service says the subscription is no more (404, 410): it was erased.
    Gone,
    Failed,
}

/// `notice` pushed to every browser's device that subscribed: those the service says gone erased. Their endpoints are
/// never logged (they are the device's address at its push service).
pub async fn send_all(
    devices: &crate::remoteapi::devices::Devices,
    store: &dyn SecretStore,
    notice: &Notice,
) -> Vec<(String, Sent)> {
    let subscribed: Vec<(String, Subscription)> = devices
        .list()
        .into_iter()
        .filter(|d| d.browser.is_some())
        .filter_map(|d| subscription_of(store, &d.id).map(|s| (d.id, s)))
        .collect();
    if subscribed.is_empty() {
        return Vec::new();
    }
    let vapid = match Vapid::ensure(store) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("Web Push: no VAPID key: {e:#}");
            return Vec::new();
        }
    };
    let Ok(client) = client() else {
        return Vec::new();
    };
    let now = crate::model::now_ms() / 1000;
    let mut out = Vec::new();
    for (id, subscription) in subscribed {
        let sent = match subscription.check() {
            // A subscription kept before the list of the services changed: forgotten, never sent to.
            Err(_) => {
                let _ = store.delete(&crate::remoteapi::devices::push_entry(&id));
                Sent::Gone
            }
            Ok(to) => match request(&client, &vapid, &to, notice, now) {
                Err(e) => {
                    log::warn!("Web Push: device {id}: {e:#}");
                    Sent::Failed
                }
                Ok(req) => match client.execute(req).await {
                    Ok(answer) if answer.status().is_success() => Sent::Delivered,
                    Ok(answer) if matches!(answer.status().as_u16(), 404 | 410) => {
                        let _ = store.delete(&crate::remoteapi::devices::push_entry(&id));
                        log::info!("Web Push: device {id}: its subscription is gone, erased");
                        Sent::Gone
                    }
                    Ok(answer) => {
                        log::warn!(
                            "Web Push: device {id}: the push service answered {}",
                            answer.status()
                        );
                        Sent::Failed
                    }
                    Err(e) => {
                        log::warn!("Web Push: device {id}: {}", e.without_url());
                        Sent::Failed
                    }
                },
            },
        };
        out.push((id, sent));
    }
    out
}

impl crate::core::Core {
    /// An alert of the core pushed to the phones' PWAs that subscribed (ESC-6), in the background; nothing when none
    /// did (no key made, no request).
    pub(crate) fn web_push(
        self: &std::sync::Arc<Self>,
        kind: crate::agent::NotifyKind,
        title: &str,
        focus: &crate::model::UiEvent,
    ) {
        self.web_push_notice(|contentless| {
            notice_of(kind, title, focus, contentless, crate::i18n::ui())
        });
    }

    /// The requests to enter a team (MT-6), pushed the same way.
    pub(crate) fn web_push_entry(self: &std::sync::Arc<Self>, team: &str, key: Option<String>) {
        self.web_push_notice(|contentless| {
            Some(entry_notice(team, key, contentless, crate::i18n::ui()))
        });
    }

    fn web_push_notice(self: &std::sync::Arc<Self>, notice: impl FnOnce(bool) -> Option<Notice>) {
        // The alert's path reads the devices' file alone, and the keychain for a browser's device only (never every
        // device's token): a computer with phones of the stores paired pays nothing here.
        let any = crate::remoteapi::devices::browser_ids(&self.data)
            .iter()
            .any(|id| subscription_of(&*self.secrets, id).is_some());
        if !any {
            return;
        }
        let contentless = self.locks.read().value(crate::locks::CONTENTLESS)
            == Some(&serde_json::Value::Bool(true));
        let Some(notice) = notice(contentless) else {
            return;
        };
        let store = self.secrets.clone();
        let data = self.data.clone();
        tauri::async_runtime::spawn(async move {
            let devices = crate::remoteapi::devices::Devices::load(&data, store.clone());
            send_all(&devices, &*store, &notice).await;
        });
    }
}

//! Authentication by a signed challenge (`docs/TEAM-SERVER.md` §2.6): the server gives a challenge, the device signs
//! it with its Ed25519 key, the server gives a short session token. No password anywhere.
//!
//! What the device signs: `AUTH_LABEL ‖ device id (16 bytes) ‖ challenge (32 bytes)`. A challenge serves once, for
//! `challenge_ttl`; a session lasts `session_ttl`, then the device signs a new challenge. A restart only asks the
//! devices to sign again.
//!
//! **A challenge is not kept** ([`Challenges`]): it carries its time, a random part, and their MAC with the device's id
//! under a key of this process. So asking one costs the server nothing and takes nothing from anyone: anybody may ask
//! one in the name of a device whose id they know, and that device still signs in. The server keeps the challenges that
//! served, until their time is over, at most `SERVED_PER_DEVICE` by device: only the device's own signature puts one
//! there, and its bound reached stops that device alone.
//!
//! **One session per device for the whole server** (protocol 2, `docs/TEAM-MULTI.md` §3.1): the session says no team;
//! each route of a team checks the device's membership of it at each call ([`Authed`]), and answers 404 to a device
//! outside it.
//!
//! **The sessions are bounded** (SR2-06): `SESSIONS_PER_DEVICE` open by device (a new one takes the place of its
//! oldest), `MAX_SESSIONS` on the server.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Instant;

use axum::extract::{FromRequestParts, RawPathParams};
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use ed25519_dalek::{Signature, VerifyingKey};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::db::{AccountDevice, Device, Role};
use crate::metrics::Metrics;
use crate::transport::budget::Charge;
use crate::transport::{rate, Problem};
use crate::util::{random, token_hash, Id};
use crate::Shared;

pub const AUTH_LABEL: &[u8] = b"escouade-team-server/auth/v1\0";

/// What the MAC of a challenge covers first: this key signs nothing else.
const CHALLENGE_LABEL: &[u8] = b"escouade-team-server/challenge/v1\0";
/// In a challenge: its time (8 bytes), its random part (8), their MAC (the first 16 of HMAC-SHA-256).
const CHALLENGE_SAID: usize = 16;
/// At most so many sessions open in memory; past it, the expired ones go, then new ones wait.
const MAX_SESSIONS: usize = 100_000;
/// The challenges of one device that served and whose time is not over (24 bytes each): past it, this device waits. Far
/// above what a device does, which signs in every `session_ttl`.
pub const SERVED_PER_DEVICE: usize = 128;
/// The sessions of one device open at once: a new one takes the place of its oldest.
pub const SESSIONS_PER_DEVICE: usize = 8;

/// What a device signs to open a session.
pub fn signed_message(device: &Id, challenge: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(AUTH_LABEL.len() + 48);
    out.extend_from_slice(AUTH_LABEL);
    out.extend_from_slice(device);
    out.extend_from_slice(challenge);
    out
}

#[derive(Clone, Copy, Debug)]
struct Session {
    device: Id,
    expires: Instant,
}

/// Keys kept by an owner (a device) in the order they came, so that the oldest goes first.
fn forget<K: PartialEq>(owners: &mut HashMap<Id, VecDeque<K>>, owner: &Id, key: &K) {
    if let Some(q) = owners.get_mut(owner) {
        q.retain(|k| k != key);
        if q.is_empty() {
            owners.remove(owner);
        }
    }
}

/// The challenges, made and checked without being kept; those that served, kept until their time is over.
struct Challenges {
    /// Drawn at the start: a challenge of another start is worth nothing, so none serves again after a restart.
    key: [u8; 32],
    start: Instant,
    /// What the times are counted from: random, so that a challenge does not say since when the server runs.
    offset: u64,
    served: Mutex<HashMap<Id, Vec<Served>>>,
}

#[derive(Clone, Copy, Debug)]
struct Served {
    said: [u8; CHALLENGE_SAID],
    expires: u64,
}

impl Default for Challenges {
    fn default() -> Self {
        Challenges {
            key: random(),
            start: Instant::now(),
            offset: u32::from_be_bytes(random()).into(),
            served: Mutex::default(),
        }
    }
}

impl Challenges {
    /// An instant of this process, in milliseconds.
    fn time(&self, at: Instant) -> u64 {
        self.offset + at.saturating_duration_since(self.start).as_millis() as u64
    }

    fn mac(&self, device: &Id, said: &[u8]) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC takes any key");
        mac.update(CHALLENGE_LABEL);
        mac.update(device);
        mac.update(said);
        mac
    }

    fn make(&self, device: &Id, expires: Instant) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[..8].copy_from_slice(&self.time(expires).to_be_bytes());
        out[8..CHALLENGE_SAID].copy_from_slice(&random::<8>());
        let mac = self
            .mac(device, &out[..CHALLENGE_SAID])
            .finalize()
            .into_bytes();
        out[CHALLENGE_SAID..].copy_from_slice(&mac[..32 - CHALLENGE_SAID]);
        out
    }

    /// What a challenge says, if this process made it for `device` and its time is not over at `now`.
    fn read(&self, device: &Id, challenge: &[u8; 32], now: Instant) -> Option<Served> {
        let (said, mac) = challenge.split_at(CHALLENGE_SAID);
        self.mac(device, said).verify_truncated_left(mac).ok()?;
        let expires = u64::from_be_bytes(said[..8].try_into().ok()?);
        (expires > self.time(now)).then(|| Served {
            said: said.try_into().expect("its length"),
            expires,
        })
    }

    fn sweep(&self, now: Instant) {
        let now = self.time(now);
        let mut served = self.served.lock().unwrap_or_else(|e| e.into_inner());
        served.retain(|_, of| {
            of.retain(|c| c.expires > now);
            !of.is_empty()
        });
    }
}

/// The sessions open, by the hash of their token, with those of each device in order.
#[derive(Default)]
struct Open {
    by_token: HashMap<[u8; 32], Session>,
    by_device: HashMap<Id, VecDeque<[u8; 32]>>,
}

impl Open {
    fn remove(&mut self, hash: &[u8; 32]) -> Option<Session> {
        let s = self.by_token.remove(hash)?;
        forget(&mut self.by_device, &s.device, hash);
        Some(s)
    }

    fn sweep(&mut self, now: Instant) {
        let gone: Vec<[u8; 32]> = self
            .by_token
            .iter()
            .filter(|(_, s)| s.expires <= now)
            .map(|(h, _)| *h)
            .collect();
        for h in gone {
            self.remove(&h);
        }
    }
}

#[derive(Default)]
pub struct Sessions {
    challenges: Challenges,
    sessions: Mutex<Open>,
}

fn full() -> Problem {
    Problem::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "too many sign-ins at once: try again",
    )
}

impl Sessions {
    /// A new challenge for `device`, good until `expires`. Nothing of it is kept.
    pub fn challenge(&self, device: &Id, expires: Instant) -> [u8; 32] {
        self.challenges.make(device, expires)
    }

    /// Whether `challenge` was given to `device` by this process and its time is not over. The signature is checked
    /// next, then [`Sessions::serve`] spends it.
    pub fn is_challenge_of(&self, device: &Id, challenge: &[u8; 32]) -> bool {
        self.challenges
            .read(device, challenge, Instant::now())
            .is_some()
    }

    /// Spends a challenge **that `device` signed**: false when it served already, or is none of its own. A device
    /// with `SERVED_PER_DEVICE` spent within their time waits (503 `busy`), and no other does.
    pub fn serve(&self, device: &Id, challenge: &[u8; 32]) -> Result<bool, Problem> {
        let now = Instant::now();
        let Some(c) = self.challenges.read(device, challenge, now) else {
            return Ok(false);
        };
        let at = self.challenges.time(now);
        let mut served = self
            .challenges
            .served
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let of = served.entry(*device).or_default();
        of.retain(|s| s.expires > at);
        if of.iter().any(|s| s.said == c.said) {
            return Ok(false);
        }
        if of.len() >= SERVED_PER_DEVICE {
            return Err(full());
        }
        of.push(c);
        Ok(true)
    }

    /// A new session for `device`: its oldest closes when it has `SESSIONS_PER_DEVICE` open.
    pub fn open(&self, device: Id, expires: Instant) -> Result<String, Problem> {
        let token = crate::util::new_token();
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        while let Some(oldest) = map
            .by_device
            .get(&device)
            .filter(|q| q.len() >= SESSIONS_PER_DEVICE)
            .and_then(|q| q.front().copied())
        {
            map.remove(&oldest);
        }
        if map.by_token.len() >= MAX_SESSIONS {
            map.sweep(Instant::now());
            if map.by_token.len() >= MAX_SESSIONS {
                return Err(full());
            }
        }
        let hash = token_hash(&token);
        map.by_token.insert(hash, Session { device, expires });
        map.by_device.entry(device).or_default().push_back(hash);
        Ok(token)
    }

    fn session(&self, token: &str) -> Option<Session> {
        let hash = token_hash(token);
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        match map.by_token.get(&hash) {
            Some(s) if s.expires > Instant::now() => Some(*s),
            Some(_) => {
                map.remove(&hash);
                None
            }
            None => None,
        }
    }

    /// Closes every session of a device (it is revoked).
    pub fn close_device(&self, device: &Id) {
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        for hash in map.by_device.remove(device).unwrap_or_default() {
            map.by_token.remove(&hash);
        }
    }

    pub fn sweep(&self) {
        let now = Instant::now();
        self.challenges.sweep(now);
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sweep(now);
    }
}

/// Checks a device's signature of a challenge.
pub fn verify(public_key: &[u8; 32], device: &Id, challenge: &[u8; 32], signature: &[u8]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(public_key) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(signature) else {
        return false;
    };
    key.verify_strict(&signed_message(device, challenge), &signature)
        .is_ok()
}

/// A request of a signed-in device, for the whole server (protocol 2: one session per device, whatever its teams): its
/// session is valid, the device is not revoked, its rate is not exceeded. The routes outside a team take it (`/v2/me`,
/// `/v2/live`).
#[derive(Clone, Debug)]
pub struct Signed {
    pub device: AccountDevice,
    pub expires: Instant,
    /// The client's address, whole: for the audit (AU-2), which `--audit-ip` cuts.
    pub ip: Option<std::net::IpAddr>,
}

impl FromRequestParts<Shared> for Signed {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, Self::Rejection> {
        let refuse = || {
            Metrics::inc(&app.metrics.auth_failures);
            Problem::unauthorized()
        };
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(refuse)?;
        let session = app.sessions.session(token).ok_or_else(refuse)?;
        let device = app
            .store
            .device(session.device)
            .await
            .map_err(|_| Problem::internal())?
            .filter(|d| d.may_sign_in(crate::util::now()))
            .ok_or_else(refuse)?;
        if let Some(who) = parts.extensions.get::<std::sync::Arc<crate::Who>>() {
            *who.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((None, device.id));
        }
        // The rate before the team (ESC-859): a device that knocks at teams not its own is bounded as any other.
        if let Err(wait) = app.device_rate.take(&device.id) {
            Metrics::inc(&app.metrics.rate_limited);
            return Err(rate::refused(wait));
        }
        if device.pending_until.is_some() && !waiting_may(parts) {
            Metrics::inc(&app.metrics.refused_access);
            return Err(Problem::new(
                axum::http::StatusCode::FORBIDDEN,
                "pending",
                "this device waits for its words to be compared on the one that adds it: it has no right until then",
            ));
        }
        Ok(Signed {
            ip: crate::client_ip(app, parts),
            device,
            expires: session.expires,
        })
    }
}

/// What a device that waits for its admission into its account may do (ESC-909): read its own line of the account, and
/// leave its request to enter in its team's stream ([`Authed::waiting`]: nothing else there). **Every other route
/// refuses it**, one added later too: the list is of what is open.
const WAITING_MAY: &[(&str, &str)] = &[("GET", "/v2/me"), ("POST", "/v2/teams/{team}/stream")];

fn waiting_may(parts: &Parts) -> bool {
    parts
        .extensions
        .get::<axum::extract::MatchedPath>()
        .is_some_and(|route| WAITING_MAY.contains(&(parts.method.as_str(), route.as_str())))
}

/// A session when one is given (`Authorization`), none otherwise: the enrolment, where a device signed in joins a team
/// with its own account. A session given and refused is refused.
impl axum::extract::OptionalFromRequestParts<Shared> for Signed {
    type Rejection = Problem;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &Shared,
    ) -> Result<Option<Self>, Self::Rejection> {
        if !parts.headers.contains_key(header::AUTHORIZATION) {
            return Ok(None);
        }
        <Signed as FromRequestParts<Shared>>::from_request_parts(parts, app)
            .await
            .map(Some)
    }
}

/// The team a route names (`/v2/teams/{team}/…`), as its path says it.
async fn team_of(parts: &mut Parts, app: &Shared) -> Option<Id> {
    let params = RawPathParams::from_request_parts(parts, app).await.ok()?;
    params
        .iter()
        .find(|(k, _)| *k == "team")
        .and_then(|(_, v)| crate::util::id_from_hex(v))
}

/// A request of a member of the team its route names (`/v2/teams/{team}/…`, `docs/TEAM-MULTI.md` §8.1): signed in
/// ([`Signed`]), and its membership of that team checked at each call, not revoked. A device that is no member of the
/// team, or a team that does not exist, is answered 404 alike: the server never says a team exists to a device outside
/// it. `device` is the device as a member of that team: its role is its role there.
#[derive(Clone, Debug)]
pub struct Authed {
    pub device: Device,
    /// The account the device belongs to.
    pub account: Id,
    /// The device waits for its admission into its account (ESC-909): it writes its request to enter, and nothing else.
    pub waiting: bool,
    pub expires: Instant,
    /// The client's address, whole: for the audit (AU-2), which `--audit-ip` cuts.
    pub ip: Option<std::net::IpAddr>,
    /// The room its body takes in the team's share of the memory (`body::read`), kept as long as the request is handled.
    pub charge: Charge,
}

impl Authed {
    /// Who the audit says did it.
    pub fn by(&self) -> crate::audit::By {
        crate::audit::By {
            team: self.device.team,
            device: self.device.id,
            ip: self.ip,
        }
    }

    pub fn is_admin(&self) -> bool {
        self.device.role == Role::Admin
    }

    /// A machine of the team (OE-1): never on an administrator's route, nor on the team's own streams.
    pub fn is_service(&self) -> bool {
        self.device.role == Role::Service
    }
}

impl FromRequestParts<Shared> for Authed {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, Self::Rejection> {
        let signed = Signed::from_request_parts(parts, app).await?;
        let outside = || {
            Metrics::inc(&app.metrics.refused_access);
            Problem::not_found()
        };
        let team = team_of(parts, app).await.ok_or_else(outside)?;
        let device = app
            .store
            .member(team, signed.device.id)
            .await
            .map_err(|_| Problem::internal())?
            .filter(|m| m.revoked_at.is_none())
            .ok_or_else(outside)?;
        // A team the server's owner or an operator suspended (MT-2): told to its members alone, after the membership.
        if app.server.is_suspended(&team) {
            return Err(Problem::new(
                axum::http::StatusCode::FORBIDDEN,
                "suspended",
                "this team is suspended by the server's operator",
            ));
        }
        if let Some(who) = parts.extensions.get::<std::sync::Arc<crate::Who>>() {
            *who.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((Some(team), device.id));
        }
        let charge = Charge::new(app.budget.clone(), team);
        parts.extensions.insert(charge.clone());
        Ok(Authed {
            device,
            account: signed.device.account,
            waiting: signed.device.pending_until.is_some(),
            expires: signed.expires,
            ip: signed.ip,
            charge,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn id(n: usize) -> Id {
        let mut id = [0u8; 16];
        id[..8].copy_from_slice(&(n as u64).to_be_bytes());
        id
    }

    /// At most `MAX_SESSIONS` sessions stay in memory (TS-18): past it, those whose time is over make room, and when
    /// none is, a new one is refused (503 `busy`) rather than kept.
    #[test]
    fn the_sessions_open_are_bounded() {
        let later = Instant::now() + Duration::from_secs(60);
        let s = Sessions::default();
        for n in 0..MAX_SESSIONS {
            s.open(id(n), later).unwrap();
        }
        let d = id(MAX_SESSIONS);
        assert_eq!(s.open(d, later).unwrap_err().error, "busy");
        // Their time over, they make room.
        let s = Sessions::default();
        let now = Instant::now();
        for n in 0..MAX_SESSIONS {
            s.open(id(n), now).unwrap();
        }
        assert!(s.open(d, later).is_ok());
    }

    /// A challenge serves once, until its time, for its device, in the process that made it.
    #[test]
    fn a_challenge_serves_its_device_once_until_its_time() {
        let now = Instant::now();
        let later = now + Duration::from_secs(60);
        let (s, other) = (Sessions::default(), Sessions::default());
        let (d, e) = (id(1), id(2));
        let c = s.challenge(&d, later);
        assert!(s.is_challenge_of(&d, &c));
        // Another device, another start of the server, a byte changed (its time, its random part, its MAC).
        for (sessions, device, challenge) in
            [(&s, &e, c), (&other, &d, c)]
                .into_iter()
                .chain([0, 7, 8, 15, 16, 31].map(|i| {
                    let mut changed = c;
                    changed[i] ^= 1;
                    (&s, &d, changed)
                }))
        {
            assert!(!sessions.is_challenge_of(device, &challenge));
            assert!(!sessions.serve(device, &challenge).unwrap());
        }
        assert!(s.serve(&d, &c).unwrap());
        assert!(!s.serve(&d, &c).unwrap(), "once");
        // Its time: good just before, over at it.
        let long = Duration::from_secs(60);
        assert!(s.challenges.read(&d, &c, later - long / 2).is_some());
        assert!(s.challenges.read(&d, &c, later + long).is_none());
        assert!(!s.is_challenge_of(&d, &s.challenge(&d, now)));
    }

    /// Asked without end, the challenges take no memory and no one's place: the first still serves.
    #[test]
    fn the_challenges_asked_are_not_kept() {
        let later = Instant::now() + Duration::from_secs(60);
        let s = Sessions::default();
        let d = id(1);
        let first = s.challenge(&d, later);
        for _ in 0..10_000 {
            assert!(!s.serve(&id(2), &s.challenge(&d, later)).unwrap());
        }
        assert!(s.challenges.served.lock().unwrap().is_empty());
        assert!(s.serve(&d, &first).unwrap());
    }

    /// A device spends `SERVED_PER_DEVICE` challenges within their time, then waits, alone; their time over, they are
    /// forgotten.
    #[test]
    fn the_challenges_served_are_bounded_by_device() {
        let later = Instant::now() + Duration::from_secs(60);
        let s = Sessions::default();
        let (d, e) = (id(1), id(2));
        let spent: Vec<_> = (0..SERVED_PER_DEVICE)
            .map(|_| s.challenge(&d, later))
            .collect();
        for c in &spent {
            assert!(s.serve(&d, c).unwrap());
        }
        let next = s.challenge(&d, later);
        assert_eq!(s.serve(&d, &next).unwrap_err().error, "busy");
        assert!(!s.serve(&d, &spent[0]).unwrap(), "still known as spent");
        assert!(s.serve(&e, &s.challenge(&e, later)).unwrap());
        s.challenges.sweep(later + Duration::from_secs(1));
        assert!(s.challenges.served.lock().unwrap().is_empty());
        assert!(s.serve(&d, &next).unwrap());
    }

    /// A device holds `SESSIONS_PER_DEVICE` sessions, its newest; revoked, it holds none.
    #[test]
    fn a_device_holds_a_few_sessions() {
        let later = Instant::now() + Duration::from_secs(60);
        let s = Sessions::default();
        let tokens: Vec<_> = (0..SESSIONS_PER_DEVICE + 3)
            .map(|_| s.open(id(1), later).unwrap())
            .collect();
        assert!(s.session(&tokens[0]).is_none());
        assert!(s.session(tokens.last().unwrap()).is_some());
        assert_eq!(
            s.sessions.lock().unwrap().by_token.len(),
            SESSIONS_PER_DEVICE
        );
        s.open(id(2), later).unwrap();
        s.close_device(&id(1));
        let map = s.sessions.lock().unwrap();
        assert_eq!((map.by_token.len(), map.by_device.len()), (1, 1));
    }
}

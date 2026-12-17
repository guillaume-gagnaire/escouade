//! The entry by the team code (MT-6, `docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3 to §7.5).
//!
//! **The newcomer** ([`Team::ask_by_code`]): the card opened with the code (`teamcode::open_card`), its device enters
//! the server (with the account it has there, or one born now), makes its keys of the team and sends its request,
//! bound to the code. It waits ([`Team::hear_answer`]) without reading anything of the team: it is in no group and has
//! no membership. Let in, it checks its Welcome against the card, and says when the server shows another team.
//!
//! **The administrator's device** ([`read`], [`admit`], [`refuse`]): it reads the requests, then the team's stream (the
//! codes kept, « Vérifier chaque arrivée »), and judges each one: its MAC **first**, with the code of its generation;
//! then its KeyPackage, signed, of the very device that asked; then its presentation, sealed for this request and this
//! KeyPackage. One that fails is dropped on the server without anything of it being shown. What holds is given with the
//! name and the message, opened here.
//!
//! **« Vérifier chaque arrivée »**, always for a code that makes administrators: the request is given with three suites of six words, the newcomer's and two drawn
//! here, in an order drawn here; they stay the same while the request waits, and go nowhere. [`admit`] takes the suite
//! the newcomer sent: another refuses the request, and tells the administrators.

use std::collections::BTreeMap;

use ed25519_dalek::SigningKey;
use escouade_team_crypto::{
    codejoin, AdmissionCode, Arrival, Change, CodeAdmission, CodeRequest, Error as CryptoError,
    Intro, MemberId, ObjectId, OpenedCard, Purpose, RequestSecret, Role, TeamCard, TeamCode,
};
use openmls_traits::OpenMlsProvider;
use serde::{Deserialize, Serialize};

use super::{digest, random, Sent, Setup, Team, TEAM_OBJECTS, TRIES};
use crate::client::{open_account, ClientError};
use crate::keychain::ServerKeys;
use crate::teamcode::{self, Context, Judging};
use crate::wire::{self, RequestState, TeamMessage};
use crate::Error;

/// What an administrator's device keeps of the requests between two readings: the suites of each one.
const STATE: &str = "bycode";

// === The newcomer ===

/// This device's request while it waits.
#[derive(Clone, Serialize, Deserialize)]
pub struct Asking {
    #[serde(with = "hex::serde")]
    pub request: [u8; 16],
    /// When the server kept it, and until when it waits (seconds).
    pub at: i64,
    pub expires: i64,
    /// The team's card, as last read.
    pub card: TeamCard,
    /// The request as it went.
    pub sent: CodeRequest,
    /// The code, to read the card again while the request waits.
    code: String,
    /// The server has it: false between the moment it is kept here and the server's answer.
    posted: bool,
    /// The last word on it, when it has one.
    over: Option<Answer>,
    /// When this device last read the card again while the request waits (its own clock).
    #[serde(default)]
    card_at: i64,
}

/// How long the card is not read again while the request waits: cards are served at a rate the whole address shares.
const CARD_AGAIN_SECS: i64 = 10 * 60;

impl std::fmt::Debug for Asking {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Asking")
            .field("request", &hex::encode(self.request))
            .field("at", &self.at)
            .field("over", &self.over)
            .finish_non_exhaustive()
    }
}

impl Asking {
    pub(super) fn false_welcome(&mut self, why: &CryptoError) {
        self.over = Some(match why {
            CryptoError::CardAuthor => Answer::OldCard,
            _ => Answer::OtherTeam,
        });
    }

    /// Made by a version whose cards did not go back to the founder (ESC-907): no Welcome answers it.
    fn unrooted(&self) -> bool {
        self.card.origin.genesis.owner_key.is_empty()
    }
}

/// Where a request stands, for its author.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Waiting,
    /// Let in: the team is on this device.
    In,
    Refused,
    /// Seven days without an answer, or the server no longer has it.
    Gone,
    /// Let in, but by a group that is not the card's, or whose administrators do not go back to its founder: « Le
    /// serveur montre une autre équipe que celle du code. »
    OtherTeam,
    /// Let in, but the administrator who signed the card read last is one no longer: the code is to be asked again.
    OldCard,
}

/// This device's key for the server: the account's it has there, or the one of an account born now, for the holder of
/// the code (M2-A).
async fn server_key(setup: &Setup, lookup: &[u8; 16]) -> Result<([u8; 16], SigningKey), Error> {
    if let Some(keys) = setup.vault.server_keys(&setup.server)? {
        let auth = SigningKey::from_bytes(&keys.auth);
        let session = setup.servers.session(
            &setup.server,
            setup.transport.clone(),
            keys.device,
            auth.clone(),
        );
        match session.me().await {
            Ok(_) => return Ok((keys.device, auth)),
            // Installed again, or the device revoked from its account: a new one.
            Err(ClientError::SignInRefused) => {
                log::info!("team: the server no longer knows this device: a new account there")
            }
            Err(e) => return Err(e.into()),
        }
    }
    let auth = SigningKey::from_bytes(&random::<32>());
    let made = open_account(&*setup.transport, lookup, &auth)
        .await?
        .ok_or(Error::CodeUnknown)?;
    let id =
        |b: &[u8]| <[u8; 16]>::try_from(b).map_err(|_| Error::Server("an id is 16 bytes".into()));
    let (account, device) = (id(&made.account)?, id(&made.device)?);
    setup.vault.put_server_keys(
        &setup.server,
        &ServerKeys {
            account,
            device,
            auth: auth.to_bytes(),
        },
    )?;
    Ok((device, auth))
}

/// A refusal of the server to a request, as its author is told.
fn asked(e: ClientError) -> Error {
    match e.code() {
        Some("not_found") => Error::CodeUnknown,
        Some("blocked") => Error::AskerBlocked,
        Some("in_team") => Error::AlreadyInTeam,
        _ => Error::Client(e),
    }
}

impl Team {
    /// « Demander à entrer »: the request of this device to the team of `card`, opened with `code`. A request that
    /// does not go leaves nothing of the team on the device.
    pub async fn ask_by_code(
        setup: Setup,
        code: &TeamCode,
        card: &OpenedCard,
        intro: &Intro,
    ) -> Result<Team, Error> {
        let team = card.card.team;
        // Its keys would replace those of the team it is in.
        if setup.vault.keys(&team)?.is_some() {
            return Err(Error::AlreadyInTeam);
        }
        let keys = code.keys();
        let (device, auth) = server_key(&setup, &keys.lookup).await?;
        let mut new = Self::new_keys(setup, team, MemberId(random::<16>()), device, &auth)?;
        let sent = async {
            new.step(|t| {
                let sent = t.device.request_by_code(&keys, card, intro)?;
                t.meta.asking = Some(Asking {
                    request: sent.request,
                    at: 0,
                    expires: 0,
                    card: card.card.clone(),
                    sent,
                    code: code.compact(),
                    posted: false,
                    over: None,
                    card_at: 0,
                });
                Ok(())
            })?;
            new.post_request().await
        }
        .await;
        match sent {
            Ok(()) => Ok(new),
            Err(e) => {
                if let Err(e) = new.forget() {
                    log::warn!("team: a request that did not go stays on the disk: {e}");
                }
                Err(e)
            }
        }
    }

    async fn post_request(&mut self) -> Result<(), Error> {
        let Some(a) = self.meta.asking.clone() else {
            return Ok(());
        };
        let lookup = TeamCode::parse(&a.code)?.keys().lookup;
        let kept = self
            .client
            .server()
            .ask(
                &self.id,
                &wire::RequestPost {
                    id: a.sent.request.to_vec(),
                    lookup: lookup.to_vec(),
                    gen: a.sent.generation,
                    key_package: a.sent.key_package,
                    intro: a.sent.intro,
                    mac: a.sent.mac.to_vec(),
                },
            )
            .await
            .map_err(asked)?;
        self.step(|t| {
            if let Some(a) = t.meta.asking.as_mut() {
                (a.at, a.expires, a.posted) = (kept.at, kept.expires, true);
            }
            Ok(())
        })
    }

    /// This device's request, until it is in.
    pub fn asking(&self) -> Option<&Asking> {
        self.meta.asking.as_ref()
    }

    /// What the last reading of the request said, without asking the server.
    pub fn answer(&self) -> Option<Answer> {
        self.meta
            .asking
            .as_ref()
            .map(|a| a.over.unwrap_or(Answer::Waiting))
    }

    /// Asks the server where the request stands (§6.4), and enters when an administrator let this device in: the
    /// Welcome checked against the card. An answer that ends the wait is kept: it is said again without the server.
    pub async fn hear_answer(&mut self, now: i64) -> Result<Answer, Error> {
        let Some(asking) = self.meta.asking.clone() else {
            return match self.is_in() {
                true => Ok(Answer::In),
                false => Err(Error::Refused("this device asked for nothing".into())),
            };
        };
        if let Some(over) = asking.over {
            return Ok(over);
        }
        if asking.unrooted() {
            self.cancel_request().await?;
            return Ok(Answer::Gone);
        }
        if !asking.posted {
            self.post_request().await?;
        }
        let expires = self.meta.asking.as_ref().map_or(0, |a| a.expires);
        let me = self.client.server().me().await?;
        let state = me
            .requests
            .iter()
            .find(|r| r.id == asking.request)
            .map(|r| r.state);
        let member = me.teams.iter().any(|t| t.team == self.id);
        let over = match state {
            _ if member && state != Some(RequestState::Refused) => {
                self.read_card_again(&asking, now).await?;
                self.sync().await?;
                match self.meta.asking.as_ref() {
                    None => return Ok(Answer::In),
                    // Refused at the reading of its Welcome; else the Welcome is not in the stream yet.
                    Some(a) => return Ok(a.over.unwrap_or(Answer::Waiting)),
                }
            }
            // The card read again now and then: the administrator who signs it may change while the request waits, and the Welcome
            // is checked against who signed it. The code replaced, there is none: the card read before counts.
            Some(RequestState::Waiting) if now < expires => {
                if !(0..CARD_AGAIN_SECS).contains(&(now - asking.card_at)) {
                    self.read_card_again(&asking, now).await?;
                    self.step(|t| {
                        if let Some(a) = t.meta.asking.as_mut() {
                            a.card_at = now;
                        }
                        Ok(())
                    })?;
                }
                return Ok(Answer::Waiting);
            }
            Some(RequestState::Refused) => Answer::Refused,
            _ => Answer::Gone,
        };
        self.step(|t| {
            if let Some(a) = t.meta.asking.as_mut() {
                a.over = Some(over);
            }
            Ok(())
        })?;
        Ok(over)
    }

    async fn read_card_again(&mut self, asking: &Asking, now: i64) -> Result<(), Error> {
        let code = TeamCode::parse(&asking.code)?;
        match teamcode::open_card(&*self.setup.transport, &code, now).await {
            // Another team's fingerprint is never taken: the one the code gave first is the team's.
            Ok(Some(card))
                if card.card.team == self.id
                    && card.card.fingerprint == asking.card.fingerprint =>
            {
                self.step(|t| {
                    // A card older than the one read before says nothing: the server kept it.
                    if t.device.hear_card(&card) {
                        if let Some(a) = t.meta.asking.as_mut() {
                            a.card = card.card;
                        }
                    }
                    Ok(())
                })
            }
            Ok(_) => Ok(()),
            Err(e) => {
                log::info!("team: the card not read again: {e}");
                Ok(())
            }
        }
    }

    /// « Annuler la demande »: the server forgets it. The team is then removed from the device ([`Team::forget`]).
    pub async fn cancel_request(&mut self) -> Result<(), Error> {
        let Some(a) = self.meta.asking.clone() else {
            return Err(Error::RequestGone);
        };
        self.client
            .server()
            .cancel_request(&self.id, &a.request)
            .await?;
        self.step(|t| {
            if let Some(a) = t.meta.asking.as_mut() {
                a.over = Some(Answer::Gone);
            }
            Ok(())
        })
    }
}

// === The administrator's device ===

/// A request as an administrator reads it: its MAC and its KeyPackage hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Demand {
    pub id: [u8; 16],
    /// The member it says it is, once let in.
    pub member: MemberId,
    /// When the server received it (seconds).
    pub at: i64,
    pub name: String,
    pub message: String,
    /// The role the code gives.
    pub role: Arrival,
    /// Made with a code replaced or taken away since.
    pub old_code: bool,
    /// Its account is in a team of this server already.
    pub known: bool,
    /// With « Vérifier chaque arrivée »: three suites of six words, the newcomer's among them, in the order drawn for
    /// this request. Which one it is, only [`admit`] says.
    pub suites: Option<Vec<String>>,
}

/// What an entry gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entered {
    In,
    /// The suite given is not the newcomer's: the request is refused, the administrators are told.
    WrongWords,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Suites {
    decoys: [String; 2],
    /// Where the newcomer's suite goes among the three.
    place: usize,
}

impl Suites {
    fn drawn(theirs: &str) -> Suites {
        let mut decoys = Vec::new();
        while decoys.len() < 2 {
            let words = AdmissionCode(random::<32>()).words().join(" ");
            if words != theirs && !decoys.contains(&words) {
                decoys.push(words);
            }
        }
        // 255 is a multiple of 3: each place comes as often as the others.
        let place = loop {
            let [b] = random::<1>();
            if b < 255 {
                break usize::from(b % 3);
            }
        };
        let [a, b] = [decoys.remove(0), decoys.remove(0)];
        Suites {
            decoys: [a, b],
            place,
        }
    }

    fn with(&self, theirs: &str) -> Vec<String> {
        let mut all = self.decoys.to_vec();
        all.insert(self.place.min(2), theirs.to_string());
        all
    }
}

type Kept = BTreeMap<String, Suites>;

struct Judged {
    demand: Demand,
    request: CodeRequest,
    secret: RequestSecret,
    verify: bool,
}

pub(super) fn shown_name(name: &str) -> String {
    Intro {
        name: name.to_string(),
        message: String::new(),
    }
    .cleaned()
    .name
}

enum Verdict {
    Holds(Box<Judged>),
    /// Dropped: its MAC is false (`true`), or its KeyPackage or its presentation does not hold.
    False(bool),
    /// Its presentation is sealed to a key this device does not hold: left to another administrator's.
    NotHere,
}

fn judge(team: &Team, j: &Judging, r: &wire::WaitingRequest, kept: &mut Kept) -> Verdict {
    let (Ok(id), Ok(mac)) = (
        <[u8; 16]>::try_from(r.id.as_slice()),
        <[u8; 32]>::try_from(r.mac.as_slice()),
    ) else {
        return Verdict::False(true);
    };
    let request = CodeRequest {
        request: id,
        generation: r.gen,
        key_package: r.key_package.clone(),
        intro: r.intro.clone(),
        mac,
    };
    let Some(code) = j.codes.iter().find(|c| c.generation == r.gen) else {
        return Verdict::False(true);
    };
    let Ok(keys) = TeamCode::parse(&code.code).map(|c| c.keys()) else {
        return Verdict::NotHere;
    };
    if !request.proves(&keys, &team.id) {
        return Verdict::False(true);
    }
    let arrival = match team.device.check_code_request(&request, &keys, &team.id) {
        Ok(a) if r.device == a.joiner.device.0 => a,
        Ok(_) => return Verdict::False(false),
        Err(e) => {
            log::warn!("team: the KeyPackage of a request does not hold: {e}");
            return Verdict::False(false);
        }
    };
    let crypto = team.device.provider().crypto();
    let opened = j.keys.iter().find_map(|(epoch, key)| {
        match codejoin::open_intro(key, crypto, &team.id, *epoch, &request) {
            // Sealed to another pair of the requests key.
            Err(CryptoError::Decrypt) => None,
            opened => Some(opened),
        }
    });
    let intro = match opened {
        Some(Ok(intro)) => intro,
        Some(Err(e)) => {
            log::warn!("team: the presentation of a request does not hold: {e}");
            return Verdict::False(false);
        }
        None => return Verdict::NotHere,
    };
    let verify = teamcode::verifies(j.verify, code.role);
    let theirs = arrival.code.words().join(" ");
    let suites = kept
        .entry(hex::encode(id))
        .or_insert_with(|| Suites::drawn(&theirs))
        .with(&theirs);
    Verdict::Holds(Box::new(Judged {
        demand: Demand {
            id,
            member: arrival.joiner.member,
            at: r.at,
            name: intro.name,
            message: intro.message,
            role: code.role,
            old_code: code.ended_at.is_some(),
            known: r.known,
            suites: verify.then_some(suites),
        },
        request,
        secret: RequestSecret(*keys.request),
        verify,
    }))
}

async fn drop_request(team: &Team, id: &[u8], block: bool, mac_failed: bool) -> Result<(), Error> {
    let id: [u8; 16] = id.try_into().map_err(|_| Error::RequestGone)?;
    let refuse = wire::RequestRefuse { block, mac_failed };
    match team.client.refuse_request(&id, &refuse).await {
        Err(e) if e.code() == Some("no_request") => Err(Error::RequestGone),
        Err(e) => Err(e.into()),
        Ok(()) => Ok(()),
    }
}

async fn judged(team: &mut Team, ctx: &Context) -> Result<Vec<Judged>, Error> {
    if !team.is_admin().unwrap_or(false) {
        return Ok(Vec::new());
    }
    // The requests first, the codes after: a code drawn meanwhile is in the stream before anyone asks with it.
    let waiting = team.client.requests().await?;
    if waiting.is_empty() {
        team.save_extra(STATE, &Kept::new())?;
        return Ok(Vec::new());
    }
    teamcode::read(team, ctx).await?;
    let Some(judging) = teamcode::judging(team, ctx.now)? else {
        log::info!("team: the requests wait for an administrator's device that reads the code");
        return Ok(Vec::new());
    };
    let mut kept: Kept = team.load_extra(STATE)?.unwrap_or_default();
    kept.retain(|id, _| waiting.iter().any(|r| hex::encode(&r.id) == *id));
    let mut out = Vec::new();
    for r in &waiting {
        match judge(team, &judging, r, &mut kept) {
            Verdict::Holds(j) => out.push(*j),
            Verdict::NotHere => {}
            Verdict::False(mac_failed) => {
                log::warn!("team: a request to enter that does not hold is dropped unseen");
                match drop_request(team, &r.id, false, mac_failed).await {
                    Ok(()) | Err(Error::RequestGone) => {}
                    Err(e) => log::info!("team: a false request not dropped: {e}"),
                }
            }
        }
    }
    team.save_extra(STATE, &kept)?;
    out.sort_by_key(|j| j.demand.at);
    Ok(out)
}

/// The requests that wait, checked, the oldest first; none on the device of a member who is no administrator. The
/// team's stream is read before ([`Team::sync`]).
pub async fn read(team: &mut Team, ctx: &Context) -> Result<Vec<Demand>, Error> {
    Ok(judged(team, ctx)
        .await?
        .into_iter()
        .map(|j| j.demand)
        .collect())
}

/// « Faire entrer »: the request read and checked again, then the commit that adds the newcomer, its Welcome and its
/// membership given to the server together. With « Vérifier chaque arrivée » (the stream's, read now), `words` is the
/// suite the newcomer sent, or an empty one for « Aucune de ces suites ».
pub async fn admit(
    team: &mut Team,
    ctx: &Context,
    id: [u8; 16],
    words: Option<&str>,
) -> Result<Entered, Error> {
    // This very entry, sent without hearing back (SR7-01): the reading says the server has it, or it is sent again.
    let waited = team.device.pending_entry().filter(|e| e.request == id);
    team.sync().await?;
    if waited.is_some_and(|e| team.meta.commits.get(&e.epoch) == Some(&digest(&e.commit))) {
        return Ok(Entered::In);
    }
    for _ in 0..TRIES {
        if team.device.pending().is_some() {
            let this = team.device.pending_entry().is_some_and(|e| e.request == id);
            if matches!(team.send_pending().await?, Sent::Taken(_)) && this {
                return Ok(Entered::In);
            }
            continue;
        }
        let Some(j) = judged(team, ctx)
            .await?
            .into_iter()
            .find(|j| j.demand.id == id)
        else {
            return Err(Error::RequestGone);
        };
        if j.verify {
            let words = words.ok_or(Error::WordsNeeded)?;
            if !j.request.code().matches_words(words) {
                wrong_words(team, &j, ctx).await?;
                return Ok(Entered::WrongWords);
            }
        }
        if enter(team, &j).await? {
            return Ok(Entered::In);
        }
    }
    Err(Error::Busy)
}

/// One try of the entry: false when another commit took the epoch.
async fn enter(team: &mut Team, j: &Judged) -> Result<bool, Error> {
    let role = match j.demand.role {
        Arrival::Admin => Role::Admin,
        Arrival::Member => Role::Member,
    };
    let change = Change::AdmitByCode(CodeAdmission {
        request: j.request.clone(),
        team: team.id,
        role,
        secret: j.secret.clone(),
    });
    team.step(|t| {
        let staged = t.device.stage(&change)?;
        let (Some((epoch, commit)), Some(_)) = (staged.commit, staged.welcome) else {
            return Err(Error::Refused("an entry without its Welcome".into()));
        };
        t.note_sent(None, epoch, &commit);
        Ok(())
    })?;
    match team.send_pending().await? {
        Sent::Taken(_) => Ok(true),
        Sent::Refused(Error::Client(e)) => match e {
            ClientError::EpochTaken(_) => Ok(false),
            e if e.code() == Some("epoch_reserved") => Err(Error::Busy),
            e if e.code() == Some("no_request") => Err(Error::RequestGone),
            e => Err(e.into()),
        },
        Sent::Refused(e) => Err(e),
    }
}

/// The entry by the code this device waits on, as it goes to the server: the same bytes each time (SR7-01), so that the
/// server, whose request is no longer there once it took them, says whether this very commit is the one it took.
pub(super) fn entry_waiting(team: &Team) -> Option<([u8; 16], wire::RequestAccept)> {
    let entry = team.device.pending_entry()?;
    let accept = wire::RequestAccept {
        epoch: entry.epoch,
        welcome: wire::encode(&TeamMessage::Welcome {
            invitation: entry.request,
            delivery: entry.welcome,
        }),
        role: match entry.role {
            Role::Admin => wire::Role::Admin,
            _ => wire::Role::Member,
        },
        commit: entry.commit,
    };
    Some((entry.request, accept))
}

/// The suite chosen is not the newcomer's: the request is refused on the server, and the administrators are told by a
/// sealed alert in the team's stream, as for an invitation (SR2-08).
async fn wrong_words(team: &mut Team, j: &Judged, ctx: &Context) -> Result<(), Error> {
    drop_request(team, &j.demand.id, false, false).await?;
    let purpose = Purpose::NewMember(match j.demand.role {
        Arrival::Admin => Role::Admin,
        Arrival::Member => Role::Member,
    });
    let body = wire::RefusedBody {
        invitation: j.demand.id,
        purpose: purpose.clone(),
        at: ctx.now.max(0) as u64,
        asker: Some(j.demand.name.clone()),
    };
    let sealed = team.device.seal(
        TEAM_OBJECTS,
        ObjectId(j.demand.id),
        super::REFUSAL_VERSION,
        &wire::encode(&body),
    )?;
    let me = team.identity().member;
    team.step(|t| {
        t.meta.refusals.push(super::RefusalAlert {
            invitation: j.demand.id,
            purpose,
            by: me,
            at: body.at,
            asker: body.asker.clone(),
        });
        t.meta.outbox.push(TeamMessage::Refused(sealed));
        Ok(())
    })?;
    team.flush().await
}

/// « Refuser », and « Refuser et bloquer ce compte » (`block`): the account then asks this team no more.
pub async fn refuse(team: &mut Team, id: [u8; 16], block: bool) -> Result<(), Error> {
    drop_request(team, &id, block, false).await
}

/// « Refuser toutes celles de l'ancien code »: how many were refused.
pub async fn refuse_old(team: &mut Team, ctx: &Context) -> Result<usize, Error> {
    let old: Vec<[u8; 16]> = read(team, ctx)
        .await?
        .into_iter()
        .filter(|d| d.old_code)
        .map(|d| d.id)
        .collect();
    let mut refused = 0;
    for id in old {
        match drop_request(team, &id, false, false).await {
            Ok(()) => refused += 1,
            Err(Error::RequestGone) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(refused)
}

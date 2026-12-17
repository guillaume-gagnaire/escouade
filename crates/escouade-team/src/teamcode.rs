//! The team code on a device (MT-5, `docs/TEAM-MULTI.md` §6.3, §7.1, §7.3): drawn by an administrator's device, kept
//! by the administrators in the team's encrypted stream, its card put on the server under its lookup alone.
//!
//! - **The stream of the arrivals** ([`ARRIVAL_STREAM`]), written by an administrator alone (the server refuses anyone
//!   else, and each device refuses at the reading an entry no administrator of its epoch signed):
//!   - the **requests key** ([`escouade_team_crypto::RequestsKey`]), as the costs' key (`keyring.rs`): each
//!     administrator device's own key, the pair of each epoch and its wraps for the administrators' devices alone,
//!     turned when one of them is no longer an administrator's;
//!   - the **book** ([`Book`]): the code, its generation, the codes replaced in the last seven days (to check the
//!     requests made under them, MT-6), sealed to the requests key: a member's device does not read it, nor the server;
//!   - **« Vérifier chaque arrivée »** (`Verify`), off until an administrator turns it on. It lives here, signed and
//!     sealed under the team's key, and on the card: the server can neither forge it nor turn it off. A code that makes
//!     administrators verifies each arrival whatever it says ([`verifies`], ESC-907).
//! - **The card** ([`escouade_team_crypto::TeamCard`]): made again by an administrator's device whenever what it says
//!   changes (the code, its role or expiry, the setting, the requests key, the administrators, the server's
//!   certificate), and each day ([`CARD_RENEW_SECS`]: a newcomer refuses an old one), signed by its leaf, sealed under
//!   the code, and put on the server with the code's lookup (`PUT /v2/teams/{t}/code`). « Désactiver » takes it away
//!   (`DELETE`). The code itself never leaves the device. A team whose administrators are not signed (made before
//!   ESC-907, `docs/TEAM-MULTI.md` §7.6) has no card, hence no code.
//! - **The newcomer** ([`open_card`]): the lookup and the card key from the code typed, the card asked by the lookup,
//!   opened under the code and the team's id: one that does not open, or expired, is « Ce code ne correspond à aucune
//!   équipe de ce serveur »; one that does not go back to the founder of its team, or is out of date, is refused.
//! - **The link** ([`CodeLink`], ESC-910) names the founder too: the team is known before the server answers, and the
//!   card of another is refused. A code typed names no one: the newcomer compares the team's six words.
//! - **A code that makes administrators always expires** ([`ADMIN_CODE_MAX_SECS`], ESC-910).

use std::collections::BTreeMap;

use escouade_team_crypto::recovery::Sealed;
use escouade_team_crypto::teamcode::{CardAdmin, Requests};
use escouade_team_crypto::{
    Arrival, Error as CryptoError, FounderPrint, Identity, OpenedCard, RequestsKey, Role, TeamCard,
    TeamCode,
};
use openmls_traits::OpenMlsProvider;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::client::{code_card, Transport};
pub use crate::keyring::Alarm;
use crate::keyring::{self, provider, seal_entry, Ring, Step, Wrap};
use crate::team::Team;
use crate::{wire, Error};

/// The stream of the arrivals: a project id no client draws (16 bytes).
pub const ARRIVAL_STREAM: escouade_team_crypto::ProjectId =
    escouade_team_crypto::ProjectId(*b"escouade/arrival");

const STATE: &str = "teamcode";

/// How long a code replaced or taken away stays kept, to check the requests made under it (§7.1): the life of a
/// request, seven days.
pub const KEEP_ENDED_SECS: i64 = 7 * 24 * 3600;

/// How long a card stays on the server before an administrator's device makes it again: a day, for a card a newcomer
/// refuses after two weeks (`escouade_team_crypto::teamcode::CARD_LIFE`).
pub const CARD_RENEW_SECS: i64 = 24 * 3600;

/// The longest a code that makes administrators lasts (ESC-910): who lets others in is not left to a code for good.
pub const ADMIN_CODE_MAX_SECS: i64 = 30 * 24 * 3600;

/// The expiries offered (M4-C): never, 24 hours, 7 days, 30 days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Expiry {
    Never,
    Day,
    Week,
    Month,
}

impl Expiry {
    /// When a code set at `now` (seconds) stops.
    pub fn at(self, now: i64) -> Option<i64> {
        match self {
            Expiry::Never => None,
            Expiry::Day => Some(now + 24 * 3600),
            Expiry::Week => Some(now + 7 * 24 * 3600),
            Expiry::Month => Some(now + 30 * 24 * 3600),
        }
    }

    /// This expiry for a code of `role`: one that makes administrators never lasts for good, a week instead.
    pub fn for_role(self, role: Arrival) -> Self {
        match (self, role) {
            (Expiry::Never, Arrival::Admin) => Expiry::Week,
            (e, _) => e,
        }
    }
}

/// A code as the administrators keep it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeptCode {
    /// Its sixteen characters.
    pub code: String,
    pub generation: u32,
    pub role: Arrival,
    /// When it stops (seconds), None for never.
    pub expires: Option<i64>,
    pub set_at: i64,
    /// When it was replaced or taken away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
}

impl KeptCode {
    /// When it stops. A code for administrators kept without an expiry (made before ESC-910) has the longest one.
    pub fn stops(&self) -> Option<i64> {
        self.expires.or(match self.role {
            Arrival::Admin => Some(self.set_at + ADMIN_CODE_MAX_SECS),
            Arrival::Member => None,
        })
    }
}

/// What the administrators keep of the team code, sealed to the requests key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Book {
    pub current: Option<KeptCode>,
    /// The codes replaced or taken away in the last seven days.
    pub ended: Vec<KeptCode>,
    /// The last generation drawn: « Nouveau code » takes the next.
    pub generation: u32,
}

impl Book {
    fn prune(&mut self, now: i64) {
        self.ended
            .retain(|c| c.ended_at.is_some_and(|at| now - at < KEEP_ENDED_SECS));
    }

    fn end_current(&mut self, now: i64) {
        if let Some(mut c) = self.current.take() {
            c.ended_at = Some(now);
            self.ended.push(c);
        }
    }
}

/// An entry of [`ARRIVAL_STREAM`], sealed under the team's key and signed by its author's leaf.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum ArrivalEntry {
    Device {
        public: Vec<u8>,
    },
    Key {
        epoch: u64,
        public: Vec<u8>,
        wraps: Vec<Wrap>,
    },
    Wrap {
        epoch: u64,
        wraps: Vec<Wrap>,
    },
    /// The book, sealed by its author's device to the requests key of `epoch`.
    Book {
        epoch: u64,
        sealed: Sealed,
    },
    /// « Vérifier chaque arrivée ».
    Verify {
        on: bool,
    },
}

impl keyring::Entry for ArrivalEntry {
    fn step(self) -> Result<Step, Self> {
        match self {
            ArrivalEntry::Device { public } => Ok(Step::Device { public }),
            ArrivalEntry::Key {
                epoch,
                public,
                wraps,
            } => Ok(Step::Key {
                epoch,
                public,
                wraps,
            }),
            ArrivalEntry::Wrap { epoch, wraps } => Ok(Step::Wrap { epoch, wraps }),
            own => Err(own),
        }
    }

    fn of(step: Step) -> Self {
        match step {
            Step::Device { public } => ArrivalEntry::Device { public },
            Step::Key {
                epoch,
                public,
                wraps,
            } => ArrivalEntry::Key {
                epoch,
                public,
                wraps,
            },
            Step::Wrap { epoch, wraps } => ArrivalEntry::Wrap { epoch, wraps },
        }
    }
}

/// The last book written, as read from the stream: who sealed it, to which key.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBook {
    epoch: u64,
    device: [u8; 16],
    sealed: Sealed,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    #[serde(flatten)]
    ring: Ring,
    /// The last book of the stream, and what it says once opened (an administrator's device).
    raw_book: Option<RawBook>,
    book: Option<Book>,
    /// « Vérifier chaque arrivée », as the stream says it: off until an administrator turns it on.
    verify: bool,
    /// The digest of the card this device last put on the server, None when it took the code away or put none.
    published: Option<String>,
    /// When it did (seconds).
    published_at: i64,
}

/// What the card says beside the code, that the stream does not hold: the core gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// The team's name.
    pub name: String,
    /// The administrators, by name.
    pub admins: Vec<CardAdmin>,
    /// The SHA-256 of the public key of the server's own certificate, when it has one (`docs/TEAM-MULTI.md` §4.5).
    pub server_cert: Option<[u8; 32]>,
    /// Now, in seconds since 1970.
    pub now: i64,
}

/// The code as an administrator's device shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeView {
    /// In four groups: `K7Q4-M2XZ-8PRT-W9HB`.
    pub code: String,
    /// Without dashes, as the link carries it.
    pub compact: String,
    pub generation: u32,
    pub role: Arrival,
    pub expires: Option<i64>,
    pub expired: bool,
    pub set_at: i64,
}

/// A code replaced or taken away, still kept to check the requests made under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndedView {
    pub generation: u32,
    pub ended_at: i64,
    /// Until when it stays kept.
    pub until: i64,
}

/// What this device knows of the team code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// This device holds the requests key (an administrator's).
    pub holds: bool,
    /// The code, for an administrator's device that holds the key; None without a code, or for a member.
    pub code: Option<CodeView>,
    pub ended: Vec<EndedView>,
    /// « Vérifier chaque arrivée », read in the team's stream (never in an answer of the server).
    pub verify_arrivals: bool,
    /// The card on the server says what the stream says (this device put it).
    pub published: bool,
    /// A book this device cannot open although it holds the key: it waits for an administrator who can.
    pub unreadable: bool,
    pub alarm: Option<Alarm>,
    pub refused: usize,
}

/// A gesture of an administrator (M4-C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Draws a code (the first, or « Nouveau code », which retires the one before).
    New { role: Arrival, expires: Option<i64> },
    /// Changes the role or the expiry of the code in place: the same code, the same generation.
    Settings { role: Arrival, expires: Option<i64> },
    /// « Désactiver »: the code taken away; it stays kept seven days for the requests made under it.
    Disable,
    /// « Vérifier chaque arrivée », on or off.
    Verify(bool),
}

fn load(team: &Team) -> Result<State, Error> {
    Ok(team.load_extra(STATE)?.unwrap_or_default())
}

/// The administrators' devices of the team now: (device hex, member hex).
fn admin_devices(team: &Team) -> Result<BTreeMap<String, String>, Error> {
    Ok(team
        .members()?
        .into_iter()
        .filter(|(_, role, _)| *role == Role::Admin)
        .flat_map(|(m, _, devices)| {
            devices
                .into_iter()
                .map(move |d| (hex::encode(d.0), hex::encode(m.0)))
        })
        .collect())
}

/// Who writes the stream of the arrivals: an administrator of the entry's epoch (of now, for an epoch this device did
/// not live).
fn by_an_administrator(team: &Team, epoch: u64, who: &Identity) -> bool {
    keyring::admin_at(team, epoch, who)
}

async fn read_stream(team: &Team, state: &mut State) -> Result<(), Error> {
    let mut own = Vec::new();
    keyring::read_keys::<Requests, ArrivalEntry>(
        team,
        ARRIVAL_STREAM,
        &mut state.ring,
        &by_an_administrator,
        &mut |entry, _, device| match entry {
            ArrivalEntry::Book { .. } | ArrivalEntry::Verify { .. } => {
                own.push((entry, device));
                true
            }
            _ => false,
        },
    )
    .await?;
    for (entry, device) in own {
        match entry {
            ArrivalEntry::Verify { on } => state.verify = on,
            ArrivalEntry::Book { epoch, sealed } => {
                state.raw_book = Some(RawBook {
                    epoch,
                    device,
                    sealed,
                });
                state.book = None;
            }
            _ => {}
        }
    }
    open_book(team, state);
    Ok(())
}

/// The last book, opened when this device holds the key it is sealed to.
fn open_book(team: &Team, state: &mut State) {
    if state.book.is_some() {
        return;
    }
    let Some(raw) = &state.raw_book else {
        return;
    };
    let Some(seed) = state.ring.seeds.get(&raw.epoch) else {
        return;
    };
    let p = provider();
    let opened = RequestsKey::from_seed(p.crypto(), *seed)
        .and_then(|k| k.open_book(p.crypto(), &team.id(), raw.epoch, &raw.device, &raw.sealed))
        .ok()
        .and_then(|plain| wire::decode::<Book>(&plain).ok());
    state.book = opened;
}

/// Writes `book`, sealed to the current requests key, in the stream.
async fn write_book(team: &Team, state: &State, book: &Book) -> Result<(), Error> {
    let Some((epoch, key)) = state.ring.current() else {
        return Err(Error::Refused(
            "the requests key is not drawn yet: try again in a moment".into(),
        ));
    };
    let p = provider();
    let sealed = RequestsKey::seal_book(
        p.crypto(),
        &key.public,
        &team.id(),
        epoch,
        &team.identity().device.0,
        &wire::encode(book),
    )?;
    let entry = ArrivalEntry::Book { epoch, sealed };
    team.client()
        .append_project(
            &ARRIVAL_STREAM.0,
            &seal_entry(team, ARRIVAL_STREAM, &entry)?,
        )
        .await?;
    Ok(())
}

fn to_wire(role: Arrival) -> wire::Role {
    match role {
        Arrival::Member => wire::Role::Member,
        Arrival::Admin => wire::Role::Admin,
    }
}

/// Whether the six words of an arrival are asked: « Vérifier chaque arrivée », and always for a code that makes
/// administrators, who read everything and let others in.
pub(crate) fn verifies(setting: bool, role: Arrival) -> bool {
    setting || role == Arrival::Admin
}

/// Whether the team's administrators are signed back to its founder: without it, no card holds (ESC-907).
fn has_chain(team: &Team) -> Result<bool, Error> {
    Ok(team.device().roster()?.chain.is_some())
}

/// The card the stream calls for now, when there is a code and a requests key.
fn card_of(team: &Team, state: &State, ctx: &Context) -> Result<Option<(TeamCard, String)>, Error> {
    let (Some(book), Some((epoch, key))) = (&state.book, state.ring.current()) else {
        return Ok(None);
    };
    let Some(current) = &book.current else {
        return Ok(None);
    };
    if !has_chain(team)? {
        return Ok(None);
    }
    let mut card = TeamCard {
        team: team.id(),
        name: ctx.name.clone(),
        group_id: team.device().group_id()?,
        fingerprint: team.device().fingerprint()?.0,
        origin: team.device().card_origin()?,
        admins: ctx.admins.clone(),
        requests_key: key.public.clone(),
        requests_epoch: epoch,
        generation: current.generation,
        role: current.role,
        expires: current.stops().map(|e| e.max(0) as u64),
        verify_arrivals: verifies(state.verify, current.role),
        server_cert: ctx.server_cert,
        made_at: 0,
    };
    // What the card says, without the hour it is made: the same content is not put twice.
    let mut digest = Sha256::new();
    digest.update(current.code.as_bytes());
    digest.update(serde_json::to_vec(&card).map_err(|e| Error::Encoding(e.to_string()))?);
    let digest = hex::encode(digest.finalize());
    card.made_at = ctx.now.max(0) as u64;
    Ok(Some((card, digest)))
}

/// Puts the card the stream calls for on the server, or takes the code away when the stream has none; nothing when
/// the server has it already as this device put it.
async fn reconcile(team: &Team, state: &mut State, ctx: &Context) -> Result<(), Error> {
    let wanted = card_of(team, state, ctx)?;
    match wanted {
        Some((card, digest)) => {
            let recent = (0..CARD_RENEW_SECS).contains(&(ctx.now - state.published_at));
            if recent && state.published.as_deref() == Some(digest.as_str()) {
                return Ok(());
            }
            let current = state
                .book
                .as_ref()
                .and_then(|b| b.current.clone())
                .expect("a card has its code");
            // A code expired stays kept, its card no longer put (the server refuses an expiry past).
            if current.stops().is_some_and(|at| at <= ctx.now) {
                return Ok(());
            }
            let code = TeamCode::parse(&current.code)?;
            let keys = code.keys();
            let sealed = team.device().seal_card(&card, &keys)?;
            team.client()
                .put_code(&wire::CodePut {
                    lookup: keys.lookup.to_vec(),
                    card: sealed,
                    expires: current.stops(),
                    role: to_wire(current.role),
                })
                .await?;
            state.published = Some(digest);
            state.published_at = ctx.now;
        }
        None => {
            // The stream holds no code (taken away), and this device put one: it goes.
            let book_read = state.book.is_some() || state.raw_book.is_none();
            if state.published.is_some() && book_read {
                team.client().remove_code().await?;
                state.published = None;
            }
        }
    }
    Ok(())
}

/// What an administrator's device does at each reading: its key of the requests written, the pair drawn or turned
/// and wrapped (`keyring::serve`), the book sealed again to a new pair, the card put again when it changed.
async fn serve(team: &Team, state: &mut State, ctx: &Context) -> Result<(), Error> {
    if !team.is_admin()? || state.ring.alarm.is_some() {
        return Ok(());
    }
    let admins = admin_devices(team)?;
    if keyring::serve::<Requests, ArrivalEntry>(team, ARRIVAL_STREAM, &mut state.ring, &admins)
        .await?
    {
        read_stream(team, state).await?;
    }
    // The book sealed to an older pair than the current: sealed again, so that an administrator who has only the new
    // one reads it, and a former one never reads what comes after.
    if let (Some(raw), Some((epoch, _))) = (&state.raw_book, state.ring.current()) {
        if raw.epoch < epoch && state.ring.holds() {
            if let Some(mut book) = state.book.clone() {
                book.prune(ctx.now);
                write_book(team, state, &book).await?;
                read_stream(team, state).await?;
            }
        }
    }
    reconcile(team, state, ctx).await
}

/// A book this device cannot open although it holds the key: an administrator who can gives it. Not on the only
/// administrator's device left (the team brought back by its 24 words): nobody has it, « Nouveau code » begins another.
fn waits_for_the_book(team: &Team, state: &State) -> bool {
    state.raw_book.is_some()
        && state.book.is_none()
        && state.ring.holds()
        && admin_devices(team).map_or(true, |d| d.len() > 1)
}

fn view_of(team: &Team, state: &State, now: i64) -> View {
    // A code no card stands for is not one to give.
    let given = has_chain(team).unwrap_or(false);
    let book = state.book.as_ref();
    View {
        holds: state.ring.holds(),
        code: book
            .and_then(|b| b.current.as_ref())
            .filter(|_| given)
            .and_then(|c| {
                let code = TeamCode::parse(&c.code).ok()?;
                Some(CodeView {
                    code: code.grouped(),
                    compact: code.compact(),
                    generation: c.generation,
                    role: c.role,
                    expires: c.stops(),
                    expired: c.stops().is_some_and(|at| at <= now),
                    set_at: c.set_at,
                })
            }),
        ended: book
            .map(|b| {
                b.ended
                    .iter()
                    .filter_map(|c| {
                        let at = c.ended_at?;
                        (now - at < KEEP_ENDED_SECS).then_some(EndedView {
                            generation: c.generation,
                            ended_at: at,
                            until: at + KEEP_ENDED_SECS,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        verify_arrivals: state.verify,
        published: state.published.is_some(),
        unreadable: waits_for_the_book(team, state),
        alarm: state.ring.alarm,
        refused: state.ring.refused,
    }
}

/// Reads the stream of the arrivals, and does what an administrator's device does. What was read is kept even when
/// the server stops answering midway.
pub async fn read(team: &mut Team, ctx: &Context) -> Result<View, Error> {
    let mut state = load(team)?;
    let mut result = read_stream(team, &mut state).await;
    if result.is_ok() {
        result = serve(team, &mut state, ctx).await;
    }
    team.save_extra(STATE, &state)?;
    result.map(|()| view_of(team, &state, ctx.now))
}

/// What this device knows, as last read.
pub fn view(team: &Team, now: i64) -> Result<View, Error> {
    Ok(view_of(team, &load(team)?, now))
}

/// « Vérifier chaque arrivée », as this device last read it in the team's stream.
pub fn verifies_arrivals(team: &Team) -> Result<bool, Error> {
    Ok(load(team)?.verify)
}

/// An administrator's gesture on the code (M4-C), or on « Vérifier chaque arrivée »: written in the stream, then the
/// card put again (or the code taken away).
pub async fn change(team: &mut Team, ctx: &Context, gesture: Gesture) -> Result<View, Error> {
    if !team.is_admin()? {
        return Err(Error::Refused(
            "only an administrator changes the team code".into(),
        ));
    }
    let mut state = load(team)?;
    read_stream(team, &mut state).await?;
    serve(team, &mut state, ctx).await?;
    if state.ring.alarm.is_some() {
        return Err(Error::Refused(
            "the server shows the arrivals of the team changed: a human must look first".into(),
        ));
    }
    if !state.ring.holds() {
        return Err(Error::Refused(
            "the requests key is not here yet: try again in a moment".into(),
        ));
    }
    if waits_for_the_book(team, &state) {
        return Err(Error::Refused(
            "this device cannot read the team code yet: an administrator who can must open the team".into(),
        ));
    }
    let now = ctx.now;
    match gesture {
        Gesture::New { .. } | Gesture::Settings { .. } if !has_chain(team)? => {
            return Err(CryptoError::NoChain.into());
        }
        Gesture::Verify(on) => {
            let entry = ArrivalEntry::Verify { on };
            team.client()
                .append_project(
                    &ARRIVAL_STREAM.0,
                    &seal_entry(team, ARRIVAL_STREAM, &entry)?,
                )
                .await?;
        }
        Gesture::New { expires, .. } | Gesture::Settings { expires, .. }
            if expires.is_some_and(|at| at <= now) =>
        {
            return Err(Error::Refused("this expiry is already past".into()));
        }
        Gesture::New {
            role: Arrival::Admin,
            expires,
        }
        | Gesture::Settings {
            role: Arrival::Admin,
            expires,
        } if expires.is_none_or(|at| at > now + ADMIN_CODE_MAX_SECS) => {
            return Err(Error::Refused(
                "a code that makes administrators expires within 30 days".into(),
            ));
        }
        Gesture::New { role, expires } => {
            let mut book = state.book.clone().unwrap_or_default();
            book.prune(now);
            book.end_current(now);
            book.generation = book.generation.saturating_add(1);
            let p = provider();
            let code = TeamCode::generate(p.rand())?;
            book.current = Some(KeptCode {
                code: code.compact(),
                generation: book.generation,
                role,
                expires,
                set_at: now,
                ended_at: None,
            });
            write_book(team, &state, &book).await?;
        }
        Gesture::Settings { role, expires } => {
            let mut book = state.book.clone().unwrap_or_default();
            let Some(current) = book.current.as_mut() else {
                return Err(Error::Refused("the team has no code".into()));
            };
            current.role = role;
            current.expires = expires;
            book.prune(now);
            write_book(team, &state, &book).await?;
        }
        Gesture::Disable => {
            let mut book = state.book.clone().unwrap_or_default();
            if book.current.is_none() {
                return Err(Error::Refused("the team has no code".into()));
            }
            book.prune(now);
            book.end_current(now);
            write_book(team, &state, &book).await?;
        }
    }
    let result = async {
        read_stream(team, &mut state).await?;
        reconcile(team, &mut state, ctx).await
    }
    .await;
    team.save_extra(STATE, &state)?;
    result.map(|()| view_of(team, &state, now))
}

/// The codes an administrator's device checks a request against (MT-6): the current one and those replaced or taken
/// away in the last seven days, with their generation.
pub fn codes_for_requests(team: &Team, now: i64) -> Result<Vec<(u32, TeamCode)>, Error> {
    let state = load(team)?;
    let Some(book) = state.book else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for c in book.current.iter().chain(
        book.ended
            .iter()
            .filter(|c| c.ended_at.is_some_and(|at| now - at < KEEP_ENDED_SECS)),
    ) {
        out.push((c.generation, TeamCode::parse(&c.code)?));
    }
    Ok(out)
}

/// What an administrator's device judges the requests with (MT-6): the codes kept, the pairs of the requests key it
/// holds (the newest first), and « Vérifier chaque arrivée » as the stream says it.
pub(crate) struct Judging {
    pub codes: Vec<KeptCode>,
    pub keys: Vec<(u64, RequestsKey)>,
    pub verify: bool,
}

/// [`Judging`], None when this device cannot judge: it does not hold the requests key, cannot read the book, or the
/// server shows the stream changed. A request is then neither shown nor dropped: another administrator's device will.
pub(crate) fn judging(team: &Team, now: i64) -> Result<Option<Judging>, Error> {
    let state = load(team)?;
    if state.ring.alarm.is_some() || !state.ring.holds() {
        return Ok(None);
    }
    let Some(mut book) = state.book else {
        return Ok(None);
    };
    book.prune(now);
    let p = provider();
    let mut keys = Vec::new();
    for (epoch, seed) in state.ring.seeds.iter().rev() {
        keys.push((*epoch, RequestsKey::from_seed(p.crypto(), *seed)?));
    }
    Ok(Some(Judging {
        codes: book.current.into_iter().chain(book.ended).collect(),
        keys,
        verify: state.verify,
    }))
}

/// The newcomer's side (§6.4): the card of the code typed, asked by its lookup alone and opened under the code and the
/// team's id the server gave. None for a code that finds nothing on this server (wrong, replaced, taken away, expired:
/// « Ce code ne correspond à aucune équipe de ce serveur »); an error for a card that does not open, does not go back
/// to the founder of its team, or is out of date (the server showing another team under this lookup, or an old card).
/// No account is needed, nor made.
pub async fn open_card(
    transport: &dyn Transport,
    code: &TeamCode,
    now: i64,
) -> Result<Option<OpenedCard>, Error> {
    let keys = code.keys();
    let Some(found) = code_card(transport, &keys.lookup).await? else {
        return Ok(None);
    };
    let team: [u8; 16] = found
        .team
        .as_slice()
        .try_into()
        .map_err(|_| Error::Server("a team's id is 16 bytes".into()))?;
    let opened = TeamCard::open(&found.card, &keys, &team)?;
    let now = now.max(0) as u64;
    if opened.card.expired(now) {
        return Ok(None);
    }
    opened.card.check_date(now)?;
    Ok(Some(opened))
}

/// The link of a code (§6.3): `escouade://team/code/<server>/<code>/<founder>`, the code and the founder's print without
/// dashes, sixteen characters each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeLink {
    pub server: String,
    pub code: TeamCode,
    /// The founder of the team it leads to (ESC-910). None for a link made before: it does not say which team it is, and
    /// is to be refused, never taken for a code typed.
    pub founder: Option<FounderPrint>,
}

impl CodeLink {
    pub fn to_url(&self) -> String {
        let founder = self
            .founder
            .map(|f| format!("/{}", f.compact()))
            .unwrap_or_default();
        format!(
            "escouade://team/code/{}/{}{founder}",
            self.server,
            self.code.compact()
        )
    }
}

/// A link of a code read back. None when it is not one, or is cut short.
pub fn parse_link(url: &str) -> Option<CodeLink> {
    let rest = url.trim();
    let scheme = rest.get(..20)?;
    if !scheme.eq_ignore_ascii_case("escouade://team/code") {
        return None;
    }
    let rest = rest[20..].strip_prefix('/')?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let mut parts = rest.split('/');
    let (server, code, founder) = (parts.next()?, parts.next()?, parts.next());
    let server_ok = !server.is_empty()
        && server.len() <= 253
        && server
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'));
    if !server_ok || parts.next().is_some() {
        return None;
    }
    Some(CodeLink {
        server: server.to_ascii_lowercase(),
        code: TeamCode::parse(code).ok()?,
        founder: match founder {
            Some(f) => Some(FounderPrint::parse(f).ok()?),
            None => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_of_a_code_goes_and_comes_back() {
        let link = CodeLink {
            server: "team.acme.fr".into(),
            code: TeamCode::parse("K7Q4-M2XZ-8PRT-W9HB").unwrap(),
            founder: Some(FounderPrint::parse("0123-4567-89AB-CDEF").unwrap()),
        };
        let url = link.to_url();
        assert_eq!(
            url,
            "escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF"
        );
        assert_eq!(parse_link(&url).unwrap(), link);
        // Typed by hand: case, dashes, a slash at the end.
        let typed = "ESCOUADE://team/code/Team.Acme.fr/k7q4-m2xz-8prt-w9hb/0123-4567-89ab-cdef/";
        assert_eq!(parse_link(typed).unwrap(), link);
        // One of before names no founder, and says so.
        let old = parse_link("escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB").unwrap();
        assert_eq!(old.founder, None);
        assert_eq!(parse_link(&old.to_url()).unwrap(), old);
        for bad in [
            "escouade://team/code/team.acme.fr/K7Q4",
            "escouade://team/join/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF",
            "escouade://team/code/a b/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF",
            "escouade://team/code//K7Q4M2XZ8PRTW9HB/0123456789ABCDEF",
            // Cut on its way, or with more: never read as a link of before.
            "escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789",
            "escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB//",
            "escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF/x",
        ] {
            assert!(parse_link(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_code_for_administrators_always_stops() {
        assert_eq!(Expiry::Never.for_role(Arrival::Admin), Expiry::Week);
        assert_eq!(Expiry::Day.for_role(Arrival::Admin), Expiry::Day);
        assert_eq!(Expiry::Never.for_role(Arrival::Member), Expiry::Never);
        // One kept without an expiry by an older Escouade stops too.
        let mut kept = KeptCode {
            code: "K7Q4M2XZ8PRTW9HB".into(),
            generation: 1,
            role: Arrival::Admin,
            expires: None,
            set_at: 100,
            ended_at: None,
        };
        assert_eq!(kept.stops(), Some(100 + ADMIN_CODE_MAX_SECS));
        kept.role = Arrival::Member;
        assert_eq!(kept.stops(), None);
    }

    #[test]
    fn the_expiries_offered() {
        assert_eq!(Expiry::Never.at(100), None);
        assert_eq!(Expiry::Day.at(100), Some(100 + 86_400));
        assert_eq!(Expiry::Week.at(0), Some(604_800));
        assert_eq!(Expiry::Month.at(0), Some(2_592_000));
    }

    #[test]
    fn a_code_ended_is_kept_seven_days() {
        let mut book = Book {
            current: Some(KeptCode {
                code: "K7Q4M2XZ8PRTW9HB".into(),
                generation: 1,
                role: Arrival::Member,
                expires: None,
                set_at: 0,
                ended_at: None,
            }),
            ended: Vec::new(),
            generation: 1,
        };
        book.end_current(1_000);
        assert!(book.current.is_none());
        book.prune(1_000 + KEEP_ENDED_SECS - 1);
        assert_eq!(book.ended.len(), 1);
        book.prune(1_000 + KEEP_ENDED_SECS);
        assert!(book.ended.is_empty());
    }
}

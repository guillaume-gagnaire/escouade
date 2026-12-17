//! The entry by the team code in the app (MT-6, `docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3 to §7.5). `escouade-team`
//! (`bycode`) does the work; here is what the windows show of it and when a request is told.
//!
//! - **The newcomer** (Réglages › Serveurs › « Rejoindre avec un code »): the code opens the team's card
//!   ([`Teams::code_card`]), the request goes ([`Teams::ask_by_code`]), and the team waits in the list
//!   ([`TeamView::asking`]) until an administrator answers, or « Annuler la demande » ([`Teams::ask_cancel`]).
//! - **The administrator**: the requests checked on this device are read with the team ([`TeamView::requests`]), told
//!   once (the computer's notification, the phones' PWAs), and answered: « Faire entrer », « Refuser » (and block),
//!   « Refuser toutes celles de l'ancien code ».
//!
//! **An entry is a desktop gesture.** The commands that let someone in are the desktop's (`remoteapi/list.rs`), no tool
//! of the MCP server does it, and the three suites of « Vérifier chaque arrivée » are given to this computer's window
//! alone: at a distance, a request only refuses.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use escouade_team::bycode::{self, Answer, Demand, Entered};
use escouade_team::crypto::{Arrival, Intro, OpenedCard, TeamCode};
use escouade_team::{teamcode, ClientError, Error as TeamError, Team};
use escouade_team::{HttpTransport, Transport};
use serde::Serialize;

use super::{address, hex_id, now, say, words, Known, ReadPlan, TeamView, Teams, TEAM_PROTOCOL};

/// The card does not open under the code: no such code, replaced, expired, or mistyped (§6.4).
pub const NO_SUCH_CODE: &str = "Ce code ne correspond à aucune équipe de ce serveur.";

/// The least time between two notifications of a team's requests: whoever holds the code may ask as often as they like.
const TOLD_EVERY: Duration = Duration::from_secs(10 * 60);

/// How long « Annuler la demande » waits for the server when the team is removed from the device anyway.
const WITHDRAW_WAIT: Duration = Duration::from_secs(5);

/// The team a code opens, before anything is asked: what `rejoindre` shows.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodeCardView {
    pub team: String,
    pub name: String,
    pub server: String,
    pub admins: Vec<String>,
    /// The team's six words.
    pub words: Vec<String>,
    /// « Vérifier chaque arrivée ».
    pub verify: bool,
    /// The code was typed, and says no team: the six words are to be compared before asking (ESC-910).
    pub compare: bool,
    /// This device is in the team, or its request waits there already.
    pub here: bool,
}

/// A card the code opened, and how its team is known.
struct Opened {
    base: String,
    host: String,
    code: TeamCode,
    card: OpenedCard,
    /// The code was typed: no link said which team it is.
    typed: bool,
    /// The server's own certificate, not pinned yet: the one the card names.
    own: Option<escouade_cert::Own>,
}

impl Opened {
    fn words(&self) -> Vec<String> {
        words(escouade_team::crypto::TeamFingerprint(self.card.card.fingerprint).words())
    }
}

/// This device's request to a team, while it is not in (`attente`).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AskingView {
    /// `waiting`, `refused`, `gone` (seven days, or the server no longer has it), `otherTeam`, `oldCard`.
    pub state: String,
    /// Seconds since the epoch.
    pub at: i64,
    pub expires: i64,
    pub admins: Vec<String>,
    /// With « Vérifier chaque arrivée »: the six words to send to an administrator; none without.
    pub words: Vec<String>,
}

/// A request to enter, as an administrator reads it: proved by the code on this device, its name and message opened
/// here.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryRequestView {
    pub id: String,
    /// Seconds since the epoch.
    pub at: i64,
    pub name: String,
    pub message: String,
    /// `member` or `admin`: the code's.
    pub role: String,
    pub old_code: bool,
    /// Its account is in a team of this server already.
    pub known: bool,
    /// « Vérifier chaque arrivée »: the newcomer's six words are to be found.
    pub verify: bool,
    /// The three suites to choose from, for this computer's window alone.
    pub suites: Vec<String>,
}

/// What « Faire entrer » gave.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryAnswer {
    /// False: the suite was not the newcomer's, the request is refused and the administrators are told.
    pub entered: bool,
    pub team: TeamView,
}

/// The requests of a team not told yet, as the core notifies them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestsTold {
    pub team: String,
    pub name: String,
    /// Their ids: never a name nor a message, which come from whoever holds the code.
    pub requests: Vec<String>,
}

pub type RequestsSink = Arc<dyn Fn(RequestsTold) + Send + Sync>;

/// Gives the name of this computer's user, empty when they gave none.
pub type MyName = Arc<dyn Fn() -> String + Send + Sync>;

/// What was told of a team's requests.
#[derive(Debug, Default)]
pub(super) struct Told {
    ids: BTreeSet<String>,
    last: Option<Instant>,
}

impl Told {
    /// The requests to tell now, among those waiting: one notification for all, and none less than [`TOLD_EVERY`]
    /// after the last. Those kept back are told later, if they still wait.
    fn due(&mut self, waiting: &[String], at: Instant) -> Vec<String> {
        self.ids.retain(|id| waiting.contains(id));
        if self
            .last
            .is_some_and(|l| at.saturating_duration_since(l) < TOLD_EVERY)
        {
            return Vec::new();
        }
        let new: Vec<String> = waiting
            .iter()
            .filter(|id| !self.ids.contains(*id))
            .cloned()
            .collect();
        if !new.is_empty() {
            self.ids.extend(new.iter().cloned());
            self.last = Some(at);
        }
        new
    }
}

/// A name kept for an arrival, until its device writes one in a project of the team.
pub(super) type Arrived = std::collections::BTreeMap<String, String>;

fn role_of(role: Arrival) -> String {
    match role {
        Arrival::Admin => "admin",
        Arrival::Member => "member",
    }
    .into()
}

pub(super) fn request_view(d: &Demand) -> EntryRequestView {
    let window = matches!(
        crate::remoteapi::current(),
        crate::remoteapi::Client::Window
    );
    EntryRequestView {
        id: hex::encode(d.id),
        at: d.at,
        name: d.name.clone(),
        message: d.message.clone(),
        role: role_of(d.role),
        old_code: d.old_code,
        known: d.known,
        verify: d.suites.is_some(),
        suites: d.suites.clone().filter(|_| window).unwrap_or_default(),
    }
}

fn admins_of(card: &escouade_team::crypto::TeamCard) -> Vec<String> {
    card.admins
        .iter()
        .map(|a| a.name.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

pub(super) fn asking_view(t: &Team) -> Option<AskingView> {
    let a = t.asking()?;
    let state = match t.answer()? {
        Answer::Waiting | Answer::In => "waiting",
        Answer::Refused => "refused",
        Answer::Gone => "gone",
        Answer::OtherTeam => "otherTeam",
        Answer::OldCard => "oldCard",
    };
    Some(AskingView {
        state: state.into(),
        at: a.at,
        expires: a.expires,
        admins: admins_of(&a.card),
        words: t
            .join_words()
            .filter(|_| a.card.verify_arrivals)
            .map(words)
            .unwrap_or_default(),
    })
}

/// Where a reading of a waiting team stopped.
pub(super) enum Heard {
    /// Not waiting by a code, or let in just now: the team is read as any other.
    Read(ReadPlan),
    Waits,
    Failed(TeamError),
}

fn request_id(text: &str) -> Result<[u8; 16], String> {
    hex_id(text.trim()).map_err(|_| "Cette demande n’est pas une demande de l’équipe.".to_string())
}

impl Teams {
    /// The network to a server for what comes before any secret (the PAKE's messages, the lookup of a team code): its
    /// certificate public or pinned, else its own one, pinned in memory to what it presents, given back for the proof
    /// that follows.
    pub(super) async fn first_transport(
        &self,
        base: &str,
        host: &str,
    ) -> Result<(Arc<dyn Transport>, Option<escouade_cert::Own>), String> {
        use escouade_cert::client::Reached;
        if !base.starts_with("https://") {
            return Ok((self.transport(base)?, None));
        }
        let settings = (self.settings)();
        let data = self.data_folder();
        match crate::servertrust::reach(&settings, &data, base).await? {
            Reached::Ready(_) => Ok((self.transport(base)?, None)),
            Reached::NeedsProof { own, .. } => {
                let ready = crate::servertrust::client_seen(&settings, base, &own)?;
                let net = crate::tls::Net::of(&settings);
                let t = HttpTransport::new(
                    base,
                    ready.client,
                    ready.tls,
                    crate::tls::proxy_for(&net, host),
                )
                .map_err(|e| e.to_string())?;
                Ok((Arc::new(t), Some(own)))
            }
        }
    }

    // === The newcomer ===

    /// The card a code opens on its server: the lookup sent for it says nothing of the code. A link names the founder of
    /// its team, and the card of another is refused here (ESC-910); one of before names none, and is refused whole.
    async fn read_card(&self, server: &str, code: &str) -> Result<Opened, String> {
        let (server, code, founder) = match teamcode::parse_link(code) {
            Some(link) => {
                let founder = link.founder.ok_or_else(|| {
                    tr!(
                        "Ce lien vient d’une version d’Escouade plus ancienne : il ne dit pas de quelle équipe il est. Demandes-en un nouveau à qui te l’a donné.",
                        "This link comes from an older version of Escouade: it does not say which team it is for. Ask whoever gave it to you for a new one."
                    )
                })?;
                (link.server, link.code, Some(founder))
            }
            None => (
                server.to_string(),
                TeamCode::parse(code)
                    .map_err(|_| "Ce n’est pas un code d’équipe : vérifie ses seize caractères.")?,
                None,
            ),
        };
        let (base, host) = address(&server)?;
        let (transport, own) = self.first_transport(&base, &host).await?;
        let card = teamcode::open_card(&*transport, &code, now() as i64)
            .await
            .map_err(|e| say(&e))?
            .ok_or(NO_SUCH_CODE)?;
        if let Some(founder) = &founder {
            card.check_founder(founder).map_err(|e| say(&e.into()))?;
        }
        if own
            .as_ref()
            .is_some_and(|own| card.card.server_cert != Some(own.fingerprint.0))
        {
            return Err("Le certificat que présente ce serveur n’est pas celui que connaît l’équipe : rien n’a été envoyé. Vérifie l’adresse avec qui t’a donné le code.".into());
        }
        Ok(Opened {
            base,
            host,
            code,
            card,
            typed: founder.is_none(),
            own,
        })
    }

    /// Pins the server's own certificate as the card names it (§4.5), once the team is known to be the right one: by its
    /// link, or its six words compared.
    async fn trust_card(&self, opened: &Opened) -> Result<(), String> {
        let Some(own) = &opened.own else {
            return Ok(());
        };
        crate::servertrust::prove(
            &(self.settings)(),
            &self.data_folder(),
            &opened.base,
            &escouade_cert::Proof::Known(own.fingerprint),
        )
        .await
        .map(|_| ())
    }

    /// « Rejoindre avec un code »: the team the code opens, its administrators and its six words. Nothing is asked of
    /// anyone yet, and no account is made.
    pub async fn code_card(&self, server: &str, code: &str) -> Result<CodeCardView, String> {
        let opened = self.read_card(server, code).await?;
        if !opened.typed {
            self.trust_card(&opened).await?;
        }
        let card = &opened.card.card;
        let team = hex::encode(card.team);
        let here = self.waits_or_in(&team).await;
        Ok(CodeCardView {
            here,
            team,
            name: card.name.clone(),
            server: opened.host.clone(),
            admins: admins_of(card),
            words: opened.words(),
            verify: card.verify_arrivals,
            compare: opened.typed,
        })
    }

    /// The team is on this device, not by a request that is over, and neither left nor erased (MT-4): one left is
    /// asked again by its code.
    async fn waits_or_in(&self, id: &str) -> bool {
        if self.known(id).is_err() || self.ended(id) {
            return false;
        }
        match self.team(id) {
            Ok(t) => matches!(t.lock().await.answer(), None | Some(Answer::Waiting)),
            Err(_) => true,
        }
    }

    /// « Demander à entrer »: the name and the message sealed for the administrators, the request bound to the code. A code
    /// typed goes with the six words the newcomer compared (`compared`): the server is asked for the card again here, and
    /// what goes is for the team of those words alone.
    pub async fn ask_by_code(
        &self,
        server: &str,
        code: &str,
        name: &str,
        message: &str,
        compared: Option<&[String]>,
    ) -> Result<TeamView, String> {
        let intro = Intro {
            name: name.to_string(),
            message: message.to_string(),
        }
        .cleaned();
        if intro.name.is_empty() {
            return Err("Donne ton nom : c’est lui que les administrateurs reconnaîtront.".into());
        }
        let opened = self.read_card(server, code).await?;
        if opened.typed {
            match compared {
                None => {
                    return Err(tr!(
                        "Compare d’abord les six mots de l’équipe avec un de ses administrateurs, ou demande-lui le lien.",
                        "First compare the team’s six words with one of its administrators, or ask them for the link."
                    ))
                }
                Some(words) if words != opened.words() => {
                    return Err(tr!(
                        "Ce serveur montre maintenant une autre équipe que celle des six mots comparés : rien n’a été envoyé. Préviens qui t’a donné le code.",
                        "This server now shows another team than the one of the six words you compared: nothing was sent. Tell whoever gave you the code."
                    ))
                }
                Some(_) => {}
            }
        }
        self.trust_card(&opened).await?;
        let fingerprint = opened.words();
        let Opened {
            base,
            host,
            code,
            card,
            ..
        } = opened;
        let id = hex::encode(card.card.team);
        if self.waits_or_in(&id).await {
            return Err(say(&TeamError::AlreadyInTeam));
        }
        if let Ok(k) = self.known(&id) {
            // Taken out of it (ESC-914): its copies stay until « Retirer de cet appareil ».
            if let Some(first) = k
                .over_first()
                .filter(|_| k.ended.as_deref() == Some("removed"))
            {
                return Err(first);
            }
            self.forget(&id).await?;
        }
        let setup = self.setup(&base, &host)?;
        let team = Team::ask_by_code(setup, &code, &card, &intro)
            .await
            .map_err(|e| say(&e))?;
        let known = Known {
            id: id.clone(),
            name: super::clean_name(&card.card.name, &host),
            base,
            host,
            fingerprint,
            recovery_confirmed: true,
            signer_name: intro.name,
            protocol: TEAM_PROTOCOL,
            ..Known::default()
        };
        let view = self.view_of(&known, Some(&team));
        self.add(known, team);
        Ok(view)
    }

    /// « Annuler la demande »: the server forgets it, and the team leaves this device. One let in meanwhile is said,
    /// and the team stays.
    pub async fn ask_cancel(&self, id: &str) -> Result<(), String> {
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            if t.asking().is_none() {
                return Err(say(&TeamError::RequestGone));
            }
            if t.answer() == Some(Answer::Waiting) {
                match t.cancel_request().await {
                    Ok(())
                    | Err(TeamError::Client(ClientError::SignInRefused | ClientError::NotInTeam)) =>
                        {}
                    // Answered at the same moment: let in, or refused.
                    Err(TeamError::Client(e)) if e.code() == Some("no_request") => {
                        if t.hear_answer(now() as i64).await.map_err(|e| say(&e))? == Answer::In {
                            drop(t);
                            let _ = self.sync(id).await;
                            return Err(
                                "Un administrateur vient de te faire entrer : tu es dans l’équipe."
                                    .into(),
                            );
                        }
                    }
                    Err(e) => return Err(say(&e)),
                }
            }
        }
        drop(team);
        self.forget(id).await
    }

    /// A team removed from this device with its request still waiting: withdrawn from the server if it answers, so that
    /// no administrator lets in a device that no longer has its keys.
    pub(super) async fn withdraw(t: &mut Team) {
        if t.answer() == Some(Answer::Waiting) {
            match tokio::time::timeout(WITHDRAW_WAIT, t.cancel_request()).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => log::info!("teams: a request not withdrawn: {}", say(&e)),
                Err(_) => log::info!("teams: a request not withdrawn: the server does not answer"),
            }
        }
    }

    /// The reading of a team this device asked to enter by a code: where its request stands, nothing of the team.
    pub(super) async fn hear_asking(&self, id: &str, t: &mut Team, plan: ReadPlan) -> Heard {
        if t.asking().is_none() {
            return Heard::Read(plan);
        }
        if !plan.reads(&teamcode::ARRIVAL_STREAM.0) {
            return Heard::Waits;
        }
        let admins = t.asking().map(|a| a.card.admins.clone());
        match t.hear_answer(now() as i64).await {
            Ok(Answer::In) => {
                self.touch(id);
                // The administrators the card named: known by name before any project says it.
                self.update(id, |k| {
                    for a in admins.into_iter().flatten().filter(|a| !a.name.is_empty()) {
                        k.arrived.entry(a.member).or_insert(a.name);
                    }
                });
                Heard::Read(ReadPlan::full())
            }
            Ok(_) => {
                self.touch(id);
                Heard::Waits
            }
            Err(e) => Heard::Failed(e),
        }
    }

    // === The administrator's device ===

    /// Where the requests not told yet go (the core's notification).
    pub fn set_requests_sink(&self, sink: RequestsSink) {
        *self.on_requests.lock() = Some(sink);
    }

    /// Where this device reads the name of its user.
    pub fn set_my_name(&self, name: MyName) {
        *self.my_name.lock() = Some(name);
    }

    /// The name of a member no project of the team says yet: this computer's user, or one it arrived with.
    pub(super) fn name_known(
        &self,
        id: &str,
        member: escouade_team::crypto::MemberId,
        mine: bool,
    ) -> Option<String> {
        let said = if mine {
            let name = self.my_name.lock().clone();
            name.map(|n| n().trim().to_string())
        } else {
            let arrived = self.known(id).ok()?.arrived;
            arrived.get(&hex::encode(member.0)).cloned()
        };
        said.filter(|n| !n.is_empty())
    }

    /// Reads the requests to enter after the team's streams, each checked on this device (an administrator's alone).
    /// An error is logged: the team's reading goes on.
    pub(super) async fn read_requests(&self, id: &str, t: &mut Team) {
        let ctx = self.code_context(id, t);
        match bycode::read(t, &ctx).await {
            Ok(list) => self.keep_requests(id, list),
            Err(e) => log::warn!("teams: the requests to enter not read: {}", say(&e)),
        }
    }

    fn keep_requests(&self, id: &str, list: Vec<Demand>) {
        let mut all = self.requests.lock();
        if list.is_empty() {
            all.remove(id);
        } else {
            all.insert(id.to_string(), list);
        }
    }

    /// The requests not told yet of a team just read, to the core.
    pub(super) fn tell_requests(&self, id: &str) {
        let waiting: Vec<String> = self
            .requests
            .lock()
            .get(id)
            .map(|l| l.iter().map(|d| hex::encode(d.id)).collect())
            .unwrap_or_default();
        let due = self
            .requests_told
            .lock()
            .entry(id.to_string())
            .or_default()
            .due(&waiting, Instant::now());
        if due.is_empty() {
            return;
        }
        let sink = self.on_requests.lock().clone();
        if let (Some(sink), Ok(known)) = (sink, self.known(id)) {
            sink(RequestsTold {
                team: id.to_string(),
                name: known.name,
                requests: due,
            });
        }
    }

    pub(super) fn forget_requests(&self, id: &str) {
        self.requests.lock().remove(id);
        self.requests_told.lock().remove(id);
    }

    /// The requests to enter a team as this device last read them (no server); none while the team is under an alarm.
    pub fn requests_view(&self, id: &str) -> Vec<EntryRequestView> {
        if self.known(id).is_ok_and(|k| k.alarm.is_some()) {
            return Vec::new();
        }
        self.requests
            .lock()
            .get(id)
            .map(|l| l.iter().map(request_view).collect())
            .unwrap_or_default()
    }

    /// An error of a gesture on a request: an alarm or the network is the team's, the rest is the gesture's alone.
    fn gesture_failed(&self, id: &str, e: TeamError) -> String {
        match &e {
            TeamError::RequestGone | TeamError::WordsNeeded | TeamError::Busy => say(&e),
            _ => self.failed(id, e),
        }
    }

    /// « Faire entrer »: the request of this id, checked again, let in with the code's role. With « Vérifier chaque
    /// arrivée », `words` is the suite chosen among the three, empty for « Aucune de ces suites »: another than the
    /// newcomer's refuses it.
    pub async fn request_admit(
        &self,
        id: &str,
        request: &str,
        words: Option<&str>,
    ) -> Result<EntryAnswer, String> {
        self.unblocked(id)?;
        let request = request_id(request)?;
        let who = self.requests.lock().get(id).and_then(|l| {
            l.iter()
                .find(|d| d.id == request)
                .map(|d| (hex::encode(d.member.0), d.name.clone()))
        });
        let team = self.team(id)?;
        let done = {
            let mut t = team.lock().await;
            let ctx = self.code_context(id, &mut t);
            let done = bycode::admit(&mut t, &ctx, request, words).await;
            // Whatever it gave, what waits now is read again: one gone leaves the list at once.
            if done.is_ok() {
                let _ = t.serve(now()).await;
            }
            self.read_requests(id, &mut t).await;
            done
        };
        (self.changed)();
        let done = done.map_err(|e| self.gesture_failed(id, e))?;
        if let (Entered::In, Some((member, name))) = (done, who) {
            self.update(id, |k| {
                k.arrived.insert(member, name);
            });
        }
        Ok(EntryAnswer {
            entered: done == Entered::In,
            team: self.view(id).await?,
        })
    }

    /// « Refuser », and « Refuser et bloquer ce compte » (`block`).
    pub async fn request_refuse(
        &self,
        id: &str,
        request: &str,
        block: bool,
    ) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let request = request_id(request)?;
        let team = self.team(id)?;
        let done = {
            let mut t = team.lock().await;
            let done = bycode::refuse(&mut t, request, block).await;
            self.read_requests(id, &mut t).await;
            done
        };
        (self.changed)();
        done.map_err(|e| self.gesture_failed(id, e))?;
        self.view(id).await
    }

    /// « Refuser toutes celles de l'ancien code ».
    pub async fn requests_refuse_old(&self, id: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let done = {
            let mut t = team.lock().await;
            let ctx = self.code_context(id, &mut t);
            let done = bycode::refuse_old(&mut t, &ctx).await;
            self.read_requests(id, &mut t).await;
            done
        };
        (self.changed)();
        done.map_err(|e| self.gesture_failed(id, e))?;
        self.view(id).await
    }
}

impl crate::core::Core {
    /// Requests to enter a team just came: the computer's notification and the phones' PWAs, outside the app both, so
    /// neither says the name nor the message of who asks. In front of the window, its badges are enough.
    pub(crate) fn team_requests_told(self: &Arc<Self>, told: RequestsTold) {
        use crate::agent::NotifyKind;
        let settings = self.settings.read().clone();
        if !settings.notify_for.allows(NotifyKind::Question) {
            return;
        }
        let body = match told.requests.len() {
            1 => tr!(
                "Une demande d’entrée attend dans « À toi ».",
                "A request to enter waits in “Your turn”."
            ),
            n => tr!(
                "{n} demandes d’entrée attendent dans « À toi ».",
                "{n} requests to enter wait in “Your turn”."
            ),
        };
        #[cfg(test)]
        self.alerts.lock().push(format!("{} | {body}", told.name));
        if self.host.attended() {
            return;
        }
        let key = match told.requests.as_slice() {
            [one] => Some(request_key(&told.team, one)),
            _ => None,
        };
        self.web_push_entry(&told.name, key);
        if settings.os_notifications {
            let weak = Arc::downgrade(self);
            self.host.notify(
                &told.name,
                &body,
                Box::new(move || {
                    if let Some(c) = weak.upgrade() {
                        c.hub
                            .emit(crate::model::UiEvent::InboxOpen { project_id: None });
                    }
                }),
            );
        }
    }
}

/// The requests read by `teams` told by `core`.
pub(crate) fn tell_core(teams: &Teams, core: &Arc<crate::core::Core>) {
    let core = Arc::downgrade(core);
    let of = core.clone();
    teams.set_my_name(Arc::new(move || {
        of.upgrade()
            .map(|core| core.settings.read().user_name.clone())
            .unwrap_or_default()
    }));
    teams.set_requests_sink(Arc::new(move |told| {
        if let Some(core) = core.upgrade() {
            core.team_requests_told(told);
        }
    }));
}

/// What names a request in the box « À toi ».
pub(crate) fn request_key(team: &str, request: &str) -> String {
    format!("teamadmission:{team}:{request}")
}

/// A request to enter a team by its code, as its line in « À toi » shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamRequestAsk {
    pub team: String,
    pub team_name: String,
    pub server: String,
    pub request: EntryRequestView,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_of_requests_is_told_once_and_the_rest_later() {
        let ids = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let t0 = Instant::now();
        let mut told = Told::default();
        assert!(told.due(&[], t0).is_empty());
        assert_eq!(told.due(&ids(&["a", "b"]), t0), ids(&["a", "b"]));
        // Asked again under another id at once, or a third one: kept back, then told together.
        let soon = t0 + Duration::from_secs(60);
        assert!(told.due(&ids(&["b", "c", "d"]), soon).is_empty());
        let later = t0 + TOLD_EVERY;
        assert_eq!(told.due(&ids(&["b", "c", "d"]), later), ids(&["c", "d"]));
        assert!(told
            .due(&ids(&["b", "c", "d"]), later + TOLD_EVERY)
            .is_empty());
    }
}

//! « Ajouter un appareil à mon compte » and « Retirer » in the core (MT-8, `docs/TEAM-MULTI.md` §3.3, §4.5): the menu of
//! a team server in Réglages › Serveurs. One short code on the device in the account, typed on the new one; one
//! comparison of six words; the new device is then in every team of the account on that server, and the pins of the
//! servers this device holds came with it. « Retirer » takes a device of the account out of all its teams.
//!
//! A device that is not admitted does not stay (ESC-909): words that differ, the window closed, the time over, the app
//! stopped meanwhile, it is taken out of the account on the server, its invitations dropped. What is to undo is written
//! down (`teams/account-pairings.json`) before the new device can enter: a server that does not answer is asked again at
//! each round of the watch, after a restart too, and the screen says what is still to do.
//!
//! The work is `escouade_team::account`'s; here, the teams of the server locked together (in the order of their ids),
//! the pins of the data folder, and the views.

use std::sync::Arc;

use escouade_team::account::{self, AccountAdmission, AccountPairState, AccountPairing};
use escouade_team::{ClientError, Error as TeamError, PairCode, Team};
use serde::{Deserialize, Serialize};

use super::{
    address, now, say, words_of, Known, Shared, TeamView, Teams, PAIR_WAIT, TEAM_PROTOCOL,
};

/// The device in the account, while its code is shown, then while the six words wait.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountPairView {
    /// `K7Q4M-2XZ8P`.
    pub code: String,
    pub server: String,
    pub expires_at: u64,
    /// `waiting` (the code shown), `sent` (the new device enters), `words` (its six words to compare), `admitted`,
    /// `refused`, `expired`, `wrongCode`.
    pub state: String,
    /// Refused or expired, the server did not answer: the new device is still in the account there, and is taken out as
    /// soon as the server answers.
    pub owed: bool,
    /// The six words, once every team's request came (`words`).
    pub words: Vec<String>,
    /// How many teams of the account the new device enters.
    pub teams: usize,
}

/// The new device, once it entered the account: its teams, and the six words its screen shows.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountJoinView {
    pub server: String,
    pub words: Vec<String>,
    pub teams: Vec<TeamView>,
    /// The pins of other servers the other device gave, kept here.
    pub pins: usize,
}

/// An account's pairing under way on this device, by the server's host.
pub(super) struct Under {
    pairing: AccountPairing,
    admission: Option<AccountAdmission>,
    state: String,
    /// When the pairing is over without an admission (seconds): the code's own end, then the time to compare the words.
    until: u64,
    owed: bool,
}

impl Under {
    fn waits(&self) -> bool {
        matches!(self.state.as_str(), "waiting" | "sent" | "words")
    }
}

/// A device that may have entered the account by a code of this one, and is not admitted.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Unsettled {
    base: String,
    host: String,
    /// The hash of the one-use right it enters by: what the server knows it by, no secret.
    grant: String,
    /// (team, invitation), hex.
    invitations: Vec<(String, String)>,
    /// Its window is open on this desktop: nothing to undo yet. Never so after a restart.
    #[serde(skip)]
    under_way: bool,
}

/// The devices not admitted, as kept on disk.
#[derive(Default)]
pub(super) struct Journal {
    entries: parking_lot::Mutex<Vec<Unsettled>>,
    /// One undoing at a time.
    turn: tokio::sync::Mutex<()>,
}

fn journal_file(root: &std::path::Path) -> std::path::PathBuf {
    root.join("account-pairings.json")
}

impl Journal {
    pub(super) fn read(root: &std::path::Path) -> Journal {
        let file = journal_file(root);
        let entries = match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                log::warn!("teams: {}: {e}", file.display());
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Journal {
            entries: parking_lot::Mutex::new(entries),
            turn: tokio::sync::Mutex::new(()),
        }
    }

    /// Changes the entries, on disk first in the order of the gestures.
    fn change(
        &self,
        root: &std::path::Path,
        f: impl FnOnce(&mut Vec<Unsettled>),
    ) -> Result<(), String> {
        let mut entries = self.entries.lock();
        f(&mut entries);
        let path = journal_file(root);
        if entries.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let tmp = path.with_extension("json.tmp");
        serde_json::to_vec_pretty(&*entries)
            .map_err(|e| e.to_string())
            .and_then(|b| std::fs::write(&tmp, b).map_err(|e| e.to_string()))
            .and_then(|()| std::fs::rename(&tmp, &path).map_err(|e| e.to_string()))
    }
}

fn pairs(invitations: &[([u8; 16], [u8; 16])]) -> Vec<(String, String)> {
    invitations
        .iter()
        .map(|(t, i)| (hex::encode(t), hex::encode(i)))
        .collect()
}

pub(super) type AccountPairings =
    parking_lot::Mutex<std::collections::BTreeMap<String, Arc<tokio::sync::Mutex<Under>>>>;

impl Teams {
    /// The teams of this device on `host`, open, in the order of their ids (they are locked in that order).
    pub(super) async fn teams_on(&self, host: &str) -> Vec<(String, Shared)> {
        let ids: Vec<(String, String)> = self
            .known
            .lock()
            .iter()
            .filter(|k| k.host.eq_ignore_ascii_case(host) && !k.legacy() && k.ended.is_none())
            .map(|k| (k.id.clone(), k.name.clone()))
            .collect();
        let mut out: Vec<(String, Shared)> = Vec::new();
        for (id, _) in ids {
            let Ok(t) = self.team(&id) else { continue };
            // One this device only asked to enter (MT-6) has nothing to give.
            let asking = t.lock().await.asking().is_some();
            if !asking {
                out.push((id, t));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn names_on(&self, host: &str) -> Vec<([u8; 16], String)> {
        self.known
            .lock()
            .iter()
            .filter(|k| k.host.eq_ignore_ascii_case(host))
            .filter_map(|k| {
                let mut id = [0u8; 16];
                hex::decode_to_slice(&k.id, &mut id).ok()?;
                Some((id, k.name.clone()))
            })
            .collect()
    }

    pub(super) fn data_folder(&self) -> std::path::PathBuf {
        self.root.parent().unwrap_or(&self.root).to_path_buf()
    }

    /// « Ajouter un appareil à mon compte »: a short code for the account of this device on `server`.
    pub async fn account_pair_start(&self, server: &str) -> Result<AccountPairView, String> {
        let (base, host) = address(server)?;
        if self.teams_on(&host).await.is_empty() {
            return Err("Cet appareil n’est dans aucune équipe de ce serveur.".into());
        }
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        // The code before it, if one was left there.
        self.account_pair_cancel(&host).await;
        let pairing = AccountPairing::start(&session, now())
            .await
            .map_err(|e| say(&e))?;
        // Written down before the code is shown: no device enters that this one would forget to take out.
        let entry = Unsettled {
            base,
            host: host.clone(),
            grant: hex::encode(pairing.grant),
            invitations: Vec::new(),
            under_way: true,
        };
        if let Err(e) = self.account_journal.change(&self.root, |j| j.push(entry)) {
            pairing.cancel(&session).await;
            return Err(format!("Rien n’est ajouté : {e}"));
        }
        let under = Under {
            until: pairing.expires_at,
            pairing,
            admission: None,
            state: "waiting".into(),
            owed: false,
        };
        let view = view_of(&under, &host);
        self.account_pairings
            .lock()
            .insert(host.clone(), Arc::new(tokio::sync::Mutex::new(under)));
        Ok(view)
    }

    /// The pairing with `grant` is over, the device admitted or never entered: nothing left to undo.
    fn settled(&self, grant: &str) {
        let done = self
            .account_journal
            .change(&self.root, |j| j.retain(|e| e.grant != grant));
        if let Err(e) = done {
            // Still written down, it is undone at the next launch: a device admitted would then leave the account, and is
            // added again. The other way round, one refused would stay.
            log::warn!("teams: an account's pairing not forgotten: {e}");
        }
    }

    /// Whether a device not admitted is still to be taken out of the account on `host`.
    pub(super) fn account_owed(&self, host: &str) -> bool {
        self.account_journal
            .entries
            .lock()
            .iter()
            .any(|e| !e.under_way && e.host.eq_ignore_ascii_case(host))
    }

    /// Takes the device of `grant` out of the account, its invitations with it. False: the server did not answer, and it
    /// stays written down for the watch.
    async fn give_up_device(&self, grant: &str) -> bool {
        let _turn = self.account_journal.turn.lock().await;
        let entry = {
            let mut entries = self.account_journal.entries.lock();
            let Some(e) = entries.iter_mut().find(|e| e.grant == grant) else {
                return true;
            };
            e.under_way = false;
            e.clone()
        };
        match self.undo(&entry).await {
            Ok(()) => {
                self.settled(grant);
                true
            }
            Err(TeamError::Client(ClientError::SignInRefused)) => {
                // This device is out of the account itself: it has nothing left to ask there, and the server takes a
                // device nobody admits out by itself.
                log::warn!("teams: a device not admitted left to the server: this one is out");
                self.settled(grant);
                true
            }
            Err(e) => {
                log::info!(
                    "teams: a device not admitted still to take out: {}",
                    say(&e)
                );
                false
            }
        }
    }

    async fn undo(&self, entry: &Unsettled) -> Result<(), TeamError> {
        let net = |e: String| TeamError::Client(ClientError::Net(e));
        let mut grant = [0u8; 32];
        hex::decode_to_slice(&entry.grant, &mut grant).map_err(|e| net(e.to_string()))?;
        let invitations: Vec<([u8; 16], [u8; 16])> = entry
            .invitations
            .iter()
            .filter_map(|(t, i)| Some((super::hex_id(t).ok()?, super::hex_id(i).ok()?)))
            .collect();
        let setup = self.setup(&entry.base, &entry.host).map_err(net)?;
        let Some(session) = account::session(&setup)? else {
            return Ok(());
        };
        let shared = self.teams_on(&entry.host).await;
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        account::give_up(&session, &grant, &invitations, &mut refs).await
    }

    /// The round of the watch: a pairing whose time is over ends, and every device still to take out is tried again.
    pub(crate) async fn settle_account_pairings(&self) {
        let under: Vec<(String, Arc<tokio::sync::Mutex<Under>>)> = self
            .account_pairings
            .lock()
            .iter()
            .map(|(h, u)| (h.clone(), u.clone()))
            .collect();
        for (_, u) in under {
            // One held is at a step, which sees its time itself.
            let Ok(mut u) = u.try_lock() else { continue };
            if u.waits() && now() >= u.until {
                self.expire(&mut u).await;
            }
        }
        let owed: Vec<String> = self
            .account_journal
            .entries
            .lock()
            .iter()
            .filter(|e| !e.under_way)
            .map(|e| e.grant.clone())
            .collect();
        let mut moved = false;
        for grant in owed {
            moved |= self.give_up_device(&grant).await;
        }
        if moved {
            (self.changed)();
        }
    }

    /// The time of the pairing of `host` over now (the tests do not wait for it).
    #[cfg(test)]
    pub(crate) async fn account_pairing_out_of_time(&self, host: &str) {
        let under = self.account_pairings.lock().get(host).cloned();
        if let Some(u) = under {
            u.lock().await.until = 0;
        }
    }

    async fn expire(&self, u: &mut Under) {
        u.state = "expired".into();
        u.admission = None;
        u.owed = !self.give_up_device(&hex::encode(u.pairing.grant)).await;
        (self.changed)();
    }

    /// One step: the new device's try read, the answer sent; then its requests read in each team, and the six words.
    pub async fn account_pair_step(&self, server: &str) -> Result<AccountPairView, String> {
        let (base, host) = address(server)?;
        let under = self
            .account_pairings
            .lock()
            .get(&host)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour ce serveur.".to_string())?;
        let mut u = under.lock().await;
        if u.waits() && now() >= u.until {
            self.expire(&mut u).await;
        }
        if !matches!(u.state.as_str(), "waiting" | "sent") {
            u.owed = u.owed && self.account_owed(&host);
            return Ok(view_of(&u, &host));
        }
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let shared = self.teams_on(&host).await;
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        if u.state == "waiting" {
            let pins = crate::servertrust::pins_to_give(&self.data_folder());
            let names = self.names_on(&host);
            let state = u
                .pairing
                .step(&session, &mut refs, &names, &pins, now())
                .await;
            let grant = hex::encode(u.pairing.grant);
            let made = pairs(&u.pairing.invitations);
            if !made.is_empty() {
                let kept = self.account_journal.change(&self.root, |j| {
                    if let Some(e) = j.iter_mut().find(|e| e.grant == grant) {
                        e.invitations = made;
                    }
                });
                if let Err(e) = kept {
                    log::warn!("teams: the invitations of an account's pairing not kept: {e}");
                }
            }
            match state {
                Ok(AccountPairState::Waiting) => {}
                Ok(AccountPairState::Sent) => {
                    u.state = "sent".into();
                    u.until = now() + account::ADMISSION_SECS;
                }
                Ok(AccountPairState::WrongCode) => {
                    u.state = "wrongCode".into();
                    self.settled(&grant);
                }
                // The code is no more, or its answer was cut short (it has one): the device is given up.
                Err(e) if matches!(e, TeamError::CodeGone) || !u.pairing.invitations.is_empty() => {
                    log::info!("teams: an account's pairing over: {}", say(&e));
                    drop(refs);
                    drop(guards);
                    self.expire(&mut u).await;
                    return Ok(view_of(&u, &host));
                }
                Err(e) => return Err(say(&e)),
            }
        }
        if u.state == "sent" {
            for t in refs.iter_mut() {
                if let Err(e) = t.sync().await {
                    log::info!("teams: a team not read while a device enters the account: {e}");
                }
            }
            let read: Vec<&Team> = refs.iter().map(|t| &**t).collect();
            if let Some(a) = account::admission(&u.pairing.invitations, &read, now()) {
                u.admission = Some(a);
                u.state = "words".into();
            }
        }
        drop(refs);
        drop(guards);
        Ok(view_of(&u, &host))
    }

    /// « Les mots sont les mêmes »: the new device is admitted in every team, then on the server; other words, nothing.
    pub async fn account_pair_admit(
        &self,
        server: &str,
        words: &[String],
    ) -> Result<AccountPairView, String> {
        let (base, host) = address(server)?;
        let under = self
            .account_pairings
            .lock()
            .get(&host)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour ce serveur.".to_string())?;
        let mut u = under.lock().await;
        if u.waits() && now() >= u.until {
            self.expire(&mut u).await;
        }
        if u.state == "expired" {
            return Ok(view_of(&u, &host));
        }
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let admission = u
            .admission
            .clone()
            .ok_or_else(|| "Le nouvel appareil n’a pas encore demandé à entrer.".to_string())?;
        let shared = self.teams_on(&host).await;
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        let done = account::admit(
            &session,
            &u.pairing.grant,
            &admission,
            &words.join(" "),
            &mut refs,
            now(),
        )
        .await;
        drop(refs);
        drop(guards);
        match done {
            Ok(()) => {}
            Err(TeamError::DeviceTooLate) => {
                self.expire(&mut u).await;
                return Ok(view_of(&u, &host));
            }
            // Cut short: the gesture goes on from there, or the window closed undoes it.
            Err(e) => return Err(say(&e)),
        }
        self.settled(&hex::encode(u.pairing.grant));
        u.state = "admitted".into();
        (self.changed)();
        Ok(view_of(&u, &host))
    }

    /// « Les mots diffèrent »: every invitation of the pairing cancelled, the administrators told, and the device taken
    /// out of the account.
    pub async fn account_pair_refuse(&self, server: &str) -> Result<AccountPairView, String> {
        let (_, host) = address(server)?;
        let under = self
            .account_pairings
            .lock()
            .get(&host)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour ce serveur.".to_string())?;
        let mut u = under.lock().await;
        let shared = self.teams_on(&host).await;
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        if let Err(e) = account::refuse(&u.pairing.invitations, &mut refs, now()).await {
            log::info!(
                "teams: a device refused, its teams not all told: {}",
                say(&e)
            );
        }
        drop(refs);
        drop(guards);
        u.state = "refused".into();
        u.admission = None;
        u.owed = !self.give_up_device(&hex::encode(u.pairing.grant)).await;
        (self.changed)();
        Ok(view_of(&u, &host))
    }

    /// The code given up (the window closed): a device that entered meanwhile is taken out.
    pub async fn account_pair_cancel(&self, server: &str) {
        let Ok((base, host)) = address(server) else {
            return;
        };
        let removed = self.account_pairings.lock().remove(&host);
        let Some(under) = removed else {
            return;
        };
        let u = under.lock().await;
        if let Ok(Some(session)) = self
            .setup(&base, &host)
            .map(|s| account::session(&s).ok().flatten())
        {
            u.pairing.cancel(&session).await;
        }
        let grant = hex::encode(u.pairing.grant);
        if u.state == "waiting" && u.pairing.invitations.is_empty() {
            // Nothing was answered to anyone.
            self.settled(&grant);
        } else if u.waits() {
            self.give_up_device(&grant).await;
            (self.changed)();
        }
    }

    /// The account of `host` leaves this device: what is left to undo there is tried a last time.
    pub(super) async fn forget_account_pairings(&self, host: &str) {
        self.account_pairings.lock().remove(host);
        let grants: Vec<String> = self
            .account_journal
            .entries
            .lock()
            .iter()
            .filter(|e| e.host.eq_ignore_ascii_case(host))
            .map(|e| e.grant.clone())
            .collect();
        for grant in grants {
            if !self.give_up_device(&grant).await {
                log::warn!("teams: a device not admitted left to the server, which takes it out");
                self.settled(&grant);
            }
        }
    }

    /// The new device: the server's address and the code the other device shows. It enters the account and every
    /// team the other device is in there; the server's pin, and those of the other servers, come by the PAKE (§4.5):
    /// a server's own certificate is checked against it before anything secret is sent, never trusted on first sight.
    pub async fn account_join(&self, server: &str, code: &str) -> Result<AccountJoinView, String> {
        let (base, host) = address(server)?;
        let code = PairCode::parse(code)
            .map_err(|_| "Un code fait 10 caractères, lettres et chiffres.".to_string())?;
        let settings = (self.settings)();
        let data = self.data_folder();
        // The PAKE's messages carry nothing secret: a server's own certificate not pinned yet is spoken to, for them
        // alone, pinned in memory to what it presents; its pin comes in the answer, and is checked against it.
        let (transport, seen) = self.first_transport(&base, &host).await?;
        let gift = account::fetch_gift(&*transport, &code, PAIR_WAIT)
            .await
            .map_err(|e| say(&e))?;
        let origin = escouade_cert::verify::origin_of(&base).unwrap_or_default();
        if let Some(own) = &seen {
            let given = gift
                .pins
                .iter()
                .find(|p| p.origin == origin)
                .ok_or_else(|| "Ton autre appareil n’a pas l’empreinte de ce serveur : rien n’a été envoyé. Ajoute d’abord ce serveur sur ton autre appareil.".to_string())?;
            if given.fingerprint != own.fingerprint.0 {
                return Err("Le certificat que présente ce serveur n’est pas celui que connaît ton autre appareil : rien n’a été envoyé. Vérifie que c’est bien ton serveur.".into());
            }
            crate::servertrust::prove(
                &settings,
                &data,
                &base,
                &escouade_cert::Proof::Known(escouade_cert::Fingerprint(given.fingerprint)),
            )
            .await?;
        }
        let pins = crate::servertrust::keep_given_pins(&data, &gift.pins, &origin);
        let setup = self.setup(&base, &host)?;
        let (_, teams) = account::enter(&setup, &gift).await.map_err(|e| say(&e))?;
        let read: Vec<&Team> = teams.iter().collect();
        let words = account::waiting_code(&read)
            .map(|c| words_of(c.words()))
            .unwrap_or_default();
        let mut views = Vec::new();
        for team in teams {
            let id = hex::encode(team.id());
            let name = gift
                .teams
                .iter()
                .find(|g| g.team == team.id())
                .map(|g| g.name.clone())
                .unwrap_or_default();
            let known = Known {
                id: id.clone(),
                name: super::clean_name(&name, &host),
                base: base.clone(),
                host: host.clone(),
                fingerprint: team
                    .fingerprint()
                    .map(|f| words_of(f.words()))
                    .unwrap_or_default(),
                recovery_confirmed: true,
                protocol: TEAM_PROTOCOL,
                ..Known::default()
            };
            views.push(self.view_of(&known, Some(&team)));
            self.add(known, team);
        }
        Ok(AccountJoinView {
            server: host,
            words,
            teams: views,
            pins,
        })
    }

    /// « Retirer » a device of the account on `server`: the server cuts it first, out of every team; then a commit in
    /// each team of this device takes it out of the group, and the keys turn. Answers the account as it is now.
    pub async fn account_remove_device(
        &self,
        server: &str,
        device: &str,
    ) -> Result<super::ServerAccountView, String> {
        let (base, host) = address(server)?;
        let mut id = [0u8; 16];
        hex::decode_to_slice(device.trim(), &mut id)
            .map_err(|_| "Cet appareil n’existe pas.".to_string())?;
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let shared = self.teams_on(&host).await;
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        account::remove_device(&session, id, &mut refs)
            .await
            .map_err(|e| say(&e))?;
        drop(refs);
        drop(guards);
        (self.changed)();
        self.server_account(&host).await
    }
}

fn view_of(u: &Under, host: &str) -> AccountPairView {
    AccountPairView {
        code: u.pairing.code.shown(),
        server: host.to_string(),
        expires_at: u.pairing.expires_at,
        state: u.state.clone(),
        owed: u.owed,
        words: u
            .admission
            .as_ref()
            .map(|a| words_of(a.code.words()))
            .unwrap_or_default(),
        teams: u.pairing.invitations.len(),
    }
}

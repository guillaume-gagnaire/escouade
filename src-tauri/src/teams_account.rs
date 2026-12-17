//! « Ajouter un appareil à mon compte » and « Retirer » in the core (MT-8, `docs/TEAM-MULTI.md` §3.3, §4.5): the menu of
//! a team server in Réglages › Serveurs. One short code on the device in the account, typed on the new one; one
//! comparison of six words; the new device is then in every team of the account on that server, and the pins of the
//! servers this device holds came with it. « Retirer » takes a device of the account out of all its teams.
//!
//! The work is `escouade_team::account`'s; here, the teams of the server locked together (in the order of their ids),
//! the pins of the data folder, and the views.

use std::sync::Arc;

use escouade_team::account::{self, AccountAdmission, AccountPairState, AccountPairing};
use escouade_team::{HttpTransport, PairCode, Team, Transport};
use serde::Serialize;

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
    /// `refused`, `wrongCode`.
    pub state: String,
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
}

pub(super) type AccountPairings =
    parking_lot::Mutex<std::collections::BTreeMap<String, Arc<tokio::sync::Mutex<Under>>>>;

impl Teams {
    /// The teams of this device on `host`, open, in the order of their ids (they are locked in that order).
    fn teams_on(&self, host: &str) -> Vec<(String, Shared)> {
        let ids: Vec<(String, String)> = self
            .known
            .lock()
            .iter()
            .filter(|k| k.host.eq_ignore_ascii_case(host) && !k.legacy() && k.ended.is_none())
            .map(|k| (k.id.clone(), k.name.clone()))
            .collect();
        let mut out: Vec<(String, Shared)> = ids
            .into_iter()
            .filter_map(|(id, _)| self.team(&id).ok().map(|t| (id, t)))
            .collect();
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

    fn data_folder(&self) -> std::path::PathBuf {
        self.root.parent().unwrap_or(&self.root).to_path_buf()
    }

    /// « Ajouter un appareil à mon compte »: a short code for the account of this device on `server`.
    pub async fn account_pair_start(&self, server: &str) -> Result<AccountPairView, String> {
        let (base, host) = address(server)?;
        if self.teams_on(&host).is_empty() {
            return Err("Cet appareil n’est dans aucune équipe de ce serveur.".into());
        }
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let pairing = AccountPairing::start(&session, now())
            .await
            .map_err(|e| say(&e))?;
        let under = Under {
            pairing,
            admission: None,
            state: "waiting".into(),
        };
        let view = view_of(&under, &host);
        let old = self
            .account_pairings
            .lock()
            .insert(host.clone(), Arc::new(tokio::sync::Mutex::new(under)));
        if let Some(old) = old {
            let old = old.lock().await;
            old.pairing.cancel(&session).await;
        }
        Ok(view)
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
        let setup = self.setup(&base, &host)?;
        let session = account::session(&setup)
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let shared = self.teams_on(&host);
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
                .await
                .map_err(|e| say(&e))?;
            u.state = match state {
                AccountPairState::Waiting => "waiting",
                AccountPairState::Sent => "sent",
                AccountPairState::WrongCode => "wrongCode",
            }
            .into();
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

    /// « Les mots sont les mêmes »: the new device is admitted in every team; other words, nothing.
    pub async fn account_pair_admit(
        &self,
        server: &str,
        words: &[String],
    ) -> Result<AccountPairView, String> {
        let (_, host) = address(server)?;
        let under = self
            .account_pairings
            .lock()
            .get(&host)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour ce serveur.".to_string())?;
        let mut u = under.lock().await;
        let admission = u
            .admission
            .clone()
            .ok_or_else(|| "Le nouvel appareil n’a pas encore demandé à entrer.".to_string())?;
        let shared = self.teams_on(&host);
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        account::admit(&admission, &words.join(" "), &mut refs, now())
            .await
            .map_err(|e| say(&e))?;
        drop(refs);
        drop(guards);
        u.state = "admitted".into();
        (self.changed)();
        Ok(view_of(&u, &host))
    }

    /// « Les mots diffèrent »: every invitation of the pairing cancelled, the administrators told.
    pub async fn account_pair_refuse(&self, server: &str) -> Result<AccountPairView, String> {
        let (_, host) = address(server)?;
        let under = self
            .account_pairings
            .lock()
            .get(&host)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour ce serveur.".to_string())?;
        let mut u = under.lock().await;
        let shared = self.teams_on(&host);
        let mut guards = Vec::new();
        for (_, t) in &shared {
            guards.push(t.lock().await);
        }
        let mut refs: Vec<&mut Team> = guards.iter_mut().map(|g| &mut **g).collect();
        account::refuse(&u.pairing.invitations, &mut refs, now())
            .await
            .map_err(|e| say(&e))?;
        drop(refs);
        drop(guards);
        u.state = "refused".into();
        Ok(view_of(&u, &host))
    }

    /// The code given up (the window closed).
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
        let (transport, seen): (Arc<dyn Transport>, Option<escouade_cert::Own>) =
            if base.starts_with("https://") {
                match crate::servertrust::reach(&settings, &data, &base).await? {
                    escouade_cert::client::Reached::Ready(_) => (self.transport(&base)?, None),
                    escouade_cert::client::Reached::NeedsProof { own, .. } => {
                        let ready = crate::servertrust::client_seen(&settings, &base, &own)?;
                        let net = crate::tls::Net::of(&settings);
                        let t = HttpTransport::new(
                            &base,
                            ready.client,
                            ready.tls,
                            crate::tls::proxy_for(&net, &host),
                        )
                        .map_err(|e| e.to_string())?;
                        (Arc::new(t), Some(own))
                    }
                }
            } else {
                (self.transport(&base)?, None)
            };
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
        let shared = self.teams_on(&host);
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
        words: u
            .admission
            .as_ref()
            .map(|a| words_of(a.code.words()))
            .unwrap_or_default(),
        teams: u.pairing.invitations.len(),
    }
}

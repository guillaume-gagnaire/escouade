//! What a team asks of who runs its server (MT-10, `docs/TEAM-MULTI.md` §13): the removal of the entry that blocks it and
//! the server's audit key in its register, by its administrators; its recovery, by the holder of its recovery key.
//!
//! **The token of a recovery** is drawn here, kept in the keychain, and leaves this device only once granted, to enrol it:
//! neither the operator nor the server sees it before, and no view carries it.

use escouade_team::server::{self, check_of, RecoveryToken};
use escouade_team::wire::RecoveryAnswer;
use escouade_team::Team;
use serde::{Deserialize, Serialize};

use super::team_server::told;
use super::{hex_id, now, say, Created, DropAsked, FoundTeamView, RecoverChoice, TeamView, Teams};
use crate::servertrust;

/// How long a recovery asked is kept here: as long as the server keeps it.
const RECOVERY_KEPT: u64 = 7 * 24 * 3600;

/// A recovery this device asked for (« Récupérer une équipe »), while it waits.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryPendingView {
    pub id: String,
    pub server: String,
    pub team: String,
    /// The eight characters the operator sees too.
    pub check: String,
    pub asked_at: u64,
    /// `waiting`, `granted`, `refused`; `needsProof` when nothing was sent: the server has its own certificate, its
    /// fingerprint is to paste.
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingRecovery {
    /// The SHA-256 of the token, hex.
    id: String,
    base: String,
    host: String,
    team: String,
    asked_at: u64,
    state: String,
}

impl PendingRecovery {
    fn view(&self) -> RecoveryPendingView {
        let hash = hex::decode(&self.id).unwrap_or_default();
        RecoveryPendingView {
            id: self.id.clone(),
            server: self.host.clone(),
            team: self.team.clone(),
            check: check_of(&hash),
            asked_at: self.asked_at,
            state: self.state.clone(),
        }
    }
}

/// Where the token of a recovery is kept.
fn token_name(id: &str) -> String {
    format!("escouade-team.recovery.{}", &id[..id.len().min(32)])
}

impl Teams {
    /// « Demander à l'opérateur de la retirer »: an administrator names the entry that blocks the team (or a project's
    /// stream, hex) to the server's operator, by the digest this device reads of it.
    pub async fn ask_drop(
        &self,
        id: &str,
        project: Option<&str>,
        seq: u64,
    ) -> Result<TeamView, String> {
        let team = self.team(id)?;
        let stream = project.map(hex_id).transpose()?;
        {
            let t = team.lock().await;
            if !t.is_admin().unwrap_or(false) {
                return Err(tr!(
                    "Seul un administrateur de l’équipe peut le faire.",
                    "Only an administrator of the team can do it."
                ));
            }
            match t.client().ask_drop(stream.as_ref(), seq).await {
                Ok(()) => {}
                Err(escouade_team::Error::Client(e)) => return Err(told(e)),
                Err(escouade_team::Error::Refused(_)) => {
                    return Err(tr!(
                        "Cette entrée n’est plus sur le serveur : relis l’équipe.",
                        "This entry is no longer on the server: read the team again."
                    ))
                }
                Err(e) => return Err(say(&e)),
            }
        }
        let asked = DropAsked {
            project: project.map(str::to_string),
            seq,
        };
        self.update(id, |k| {
            if !k.drops_asked.contains(&asked) {
                k.drops_asked.push(asked);
            }
        });
        (self.changed)();
        self.view(id).await
    }

    /// The requests of this device that the operator has answered (removed or left) wait no more: they may be asked
    /// again. Read after each reading of the team while some wait.
    pub(super) async fn read_drops_asked(&self, id: &str, t: &Team) {
        if self.known(id).is_ok_and(|k| k.drops_asked.is_empty()) {
            return;
        }
        match t.client().blocked().await {
            Ok(waiting) => self.update(id, |k| {
                k.drops_asked.retain(|a| {
                    waiting
                        .iter()
                        .any(|w| w.seq == a.seq && w.project.as_ref().map(hex::encode) == a.project)
                })
            }),
            Err(e) => log::info!("teams: what the operator was asked not read: {e}"),
        }
    }

    /// The server's audit key written in the team's register by one of its administrators, read from the server itself.
    pub async fn audit_inscribe_server(&self, id: &str) -> Result<(), String> {
        let team = self.team(id)?;
        let key = {
            let t = team.lock().await;
            t.client().audit_key().await.map_err(told)?
        };
        self.audit_server_key(id, &key.emitter, &key.public_key)
            .await?;
        (self.changed)();
        Ok(())
    }

    // === « Récupérer une équipe » ===

    fn recoveries_file(&self) -> std::path::PathBuf {
        self.root.join("recoveries.json")
    }

    fn pending_recoveries(&self) -> Vec<PendingRecovery> {
        let all: Vec<PendingRecovery> = std::fs::read(self.recoveries_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let (kept, over): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|r| r.asked_at + RECOVERY_KEPT > now());
        for r in over {
            let name = token_name(&r.id);
            if let Ok(Some((token, _))) = self.vault().get(&name) {
                let _ = Team::drop_seat(&self.rescue_vault(), &token);
            }
            let _ = self.vault().delete(&name);
        }
        kept
    }

    fn save_recoveries(&self, all: &[PendingRecovery]) -> Result<(), String> {
        let path = self.recoveries_file();
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, bytes)
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Asks who runs `server` to let the team `team` (its id, on the rescue sheet) be recovered on this device.
    /// `pasted`: the fingerprint of a server's own certificate this device does not pin yet. Asked again for the same
    /// team, the request under way is given back.
    pub async fn recovery_ask(
        &self,
        server: &str,
        team: &str,
        pasted: Option<&str>,
    ) -> Result<RecoveryPendingView, String> {
        let (mut base, host) = self.base_for(server)?;
        let typed: String = team
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        let team = hex_id(&typed).map_err(|_| {
            tr!(
                "Ce n’est pas l’identifiant d’une équipe : 32 chiffres et lettres de a à f, sur la feuille de secours.",
                "This is not a team’s id: 32 digits and letters from a to f, on the rescue sheet."
            )
        })?;
        let under_way = self
            .pending_recoveries()
            .into_iter()
            .find(|r| r.host == host && r.team == typed && r.state != "refused");
        if let Some(r) = under_way {
            return Ok(r.view());
        }
        if self.unproved(&base).await? {
            // A loopback typed without its scheme is tried in https too once proved.
            let Some(p) = pasted.filter(|p| !p.trim().is_empty()) else {
                return Ok(RecoveryPendingView {
                    id: String::new(),
                    server: host,
                    team: typed,
                    check: String::new(),
                    asked_at: 0,
                    state: "needsProof".into(),
                });
            };
            self.reprove(&base, p).await?;
            base = self.base_for(&base)?.0;
        }
        let token = RecoveryToken::draw().map_err(|e| say(&e))?;
        let transport = self.transport(&base)?;
        let asked = PendingRecovery {
            id: hex::encode(token.hash()),
            base,
            host,
            team: typed,
            asked_at: now(),
            state: "waiting".into(),
        };
        // Kept before it is asked: an answer never comes for a token this device lost.
        self.vault()
            .put(&token_name(&asked.id), token.secret())
            .map_err(|e| say(&e))?;
        if let Err(e) = server::ask_recovery(&*transport, &team, &token).await {
            let _ = self.vault().delete(&token_name(&asked.id));
            return Err(told(e));
        }
        let mut all = self.pending_recoveries();
        all.retain(|r| !(r.host == asked.host && r.team == asked.team));
        let view = asked.view();
        all.push(asked);
        self.save_recoveries(&all)?;
        (self.changed)();
        Ok(view)
    }

    /// Whether `base`'s server has a certificate of its own that this device does not pin: its fingerprint is to prove.
    async fn unproved(&self, base: &str) -> Result<bool, String> {
        if !base.starts_with("https://") || servertrust::pinned_key(&self.data(), base).is_some() {
            return Ok(false);
        }
        let settings = (self.settings)();
        Ok(servertrust::presented(&settings, base).await?.is_some())
    }

    /// The recoveries this device asked for, with the operator's answer. A server that does not answer leaves the last
    /// one read.
    pub async fn recoveries(&self) -> Vec<RecoveryPendingView> {
        let mut all = self.pending_recoveries();
        let mut moved = false;
        for r in all.iter_mut().filter(|r| r.state == "waiting") {
            let Ok(Some((token, _))) = self.vault().get(&token_name(&r.id)) else {
                continue;
            };
            let Ok(transport) = self.transport(&r.base) else {
                continue;
            };
            let token = RecoveryToken::kept(&token);
            r.state = match server::recovery_state(&*transport, &token).await {
                Ok(RecoveryAnswer::Granted) => "granted",
                Ok(RecoveryAnswer::Refused) => "refused",
                Ok(RecoveryAnswer::Waiting) => continue,
                Err(e) => {
                    log::info!("teams: the answer to a recovery not read: {e}");
                    continue;
                }
            }
            .into();
            moved = true;
        }
        if moved {
            if let Err(e) = self.save_recoveries(&all) {
                log::warn!("teams: a recovery not kept: {e}");
            }
        }
        all.iter().map(PendingRecovery::view).collect()
    }

    /// The recovery `id` this device asked for, and its token.
    fn asked(&self, id: &str) -> Result<(PendingRecovery, RecoveryToken), String> {
        let gone = || {
            tr!(
                "Cette récupération n’est plus demandée ici : demande-la de nouveau.",
                "This recovery is no longer asked here: ask for it again."
            )
        };
        let asked = self.pending_recoveries().into_iter().find(|r| r.id == id);
        let asked = asked.ok_or_else(gone)?;
        // Refused before the token leaves: it enrols once.
        self.may_recover(&asked.team)?;
        let (token, _) = self
            .vault()
            .get(&token_name(id))
            .map_err(|e| say(&e))?
            .ok_or_else(gone)?;
        Ok((asked, RecoveryToken::kept(&token)))
    }

    /// The recovery `id`, granted: the state of the team the words open on its server, nothing written to it. Read as
    /// many times as wanted: the request serves until the team is back, or until it is forgotten.
    pub async fn recover_look_asked(
        &self,
        id: &str,
        words: &str,
        team_words: &str,
    ) -> Result<FoundTeamView, String> {
        let (asked, token) = self.asked(id)?;
        self.recover_look(&asked.base, token.secret(), words, team_words)
            .await
    }

    /// The recovery `id`, granted, its state seen: the 24 words and the team's six words bring the team back on this
    /// device, without those `choice` takes out.
    pub async fn recover_asked(
        &self,
        id: &str,
        words: &str,
        team_words: &str,
        name: &str,
        choice: &RecoverChoice,
    ) -> Result<Created, String> {
        let (asked, token) = self.asked(id)?;
        let made = self
            .recover(&asked.base, token.secret(), words, team_words, name, choice)
            .await?;
        self.recovery_forget(id).await?;
        Ok(made)
    }

    /// The request taken away from this device: its token is forgotten, the server's copy dies of itself, and the place
    /// its reading took on the server is given back.
    pub async fn recovery_forget(&self, id: &str) -> Result<(), String> {
        let mut all = self.pending_recoveries();
        let gone = all.iter().find(|r| r.id == id).cloned();
        let token = self.vault().get(&token_name(id)).ok().flatten();
        all.retain(|r| r.id != id);
        self.save_recoveries(&all)?;
        self.vault().delete(&token_name(id)).map_err(|e| say(&e))?;
        (self.changed)();
        if let (Some(r), Some((token, _))) = (gone, token) {
            let given_up = match self.rescue_setup(&r.base, &r.host) {
                Ok(rescue) => Team::give_up_recovery(&rescue, &token)
                    .await
                    .map_err(|e| say(&e)),
                Err(e) => Err(e),
            };
            if let Err(e) = given_up {
                log::info!("teams: the place of a recovery stays on its server: {e}");
            }
        }
        Ok(())
    }
}

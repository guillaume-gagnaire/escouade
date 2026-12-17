//! « Retirer » a person from the team (ESC-910, ESC-914): an administrator's gesture, the desktop's alone.
//! `escouade-team` takes them out, on the server first; here is what the app adds:
//!
//! - **The gesture ends.** What was asked is written down ([`Removing`]) before anything goes; cut midway (the network,
//!   a 429, the app closed), it ends when the gesture is asked again, or by itself after the next reading of the team
//!   ([`Teams::finish_removals`]), the team code with it. A removal the server never heard of is not done later behind
//!   the administrator's back: it is forgotten.
//! - **Done once the server says so** (ESC-917). The person out of the group, the server's list read again may still show
//!   a device of theirs, or not be read: it is said (`server_error`), and tried again until it shows none.
//! - **The other side.** A team whose server no longer has this device in it, its account still there, is over on this
//!   device (`ended`: `removed`): nothing of it is read nor applies, its copies stay until « Retirer de cet appareil ».

use escouade_team::crypto::{MemberId, Role};
use escouade_team::{teamcode, ClientError, Error as TeamError, Team};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use super::{hex_id, now, say, CodeGesture, TeamView, Teams};

/// Between two tries of a removal that is not ended, after a reading of the team.
const AGAIN: Duration = Duration::from_secs(60);

/// A removal under way, as `teams.json` keeps it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Removing {
    /// Their id in the roster (hex).
    pub member: String,
    /// The team code is replaced with them.
    pub new_code: bool,
    /// The generation of the code in force when it was asked: one after it is the code replaced.
    pub code: Option<u32>,
}

/// What « Retirer » gave: the person is out; `code_error` says why the team code is not replaced yet, when it was asked
/// (it will be after a next reading), `server_error` why the server is not known to have let go of all their devices yet
/// (it is tried again the same way).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemberRemoved {
    pub team: TeamView,
    pub code_error: Option<String>,
    pub server_error: Option<String>,
}

fn generation(t: &Team) -> Option<u32> {
    let view = teamcode::view(t, now() as i64).ok()?;
    view.code.map(|c| c.generation)
}

/// Takes `member` out of the team. Out of the group, the server's list not checked or not clean yet: why (ESC-917).
async fn take_out(t: &mut Team, member: MemberId) -> Result<Option<TeamError>, TeamError> {
    match t.remove_member(member).await {
        Ok(_) => {
            let _ = t.serve(now()).await;
            Ok(None)
        }
        Err(e) if t.roster().is_ok_and(|r| r.role(&member).is_none()) => Ok(Some(e)),
        Err(e) => Err(e),
    }
}

impl Teams {
    /// « Retirer » on a person: every device of theirs goes out on the server, then they go out of the group (a new
    /// epoch). With `new_code`, the team code in force is replaced after: they may know it. The person is out whatever
    /// happens to the code. Someone out already is no error: what was left to do is done.
    pub async fn remove_member(
        &self,
        id: &str,
        member: &str,
        new_code: bool,
    ) -> Result<MemberRemoved, String> {
        let _one = self.removals.lock().await;
        self.unblocked(id)?;
        let not_in = || {
            tr!(
                "Cette personne n’est pas de l’équipe.",
                "This person is not of the team."
            )
        };
        let member = MemberId(hex_id(member.trim()).map_err(|_| not_in())?);
        let team = self.team(id)?;
        let (asked, done) = {
            let mut t = team.lock().await;
            if !t.is_admin().unwrap_or(false) {
                return Err(tr!(
                    "Seul un administrateur de l’équipe en retire quelqu’un.",
                    "Only an administrator of the team removes someone from it."
                ));
            }
            if member == t.identity().member {
                return Err(tr!(
                    "Pour partir toi-même, fais « Quitter » en bas de Membres.",
                    "To go yourself, use “Leave” at the bottom of Members."
                ));
            }
            if t.roster().map_err(|e| say(&e))?.role(&member) == Some(Role::Service) {
                return Err(not_in());
            }
            let asked = self.note_removal(id, &t, member, new_code);
            (asked, take_out(&mut t, member).await)
        };
        if let Err(e) | Ok(Some(e)) = &done {
            if self.no_longer_in(id, e).await {
                let view = self.over(id, Ok(()), "removed", say).await?;
                return Err(tr!(
                    "Un autre administrateur t’a retiré avant. Tu ne fais plus partie de l’équipe « {} ».",
                    "Another administrator removed you first. You are no longer in the team “{}”.",
                    view.name
                ));
            }
        }
        let left = match done {
            Ok(left) => left,
            Err(e) => return Err(self.failed(id, e)),
        };
        (self.changed)();
        let code_error = self.removal_code(id, &asked, left.is_none()).await.err();
        Ok(MemberRemoved {
            team: self.view(id).await?,
            code_error,
            server_error: left.as_ref().map(say),
        })
    }

    /// Writes down the removal of `member` before it starts, with what an earlier try of it asked.
    pub(super) fn note_removal(
        &self,
        id: &str,
        t: &Team,
        member: MemberId,
        new_code: bool,
    ) -> Removing {
        let there = t.roster().is_ok_and(|r| r.role(&member).is_some());
        let key = hex::encode(member.0);
        let before = self
            .known(id)
            .ok()
            .and_then(|k| k.removing.into_iter().find(|r| r.member == key));
        let asked = Removing {
            member: key,
            // Out already: the code asked the first time is still to be replaced.
            new_code: new_code || !there && before.as_ref().is_some_and(|b| b.new_code),
            code: match before {
                Some(b) if b.new_code => b.code,
                _ => generation(t),
            },
        };
        self.update(id, |k| {
            k.removing.retain(|r| r.member != asked.member);
            k.removing.push(asked.clone());
        });
        asked
    }

    fn removal_done(&self, id: &str, member: &str) {
        self.update(id, |k| k.removing.retain(|r| r.member != member));
    }

    /// The person is out: the code replaced when it was asked, unless it was since. Nothing is left to do then, once the
    /// server is `clean` of their devices.
    async fn removal_code(&self, id: &str, asked: &Removing, clean: bool) -> Result<(), String> {
        if asked.new_code {
            let now = {
                let team = self.team(id)?;
                let t = team.lock().await;
                generation(&t)
            };
            let replaced = asked.code.zip(now).is_some_and(|(was, now)| now > was);
            if !replaced {
                self.code_change(id, CodeGesture::Renew).await?;
            }
        }
        if clean {
            self.removal_done(id, &asked.member);
        } else {
            self.update(id, |k| {
                for r in k.removing.iter_mut().filter(|r| r.member == asked.member) {
                    r.new_code = false;
                }
            });
        }
        Ok(())
    }

    /// After a reading of the team that passed: ends the removals cut midway, those whose person is out and whose devices
    /// the server was not seen without too, at most once in a while ([`AGAIN`]). One the server never did is forgotten,
    /// the person stays until it is asked again.
    pub(super) async fn finish_removals(&self, id: &str) {
        let left = match self.known(id) {
            Ok(k) if !k.removing.is_empty() => k.removing,
            _ => return,
        };
        // The gesture is being made: it ends by itself.
        let Ok(mut tried) = self.removals.try_lock() else {
            return;
        };
        let Ok(team) = self.team(id) else { return };
        for asked in left {
            let Ok(member) = hex_id(&asked.member).map(MemberId) else {
                self.removal_done(id, &asked.member);
                continue;
            };
            let key = (id.to_string(), asked.member.clone());
            if tried.get(&key).is_some_and(|at| at.elapsed() < AGAIN) {
                continue;
            }
            tried.insert(key.clone(), Instant::now());
            let clean = {
                let mut t = team.lock().await;
                if !t.is_admin().unwrap_or(false) {
                    self.removal_done(id, &asked.member);
                    continue;
                }
                let there = t.roster().is_ok_and(|r| r.role(&member).is_some());
                let heard = match there {
                    true => t.out_on_the_server(member).await,
                    false => Ok(true),
                };
                let done = match heard {
                    Ok(true) => take_out(&mut t, member).await,
                    Ok(false) => {
                        self.removal_done(id, &asked.member);
                        continue;
                    }
                    Err(e) => Err(e),
                };
                match done {
                    Ok(left) => {
                        if let Some(e) = &left {
                            log::info!(
                                "teams: a removal not checked on the server yet: {}",
                                say(e)
                            );
                        }
                        left.is_none()
                    }
                    Err(e) => {
                        log::info!("teams: a removal not ended yet: {}", say(&e));
                        continue;
                    }
                }
            };
            match self.removal_code(id, &asked, clean).await {
                Ok(()) if clean => {
                    tried.remove(&key);
                    log::info!("teams: a removal cut midway is done");
                }
                Ok(()) => {}
                Err(e) => log::info!("teams: the code of a removal not replaced yet: {e}"),
            }
        }
    }

    /// Whether `e` says this device is out of a team it was in: its server refuses it there, and its account, which
    /// answers, is no longer in the team. Nothing is said of a server that does not answer, nor of a device that waits.
    pub(super) async fn no_longer_in(&self, id: &str, e: &TeamError) -> bool {
        if !matches!(e, TeamError::Client(ClientError::NotInTeam)) {
            return false;
        }
        let (Ok(team), Ok(known)) = (self.team(id), self.known(id)) else {
            return false;
        };
        {
            let t = team.lock().await;
            if t.asking().is_some() || t.epoch().is_err() {
                return false;
            }
        }
        let Ok(setup) = self.setup(&known.base, &known.host) else {
            return false;
        };
        match Team::account(&setup).await {
            Ok(Some(me)) => !me.teams.iter().any(|t| hex::encode(&t.team) == id),
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "teams_removal_tests.rs"]
mod tests;

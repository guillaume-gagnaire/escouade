//! The team code on this device (MT-5, `docs/TEAM-MULTI.md` §6.3, §7.1): read at each reading of the team after its
//! stream (an administrator's device keeps the card on the server in step: the code, the administrators, the requests
//! key, the server's pinned certificate); Membres › « Code d'équipe » and the team's Réglages, « Vérifier chaque arrivée » are
//! its gestures, the desktop's alone. The code never leaves the device but in its link and its invitation, copied by
//! the administrator.

use escouade_team::crypto::teamcode::CardAdmin;
use escouade_team::crypto::{Arrival, FounderPrint, Role, TeamCode};
use escouade_team::teamcode::{self, CodeLink, CodeView, Context, Expiry, Gesture, View};
use serde::Serialize;

use super::{now, say, Teams};

/// What Membres › « Code d'équipe » shows.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamCodeView {
    pub admin: bool,
    /// The team's name, as the invitation says it.
    pub name: String,
    /// The server as the link and the invitation say it: `team.acme.fr`.
    pub server: String,
    /// `escouade://team/code/<server>/<code>/<founder>`: None without a code this device reads.
    pub link: Option<String>,
    pub view: View,
}

/// The code that replaces `code`: the same role, the same time to live (an hour at least, the longest offered at most).
fn same_again(code: &CodeView, now: i64) -> Gesture {
    Gesture::New {
        role: code.role,
        expires: code
            .expires
            .map(|at| now + (at - code.set_at).clamp(3600, teamcode::ADMIN_CODE_MAX_SECS)),
    }
}

impl Teams {
    /// What the card says beside the code: the team's name on this device, its administrators by name, the server's
    /// pinned certificate (None for a server with a public certificate).
    pub(super) fn code_context(&self, id: &str, t: &mut escouade_team::Team) -> Context {
        let known = self.known(id).ok();
        let me = t.identity().member;
        let admins = t
            .people()
            .map(|people| {
                people
                    .into_iter()
                    .filter(|p| p.role == Role::Admin)
                    .map(|p| CardAdmin {
                        member: hex::encode(p.member.0),
                        name: p
                            .name
                            .or_else(|| self.name_known(id, p.member, p.member == me))
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let data = self.root.parent().unwrap_or(&self.root);
        Context {
            name: known.as_ref().map(|k| k.name.clone()).unwrap_or_default(),
            admins,
            server_cert: known
                .as_ref()
                .and_then(|k| crate::servertrust::pinned_key(data, &k.base)),
            now: now() as i64,
        }
    }

    /// Reads the stream of the arrivals after the team's stream; an administrator's device writes its key, wraps the
    /// pair and puts the card again when what it says changed. An error is logged: the team's reading goes on.
    pub(super) async fn read_code(&self, id: &str, t: &mut escouade_team::Team) {
        let ctx = self.code_context(id, t);
        if let Err(e) = teamcode::read(t, &ctx).await {
            log::warn!("teams: the team code not read: {}", say(&e));
        }
    }

    fn code_view(&self, id: &str, t: &escouade_team::Team, view: View) -> TeamCodeView {
        let server = self.known(id).map(|k| k.host).unwrap_or_default();
        let link = view
            .code
            .as_ref()
            .and_then(|c| TeamCode::parse(&c.compact).ok())
            .zip(t.roster().ok())
            .map(|(code, roster)| {
                CodeLink {
                    server: server.clone(),
                    code,
                    founder: Some(FounderPrint::of(&roster.genesis.owner_key)),
                }
                .to_url()
            });
        TeamCodeView {
            admin: t.is_admin().unwrap_or(false),
            name: self.known(id).map(|k| k.name).unwrap_or_default(),
            server,
            link,
            view,
        }
    }

    /// What this device knows of the team code, as last read (no request).
    pub async fn code_of(&self, id: &str) -> Result<TeamCodeView, String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        let view = teamcode::view(&t, now() as i64).map_err(|e| say(&e))?;
        Ok(self.code_view(id, &t, view))
    }

    /// A gesture of an administrator on the code: « Nouveau code », its role or expiry, « Désactiver », « Vérifier
    /// chaque arrivée ». Refused under an alarm of the team.
    pub async fn code_change(
        &self,
        id: &str,
        gesture: CodeGesture,
    ) -> Result<TeamCodeView, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        t.sync().await.map_err(|e| say(&e))?;
        let ctx = self.code_context(id, &mut t);
        let gesture = match gesture {
            CodeGesture::New { role, expiry } => Gesture::New {
                role,
                expires: expiry.for_role(role).at(ctx.now),
            },
            CodeGesture::Renew => {
                let read = teamcode::read(&mut t, &ctx).await.map_err(|e| say(&e))?;
                match &read.code {
                    Some(code) if !code.expired => same_again(code, ctx.now),
                    None if !read.holds || read.unreadable => {
                        return Err(tr!(
                            "Cet appareil ne lit pas encore le code d’équipe.",
                            "This device does not read the team code yet."
                        ))
                    }
                    // No code opens the team: nothing to replace.
                    _ => return Ok(self.code_view(id, &t, read)),
                }
            }
            CodeGesture::Settings { role, expiry } => {
                let kept = teamcode::view(&t, ctx.now)
                    .map_err(|e| say(&e))?
                    .code
                    .and_then(|c| c.expires);
                Gesture::Settings {
                    role,
                    expires: match expiry {
                        Some(e) => e.for_role(role).at(ctx.now),
                        // A code kept for good becomes one for administrators: it stops from now on.
                        None => kept.or(Expiry::Never.for_role(role).at(ctx.now)),
                    },
                }
            }
            CodeGesture::Disable => Gesture::Disable,
            CodeGesture::Verify(on) => Gesture::Verify(on),
        };
        let view = teamcode::change(&mut t, &ctx, gesture)
            .await
            .map_err(|e| say(&e))?;
        let shown = self.code_view(id, &t, view);
        drop(t);
        (self.changed)();
        Ok(shown)
    }

    /// « Vérifier chaque arrivée » as the team's stream says it, last read (off until an administrator turns it on).
    pub async fn verifies_arrivals(&self, id: &str) -> Result<bool, String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        teamcode::verifies_arrivals(&t).map_err(|e| say(&e))
    }
}

/// A gesture of the panel. `Settings` with no expiry keeps the one the code has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeGesture {
    New {
        role: Arrival,
        expiry: Expiry,
    },
    Settings {
        role: Arrival,
        expiry: Option<Expiry>,
    },
    /// The code in force replaced by one of the same role and the same time to live; nothing without one.
    Renew,
    Disable,
    Verify(bool),
}

//! « Récupérer une équipe », in two steps (`docs/TEAM-SERVER.md` §3.5): the state found on the server is read and shown
//! first, its date, its members and their devices, without writing anything; then the team comes back without those the
//! person took out, who are out before anything is written. A recovery of a state nobody was shown is refused.

use std::collections::BTreeSet;

use escouade_team::crypto::{DeviceId, MemberId};
use escouade_team::recovery::{Against, Choice, Found, FoundMember};
use escouade_team::{Error as TeamError, Team};
use serde::{Deserialize, Serialize};

use super::{
    address, clean_name, hex_id, now, role_name, say, words_of, Created, Known, Teams,
    TEAM_PROTOCOL,
};

/// A device of the state found.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FoundDeviceView {
    pub id: String,
    /// `desktop`, `phone`, `server` or `unknown`.
    pub kind: String,
    /// The day of its last passage on the server (seconds).
    pub last_seen: Option<i64>,
    /// This very device, as it was in the team.
    pub me: bool,
    /// This device had seen it leave the team.
    pub known_gone: bool,
}

/// A member of the state found.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FoundMemberView {
    pub id: String,
    pub name: Option<String>,
    /// `admin`, `member` or `service` (a machine of the team).
    pub role: String,
    pub me: bool,
    /// This device had seen them leave the team: the screen takes them out unless told otherwise.
    pub known_gone: bool,
    pub devices: Vec<FoundDeviceView>,
}

/// The state of the team a recovery would start from.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FoundTeamView {
    pub team: String,
    /// The state itself: the recovery is made on this one or not at all.
    pub state: String,
    /// Its date (seconds), and whether the team's own devices signed it (else the server alone says it).
    pub at: Option<u64>,
    pub signed: bool,
    /// `earlier`: this device knew a later state, of the day `known_at`; `other`: another version of the same one.
    pub against: Option<String>,
    pub known_at: Option<u64>,
    pub members: Vec<FoundMemberView>,
}

/// Who leaves the team as it comes back: the state it was chosen on, the members and the devices (hex).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecoverChoice {
    pub state: String,
    pub members: Vec<String>,
    pub devices: Vec<String>,
}

impl RecoverChoice {
    fn read(&self) -> Result<Choice, String> {
        let mut state = [0u8; 32];
        hex::decode_to_slice(&self.state, &mut state).map_err(|_| unseen())?;
        Ok(Choice {
            state,
            members: self
                .members
                .iter()
                .map(|m| hex_id(m).map(MemberId))
                .collect::<Result<BTreeSet<_>, _>>()?,
            devices: self
                .devices
                .iter()
                .map(|d| hex_id(d).map(DeviceId))
                .collect::<Result<BTreeSet<_>, _>>()?,
        })
    }
}

fn unseen() -> String {
    tr!(
        "Relis d’abord l’état de l’équipe retrouvé sur le serveur : on la récupère après avoir vu sa date et ses membres.",
        "Read the state of the team found on the server first: it is recovered once its date and its members were seen."
    )
}

impl Teams {
    /// The first step: what the 24 words and the six words of the team open on the server. Nothing is written to the
    /// team; the token, spent by the first reading, serves again for the next ones and for the recovery on this device.
    pub async fn recover_look(
        &self,
        server: &str,
        token: &str,
        words: &str,
        team_words: &str,
    ) -> Result<FoundTeamView, String> {
        let (base, host) = address(server)?;
        let (rescue, setup) = (self.rescue_setup(&base, &host)?, self.setup(&base, &host)?);
        let found = Team::look_back(&rescue, &setup, token.trim(), words, team_words, now())
            .await
            .map_err(|e| say(&e))?;
        let id = hex::encode(found.team);
        self.may_recover(&id)?;
        self.looked.lock().insert(hex::encode(found.state), id);
        Ok(self.found_view(found))
    }

    /// A team that still works on this device is not recovered over: only one that is not here, or whose server went
    /// back (its reading is stopped, the recovery is its way out).
    pub(super) fn may_recover(&self, id: &str) -> Result<(), String> {
        let Ok(known) = self.known(id) else {
            return Ok(());
        };
        let stopped = known
            .alarm
            .is_some_and(|a| matches!(a.kind.as_str(), "rollback" | "rewritten"));
        if stopped || known.ended.is_some() {
            return Ok(());
        }
        Err(tr!(
            "Cette équipe est encore sur cet appareil et fonctionne : il n’y a rien à récupérer. Si son serveur a changé, choisis « Retirer de cet appareil », puis récupère-la.",
            "This team is still on this device and works: there is nothing to recover. If its server changed, choose “Remove from this device”, then recover it."
        ))
    }

    fn found_view(&self, found: Found) -> FoundTeamView {
        let team = hex::encode(found.team);
        let member = |m: FoundMember| {
            let me = m.devices.iter().any(|d| d.mine);
            FoundMemberView {
                name: m.name.or_else(|| self.name_known(&team, m.member, me)),
                id: hex::encode(m.member.0),
                role: role_name(m.role),
                me,
                known_gone: m.known_gone,
                devices: m
                    .devices
                    .into_iter()
                    .map(|d| FoundDeviceView {
                        id: hex::encode(d.device.0),
                        kind: d.kind.map_or("unknown", |k| k.name()).to_string(),
                        last_seen: d.last_seen,
                        me: d.mine,
                        known_gone: d.known_gone,
                    })
                    .collect(),
            }
        };
        FoundTeamView {
            state: hex::encode(found.state),
            at: found.at,
            signed: found.signed,
            against: found.against.map(|a| {
                match a {
                    Against::Earlier => "earlier",
                    Against::Other => "other",
                }
                .to_string()
            }),
            known_at: found.known_at,
            members: found.members.into_iter().map(member).collect(),
            team: team.clone(),
        }
    }

    /// The second step: the holder of the recovery key brings the team back on this device, without those `choice` takes
    /// out: the server's address, the operator's token (`escouade-team-server recovery-token`), the 24 words and the six
    /// words of the team, both from the rescue sheet (SR2-09: the team's anchor is the words' and the six words', never
    /// the server's). This device becomes an administrator, and the team gets a new recovery key, whose 24 words are
    /// shown once. The team stopped on this device leaves it in between, once the server took those out.
    pub async fn recover(
        &self,
        server: &str,
        token: &str,
        words: &str,
        team_words: &str,
        name: &str,
        choice: &RecoverChoice,
    ) -> Result<Created, String> {
        let (base, host) = address(server)?;
        let chosen = choice.read()?;
        let id = self.looked.lock().get(&choice.state).cloned();
        let id = id.ok_or_else(unseen)?;
        self.may_recover(&id)?;
        let token = token.trim();
        let rescue = self.rescue_setup(&base, &host)?;
        let rescued = Team::recover(&rescue, token, words, team_words, &chosen)
            .await
            .map_err(|e| say(&e))?;
        let before = self.known(&id).ok();
        if before.is_some() {
            self.forget(&id).await?;
        }
        let setup = self.setup(&base, &host)?;
        let (team, key) = rescued
            .hand_over(setup, now())
            .await
            .map_err(|e: TeamError| say(&e))?;
        self.looked.lock().retain(|_, t| *t != id);
        let new_words: Vec<String> = key.words().iter().map(|w| w.to_string()).collect();
        self.words.lock().insert(id.clone(), key);
        let name = match (name.trim(), &before) {
            ("", Some(k)) => k.name.clone(),
            _ => clean_name(name, &host),
        };
        let known = Known {
            id,
            name,
            base,
            host,
            fingerprint: team
                .fingerprint()
                .map(|f| words_of(f.words()))
                .unwrap_or_default(),
            protocol: TEAM_PROTOCOL,
            // The names of those who had asked to enter here, until a project of the team says them.
            arrived: before.map(|k| k.arrived).unwrap_or_default(),
            ..Known::default()
        };
        let view = self.view_of(&known, Some(&team));
        self.add(known, team);
        Ok(Created {
            team: view,
            words: new_words,
        })
    }
}

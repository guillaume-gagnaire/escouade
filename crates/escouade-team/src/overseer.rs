//! What the team's Overseer writes in a project's journal (OE-3, `docs/TEAM-OVERSEER.md` §5): its **proposals** to the
//! members, and the tickets it creates, each sent under the token of the lease of the team (OE-2,
//! [`Team::write_leased`]): a machine that lost the lease writes nothing more in its name.
//!
//! - **A proposal** is an object of the journal ([`PROPOSAL`]), encrypted by the project's key and signed like every
//!   operation: what it proposes (to entrust a ticket to a member, to review their work, to take an interrupted ticket
//!   back on the machine, to change a setting), to whom (a member, or the administrators), about which ticket, and its
//!   words. It never orders: the member answers « Accepter » or « Refuser » ([`Team::answer_proposal`]), a field of
//!   the object that only the member it is for writes; the Overseer reads the answer, then takes it out of the
//!   journal ([`Team::end_proposal`]).
//! - **Trusted by its signers alone**, never by what a field says ([`Team::proposals`]): a proposal is the team's
//!   Overseer's only when every field but the answer was written by a machine of the team (role of service, OE-1); an
//!   answer only when written by the member it is for (an administrator, for the administrators).
//! - **A ticket it creates** carries the field [`BY_OVERSEER`], which the card says (« créé par l'Overseer d'équipe »)
//!   only when a machine of the team wrote it ([`Team::create_ticket_leased`]).

use std::collections::BTreeMap;

use escouade_team_crypto::ops::{OpBody, Value};
use escouade_team_crypto::{ObjectId, ProjectId, Role};
use serde::{Deserialize, Serialize};

use crate::team::Team;
use crate::wire::LeaseFenceWire;
use crate::Error;

/// The kind of the objects that hold a proposal of the team's Overseer.
pub const PROPOSAL: &str = "overseer-proposal";

/// The field of a ticket the team's Overseer created.
pub const BY_OVERSEER: &str = "byOverseer";

/// To whom a proposal goes when it is for the administrators (a setting to change).
pub const ADMINS: &str = "admins";

/// What a proposal proposes (`docs/TEAM-OVERSEER.md` §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProposalKind {
    /// « L'Overseer te propose DEM-52 »: accepted, the ticket is assigned to the member (their autopilot takes it if
    /// they run one).
    Entrust,
    /// « Veux-tu que je relise DEM-41 ? »: the review runs on the machine, from the branch pushed.
    Review,
    /// « Reprendre DEM-7 sur la machine »: a ticket interrupted at the member's (its lease ran out), taken back on the
    /// machine once they accept.
    Resume,
    /// A setting of the team to change: for an administrator, who changes it by their own gesture.
    Setting,
}

/// The answer of the member a proposal is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Accepted,
    Declined,
}

impl Answer {
    fn word(self) -> &'static str {
        match self {
            Answer::Accepted => "accepted",
            Answer::Declined => "declined",
        }
    }

    fn of(word: &str) -> Option<Answer> {
        match word {
            "accepted" => Some(Answer::Accepted),
            "declined" => Some(Answer::Declined),
            _ => None,
        }
    }
}

/// A proposal, as the team's Overseer writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub kind: ProposalKind,
    /// The member it is for (hex), or [`ADMINS`].
    pub to: String,
    /// The ticket it is about (its object, hex), and its key when it was written; empty for a setting.
    #[serde(default)]
    pub ticket: String,
    #[serde(default)]
    pub key: String,
    /// Its words, as the box shows them (at most 500 characters).
    pub text: String,
    /// When it was written (ms).
    pub at: i64,
}

/// The longest words of a proposal, in characters.
pub const TEXT_MAX: usize = 500;

/// A proposal as a device reads it: trusted by its signers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposed {
    pub object: ObjectId,
    pub proposal: Proposal,
    /// The machine that wrote it (its device).
    pub by: escouade_team_crypto::DeviceId,
    /// The answer of the member it is for, when there is one.
    pub answer: Option<Answer>,
}

impl Proposal {
    fn fields(&self) -> BTreeMap<String, Value> {
        let mut p = self.clone();
        p.text = p.text.chars().take(TEXT_MAX).collect();
        match serde_json::to_value(&p) {
            Ok(Value::Object(m)) => m.into_iter().collect(),
            _ => BTreeMap::new(),
        }
    }

    fn from_fields(fields: &BTreeMap<String, Value>) -> Option<Proposal> {
        let map: serde_json::Map<String, Value> = fields
            .iter()
            .filter(|(k, _)| k.as_str() != "answer")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        serde_json::from_value(Value::Object(map)).ok()
    }
}

fn random16() -> Result<[u8; 16], Error> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| Error::Encoding(e.to_string()))?;
    Ok(b)
}

impl Team {
    /// Writes a proposal of the team's Overseer, at once, under the lease's token (`lease`): its object. Refused to a
    /// device that is no machine of the team (the role of service, OE-1): a member proposes nothing in its name.
    pub async fn propose(
        &mut self,
        project: ProjectId,
        proposal: &Proposal,
        lease: LeaseFenceWire,
    ) -> Result<ObjectId, Error> {
        if !self.is_service() {
            return Err(Error::NoAccess);
        }
        let object = ObjectId(random16()?);
        self.write_leased(
            project,
            OpBody::Create {
                object,
                kind: PROPOSAL.into(),
                fields: proposal.fields(),
            },
            lease,
        )
        .await?;
        Ok(object)
    }

    /// Creates a ticket in the name of the team's Overseer, at once, under the lease's token, marked
    /// [`BY_OVERSEER`]: its object. A machine of the team's alone.
    pub async fn create_ticket_leased(
        &mut self,
        project: ProjectId,
        mut fields: BTreeMap<String, Value>,
        lease: LeaseFenceWire,
    ) -> Result<ObjectId, Error> {
        if !self.is_service() {
            return Err(Error::NoAccess);
        }
        fields.insert(BY_OVERSEER.into(), Value::Bool(true));
        let object = ObjectId(random16()?);
        self.write_leased(
            project,
            OpBody::Create {
                object,
                kind: "ticket".into(),
                fields,
            },
            lease,
        )
        .await?;
        Ok(object)
    }

    /// Whether every field of `object` but `except` was written by a machine of the team (a stamp's device is its
    /// operation's signer).
    fn by_machine(
        &mut self,
        project: &ProjectId,
        object: &ObjectId,
        fields: &BTreeMap<String, Value>,
        except: &[&str],
    ) -> Option<escouade_team_crypto::DeviceId> {
        let mut by = None;
        for f in fields.keys().filter(|f| !except.contains(&f.as_str())) {
            let stamp = self.field_stamp(project, object, f).ok().flatten()?;
            let member = self.member_of(&stamp.device)?;
            if !self.is_machine(&member) {
                return None;
            }
            by.get_or_insert(stamp.device);
        }
        by
    }

    /// Whether the ticket `object` was created by the team's Overseer: its mark written by a machine of the team.
    pub fn by_overseer(&mut self, project: &ProjectId, object: &ObjectId) -> bool {
        let marked = self
            .replica(project)
            .ok()
            .and_then(|r| r.object(object).ok().flatten())
            .is_some_and(|o| o.fields.get(BY_OVERSEER).and_then(Value::as_bool) == Some(true));
        marked
            && self
                .field_stamp(project, object, BY_OVERSEER)
                .ok()
                .flatten()
                .and_then(|s| self.member_of(&s.device))
                .is_some_and(|m| self.is_machine(&m))
    }

    /// The proposals of the team's Overseer in the project, as this device last read them: only those a machine of
    /// the team wrote, each with the answer its member gave (an answer written by another is none).
    pub fn proposals(&mut self, project: ProjectId) -> Result<Vec<Proposed>, Error> {
        let objects = self.replica(&project)?.objects(Some(PROPOSAL))?;
        let roster = self.roster()?;
        let mut out = Vec::new();
        for o in objects {
            let Some(proposal) = Proposal::from_fields(&o.fields) else {
                continue;
            };
            let Some(by) = self.by_machine(&project, &o.id, &o.fields, &["answer"]) else {
                log::warn!("team: a proposal not written by a machine of the team, set aside");
                continue;
            };
            let answer = o
                .fields
                .get("answer")
                .and_then(Value::as_str)
                .and_then(Answer::of)
                .filter(|_| {
                    let Some(m) = self
                        .field_stamp(&project, &o.id, "answer")
                        .ok()
                        .flatten()
                        .and_then(|s| self.member_of(&s.device))
                    else {
                        return false;
                    };
                    if proposal.to == ADMINS {
                        roster.role(&m) == Some(Role::Admin)
                    } else {
                        hex::encode(m.0) == proposal.to
                    }
                });
            out.push(Proposed {
                object: o.id,
                proposal,
                by,
                answer,
            });
        }
        out.sort_by_key(|p| p.proposal.at);
        Ok(out)
    }

    /// The answer of this device's member to a proposal for them (sent at the next step of the project). Refused when
    /// it is for someone else.
    pub fn answer_proposal(
        &mut self,
        project: ProjectId,
        object: ObjectId,
        answer: Answer,
    ) -> Result<(), Error> {
        let me = self.identity().member;
        let admin = self.is_admin().unwrap_or(false);
        let mine = self
            .proposals(project)?
            .into_iter()
            .find(|p| p.object == object)
            .is_some_and(|p| {
                p.proposal.to == hex::encode(me.0) || (p.proposal.to == ADMINS && admin)
            });
        if !mine {
            return Err(Error::NoAccess);
        }
        self.set_field(
            project,
            object,
            "answer",
            Value::String(answer.word().into()),
        )
    }

    /// The proposal is over (answered, or no longer true): out of the journal, under the lease's token.
    pub async fn end_proposal(
        &mut self,
        project: ProjectId,
        object: ObjectId,
        lease: LeaseFenceWire,
    ) -> Result<(), Error> {
        self.write_leased(project, OpBody::Delete { object }, lease)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proposal_goes_and_comes_back_whole_its_words_bounded() {
        let p = Proposal {
            kind: ProposalKind::Resume,
            to: "ab".repeat(16),
            ticket: "cd".repeat(16),
            key: "DEM-7".into(),
            text: "x".repeat(TEXT_MAX + 20),
            at: 42,
        };
        let mut fields = p.fields();
        assert_eq!(fields["kind"], Value::String("resume".into()));
        fields.insert("answer".into(), Value::String("accepted".into()));
        let back = Proposal::from_fields(&fields).unwrap();
        assert_eq!(back.text.chars().count(), TEXT_MAX);
        assert_eq!(back.key, "DEM-7");
        assert_eq!(Answer::of("accepted"), Some(Answer::Accepted));
        assert_eq!(Answer::of("oui"), None);
    }
}

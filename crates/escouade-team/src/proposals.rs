//! What a member proposes to the administrators. Only an administrator writes the list ([`crate::catalog`]):
//!
//! - **The Kanban of a project of the list** (TS-7): a member who shares it proposes it here, and an administrator's
//!   screen offers « Inscrire le Kanban » (the administrator writes the entry).
//! - **A whole project** (TU-3, `docs/TEAM-UX.md` §1): its name, the addresses of its repositories and what its
//!   preview ticked (counts, never the tickets themselves). An administrator answers once ([`Entry::Answer`]):
//!   accepted, with the entry of the list written for it; or refused, with a reason. The member's device shares the
//!   project once it reads an acceptance; nothing of the project goes before.
//! - **An answer counts only when an administrator signed it**, and never on its author's own proposal: an answer
//!   signed by a member, or by the member who proposed, is refused at the reading as at the writing. The first answer
//!   read is the one; another after it is not read.
//!
//! - **Where it lives**: a stream of the server of its own ([`PROPOSAL_STREAM`], a project id no client draws), open
//!   to every device of the team. Each entry is an object sealed under the team's key of its epoch and signed by the
//!   leaf of its author: the server sees that a proposal was written, its size and its hour, never what it is about.
//! - **Not trusted blindly**: a proposal is only a proposal. An entry signed by no leaf of the team is refused at the
//!   reading; the board it names is shown to an administrator, who decides. A server that hides a proposal only keeps
//!   an administrator from seeing it: the member's screen still says « proposé à un administrateur », and the
//!   administrator can still write the Kanban by hand.

use std::collections::BTreeMap;

use escouade_team_crypto::content::SealedObject;
use escouade_team_crypto::{ObjectId, ProjectId};
use serde::{Deserialize, Serialize};

use crate::catalog::{self, Repo};
use crate::crypto::Role;
use crate::team::Team;
use crate::{wire, CryptoError, Error};

/// The stream of the proposals: a project id no client draws (16 bytes).
pub const PROPOSAL_STREAM: ProjectId = ProjectId(*b"escouade/propose");

/// Where this device keeps what it read of the stream, in the team's encrypted base.
const STATE: &str = "proposals";

/// The longest name of a project proposed, and reason of a refusal (characters).
pub const MAX_NAME: usize = 200;
pub const MAX_REASON: usize = 500;
/// The most repositories a project proposed names.
pub const MAX_REPOS: usize = 32;
/// The longest name an author gives himself (characters).
pub const MAX_AUTHOR: usize = 100;

/// An entry of the stream, sealed and signed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Entry {
    /// « Ce Kanban est celui de ce projet de la liste »: the id of the project in the list, and of the journal.
    Board {
        item: [u8; 16],
        board: [u8; 16],
        at: u64,
    },
    /// « Je propose ce projet à l'équipe » (TU-3): an id drawn by its author, the project as the list would hold it,
    /// and what its preview ticked.
    Project {
        id: [u8; 16],
        name: String,
        repos: Vec<Repo>,
        /// The prefix of its tickets' keys, for the journal of its Kanban.
        prefix: String,
        offer: Offer,
        /// The name its author gives himself (the app's « Ton nom »): declared, never proved; the leaf that signed
        /// says who it is.
        #[serde(default)]
        author: String,
        at: u64,
    },
    /// An administrator's answer to a project proposed: accepted (the entry of the list written for it, `item`) or
    /// refused (`reason`, may be empty).
    Answer {
        id: [u8; 16],
        accepted: bool,
        item: Option<[u8; 16]>,
        reason: String,
        at: u64,
    },
}

/// What the preview of a project proposed ticked (TU-3): counts and checks, never the tickets themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Offer {
    /// The tickets of `.escouade/tickets/` go.
    pub files: bool,
    /// How many tickets go (the files' and those of this machine ticked).
    pub tickets: u32,
    /// The docs and the memory go (when the team has none on its server yet).
    pub docs: bool,
    pub pages: u32,
    pub decisions: u32,
    pub documents: u32,
    pub memories: u32,
}

/// An administrator's answer to a project proposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub accepted: bool,
    /// The entry of the list written for it (hex), when accepted.
    pub item: Option<String>,
    pub reason: String,
    /// The administrator who answered (hex).
    pub by: String,
    pub at: u64,
}

/// A project a member proposed (TU-3), as this device read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectProposal {
    /// Its id (hex), drawn by its author.
    pub id: String,
    pub name: String,
    pub repos: Vec<Repo>,
    pub prefix: String,
    pub offer: Offer,
    /// The member who proposed it (hex), and the name he gives himself (declared).
    pub by: String,
    pub author: String,
    pub at: u64,
    pub seq: u64,
    /// None while no administrator answered.
    pub answer: Option<Answer>,
}

/// A proposal, as this device read it: the last one of each project of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// The project of the list (hex), and the journal of the Kanban proposed (hex).
    pub item: String,
    pub board: String,
    /// The member who proposed it (hex).
    pub by: String,
    pub at: u64,
    pub seq: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    cursor: u64,
    by_item: BTreeMap<String, Proposal>,
    /// The projects proposed (TU-3), by their id.
    projects: BTreeMap<String, ProjectProposal>,
    /// The entries refused at the reading (not signed by the team).
    refused: usize,
}

/// What this device knows of the proposals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposals {
    pub proposals: Vec<Proposal>,
    /// The projects proposed (TU-3), answered or not, the oldest first.
    pub projects: Vec<ProjectProposal>,
    pub refused: usize,
}

impl Proposals {
    /// The Kanban proposed for a project of the list.
    pub fn of(&self, item: &str) -> Option<&Proposal> {
        self.proposals.iter().find(|p| p.item == item)
    }

    /// A project proposed, by its id.
    pub fn project(&self, id: &str) -> Option<&ProjectProposal> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// The projects proposed that wait for an administrator's answer.
    pub fn waiting(&self) -> impl Iterator<Item = &ProjectProposal> {
        self.projects.iter().filter(|p| p.answer.is_none())
    }
}

fn load(team: &Team) -> Result<State, Error> {
    Ok(team.load_extra(STATE)?.unwrap_or_default())
}

fn view_of(state: &State) -> Proposals {
    let mut projects: Vec<ProjectProposal> = state.projects.values().cloned().collect();
    projects.sort_by_key(|p| p.seq);
    Proposals {
        proposals: state.by_item.values().cloned().collect(),
        projects,
        refused: state.refused,
    }
}

enum Opened {
    Refused,
    /// An epoch this device has not reached yet (or a fork, said by the team's own reading): read again later.
    Later,
}

fn open(team: &Team, payload: &[u8]) -> Result<(String, Entry), Opened> {
    let sealed: SealedObject = wire::decode(payload).map_err(|_| Opened::Refused)?;
    if sealed.header.project != PROPOSAL_STREAM {
        return Err(Opened::Refused);
    }
    let plain = match team.device().open(&sealed) {
        Ok(p) => p,
        Err(CryptoError::Behind(_) | CryptoError::Fork { .. }) => return Err(Opened::Later),
        Err(_) => return Err(Opened::Refused),
    };
    let who = team
        .signer_at(sealed.header.epoch, &sealed.header.author)
        .ok_or(Opened::Refused)?;
    // A machine of the team proposes nothing to the team (OE-1): the server keeps it off this stream, the devices too.
    if team.is_machine(&who.member) {
        return Err(Opened::Refused);
    }
    let entry: Entry = wire::decode(&plain).map_err(|_| Opened::Refused)?;
    Ok((who.member.to_string(), entry))
}

/// A project proposed as the list would hold it: a name, at least one repository, every address one the team can
/// clone.
fn project_ok(name: &str, repos: &[Repo], prefix: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && prefix.chars().count() <= 16
        && !repos.is_empty()
        && repos.len() <= MAX_REPOS
        && repos
            .iter()
            .all(|r| catalog::address(&r.url).is_ok() && r.folder.len() <= 100)
}

/// Whether the member `by` (hex) answers a proposal: an administrator of the team, as this device knows its roster.
fn answers_ok(team: &Team, by: &str) -> bool {
    team.members()
        .unwrap_or_default()
        .iter()
        .any(|(m, role, _)| m.to_string() == by && *role == Role::Admin)
}

/// Reads what is new in the proposals.
pub async fn sync(team: &mut Team) -> Result<Proposals, Error> {
    let mut state = load(team)?;
    let client = team.client().clone();
    'read: loop {
        let page = client
            .read_project(&PROPOSAL_STREAM.0, state.cursor, None)
            .await?;
        for e in &page.entries {
            if e.seq <= state.cursor {
                break 'read;
            }
            match open(team, &e.payload) {
                Ok((by, Entry::Board { item, board, at })) => {
                    let item = hex::encode(item);
                    state.by_item.insert(
                        item.clone(),
                        Proposal {
                            item,
                            board: hex::encode(board),
                            by,
                            at,
                            seq: e.seq,
                        },
                    );
                }
                Ok((
                    by,
                    Entry::Project {
                        id,
                        name,
                        repos,
                        prefix,
                        offer,
                        author,
                        at,
                    },
                )) => {
                    let id = hex::encode(id);
                    if !project_ok(&name, &repos, &prefix) || state.projects.contains_key(&id) {
                        state.refused += 1;
                    } else {
                        state.projects.insert(
                            id.clone(),
                            ProjectProposal {
                                id,
                                name,
                                repos,
                                prefix,
                                offer,
                                by,
                                author: author.chars().take(MAX_AUTHOR).collect(),
                                at,
                                seq: e.seq,
                                answer: None,
                            },
                        );
                    }
                }
                Ok((
                    by,
                    Entry::Answer {
                        id,
                        accepted,
                        item,
                        reason,
                        at,
                    },
                )) => {
                    let admin = answers_ok(team, &by);
                    match state.projects.get_mut(&hex::encode(id)) {
                        // The first answer of an administrator who is not its author; none other is read.
                        Some(p)
                            if admin
                                && p.by != by
                                && p.answer.is_none()
                                && reason.chars().count() <= MAX_REASON
                                && accepted == item.is_some() =>
                        {
                            p.answer = Some(Answer {
                                accepted,
                                item: item.map(hex::encode),
                                reason,
                                by,
                                at,
                            });
                        }
                        _ => state.refused += 1,
                    }
                }
                Err(Opened::Refused) => state.refused += 1,
                Err(Opened::Later) => break 'read,
            }
            state.cursor = e.seq;
        }
        if !page.more || page.entries.is_empty() {
            break;
        }
    }
    team.save_extra(STATE, &state)?;
    Ok(view_of(&state))
}

/// The proposals as this device read them last, without reading the server.
pub fn view(team: &Team) -> Result<Proposals, Error> {
    Ok(view_of(&load(team)?))
}

fn id16(hex_id: &str) -> Result<[u8; 16], Error> {
    let mut b = [0u8; 16];
    hex::decode_to_slice(hex_id.trim(), &mut b).map_err(|e| Error::Encoding(e.to_string()))?;
    Ok(b)
}

/// The entry sealed by this device, as it goes to the server: a fresh object id each time.
pub fn seal(team: &Team, entry: &Entry) -> Result<Vec<u8>, Error> {
    let mut object = [0u8; 16];
    getrandom::fill(&mut object).map_err(|e| Error::Encoding(e.to_string()))?;
    let sealed = team
        .device()
        .seal(PROPOSAL_STREAM, ObjectId(object), 0, &wire::encode(entry))?;
    Ok(wire::encode(&sealed))
}

/// Any device of the team proposes the journal `board` as the Kanban of the project `item` of the list.
pub async fn propose(
    team: &mut Team,
    item: &str,
    board: &str,
    at: u64,
) -> Result<Proposals, Error> {
    if team.is_service() {
        return Err(CryptoError::NotAdmin.into());
    }
    let entry = Entry::Board {
        item: id16(item)?,
        board: id16(board)?,
        at,
    };
    let payload = seal(team, &entry)?;
    team.client()
        .append_project(&PROPOSAL_STREAM.0, &payload)
        .await?;
    sync(team).await
}

/// A member proposes a whole project to the administrators (TU-3): its name, its repositories and what its preview
/// ticked. Nothing else of the project goes. Its id (hex) and the proposals read again.
pub async fn propose_project(
    team: &mut Team,
    name: &str,
    repos: Vec<Repo>,
    prefix: &str,
    offer: Offer,
    author: &str,
    at: u64,
) -> Result<(String, Proposals), Error> {
    if team.is_service() {
        return Err(CryptoError::NotAdmin.into());
    }
    if !project_ok(name, &repos, prefix) {
        return Err(Error::Refused(
            "a project proposed has a name and the https or ssh address of its repositories".into(),
        ));
    }
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|e| Error::Encoding(e.to_string()))?;
    let entry = Entry::Project {
        id,
        name: name.trim().to_string(),
        repos,
        prefix: prefix.to_string(),
        offer,
        author: author.trim().chars().take(MAX_AUTHOR).collect(),
        at,
    };
    let payload = seal(team, &entry)?;
    team.client()
        .append_project(&PROPOSAL_STREAM.0, &payload)
        .await?;
    Ok((hex::encode(id), sync(team).await?))
}

/// An administrator answers a project proposed (TU-3): accepted with the entry of the list written for it (`item`),
/// or refused with a reason (may be empty). Refused here, as at the reading, for a member, for the proposal's own
/// author, and for a proposal answered already.
pub async fn answer_project(
    team: &mut Team,
    id: &str,
    item: Option<&str>,
    reason: &str,
    at: u64,
) -> Result<Proposals, Error> {
    if !team.is_admin()? || team.is_service() {
        return Err(CryptoError::NotAdmin.into());
    }
    let read = sync(team).await?;
    let me = team.identity().member.to_string();
    let Some(p) = read.project(id) else {
        return Err(Error::Refused("no such proposal".into()));
    };
    if p.by == me {
        return Err(Error::Refused(
            "a proposal is answered by another administrator than its author".into(),
        ));
    }
    if p.answer.is_some() {
        return Err(Error::Refused("this proposal was answered already".into()));
    }
    let reason: String = reason.trim().chars().take(MAX_REASON).collect();
    let entry = Entry::Answer {
        id: id16(id)?,
        accepted: item.is_some(),
        item: item.map(id16).transpose()?,
        reason,
        at,
    };
    let payload = seal(team, &entry)?;
    team.client()
        .append_project(&PROPOSAL_STREAM.0, &payload)
        .await?;
    sync(team).await
}

/// Writes an answer without the checks of [`answer_project`]: what a member's device that cheats would send. For the
/// tests of the reading.
#[doc(hidden)]
pub async fn answer_unchecked(
    team: &mut Team,
    id: &str,
    item: Option<&str>,
    at: u64,
) -> Result<(), Error> {
    let entry = Entry::Answer {
        id: id16(id)?,
        accepted: item.is_some(),
        item: item.map(id16).transpose()?,
        reason: String::new(),
        at,
    };
    let payload = seal(team, &entry)?;
    team.client()
        .append_project(&PROPOSAL_STREAM.0, &payload)
        .await?;
    Ok(())
}

//! « Proposer à l'équipe » (TU-3, `docs/TEAM-UX.md` §1 et §5): a member proposes a whole project, an administrator
//! accepts or refuses it in « À toi », and the member's device then shares it alone.
//!
//! - **The proposal** (`team_share_propose`): an entry of the team's stream of proposals (`escouade_team::proposals`)
//!   with the project's name, the addresses of its repositories (read from its remotes, as `team_share` reads them),
//!   the prefix of its keys and what its preview ticked, as counts. **Nothing else goes**: no ticket, no doc, no key
//!   `team` in `.escouade.yml`; the project stays this device's. The proposal is kept in `team-propose.json` of the
//!   project's data, with the choice of the preview (the ids of the tickets ticked stay here).
//! - **The answer** (`team_project_answer`), an administrator's, from « À toi »:
//!   - « Accepter »: a journal of its Kanban made (of the whole team), the project written in the team's list with it,
//!     then the answer written with the entry;
//!   - « Restreindre l'accès… »: the same, the journal and the entry kept to the members chosen (the member who
//!     proposed and the administrator who answers always among them: the team's rules give its maker access);
//!   - « Refuser »: the answer written, with its reason (may be empty).
//!
//!   A member answers nothing; nobody answers their own proposal (refused here, and at every device's reading).
//! - **After the answer** (`team_proposed_follow`, after each reading of the team): accepted, the member's device does
//!   `team_share` with the choice it kept (the list holds the project with its Kanban: attach, follow, pour), and says
//!   so; stopped (offline), it takes it up at a next reading, at most every minute. Refused, it says so with the reason,
//!   and the preview shows it until the member proposes again.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use escouade_team::catalog::{Access, Listed};
use escouade_team::crypto::MemberId;
use escouade_team::proposals::{Offer, ProjectProposal};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::model::{now_ms, UiEvent};
use crate::teamshare::{BlockKind, ShareChoice, SharePreview};

/// Where a member's proposal is.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProposedState {
    /// Sent, no answer read yet.
    Pending,
    /// Accepted: the share runs, or stopped and is taken up at a next reading.
    Accepted,
    Refused,
}

/// A member's proposal of a project, kept on their device (`team-propose.json`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MyProposal {
    pub team: String,
    /// Its id in the team's stream (hex).
    pub id: String,
    /// The name proposed.
    pub name: String,
    /// What the preview ticked: the share does it once accepted.
    pub choice: ShareChoice,
    pub offer: Offer,
    pub state: ProposedState,
    /// The reason of a refusal (may be empty).
    #[serde(default)]
    pub reason: String,
    pub at: i64,
    /// The last time the share was tried after an acceptance (ms).
    #[serde(default)]
    pub tried: Option<i64>,
}

/// An administrator's answer, as « À toi » sends it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProposalAnswer {
    pub accept: bool,
    /// « Restreindre l'accès… »: the members who have access (hex); none: the whole team.
    pub members: Option<Vec<String>>,
    /// « Refuser »: why.
    pub reason: Option<String>,
}

/// A project a member proposed, as an administrator's « À toi » shows it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamProjectAsk {
    pub team: String,
    pub team_name: String,
    #[serde(flatten)]
    pub proposal: ProjectProposal,
    /// The people of the team (their ids, hex, and whether an administrator): who « Restreindre l'accès… » offers.
    pub members: Vec<crate::teams::MemberView>,
}

/// The projects whose answer is being followed now (a reading comes every 800 ms in the e2e).
static FOLLOWING: parking_lot::Mutex<Option<HashSet<String>>> = parking_lot::Mutex::new(None);

/// What « À toi » last counted of each team's proposals: told to the window when it changes.
static SEEN: parking_lot::Mutex<BTreeMap<String, usize>> = parking_lot::Mutex::new(BTreeMap::new());

/// A share accepted and stopped is tried again at most this often.
const RETRY_MS: i64 = 60_000;

fn offer_of(preview: &SharePreview, choice: &ShareChoice) -> Offer {
    let pour = &preview.pour;
    let files = if choice.files { pour.files.len() } else { 0 };
    let locals = choice
        .tickets
        .iter()
        .filter(|id| pour.locals.iter().any(|t| &t.id == *id))
        .count();
    let docs = choice.docs && pour.docs.state == "pending";
    let memory = choice.docs && pour.docs.memory == "pending";
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    Offer {
        files: choice.files && !pour.files.is_empty(),
        tickets: n(files + locals),
        docs: docs || memory,
        pages: if docs { n(pour.docs.pages.len()) } else { 0 },
        decisions: if docs {
            n(pour.docs.decisions.len())
        } else {
            0
        },
        documents: if docs {
            n(pour.docs.documents.len())
        } else {
            0
        },
        memories: if memory {
            n(pour.docs.memories.len())
        } else {
            0
        },
    }
}

impl Core {
    fn propose_file(&self, project_id: &str) -> std::path::PathBuf {
        self.data
            .project_files(project_id)
            .join("team-propose.json")
    }

    /// The member's proposal of this project, when there is one.
    pub(crate) fn team_proposal_mine(&self, project_id: &str) -> Option<MyProposal> {
        let text = std::fs::read_to_string(self.propose_file(project_id)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn propose_save(&self, project_id: &str, mine: Option<&MyProposal>) {
        let file = self.propose_file(project_id);
        let done = match mine {
            None => match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Some(m) => file
                .parent()
                .map(std::fs::create_dir_all)
                .unwrap_or(Ok(()))
                .and_then(|_| {
                    std::fs::write(&file, serde_json::to_vec_pretty(m).unwrap_or_default())
                }),
        };
        if let Err(e) = done {
            log::warn!("team proposal of {project_id}: not kept: {e}");
        }
    }

    /// « Proposer à l'équipe »: a member proposes the project to the administrators. Only its name, its addresses and
    /// what `choice` ticks (as counts) go; the rest waits for the answer. A proposal waiting already is given back.
    /// A gesture: a 429 of the server is waited out, never a proposal sent and said failed.
    pub(crate) async fn team_share_propose(
        self: &Arc<Self>,
        project_id: &str,
        team_id: &str,
        choice: Option<ShareChoice>,
    ) -> Result<MyProposal> {
        escouade_team::client::patiently(self.team_share_propose_now(project_id, team_id, choice))
            .await
    }

    async fn team_share_propose_now(
        self: &Arc<Self>,
        project_id: &str,
        team_id: &str,
        choice: Option<ShareChoice>,
    ) -> Result<MyProposal> {
        if let Some(m) = self
            .team_proposal_mine(project_id)
            .filter(|m| m.team == team_id && m.state != ProposedState::Refused)
        {
            return Ok(m);
        }
        let preview = self.team_share_preview(project_id, team_id).await?;
        if preview.admin {
            bail!(tr!(
                "Tu es administrateur de {team} : partage-le directement.",
                "You are an administrator of {team}: share it directly.",
                team = preview.team_name
            ));
        }
        if let Some(b) = preview
            .blocks
            .iter()
            .find(|b| b.stops && b.kind != BlockKind::Member)
        {
            bail!(b.reason.clone());
        }
        if preview.listed.is_some() {
            bail!(tr!(
                "Ce projet est déjà dans la liste de {team} : « Partager » le rattache.",
                "This project is in {team}’s list already: “Share” attaches it.",
                team = preview.team_name
            ));
        }
        let teams = self.teams_link().ok_or_else(|| anyhow!("no teams"))?;
        let project = self.project(project_id)?;
        let choice = choice.unwrap_or_default();
        let repos = crate::teamshare::listed_repos(
            &preview.repos,
            choice.address.as_deref().or(preview.address.as_deref()),
        )?;
        let name = choice
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| project.name.clone());
        let prefix = if project.board.prefix.is_empty() {
            crate::board::key_prefix(&project.name)
        } else {
            project.board.prefix.clone()
        };
        let offer = offer_of(&preview, &choice);
        let author = self.settings.read().user_name.clone();
        let id = teams
            .propose_project(team_id, &name, repos, &prefix, offer.clone(), &author)
            .await
            .map_err(|e| anyhow!(e))?;
        let mine = MyProposal {
            team: team_id.to_string(),
            id,
            name: name.clone(),
            choice,
            offer,
            state: ProposedState::Pending,
            reason: String::new(),
            at: now_ms(),
            tried: None,
        };
        self.propose_save(project_id, Some(&mine));
        self.hub.emit(UiEvent::Toast {
            text: tr!(
                "« {name} » est proposé aux administrateurs de {team}. Rien ne part avant leur accord.",
                "“{name}” is proposed to the administrators of {team}. Nothing goes before they agree.",
                name = name,
                team = preview.team_name
            ),
        });
        Ok(mine)
    }

    /// The projects proposed to this device's administrator that wait for an answer, every team, as this device read
    /// them last (no server; the last ones while a reading holds the team, `teams_views.rs`).
    pub(crate) fn team_project_asks(&self) -> Vec<TeamProjectAsk> {
        let Some(teams) = self.teams_link() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for t in teams.list_known() {
            let Some(view) = teams.proposals_view(&t.id) else {
                continue;
            };
            if view.waiting().next().is_none() {
                continue;
            }
            let Some((members, me, admin)) = teams.members_view(&t.id) else {
                continue;
            };
            if !admin {
                continue;
            }
            for p in view.waiting().filter(|p| p.by != me) {
                out.push(TeamProjectAsk {
                    team: t.id.clone(),
                    team_name: t.name.clone(),
                    proposal: p.clone(),
                    members: members.clone(),
                });
            }
        }
        out
    }

    /// An administrator answers a project a member proposed: accepted (its Kanban made and the project written in the
    /// team's list, kept to `members` when given), or refused with a reason. A gesture: it waits for a reading to let go
    /// of the team, and a 429 of the server is waited out.
    pub(crate) async fn team_project_answer(
        self: &Arc<Self>,
        team_id: &str,
        proposal_id: &str,
        answer: ProposalAnswer,
    ) -> Result<()> {
        escouade_team::client::patiently(self.team_project_answer_now(team_id, proposal_id, answer))
            .await
    }

    async fn team_project_answer_now(
        self: &Arc<Self>,
        team_id: &str,
        proposal_id: &str,
        answer: ProposalAnswer,
    ) -> Result<()> {
        let teams = self.teams_link().ok_or_else(|| anyhow!("no teams"))?;
        let of = teams.catalog(team_id).await.map_err(|e| anyhow!(e))?;
        if !of.admin {
            bail!(tr!(
                "Seul un administrateur de l’équipe répond à une proposition.",
                "Only an administrator of the team answers a proposal."
            ));
        }
        let p = of.proposals.project(proposal_id).cloned().ok_or_else(|| {
            anyhow!(tr!(
                "Cette proposition n’existe plus.",
                "This proposal no longer exists."
            ))
        })?;
        if p.by == of.me {
            bail!(tr!(
                "Un autre administrateur répond à ta propre proposition.",
                "Another administrator answers your own proposal."
            ));
        }
        if p.answer.is_some() {
            bail!(tr!(
                "Un administrateur y a déjà répondu.",
                "An administrator answered it already."
            ));
        }
        if !answer.accept {
            teams
                .answer_project(
                    team_id,
                    proposal_id,
                    None,
                    answer.reason.as_deref().unwrap_or(""),
                )
                .await
                .map_err(|e| anyhow!(e))?;
            self.team_proposals_told(team_id);
            return Ok(());
        }
        // Who has access: the whole team, or the members chosen, always the one who proposed and this administrator.
        let kept: Option<BTreeSet<String>> = answer.members.map(|list| {
            let mut set: BTreeSet<String> = list.into_iter().collect();
            set.insert(p.by.clone());
            // The administrator who makes a project kept to some has access to it (the team's rules).
            set.insert(of.me.clone());
            set
        });
        if let Some(set) = &kept {
            if let Some(stranger) = set.iter().find(|m| !of.members.iter().any(|x| &x.id == *m)) {
                bail!(tr!(
                    "Ce membre n’est pas de l’équipe : {who}",
                    "This member is not of the team: {who}",
                    who = stranger
                ));
            }
        }
        // A project of the list already holds one of its repositories: that entry is the answer.
        let keys: Vec<String> = p
            .repos
            .iter()
            .filter_map(|r| escouade_team::catalog::key(&r.url))
            .collect();
        let held = of.catalog.projects.iter().find(|i| {
            i.project
                .repos
                .iter()
                .any(|r| escouade_team::catalog::key(&r.url).is_some_and(|k| keys.contains(&k)))
        });
        let item = match held {
            Some(i) if !i.project.board.is_empty() => i.id.clone(),
            held => {
                let members = match &kept {
                    None => None,
                    Some(set) => Some(
                        set.iter()
                            .map(|m| member_id(m))
                            .collect::<Result<BTreeSet<MemberId>>>()?,
                    ),
                };
                let board = teams
                    .new_board(team_id, members, &p.prefix, &p.name)
                    .await
                    .map_err(|e| anyhow!(e))?;
                let mut listed = match held {
                    Some(i) => i.project.clone(),
                    None => Listed {
                        name: p.name.clone(),
                        repos: p.repos.clone(),
                        ..Default::default()
                    },
                };
                listed.board = board;
                if let Some(set) = &kept {
                    listed.access = Access::Members {
                        members: set.iter().cloned().collect(),
                    };
                }
                let (id, _) = teams
                    .catalog_put(team_id, held.map(|i| i.id.as_str()), listed)
                    .await
                    .map_err(|e| anyhow!(e))?;
                id
            }
        };
        teams
            .answer_project(team_id, proposal_id, Some(&item), "")
            .await
            .map_err(|e| anyhow!(e))?;
        self.team_proposals_told(team_id);
        Ok(())
    }

    /// « À toi » read again when what a team's proposals wait for changed.
    fn team_proposals_told(&self, team_id: &str) {
        SEEN.lock().remove(team_id);
        self.inbox_view_told("");
    }

    /// After a reading of a team: « À toi » told when the projects waiting changed, and the member's proposals
    /// answered followed (`team_proposed_follow`).
    pub(crate) fn team_proposals_after_read(self: &Arc<Self>, team_id: &str) {
        if let Some(teams) = self.teams_link() {
            let waiting = teams
                .proposals_view(team_id)
                .map(|v| v.waiting().count())
                .unwrap_or(0);
            let changed = SEEN.lock().insert(team_id.to_string(), waiting) != Some(waiting);
            if changed && self.inbox_enabled() {
                self.inbox_view_told("");
            }
        }
        // A refusal kept for the preview waits for nothing.
        let ids: Vec<String> = self.projects.read().iter().map(|p| p.id.clone()).collect();
        let waiting = ids.iter().any(|id| {
            self.team_proposal_mine(id)
                .is_some_and(|m| m.state != ProposedState::Refused)
        });
        if !waiting {
            return;
        }
        let core = self.clone();
        tauri::async_runtime::spawn(async move { core.team_proposed_follow().await });
    }

    /// The member's proposals whose answer came: accepted, the project shared (`team_share` with the choice kept) and
    /// said; refused, said with its reason.
    pub(crate) async fn team_proposed_follow(self: &Arc<Self>) {
        let Some(teams) = self.teams_link() else {
            return;
        };
        let ids: Vec<String> = self.projects.read().iter().map(|p| p.id.clone()).collect();
        for project_id in ids {
            let Some(mut mine) = self.team_proposal_mine(&project_id) else {
                continue;
            };
            if mine.state == ProposedState::Refused {
                continue;
            }
            let Some(answer) = teams
                .proposals_view(&mine.team)
                .and_then(|v| v.project(&mine.id).and_then(|p| p.answer.clone()))
            else {
                continue;
            };
            {
                let mut f = FOLLOWING.lock();
                if !f
                    .get_or_insert_with(HashSet::new)
                    .insert(project_id.clone())
                {
                    continue;
                }
            }
            let team_name = teams
                .place_of(&mine.team)
                .map(|(_, _, n)| n)
                .unwrap_or_default();
            if !answer.accepted {
                mine.state = ProposedState::Refused;
                mine.reason = answer.reason.clone();
                self.propose_save(&project_id, Some(&mine));
                self.hub.emit(UiEvent::Toast {
                    text: if answer.reason.is_empty() {
                        tr!(
                            "{team} a refusé « {name} ».",
                            "{team} refused “{name}”.",
                            team = team_name,
                            name = mine.name
                        )
                    } else {
                        tr!(
                            "{team} a refusé « {name} » : {why}",
                            "{team} refused “{name}”: {why}",
                            team = team_name,
                            name = mine.name,
                            why = answer.reason
                        )
                    },
                });
                self.hub.emit(UiEvent::TeamProposal {
                    project_id: project_id.clone(),
                    team: mine.team.clone(),
                    state: ProposedState::Refused,
                    reason: answer.reason.clone(),
                });
            } else {
                let now = now_ms();
                let due = mine.tried.is_none_or(|t| now - t >= RETRY_MS);
                if due {
                    mine.state = ProposedState::Accepted;
                    mine.tried = Some(now);
                    self.propose_save(&project_id, Some(&mine));
                    let choice = Some(mine.choice.clone());
                    match self.team_share(&project_id, &mine.team, choice).await {
                        Ok(_) => {
                            self.propose_save(&project_id, None);
                            self.hub.emit(UiEvent::Toast {
                                text: tr!(
                                    "{team} a accepté « {name} » : il est partagé.",
                                    "{team} accepted “{name}”: it is shared.",
                                    team = team_name,
                                    name = mine.name
                                ),
                            });
                            self.hub.emit(UiEvent::TeamProposal {
                                project_id: project_id.clone(),
                                team: mine.team.clone(),
                                state: ProposedState::Accepted,
                                reason: String::new(),
                            });
                        }
                        Err(e) => {
                            log::warn!(
                                "team proposal of {project_id}: accepted, the share stopped: {e:#}"
                            );
                            self.hub.emit(UiEvent::Toast {
                                text: tr!(
                                    "{team} a accepté « {name} », mais le partage s’est arrêté : {e}",
                                    "{team} accepted “{name}”, but sharing stopped: {e}",
                                    team = team_name,
                                    name = mine.name,
                                    e = format!("{e:#}")
                                ),
                            });
                        }
                    }
                }
            }
            if let Some(f) = FOLLOWING.lock().as_mut() {
                f.remove(&project_id);
            }
        }
    }
}

fn member_id(hex_id: &str) -> Result<MemberId> {
    let mut b = [0u8; 16];
    hex::decode_to_slice(hex_id.trim(), &mut b).map_err(|_| anyhow!("a member's id"))?;
    Ok(MemberId(b))
}

#[cfg(test)]
#[path = "teampropose_tests.rs"]
mod tests;

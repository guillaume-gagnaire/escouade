//! The team's list of projects on this device (TS-8): read at each reading of the team (an administrator's device
//! writes again the projects of an administrator who left), shown in « Projets de l'équipe », written by an
//! administrator. What the window makes of it (the projects already here, « Cloner ») is `team_projects.rs`'s.

use escouade_team::catalog::{self, Catalog, Listed};
use escouade_team::crypto::Role;
use escouade_team::proposals::{self, Proposals};

use super::{say, Teams};

/// A member of the team, as the access of a project names them.
#[derive(Clone, Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    pub id: String,
    pub admin: bool,
    pub me: bool,
}

/// What a team's list is, with what the window needs to write it.
#[derive(Clone, Debug)]
pub struct CatalogOf {
    pub name: String,
    pub admin: bool,
    pub me: String,
    pub members: Vec<MemberView>,
    pub catalog: Catalog,
    /// What members proposed (TS-7: the Kanban of a project of the list), read by an administrator's device.
    pub proposals: Proposals,
}

fn refused(e: &escouade_team::Error) -> String {
    match e {
        escouade_team::Error::Refused(why) => tr!(
            "La liste refuse ce projet : {why}",
            "The list refuses this project: {why}"
        ),
        e => say(e),
    }
}

impl Teams {
    /// Reads the team's list after its stream; an administrator's device writes again the projects of an
    /// administrator who left. An error is logged: the team's reading goes on.
    pub(super) async fn read_catalog(&self, t: &mut escouade_team::Team) {
        if let Err(e) = catalog::sync(t).await {
            log::warn!("teams: the list of projects not read: {}", say(&e));
            return;
        }
        if let Err(e) = catalog::serve(t, super::now()).await {
            log::warn!("teams: the list of projects not served: {}", say(&e));
        }
        // The proposals (TU-3): an administrator sees the projects proposed in « À toi », a member the answers to his.
        if let Err(e) = proposals::sync(t).await {
            log::info!("teams: the proposals not read: {}", say(&e));
        }
    }

    fn catalog_of(&self, id: &str, t: &escouade_team::Team, catalog: Catalog) -> CatalogOf {
        let proposals = proposals::view(t).unwrap_or_default();
        let me = t.identity().member;
        let members = t
            .members()
            .unwrap_or_default()
            .into_iter()
            .map(|(m, role, _)| MemberView {
                id: m.to_string(),
                admin: role == Role::Admin,
                me: m == me,
            })
            .collect();
        CatalogOf {
            name: self.known(id).map(|k| k.name).unwrap_or_default(),
            admin: t.is_admin().unwrap_or(false),
            me: me.to_string(),
            members,
            catalog,
            proposals,
        }
    }

    /// The people of a team as this device knows them (no server): each, this device's member, and whether it is an
    /// administrator. None while the team is busy (read again later).
    pub fn members_view(&self, id: &str) -> Option<(Vec<MemberView>, String, bool)> {
        let team = self.team(id).ok()?;
        let t = team.try_lock().ok()?;
        let me = t.identity().member;
        let members = t
            .members()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, role, _)| matches!(role, Role::Admin | Role::Member))
            .map(|(m, role, _)| MemberView {
                id: m.to_string(),
                admin: role == Role::Admin,
                me: m == me,
            })
            .collect();
        Some((members, me.to_string(), t.is_admin().unwrap_or(false)))
    }

    /// The team's list as this device read it last, without the server (TS-7: the Kanban a project of the team joins).
    pub fn catalog_view(&self, id: &str) -> Option<Catalog> {
        let team = self.team(id).ok()?;
        let t = team.try_lock().ok()?;
        catalog::view(&t).ok()
    }

    /// A member proposes to the administrators the Kanban `board` for the project `project` of the list (TS-7).
    pub async fn propose_board(&self, id: &str, project: &str, board: &str) -> Result<(), String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        proposals::propose(&mut t, project, board, super::now())
            .await
            .map(|_| ())
            .map_err(|e| say(&e))
    }

    /// The proposals as this device read them last, without the server (« À toi », the badge of the team).
    pub fn proposals_view(&self, id: &str) -> Option<Proposals> {
        let team = self.team(id).ok()?;
        let t = team.try_lock().ok()?;
        proposals::view(&t).ok()
    }

    /// The proposals read from the server (offline: as this device read them last).
    pub async fn proposals(&self, id: &str) -> Result<Proposals, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        match proposals::sync(&mut t).await {
            Ok(p) => Ok(p),
            Err(e) => {
                log::info!("teams: the proposals read offline: {}", say(&e));
                proposals::view(&t).map_err(|e| say(&e))
            }
        }
    }

    /// A member proposes a whole project to the administrators (TU-3): its id in the stream.
    pub async fn propose_project(
        &self,
        id: &str,
        name: &str,
        repos: Vec<catalog::Repo>,
        prefix: &str,
        offer: proposals::Offer,
        author: &str,
    ) -> Result<String, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        proposals::propose_project(&mut t, name, repos, prefix, offer, author, super::now())
            .await
            .map(|(pid, _)| pid)
            .map_err(|e| refused(&e))
    }

    /// An administrator answers a project proposed (TU-3): accepted with its entry of the list, or refused.
    pub async fn answer_project(
        &self,
        id: &str,
        proposal: &str,
        item: Option<&str>,
        reason: &str,
    ) -> Result<Proposals, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        proposals::answer_project(&mut t, proposal, item, reason, super::now())
            .await
            .map_err(|e| say(&e))
    }

    /// A new journal of a Kanban, made by an administrator for a project proposed (TU-3): of the whole team (`None`) or
    /// kept to `members`, its prefix and name written. Its id (hex).
    pub async fn new_board(
        &self,
        id: &str,
        members: Option<std::collections::BTreeSet<escouade_team::crypto::MemberId>>,
        prefix: &str,
        name: &str,
    ) -> Result<String, String> {
        use escouade_team::crypto::ObjectId;
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let pid = t.create_project(members).await.map_err(|e| say(&e))?;
        let o = ObjectId(pid.0);
        t.set_field(pid, o, "prefix", serde_json::json!(prefix))
            .map_err(|e| e.to_string())?;
        t.set_field(pid, o, "name", serde_json::json!(name))
            .map_err(|e| e.to_string())?;
        if let Err(e) = t.sync_project(pid).await {
            log::info!("teams: the new Kanban not sent yet: {}", say(&e));
        }
        if let Err(e) = t.sync_access(pid).await {
            log::info!("teams: the new Kanban's access not sent yet: {}", say(&e));
        }
        Ok(hex::encode(pid.0))
    }

    /// The team's list, read from the server (offline: as this device read it last).
    pub async fn catalog(&self, id: &str) -> Result<CatalogOf, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let catalog = match catalog::sync(&mut t).await {
            Ok(c) => c,
            Err(e) => {
                log::warn!("teams: the list of projects read offline: {}", say(&e));
                catalog::view(&t).map_err(|e| say(&e))?
            }
        };
        if let Err(e) = proposals::sync(&mut t).await {
            log::info!("teams: the proposals not read: {}", say(&e));
        }
        Ok(self.catalog_of(id, &t, catalog))
    }

    /// An administrator adds a project to the list (`project` None) or changes it.
    pub async fn catalog_put(
        &self,
        id: &str,
        project: Option<&str>,
        listed: Listed,
    ) -> Result<(String, CatalogOf), String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let (pid, catalog) = catalog::put(&mut t, project, listed, super::now())
            .await
            .map_err(|e| refused(&e))?;
        Ok((pid, self.catalog_of(id, &t, catalog)))
    }

    /// An administrator takes a project out of the list.
    pub async fn catalog_remove(&self, id: &str, project: &str) -> Result<CatalogOf, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let catalog = catalog::remove(&mut t, project, super::now())
            .await
            .map_err(|e| say(&e))?;
        Ok(self.catalog_of(id, &t, catalog))
    }

    /// « Réessayer » after an alarm of the list.
    pub async fn catalog_retry(&self, id: &str) -> Result<CatalogOf, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let catalog = catalog::retry(&mut t).await.map_err(|e| say(&e))?;
        Ok(self.catalog_of(id, &t, catalog))
    }
}

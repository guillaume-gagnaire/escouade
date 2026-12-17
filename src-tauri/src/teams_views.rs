//! What this device last read of each team (ESC-919): its people, its list of projects, its proposals and its store, for
//! the views that go without the server (« À toi », the Kanban a project of the list joins, the revocations of the team's
//! store). A reading or a gesture holds the team for as long as its requests take, seconds with a server far away: a view
//! asked meanwhile is the last one, never an empty one. Kept after each reading of the team and each gesture on its list,
//! its proposals or its store ([`Held`]), read again at each view while nobody holds the team, and forgotten once the team
//! is over for this device or taken off it.

use std::ops::{Deref, DerefMut};

use escouade_team::catalog::{self, Catalog};
use escouade_team::plugins;
use escouade_team::proposals::{self, Proposals};
use escouade_team::Team;

use super::team_catalog::{people_of, People};
use super::{StoreOf, Teams};

#[derive(Default)]
pub(super) struct Views {
    people: Option<People>,
    catalog: Option<Catalog>,
    proposals: Option<Proposals>,
    store: Option<StoreOf>,
}

/// A team held by a reading or a gesture: what it left of the team is kept for the views when it lets go.
pub(super) struct Held<'a> {
    teams: &'a Teams,
    id: String,
    // Let go after `drop` below: `forget`, which waits for nobody to hold the team, clears the views after them.
    team: tokio::sync::OwnedMutexGuard<Team>,
}

impl Deref for Held<'_> {
    type Target = Team;
    fn deref(&self) -> &Team {
        &self.team
    }
}

impl DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut Team {
        &mut self.team
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.teams.keep_views(&self.id, &self.team);
    }
}

impl Teams {
    /// The team, once nobody else holds it.
    pub(super) async fn hold(&self, id: &str) -> Result<Held<'_>, String> {
        Ok(Held {
            teams: self,
            id: id.to_string(),
            team: self.team(id)?.lock_owned().await,
        })
    }

    /// Keeps what the views show of a team, as it is now.
    pub(super) fn keep_views(&self, id: &str, t: &Team) {
        let now = Views {
            people: people_of(t),
            catalog: catalog::view(t).ok(),
            proposals: proposals::view(t).ok(),
            store: plugins::view(t).ok().map(|s| self.store_of(id, t, s)),
        };
        let mut all = self.views.lock();
        // Over meanwhile: `over` says it, then forgets the views.
        if !self.ended(id) {
            all.insert(id.to_string(), now);
        }
    }

    pub(super) fn forget_views(&self, id: &str) {
        self.views.lock().remove(id);
    }

    /// A view of a team: read now when nobody holds it, else as it was last kept. None once the team is over for this
    /// device, or when it is not on it.
    fn last<T: Clone>(
        &self,
        id: &str,
        of: fn(&mut Views) -> &mut Option<T>,
        read: impl FnOnce(&Team) -> Option<T>,
    ) -> Option<T> {
        let team = self.team(id).ok()?;
        let free = team.try_lock().ok();
        let now = free.as_deref().and_then(read);
        let mut all = self.views.lock();
        if self.ended(id) {
            return None;
        }
        let kept = of(all.entry(id.to_string()).or_default());
        if now.is_some() {
            *kept = now;
        }
        kept.clone()
    }

    /// The people of a team as this device knows them (no server): each, this device's member, and whether it is an
    /// administrator.
    pub fn members_view(&self, id: &str) -> Option<People> {
        self.last(id, |v| &mut v.people, people_of)
    }

    /// The team's list as this device read it last, without the server (TS-7: the Kanban a project of the team joins).
    pub fn catalog_view(&self, id: &str) -> Option<Catalog> {
        self.last(id, |v| &mut v.catalog, |t| catalog::view(t).ok())
    }

    /// The proposals as this device read them last, without the server (« À toi », the badge of the team).
    pub fn proposals_view(&self, id: &str) -> Option<Proposals> {
        self.last(id, |v| &mut v.proposals, |t| proposals::view(t).ok())
    }

    /// The team's store as this device read it last, without the server.
    pub fn plugins_view(&self, id: &str) -> Option<StoreOf> {
        let read = |t: &Team| plugins::view(t).ok().map(|s| self.store_of(id, t, s));
        self.last(id, |v| &mut v.store, read)
    }

    /// Whether a view of this team is kept.
    #[cfg(test)]
    pub(crate) fn views_kept(&self, id: &str) -> bool {
        self.views.lock().contains_key(id)
    }
}

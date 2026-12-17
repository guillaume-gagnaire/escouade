//! A commit this device sent and has not heard about (SR7-01, `docs/TEAM-SERVER.md` §3.7).
//!
//! The server keeps the first commit of an epoch, and its answer can be lost: the device then does not know which way
//! it went, and reading the stream does not say either, since a commit on its way may still arrive. It keeps the
//! commit waiting and sends the same bytes again. Once it gave one up (the server refused it, another commit came), it
//! still keeps it **set aside** ([`SetAside`]), with what MLS needs to take it, until its group moves on: if that very
//! commit is in the stream after all, the device takes it as if the server had answered ([`TeamDevice::confirm_sent`])
//! instead of finding a commit that it cannot read.
//!
//! MLS gives no way back from a commit dropped: its own commit, whose private half is gone, is the one commit of the
//! stream a device cannot process. Nor does MLS say it is its own: it does not check the signature of a
//! message of the device's own leaf. The client keeps the digest of what it sent for that (`escouade-team`).

use openmls::prelude::{GroupId, MlsGroup, Proposal, Sender};
use openmls_traits::storage::{traits, Entity, StorageProvider, CURRENT_VERSION};
use openmls_traits::OpenMlsProvider;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::device::{PendingCommit, Publication, TeamDevice};
use crate::identity::{Identity, MemberId, ProjectId};
use crate::invite::{welcome_confirmation, WelcomeDelivery};
use crate::policy::CommitScope;
use crate::project::{check_project_commit, ProjectPublication};
use crate::roster::{Role, Roster};
use crate::{mls, Error};

/// The most commits a group keeps set aside, the newest: they all are of its current epoch.
pub const MAX_ASIDE: usize = 8;

/// A commit sent then given up, with the state MLS had of it: its private half, in the device's encrypted state (never
/// in a log). Forgotten once the group is at another epoch.
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct SetAside {
    pub(crate) sent: PendingCommit,
    /// The group's state in the provider's storage (the staged commit), as it was while the commit waited.
    state: String,
}

impl std::fmt::Debug for SetAside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetAside")
            .field("from_epoch", &self.sent.from_epoch)
            .finish_non_exhaustive()
    }
}

/// The group's state as the storage holds it, moved without being read.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct RawGroupState(serde_json::Value);

impl Entity<CURRENT_VERSION> for RawGroupState {}
impl traits::GroupState<CURRENT_VERSION> for RawGroupState {}

/// Sets `sent`, the commit `group` waits on, aside in `aside`.
pub(crate) fn set_aside<P: OpenMlsProvider>(
    provider: &P,
    group: &MlsGroup,
    sent: PendingCommit,
    aside: &mut Vec<SetAside>,
) -> Result<(), Error> {
    if group.epoch().as_u64() != sent.from_epoch || group.pending_commit().is_none() {
        return Ok(());
    }
    let state: Option<RawGroupState> = provider
        .storage()
        .group_state(group.group_id())
        .map_err(mls)?;
    let Some(state) = state else {
        return Ok(());
    };
    let state = serde_json::to_string(&state).map_err(|e| Error::Encoding(e.to_string()))?;
    aside.push(SetAside { sent, state });
    let over = aside.len().saturating_sub(MAX_ASIDE);
    aside.drain(..over);
    Ok(())
}

/// The group with a commit set aside waiting again, as before it was given up.
fn taken_back<P: OpenMlsProvider>(
    provider: &P,
    group_id: &GroupId,
    aside: &SetAside,
) -> Result<MlsGroup, Error> {
    let state: RawGroupState =
        serde_json::from_str(&aside.state).map_err(|e| Error::Encoding(e.to_string()))?;
    let storage = provider.storage();
    storage.write_group_state(group_id, &state).map_err(mls)?;
    MlsGroup::load(storage, group_id)
        .map_err(mls)?
        .ok_or_else(|| Error::Mls("the group is not in the storage".into()))
}

/// An entry by the code this device staged and waits on (MT-6): what goes to the server, made again from the commit
/// that waits, byte for byte.
#[derive(Clone, Debug)]
pub struct PendingEntry {
    /// The request it admits.
    pub request: [u8; 16],
    pub member: MemberId,
    pub role: Role,
    pub epoch: u64,
    pub commit: Vec<u8>,
    pub welcome: WelcomeDelivery,
}

impl<P: OpenMlsProvider> TeamDevice<P> {
    /// Gives up the commit this device waits on, sent already: the invitation it used is given back, as by
    /// [`Self::abandon_pending`] (for a commit that never left), and it stays set aside until the group moves on.
    pub fn set_aside_pending(&mut self) -> Result<(), Error> {
        if let (Some(sent), Some(group)) = (self.pending.clone(), self.group.as_ref()) {
            set_aside(&self.provider, group, sent, &mut self.aside)?;
        }
        self.abandon_pending()
    }

    /// The server has the commit `commit` at this group's epoch: merges it when it is this device's, the one it waits on
    /// or one it had given up. None when it is neither: another's, for [`Self::process_commit`].
    pub fn confirm_sent(&mut self, commit: &[u8]) -> Result<Option<Publication>, Error> {
        if self.pending.as_ref().is_some_and(|p| p.commit == commit) {
            return self.confirm_pending().map(Some);
        }
        let epoch = self.epoch()?;
        let Some(found) = self
            .aside
            .iter()
            .find(|a| a.sent.from_epoch == epoch && a.sent.commit == commit)
            .cloned()
        else {
            return Ok(None);
        };
        // The commit made after it lost the epoch to it.
        self.abandon_pending()?;
        let group_id = self.group()?.group_id().clone();
        self.group = Some(taken_back(&self.provider, &group_id, &found)?);
        if let Some(inv) = found
            .sent
            .invitation_id
            .and_then(|id| self.invitations.get_mut(&id))
        {
            inv.used = true;
        }
        self.pending = Some(found.sent.clone());
        self.confirm_pending().map(Some)
    }

    /// The entry by the code this device waits on, if its pending commit is one.
    pub fn pending_entry(&self) -> Option<PendingEntry> {
        let pending = self.pending.as_ref().filter(|p| p.welcome_sent)?;
        let (request, secret) = (pending.invitation_id?, pending.invitation_secret?);
        let welcome = pending.welcome.clone()?;
        let group = self.group().ok()?;
        let staged = group.pending_commit()?;
        let after = staged.group_context();
        let member = staged
            .queued_proposals()
            .find_map(|q| match q.proposal() {
                Proposal::Add(add) => {
                    Identity::from_credential(add.key_package().leaf_node().credential()).ok()
                }
                _ => None,
            })?
            .member;
        let role = Roster::from_context(after).ok()?.role(&member)?;
        let confirmation = welcome_confirmation(
            &secret,
            group.group_id().as_slice(),
            after.epoch().as_u64(),
            staged.epoch_authenticator()?.as_slice(),
        );
        Some(PendingEntry {
            request,
            member,
            role,
            epoch: pending.from_epoch,
            commit: pending.commit.clone(),
            welcome: WelcomeDelivery {
                welcome,
                confirmation,
            },
        })
    }

    /// Whether the project's commit that waits still holds by the project's rules, the team as this device sees it now:
    /// the others check it against the team they see, so one made before a departure may no longer be taken by them.
    pub fn project_pending_holds(&self, project: &ProjectId) -> Result<bool, Error> {
        let Some(pending) = self.project_pending(project) else {
            return Ok(false);
        };
        let team = self.team_view()?;
        let group = self.project_group(project)?;
        let Some(staged) = group.pending_commit() else {
            return Ok(false);
        };
        let scope = match pending.own {
            Some(true) => CommitScope::Own,
            Some(false) => CommitScope::Admin,
            None => self.commit_scope()?,
        };
        let sender = Sender::Member(group.own_leaf_index());
        Ok(check_project_commit(group, &sender, staged, &team, scope).is_ok())
    }

    /// As [`Self::set_aside_pending`], for a project's own group.
    pub fn project_set_aside(&mut self, project: &ProjectId) -> Result<(), Error> {
        if let Some(g) = self.projects.get_mut(project) {
            if let (Some(sent), Some(group)) = (g.pending.clone(), g.group.as_ref()) {
                set_aside(&self.provider, group, sent, &mut g.aside)?;
            }
        }
        self.project_abandon(project)
    }

    /// As [`Self::confirm_sent`], for a project's own group.
    pub fn project_confirm_sent(
        &mut self,
        project: &ProjectId,
        commit: &[u8],
    ) -> Result<Option<ProjectPublication>, Error> {
        let waits = self.project_pending(project);
        if waits.is_some_and(|p| p.commit == commit) {
            return self.project_confirm(project).map(Some);
        }
        let epoch = self.project_epoch(project)?;
        let found = self.projects.get(project).and_then(|g| {
            g.aside
                .iter()
                .find(|a| a.sent.from_epoch == epoch && a.sent.commit == commit)
                .cloned()
        });
        let Some(found) = found else {
            return Ok(None);
        };
        self.project_abandon(project)?;
        let g = self.projects.get_mut(project).ok_or(Error::NotInProject)?;
        let group_id = GroupId::from_slice(&g.group_id);
        g.group = Some(taken_back(&self.provider, &group_id, &found)?);
        g.pending = Some(found.sent.clone());
        self.project_confirm(project).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{Change, Processed, SavedState};
    use crate::invite::Purpose;
    use crate::tests::{join, member, new_team, publish, sync};

    /// A commit of `device`, sent, then given up.
    fn given_up(device: &mut TeamDevice, change: &Change) -> Vec<u8> {
        let (_, commit) = device.stage(change).unwrap().commit.unwrap();
        device.set_aside_pending().unwrap();
        assert!(device.pending().is_none());
        commit
    }

    /// Any of the commits given up is taken when it is the one that won, the one waiting dropped, as it was staged.
    #[test]
    fn a_commit_given_up_is_taken_when_it_won() {
        let (mut relay, mut alice, _) = new_team(None);
        let who = Purpose::NewMember(Role::Member);
        let mut bob = join(&mut relay, &mut alice, who, member(2));
        let first = given_up(&mut alice, &Change::Rotate);
        let second = given_up(&mut alice, &Change::SetRole(member(2), Role::Admin));
        alice.stage(&Change::Rotate).unwrap();
        // Kept with the state, as text.
        let saved = serde_json::to_string(&alice.saved_state()).unwrap();
        alice.aside = serde_json::from_str::<SavedState>(&saved).unwrap().aside;
        assert!(!format!("{:?}", alice.aside).contains("PendingCommit"));

        relay.commits.push(second.clone());
        assert!(alice.confirm_sent(b"another's").unwrap().is_none());
        let rest = alice.confirm_sent(&second).unwrap().unwrap();
        assert!(rest.history.is_some());
        publish(&mut relay, rest);
        sync(&relay, &mut [&mut bob]);
        assert_eq!(alice.checkpoint(), bob.checkpoint());
        assert_eq!(alice.roster().unwrap().role(&member(2)), Some(Role::Admin));
        assert!(alice.pending().is_none() && alice.saved_state().aside.is_empty());
        // The other lost its epoch for good.
        assert!(alice.confirm_sent(&first).unwrap().is_none());
        assert!(bob.process_commit(&first).is_err());
        publish(&mut relay, alice.rotate().unwrap());
        sync(&relay, &mut [&mut bob]);
        assert_eq!(alice.checkpoint(), bob.checkpoint());
    }

    /// The state a version before this one left: nothing set aside, a commit that does not say whose devices it changes.
    #[test]
    fn a_state_of_before_is_read() {
        let (_, mut alice, _) = new_team(None);
        alice.stage(&Change::Rotate).unwrap();
        let mut saved = serde_json::to_value(alice.saved_state()).unwrap();
        saved.as_object_mut().unwrap().remove("aside").unwrap();
        let pending = saved["pending"].as_object_mut().unwrap();
        assert_eq!(pending.remove("own").unwrap(), false);
        let state: SavedState = serde_json::from_value(saved).unwrap();
        assert!(state.aside.is_empty());
        assert_eq!(state.pending.unwrap().own, None);
    }

    /// Another's commit wins: what was set aside goes with the epoch.
    #[test]
    fn what_is_set_aside_goes_with_its_epoch_and_is_bounded() {
        let (mut relay, mut alice, _) = new_team(None);
        let who = Purpose::NewMember(Role::Admin);
        let mut dave = join(&mut relay, &mut alice, who, member(4));
        let mut sent = Vec::new();
        for _ in 0..MAX_ASIDE + 2 {
            sent.push(given_up(&mut alice, &Change::Rotate));
        }
        assert_eq!(alice.aside.len(), MAX_ASIDE);
        // Past the bound, its own commit is one it cannot read, and the group stays as it is.
        assert!(alice.confirm_sent(&sent[0]).unwrap().is_none());
        alice.process_commit(&sent[0]).unwrap_err();
        assert_eq!(alice.epoch().unwrap(), 1);
        publish(&mut relay, dave.rotate().unwrap());
        assert_eq!(
            alice.process_commit(&relay.commits[1]).unwrap(),
            Processed::Epoch(2)
        );
        assert!(alice.aside.is_empty());
        assert_eq!(alice.checkpoint(), dave.checkpoint());
    }
}

//! The devices the server has in the team and the team's group does not (ESC-917).
//!
//! **Why it is looked at.** The server cuts a person by the ids of their devices, and the group's leaves say ids that
//! their own devices wrote. A device taken out of the group by its member stays in the team on the server, and so does one
//! whose leaf says another id. So an administrator's device compares the server's list to the group, after a removal and
//! at each new epoch, and revokes there what has nothing to do there any more, the administrators first.
//!
//! **In this order**: the server's list, **then** the stream to its end, then the judgement. Whoever was let in before
//! the list was made is in the group by then: an administrator's device never revokes the one another has just let in. And
//! a revocation is of the very entry that was listed (`revoke_entry`): a device that came in again since is left alone.
//!
//! **A device that enters is left alone** ([`Leaves::over`]): one whose account is still to admit it, one whose leaf is
//! still to come and whose inviter is there to let it in, one that recovers the team. What tells it from a device of
//! before is the epoch it entered the server at: a leaf added after that epoch means that it is in, and gone if the leaf
//! is. An entry nobody answers ends by itself ([`ENTRY_SECS`], [`RECOVERY_SECS`]).
//!
//! **The list is the server's word**: it decides what is revoked on the server and nothing else. No commit, no message of
//! the team comes from it.

use std::collections::{BTreeMap, BTreeSet};

use escouade_team_crypto::{Change, DeviceId, DeviceKind, Identity, MemberId, TeamDevice};
use serde::{Deserialize, Serialize};

use super::{Served, Team};
use crate::client::ClientError;
use crate::storage::TeamProvider;
use crate::wire::{self, DeviceInfo};
use crate::{CryptoError, Error};

/// How long a device that never had a leaf is left to enter. An invitation lasts three days, and its request no longer:
/// past that, nobody can let it in.
const ENTRY_SECS: u64 = 4 * 86_400;

/// The same for a recovery: the operator's token lasts seven days, and the app goes on with it as long.
const RECOVERY_SECS: u64 = 8 * 86_400;

/// Between two comparisons at the same epoch: the entries nobody answers, and what a server restored brings back.
const EVERY_SECS: u64 = 6 * 3600;

/// The same when something was left to do: the server refused, did not answer, or still has a device it was told to
/// revoke.
const AGAIN_SECS: u64 = 5 * 60;

/// How many times a removal revokes what it still finds on the server before it says so.
const CHECKS: usize = 3;

/// The last comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Compared {
    epoch: u64,
    at: u64,
    /// Something is left to do.
    left: bool,
}

impl Compared {
    fn due(last: Option<Compared>, epoch: u64, now: u64) -> bool {
        last.is_none_or(|c| {
            let every = if c.left { AGAIN_SECS } else { EVERY_SECS };
            c.epoch != epoch || now.abs_diff(c.at) >= every
        })
    }
}

/// A leaf, as long as the group had it: a device of the same id that comes back has another key, hence another leaf.
#[derive(Clone, Copy, Debug)]
struct Stay {
    device: [u8; 16],
    member: MemberId,
    /// The first and the last epoch it was in.
    first: u64,
    last: u64,
}

/// The leaves of the team's group, those of now and those of before, to judge the server's list by.
#[derive(Debug, Default)]
pub(super) struct Leaves {
    now: BTreeMap<[u8; 16], BTreeSet<MemberId>>,
    /// A recovery leaf is in the group.
    recovery: bool,
    stays: Vec<Stay>,
}

/// The epoch a listed device entered at: 0 when the server does not say it.
fn entered(d: &DeviceInfo) -> u64 {
    d.entry.as_ref().map_or(0, |e| e.epoch)
}

impl Leaves {
    pub(super) fn of(device: &TeamDevice<TeamProvider>) -> Result<Leaves, Error> {
        let mut out = Leaves::default();
        for leaf in device.leaves()? {
            match leaf.kind {
                DeviceKind::Device => {
                    out.now
                        .entry(leaf.device.0)
                        .or_default()
                        .insert(leaf.member);
                }
                DeviceKind::Recovery => out.recovery = true,
            }
        }
        let mut stays: BTreeMap<(&[u8], [u8; 16]), Stay> = BTreeMap::new();
        for record in device.records() {
            for m in &record.members {
                let Ok(who) = Identity::from_bytes(&m.identity) else {
                    continue;
                };
                if who.kind != DeviceKind::Device {
                    continue;
                }
                stays
                    .entry((&m.signature_key, who.device.0))
                    .and_modify(|s| {
                        s.first = s.first.min(record.epoch);
                        s.last = s.last.max(record.epoch);
                    })
                    .or_insert(Stay {
                        device: who.device.0,
                        member: who.member,
                        first: record.epoch,
                        last: record.epoch,
                    });
            }
        }
        out.stays = stays.into_values().collect();
        Ok(out)
    }

    fn has(&self, device: &[u8]) -> bool {
        <[u8; 16]>::try_from(device).is_ok_and(|d| self.now.contains_key(&d))
    }

    /// Whether the group has a leaf of someone else than `member` under this id. Two leaves may have one in a team of
    /// before (ESC-917): the device is then left to whoever stays.
    fn of_another(&self, device: &[u8], member: &MemberId) -> bool {
        <[u8; 16]>::try_from(device)
            .ok()
            .and_then(|id| self.now.get(&id))
            .is_some_and(|of| of.iter().any(|m| m != member))
    }

    fn member_of(&self, device: &[u8]) -> Option<MemberId> {
        self.stays
            .iter()
            .filter(|s| s.device == device)
            .max_by_key(|s| s.last)
            .map(|s| s.member)
    }

    /// Whether the leaf `s` that says the id of `d` is that device's own. Someone else's invitation brings a new person:
    /// a leaf of a member who was there already is one they made under the id of a device that enters.
    fn is_its_own(&self, s: &Stay, d: &DeviceInfo) -> bool {
        let by = d.entry.as_ref().and_then(|e| e.by.as_deref());
        match by.and_then(|by| self.member_of(by)) {
            Some(inviter) if inviter != s.member => !self
                .stays
                .iter()
                .any(|o| o.member == s.member && o.device != s.device && o.first < s.first),
            _ => true,
        }
    }

    /// Whether a device of the server's list has nothing to do there any more.
    pub(super) fn over(&self, d: &DeviceInfo, list: &[DeviceInfo]) -> bool {
        // A device that is out, or a server that does not say how it came: nothing is guessed.
        let Some(entry) = d.entry.as_ref().filter(|_| !d.revoked) else {
            return false;
        };
        if entry.waits || self.has(&d.id) {
            return false;
        }
        let was_in = self.stays.iter().any(|s| {
            s.device.as_slice() == d.id
                && (s.first > entry.epoch || entry.epoch == 0)
                && self.is_its_own(s, d)
        });
        if was_in {
            return true;
        }
        if entry.recovery {
            return !self.recovery && entry.age > RECOVERY_SECS;
        }
        // Its inviter alone lets it in: a device of the group, or one that recovers the team.
        let recovers = |by: &[u8]| {
            list.iter()
                .any(|l| l.id == by && !l.revoked && l.entry.as_ref().is_some_and(|e| e.recovery))
        };
        if entry
            .by
            .as_deref()
            .is_some_and(|by| !self.has(by) && !recovers(by))
        {
            return true;
        }
        entry.age > ENTRY_SECS
    }

    /// Whether a device of the server's list, in the team or not, is one of `member`'s: it has a leaf of theirs since it
    /// entered, or had one.
    pub(super) fn is_of(&self, d: &DeviceInfo, member: &MemberId) -> bool {
        let at = entered(d);
        !self.of_another(&d.id, member)
            && self.stays.iter().any(|s| {
                s.device.as_slice() == d.id
                    && s.member == *member
                    && s.last >= at
                    && (s.first <= at || self.is_its_own(s, d))
            })
    }

    /// The devices of `member`: those of the server's list that are theirs ([`Leaves::is_of`]), and those the group alone
    /// shows, a list that hides one being no reason not to name it.
    pub(super) fn of_member(&self, list: &[DeviceInfo], member: &MemberId) -> BTreeSet<[u8; 16]> {
        let hidden = self
            .now
            .iter()
            .filter(|(d, of)| of.iter().eq([member]) && !list.iter().any(|l| l.id == d.as_slice()));
        let listed = list.iter().filter(|d| self.is_of(d, member));
        hidden
            .map(|(d, _)| *d)
            .chain(listed.filter_map(|d| <[u8; 16]>::try_from(d.id.as_slice()).ok()))
            .collect()
    }

    /// Whether the leaf the group has under the id of `d` is one of before: the device came in again since, by an
    /// invitation of the device `me`, or it is out.
    pub(super) fn is_of_before(&self, d: &DeviceInfo, me: &[u8]) -> bool {
        let Some(entry) = d.entry.as_ref().filter(|_| !d.revoked) else {
            return d.revoked;
        };
        let last = self.stays.iter().map(|s| s.last).max();
        let mut now = self
            .stays
            .iter()
            .filter(|s| s.device.as_slice() == d.id && Some(s.last) == last);
        entry.by.as_deref() == Some(me) && now.all(|s| s.first <= entry.epoch)
    }

    /// The accounts of the devices the group has of other members than `member`.
    pub(super) fn accounts_but(&self, list: &[DeviceInfo], member: &MemberId) -> BTreeSet<Vec<u8>> {
        list.iter()
            .filter(|d| self.of_another(&d.id, member))
            .filter_map(|d| d.account.clone())
            .collect()
    }
}

impl Team {
    /// The server's list of the team's devices, then the group as the stream read to its end has it: in that order.
    pub(super) async fn listed(&mut self) -> Result<(Vec<DeviceInfo>, Leaves), Error> {
        let list = self.client.devices().await?;
        self.sync().await?;
        if self.device.is_removed() {
            return Err(CryptoError::NotInTeam.into());
        }
        let leaves = Leaves::of(&self.device)?;
        Ok((list, leaves))
    }

    /// Revokes on the server the devices that have nothing to do in the team any more, the administrators first, then
    /// reads its list again: how many are still there.
    pub(super) async fn take_strays_out(&mut self) -> Result<usize, Error> {
        let me = self.client.device();
        let over = |list: &[DeviceInfo], leaves: &Leaves| -> Vec<DeviceInfo> {
            let mut over: Vec<DeviceInfo> = list
                .iter()
                .filter(|d| d.id != me && leaves.over(d, list))
                .cloned()
                .collect();
            over.sort_by_key(|d| d.role != wire::Role::Admin);
            over
        };
        let (list, leaves) = self.listed().await?;
        let strays = over(&list, &leaves);
        if strays.is_empty() {
            return Ok(0);
        }
        log::info!(
            "team: {} devices of the server are not in the group: revoked",
            strays.len()
        );
        for d in &strays {
            let Some(entry) = &d.entry else { continue };
            match self.client.revoke_entry(&d.id, entry).await {
                Ok(_) => {}
                Err(e) if e.code() == Some("entered_again") => {}
                // Said by the list read again: it is still there.
                Err(e) if e.code() == Some("last_admin") => {}
                Err(ClientError::Refused { status: 403, .. }) => {
                    return Err(self.not_admin().await)
                }
                Err(e) => return Err(e.into()),
            }
        }
        let (list, leaves) = self.listed().await?;
        Ok(over(&list, &leaves).len())
    }

    /// Takes the leaf of before of a device that comes back out of the group (its copies removed from it, the team
    /// recovered): its request's six words were confirmed, and no two devices have the same id. Its member may do it for
    /// their own device; for another, the server must say that the device that bears this id came in again by this
    /// device's invitation, else the request only claims the id of someone. False when nothing was done.
    pub(super) async fn make_room(&mut self, device: DeviceId) -> Result<bool, Error> {
        let me = self.client.device();
        let own = self.identity();
        let leaves = self.device.leaves()?;
        let mut before = leaves.iter().filter(|l| l.device == device);
        if device == own.device {
            return Ok(false);
        }
        if !before.all(|l| l.member == own.member) {
            if !self.device.is_admin()? {
                return Ok(false);
            }
            let (list, leaves) = self.listed().await?;
            let found = list.iter().find(|d| d.id == device.0);
            if !found.is_some_and(|d| leaves.is_of_before(d, &me)) {
                return Ok(false);
            }
        }
        self.apply(Change::RemoveDevice(device)).await?;
        Ok(true)
    }

    /// After a removal (ESC-917): the server's list compared until it shows no device left that has nothing to do in the
    /// team. What is still there after a few tries is said: the removal is not done yet.
    pub(super) async fn none_left(&mut self, member: &MemberId) -> Result<(), Error> {
        let mut left = 0;
        for _ in 0..CHECKS {
            left = self.take_strays_out().await?;
            if left == 0 {
                break;
            }
        }
        if left == 0 {
            // A server of before does not say how a device came in: at least, none of this person's is there.
            let (list, leaves) = self.listed().await?;
            left = list
                .iter()
                .filter(|d| !d.revoked && d.entry.is_none() && !leaves.has(&d.id))
                .filter(|d| leaves.is_of(d, member))
                .count();
        }
        if left > 0 {
            return Err(Error::StillOnServer { devices: left });
        }
        Ok(())
    }

    /// [`Team::take_strays_out`] at each new epoch, by an administrator's device; at the same epoch, now and then, and a
    /// little sooner while something is left to do. A refusal waits as long: the list is never read at each reading of
    /// the stream.
    pub(super) async fn strays_in_step(
        &mut self,
        now: u64,
        served: &mut Served,
    ) -> Result<(), Error> {
        if !self.device.is_admin()? || !Compared::due(self.meta.compared, self.epoch()?, now) {
            return Ok(());
        }
        // Noted before anything is asked: a server that refuses is not asked again at once.
        self.note_compared(now, true)?;
        match self.take_strays_out().await {
            Ok(left) => {
                served.strays = left;
                self.note_compared(now, left > 0)
            }
            // Not an administrator of the server yet: another one does it.
            Err(Error::RoleNotInStep | Error::Crypto(CryptoError::NotAdmin)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn note_compared(&mut self, at: u64, left: bool) -> Result<(), Error> {
        let epoch = self.device.epoch()?;
        self.step(|t| {
            t.meta.compared = Some(Compared { epoch, at, left });
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::DeviceEntry;

    const MINUTE: u64 = 60;
    const DAY: u64 = 86_400;

    fn who(n: u8) -> MemberId {
        MemberId([n; 16])
    }

    /// A leaf of member `of` under the id `device`, from `first` to `last`; in the group now when it goes to epoch 20.
    fn leaves(of: &[(u8, u8, u64, u64)]) -> Leaves {
        let mut l = Leaves::default();
        for (member, device, first, last) in of.iter().copied() {
            if last == 20 {
                l.now.entry([device; 16]).or_default().insert(who(member));
            }
            l.stays.push(Stay {
                device: [device; 16],
                member: who(member),
                first,
                last,
            });
        }
        l
    }

    fn device(id: u8, epoch: u64, age: u64, by: Option<u8>) -> DeviceInfo {
        DeviceInfo {
            id: vec![id; 16],
            public_key: vec![0; 32],
            role: wire::Role::Member,
            revoked: false,
            online: false,
            seen: None,
            account: None,
            entry: Some(DeviceEntry {
                epoch,
                since: 0,
                age,
                by: by.map(|b| vec![b; 16]),
                recovery: false,
                waits: false,
            }),
        }
    }

    fn over(l: &Leaves, d: &DeviceInfo) -> bool {
        l.over(d, std::slice::from_ref(d))
    }

    #[test]
    fn a_device_is_over_once_its_leaf_is_gone_and_never_before_it_came() {
        // Alice (1) founded the team and is in it; Bob (2) was in from 5 to 12.
        let l = leaves(&[(1, 1, 0, 20), (2, 2, 5, 12)]);
        assert!(!over(&l, &device(1, 0, 9 * DAY, None)));
        assert!(over(&l, &device(2, 4, 9 * DAY, Some(1))));
        // The same device, in again since: another entry, whose leaf is still to come.
        assert!(!over(&l, &device(2, 12, MINUTE, Some(1))));
        assert!(!over(&l, &device(2, 15, MINUTE, Some(1))));
        // Already out, or one the server says nothing of: nothing is guessed.
        let mut out = device(2, 4, 9 * DAY, Some(1));
        out.revoked = true;
        assert!(!over(&l, &out));
        (out.revoked, out.entry) = (false, None);
        assert!(!over(&l, &out));
        // Entered before the server noted the epochs: it was in, it no longer is.
        assert!(over(&l, &device(2, 0, 9 * DAY, None)));
    }

    #[test]
    fn a_device_that_enters_waits_for_its_inviter_and_not_for_ever() {
        let l = leaves(&[(1, 1, 0, 20), (2, 2, 5, 12)]);
        assert!(!over(&l, &device(3, 18, 3 * DAY, Some(1))));
        assert!(over(&l, &device(3, 18, 5 * DAY, Some(1))));
        // Nobody is left to let it in.
        assert!(over(&l, &device(3, 11, MINUTE, Some(2))));
        // Its words still to compare: the server ends it by itself.
        let mut waits = device(3, 11, 5 * DAY, Some(2));
        waits.entry.as_mut().unwrap().waits = true;
        assert!(!over(&l, &waits));
    }

    #[test]
    fn a_recovery_under_way_is_left_alone_with_who_it_lets_in() {
        let mut l = leaves(&[(1, 1, 0, 20)]);
        let mut seat = device(8, 18, 7 * DAY, None);
        seat.entry.as_mut().unwrap().recovery = true;
        assert!(!over(&l, &seat));
        let mut old = seat.clone();
        old.entry.as_mut().unwrap().age = 9 * DAY;
        assert!(over(&l, &old));
        // Its leaf in the group, under another id: as long as it takes.
        l.recovery = true;
        assert!(!over(&l, &old));
        let guest = device(9, 19, MINUTE, Some(8));
        assert!(!l.over(&guest, &[seat.clone(), guest.clone()]));
        seat.revoked = true;
        assert!(l.over(&guest, &[seat, guest.clone()]));
    }

    #[test]
    fn a_leaf_under_the_id_of_someone_else_s_device_does_not_name_it() {
        // Bob (2), there since 5, has a leaf since 15 under the id of a device Alice invited at 14.
        let l = leaves(&[(1, 1, 0, 20), (2, 2, 5, 20), (2, 9, 15, 20)]);
        let guest = device(9, 14, MINUTE, Some(1));
        let bobs = device(2, 4, 9 * DAY, Some(1));
        let list = [guest.clone(), bobs.clone()];
        assert_eq!(l.of_member(&list, &who(2)), BTreeSet::from([[2; 16]]));
        // Bob's own other device is his.
        let own = device(9, 14, MINUTE, Some(2));
        assert!(l.is_of(&own, &who(2)));
        // Bob out: the guest's leaf gone with his, the guest is still to be let in.
        let after = leaves(&[(1, 1, 0, 20), (2, 2, 5, 16), (2, 9, 15, 16)]);
        assert!(!over(&after, &guest));
        assert!(over(&after, &bobs));
        // In a team of before, two leaves under one id: the device is whoever stays's.
        let two = leaves(&[(1, 1, 0, 20), (3, 3, 4, 20), (2, 2, 5, 20), (2, 3, 8, 20)]);
        let carols = device(3, 3, 9 * DAY, Some(1));
        assert!(!two.is_of(&carols, &who(2)));
        assert_eq!(two.of_member(&[carols], &who(2)), BTreeSet::from([[2; 16]]));
    }

    #[test]
    fn a_leaf_is_of_before_once_its_device_came_in_again_by_this_one() {
        let l = leaves(&[(1, 1, 0, 20), (2, 2, 5, 20)]);
        assert!(l.is_of_before(&device(2, 18, MINUTE, Some(1)), &[1; 16]));
        // By the invitation its leaf came by, by another's, or by none: it is the device of that leaf.
        for (epoch, by) in [(4, Some(1)), (18, Some(3)), (18, None)] {
            assert!(!l.is_of_before(&device(2, epoch, MINUTE, by), &[1; 16]));
        }
        let mut out = device(2, 4, DAY, Some(3));
        out.revoked = true;
        assert!(l.is_of_before(&out, &[1; 16]));
    }

    #[test]
    fn a_comparison_is_due_at_each_epoch_then_now_and_then() {
        let done = Compared {
            epoch: 4,
            at: 1000,
            left: false,
        };
        assert!(Compared::due(None, 4, 1000));
        assert!(!Compared::due(Some(done), 4, 1000 + EVERY_SECS - 1));
        assert!(Compared::due(Some(done), 4, 1000 + EVERY_SECS));
        assert!(Compared::due(Some(done), 5, 1001));
        let left = Compared { left: true, ..done };
        assert!(!Compared::due(Some(left), 4, 1000 + AGAIN_SECS - 1));
        assert!(Compared::due(Some(left), 4, 1000 + AGAIN_SECS));
    }
}

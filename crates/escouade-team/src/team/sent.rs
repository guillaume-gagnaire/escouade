//! The commits this device sent, until it knows which way each one went (SR7-01, `docs/TEAM-SERVER.md` §3.7).
//!
//! A commit can leave and its answer be lost: the line cut, a proxy that gives up before the server, an app that stops.
//! The stream not having it yet says nothing, since it may still arrive. So the device never gives up a commit on that
//! alone: it **sends the same bytes again** and the server's answer decides, the epoch taken, by this commit or by
//! another, which the stream then shows ([`Team::send_pending`]). Only an answer that refuses the commit for good
//! ([`decides`]) lets the device make another; anything else leaves it waiting, kept on the disk, and the next work of
//! the device takes it up ([`Team::serve`]).
//!
//! A commit given up may still have been taken (a first sending that arrives after the refusal of the second). Two
//! things are kept for that: its MLS state, set aside until the group moves on (`escouade_team_crypto::sent`), with
//! which the device takes it when the stream shows it; and its **digest** ([`SentCommit`]), by which the device knows
//! its own commit: not by the author the server gives it, nor by the one MLS reads, which a device does not check on a
//! message of its own. A commit of this device is never found null nor declared so: the others took it. One whose state
//! is gone too stops the reading ([`Error::OwnCommit`]): the device comes back by a new invitation.

use escouade_team_crypto::{CommitScope, ProjectId};
use serde::{Deserialize, Serialize};

use super::{digest, is_null, Team};
use crate::client::ClientError;
use crate::{CryptoError, Error};

/// How many digests of its commits a device keeps, the newest; those of an epoch its group is past go first.
const SENT_KEPT: usize = 64;

/// A commit this device sent and whose outcome it does not know, or that it gave up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SentCommit {
    /// The project's own group, None for the team's.
    project: Option<ProjectId>,
    epoch: u64,
    #[serde(with = "hex::serde")]
    digest: [u8; 32],
}

/// What became of a commit sent.
pub(super) enum Sent {
    /// The server has it; the group is at this epoch.
    Taken(u64),
    /// The server does not take it, and said why: given up, the change to be made again if it is still to do.
    Refused(Error),
}

/// Whether an answer says that the server does not have the commit and will not take these bytes: a refusal it wrote
/// itself. An answer of anything else (a proxy's, the server's own failure), or none, says nothing of the commit.
pub(super) fn decides(e: &Error) -> bool {
    match e {
        Error::NoAccess => true,
        Error::Client(ClientError::EpochTaken(_) | ClientError::NotServed) => true,
        Error::Client(ClientError::Refused { status, error, .. }) => match status {
            // Too large for the server: it read nothing of it.
            413 => true,
            // To sign in again, or to come back later.
            401 | 408 | 425 | 429 => false,
            400..=499 => !error.is_empty(),
            507 => error == "quota",
            _ => false,
        },
        _ => false,
    }
}

impl Team {
    /// Notes a commit before it leaves, in the transaction that stages it or before it is sent again.
    pub(super) fn note_sent(&mut self, project: Option<ProjectId>, epoch: u64, commit: &[u8]) {
        let one = SentCommit {
            project,
            epoch,
            digest: digest(commit),
        };
        if self.meta.sent.contains(&one) {
            return;
        }
        self.meta
            .sent
            .retain(|s| s.project != project || s.epoch >= epoch);
        self.meta.sent.push(one);
        let over = self.meta.sent.len().saturating_sub(SENT_KEPT);
        self.meta.sent.drain(..over);
    }

    /// The commit is in the group: nothing to know it by any more (sent again by the server, it is a replay).
    pub(super) fn forget_sent(&mut self, project: Option<ProjectId>, epoch: u64, commit: &[u8]) {
        let d = digest(commit);
        self.meta
            .sent
            .retain(|s| (s.project, s.epoch, s.digest) != (project, epoch, d));
    }

    /// Whether this device made the commit of that digest and does not have it in its group.
    pub(super) fn is_own(&self, project: Option<ProjectId>, epoch: u64, digest: &[u8; 32]) -> bool {
        self.meta
            .sent
            .iter()
            .any(|s| s.project == project && s.epoch == epoch && s.digest == *digest)
    }

    /// What the refusal of a commit of the stream says, at the current epoch of its group: a null commit (SR2-02) is
    /// `Ok`, with why; this device's own is none, whatever it lacks to take it.
    pub(super) fn null_or_own(
        &self,
        project: Option<ProjectId>,
        epoch: u64,
        commit: &[u8],
        e: CryptoError,
    ) -> Result<String, Error> {
        if !is_null(&e) {
            return Err(e.into());
        }
        if self.is_own(project, epoch, &digest(commit)) {
            return Err(Error::OwnCommit { epoch });
        }
        Ok(e.to_string())
    }

    /// Takes the commit of the stream at the group's epoch when it is this device's, waiting or given up.
    pub(super) fn take_own(&mut self, epoch: u64, commit: &[u8]) -> Result<bool, Error> {
        let Some(rest) = self.device.confirm_sent(commit)? else {
            return Ok(false);
        };
        self.forget_sent(None, epoch, commit);
        self.meta.commits.insert(epoch, digest(commit));
        self.queue(rest);
        Ok(true)
    }

    /// As [`Team::take_own`], for a project's own group.
    pub(super) fn take_own_of(
        &mut self,
        project: ProjectId,
        epoch: u64,
        commit: &[u8],
    ) -> Result<bool, Error> {
        let Some(rest) = self.device.project_confirm_sent(&project, commit)? else {
            return Ok(false);
        };
        self.forget_sent(Some(project), epoch, commit);
        self.queue_project(project, rest);
        Ok(true)
    }

    /// Sends the team's commit that waits, for the first time or again: the same bytes, so that the server has one or
    /// the other, never both. An entry by the code goes as it did, with its Welcome (MT-6). Merged once the server has
    /// it, by its answer or by its stream. An error leaves it waiting.
    pub(super) async fn send_pending(&mut self) -> Result<Sent, Error> {
        let Some(pending) = self.device.pending() else {
            return Err(CryptoError::Mls("no pending commit".into()).into());
        };
        let (epoch, commit) = (pending.from_epoch, pending.commit.clone());
        let own = pending.own;
        if !self.is_own(None, epoch, &digest(&commit)) {
            // Staged by a version that kept no digest.
            self.step(|t| {
                t.note_sent(None, epoch, &commit);
                Ok(())
            })?;
        }
        let answer = match super::bycode::entry_waiting(self) {
            Some((request, accept)) => self
                .client
                .accept_request(&request, &accept)
                .await
                .map(|_| ()),
            None => {
                let own = match own {
                    Some(own) => own,
                    None => self.device.commit_scope()? == CommitScope::Own,
                };
                self.client
                    .append_commit(epoch, &commit, own)
                    .await
                    .map(|_| ())
            }
        };
        let why = match answer {
            Ok(()) => {
                self.step(|t| t.take_own(epoch, &commit).map(|_| ()))?;
                self.flush_what_fits().await?;
                return Ok(Sent::Taken(epoch + 1));
            }
            Err(e) => Error::from(e),
        };
        if matches!(why, Error::Client(ClientError::Net(_))) {
            return Err(why);
        }
        // The server can be read: its stream says whether it has the commit, and brings the one that won.
        self.sync().await?;
        if self.meta.commits.get(&epoch) == Some(&digest(&commit)) {
            return Ok(Sent::Taken(epoch + 1));
        }
        if !decides(&why) {
            return Err(why);
        }
        self.step(|t| Ok(t.device.set_aside_pending()?))?;
        Ok(Sent::Refused(why))
    }

    /// As [`Team::send_pending`], for a project's own group.
    pub(super) async fn send_project_pending(&mut self, project: ProjectId) -> Result<Sent, Error> {
        let Some(pending) = self.device.project_pending(&project) else {
            return Err(CryptoError::Mls("no pending commit".into()).into());
        };
        let (epoch, commit) = (pending.from_epoch, pending.commit.clone());
        let own = match pending.own {
            Some(own) => own,
            None => !self.device.is_admin()?,
        };
        if !self.is_own(Some(project), epoch, &digest(&commit)) {
            self.step(|t| {
                t.note_sent(Some(project), epoch, &commit);
                Ok(())
            })?;
        }
        let answer = self
            .client
            .append_project_commit(&project.0, epoch, &commit, own)
            .await;
        let why = match self.heard(answer) {
            Ok(_) => {
                self.step(|t| t.take_own_of(project, epoch, &commit).map(|_| ()))?;
                self.flush_what_fits().await?;
                return Ok(Sent::Taken(epoch + 1));
            }
            Err(e) => e,
        };
        if matches!(why, Error::Client(ClientError::Net(_)) | Error::NoAccess) {
            // No access: nothing to read there either.
            if decides(&why) {
                self.step(|t| Ok(t.device.project_set_aside(&project)?))?;
                return Ok(Sent::Refused(why));
            }
            return Err(why);
        }
        self.read_project_and_team(project).await?;
        if !self.is_own(Some(project), epoch, &digest(&commit)) {
            return Ok(Sent::Taken(epoch + 1));
        }
        if !decides(&why) {
            return Err(why);
        }
        self.step(|t| Ok(t.device.project_set_aside(&project)?))?;
        Ok(Sent::Refused(why))
    }

    /// Takes up what a cut left waiting, before the rest of a device's work ([`Team::serve`]). Refused, the change is
    /// for whoever asked it, or for what follows, to make again.
    pub(super) async fn send_what_waits(&mut self) -> Result<(), Error> {
        if self.device.pending().is_none() {
            return Ok(());
        }
        match self.send_pending().await {
            Ok(Sent::Taken(epoch)) => {
                log::info!("team: a commit sent without an answer is in, epoch {epoch}");
                Ok(())
            }
            Ok(Sent::Refused(why)) => {
                log::info!("team: a commit sent without an answer is given up: {why}");
                Ok(())
            }
            Err(e) if e.alarm().is_some() || matches!(e, Error::Client(ClientError::Net(_))) => {
                Err(e)
            }
            Err(e) => {
                log::warn!("team: a commit still waits for the server's answer: {e}");
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(status: u16, error: &str) -> Error {
        Error::Client(ClientError::Refused {
            status,
            error: error.into(),
            message: String::new(),
            retry_after: None,
        })
    }

    /// Only the server's own refusal gives a commit up: a failure, a proxy's page, a delay leave it waiting.
    #[test]
    fn only_a_refusal_of_the_server_decides() {
        for e in [
            refused(403, "not_admin"),
            refused(409, "epoch_reserved"),
            refused(409, "no_request"),
            refused(400, "bad_request"),
            refused(413, ""),
            refused(507, "quota"),
            Error::Client(ClientError::NotServed),
            Error::NoAccess,
        ] {
            assert!(decides(&e), "{e}");
        }
        for e in [
            refused(500, "internal"),
            refused(503, "busy"),
            refused(502, ""),
            refused(504, ""),
            refused(403, ""),
            refused(401, "unauthorized"),
            refused(408, "timeout"),
            refused(429, "rate_limited"),
            Error::Client(ClientError::Net("cut".into())),
            Error::Client(ClientError::Decode("not CBOR".into())),
        ] {
            assert!(!decides(&e), "{e}");
        }
    }
}

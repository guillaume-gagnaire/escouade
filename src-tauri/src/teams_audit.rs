//! The audit of the stations on this device (AU-4, `docs/TEAM-AUDIT.md` §3.3): the facts the core says of itself for a
//! team (`teamaudit.rs` makes them), put in the team's queue only when its audit is on, sealed to the key of the audit
//! and dropped on the server by `escouade_team::audit`. Read and sent at each reading of the team, and at once after a
//! fact; offline, they wait. Nothing here reads what another station dropped: a member's device opens none.

use escouade_audit::Fact;
use escouade_team::audit::{self, View};

use super::{say, Teams};

impl Teams {
    /// Reads the key of the audit (and whether it is on) after the team's stream, and sends what waits. An error is
    /// logged: the team's reading goes on.
    pub(super) async fn read_audit(&self, t: &mut escouade_team::Team) {
        if let Err(e) = audit::sync(t).await {
            log::info!("teams: the audit's facts wait: {}", say(&e));
        }
    }

    /// A fact of this station for the team `id`: queued when the team's audit is on (as last read), then sent at once
    /// if the server answers. Gives the fact's id, None when the audit is off.
    pub async fn audit_note(&self, id: &str, fact: &Fact) -> Result<Option<String>, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let noted = audit::note(&t, fact, crate::model::now_ms()).map_err(|e| say(&e))?;
        if noted.is_some() {
            if let Err(e) = audit::send(&mut t).await {
                log::info!("teams: an audit fact waits to go: {}", say(&e));
            }
        }
        Ok(noted)
    }

    /// What the audit of the team `id` receives from this station, as last read: whether it is on, what waits, the
    /// last facts that went.
    pub async fn audit_of(&self, id: &str) -> Result<View, String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        audit::view(&t).map_err(|e| say(&e))
    }

    /// Switches the audit of the team on or off: an emitter's device alone (AU-5 gives it its screen; the tests and
    /// the e2e set it here).
    pub async fn audit_switch(&self, id: &str, on: bool) -> Result<View, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        audit::switch(&mut t, on).await.map_err(|e| say(&e))
    }

    /// The ids of the teams this device is in.
    pub fn ids(&self) -> Vec<String> {
        self.known.lock().iter().map(|k| k.id.clone()).collect()
    }
}

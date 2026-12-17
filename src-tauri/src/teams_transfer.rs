//! The backup of a team server and its restoration on a new one, from « Gérer le serveur » (MT-10, `docs/TEAM-MULTI.md`
//! §13): the owner's alone, the server refuses any other account. The archive travels by pieces between the server and a
//! file of this computer. It never holds the private key of the server's certificate: the server restored keeps its own,
//! and the devices follow it as `teams_reach.rs` says.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use escouade_team::server::PIECE;
use escouade_team::wire::{ServerTransfer, TransferStep};
use escouade_team::{ClientError, ServerSession};
use serde::Serialize;

use super::team_server::told;
use super::Teams;

/// The longest the server takes to make a backup or put one back.
const TRANSFER_MAX: Duration = Duration::from_secs(60 * 60);

/// How long a backup waits for what this device still has to write in its teams ([`Teams::settle_teams`]).
const SETTLE: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 20 });

/// A backup or a restoration under way, or the last one, by server.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamServerTransfer {
    /// `backup` or `restore`.
    pub what: String,
    /// `server` (the server works), `moving` (the pieces travel), `done` or `failed`.
    pub step: String,
    pub moved: u64,
    pub size: u64,
    pub teams: u64,
    pub error: Option<String>,
}

impl Teams {
    /// The backup or the restoration of `server` under way, or its last one since the launch.
    pub fn server_transfer(&self, server: &str) -> Option<TeamServerTransfer> {
        let (_, host) = self.base_for(server).ok()?;
        self.transfers.lock().get(&host).cloned()
    }

    fn step(&self, host: &str, f: impl FnOnce(&mut TeamServerTransfer)) {
        if let Some(t) = self.transfers.lock().get_mut(host) {
            f(t);
        }
    }

    fn begin_transfer(&self, host: &str, what: &str) -> Result<(), String> {
        let mut all = self.transfers.lock();
        let busy = |t: &TeamServerTransfer| t.step == "server" || t.step == "moving";
        if all.get(host).is_some_and(busy) {
            return Err(tr!(
                "Une sauvegarde ou une restauration de ce serveur est déjà en cours ici.",
                "A backup or a restoration of this server is already under way here."
            ));
        }
        all.insert(
            host.to_string(),
            TeamServerTransfer {
                what: what.into(),
                step: "server".into(),
                moved: 0,
                size: 0,
                teams: 0,
                error: None,
            },
        );
        Ok(())
    }

    fn end_transfer(
        &self,
        host: &str,
        done: Result<u64, String>,
    ) -> Result<TeamServerTransfer, String> {
        self.step(host, |t| match &done {
            Ok(teams) => {
                t.step = "done".into();
                t.teams = *teams;
            }
            Err(e) => {
                t.step = "failed".into();
                t.error = Some(e.clone());
            }
        });
        done?;
        let all = self.transfers.lock();
        all.get(host).cloned().ok_or_else(|| "transfer".into())
    }

    /// « Sauvegarder »: the server makes its archive, which comes here by pieces into `path`. Written beside first: a
    /// backup cut short is never taken for one. What this device has to write in its teams there goes first.
    pub async fn server_backup(
        self: &Arc<Self>,
        server: &str,
        path: &str,
    ) -> Result<TeamServerTransfer, String> {
        let (host, s) = self.server_session(server).await?;
        self.begin_transfer(&host, "backup")?;
        self.settle_teams(&host, SETTLE).await;
        let part = format!("{path}.part");
        let done = self.fetch_backup(&host, &s, Path::new(&part)).await;
        if done.is_ok() {
            // The server keeps no copy of it once it is here.
            if let Err(e) = s.forget_backup().await {
                log::info!("teams: the server's copy of its backup not removed: {e}");
            }
        }
        let done = done.and_then(|teams| {
            std::fs::rename(&part, path)
                .map(|()| teams)
                .map_err(|e| format!("{path}: {e}"))
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        self.end_transfer(&host, done)
    }

    /// Reads the teams of `host` until this device has nothing left to write there: its answers to what the others wrote
    /// (the beacon of a new epoch, the keys handed over, the certificate an administrator vouches for) go of
    /// themselves at its next readings. Written after the backup, they would be missing from it, and this device, which
    /// read them, would refuse the server restored as one gone back. Two readings in a row that find the same last
    /// entry: nothing more to write. A team that does not answer is left, and nothing waits past `max`: the backup goes
    /// on all the same, a reading under way then ends by itself.
    async fn settle_teams(self: &Arc<Self>, host: &str, max: Duration) {
        let (teams, host) = (self.clone(), host.to_string());
        let until = Instant::now() + max;
        let settling = tokio::spawn(escouade_team::client::patiently(async move {
            for (id, team) in teams.teams_on(&host).await {
                let mut last = None;
                while Instant::now() < until {
                    match teams.sync(&id).await {
                        Ok(read) if read.alarm.is_none() && read.last_error.is_none() => {}
                        _ => {
                            log::info!("teams: a team not read before the backup of its server");
                            break;
                        }
                    }
                    let read = Some(team.lock().await.read_up_to());
                    if read == last {
                        break;
                    }
                    last = read;
                }
            }
        }));
        if tokio::time::timeout(max, settling).await.is_err() {
            log::info!("teams: the backup does not wait any longer for the teams of its server");
        }
    }

    async fn fetch_backup(
        &self,
        host: &str,
        s: &ServerSession,
        part: &Path,
    ) -> Result<u64, String> {
        use std::io::Write;
        s.make_backup().await.map_err(told)?;
        let made = until_done(s, false).await?;
        self.step(host, |t| {
            t.step = "moving".into();
            t.size = made.size;
        });
        let cut = |e: std::io::Error| format!("{}: {e}", part.display());
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(part).map_err(cut)?;
        let mut moved = 0u64;
        while moved < made.size {
            let piece = s.backup_piece(moved).await.map_err(told)?;
            if piece.is_empty() {
                return Err(tr!(
                    "Le serveur a coupé sa sauvegarde avant la fin : recommence.",
                    "The server cut its backup short: start again."
                ));
            }
            file.write_all(&piece).map_err(cut)?;
            moved += piece.len() as u64;
            self.step(host, |t| t.moved = moved);
        }
        file.sync_all().map_err(cut)?;
        Ok(made.teams)
    }

    /// « Restaurer une sauvegarde » on a new server, by its owner: the file goes by pieces, then the server puts it in
    /// place. The teams come back with their members; the server keeps its own owner and certificate.
    pub async fn server_restore(
        &self,
        server: &str,
        path: &str,
    ) -> Result<TeamServerTransfer, String> {
        let (host, s) = self.server_session(server).await?;
        self.begin_transfer(&host, "restore")?;
        let done = self.send_backup(&host, &s, Path::new(path)).await;
        let ended = self.end_transfer(&host, done)?;
        // The teams of this device there answer again: read at once, the certificate said to each.
        for (id, _) in self.teams_on(&host).await {
            let _ = self.sync(&id).await;
        }
        Ok(ended)
    }

    async fn send_backup(&self, host: &str, s: &ServerSession, path: &Path) -> Result<u64, String> {
        use std::io::Read;
        let cut = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = std::fs::File::open(path).map_err(cut)?;
        let size = file.metadata().map_err(cut)?.len();
        s.begin_restore(size).await.map_err(told)?;
        self.step(host, |t| {
            t.step = "moving".into();
            t.size = size;
        });
        let mut moved = 0u64;
        while moved < size {
            let mut piece = Vec::with_capacity(PIECE);
            (&mut file)
                .take(PIECE as u64)
                .read_to_end(&mut piece)
                .map_err(cut)?;
            if piece.is_empty() {
                return Err(tr!(
                    "Le fichier a changé pendant l’envoi : recommence.",
                    "The file changed while it was sent: start again."
                ));
            }
            let len = piece.len() as u64;
            s.restore_piece(moved, piece).await.map_err(told)?;
            moved += len;
            self.step(host, |t| t.moved = moved);
        }
        self.step(host, |t| t.step = "server".into());
        s.apply_restore().await.map_err(told)?;
        Ok(until_done(s, true).await?.teams)
    }
}

async fn until_done(s: &ServerSession, restore: bool) -> Result<ServerTransfer, String> {
    let begun = Instant::now();
    loop {
        let state = if restore {
            s.restore_state().await
        } else {
            s.backup_state().await
        };
        let state = state.map_err(told)?;
        match state.step {
            TransferStep::Done => return Ok(state),
            TransferStep::Failed => {
                // The server's reason is a code of its refusals.
                let error = state.error.unwrap_or_default();
                return Err(told(ClientError::Refused {
                    status: 500,
                    message: error.clone(),
                    error,
                    retry_after: None,
                }));
            }
            _ if begun.elapsed() > TRANSFER_MAX => {
                return Err(tr!(
                    "Le serveur n’a pas fini au bout d’une heure.",
                    "The server has not finished after an hour."
                ))
            }
            _ => tokio::time::sleep(Duration::from_millis(300)).await,
        }
    }
}

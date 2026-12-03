//! « Cloner un dépôt » followed (MO-10, ESC-574, `docs/MOBILE.md` § 3.12): a clone started by a client (`clone_start`)
//! runs on the core's machine, by its account's git and keys, whether the client stays or goes; its progress (git's
//! `--progress` lines: the share received, the bytes, the line itself) is pushed to the client that started it, and
//! kept here, so that a client that comes back (a phone that went to the background) reads where it stands
//! (`clone_jobs`), its end (« prêt », and the project made of it) or why it failed.
//!
//! Nothing of the clone passes through the client: it gives an address (checked as a team's list is), a folder of the
//! server, a name and a colour for the project.

use crate::core::Core;
use crate::telemetry::Event;
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The clones kept: the latest, running or ended.
pub const KEPT: usize = 20;
/// How long an ended clone stays told (ms): a phone that comes back the next morning still reads it.
pub const ENDED_KEPT_MS: u64 = 24 * 3600 * 1000;

/// Where a clone stands.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CloneState {
    Running,
    Ready,
    Failed,
}

/// A clone, as a client reads it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloneJob {
    pub id: String,
    /// The address cloned.
    pub url: String,
    /// The folder it goes in, on the core's machine.
    pub path: String,
    /// That folder's name.
    pub name: String,
    pub state: CloneState,
    /// The whole clone's share done, 0 to 100 (its phases weighed: `overall`).
    pub percent: u8,
    /// The bytes received, when git said them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub received: Option<u64>,
    /// git's last line, as it wrote it (« Receiving objects: 64% (5120/8000), 38.20 MiB | 2.10 MiB/s »).
    pub line: String,
    /// Why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It failed for want of access to the repository (the server's keys, its credentials).
    pub no_access: bool,
    /// The project made of it, once ready (when one was asked).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub started_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
}

impl CloneJob {
    pub fn new(id: String, url: &str, path: &str, name: &str, now: u64) -> Self {
        Self {
            id,
            url: url.trim().to_string(),
            path: path.to_string(),
            name: name.to_string(),
            state: CloneState::Running,
            percent: 0,
            received: None,
            line: String::new(),
            error: None,
            no_access: false,
            project_id: None,
            started_at: now,
            ended_at: None,
        }
    }

    /// git's line `line` taken in: its progress, when it is one, never going back.
    pub fn heard(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.line = line.chars().take(200).collect();
        if let Some(p) = parse(line) {
            self.percent = self.percent.max(overall(&p));
            if p.bytes.is_some() {
                self.received = p.bytes;
            }
        }
    }
}

/// A phase of a clone, as git names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The remote's counting and compressing (`remote: …`).
    Remote,
    Receiving,
    Resolving,
    /// The files written (`Updating files`, `Checking out files`).
    Files,
}

/// A progress line of git, read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub percent: u8,
    pub bytes: Option<u64>,
}

/// git's progress line read: « Receiving objects:  64% (5120/8000), 38.20 MiB | 2.10 MiB/s ». None for another line.
pub fn parse(line: &str) -> Option<Progress> {
    let line = line.trim();
    let (head, rest) = line.split_once(':')?;
    let (head, rest) = if head == "remote" {
        let (h, r) = rest.trim_start().split_once(':')?;
        (h, r)
    } else {
        (head, rest)
    };
    let phase = match head.trim() {
        "Receiving objects" => Phase::Receiving,
        "Resolving deltas" => Phase::Resolving,
        "Updating files" | "Checking out files" => Phase::Files,
        "Counting objects" | "Compressing objects" | "Enumerating objects" | "Total" => {
            Phase::Remote
        }
        _ => return None,
    };
    let rest = rest.trim_start();
    let pct = rest.find('%')?;
    let percent: u8 = rest[..pct].trim().parse().ok().filter(|p| *p <= 100)?;
    let bytes = rest.split_once("), ").and_then(|(_, after)| size(after));
    Some(Progress {
        phase,
        percent,
        bytes,
    })
}

/// « 38.20 MiB | 2.10 MiB/s » (or « 512 bytes, done. »): the bytes said first.
fn size(s: &str) -> Option<u64> {
    let mut words = s.split_whitespace();
    let n: f64 = words.next()?.parse().ok()?;
    let unit = words.next()?.trim_end_matches([',', '.', '|']);
    let mult = match unit {
        "bytes" | "byte" => 1.0,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * mult).round() as u64)
}

/// The whole clone's share done, from one of its phases: receiving is most of it (85), resolving the deltas 10, writing
/// the files the last 5; the remote's counting does not count.
pub fn overall(p: &Progress) -> u8 {
    let pc = u32::from(p.percent.min(100));
    let v = match p.phase {
        Phase::Remote => 0,
        Phase::Receiving => pc * 85 / 100,
        Phase::Resolving => 85 + pc * 10 / 100,
        Phase::Files => 95 + pc * 5 / 100,
    };
    v.min(99) as u8
}

/// The clones of a core.
#[derive(Default)]
pub struct Clones {
    jobs: Mutex<Vec<CloneJob>>,
}

impl Clones {
    /// `job` kept, unless a clone into the same folder runs already (its folder then said back).
    pub fn add(&self, job: CloneJob, now: u64) -> Result<(), String> {
        let mut jobs = self.jobs.lock();
        if jobs
            .iter()
            .any(|j| j.state == CloneState::Running && j.path == job.path)
        {
            return Err(job.path);
        }
        jobs.push(job);
        prune(&mut jobs, now);
        Ok(())
    }

    /// `f` applied to the clone `id`; the clone as it is now.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut CloneJob)) -> Option<CloneJob> {
        let mut jobs = self.jobs.lock();
        let job = jobs.iter_mut().find(|j| j.id == id)?;
        f(job);
        Some(job.clone())
    }

    /// The clones kept, the latest first.
    pub fn list(&self, now: u64) -> Vec<CloneJob> {
        let mut jobs = self.jobs.lock();
        prune(&mut jobs, now);
        let mut out = jobs.clone();
        out.reverse();
        out
    }
}

/// The clones ended long ago dropped, then the oldest past `KEPT` (never a running one).
fn prune(jobs: &mut Vec<CloneJob>, now: u64) {
    jobs.retain(|j| {
        j.ended_at
            .is_none_or(|e| now.saturating_sub(e) < ENDED_KEPT_MS)
    });
    while jobs.len() > KEPT {
        match jobs.iter().position(|j| j.state != CloneState::Running) {
            Some(i) => {
                jobs.remove(i);
            }
            None => break,
        }
    }
}

/// The project a clone is made into, once ready: its name and colour, chosen by the client.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOfClone {
    pub name: String,
    pub color: String,
}

/// How often a clone's line alone is pushed again (its share pushed at each change).
const PUSH_EVERY: Duration = Duration::from_millis(250);

/// `now_ms` as the clones keep it.
fn now() -> u64 {
    u64::try_from(crate::model::now_ms()).unwrap_or(0)
}

impl Core {
    /// « Cloner un dépôt » followed: `url` checked and cloned into `parent/folder` (`serverfolders::checked`) in the
    /// background; each step handed to `push`, the clone kept (`clones`); once ready, the project `project` made of
    /// it. The clone as it starts; a refusal of the address or of the folder at once, before git.
    pub fn start_clone(
        self: &Arc<Self>,
        url: &str,
        parent: &str,
        folder: &str,
        project: Option<ProjectOfClone>,
        config: Vec<String>,
        push: impl Fn(&CloneJob) + Send + Sync + 'static,
    ) -> Result<CloneJob> {
        let (address, dest) = crate::serverfolders::checked(url, Path::new(parent.trim()), folder)?;
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let job = CloneJob::new(
            crate::model::new_id(),
            url,
            &dest.to_string_lossy(),
            &name,
            now(),
        );
        self.clones.add(job.clone(), now()).map_err(|p| {
            anyhow!(tr!(
                "Un clone va déjà dans {p} : attends qu’il finisse.",
                "A clone already goes into {p}: wait for it to end."
            ))
        })?;
        let core = self.clone();
        let id = job.id.clone();
        tauri::async_runtime::spawn(async move {
            let mut last = Instant::now();
            let mut last_percent = 0u8;
            let r = crate::team_projects::clone_followed(&address, &dest, &config, |line| {
                let Some(j) = core.clones.update(&id, |j| j.heard(line)) else {
                    return;
                };
                if j.percent != last_percent || last.elapsed() >= PUSH_EVERY {
                    last = Instant::now();
                    last_percent = j.percent;
                    push(&j);
                }
            })
            .await;
            let (state, error, no_access, project_id) = match r {
                Ok(()) => match project {
                    Some(p) => {
                        let path = dest.to_string_lossy().to_string();
                        match core
                            .add_project(&path, &p.name, &p.color, true, None, true, None)
                            .await
                        {
                            Ok((made, restored)) => {
                                if !restored {
                                    core.telemetry.track(Event::ProjectCreated);
                                }
                                (CloneState::Ready, None, false, Some(made.id))
                            }
                            Err(e) => (
                                CloneState::Failed,
                                Some(tr!(
                                    "Cloné dans {path}, mais le projet n’a pas été créé : {e:#}",
                                    "Cloned into {path}, but the project was not made: {e:#}"
                                )),
                                false,
                                None,
                            ),
                        }
                    }
                    None => (CloneState::Ready, None, false, None),
                },
                Err((no_access, why)) => (
                    CloneState::Failed,
                    Some(crate::serverfolders::clone_refused(&address.url, no_access, &why).await),
                    no_access,
                    None,
                ),
            };
            let ended = core.clones.update(&id, |j| {
                j.state = state;
                j.error = error;
                j.no_access = no_access;
                j.project_id = project_id;
                j.ended_at = Some(now());
                if state == CloneState::Ready {
                    j.percent = 100;
                }
            });
            if let Some(j) = ended {
                push(&j);
            }
        });
        Ok(job)
    }

    /// The clones kept, the latest first.
    pub fn clone_jobs(&self) -> Vec<CloneJob> {
        self.clones.list(now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_progress_lines_are_read_and_others_left() {
        let p = parse("Receiving objects:  64% (5120/8000), 38.20 MiB | 2.10 MiB/s").unwrap();
        assert_eq!(p.phase, Phase::Receiving);
        assert_eq!(p.percent, 64);
        assert_eq!(p.bytes, Some((38.20f64 * 1024.0 * 1024.0).round() as u64));
        let p = parse("Receiving objects: 100% (3/3), 512 bytes | 512.00 KiB/s, done.").unwrap();
        assert_eq!((p.percent, p.bytes), (100, Some(512)));
        let p = parse("remote: Compressing objects:  50% (1/2)").unwrap();
        assert_eq!((p.phase, p.percent, p.bytes), (Phase::Remote, 50, None));
        let p = parse("Resolving deltas: 100% (2/2), done.").unwrap();
        assert_eq!((p.phase, p.percent), (Phase::Resolving, 100));
        assert_eq!(
            parse("Updating files:  40% (4/10)").unwrap().phase,
            Phase::Files
        );
        for other in [
            "Cloning into 'api'...",
            "fatal: repository 'https://x/y.git/' not found",
            "remote: Repository not found.",
            "Receiving objects: lots",
            "Receiving objects: 300% (1/1)",
            "",
        ] {
            assert_eq!(parse(other), None, "{other}");
        }
    }

    #[test]
    fn the_whole_share_weighs_the_phases_and_never_says_done_before_the_end() {
        let at = |phase, percent| {
            overall(&Progress {
                phase,
                percent,
                bytes: None,
            })
        };
        assert_eq!(at(Phase::Remote, 100), 0);
        assert_eq!(at(Phase::Receiving, 0), 0);
        assert_eq!(at(Phase::Receiving, 64), 54);
        assert_eq!(at(Phase::Receiving, 100), 85);
        assert_eq!(at(Phase::Resolving, 100), 95);
        assert_eq!(at(Phase::Files, 100), 99);
        // Heard in order, it never goes back (a phase that starts at 0 after another at 100).
        let mut job = CloneJob::new("c1".into(), "https://x/y.git", "/p/y", "y", 0);
        job.heard("Receiving objects: 100% (3/3), 1.00 KiB | 1 KiB/s, done.");
        job.heard("Resolving deltas:   0% (0/2)");
        assert_eq!(job.percent, 85);
        assert_eq!(job.received, Some(1024));
        assert_eq!(job.line, "Resolving deltas:   0% (0/2)");
        job.heard("Cloning into 'y'...");
        assert_eq!(
            (job.percent, job.line.as_str()),
            (85, "Cloning into 'y'...")
        );
    }

    #[test]
    fn the_clones_kept_refuse_a_second_into_the_same_folder_and_forget_the_old_ones() {
        let clones = Clones::default();
        let job = |id: &str, path: &str| CloneJob::new(id.into(), "https://x/y.git", path, "y", 0);
        clones.add(job("a", "/p/y"), 0).unwrap();
        assert_eq!(clones.add(job("b", "/p/y"), 0), Err("/p/y".to_string()));
        clones.update("a", |j| {
            j.state = CloneState::Failed;
            j.ended_at = Some(10);
        });
        // Ended, the folder is free again.
        clones.add(job("b", "/p/y"), 10).unwrap();
        assert_eq!(
            clones
                .list(10)
                .iter()
                .map(|j| j.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
        // A day later, the ended one is gone, the running one stays.
        let later = 10 + ENDED_KEPT_MS;
        assert_eq!(clones.list(later).len(), 1);
        // Never more than KEPT, the running ones kept.
        for i in 0..KEPT + 5 {
            let id = format!("r{i}");
            clones.add(job(&id, &format!("/p/{i}")), later).unwrap();
            clones.update(&id, |j| {
                j.state = CloneState::Ready;
                j.ended_at = Some(later);
            });
        }
        let kept = clones.list(later);
        assert_eq!(kept.len(), KEPT);
        assert!(kept.iter().any(|j| j.id == "b"));
    }
}

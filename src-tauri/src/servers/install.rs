//! « Installer un serveur » (EX-4, ESC-878, `docs/TEAM-MULTI.md` § 4.5, § 5 and § 13): Escouade deploys a server, for a
//! team or to run agents, on the user's Coolify by its API ([`super::coolify`]), inscribes this computer in it, follows
//! the deployment step by step, then takes the server. No console, no SSH.
//!
//! - **The token** of Coolify's API is kept in the keychain with the origin it was typed for: it is sent nowhere else,
//!   never in `servers.json`, the log nor the window; « Oublier le jeton » removes it, and so does a token refused.
//! - **This computer inscribed**: `ESCOUADE_OWNER` (its public key) and `ESCOUADE_CLAIM_KEY` (32 bytes drawn here, one
//!   use) are set as variables of the resource, the second locked there. The claim that follows ([`Servers::claim`],
//!   `commands::claim_team`) checks the certificate by that key before it pins or signs anything.
//! - **With a domain**, Coolify's proxy holds the public certificate and nothing is pinned; **without**, the server
//!   draws its own certificate for the machine's address, and its port is published.
//! - **One at a time**, followed in the background: the window reads [`Servers::install_state`]. What was created on
//!   Coolify is retained until the server is taken: « Installer » again goes on with it, never twice.
//! - Escouade deletes nothing on Coolify.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::servertrust::ServerKind;

use super::coolify::{masked, ApiError, Coolify, Machine, NewService};
use super::recognize::{read_input, recognize, AddProblem, Input, Recognition};
use super::{claim, Outcome, Problem, ServerClaimAsk, Servers};

/// The token of Coolify's API, in the keychain: `<origin> <token>`.
pub const TOKEN_SECRET: &str = "server-coolify-token";
/// The project the resource goes in when none is named.
pub const PROJECT: &str = "Escouade";
/// How much of the server's log a failure shows.
const LOG_LINES: usize = 40;
const LOG_BYTES: usize = 4096;

/// How long each wait lasts.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Between two looks.
    pub poll: Duration,
    /// How long a server may look stopped before it is said to be: Coolify reads its containers now and then. A third
    /// of it for one that starts again and again.
    pub settle: Duration,
    /// From started to reachable: the public certificate of a domain takes its time.
    pub reach: Duration,
    /// The whole deployment.
    pub total: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Pace {
            poll: Duration::from_secs(2),
            settle: Duration::from_secs(90),
            reach: Duration::from_secs(5 * 60),
            total: Duration::from_secs(20 * 60),
        }
    }
}

/// What « Installer » asks.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallAsk {
    pub kind: ServerKind,
    /// Coolify's address.
    pub coolify: String,
    /// Its API token; none: the one kept for this address.
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub project: String,
    /// The server's domain; none: the machine's address, with the server's own certificate.
    #[serde(default)]
    pub domain: String,
    /// Without a domain, the port published; none: the server's own.
    #[serde(default)]
    pub port: Option<u16>,
    /// The machine of Coolify chosen, when it has several.
    #[serde(default)]
    pub machine: Option<String>,
    /// The token forgotten once the server is taken.
    #[serde(default)]
    pub forget_token: bool,
}

impl std::fmt::Debug for InstallAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstallAsk")
            .field("kind", &self.kind)
            .field("coolify", &self.coolify)
            .field("token", &self.token.as_ref().map(|_| "***"))
            .field("domain", &self.domain)
            .finish_non_exhaustive()
    }
}

/// The steps shown, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// The resource and its variables on Coolify.
    Created,
    /// The image on the machine.
    Pulled,
    /// The container runs.
    Started,
    /// This computer reaches it.
    Reachable,
    /// Taken by this computer.
    Taken,
}

const STEPS: [Step; 5] = [
    Step::Created,
    Step::Pulled,
    Step::Started,
    Step::Reachable,
    Step::Taken,
];

/// Why the server is not installed. The window says what happened and the gesture after; `message` and `log` are
/// Coolify's or the server's words, masked and bounded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum InstallProblem {
    /// Coolify's address is none, or is in http.
    Address { http: bool },
    /// No token typed, none kept for this address.
    NoToken,
    /// The token refused: forgotten.
    Token,
    /// The token lacks a permission.
    Permission { message: String },
    /// The domain typed is none.
    BadDomain,
    /// The domain is another resource's on Coolify.
    Domain {
        domain: String,
        resource: Option<String>,
    },
    /// Coolify does not answer.
    Unreachable { host: String, detail: String },
    /// Something else than Coolify's API answers.
    NotCoolify { host: String },
    /// Coolify has no machine that can take a deployment.
    NoMachine,
    /// Several machines: one to choose.
    Machines { machines: Vec<Machine> },
    /// This computer's policy (`servers.allowed`) refuses the server's address.
    Policy { message: String },
    /// Another refusal of Coolify.
    Coolify { status: u16, message: String },
    /// The server did not start: the end of its log, or why there is none.
    Failed {
        status: String,
        log: Option<String>,
        /// The token may not read the log (`read:sensitive`).
        log_refused: bool,
    },
    /// It runs, and this computer does not reach it.
    Unreached { address: String, detail: String },
    /// Something else answers at its address: another server, or another certificate than the one pinned.
    Elsewhere { address: String, changed: bool },
    /// Reached, not taken.
    Claim { problem: Box<Problem> },
    /// The keychain.
    Keychain { message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    Done,
    Current,
    Waiting,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub step: Step,
    pub state: StepState,
}

/// The installation as the window shows it. No secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallView {
    pub kind: ServerKind,
    pub domain: String,
    pub port: Option<u16>,
    pub steps: Vec<StepView>,
    /// It goes on.
    pub running: bool,
    /// The server's address, once known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<InstallProblem>,
    /// Taken: the execution server's id here, or the team server's host.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// What « Installer un serveur » opens on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallState {
    /// Coolify's address, as used last.
    pub coolify: String,
    pub project: String,
    /// A token is kept for that address.
    pub token_kept: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<InstallView>,
}

/// What this computer retains in `servers.json`: no secret.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    #[serde(default)]
    pub coolify: String,
    #[serde(default)]
    pub project: String,
    /// The resource created, not taken yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub service: String,
    pub kind: ServerKind,
    pub machine: String,
    /// The address it was created for.
    pub address: String,
}

/// An installation, followed in the background.
pub struct Job {
    view: Mutex<InstallView>,
    stop: tokio::sync::Notify,
}

impl Job {
    fn new(ask: &InstallAsk) -> Arc<Job> {
        let steps = STEPS
            .iter()
            .enumerate()
            .map(|(i, step)| StepView {
                step: *step,
                state: if i == 0 {
                    StepState::Current
                } else {
                    StepState::Waiting
                },
            })
            .collect();
        Arc::new(Job {
            view: Mutex::new(InstallView {
                kind: ask.kind,
                domain: ask.domain.trim().to_string(),
                port: ask.port,
                steps,
                running: true,
                address: None,
                problem: None,
                server: None,
            }),
            stop: Default::default(),
        })
    }

    /// `step` reached: the ones before it are done, the next one goes.
    fn done(&self, step: Step) {
        let mut v = self.view.lock();
        let at = STEPS.iter().position(|s| *s == step).unwrap_or_default();
        for (i, s) in v.steps.iter_mut().enumerate() {
            if i <= at {
                s.state = StepState::Done;
            } else if i == at + 1 && s.state == StepState::Waiting {
                s.state = StepState::Current;
            }
        }
    }

    fn end(&self, result: Result<String, InstallProblem>) {
        let mut v = self.view.lock();
        v.running = false;
        match result {
            Ok(server) => v.server = Some(server),
            Err(p) => {
                for s in v.steps.iter_mut() {
                    if s.state == StepState::Current {
                        s.state = StepState::Failed;
                    }
                }
                v.problem = Some(p);
            }
        }
    }
}

/// The compose service's name, its container's port, its image.
fn parts(kind: ServerKind) -> (&'static str, u16, &'static str) {
    match kind {
        ServerKind::Run => ("escouade", 46480, "escouade-server"),
        ServerKind::Team => ("team", 8443, "escouade-team-server"),
    }
}

/// The tag of the images this Escouade installs: `beta` from a beta, the line (`2.3`) from a published version.
pub fn image_tag(version: &str) -> String {
    match version.split_once('-') {
        Some((_, pre)) if pre.starts_with("beta") => "beta".into(),
        Some(_) => version.to_string(),
        None => version.split('.').take(2).collect::<Vec<_>>().join("."),
    }
}

/// Where the server is reached from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Domain(String),
    Port { host: String, port: u16 },
}

impl Place {
    fn host(&self) -> &str {
        match self {
            Place::Domain(d) => d,
            Place::Port { host, .. } => host,
        }
    }

    fn address(&self) -> String {
        match self {
            Place::Domain(d) => format!("https://{d}"),
            Place::Port { host, port } if host.contains(':') => format!("https://[{host}]:{port}"),
            Place::Port { host, port } => format!("https://{host}:{port}"),
        }
    }
}

/// The compose file of the resource: the one of `deploy/coolify/` or `crates/escouade-team-server/deploy/`, with this
/// computer's two variables left to Coolify, and either its proxy before it or its port published.
pub fn compose(kind: ServerKind, version: &str, place: &Place) -> String {
    let (name, inner, image) = parts(kind);
    let tag = image_tag(version);
    let mut env: Vec<String> = match kind {
        ServerKind::Run => vec![
            "ESCOUADE_SERVER_LISTEN=0.0.0.0".into(),
            "ESCOUADE_SERVER_PLATFORM=coolify".into(),
        ],
        ServerKind::Team => vec![
            "ESCOUADE_TEAM_DATA=/data".into(),
            format!("ESCOUADE_TEAM_LISTEN=0.0.0.0:{inner}"),
        ],
    };
    match (place, kind) {
        (Place::Domain(domain), ServerKind::Run) => env.extend([
            format!("SERVICE_FQDN_ESCOUADE_{inner}"),
            "ESCOUADE_SERVER_BEHIND_PROXY=1".into(),
            format!("ESCOUADE_SERVER_ALLOW_HOSTS={domain}"),
        ]),
        (Place::Domain(_), ServerKind::Team) => env.extend([
            format!("SERVICE_FQDN_TEAM_{inner}"),
            "ESCOUADE_TEAM_TRUST_PROXY=1".into(),
        ]),
        (Place::Port { host, .. }, _) => env.push(format!("ESCOUADE_TLS_NAMES={host}")),
    }
    env.push("ESCOUADE_OWNER=${ESCOUADE_OWNER:-}".into());
    env.push("ESCOUADE_CLAIM_KEY=${ESCOUADE_CLAIM_KEY:-}".into());
    let env: String = env.iter().map(|e| format!("      - {e}\n")).collect();
    let ports = match place {
        Place::Port { port, .. } => format!("    ports:\n      - \"{port}:{inner}\"\n"),
        Place::Domain(_) => String::new(),
    };
    let (volume, tmp, more) = match kind {
        ServerKind::Run => (
            "escouade-data",
            "1g",
            "    sysctls:\n      - net.ipv4.ip_unprivileged_port_start=0\n    stop_grace_period: 60s\n    mem_limit: 4g\n    pids_limit: 2048\n",
        ),
        ServerKind::Team => (
            "team-data",
            "64m",
            "    stop_grace_period: 30s\n    mem_limit: 512m\n    pids_limit: 256\n",
        ),
    };
    format!(
        "services:\n  {name}:\n    image: ghcr.io/guillaume-gagnaire/escouade/{image}:{tag}\n    restart: unless-stopped\n    environment:\n{env}{ports}    volumes:\n      - {volume}:/data\n    read_only: true\n    tmpfs:\n      - /tmp:size={tmp},mode=1777\n    security_opt:\n      - no-new-privileges:true\n    cap_drop:\n      - ALL\n{more}\nvolumes:\n  {volume}:\n"
    )
}

/// The domain typed (`escouade.acme.fr`, `https://escouade.acme.fr/`), as a name alone; None when nothing is typed.
pub fn domain_of(typed: &str) -> Result<Option<String>, InstallProblem> {
    let t = typed.trim().to_ascii_lowercase();
    let t = t
        .strip_prefix("https://")
        .unwrap_or(&t)
        .trim_end_matches(['/', '.']);
    if t.is_empty() {
        return Ok(None);
    }
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let named = t.len() <= 253 && t.contains('.') && t.split('.').all(label);
    // An address is no domain: no public certificate for it.
    if !named || t.parse::<std::net::IpAddr>().is_ok() {
        return Err(InstallProblem::BadDomain);
    }
    Ok(Some(t.to_string()))
}

/// What Coolify says of the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The image is being pulled, or the container created.
    Starting,
    Running,
    /// Its container exists and does not hold.
    Failing,
    /// No container runs.
    Stopped,
}

fn phase(status: &str) -> Phase {
    match status.split(':').next().unwrap_or_default() {
        "starting" => Phase::Starting,
        "running" => Phase::Running,
        "restarting" | "degraded" | "paused" => Phase::Failing,
        _ => Phase::Stopped,
    }
}

/// What a look at the server's address found.
enum Look {
    Here,
    NotYet(String),
    No(InstallProblem),
}

/// The end of a log: its last lines, masked, bounded.
pub fn end_of_log(text: &str, secrets: &[&str]) -> Option<String> {
    let clean: String = masked(text, secrets)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    let lines: Vec<&str> = clean.trim().lines().collect();
    let tail = lines[lines.len().saturating_sub(LOG_LINES)..].join("\n");
    let mut from = tail.len().saturating_sub(LOG_BYTES);
    while !tail.is_char_boundary(from) {
        from += 1;
    }
    let tail = tail[from..].trim();
    (!tail.is_empty()).then(|| tail.to_string())
}

/// What an installation goes by, its ask read.
struct Plan {
    kind: ServerKind,
    origin: String,
    token: String,
    project: String,
    domain: Option<String>,
    port: u16,
    machine: Option<String>,
    forget_token: bool,
}

/// The deployment followed: its resource, its address, the lines it holds.
struct Deployed {
    service: String,
    address: String,
    claim_key: String,
}

impl Servers {
    /// What the window shows: the form's values, and the installation that goes or ended.
    pub fn install_state(&self) -> InstallState {
        let kept = self.saved.lock().install.clone().unwrap_or_default();
        InstallState {
            token_kept: self.coolify_token(&kept.coolify).is_some(),
            project: if kept.project.is_empty() {
                PROJECT.into()
            } else {
                kept.project
            },
            coolify: kept.coolify,
            install: self.install.lock().as_ref().map(|j| j.view.lock().clone()),
        }
    }

    /// The token kept for Coolify at `origin`, and for it alone.
    fn coolify_token(&self, origin: &str) -> Option<String> {
        if origin.is_empty() {
            return None;
        }
        let kept = self.claim_store().get(TOKEN_SECRET).ok().flatten()?;
        let (of, token) = kept.split_once(' ')?;
        (of == origin).then(|| token.to_string())
    }

    /// « Oublier le jeton ».
    pub fn forget_coolify_token(&self) -> anyhow::Result<()> {
        self.claim_store().delete(TOKEN_SECRET)
    }

    /// « Installer »: the ask read, then the installation followed in the background. One that goes is left alone.
    /// `teams` takes a team server.
    pub fn install(
        self: &Arc<Self>,
        teams: Arc<crate::teams::Teams>,
        ask: InstallAsk,
        pace: Pace,
    ) -> InstallState {
        let job = Job::new(&ask);
        {
            let mut slot = self.install.lock();
            if slot.as_ref().is_some_and(|j| j.view.lock().running) {
                drop(slot);
                return self.install_state();
            }
            *slot = Some(job.clone());
        }
        match self.plan(ask) {
            Err(p) => job.end(Err(p)),
            Ok(plan) => {
                let servers = self.clone();
                tauri::async_runtime::spawn(async move {
                    servers.run_install(&job, &teams, plan, pace).await;
                });
            }
        }
        self.install_state()
    }

    /// The installation no longer followed, or its outcome closed. What is on Coolify stays there.
    pub fn install_close(&self) -> InstallState {
        {
            let mut slot = self.install.lock();
            match slot.as_ref() {
                Some(j) if j.view.lock().running => j.stop.notify_one(),
                _ => *slot = None,
            }
        }
        self.install_state()
    }

    /// The resource of the installation under way, when `url` is the address it was created for.
    pub(super) fn installed_at(&self, url: &str) -> Option<String> {
        let origin = escouade_cert::verify::origin_of(url)?;
        let saved = self.saved.lock();
        let pending = saved.install.as_ref()?.pending.as_ref()?;
        (escouade_cert::verify::origin_of(&pending.address)? == origin)
            .then(|| pending.service.clone())
    }

    /// The ask read: the address, the domain, the token (kept from now on).
    fn plan(&self, ask: InstallAsk) -> Result<Plan, InstallProblem> {
        let origin = match read_input(&ask.coolify) {
            Input::Address { url, .. } => url,
            Input::Refused(AddProblem::Http) => return Err(InstallProblem::Address { http: true }),
            _ => return Err(InstallProblem::Address { http: false }),
        };
        let domain = domain_of(&ask.domain)?;
        let typed = ask
            .token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| t.strip_prefix("Bearer ").unwrap_or(t).trim().to_string());
        let token = match typed {
            Some(t) => {
                if t.len() > 512 || !t.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err(InstallProblem::Token);
                }
                self.claim_store()
                    .set(TOKEN_SECRET, &format!("{origin} {t}"))
                    .map_err(|e| InstallProblem::Keychain {
                        message: e.to_string(),
                    })?;
                t
            }
            None => self.coolify_token(&origin).ok_or(InstallProblem::NoToken)?,
        };
        let project: String = ask
            .project
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect();
        let project = if project.is_empty() {
            PROJECT.to_string()
        } else {
            project
        };
        self.change(|s| {
            let kept = s.install.get_or_insert_with(Kept::default);
            if kept.coolify != origin {
                kept.pending = None;
            }
            kept.coolify = origin.clone();
            kept.project = project.clone();
        });
        Ok(Plan {
            kind: ask.kind,
            origin,
            token,
            project,
            domain,
            port: ask.port.filter(|p| *p != 0).unwrap_or(parts(ask.kind).1),
            machine: ask.machine.filter(|m| !m.is_empty()),
            forget_token: ask.forget_token,
        })
    }

    async fn run_install(
        self: &Arc<Self>,
        job: &Arc<Job>,
        teams: &Arc<crate::teams::Teams>,
        plan: Plan,
        pace: Pace,
    ) {
        match self.installed(job, teams, &plan, pace).await {
            // « Ne plus suivre ».
            None => {
                log::info!("servers: the installation on Coolify is no longer followed");
                let mut slot = self.install.lock();
                if slot.as_ref().is_some_and(|j| Arc::ptr_eq(j, job)) {
                    *slot = None;
                }
            }
            Some(Ok(server)) => {
                // One use: forgotten even when a public certificate needed no proof.
                claim::forget_install_key(&*self.claim_store());
                if plan.forget_token {
                    if let Err(e) = self.forget_coolify_token() {
                        log::warn!("servers: the token of Coolify not forgotten: {e:#}");
                    }
                }
                self.change(|s| {
                    if let Some(k) = s.install.as_mut() {
                        k.pending = None;
                    }
                });
                log::info!("servers: a server installed on Coolify and taken");
                job.end(Ok(server));
            }
            Some(Err(p)) => {
                if p == InstallProblem::Token {
                    if let Err(e) = self.forget_coolify_token() {
                        log::warn!("servers: the token of Coolify not forgotten: {e:#}");
                    }
                }
                log::info!(
                    "servers: an installation on Coolify did not pass: {}",
                    p.name()
                );
                job.end(Err(p));
            }
        }
    }

    /// The installation itself; None: no longer followed.
    async fn installed(
        self: &Arc<Self>,
        job: &Arc<Job>,
        teams: &Arc<crate::teams::Teams>,
        plan: &Plan,
        pace: Pace,
    ) -> Option<Result<String, InstallProblem>> {
        let settings = self.settings();
        let (api, deployed) = match self.create(&settings, plan).await {
            Ok(made) => made,
            Err(p) => return Some(Err(p)),
        };
        job.view.lock().address = Some(deployed.address.clone());
        job.done(Step::Created);
        let followed = tokio::select! {
            r = self.follow(&api, job, plan, &deployed, pace) => Some(r),
            _ = job.stop.notified() => None,
        };
        if let Err(p) = followed? {
            return Some(Err(p));
        }
        job.done(Step::Reachable);
        // Not stopped halfway: the server would be taken by a computer that does not know it.
        let taken = self
            .take(&settings, teams, plan.kind, &deployed.address, pace)
            .await;
        if taken.is_ok() {
            job.done(Step::Taken);
        }
        Some(taken)
    }

    /// The resource and its variables, then its start asked. The resource of an installation that did not pass, for the
    /// same address, is used again.
    async fn create(
        &self,
        settings: &crate::model::Settings,
        plan: &Plan,
    ) -> Result<(Coolify, Deployed), InstallProblem> {
        let of = |e| of_api(e, plan);
        let api = Coolify::new(settings, &plan.origin, &plan.token).map_err(of)?;
        let machines = api.machines().await.map_err(of)?;
        let chosen = match (&plan.machine, machines.as_slice()) {
            (_, []) => return Err(InstallProblem::NoMachine),
            (Some(m), all) => all.iter().find(|x| x.uuid == *m),
            (None, [one]) => Some(one),
            (None, _) => None,
        };
        let Some(machine) = chosen.cloned() else {
            return Err(InstallProblem::Machines { machines });
        };
        let place = match &plan.domain {
            Some(d) => Place::Domain(d.clone()),
            None => Place::Port {
                host: machine.host.clone(),
                port: plan.port,
            },
        };
        let address = place.address();
        // What Coolify says of its machine goes in the compose file and the address: a host, nothing else.
        let plain = |c: char| c.is_ascii_alphanumeric() || ".-:".contains(c);
        if !place.host().chars().all(plain)
            || !matches!(read_input(&address), Input::Address { .. })
        {
            return Err(InstallProblem::NoMachine);
        }
        (self.policy)(place.host()).map_err(|e| InstallProblem::Policy {
            message: e.to_string(),
        })?;
        let pending = self
            .saved
            .lock()
            .install
            .as_ref()
            .and_then(|k| k.pending.clone())
            .filter(|p| p.kind == plan.kind && p.machine == machine.uuid && p.address == address);
        let before = match pending {
            Some(p) => match api.status(&p.service).await {
                Ok(_) => Some(p.service),
                // Deleted on Coolify meanwhile.
                Err(ApiError::Other(404, _)) => None,
                Err(e) => return Err(of(e)),
            },
            None => None,
        };
        let service = match before {
            Some(s) => s,
            None => {
                let (project, environment) = api.project(&plan.project).await.map_err(of)?;
                let (name, inner, image) = parts(plan.kind);
                let service = api
                    .create(&NewService {
                        name: image,
                        description: "Escouade",
                        project: &project,
                        environment: &environment,
                        server: &machine.uuid,
                        compose: &compose(plan.kind, &self.version, &place),
                        url: plan
                            .domain
                            .as_ref()
                            .map(|d| (name, format!("https://{d}:{inner}"))),
                    })
                    .await
                    .map_err(of)?;
                self.change(|s| {
                    s.install.get_or_insert_with(Kept::default).pending = Some(Pending {
                        service: service.clone(),
                        kind: plan.kind,
                        machine: machine.uuid.clone(),
                        address: address.clone(),
                    });
                });
                // The key of another resource is never given to this one, whatever name Coolify answers.
                claim::forget_install_key(&*self.claim_store());
                service
            }
        };
        let lines = claim::install_lines(&*self.claim_store(), &service).map_err(|e| {
            InstallProblem::Keychain {
                message: e.to_string(),
            }
        })?;
        api.variables(
            &service,
            &[
                ("ESCOUADE_OWNER", &lines.owner, false),
                ("ESCOUADE_CLAIM_KEY", &lines.claim_key, true),
            ],
        )
        .await
        .map_err(of)?;
        api.start(&service).await.map_err(of)?;
        Ok((
            api,
            Deployed {
                service,
                address,
                claim_key: lines.claim_key,
            },
        ))
    }

    /// The deployment followed until this computer reaches the server.
    async fn follow(
        &self,
        api: &Coolify,
        job: &Job,
        plan: &Plan,
        deployed: &Deployed,
        pace: Pace,
    ) -> Result<(), InstallProblem> {
        let begun = Instant::now();
        let mut lost = 0;
        let mut running: Option<Instant> = None;
        let mut down: Option<Instant> = None;
        let mut detail = String::new();
        loop {
            tokio::time::sleep(pace.poll).await;
            let status = match api.status(&deployed.service).await {
                Ok(s) => {
                    lost = 0;
                    s
                }
                // A moment without Coolify is no failure: the server may start all the same.
                Err(ApiError::Net(_) | ApiError::Other(429 | 500..=599, _)) if lost < 15 => {
                    lost += 1;
                    continue;
                }
                Err(e) => return Err(of_api(e, plan)),
            };
            let phase = phase(&status);
            match phase {
                Phase::Starting => down = None,
                Phase::Running => {
                    down = None;
                    running.get_or_insert_with(Instant::now);
                    job.done(Step::Started);
                }
                Phase::Failing => {
                    down.get_or_insert_with(Instant::now);
                    job.done(Step::Pulled);
                }
                Phase::Stopped => {
                    down.get_or_insert_with(Instant::now);
                }
            }
            if phase != Phase::Starting {
                match self.look(plan.kind, &deployed.address).await {
                    Look::Here => return Ok(()),
                    Look::NotYet(d) => detail = d,
                    Look::No(p) => return Err(p),
                }
            }
            let patience = match phase {
                Phase::Failing => pace.settle / 3,
                _ => pace.settle,
            };
            if down.is_some_and(|d| d.elapsed() >= patience) || begun.elapsed() >= pace.total {
                return Err(self.failed(api, plan, deployed, &status).await);
            }
            if running.is_some_and(|r| r.elapsed() >= pace.reach) {
                return Err(InstallProblem::Unreached {
                    address: deployed.address.clone(),
                    detail,
                });
            }
        }
    }

    /// Whether the server expected answers at its address.
    async fn look(&self, kind: ServerKind, address: &str) -> Look {
        let settings = self.settings();
        let policy = self.policy.clone();
        let elsewhere = |changed: bool| {
            Look::No(InstallProblem::Elsewhere {
                address: address.to_string(),
                changed,
            })
        };
        let found = recognize(&settings, &self.root, &move |h: &str| policy(h), address).await;
        let problem = match found {
            Recognition::Recognized(r) if r.kind == kind => return Look::Here,
            Recognition::Recognized(_) | Recognition::Link { .. } => return elsewhere(false),
            Recognition::Problem { problem, .. } => problem,
        };
        match problem {
            AddProblem::Policy { message } => Look::No(InstallProblem::Policy { message }),
            AddProblem::CertificateChanged { .. } => elsewhere(true),
            AddProblem::KindChanged { .. } => elsewhere(false),
            AddProblem::NoName { host } => Look::NotYet(tr!(
                "{host} n’est pas dans le DNS",
                "{host} is not in the DNS"
            )),
            AddProblem::Proxy { reason, .. } => Look::NotYet(reason),
            AddProblem::Unreachable { detail, .. } => Look::NotYet(detail),
            AddProblem::Certificate { .. } => Look::NotYet(tr!(
                "son certificat public n’est pas encore là",
                "its public certificate is not there yet"
            )),
            AddProblem::Redirect { host, to } => Look::NotYet(crate::servertrust::said(
                &escouade_cert::Refusal::Redirects { host, to },
            )),
            AddProblem::PinsLost { host, .. } => Look::NotYet(crate::servertrust::said(
                &escouade_cert::Refusal::PinsUnreadable { host },
            )),
            _ => Look::NotYet(tr!(
                "ce qui répond n’est pas Escouade",
                "what answers is not Escouade"
            )),
        }
    }

    /// The deployment failed: the end of the server's log, when the token may read it.
    async fn failed(
        &self,
        api: &Coolify,
        plan: &Plan,
        deployed: &Deployed,
        status: &str,
    ) -> InstallProblem {
        let read = api
            .log(&deployed.service, parts(plan.kind).0, LOG_LINES)
            .await;
        let (log, log_refused) = match read {
            Ok(text) => (
                end_of_log(&text, &[&plan.token, &deployed.claim_key]),
                false,
            ),
            Err(e) => (None, matches!(e, ApiError::Permission(_))),
        };
        InstallProblem::Failed {
            status: status
                .chars()
                .filter(|c| c.is_ascii_graphic())
                .take(40)
                .collect(),
            log,
            log_refused,
        }
    }

    /// The server taken by this computer's key, its certificate proved by the claim key first.
    async fn take(
        self: &Arc<Self>,
        settings: &crate::model::Settings,
        teams: &Arc<crate::teams::Teams>,
        kind: ServerKind,
        address: &str,
        pace: Pace,
    ) -> Result<String, InstallProblem> {
        let mut tries = 0;
        loop {
            let ask = ServerClaimAsk {
                url: address.to_string(),
                ..Default::default()
            };
            let outcome = match kind {
                ServerKind::Run => self.claim(settings, &self.root, ask).await,
                ServerKind::Team => match crate::commands::claim_team(self, teams, ask).await {
                    Outcome::Ok { value } => Outcome::Ok {
                        value: value.server,
                    },
                    Outcome::Problem { problem } => Outcome::Problem { problem },
                },
            };
            let problem = match outcome {
                Outcome::Ok { value } => return Ok(value),
                Outcome::Problem { problem } => problem,
            };
            let net = matches!(&problem, Problem::Refused { code, .. } if code == "claim-net");
            if !net || tries == 5 {
                return Err(InstallProblem::Claim {
                    problem: Box::new(problem),
                });
            }
            tries += 1;
            tokio::time::sleep(pace.poll).await;
        }
    }
}

impl InstallProblem {
    /// Its name, for the log: never its words.
    fn name(&self) -> &'static str {
        match self {
            InstallProblem::Address { .. } => "address",
            InstallProblem::NoToken => "no token",
            InstallProblem::Token => "token refused",
            InstallProblem::Permission { .. } => "permission",
            InstallProblem::BadDomain => "domain unreadable",
            InstallProblem::Domain { .. } => "domain taken",
            InstallProblem::Unreachable { .. } => "coolify unreachable",
            InstallProblem::NotCoolify { .. } => "not coolify",
            InstallProblem::NoMachine => "no machine",
            InstallProblem::Machines { .. } => "a machine to choose",
            InstallProblem::Policy { .. } => "policy",
            InstallProblem::Coolify { .. } => "refused by coolify",
            InstallProblem::Failed { .. } => "deployment failed",
            InstallProblem::Unreached { .. } => "server unreachable",
            InstallProblem::Elsewhere { .. } => "another server answers",
            InstallProblem::Claim { .. } => "not taken",
            InstallProblem::Keychain { .. } => "keychain",
        }
    }
}

fn of_api(e: ApiError, plan: &Plan) -> InstallProblem {
    let host =
        || escouade_cert::claim::host_of(&plan.origin).unwrap_or_else(|| plan.origin.clone());
    match e {
        ApiError::Token => InstallProblem::Token,
        ApiError::Permission(message) => InstallProblem::Permission { message },
        ApiError::Net(detail) => InstallProblem::Unreachable {
            host: host(),
            detail,
        },
        ApiError::NotCoolify => InstallProblem::NotCoolify { host: host() },
        ApiError::Domain(resource) => InstallProblem::Domain {
            domain: plan.domain.clone().unwrap_or_default(),
            resource,
        },
        ApiError::Other(status, message) => InstallProblem::Coolify { status, message },
    }
}

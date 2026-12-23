//! Tauri commands invoked by the frontend, and by the remote API (`remoteapi`): each one is in the single list of
//! `remoteapi::list`, in its class.

use crate::accounts::{AccountStatus, MachineAccount, ShareMode};
use crate::attachfiles::AttachedFile;
use crate::closed::ClosedProjectInfo;
use crate::core::{AgentOptions, Attachment, Core, NotOnBase, SyncOp};
use crate::fsedit;
use crate::i18n::{self, Lang};
use crate::integrations::{
    Account, AccountView, Container, ExternalIssue, IssuePage, Query, StatesView,
};
use crate::model::Account as ClaudeAccount;
use crate::model::*;
use crate::pty::{self, ShellInfo, TermInfo, TermReport};
use crate::remoteapi::{Maybe, State, TermChannel};
use crate::search;
use crate::stats::StatsView;
use crate::telemetry::{self, Event};
use crate::tickets::TicketDraft;
use ::tauri::ipc::Channel;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Tauri, as this file names it: `#[tauri::command]` is `escouade_command::command`, which gives each command to
/// Tauri's own attribute as it is and writes beside it its call by the remote API (`__remote_<name>`). A command is
/// written here as it always was; it goes in the list of `remoteapi::list`.
mod tauri {
    pub use ::tauri::*;
    pub use escouade_command::command;
}

type Res<T> = Result<T, String>;

/// A command's result, counted in the usage statistics when it went well (`telemetry`).
fn counted<T>(core: &Core, event: Event, r: Res<T>) -> Res<T> {
    if r.is_ok() {
        core.track(event);
    }
    r
}

/// The project a folder was added as, counted as created unless a closed project's history came
/// back with it (`Core::add_project`): that one is not new.
fn project_added(core: &Core, r: Res<(Project, bool)>) -> Res<Project> {
    match r {
        Ok((project, false)) => counted(core, Event::ProjectCreated, Ok(project)),
        other => other.map(|(project, _)| project),
    }
}
type CoreState<'a> = State<'a, Arc<Core>>;

/// What the window is told of a refusal. One for want of an account of a harness (ESC-128) comes
/// as `no-account:<harness>|<text>`: the window shows the text with « Ajouter un compte… » on
/// that harness (`errorText`).
fn err(e: anyhow::Error) -> String {
    let text = format!("{e:#}");
    // A file not opened (a program, an installer, a disk, a shortcut): the window offers its folder.
    if e.downcast_ref::<crate::sentfiles::NotOpened>().is_some() {
        return format!("not-opened|{text}");
    }
    crate::accounts::marked(&e, text)
}

/// Refused: the shell `id` asked for is not one this system has.
fn shell_not_found(lang: Lang, id: &str) -> String {
    tr_in!(lang, "shell « {id} » introuvable", "shell “{id}” not found")
}

fn no_shell() -> String {
    tr!("aucun shell détecté", "no shell found")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialState {
    projects: Vec<Project>,
    tickets: Vec<Ticket>,
    /// The scheduled tasks of every project (ESC-448).
    scheduled: Vec<crate::scheduled::ScheduledView>,
    agents: Vec<AgentView>,
    ui: UiState,
    settings: Settings,
    usage: UsageSnapshot,
    git: HashMap<String, GitInfo>,
    shells: Vec<ShellInfo>,
    terminals: Vec<TermInfo>,
    /// The last terminals that ended (ESC-495): a client back after a cut missed their `TerminalExit`.
    exited_terminals: Vec<crate::hub::TermExit>,
    /// Claude Code is found for the account new agents go to.
    claude_found: bool,
    /// The settings' own path to Claude Code leads to it (what the field's hint says).
    claude_path_found: bool,
    version: String,
    models: Vec<ModelInfo>,
    /// The models the harnesses that list them told (Codex: `model/list`).
    engine_models: BTreeMap<crate::model::EngineId, Vec<crate::engine::registry::ToldModel>>,
    /// What the `claude` of each account told of its models (which take the mode `auto`).
    account_models: BTreeMap<String, crate::model::AccountModels>,
    /// What each harness declares: its capabilities, which the window reads to show a function.
    engines: Vec<crate::engine::registry::EngineDecl>,
    /// The harnesses whose program is found: the only ones the interface offers.
    engines_found: Vec<crate::model::EngineId>,
    /// The harnesses whose plugin is off or not installed (ESC-391): not offered, though their program is found.
    engines_off: Vec<crate::model::EngineId>,
    /// The harnesses not on for a project (ESC-404), by project.
    harness_scope: BTreeMap<String, crate::harness_scope::HarnessScope>,
    /// The harnesses of a third party whose command does not run now (SEC-01, ESC-589).
    harness_launches: BTreeMap<crate::model::EngineId, crate::third_party::LaunchHeld>,
    sources: Vec<crate::integrations::source::SourceDecl>,
    /// Why no ticket of a project's board starts, by project.
    board_issues: HashMap<String, String>,
    /// Why no ticket of a project that goes to any account starts for now (a quota, a usage
    /// limit), if none does.
    autopilot_pause: Option<AutopilotPause>,
    /// The same for the projects that prefer an account, by project.
    project_pauses: BTreeMap<String, AutopilotPause>,
    /// The external ticket systems' accounts, as the window knows them.
    accounts: Vec<AccountView>,
    /// The update installed since the app's last start, told once (« Voir les nouveautés »).
    installed: Option<crate::updates::Installed>,
    /// The automatic restart planned for an update: when it comes.
    restart_at: Option<i64>,
    /// A version that did not install at the last try (the window offers to try again).
    failed_update: Option<String>,
    /// What the step running of each worktree setup under way wrote, its last lines, by agent.
    setup_output: HashMap<String, SetupOutput>,
    /// The languages of the interface, of the system and of the texts Claude writes.
    lang: crate::i18n::LangInfo,
    /// What the page showed when its process last ended, for it to offer to open it again.
    page_crash: Option<crate::pagecrash::PageCrash>,
    /// What the policies of this device and a team lock (TS-11): the window greys what they impose.
    locks: crate::locks::Locks,
    /// The locks of each team's projects, by team id (TS-13).
    team_locks: std::collections::BTreeMap<String, crate::locks::Locks>,
    /// The files found unreadable at a start and recovered from their copies (ESC-469), until the user closes the
    /// notice that tells them.
    recovered: Vec<escouade_model::backups::Recovery>,
    /// The copies taken back by hand from the screen of the copies at the last starts (ESC-487), until the same notice
    /// closes.
    restored: Vec<escouade_model::backups::Restored>,
    /// The first launch's journey (ESC-504): open at a new installation's first start, or left half-way.
    onboarding: crate::onboarding::OnboardingView,
    /// The notice of the last brutal stop (ESC-81), until the user closes it.
    crash: Option<crate::crash::Notice>,
}

// Off the main thread: finding a `claude` of WSL may start its distribution (seconds).
#[tauri::command(async)]
pub fn subscribe(
    core: CoreState,
    updates: Maybe<crate::updates::Updates>,
    voice: Maybe<Arc<crate::voice::Voice>>,
    channel: Channel<UiEvent>,
) -> InitialState {
    // The window, or a client of the remote API (ESC-478): each gets the events, and its own state of the interface.
    let client = crate::remoteapi::current();
    let window = client == crate::remoteapi::Client::Window;
    core.hub.set_channel(channel);
    if window {
        // A page that loads again has no dictation under way: the one of the page before stops.
        if let Some(voice) = voice.get() {
            voice.cancel();
        }
        core.reset_unsaved();
        core.held.lock().clear();
    }
    // The updates are the window's: a client has its own (`docs/REMOTE.md`, « Ce qui change de machine »).
    let updates = updates.get().filter(|_| window);
    // One lock at a time, each guard ending with its statement: in a struct literal the guards
    // would live together (the lock order is projects before tickets, see `Core`).
    let mut settings = core.settings.read().clone();
    // SEC-10: the proxy's password kept in the file apart (no keychain) never leaves the backend;
    // `proxysecret::on_save` takes the backend's copy back anyway.
    settings.proxy_password_in_file.clear();
    let projects = core.projects.read().clone();
    let tickets = core.tickets.read().clone();
    let agents = core.agent_views();
    let scheduled = core.scheduled_views();
    let setup_output = core.setup_outputs();
    let ui = core.ui_of(&client);
    let usage = core.usage.lock().clone();
    let git = core.git_cache.read().clone();
    let terminals = core.pty.list();
    let models = core.models.read().clone();
    let engine_models = core.engine_models.read().clone();
    let account_models = core.account_models.read().clone();
    let board_issues = core.board_issues.lock().clone();
    // As it is now: the timer tells this window when it ends (and the board goes on then).
    let autopilot_pause = core.autopilot_pause();
    let project_pauses = core.project_pauses();
    let accounts = core.integration_accounts();
    let version = core.host.version();
    let lang = core.lang();
    let claude_path_found = crate::engine::default()
        .locate(&settings.claude_path, &settings.wsl_distro)
        .is_some();
    InitialState {
        lang,
        projects,
        tickets,
        scheduled,
        agents,
        ui,
        shells: pty::detect_shells(&settings),
        claude_found: core.claude_found(),
        claude_path_found,
        settings,
        usage,
        git,
        terminals,
        exited_terminals: core.hub.exits(),
        installed: updates.and_then(|u| u.take_installed()),
        restart_at: updates.and_then(|u| u.restart_at()),
        failed_update: updates.and_then(|u| u.failed()),
        version,
        models,
        engine_models,
        account_models,
        engines: crate::engine::registry::declared(),
        engines_found: core.engines_found(),
        engines_off: core.engines_unplugged(),
        harness_scope: core.harness_scope(),
        harness_launches: core.harness_launches(),
        sources: crate::integrations::source::declared(),
        board_issues,
        autopilot_pause,
        project_pauses,
        accounts,
        setup_output,
        page_crash: if window { core.take_page_crash() } else { None },
        locks: core.locks.read().clone(),
        team_locks: core.team_locks.read().clone(),
        recovered: escouade_model::backups::notices(core.data.root()),
        restored: core.restored_backups(),
        onboarding: core.onboarding_view(),
        crash: core.crash_notice(),
    }
}

/// « Reprendre » on the notice of a brutal stop (ESC-81): the agent `agent`, or all those not resumed (None), one at
/// a time.
#[tauri::command(async)]
pub fn crash_resume(core: CoreState, agent: Option<String>) -> Res<()> {
    core.crash_resume(agent.as_deref()).map_err(err)
}

/// « Fermer » on the notice of a brutal stop (ESC-81): forgotten.
#[tauri::command(async)]
pub fn dismiss_crash(core: CoreState) -> Res<()> {
    core.dismiss_crash().map_err(err)
}

/// The notice of the files recovered at a start, closed by the user (ESC-469): forgotten, the files set aside and the
/// copies left as they are.
#[tauri::command(async)]
pub fn dismiss_recovery(core: CoreState) -> Res<()> {
    escouade_model::backups::dismiss(core.data.root()).map_err(|e| err(e.into()))?;
    escouade_model::backups::dismiss_restored(core.data.root()).map_err(|e| err(e.into()))
}

/// The screen of the copies (ESC-487): each file's copies, what they hold, the copy chosen for the next start, the
/// files set aside and the closed projects' histories to find again.
#[tauri::command(async)]
pub fn backups_view(core: CoreState) -> crate::copies::BackupsView {
    core.backups_view()
}

/// « Comparer »: what a copy gains and loses against the file of today; nothing written.
#[tauri::command(async)]
pub fn compare_backup(
    core: CoreState,
    file: String,
    name: String,
) -> Res<escouade_model::backup_view::Diff> {
    core.compare_backup(&file, &name).map_err(err)
}

/// « Faire une copie maintenant ».
#[tauri::command(async)]
pub fn back_up_now(core: CoreState) -> crate::copies::BackupsView {
    core.back_up_now();
    core.backups_view()
}

/// « Reprendre »: a closed project's history at once, any other file at the next start.
#[tauri::command(async)]
pub fn restore_backup(
    core: CoreState,
    file: String,
    name: String,
) -> Res<crate::copies::RestoreOutcome> {
    core.restore_backup(&file, &name).map_err(err)
}

/// The copy chosen for the next start called off.
#[tauri::command(async)]
pub fn cancel_restore(core: CoreState) -> Res<()> {
    core.cancel_restore().map_err(err)
}

/// « Redémarrer maintenant » to put the copy chosen in place: refused while an agent works.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn restart_for_restore(app: tauri::AppHandle, core: CoreState<'_>) -> Res<()> {
    let busy = core.agents_at_work();
    if busy > 0 {
        return Err(crate::copies::at_work(core.lang().ui, busy));
    }
    crate::updates::relaunch(app).await.map_err(err)
}

/// A link the window opens outside (the system's browser; Windows' under WSLg, `outside`): the
/// schemes Tauri's opener allowed it, http, https, mailto and tel.
#[tauri::command(async)]
pub fn open_url(core: CoreState<'_>, url: String) -> Res<()> {
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if !["http", "https", "mailto", "tel"].contains(&scheme.as_str()) {
        return Err(err(anyhow::anyhow!("not a link Escouade opens: {scheme}:")));
    }
    core.host
        .open(crate::host::Opened::Url(url), &[])
        .map_err(err)
}

/// A file or a folder the window opens outside (its program, the file manager; Windows' under
/// WSLg, `outside`): only inside the folders of the projects, their worktrees and the data folder,
/// where it really is (`opening`, audit SEC-12), and never a program or a script, as a file an agent
/// sent (ESC-171).
#[tauri::command(async)]
pub fn open_path(core: CoreState<'_>, path: String) -> Res<()> {
    open_path_in(&core, std::path::Path::new(&path)).map_err(err)
}

/// `open_path`.
pub(crate) fn open_path_in(core: &Core, path: &std::path::Path) -> anyhow::Result<()> {
    let roots = core.open_roots();
    let allowed = crate::opening::allow(&roots, path, false)?;
    if !allowed.real().is_dir() {
        let why = crate::sentfiles::runnable_path_why(path)
            .or_else(|| crate::sentfiles::runnable_path_why(allowed.real()));
        if let Some(why) = why {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            return Err(crate::sentfiles::not_run(crate::i18n::ui(), &name, why));
        }
    }
    // Opened by the host, which judges it again where it is (a server publishes it to its client).
    core.host
        .open(crate::host::Opened::Path(path.to_path_buf()), &roots)
}

#[tauri::command]
pub fn set_ui(core: CoreState, ui: UiState) {
    // The window's, or a client's of the remote API: each keeps its own (ESC-478).
    core.set_ui_of(&crate::remoteapi::current(), ui);
}

/// The settings as the window saves them; the Claude accounts are left as they are (their tab
/// changes them with the `account_*` commands).
#[tauri::command(async)]
pub fn save_settings(
    core: CoreState,
    voice: Maybe<Arc<crate::voice::Voice>>,
    lsp: Maybe<Arc<crate::lsp::Manager>>,
    settings: Settings,
) -> Res<Vec<ShellInfo>> {
    let remote_was_on = core.settings.read().remote_control_all;
    core.save_window_settings(settings.clone()).map_err(err)?;
    // A feature switched off (F-1): the dictation and the conversation stop listening, the language servers stop.
    if !core.feature_on(crate::features::Feature::Voice) {
        if let Some(voice) = voice.get() {
            voice.cancel();
            voice.conversation_stop();
        }
    }
    if !core.feature_on(crate::features::Feature::Editor) {
        if let Some(lsp) = lsp.get() {
            lsp.shutdown();
        }
    }
    // An account saved (a code host's among them): the CI of the targets read at once (ESC-63).
    core.wake_ticket_prs();
    // A conversation under way takes the voice, its language, pace and volume (ESC-115).
    if let Some(voice) = voice.get() {
        voice.conversation_tune(
            &conv_choice(&core.settings.read(), &*core.secrets, &voice.catalog).0,
        );
    }
    if settings.remote_control_all && !remote_was_on {
        core.telemetry
            .track(Event::RemoteControlEnabled { from: "global" });
    }
    Ok(pty::detect_shells(&settings))
}

// ---------- Harnesses ----------

/// Every harness with what is found of it here: its program, its version, its state (`registry`).
/// Asked by the user: versions are read again, and a harness installed since gets Escouade's
/// server (« Les agents peuvent piloter Escouade », `declare_in_harnesses`).
#[tauri::command]
pub async fn engines(core: CoreState<'_>) -> Res<Vec<crate::engine::registry::EngineInfo>> {
    // One installed since the app started is found (ESC-186).
    tokio::task::spawn_blocking(crate::syspath::refresh)
        .await
        .ok();
    crate::engine::registry::forget();
    let engines = core.engines().await;
    core.declare_in_harnesses();
    Ok(engines)
}

/// The harnesses the registry has now, as the window got them at its start (`InitialState::engines`): those the
/// plugins describe change with them (PLG-6).
#[tauri::command(async)]
pub fn engines_declared(core: CoreState) -> Vec<crate::engine::registry::EngineDecl> {
    core.sync_harnesses();
    crate::engine::registry::declared()
}

/// The harnesses found now, the PATH of today read first (ESC-186): the window back in front, the
/// menu « Harness » opened. A harness found since gets Escouade's server, and its accounts' models
/// are read.
#[tauri::command(async)]
pub fn engines_found_now(core: CoreState) -> Vec<crate::model::EngineId> {
    let before = core.engines_found();
    core.sync_harnesses();
    crate::syspath::refresh();
    let now = core.engines_found();
    if now != before {
        log::info!("harnesses found now: {now:?} (before: {before:?})");
        core.declare_in_harnesses();
        core.read_all_account_models();
    }
    now
}

/// The harnesses whose plugin is off or not installed now (ESC-391), after a plugin changed: the menus « Harness » do
/// not offer them.
#[tauri::command(async)]
pub fn engines_off_now(core: CoreState) -> Vec<crate::model::EngineId> {
    core.sync_harnesses();
    core.engines_unplugged()
}

/// What stopped the sign-in of an account before it was signed in, when it is known (ESC-133).
#[tauri::command(async)]
pub fn account_sign_in_ended(core: CoreState, id: String) -> Option<String> {
    core.sign_in_ended(&id)
}

/// Where Escouade's update of Claude Code stands (ESC-133), for « Réglages › Comptes et harness ».
#[tauri::command(async)]
pub fn claude_update_status(core: CoreState) -> crate::selfupdate::Status {
    crate::selfupdate::status(&core.settings.read())
}

/// « Installer » of a harness not found (ESC-733), in Réglages › Comptes et harness: the command its plugin's manifest
/// gives for the system of the machine of the core (a server's, not the client's), run there in its home folder; its
/// run as it starts. A computer's alone (the window, or a device of the scope `computer`: never a phone), journaled.
#[tauri::command(async)]
pub fn harness_install(core: CoreState, engine: EngineId) -> Res<crate::harnessinstall::Run> {
    let who = match crate::remoteapi::current_device() {
        None => "window".to_string(),
        Some(id) => {
            let devices =
                crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
            match devices.get(&id) {
                Some(d) if d.scope == crate::remoteapi::Scope::Computer => d.name.clone(),
                _ => {
                    let why = tr!(
                        "Seul un poste installe un harness : pas un téléphone.",
                        "Only a computer installs a harness: not a phone."
                    );
                    log::warn!(
                        "harness install of {} refused to the device {id}",
                        engine.as_str()
                    );
                    return Err(why);
                }
            }
        }
    };
    let home = dirs::home_dir()
        .filter(|h| h.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    crate::harnessinstall::start(crate::harnessinstall::Ask {
        data: core.data.root(),
        engine,
        who: &who,
        os: crate::harnessinstall::this_os(),
        home,
    })
}

/// Where the last « Installer » of `engine` stands (ESC-733): its output as it is now; none since the core started.
#[tauri::command(async)]
pub fn harness_install_status(
    core: CoreState,
    engine: EngineId,
) -> Option<crate::harnessinstall::Run> {
    crate::harnessinstall::status(core.data.root(), engine)
}

// ─── Réglages de l'espace › Clés SSH (ESC-4) ────────────────────────────────────────────────────────────────────────

/// Who asks a gesture of the SSH keys: the window, or a device of the scope `computer`; a phone (or any device of
/// another scope) refused, the refusal journaled. Checked here as well as by `remoteapi/list.rs`.
fn ssh_caller(core: &Core, what: &str) -> Res<String> {
    match crate::remoteapi::current_device() {
        None => Ok("window".to_string()),
        Some(id) => {
            let devices =
                crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
            match devices.get(&id) {
                Some(d) if d.scope == crate::remoteapi::Scope::Computer => Ok(d.name.clone()),
                _ => {
                    crate::sshkeys::journal(
                        core.data.root(),
                        "refused",
                        &id,
                        serde_json::json!({ "gesture": what }),
                    );
                    Err(tr!(
                        "Seul un poste gère les clés SSH : pas un téléphone.",
                        "Only a computer manages SSH keys: not a phone."
                    ))
                }
            }
        }
    }
}

/// A host of a project's list of the private network (RP-4): what may go through the gate.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshPrivateHost {
    pub host: String,
    pub port: u16,
    pub project_id: String,
    pub project_name: String,
}

/// What Réglages › Clés SSH shows: the keys, the known hosts, Escouade's hosts of the config, and the private network.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshState {
    /// The folder, as the page says it (`~/.ssh`, its path when the tests give their own).
    pub dir: String,
    pub keys: Vec<crate::sshkeys::Key>,
    pub known: Vec<crate::sshkeys::KnownHost>,
    pub hosts: Vec<crate::sshkeys::HostEntry>,
    /// Whether the gate of the private network runs (a server's, RP-1).
    pub gate: bool,
    /// The line that sends ssh through the gate (`ProxyCommand …`), when it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_command: Option<String>,
    /// The hosts of the projects' lists of the private network.
    pub private_hosts: Vec<SshPrivateHost>,
    /// The name « Générer une clé » proposes (ESC-10): `id_ed25519` while it is free.
    pub suggested_name: String,
}

pub(crate) fn ssh_private_hosts(core: &Core) -> Vec<SshPrivateHost> {
    let file = core.data.root().join(escouade_gate::lists::FILE);
    let lists = escouade_gate::Lists::read(&file).unwrap_or_default();
    let projects = core.projects.read().clone();
    let mut out: Vec<SshPrivateHost> = lists
        .projects
        .iter()
        .flat_map(|(id, l)| {
            let name = projects
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| id.clone());
            l.hosts.iter().map(move |a| SshPrivateHost {
                host: a.host.clone(),
                port: a.port,
                project_id: id.clone(),
                project_name: name.clone(),
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.host, a.port).cmp(&(&b.host, b.port)));
    out
}

/// The gate's variables for ssh to `host:port` of a private network, by the first project whose list has it.
pub(crate) fn ssh_gate_env(core: &Core, host: &str, port: u16) -> Option<Vec<(String, String)>> {
    let found = ssh_private_hosts(core)
        .into_iter()
        .find(|h| h.host == host.to_ascii_lowercase() && h.port == port)?;
    let dir = core
        .projects
        .read()
        .iter()
        .find(|p| p.id == found.project_id)
        .map(|p| p.path.clone())
        .unwrap_or_default();
    let mut env = Vec::new();
    core.gate_project_env(
        crate::privatenet::Kind::Git,
        &found.project_id,
        &dir,
        &mut env,
    )
    .then_some(env)
}

fn ssh_state_of(core: &Core) -> SshState {
    let (dir, tilde) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let gate = core.gate.is_on();
    let keys = crate::sshkeys::list_keys(&dir, &hosts);
    SshState {
        dir: if tilde {
            "~/.ssh".into()
        } else {
            dir.to_string_lossy().into_owned()
        },
        suggested_name: crate::sshkeys::suggested_name(&keys),
        keys,
        known: crate::sshkeys::list_known(&dir),
        hosts,
        gate,
        proxy_command: gate.then(|| core.gate.proxy_command()),
        private_hosts: ssh_private_hosts(core),
    }
}

/// Réglages › Clés SSH (ESC-4): the keys of the core's machine by their public half, its known hosts, Escouade's
/// hosts of `~/.ssh/config` and the private network. A computer's alone. Never a private key.
#[tauri::command(async)]
pub fn ssh_state(core: CoreState) -> Res<SshState> {
    ssh_caller(&core, "state")?;
    Ok(ssh_state_of(&core))
}

/// « Générer une clé » (ESC-4): an ed25519 key without a passphrase in `~/.ssh` of the core's machine; its public half
/// returned, its private half never. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_key_generate(
    core: CoreState,
    name: String,
    comment: String,
) -> Res<crate::sshkeys::Key> {
    let who = ssh_caller(&core, "generate")?;
    let (dir, _) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let r = crate::sshkeys::generate(&dir, &name, &comment, &hosts);
    ssh_journal(
        &core,
        "generate",
        &who,
        &name,
        r.as_ref().map(|k| k.fingerprint.as_str()),
    );
    r.map_err(|e| e.text())
}

/// « Importer une clé » (ESC-4): a private key pasted, written `0600` in `~/.ssh` of the core's machine and never read
/// back; one under a passphrase refused. A computer's alone (through its tunnel), journaled without the key.
#[tauri::command(async)]
pub fn ssh_key_import(core: CoreState, name: String, key: String) -> Res<crate::sshkeys::Key> {
    let who = ssh_caller(&core, "import")?;
    let (dir, _) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let r = crate::sshkeys::import(&dir, &name, &key, &hosts);
    drop(key);
    ssh_journal(
        &core,
        "import",
        &who,
        &name,
        r.as_ref().map(|k| k.fingerprint.as_str()),
    );
    r.map_err(|e| e.text())
}

/// « Supprimer » a key (ESC-4), refused while a host of Escouade's block uses it. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_key_delete(core: CoreState, name: String) -> Res<()> {
    let who = ssh_caller(&core, "delete")?;
    let (dir, _) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let fp = crate::sshkeys::list_keys(&dir, &hosts)
        .into_iter()
        .find(|k| k.name == name)
        .map(|k| k.fingerprint);
    let r = crate::sshkeys::delete(&dir, &name, &hosts);
    ssh_journal(
        &core,
        "delete",
        &who,
        &name,
        r.as_ref().map(|_| fp.as_deref().unwrap_or("")),
    );
    r.map_err(|e| e.text())
}

fn ssh_journal(
    core: &Core,
    event: &str,
    who: &str,
    name: &str,
    r: std::result::Result<&str, &crate::sshkeys::Error>,
) {
    let what = match r {
        Ok(fp) => serde_json::json!({ "name": name, "fingerprint": fp, "ok": true }),
        Err(e) => serde_json::json!({ "name": name, "ok": false, "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), event, who, what);
}

/// « Ajouter un hôte » (ESC-4): its keys read (`ssh-keyscan`; through the gate for a host of a private network) and
/// shown by their fingerprint, nothing written yet: `ssh_host_accept` writes them. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_host_scan(
    core: CoreState,
    host: String,
    port: Option<u16>,
) -> Res<crate::sshkeys::Scan> {
    let who = ssh_caller(&core, "host-scan")?;
    let host = host.trim().to_ascii_lowercase();
    let port = port.unwrap_or(22);
    if !crate::sshkeys::valid_host(&host) || port == 0 {
        return Err(tr!("Hôte refusé.", "Host refused."));
    }
    let (dir, _) = crate::sshkeys::ssh_dir();
    let private = ssh_gate_env(&core, &host, port);
    let r = match &private {
        Some(env) => crate::sshkeys::scan_through(&host, port, &core.gate.proxy_command(), env),
        None => crate::sshkeys::scan_direct(&host, port),
    };
    let what = match &r {
        Ok(lines) => serde_json::json!({
            "host": crate::sshkeys::host_field(&host, port),
            "fingerprints": lines.iter().map(|(_, b)| crate::sshkeys::fingerprint(b)).collect::<Vec<_>>(),
            "privateNetwork": private.is_some(),
        }),
        Err(e) => {
            serde_json::json!({ "host": crate::sshkeys::host_field(&host, port), "error": e.text() })
        }
    };
    crate::sshkeys::journal(core.data.root(), "host-scan", &who, what);
    let lines = r.map_err(|e| e.text())?;
    Ok(crate::sshkeys::hold_scan(
        &dir,
        &host,
        port,
        lines,
        private.is_some(),
    ))
}

/// « Accepter » a host read (ESC-4): its keys written in `known_hosts` as they were shown. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_host_accept(core: CoreState, id: String) -> Res<Vec<crate::sshkeys::KnownHost>> {
    let who = ssh_caller(&core, "host-accept")?;
    let r = crate::sshkeys::accept_scan(&id);
    let what = match &r {
        Ok((host, fps)) => serde_json::json!({ "host": host, "fingerprints": fps }),
        Err(e) => serde_json::json!({ "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), "host-accept", &who, what);
    r.map_err(|e| e.text())?;
    Ok(crate::sshkeys::list_known(&crate::sshkeys::ssh_dir().0))
}

/// « Retirer » a known host (ESC-4): its line, named by its place and its fingerprint. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_host_remove(
    core: CoreState,
    line: usize,
    fingerprint: String,
) -> Res<Vec<crate::sshkeys::KnownHost>> {
    let who = ssh_caller(&core, "host-remove")?;
    let (dir, _) = crate::sshkeys::ssh_dir();
    let r = crate::sshkeys::remove_known(&dir, line, &fingerprint);
    let what = match &r {
        Ok(host) => serde_json::json!({ "host": host, "fingerprint": fingerprint }),
        Err(e) => serde_json::json!({ "fingerprint": fingerprint, "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), "host-remove", &who, what);
    r.map_err(|e| e.text())?;
    Ok(crate::sshkeys::list_known(&dir))
}

/// A host of Escouade's block of `~/.ssh/config` saved (ESC-4): in place of `previous` (its alias before), else added;
/// the user's own lines untouched. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_config_save(
    core: CoreState,
    entry: crate::sshkeys::HostEntry,
    previous: Option<String>,
) -> Res<Vec<crate::sshkeys::HostEntry>> {
    let who = ssh_caller(&core, "config-save")?;
    let (dir, tilde) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let keys = crate::sshkeys::list_keys(&dir, &hosts);
    let r = crate::sshkeys::check_entry(&entry, &keys, core.gate.is_on())
        .and_then(|e| crate::sshkeys::save_entry(&hosts, e, previous.as_deref()))
        .and_then(|all| {
            crate::sshkeys::write_config(&dir, tilde, &all, &core.gate.proxy_command())?;
            Ok(all)
        });
    let what = match &r {
        Ok(_) => {
            serde_json::json!({ "alias": entry.alias, "hostName": entry.host_name, "key": entry.key, "privateNetwork": entry.private_network })
        }
        Err(e) => serde_json::json!({ "alias": entry.alias, "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), "config-save", &who, what);
    r.map_err(|e| e.text())
}

/// A host taken out of Escouade's block of `~/.ssh/config` (ESC-4). A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_config_remove(core: CoreState, alias: String) -> Res<Vec<crate::sshkeys::HostEntry>> {
    let who = ssh_caller(&core, "config-remove")?;
    let (dir, tilde) = crate::sshkeys::ssh_dir();
    let hosts: Vec<_> = crate::sshkeys::read_config(&dir)
        .into_iter()
        .filter(|h| h.alias != alias)
        .collect();
    let r = crate::sshkeys::write_config(&dir, tilde, &hosts, &core.gate.proxy_command());
    crate::sshkeys::journal(
        core.data.root(),
        "config-remove",
        &who,
        serde_json::json!({ "alias": alias, "ok": r.is_ok() }),
    );
    r.map_err(|e| e.text())?;
    Ok(hosts)
}

/// « Utiliser pour {host} » (ESC-10): the key `name` linked to `host` in Escouade's block of `~/.ssh/config`, in a
/// gesture: the host of that alias given the key, else a host `host` added (`User git`), so that `git@host:…` offers
/// it. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_key_use_for(
    core: CoreState,
    name: String,
    host: String,
    port: Option<u16>,
) -> Res<Vec<crate::sshkeys::HostEntry>> {
    let who = ssh_caller(&core, "config-save")?;
    let (dir, tilde) = crate::sshkeys::ssh_dir();
    let hosts = crate::sshkeys::read_config(&dir);
    let keys = crate::sshkeys::list_keys(&dir, &hosts);
    let gate = core.gate.is_on();
    let r = crate::sshkeys::use_for(&hosts, &name, &host, port)
        .and_then(|mut all| {
            // The host linked checked as the form checks it; the others as they were.
            let alias = host.trim().to_ascii_lowercase();
            for e in all
                .iter_mut()
                .filter(|e| e.alias.eq_ignore_ascii_case(&alias))
            {
                *e = crate::sshkeys::check_entry(e, &keys, gate)?;
            }
            Ok(all)
        })
        .and_then(|all| {
            crate::sshkeys::write_config(&dir, tilde, &all, &core.gate.proxy_command())?;
            Ok(all)
        });
    let what = match &r {
        Ok(_) => serde_json::json!({ "alias": host, "key": name, "useFor": true }),
        Err(e) => serde_json::json!({ "alias": host, "key": name, "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), "config-save", &who, what);
    r.map_err(|e| e.text())
}

/// « Tester » (ESC-4): `ssh -T` to a host of the config or `user@host`, from the core's machine, its result said
/// simply; through the gate for a host of a private network. A computer's alone, journaled.
#[tauri::command(async)]
pub fn ssh_test(core: CoreState, target: String) -> Res<crate::sshkeys::Tested> {
    let who = ssh_caller(&core, "test")?;
    let (dir, tilde) = crate::sshkeys::ssh_dir();
    let target = target.trim().to_string();
    // A host of the block through the gate: the variables of a project whose list has it.
    let entry = crate::sshkeys::read_config(&dir)
        .into_iter()
        .find(|h| h.alias == target);
    let env = entry
        .filter(|h| h.private_network)
        .and_then(|h| ssh_gate_env(&core, &h.host_name, h.port.unwrap_or(22)))
        .unwrap_or_default();
    let r = crate::sshkeys::test(&dir, tilde, &target, None, &env);
    let what = match &r {
        Ok(t) => serde_json::json!({ "target": target, "outcome": t.outcome }),
        Err(e) => serde_json::json!({ "target": target, "error": e.text() }),
    };
    crate::sshkeys::journal(core.data.root(), "test", &who, what);
    r.map_err(|e| e.text())
}

/// The folder of Escouade's data (`~/.escouade`, another one for a development build or a sandbox), for
/// « Réglages › À propos › Données locales » and its « Ouvrir le dossier ».
#[tauri::command(async)]
pub fn data_dir(core: CoreState) -> String {
    core.data.root().display().to_string()
}

/// The installed plugins (ESC-173), as last read from their folders.
#[tauri::command(async)]
pub fn plugins_list(core: CoreState) -> Vec<crate::plugins::PluginView> {
    core.plugins.list(crate::i18n::ui())
}

/// What installing the plugin of a local folder would do (the install window, PLG-4): its copy
/// set aside until `plugin_install` or `plugin_discard`. « N'installer que des versions vérifiées » on, kept only when it
/// is the store's verified version of its id, the same files (SEC-01, ESC-589).
#[tauri::command(async)]
pub async fn plugin_inspect_folder(
    core: CoreState<'_>,
    path: String,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    let lang = crate::i18n::ui();
    let preview = core
        .plugins
        .inspect_folder(std::path::Path::new(path.trim()), lang)?;
    core.held_to_store(preview, lang).await
}

/// The store as last read (STORE-9): its catalogue kept on this machine, when it was read, the
/// version this Escouade would install of each plugin, the revocation list's serial.
#[tauri::command(async)]
pub fn store_view(core: CoreState) -> crate::plugins::store::StoreView {
    core.store.view()
}

/// « Pour <projet> » (choice 215): up to 6 plugins of the catalogue that what Escouade sees on this
/// machine (a harness's program on the PATH) and in the project (ticket keys in its last 200
/// commits) calls for, none installed, each with its reason. Read here, nothing sent.
#[tauri::command(async)]
pub async fn store_suggestions(
    core: CoreState<'_>,
    project: Option<String>,
) -> Result<Vec<crate::plugins::store::Suggestion>, ()> {
    use crate::plugins::store;
    let Some(catalog) = core.store.view().catalog else {
        return Ok(Vec::new());
    };
    let names: Vec<String> = catalog
        .plugins
        .iter()
        .filter(|p| p.categories.iter().any(|c| c == "harness"))
        .flat_map(|p| p.keywords.clone())
        .collect();
    let programs = tauri::async_runtime::spawn_blocking(move || {
        names.into_iter().filter(|n| store::on_path(n)).collect()
    })
    .await
    .unwrap_or_default();
    let mut seen = store::Seen {
        programs,
        ticket_prefix: None,
    };
    if let Some(p) = project.and_then(|id| core.project(&id).ok()) {
        if let Ok(log) = crate::git::text(&p.path, &["log", "-200", "--format=%s%n%b"]).await {
            seen.ticket_prefix = store::ticket_prefix(&log);
        }
    }
    let installed: Vec<String> = core
        .plugins
        .list(crate::i18n::ui())
        .into_iter()
        .map(|p| p.id)
        .collect();
    Ok(store::suggest(
        &catalog,
        env!("CARGO_PKG_VERSION"),
        &seen,
        &installed,
        crate::i18n::ui(),
        6,
    ))
}

/// Reads the store's catalogue and revocation list again, now.
#[tauri::command(async)]
pub async fn store_refresh(core: CoreState<'_>) -> Result<crate::plugins::store::StoreView, ()> {
    core.refresh_store().await;
    Ok(core.store.view())
}

/// What installing version `version` of the store's plugin `id` would do (the last one this
/// Escouade can run when None): downloaded, every fingerprint and the signature checked, set aside
/// until `plugin_install` or `plugin_discard`. « N'installer que des versions vérifiées » refuses a
/// version without the seal.
#[tauri::command(async)]
pub async fn plugin_inspect_store(
    core: CoreState<'_>,
    id: String,
    version: Option<String>,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    let lang = crate::i18n::ui();
    let settings = core.settings.read().clone();
    let http = crate::plugins::store::client(&settings)
        .map_err(|e| crate::plugins::Refusal::other(e.to_string()))?;
    let fetched = core
        .store
        .fetch(
            &http,
            &id,
            version.as_deref(),
            settings.plugins_verified_only,
            lang,
        )
        .await
        .map_err(crate::plugins::Refusal::other)?;
    core.plugins.inspect_store(fetched, lang)
}

/// What installing the seed's version of the plugin `id` would do (ESC-338): read from the installer, every fingerprint and
/// the signature checked, set aside until `plugin_install` or `plugin_discard`. No network.
#[tauri::command(async)]
pub fn plugin_inspect_seed(
    core: CoreState,
    id: String,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    core.plugins.inspect_seed(&id, crate::i18n::ui())
}

/// « Ajouter un compte… » on `engine` (ESC-373): its plugin from the seed when it is not installed, with no network.
#[tauri::command(async)]
pub fn plugin_need_engine(core: CoreState, engine: EngineId) {
    core.need_engine_plugin(engine);
}

/// « Installer » of a plugin the seed proposes (ESC-373): installed at once from the seed, with no network, as the gesture
/// that needs it would; its view, or why the seed refuses it.
#[tauri::command(async)]
pub fn plugin_install_seed(
    core: CoreState,
    id: String,
) -> Result<Option<crate::plugins::PluginView>, crate::plugins::Refusal> {
    core.install_seed_plugin(&id)
}

/// What the app's seed holds that is not installed: what the user uninstalled, what it refused to install.
#[tauri::command(async)]
pub fn plugin_seed_offers(core: CoreState) -> Vec<crate::plugins::seed::Offer> {
    core.plugins.seed_offers(crate::i18n::ui())
}

/// What installing the plugin of a git repository at a tag would do: cloned and set aside. « N'installer que des versions
/// vérifiées » holds it as a folder (SEC-01, ESC-589).
#[tauri::command(async)]
pub async fn plugin_inspect_git(
    core: CoreState<'_>,
    url: String,
    tag: String,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    let lang = crate::i18n::ui();
    let preview = core.plugins.inspect_git(&url, &tag, lang).await?;
    core.held_to_store(preview, lang).await
}

/// What loading a plugin's folder in development in place would do. A gesture of its own, said as such in the window:
/// « N'installer que des versions vérifiées » does not hold it (SEC-01, ESC-589).
#[tauri::command(async)]
pub fn plugin_inspect_dev(
    core: CoreState,
    path: String,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    core.plugins
        .inspect_dev(std::path::Path::new(path.trim()), crate::i18n::ui())
}

/// The icon of an installed plugin (PLG-13), by its id alone: a `data:image/png` address, or
/// none (the window draws its letters). Réglages › Plugins and the store in the app show it.
#[tauri::command(async)]
pub fn plugin_icon(core: CoreState, id: String) -> Result<Option<String>, String> {
    core.plugins.icon(&id)
}

/// Installs what an inspection set aside, once the user agreed: in place of the same id (an
/// update), whose process stops and whose host is forgotten.
#[tauri::command(async)]
pub fn plugin_install(
    core: CoreState,
    token: String,
) -> Result<crate::plugins::PluginView, crate::plugins::Refusal> {
    let staged = core.plugins.staged(&token);
    let view = core.install_plugin(&token, crate::i18n::ui())?;
    // A run.js plugin's module compiled and precompiled now, in the cache, off this thread (ESC-320).
    core.plugin_runtime.prepare(&view.id);
    let update = staged.is_some_and(|(_, update)| update);
    core.count_plugin_install(&view, update);
    Ok(view)
}

/// Forgets what an inspection set aside: the user did not install it.
#[tauri::command(async)]
pub fn plugin_discard(core: CoreState, token: String) {
    core.plugins.discard(&token);
}

/// Uninstalls a plugin: its process stopped, its copy, its settings, its secrets and its journal
/// removed; `keep`: its settings and its secrets kept for a later install.
#[tauri::command(async)]
pub fn plugin_remove(core: CoreState, id: String, keep: Option<bool>) -> Result<bool, String> {
    core.plugin_uninstall(&id, keep.unwrap_or(false))
}

/// A plugin installed: `None` when it is not.
fn plugin_view(core: &CoreState, id: &str) -> Result<crate::plugins::PluginView, String> {
    core.plugins.get(id, crate::i18n::ui()).ok_or_else(|| {
        tr!(
            "Ce plugin n'est plus installé.",
            "This plugin is no longer installed."
        )
    })
}

/// The app's switch of a plugin: off, its process stops and nothing of it reaches a project.
#[tauri::command(async)]
pub fn plugin_set_enabled(
    core: CoreState,
    id: String,
    on: bool,
) -> Result<crate::plugins::PluginView, String> {
    core.plugins
        .choose(&id, |c| c.enabled = on)
        .map_err(|e| e.to_string())?;
    core.plugin_changed(&id);
    core.sync_voice_plugins();
    plugin_view(&core, &id)
}

/// A plugin's switch in a project (a private one included: the user sets it there one by one).
#[tauri::command(async)]
pub async fn plugin_set_project(
    core: CoreState<'_>,
    id: String,
    project: String,
    on: bool,
) -> Result<crate::plugins::PluginView, String> {
    // Off, the agents of its harnesses in the project stop (ESC-404).
    core.set_plugin_project(&id, &project, on)
        .await
        .map_err(|e| e.to_string())?;
    plugin_view(&core, &id)
}

/// « Activer » of a harness for a project (ESC-404): the user's agreement, asked by the window before the first agent
/// of a private project, or on the card of an agent or a ticket whose harness is off there. No tool does it.
#[tauri::command(async)]
pub fn harness_enable_in(core: CoreState, project: String, engine: EngineId) -> Res<()> {
    core.enable_harness_in(&project, engine).map_err(err)
}

/// The plugin a harness goes through (ESC-404): the window's question shows what it will get and its permissions.
#[tauri::command(async)]
pub fn harness_plugin_of(engine: EngineId) -> Option<String> {
    crate::plugins::harness::plugin_of(engine)
}

/// The whole command of a harness a plugin of a third party describes (audit SEC-01, ESC-589), for the agent `agent`
/// (its account's program) or the harness's own program: what the window of the agreement shows, and whether it runs
/// now. None for a harness that asks nothing (the app's, Escouade's own plugins').
#[tauri::command(async)]
pub fn harness_launch_ask(
    core: CoreState,
    engine: EngineId,
    agent: Option<String>,
) -> Res<Option<crate::third_party::LaunchAsk>> {
    core.sync_harnesses();
    core.launch_ask(engine, agent.as_deref()).map_err(err)
}

/// « Autoriser » or « Refuser » the command of a harness of a third party (the user's gesture, never a tool's): agreed,
/// the line whose fingerprint was read is kept and the agent starts; refused, nothing is kept and its conversation says
/// it does not start. The client that launches asks it (the window, or a client of the remote API).
#[tauri::command(async)]
pub fn harness_agree(
    core: CoreState,
    engine: EngineId,
    agent: Option<String>,
    fingerprint: String,
    allow: bool,
) -> Res<()> {
    core.agree_to_harness(engine, agent.as_deref(), &fingerprint, allow)
        .map_err(err)
}

/// The harnesses of a third party whose command does not run now (SEC-01): waiting for the user's agreement, or
/// refused by « Harness des plugins tiers ».
#[tauri::command(async)]
pub fn harness_launches(
    core: CoreState,
) -> std::collections::BTreeMap<EngineId, crate::third_party::LaunchHeld> {
    // A plugin installed or updated since: its harness in the registry first, as `engines_declared` does.
    core.sync_harnesses();
    core.harness_launches()
}

/// The harnesses that are not on, project by project (ESC-404): `off`, not offered; `asks`, offered behind the
/// question of a private project.
#[tauri::command(async)]
pub fn harness_scope(
    core: CoreState,
) -> std::collections::BTreeMap<String, crate::harness_scope::HarnessScope> {
    core.harness_scope()
}

/// Takes back a permission of a plugin, or gives it again: its process stops, and the next one
/// is given what is left (`plugins::granted`). Its program itself is not taken back: the plugin is
/// switched off instead.
#[tauri::command(async)]
pub fn plugin_set_permission(
    core: CoreState,
    id: String,
    word: String,
    granted: bool,
) -> Result<crate::plugins::PluginView, String> {
    let view = plugin_view(&core, &id)?;
    if !view.asks.contains(&word) || !crate::plugins::revocable(&word) {
        return Err(tr!(
            "Cette permission ne se retire pas : désactive le plugin à la place.",
            "This permission cannot be taken back: switch the plugin off instead."
        ));
    }
    core.plugins
        .choose(&id, |c| {
            c.revoked.retain(|w| w != &word);
            if !granted {
                c.revoked.push(word);
            }
        })
        .map_err(|e| e.to_string())?;
    core.plugin_changed(&id);
    plugin_view(&core, &id)
}

/// The value of a plugin's setting (one of `contributes.settings`); `null` puts it back to its
/// default.
#[tauri::command(async)]
pub fn plugin_set_setting(
    core: CoreState,
    id: String,
    key: String,
    value: serde_json::Value,
) -> Result<crate::plugins::PluginView, String> {
    let view = plugin_view(&core, &id)?;
    let known = view
        .manifest
        .as_ref()
        .and_then(|m| m.contributes.get("settings"))
        .and_then(serde_json::Value::as_array)
        .is_some_and(|s| {
            s.iter()
                .any(|s| s.get("key").and_then(|k| k.as_str()) == Some(&key))
        });
    if !known {
        return Err(format!("{key}: not a setting of {id}"));
    }
    core.plugins
        .choose(&id, |c| {
            if value.is_null() {
                c.settings.remove(&key);
            } else {
                c.settings.insert(key, value);
            }
        })
        .map_err(|e| e.to_string())?;
    plugin_view(&core, &id)
}

/// Which of a plugin's secrets are kept, and where (their values never leave the keychain or the file).
#[tauri::command(async)]
pub fn plugin_secrets(
    core: CoreState,
    id: String,
) -> Result<Vec<crate::plugin_secrets::SecretState>, String> {
    let view = plugin_view(&core, &id)?;
    let multiline = crate::plugin_secrets::multiline_secrets(view.manifest.as_ref());
    Ok(core.plugin_secret_states(&id, view.secret_keys, &multiline))
}

/// Keeps a plugin's secret in the keychain, under its own name, read back to check; empty forgets it. `inFile`: the
/// user chose « Garder dans un fichier lisible de toi seul » (ESC-499). Not kept, it says why
/// (`plugin_secrets::SecretRefused`).
#[tauri::command(async)]
pub fn plugin_set_secret(
    core: CoreState,
    id: String,
    key: String,
    value: String,
    in_file: Option<bool>,
) -> Result<(), crate::plugin_secrets::SecretRefused> {
    let view = plugin_view(&core, &id).map_err(|message| crate::plugin_secrets::SecretRefused {
        message,
        keychain_refused: false,
    })?;
    if !view.secret_keys.contains(&key) {
        return Err(crate::plugin_secrets::SecretRefused {
            message: format!("{key}: not a secret of {id}"),
            keychain_refused: false,
        });
    }
    core.plugin_secret_set(&id, &key, &value, in_file.unwrap_or(false))
}

/// The secrets of each profile of a plugin (ESC-530): kept or not, and where; never their values.
#[tauri::command(async)]
pub fn plugin_profile_secrets(
    core: CoreState,
    id: String,
) -> Result<Vec<crate::plugin_profiles::ProfileSecrets>, String> {
    core.plugin_profile_secrets(&id)
}

/// « Enregistrer » of a profile's window (ESC-530): its simple fields; a new one (`profile` none) is given its id here.
/// The plugin's view, and the profile's id.
#[tauri::command(async)]
pub fn plugin_profile_save(
    core: CoreState,
    id: String,
    kind: String,
    profile: Option<String>,
    values: serde_json::Map<String, serde_json::Value>,
) -> Result<(crate::plugins::PluginView, String), String> {
    let pid = core.plugin_profile_save(&id, &kind, profile.as_deref(), &values)?;
    Ok((plugin_view(&core, &id)?, pid))
}

/// « Garder » (empty: « Oublier ») of a secret field of a profile (ESC-530), under its own name in the keychain.
#[tauri::command(async)]
pub fn plugin_profile_secret(
    core: CoreState,
    id: String,
    kind: String,
    profile: String,
    key: String,
    value: String,
    in_file: Option<bool>,
) -> Result<(), crate::plugin_secrets::SecretRefused> {
    core.plugin_profile_secret(&id, &kind, &profile, &key, &value, in_file.unwrap_or(false))
}

/// « Déplacer vers le trousseau » of a profile's secret kept in the file (ESC-879).
#[tauri::command(async)]
pub fn plugin_profile_secret_move(
    core: CoreState,
    id: String,
    kind: String,
    profile: String,
    key: String,
) -> Result<(), String> {
    core.plugin_profile_secret_move(&id, &kind, &profile, &key)
}

/// « Supprimer le profil » (ESC-530): its secrets erased, the projects that took it with none. The plugin's view, and
/// those projects.
#[tauri::command(async)]
pub fn plugin_profile_delete(
    core: CoreState,
    id: String,
    kind: String,
    profile: String,
) -> Result<(crate::plugins::PluginView, crate::plugin_profiles::Deleted), String> {
    let gone = core.plugin_profile_delete(&id, &kind, &profile)?;
    Ok((plugin_view(&core, &id)?, gone))
}

/// A setting of each project of a plugin set on this machine (ESC-530); `value` absent: forgotten (« Reprendre la valeur
/// du fichier »).
#[tauri::command(async)]
pub fn plugin_project_set(
    core: CoreState,
    id: String,
    project: String,
    key: String,
    value: Option<serde_json::Value>,
    clear: Option<bool>,
) -> Result<crate::plugins::PluginView, String> {
    let value = if clear.unwrap_or(false) {
        None
    } else {
        Some(value.unwrap_or(serde_json::Value::Null))
    };
    core.plugin_project_set(&id, &project, &key, value)?;
    plugin_view(&core, &id)
}

/// « Écrire dans .escouade.yml » of a setting of each project of a plugin (ESC-530): written into the project's file,
/// key by key, its comments kept; forgotten on this machine.
#[tauri::command(async)]
pub fn plugin_project_write(
    core: CoreState,
    id: String,
    project: String,
    key: String,
) -> Result<(crate::plugins::PluginView, Project), String> {
    let p = core.plugin_project_write(&id, &project, &key)?;
    Ok((plugin_view(&core, &id)?, p))
}

/// « Déplacer vers le trousseau »: a plugin's secret kept in the file goes to the keychain, now that there is one.
#[tauri::command(async)]
pub fn plugin_secret_move(core: CoreState, id: String, key: String) -> Result<(), String> {
    core.plugin_secret_move(&id, &key)
}

/// Réglages › Plugins: the file of the plugins' secrets on this machine, if the user chose it.
#[tauri::command(async)]
pub fn secrets_file(core: CoreState) -> crate::plugin_secrets::SecretsFile {
    core.secrets_file()
}

/// The file of the plugins' secrets taken back: it goes, with what it holds.
#[tauri::command(async)]
pub fn secrets_file_remove(core: CoreState) -> Result<(), String> {
    core.secrets_file_remove()
}

/// Where a plugin's process stands, and its journal (the oldest entry first).
#[derive(serde::Serialize)]
pub struct PluginRun {
    status: crate::plugins::runtime::Status,
    journal: Vec<crate::plugins::journal::Entry>,
}

#[tauri::command(async)]
pub fn plugin_run(core: CoreState, id: String) -> PluginRun {
    PluginRun {
        status: core.plugin_runtime.status(&id),
        journal: core.plugin_runtime.journal(&id),
    }
}

/// Starts a plugin's process now (« Démarrer »), or again after it was stopped (« Relancer »).
#[tauri::command(async)]
pub fn plugin_start(core: CoreState, id: String) -> Result<PluginRun, String> {
    let rt = &core.plugin_runtime;
    let stopped = rt.status(&id).phase == crate::plugins::runtime::PhaseName::Stopped;
    if stopped {
        rt.restart(&id)
    } else {
        rt.start(&id)
    }
    .map_err(|e| e.to_string())?;
    Ok(plugin_run(core, id))
}

/// What « Rechercher des mises à jour » found: the plugins as they are now, and the store as it was read (`readAt`,
/// `error` when it did not answer: the offers of `readAt` were looked at).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesLooked {
    plugins: Vec<crate::plugins::PluginView>,
    store: crate::plugins::store::StoreView,
    /// The updates by themselves that failed (ESC-700).
    auto_failed: Vec<crate::plugins::auto::AutoFailed>,
}

/// Looks for newer versions of the installed plugins (offered, never installed), the store read again first (ESC-405).
#[tauri::command(async)]
pub async fn plugins_check_updates(core: CoreState<'_>) -> Result<UpdatesLooked, ()> {
    core.look_for_updates().await;
    // Then what installs by itself (ESC-700), before the window is answered: it sees them updated.
    core.auto_update_plugins().await;
    Ok(UpdatesLooked {
        plugins: core.plugins.list(crate::i18n::ui()),
        store: core.store.view(),
        auto_failed: core.plugins_auto_failed(),
    })
}

/// The updates by themselves that failed since the start (ESC-700): the page Mises à jour says them.
#[tauri::command]
pub fn plugins_auto_failed(core: CoreState) -> Vec<crate::plugins::auto::AutoFailed> {
    core.plugins_auto_failed()
}

/// The user agrees to the commands a plugin runs on facts, as they are now, or takes the
/// agreement back (`on`: false), which stops them (PLG-5). Gives the plugin as it is now.
#[tauri::command]
pub fn plugin_approve_commands(
    core: CoreState,
    id: String,
    on: bool,
) -> Result<crate::plugins::PluginView, String> {
    core.plugins
        .approve_commands(&id, on)
        .map_err(|e| e.to_string())?;
    plugin_view(&core, &id)
}

/// Where the `claude` of a path of the settings is (empty: the one found by itself), the
/// distribution of the settings (`wsl_distro`) for one of WSL: the line under the field.
#[tauri::command(async)]
pub fn claude_locate(path: String, wsl_distro: String) -> crate::engine::Located {
    // Asked by the user: what was not found is looked for again (maybe just installed).
    crate::wsl::forget(false);
    crate::engine::Located::of(crate::engine::default().locate(&path, &wsl_distro))
}

/// Where the Claude Code of the accounts of Claude Code runs (ESC-710), as found already (nothing
/// is looked for again): in WSL for one of them, where Escouade turns its sandbox on for a fenced
/// agent, and on the system for one of them. « Ses fichiers » says so.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeSides {
    wsl: bool,
    native: bool,
}

/// Whether the Windows barrier of « Projet privé » holds for the project `id`, harness by harness (WB-6): « Ses
/// fichiers » says « Barrière » only when the core says so.
#[tauri::command(async)]
pub fn barrier_status(
    core: CoreState,
    id: String,
) -> Result<crate::barrierview::BarrierStatus, String> {
    core.barrier_status(&id).map_err(|e| e.to_string())
}

/// « Prendre la propriété » (ESC-82): the folder `path` that « Ses fichiers » of the project `id` says is the
/// Administrators group's becomes the user's, its top only. The window asks the user's consent first.
#[tauri::command(async)]
pub async fn barrier_take_ownership(core: CoreState<'_>, id: String, path: String) -> Res<()> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.barrier_take_ownership(&id, &path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command(async)]
pub fn claude_sides(core: CoreState) -> ClaudeSides {
    let settings = core.settings.read().clone();
    let principal = crate::accounts::principal_of(crate::model::EngineId::CLAUDE);
    let programs: Vec<crate::engine::Program> = settings
        .accounts
        .iter()
        .filter(|a| a.engine == crate::model::EngineId::CLAUDE)
        .chain(std::iter::once(&principal))
        .filter_map(|a| crate::accounts::program(a, &settings))
        .collect();
    ClaudeSides {
        wsl: programs.iter().any(|p| p.wsl().is_some()),
        native: programs.is_empty() || programs.iter().any(|p| p.wsl().is_none()),
    }
}

/// « Réparer la barrière » (WB-5): the inheritance of the Windows barrier's rules posed again on the whole of each
/// refused folder, its progress said by `UiEvent::BarrierRepair`; what was moved into one takes its rule again.
#[tauri::command(async)]
pub async fn barrier_repair(core: CoreState<'_>) -> Res<crate::fencerun::BarrierRepaired> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.barrier_repair())
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Whether Claude Code is found, as the start tells it (`claude_found`, `claude_path_found` of
/// `InitialState`): asked again once its path is saved.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeFound {
    claude_found: bool,
    claude_path_found: bool,
    engines_found: Vec<crate::model::EngineId>,
}

#[tauri::command(async)]
pub fn claude_found(core: CoreState) -> ClaudeFound {
    // Asked once a path is saved: every `claude` of WSL is looked for again (installed, removed),
    // and the PATH of today read (ESC-186: « Chercher à nouveau »).
    crate::wsl::forget(true);
    crate::syspath::refresh();
    let settings = core.settings.read().clone();
    ClaudeFound {
        claude_found: core.claude_found(),
        engines_found: core.engines_found(),
        claude_path_found: crate::engine::default()
            .locate(&settings.claude_path, &settings.wsl_distro)
            .is_some(),
    }
}

// ---------- Claude accounts ----------

/// The items of the folder of the Principal of `engine` (Claude Code's by default) a new account
/// of it may share (those it has).
#[tauri::command(async)]
pub fn account_shareable(core: CoreState, engine: Option<EngineId>) -> Vec<String> {
    core.shareable(engine.unwrap_or(EngineId::CLAUDE))
}

/// « Créer et se connecter »: a new account of `engine` (Claude Code by default), its folder made
/// and the items `share` of its Principal's linked or copied into it (`mode`), saved last in the
/// settings.
#[tauri::command(async)]
pub fn account_create(
    core: CoreState,
    name: String,
    share: Vec<String>,
    mode: ShareMode,
    engine: Option<EngineId>,
) -> Res<ClaudeAccount> {
    let engine = engine.unwrap_or(EngineId::CLAUDE);
    let r = core
        .create_account(engine, &name, &share, mode)
        .map_err(err);
    counted(&core, Event::AccountCreated, r)
}

/// « Le compte de la machine » of `engine` added (its Principal, ESC-128).
#[tauri::command(async)]
pub fn account_add_machine(core: CoreState, engine: EngineId) -> Res<ClaudeAccount> {
    let r = core.add_machine_account(engine).map_err(err);
    counted(&core, Event::AccountCreated, r)
}

/// What « Ajouter un compte… » says of the machine's account of `engine`.
#[tauri::command]
pub async fn account_machine(core: CoreState<'_>, engine: EngineId) -> Res<MachineAccount> {
    Ok(core.machine_account(engine).await)
}

/// The account's name, `claude` and « Actif »; the accounts as they then are.
#[tauri::command(async)]
pub fn account_update(core: CoreState, account: ClaudeAccount) -> Res<Vec<ClaudeAccount>> {
    core.update_claude_account(account).map_err(err)
}

/// The accounts in the order of `ids`, as they then are.
#[tauri::command(async)]
pub fn account_reorder(core: CoreState, ids: Vec<String>) -> Res<Vec<ClaudeAccount>> {
    core.reorder_claude_accounts(&ids).map_err(err)
}

/// « Ordre des harness » set to `order`; the order as it then is.
#[tauri::command(async)]
pub fn engine_order_set(core: CoreState, order: Vec<EngineId>) -> Res<Vec<EngineId>> {
    core.set_engine_order(&order).map_err(err)
}

/// `model` of `engine` marked as a favorite (or no longer); the favorites as they then are.
#[tauri::command(async)]
pub fn favorite_model_set(
    core: CoreState,
    engine: EngineId,
    model: String,
    favorite: bool,
) -> Res<std::collections::BTreeMap<EngineId, Vec<String>>> {
    core.set_favorite_model(engine, &model, favorite)
        .map_err(err)
}

/// An account removed: the accounts as they then are, and what of its folder and its sign-in
/// could not be deleted.
#[derive(Serialize)]
pub struct AccountRemoved {
    accounts: Vec<ClaudeAccount>,
    problems: Vec<String>,
}

/// The account removed; with `purge`, a Claude Code account's own folder to the Trash and its
/// keychain entry deleted too (`accounts::purge_folder`), else they stay on the disk. Served at a
/// distance too (the browser client, the phone, `escouade-server`): a client that does not send
/// `purge` (one of before ESC-79) deletes nothing; on a server without a desktop, what of the
/// purge could not be done comes back in `problems`.
#[tauri::command(async)]
pub fn account_remove(core: CoreState, id: String, purge: Option<bool>) -> Res<AccountRemoved> {
    let purge = purge.unwrap_or(false);
    let gone = core
        .settings
        .read()
        .accounts
        .iter()
        .find(|a| a.id == id)
        .cloned();
    let accounts = core.remove_claude_account(&id).map_err(err)?;
    let problems = match gone.filter(|_| purge) {
        Some(a) => crate::accounts::purge_folder(
            &a,
            &core.data.accounts_of(EngineId::CLAUDE),
            crate::fsedit::to_trash,
            crate::accounts::forget_keychain_entry,
        ),
        None => Vec::new(),
    };
    Ok(AccountRemoved { accounts, problems })
}

/// The menu of the models of the account `id` opened (ESC-186): read again when none were, or a
/// day ago (`Core::refresh_account_models`), in the background; the window is told by an event.
#[tauri::command]
pub fn account_models_refresh(core: CoreState, id: String) {
    let core = core.inner().clone();
    tauri::async_runtime::spawn(async move { core.refresh_account_models(&id).await });
}

/// Whether the account is signed in, with which email, and its folder.
#[tauri::command]
pub async fn account_status(core: CoreState<'_>, id: String) -> Res<AccountStatus> {
    core.claude_account_status(&id).await.map_err(err)
}

/// « Clé d’API » of a Cursor account (ESC-43): kept in the system keychain, its status as it then
/// is. Never logged.
#[tauri::command]
pub async fn account_key(core: CoreState<'_>, id: String, key: String) -> Res<AccountStatus> {
    core.set_account_key(&id, &key).await.map_err(err)
}

/// « Se connecter… »: the account's `claude` in an interactive terminal (written to, resized and
/// killed as the others: `term_write`, `term_resize`, `term_kill`).
#[tauri::command(async)]
pub fn account_login(
    core: CoreState,
    id: String,
    cols: u16,
    rows: u16,
    output: TermChannel,
) -> Res<TermInfo> {
    core.claude_login(&id, (cols, rows), crate::termlog::feed(output.sink()))
        .map_err(err)
}

/// « Ne pas garder chaud » (ESC-981): the agent's cache is never warmed up, or again as the settings say.
#[tauri::command]
pub async fn set_agent_no_warm(core: CoreState<'_>, id: String, no_warm: bool) -> Res<()> {
    core.set_agent_no_warm(&id, no_warm).map_err(err)
}

/// « Vue Claude Code »: the agent runs in Claude Code's own interface, or in Escouade's view.
#[tauri::command]
pub async fn set_agent_view(core: CoreState<'_>, id: String, terminal: bool) -> Res<()> {
    core.set_agent_view(&id, terminal).await.map_err(err)?;
    if terminal {
        core.telemetry.track(Event::ClaudeCodeView);
    }
    Ok(())
}

/// The agent's Claude Code interface, in an interactive terminal (written to, resized and killed
/// as the others: `term_write`, `term_resize`, `term_kill`). `manual`: the user asked for it
/// (« Relancer »), as opposed to the window opening the view: an automatic start is refused once
/// the interface stopped as soon as it started twice in a row.
#[tauri::command]
pub async fn agent_terminal(
    core: CoreState<'_>,
    id: String,
    cols: u16,
    rows: u16,
    manual: Option<bool>,
    output: TermChannel,
) -> Res<TermInfo> {
    core.open_agent_terminal_to(&id, (cols, rows), manual.unwrap_or(false), output.sink())
        .await
        .map_err(err)
}

/// Whether the agent's interface asks the question about the trust of its folder (Codex, Copilot
/// CLI), which the user answers in its terminal.
#[tauri::command(async)]
pub fn tui_asks_trust(core: CoreState, id: String) -> Res<bool> {
    core.tui_asks_trust(&id).map_err(err)
}

/// An image pasted in the agent's Claude Code interface, written to a file: the path to type there.
#[tauri::command(async)]
pub fn paste_image(core: CoreState, id: String, media_type: String, data: String) -> Res<String> {
    core.paste_image(&id, &media_type, &data).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    exists: bool,
    is_repo: bool,
    branch: String,
    dirty: u32,
    name: String,
    /// Its repositories, when it holds several (ESC-169); empty otherwise.
    repos: Vec<String>,
    /// Those of `repos` without any commit: no worktree can start from them.
    repos_without_commit: Vec<String>,
    /// The project closed in this folder, whose history adding a project there gives back.
    history: Option<ClosedProjectInfo>,
}

/// Always `Ok`: an async command that borrows the state must return a `Result`. `history_id`: the
/// closed project of this folder the window means to bring back, if it has several.
#[tauri::command]
pub async fn inspect_folder(
    core: CoreState<'_>,
    path: String,
    history_id: Option<String>,
) -> Res<FolderInfo> {
    let p = std::path::Path::new(path.trim());
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if !p.is_dir() {
        return Ok(FolderInfo {
            exists: false,
            is_repo: false,
            branch: String::new(),
            dirty: 0,
            name,
            history: None,
            repos: Vec::new(),
            repos_without_commit: Vec::new(),
        });
    }
    let path = path.trim().to_string();
    // At once, not one after the other (ESC-687): on a loaded machine each git takes seconds to
    // start, and the window waits for all of them before it says what the folder is.
    let worktrees = crate::paths::worktrees_root(&path, "");
    let (history, repos, root, st) = tokio::join!(
        core.closed_project_info_for(&path, history_id.as_deref()),
        crate::repos::detect(p, &worktrees),
        crate::git::repo_root(&path),
        crate::git::status(&path),
    );
    if !repos.is_empty() {
        // A repository git failed to read is said, never counted as one without a commit.
        let commits = futures_util::future::join_all(repos.iter().map(|r| {
            let dir = crate::repos::join(&path, r);
            async move { crate::git::has_commit(&dir).await }
        }))
        .await;
        let mut repos_without_commit = Vec::new();
        for (r, has) in repos.iter().zip(commits) {
            if !has.map_err(err)? {
                repos_without_commit.push(r.clone());
            }
        }
        return Ok(FolderInfo {
            exists: true,
            is_repo: true,
            branch: String::new(),
            dirty: 0,
            name,
            history,
            repos,
            repos_without_commit,
        });
    }
    // Git failed to read it: said, not shown as a folder without git, nor as a clean repository.
    Ok(match root.map_err(err)? {
        Some(_) => {
            let st = st.map_err(err)?;
            FolderInfo {
                exists: true,
                is_repo: true,
                branch: st.branch,
                dirty: st.entries.len() as u32,
                name,
                history,
                repos: Vec::new(),
                repos_without_commit: Vec::new(),
            }
        }
        None => FolderInfo {
            exists: true,
            is_repo: false,
            branch: String::new(),
            dirty: 0,
            name,
            history,
            repos: Vec::new(),
            repos_without_commit: Vec::new(),
        },
    })
}

/// What the new project's assistant checks in a folder before its settings are taken: whether its
/// tickets can start there (a commit to start from, the target branch), the folders its commands
/// run in, where its worktrees would go.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    /// The folder is a repository with a commit: worktrees, so tickets, can start from it.
    has_commit: bool,
    /// Its local branches, the checked-out one first.
    branches: Vec<String>,
    /// Those of `dirs` (relative to the folder) that are no folder there.
    missing_dirs: Vec<String>,
    /// The worktrees folder `worktree_dir` would be one git tracks files in: none can go there.
    worktrees_tracked: bool,
}

/// Always `Ok`: an async command that borrows the state must return a `Result`.
#[tauri::command]
pub async fn inspect_setup(
    _core: CoreState<'_>,
    path: String,
    worktree_dir: String,
    dirs: Vec<String>,
) -> Res<SetupInfo> {
    let path = path.trim().to_string();
    let missing_dirs: Vec<String> = dirs
        .iter()
        .filter(|d| !std::path::Path::new(&path).join(d.trim()).is_dir())
        .cloned()
        .collect();
    // Of several repositories (ESC-169): tickets start once one of them has a commit; the branches
    // offered are those of the first that has one.
    let repos = crate::repos::detect(
        std::path::Path::new(&path),
        &crate::paths::worktrees_root(&path, &worktree_dir),
    )
    .await;
    if !repos.is_empty() {
        // One that git failed to read, and none with a commit: the error, not « no commit ».
        let mut unread = None;
        for r in &repos {
            let dir = crate::repos::join(&path, r);
            match crate::git::has_commit(&dir).await {
                Ok(true) => {
                    return Ok(SetupInfo {
                        has_commit: true,
                        branches: crate::git::branches(&dir).await.map_err(err)?,
                        missing_dirs,
                        worktrees_tracked: false,
                    });
                }
                Ok(false) => {}
                Err(e) => unread = unread.or(Some(e)),
            }
        }
        if let Some(e) = unread {
            return Err(err(e));
        }
        return Ok(SetupInfo {
            has_commit: false,
            branches: Vec::new(),
            missing_dirs,
            worktrees_tracked: false,
        });
    }
    // Git failed to read it: the error, never « no commit » (ESC-687), which would offer to make
    // one in a repository that has some. The questions at once: each git is slow to start on a
    // loaded machine.
    if crate::git::repo_root(&path).await.map_err(err)?.is_none() {
        return Ok(SetupInfo {
            has_commit: false,
            branches: Vec::new(),
            missing_dirs,
            worktrees_tracked: false,
        });
    }
    let root = crate::paths::worktrees_root(&path, &worktree_dir);
    let (has_commit, branches, worktrees_tracked) = tokio::join!(
        crate::git::has_commit(&path),
        crate::git::branches(&path),
        crate::git::worktrees_in_tracked_folder(&path, &root),
    );
    let has_commit = has_commit.map_err(err)?;
    Ok(SetupInfo {
        has_commit,
        // A new repository has no branch to list yet.
        branches: if has_commit {
            branches.map_err(err)?
        } else {
            branches.unwrap_or_default()
        },
        missing_dirs,
        worktrees_tracked,
    })
}

/// « Faire un premier commit »: the folder made a repository if need be, with an empty first commit.
#[tauri::command]
pub async fn first_commit(_core: CoreState<'_>, path: String) -> Res<()> {
    crate::git::first_commit(path.trim()).await.map_err(err)
}

/// `restore`: the history of a project closed in this folder comes back with it (the default);
/// false starts a project of its own, the history staying among the closed projects.
/// `history_id`: which of the folder's histories comes back, when it has several (else the latest
/// closed).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_project(
    core: CoreState<'_>,
    path: String,
    name: String,
    color: String,
    worktree_per_agent: bool,
    first_agent: Option<String>,
    restore: Option<bool>,
    history_id: Option<String>,
) -> Res<Project> {
    let r = core
        .add_project(
            &path,
            &name,
            &color,
            worktree_per_agent,
            first_agent,
            restore.unwrap_or(true),
            history_id,
        )
        .await
        .map_err(err);
    project_added(&core, r)
}

/// « Rechercher à nouveau » (ESC-169): the project's repositories looked for again; the project.
#[tauri::command]
pub async fn refresh_repos(core: CoreState<'_>, id: String) -> Res<Project> {
    core.refresh_repos(&id, false).await.map_err(err)?;
    core.project(&id).map_err(err)
}

/// The workflows of the project (ESC-192): the last reading, read again if a file it read changed.
#[tauri::command]
pub async fn get_workflows(core: CoreState<'_>, id: String) -> Res<crate::workflow::Scan> {
    core.refresh_workflows(&id, false).await.map_err(err)
}

/// Where each agent of the project is in its workflows, and where it has been (ESC-193).
#[tauri::command]
pub fn get_workflow_tracks(core: CoreState, id: String) -> Vec<crate::workflow_track::TrackView> {
    core.workflow_tracks(&id)
}

/// « Relire » the project's workflows (ESC-192).
#[tauri::command]
pub async fn refresh_workflows(core: CoreState<'_>, id: String) -> Res<crate::workflow::Scan> {
    core.refresh_workflows(&id, true).await.map_err(err)
}

/// What « Affiner… » will do, said before (ESC-196): the model, the account, the cost estimated.
#[tauri::command]
pub async fn workflow_refine_plan(
    core: CoreState<'_>,
    id: String,
) -> Res<crate::workflowrefine::RefinePlan> {
    core.workflow_refine_plan(&id).await.map_err(err)
}

/// « Affiner… »: a short agent refines the project's workflows, the rules check what it says
/// (ESC-196).
#[tauri::command]
pub async fn refine_workflows(
    core: CoreState<'_>,
    id: String,
) -> Res<crate::workflowrefine::Outcome> {
    core.refine_workflows(&id).await.map_err(err)
}

/// The project's workflows as the user corrected them (ESC-195): what follows the agents reads.
#[tauri::command]
pub async fn effective_workflows(
    core: CoreState<'_>,
    id: String,
) -> Res<Vec<crate::workflow::Workflow>> {
    let scan = core.refresh_workflows(&id, false).await.map_err(err)?;
    let fixes = core.project(&id).map_err(err)?.workflow_fixes;
    Ok(crate::workflowfix::effective(&scan.workflows, &fixes))
}

/// « Retirer du dépôt » (ESC-195): the file of a workflow this machine does not read goes.
#[tauri::command]
pub async fn remove_workflow_file(
    core: CoreState<'_>,
    id: String,
    workflow: String,
) -> Res<crate::workflow::Scan> {
    core.remove_workflow_file(&id, &workflow).await.map_err(err)
}

/// « Supprimer » a workflow (`removed`: its file goes, never written again), « Laisser supprimé »
/// one proposed again, or « Rétablir » it (ESC-309).
#[tauri::command]
pub async fn set_workflow_removed(
    core: CoreState<'_>,
    id: String,
    workflow: String,
    removed: bool,
) -> Res<crate::workflow::Scan> {
    core.set_workflow_removed(&id, &workflow, removed)
        .await
        .map_err(err)
}

/// « Oublier » a repository gone from the project's folder (ESC-169).
#[tauri::command(async)]
pub fn forget_repo(core: CoreState, id: String, repo: String) -> Res<Project> {
    core.forget_repo(&id, &repo).map_err(err)
}

/// « Choisir une image… » (`path`) or « Retirer » (None) of the project's logo (ESC-167).
#[tauri::command(async)]
pub fn set_project_logo(core: CoreState, id: String, path: Option<String>) -> Res<Project> {
    core.set_project_logo(&id, path.as_deref()).map_err(err)
}

/// The project's logo from an image's bytes, raw (ESC-538): on a server, the image chosen on this computer is sent,
/// never its path. Headers: `x-project`, `x-name` (the file's name, for what is said).
#[tauri::command(async)]
pub fn set_project_logo_bytes(core: CoreState, request: crate::remoteapi::Body) -> Res<Project> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets d’un logo viennent bruts, pas en JSON.",
            "The bytes of a logo come raw, not as JSON."
        ));
    };
    let Some(id) = header(&request, "x-project") else {
        return Err(tr!("Projet non dit.", "No project said."));
    };
    let name = header(&request, "x-name").unwrap_or_else(|| "logo".into());
    core.set_project_logo_bytes(&id, &name, bytes.to_vec())
        .map_err(err)
}

/// « Recherche par le sens » (ESC-254): the vectors' model, whether it is downloaded.
#[tauri::command(async)]
pub fn vectors_model(core: CoreState) -> crate::vectors::wiring::VectorsModelInfo {
    core.vectors_model_info()
}

/// Downloads the vectors' model (its progress in `UiEvent::VectorsDownload`); « Annuler » ends it with what came kept.
#[tauri::command]
pub async fn vectors_model_download(
    core: CoreState<'_>,
) -> Res<crate::vectors::wiring::VectorsModelInfo> {
    core.vectors_model_download().await.map_err(err)
}

#[tauri::command]
pub fn vectors_model_cancel(core: CoreState) {
    core.vectors_model_cancel();
}

#[tauri::command(async)]
pub fn vectors_model_delete(core: CoreState) -> Res<crate::vectors::wiring::VectorsModelInfo> {
    core.vectors_model_delete().map_err(err)
}

/// The project's logo for its tile, as a `data:` URL; null when it has none.
#[tauri::command(async)]
pub fn project_logo(core: CoreState, id: String) -> Option<String> {
    core.project_logo(&id)
}

/// « Un dossier du serveur » (ESC-538): a folder of the core's machine listed for « Nouveau projet », its folders only
/// (repository and branch, project already), the room left on its disk; without a path, where the browser opens.
#[tauri::command]
pub async fn fs_browse(
    core: CoreState<'_>,
    path: Option<String>,
) -> Res<crate::serverfolders::Listing> {
    // The e2e's « home » (a build of development): a folder of the test's, never the user's.
    let test_home = cfg!(debug_assertions)
        .then(|| std::env::var_os("ESCOUADE_BROWSE_HOME").filter(|v| !v.is_empty()))
        .flatten()
        .map(std::path::PathBuf::from);
    let home = test_home
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("/"));
    let projects: Vec<(String, String)> = core
        .projects
        .read()
        .iter()
        .map(|p| (p.path.clone(), p.name.clone()))
        .collect();
    // A phone (or a device no longer known) lists the home and the projects alone (ESC-951); the window and a
    // computer, the whole machine.
    let bounded = crate::remoteapi::current_device().is_some_and(|id| {
        crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone())
            .get(&id)
            .is_none_or(|d| d.scope != crate::remoteapi::Scope::Computer)
    });
    tokio::task::spawn_blocking(move || {
        let at = match path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => std::path::PathBuf::from(p),
            None => crate::serverfolders::start(&home),
        };
        if bounded {
            let roots = crate::serverfolders::roots_of(&home, &projects);
            crate::serverfolders::list_within(&at, &home, &projects, &roots)
        } else {
            crate::serverfolders::list(&at, &home, &projects)
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

// ─── « Envoyer sur un serveur… » (ESC-8) ────────────────────────────────────────────────────────────────────────────
// The computer's side (`send_*`): what the screen says and what leaves, carried by the window to the server's side
// (`receive_*`), a computer's alone, journaled, never an MCP tool's.

/// What the screen says before the send: the address and the branch, the commits not pushed, the tickets by column.
#[tauri::command]
pub async fn send_plan(core: CoreState<'_>, project_id: String) -> Res<crate::sendproject::Plan> {
    core.send_plan(&project_id).await.map_err(err)
}

/// « Pousser d'abord »: the branch checked out pushed to its remote.
#[tauri::command]
pub async fn send_push(core: CoreState<'_>, project_id: String) -> Res<String> {
    core.send_push(&project_id).await.map_err(err)
}

/// The Kanban as it leaves, the columns `parts` alone.
#[tauri::command(async)]
pub fn send_export(
    core: CoreState,
    project_id: String,
    parts: Vec<crate::sendproject::Part>,
) -> Res<crate::sendproject::Export> {
    core.send_export(&project_id, &parts).map_err(err)
}

/// The bytes of a joined file (or image) of a ticket that leaves.
#[tauri::command]
pub async fn send_file(
    core: CoreState<'_>,
    project_id: String,
    ticket_id: String,
    file: String,
) -> Res<tauri::ipc::Response> {
    let core = core.inner().clone();
    let bytes = tokio::task::spawn_blocking(move || core.send_file(&project_id, &ticket_id, &file))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// The repository as a git bundle, for a project without `origin`.
#[tauri::command]
pub async fn send_bundle(core: CoreState<'_>, project_id: String) -> Res<tauri::ipc::Response> {
    let bytes = core.send_bundle(&project_id).await.map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// « Déplacer »: the tickets sent are « Sur {serveur} » here and no longer start.
#[tauri::command(async)]
pub fn send_mark(
    core: CoreState,
    project_id: String,
    ids: Vec<String>,
    server: String,
    name: String,
) -> Res<u32> {
    core.send_mark(&project_id, &ids, &server, &name)
        .map_err(err)
}

/// « Reprendre ici »: a ticket sent with « Déplacer » is this board's again.
#[tauri::command(async)]
pub fn ticket_take_back(core: CoreState, id: String) -> Res<Ticket> {
    core.ticket_take_back(&id).map_err(err)
}

/// « Déjà sur {serveur} », or where the clone goes. A computer's alone, journaled.
#[tauri::command]
pub async fn receive_probe(
    core: CoreState<'_>,
    origin: Option<String>,
    source: String,
    name: String,
) -> Res<crate::receiveproject::Probe> {
    core.receive_probe(origin.as_deref(), &source, &name)
        .await
        .map_err(err)
}

/// The repository cloned on this machine with its own keys (or from a bundle), the project made with the computer's
/// settings; a refusal of access said with the host whose keys to set. A computer's alone, journaled.
#[tauri::command]
pub async fn receive_project(
    core: CoreState<'_>,
    incoming: crate::receiveproject::Incoming,
) -> Res<crate::receiveproject::Arrived> {
    core.receive_project(incoming, &test_clone_config())
        .await
        .map_err(err)
}

/// A git bundle of a computer's repository, its raw bytes: its handle. A computer's alone, journaled.
#[tauri::command(async)]
pub fn receive_bundle(core: CoreState, request: crate::remoteapi::Body) -> Res<String> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Le bundle vient brut, pas en JSON.",
            "The bundle comes raw, not as JSON."
        ));
    };
    core.receive_bundle(bytes).map_err(err)
}

/// The tickets of a computer's Kanban made here, as the user's own. A computer's alone, journaled.
#[tauri::command(async)]
pub fn receive_board(
    core: CoreState,
    project_id: String,
    tickets: Vec<crate::sendproject::SentTicket>,
    identity: crate::sendproject::Identity,
) -> Res<crate::receiveproject::BoardArrived> {
    core.receive_board(&project_id, tickets, identity)
        .map_err(err)
}

/// A joined file of a ticket that arrived, its raw bytes (`x-ticket`, `x-file`). A computer's alone, journaled.
#[tauri::command(async)]
pub fn receive_file(core: CoreState, request: crate::remoteapi::Body) -> Res<()> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Le fichier vient brut, pas en JSON.",
            "The file comes raw, not as JSON."
        ));
    };
    let ticket = request.header("x-ticket").unwrap_or_default().to_string();
    let file = request.header("x-file").unwrap_or_default().to_string();
    core.receive_file(&ticket, &file, bytes).map_err(err)
}

/// « Cloner un dépôt » (ESC-538): `url` (https or ssh) cloned into `parent/folder` on the core's machine; the folder.
#[tauri::command]
pub async fn clone_repo(url: String, parent: String, folder: String) -> Res<String> {
    crate::serverfolders::clone(&url, std::path::Path::new(parent.trim()), &folder, &[])
        .await
        .map_err(err)
}

/// « Cloner un dépôt » followed (MO-10, ESC-574): `url` cloned into `parent/folder` on the core's machine in the
/// background, each of its steps on `progress` (the share, the bytes, git's line), then the project `project` made of
/// it. The clone as it starts; a refused address or folder at once. A client that went away reads it in `clone_jobs`.
#[tauri::command]
pub async fn clone_start(
    core: CoreState<'_>,
    url: String,
    parent: String,
    folder: String,
    project: Option<crate::clones::ProjectOfClone>,
    progress: Channel<crate::clones::CloneJob>,
) -> Res<crate::clones::CloneJob> {
    core.start_clone(
        &url,
        &parent,
        &folder,
        project,
        test_clone_config(),
        move |j| {
            // A client gone: the clone goes on, kept for `clone_jobs`.
            let _ = progress.send(j.clone());
        },
    )
    .map_err(err)
}

/// The e2e's `-c` of git for a clone (a build of development): `insteadOf` toward a repository of the test's, so that an
/// https address of no network is cloned from a folder; never in a release.
pub(crate) fn test_clone_config() -> Vec<String> {
    if !cfg!(debug_assertions) {
        return Vec::new();
    }
    std::env::var("ESCOUADE_CLONE_CONFIG")
        .ok()
        .map(|v| {
            v.lines()
                .map(str::trim)
                .filter(|l| l.starts_with("url.") && l.contains(".insteadOf="))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// « Un dossier du serveur › Créer le projet ici » from a phone (MO-10): the folder `path` of the core's machine made a
/// project, a worktree for each agent, its history brought back when it had one. Narrower than `create_project`, a
/// computer's (no first agent, no history chosen).
#[tauri::command]
pub async fn folder_project(
    core: CoreState<'_>,
    path: String,
    name: String,
    color: String,
) -> Res<Project> {
    let name = match name.trim() {
        "" => std::path::Path::new(path.trim().trim_end_matches(['/', '\\']))
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        n => n.to_string(),
    };
    let r = core
        .add_project(&path, &name, &color, true, None, true, None)
        .await
        .map_err(err);
    project_added(&core, r)
}

/// The clones followed, the latest first: where each stands, ready (and its project) or why it failed.
#[tauri::command(async)]
pub fn clone_jobs(core: CoreState) -> Res<Vec<crate::clones::CloneJob>> {
    Ok(core.clone_jobs())
}

/// What the project does by habit for a new agent made from the phone (MO-10): its harness, model and effort, worktree,
/// permission mode (never Bypass), and why none is made from the phone when it is so.
#[tauri::command(async)]
pub fn agent_habits(core: CoreState, project_id: String) -> Res<crate::phonecreate::AgentHabits> {
    core.agent_habits(&project_id).map_err(err)
}

/// « Lancer l'agent » from the phone (MO-10): an agent of `project_id`, never in Bypass, in its conversation, and its
/// first message with its files.
#[tauri::command]
pub async fn agent_launch(
    core: CoreState<'_>,
    project_id: String,
    text: String,
    attachments: Vec<Attachment>,
    isolated: Option<bool>,
    mode: Option<String>,
) -> Res<AgentView> {
    let agent = core
        .launch_from_phone(&project_id, &text, attachments, isolated, mode)
        .await
        .map_err(err)?;
    core.telemetry.track(Event::AgentCreated {
        worktree: agent.meta.worktree.is_some() || agent.meta.worktree_pending,
    });
    core.telemetry.track(Event::MessageSent);
    Ok(agent)
}

/// The image of `path` as a logo would be taken, as a `data:` URL: the preview of a logo chosen
/// before it is saved, or why it would be refused.
#[tauri::command(async)]
pub fn read_logo(path: String) -> Res<String> {
    crate::projectlogo::read_in(crate::i18n::ui(), std::path::Path::new(path.trim()))
        .map(|l| crate::projectlogo::data_url(l.media_type, &l.bytes))
        .map_err(err)
}

/// How many certificates the `.pem` file of « Autorités de certification supplémentaires »
/// holds, or why it would not be read (`crate::tls`).
#[tauri::command(async)]
pub fn check_authorities(path: String) -> Res<usize> {
    crate::tls::read_authorities(path.trim())
        .map(|c| c.len())
        .map_err(err)
}

#[tauri::command(async)]
pub fn update_project(core: CoreState, project: Project) -> Res<()> {
    let remote_was_on = core.project(&project.id).is_ok_and(|p| p.remote_control);
    let remote_on = project.remote_control;
    core.update_project(project).map_err(err)?;
    if remote_on && !remote_was_on {
        core.telemetry
            .track(Event::RemoteControlEnabled { from: "project" });
    }
    Ok(())
}

/// « Faire confiance aux réglages d’agent du dépôt » (ESC-933), on or off: the settings the project's repository gives
/// its agents' harnesses, and the mode and harness of its `.escouade.yml`.
/// Given with the `fingerprint` of what the window showed (ESC-945): refused when the settings changed since.
#[tauri::command(async)]
pub fn project_repo_trust(
    core: CoreState,
    project_id: String,
    trusted: bool,
    fingerprint: Option<String>,
) -> Res<Project> {
    core.trust_repo_seen(&project_id, trusted, fingerprint.as_deref())
        .map_err(err)
}

/// « Plus tard » on the band that asks for that trust (ESC-933).
#[tauri::command(async)]
pub fn project_repo_band_dismiss(core: CoreState, project_id: String) -> Res<Project> {
    core.dismiss_repo_band(&project_id).map_err(err)
}

/// « Faire confiance à ces commandes »: those of the project's `.escouade.yml` the user read.
#[tauri::command(async)]
pub fn shared_trust(core: CoreState, project_id: String, hash: String) -> Res<Project> {
    core.trust_shared(&project_id, &hash).map_err(err)
}

/// « Exporter vers .escouade.yml » (`keys` none), or « Écrire dans .escouade.yml » of the keys
/// kept on this machine.
#[tauri::command(async)]
pub fn shared_write(
    core: CoreState,
    project_id: String,
    keys: Option<Vec<String>>,
) -> Res<Project> {
    core.write_shared(&project_id, keys).map_err(err)
}

/// « Reprendre la valeur du fichier »: a key kept on this machine follows the file again.
#[tauri::command(async)]
pub fn shared_unkeep(core: CoreState, project_id: String, key: String) -> Res<Project> {
    core.unkeep_shared(&project_id, &key).map_err(err)
}

/// « Parties du projet » (ESC-658): this device's choice for a part of the project (`on` none: « Reprendre le défaut »,
/// the repository's or on). Refused when its team imposes it.
#[tauri::command(async)]
pub fn project_set_part(
    core: CoreState,
    project_id: String,
    part: crate::parts::Part,
    on: Option<bool>,
) -> Res<Project> {
    core.set_project_part(&project_id, part, on).map_err(err)
}

/// The settings the `.escouade.yml` of a folder gives a new project (the assistant's start).
#[tauri::command(async)]
pub fn shared_preview(path: String) -> Option<Project> {
    crate::projectfile::preview(&path)
}

#[tauri::command(async)]
pub fn reorder_projects(core: CoreState, ids: Vec<String>) {
    core.reorder_projects(&ids);
}

/// A folder of agents; with `agent_id`, it takes that agent's place and holds it.
#[tauri::command(async)]
pub fn agent_folder_create(
    core: CoreState,
    project_id: String,
    agent_id: Option<String>,
) -> Res<AgentFolder> {
    let agents: Vec<String> = agent_id.iter().cloned().collect();
    core.folder_create(&project_id, None, &agents, None, agent_id.as_deref())
        .map_err(err)
}

#[tauri::command(async)]
pub fn agent_folder_rename(
    core: CoreState,
    project_id: String,
    folder_id: String,
    name: String,
) -> Res<()> {
    core.folder_rename(&project_id, &folder_id, &name)
        .map_err(err)
}

#[tauri::command(async)]
pub fn agent_folder_delete(core: CoreState, project_id: String, folder_id: String) -> Res<()> {
    core.folder_delete(&project_id, &folder_id).map_err(err)
}

#[tauri::command(async)]
pub fn agent_folder_principal(
    core: CoreState,
    project_id: String,
    folder_id: String,
    agent_id: Option<String>,
) -> Res<()> {
    core.folder_principal(&project_id, &folder_id, agent_id.as_deref())
        .map_err(err)
}

#[tauri::command(async)]
pub fn agent_folder_fold(
    core: CoreState,
    project_id: String,
    folder_id: String,
    folded: bool,
) -> Res<()> {
    core.folder_fold(&project_id, &folder_id, folded)
        .map_err(err)
}

#[tauri::command(async)]
pub fn agent_folder_move(
    core: CoreState,
    project_id: String,
    item_id: String,
    folder_id: Option<String>,
    index: Option<usize>,
) -> Res<()> {
    core.item_move(&project_id, &item_id, folder_id.as_deref(), index)
        .map_err(err)
}

/// `erase`: its history goes too; by default it is kept (`closed_projects`).
#[tauri::command]
pub async fn remove_project(core: CoreState<'_>, id: String, erase: Option<bool>) -> Res<()> {
    core.remove_project(&id, erase.unwrap_or(false))
        .await
        .map_err(err)
}

/// The projects closed with their history kept, the latest closed first.
#[tauri::command(async)]
pub fn closed_projects(core: CoreState) -> Vec<ClosedProjectInfo> {
    core.closed_projects()
}

/// « Effacer l'historique » of a closed project (the file of an unreadable one alone), away from
/// the async workers: it reads the history and removes its logs.
#[tauri::command]
pub async fn erase_closed_project(core: CoreState<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    tokio::task::spawn_blocking(move || core.erase_closed_project(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command]
/// `isolated`: in a worktree of its own or not, whatever « Un worktree par agent » says (« Nouvel
/// agent dans un worktree », « sans worktree »).
pub async fn create_agent(
    core: CoreState<'_>,
    project_id: String,
    model: Option<String>,
    engine: Option<crate::model::EngineId>,
    isolated: Option<bool>,
    // « Nouvel agent depuis une autre branche… » (ESC-160): its worktree starts from it.
    base: Option<String>,
) -> Res<AgentView> {
    let agent = core
        .create_agent_with(
            &project_id,
            AgentOptions {
                model,
                engine,
                isolated,
                base: base.filter(|b| !b.trim().is_empty()),
                select: true,
                ..Default::default()
            },
        )
        .await
        .map_err(err)?;
    core.telemetry.track(Event::AgentCreated {
        // Made at its first message (ESC-156), it is one all the same.
        worktree: agent.meta.worktree.is_some() || agent.meta.worktree_pending,
    });
    Ok(agent)
}

#[tauri::command]
pub fn warm_agent(core: CoreState, id: String) {
    core.warm(&id);
}

/// « Relancer » (« Outils d'Escouade au prochain démarrage »): the agent's process, at rest,
/// started again on the same session.
#[tauri::command]
pub async fn restart_agent_process(core: CoreState<'_>, id: String) -> Res<()> {
    core.restart_process(&id).await.map_err(err)
}

#[tauri::command(async)]
pub fn get_conversation(core: CoreState, id: String) -> Res<Vec<Value>> {
    // Buffered deltas are already in the snapshot: send them before it, not after.
    core.flush_conv();
    let h = core.agent(&id).map_err(err)?;
    let items = h.lock().conv.items();
    Ok(items)
}

/// A page of an agent's conversation, as a phone reads it (ESC-99, `convpage`): bounded, lightened, the last items
/// before `before` (an index among the items shown) or those that end on the item `until`.
#[tauri::command(async)]
pub fn conversation_page(
    core: CoreState,
    id: String,
    before: Option<usize>,
    until: Option<String>,
    limit: Option<usize>,
) -> Res<crate::convpage::Page> {
    core.flush_conv();
    let h = core.agent(&id).map_err(err)?;
    let page = h
        .lock()
        .conv
        .with_items(|items| crate::convpage::page(items, before, until.as_deref(), limit));
    Ok(page)
}

/// A page of an agent's conversation (ESC-829): the window reads a long one the end first, the rest as the reader goes up.
#[tauri::command(async)]
pub fn get_conversation_page(
    core: CoreState,
    id: String,
    end: Option<usize>,
    until: Option<String>,
) -> Res<crate::convwindow::ConvPage> {
    // Buffered deltas are already in the snapshot: send them before it, not after.
    core.flush_conv();
    let h = core.agent(&id).map_err(err)?;
    let page = h.lock().conv.page(end, until.as_deref());
    Ok(page)
}

/// Searches the conversations (Ctrl+K) away from the window's threads: it reads every log.
#[tauri::command]
pub async fn search_conversations(
    core: CoreState<'_>,
    query: String,
    project_id: Option<String>,
    archived: bool,
) -> Res<crate::convsearch::Found> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.search_conversations(&query, project_id.as_deref(), archived)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Searches the spec and the decisions of a project (Ctrl+K, ESC-845): its `.escouade/spec/` and
/// `.escouade/decisions/` read from its folder, with the Docs space on or off.
#[tauri::command]
pub async fn search_spec_docs(
    core: CoreState<'_>,
    project_id: String,
    query: String,
) -> Res<crate::specsearch::SpecFound> {
    let root = core.project(&project_id).map_err(err)?.path;
    tauri::async_runtime::spawn_blocking(move || {
        crate::specsearch::search(std::path::Path::new(&root), &query)
    })
    .await
    .map_err(|e| e.to_string())
}

/// A message to the agent. `files`: the files joined by their path (`attachfiles`); a window that
/// does not send any (an older one) sends none. `origin` (CAR-1): how it came, as the caller says it (`typed` when
/// none; `car` from the car's native app).
#[tauri::command]
pub async fn send_message(
    core: CoreState<'_>,
    id: String,
    text: String,
    attachments: Vec<Attachment>,
    files: Option<Vec<AttachedFile>>,
    origin: Option<crate::car::Origin>,
) -> Res<()> {
    let files = files.unwrap_or_default();
    // Sent by hand: what the proposals at the right moment notice of it, for the features that are off (F-3).
    core.offer_note_message(&id, &text);
    let r = core
        .send_message_origin(&id, text, attachments, files, origin.unwrap_or_default())
        .await
        .map_err(err);
    counted(&core, Event::MessageSent, r)
}

/// The phone says its user drives, or no longer does (CAR-1, `docs/CAR.md` § 8.1): at each change and every 10
/// minutes; off by itself after 15 minutes without news. In memory alone.
#[tauri::command(async)]
pub fn device_car_state(core: CoreState, driving: bool) -> Res<()> {
    core.car_state_set(driving).map_err(err)
}

/// The car's list of the agents that run (CAR-1, § 5.1): the Overseer first when it is on, then those that wait for
/// the user, then those at work; never a message's text. Refused under `servers.carMode` to `false`.
#[tauri::command(async)]
pub fn car_agents(core: CoreState) -> Res<crate::car::CarAgents> {
    core.car_agents().map_err(err)
}

/// The phone calls an agent, or the Overseer (`overseer`), from the car (CAR-3, `docs/CAR.md` § 8.2 and 8.6): a voice
/// session of the core for this call, its states and its voice in Opus on `channel`, its sound coming up on the same
/// channel (`Frame::Voice`). One call per device: another one hangs this one up. `resume`: the call of this device
/// taken up again on a new channel after a cut. A phone's alone; refused under `servers.carMode` or `voice.dictation`
/// off. `codec`: `opus`, the only one; `origin`: `car`, written by the phone (its value is not trusted: the call is the
/// car's whatever it says).
#[tauri::command(async)]
pub fn car_voice_open(
    core: CoreState,
    channel: crate::remoteapi::NumberedChannel,
    agent: Option<String>,
    overseer: Option<bool>,
    codec: Option<String>,
    resume: Option<String>,
    origin: Option<crate::car::Origin>,
) -> Res<crate::car_voice::Opened> {
    let _ = origin;
    let (Some(device), Some(number)) = (crate::remoteapi::current_device(), channel.number) else {
        return Err(tr!(
            "Seul un téléphone appelle un agent depuis la voiture.",
            "Only a phone calls an agent from the car."
        ));
    };
    if codec.as_deref().is_some_and(|c| c != "opus") {
        return Err(tr!(
            "Le son d’un appel est en Opus.",
            "The sound of a call is Opus."
        ));
    }
    let target = match (overseer, agent) {
        (Some(true), _) => crate::car_voice::Target::Overseer,
        (_, Some(id)) => crate::car_voice::Target::Agent(id),
        _ => return Err(tr!("Qui appeler ?", "Whom to call?")),
    };
    let ch = channel.channel;
    let send: std::sync::Arc<dyn Fn(tauri::ipc::InvokeResponseBody) + Send + Sync> =
        std::sync::Arc::new(move |b| {
            let _ = ch.send(b);
        });
    core.inner()
        .car_voice_open(
            &device,
            crate::car_voice::Ask {
                target,
                number,
                send,
                resume,
            },
        )
        .map_err(err)
}

/// The phone hangs up its call from the car (CAR-3): the one on `channel`, its voice stopped.
#[tauri::command(async)]
pub fn car_voice_close(
    core: CoreState,
    channel: Option<String>,
    origin: Option<crate::car::Origin>,
) -> Res<()> {
    let _ = origin;
    let Some(device) = crate::remoteapi::current_device() else {
        return Err(tr!(
            "Seul un téléphone raccroche un appel de la voiture.",
            "Only a phone hangs up a call from the car."
        ));
    };
    let number = channel
        .as_deref()
        .and_then(|c| c.strip_prefix("__CHANNEL__:"))
        .and_then(|n| n.parse::<u32>().ok());
    core.car_voice_close(&device, number);
    Ok(())
}

/// « Arrêter » under CarPlay (CAR-4): the phone stops the reading of its call, which listens again (or waits for the
/// turn under way). Nothing when it does not speak.
#[tauri::command(async)]
pub fn car_voice_interrupt(
    core: CoreState,
    channel: Option<String>,
    origin: Option<crate::car::Origin>,
) -> Res<()> {
    let _ = origin;
    let Some(device) = crate::remoteapi::current_device() else {
        return Err(tr!(
            "Seul un téléphone interrompt un appel de la voiture.",
            "Only a phone interrupts a call from the car."
        ));
    };
    let number = channel
        .as_deref()
        .and_then(|c| c.strip_prefix("__CHANNEL__:"))
        .and_then(|n| n.parse::<u32>().ok());
    core.car_voice_interrupt(&device, number);
    Ok(())
}

/// « La voix en voiture, sur Travail » (CAR-3, Réglages › Voix of a server space): who hears and who speaks in the calls
/// from the car on this core, the services whose key is kept on it (never a key).
#[tauri::command(async)]
pub fn car_voice_get(core: CoreState) -> crate::car_voice::VoiceView {
    core.car_voice_view()
}

/// Who hears (Whisper on this core, or a service) and who speaks (Piper, or a service) in the calls from the car.
#[tauri::command(async)]
pub fn car_voice_set(
    core: CoreState,
    choice: crate::car_voice::VoiceChoice,
) -> Res<crate::car_voice::VoiceView> {
    core.car_voice_set(choice).map_err(err)
}

/// The key of a voice service kept on this core for the calls from the car (on a server: « Gardée dans un fichier sur
/// Travail »). Never sent back, never in the log, never on the phone.
#[tauri::command(async)]
pub fn car_voice_key_set(
    core: CoreState,
    service: String,
    key: String,
) -> Res<crate::car_voice::VoiceView> {
    core.car_voice_key_set(&service, &key).map_err(err)
}

/// The key of a voice service forgotten on this core.
#[tauri::command(async)]
pub fn car_voice_key_delete(core: CoreState, service: String) -> Res<crate::car_voice::VoiceView> {
    core.car_voice_key_delete(&service).map_err(err)
}

/// A file to copy for `owner` (an agent's id, or `"draft"`): its handle, for its chunks.
#[tauri::command(async)]
pub fn attach_open(core: CoreState, owner: String, name: String, size: u64) -> Res<String> {
    core.attach_open(&owner, &name, size).map_err(err)
}

/// The next bytes of a copy, as they are (`invoke('attach_chunk', bytes, { headers: { 'x-handle':
/// handle } })`: no base64 round trip through JSON).
#[tauri::command(async)]
pub fn attach_chunk(core: CoreState, request: crate::remoteapi::Body) -> Res<()> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets d’une copie viennent bruts, pas en JSON.",
            "The bytes of a copy come raw, not as JSON."
        ));
    };
    let handle = request.header("x-handle").unwrap_or_default();
    core.attach_chunk(handle, bytes).map_err(err)
}

/// The end of a copy: the file, once all its bytes are there.
#[tauri::command(async)]
pub fn attach_finish(core: CoreState, handle: String) -> Res<AttachedFile> {
    core.attach_finish(&handle).map_err(err)
}

/// A copy given up: what was written goes.
#[tauri::command(async)]
pub fn attach_cancel(core: CoreState, handle: String) -> Res<()> {
    core.attach_cancel(&handle);
    Ok(())
}

/// A finished copy removed (its chip removed); never a path out of its owner's folder.
#[tauri::command(async)]
pub fn attach_discard(core: CoreState, owner: String, path: String) -> Res<()> {
    core.attach_discard(&owner, &path).map_err(err)
}

/// A file of the user's own, joined as it is: checked, nothing copied. `id` is the one the window
/// asked `file_origin` the path of, never a path: only a path the host itself read is joined.
#[tauri::command(async)]
pub fn attach_origin(core: CoreState, owner: String, id: String) -> Res<AttachedFile> {
    core.attach_origin(&owner, &id).map_err(err)
}

/// The image on the system's clipboard, as PNG (empty without one), for a paste WebKitGTK leaves
/// without it.
#[tauri::command]
pub async fn clipboard_image(core: CoreState<'_>) -> Res<tauri::ipc::Response> {
    core.host
        .clipboard_image()
        .await
        .map(tauri::ipc::Response::new)
        .map_err(err)
}

#[tauri::command]
pub async fn interrupt(core: CoreState<'_>, id: String) -> Res<()> {
    core.interrupt(&id).await.map_err(err)
}

/// A message to a subagent of the agent `id`, by the agent (`call`: the call that launched it).
#[tauri::command]
pub async fn message_subagent(
    core: CoreState<'_>,
    id: String,
    call: String,
    text: String,
) -> Res<()> {
    core.message_subagent(&id, &call, &text).await.map_err(err)
}

/// « Arrêter » on a subagent of the agent `id`, `call` the call that launched it.
#[tauri::command]
pub async fn stop_subagent(core: CoreState<'_>, id: String, call: String) -> Res<()> {
    core.stop_subagent(&id, &call).await.map_err(err)
}

/// « Arrêter » on a task Claude Code runs in the background for the agent `id` (a command, a
/// monitor, a remote agent, a teammate: a `BgTask` of its plan; or a workflow): `stop_task`.
#[tauri::command]
pub async fn stop_bg_task(core: CoreState<'_>, id: String, task: String) -> Res<()> {
    core.stop_bg_task(&id, &task).await.map_err(err)
}

/// The end of the output of a background task of the agent `id`: 8 KiB at most while it runs (its
/// process's, else its output file's), up to 256 KiB of its output file once it is over.
#[tauri::command]
pub async fn task_output(
    core: CoreState<'_>,
    id: String,
    task: String,
) -> Res<crate::taskout::TaskOutput> {
    core.bg_task_output(&id, &task).await.map_err(err)
}

/// The conversation of a subagent of the agent `id` in the Claude Code view (`call` launched it),
/// read from its transcript: a file read, off the async workers. `cursor` is the one the read
/// before gave: null back when its files did not change since.
#[tauri::command]
pub async fn subagent_transcript(
    core: CoreState<'_>,
    id: String,
    call: String,
    cursor: Option<crate::agent::sidechain::Cursor>,
) -> Res<Option<crate::agent::sidechain::SidechainRead>> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.subagent_transcript(&id, &call, cursor))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command(async)]
pub fn answer_question(core: CoreState, id: String, request_id: String, answers: Value) -> Res<()> {
    core.answer_question(&id, &request_id, answers).map_err(err)
}

#[tauri::command(async)]
pub fn answer_permission(
    core: CoreState,
    id: String,
    request_id: String,
    decision: String,
    message: Option<String>,
) -> Res<()> {
    core.answer_permission(&id, &request_id, &decision, message)
        .map_err(err)
}

#[tauri::command]
pub async fn set_agent_options(
    core: CoreState<'_>,
    id: String,
    model: Option<String>,
    effort: Option<String>,
    mode: Option<String>,
) -> Res<()> {
    core.set_agent_options(&id, model, effort, mode)
        .await
        .map_err(err)
}

/// The Claude account of an agent that has not started (the Composer's chip); empty is
/// « Automatique ».
#[tauri::command]
pub async fn set_agent_account(core: CoreState<'_>, id: String, account: String) -> Res<()> {
    core.set_agent_account(&id, &account).await.map_err(err)
}

/// « Continuer sur <harness> » and « Revenir sur <harness> »: the agent goes on on another harness,
/// by a handover (`handover`).
#[tauri::command]
pub async fn continue_on_engine(
    core: CoreState<'_>,
    agent_id: String,
    engine: EngineId,
) -> Res<()> {
    core.continue_on_engine(&agent_id, engine)
        .await
        .map_err(err)
}

/// « Reprendre sur <compte> »: the agent stopped by the usage limit goes on, with its session, on
/// another account.
#[tauri::command]
pub async fn resume_on_account(core: CoreState<'_>, agent_id: String, account: String) -> Res<()> {
    core.resume_on_account(&agent_id, &account)
        .await
        .map_err(err)
}

/// `/login` typed to the agent (ESC-401): its account was just signed in; it goes on, on it,
/// with its session.
#[tauri::command]
pub async fn agent_signed_in(core: CoreState<'_>, id: String) -> Res<()> {
    core.agent_signed_in(&id).await.map_err(err)
}

/// `/logout` typed to the agent (ESC-401), confirmed: its account signs out by its harness.
#[tauri::command]
pub async fn agent_logout(core: CoreState<'_>, id: String) -> Res<()> {
    core.agent_logout(&id).await.map_err(err)
}

/// « Revenir sur <compte> »: a resume on another account failed; the agent goes back.
#[tauri::command]
pub async fn back_to_previous_account(core: CoreState<'_>, agent_id: String) -> Res<()> {
    core.back_to_previous_account(&agent_id).await.map_err(err)
}

/// Renames the agent, and its own branch after it: why the branch kept its name, when it did.
#[tauri::command]
pub async fn rename_agent(core: CoreState<'_>, id: String, name: String) -> Res<Option<String>> {
    core.rename_agent(&id, &name).await.map_err(err)
}

/// « Lancer le setup (code de …) » of an agent on a fork's PR.
#[tauri::command]
pub async fn run_held_setup(core: CoreState<'_>, id: String) -> Res<()> {
    core.run_held_setup(&id).map_err(err)
}

#[tauri::command]
pub async fn duplicate_agent(core: CoreState<'_>, id: String) -> Res<AgentView> {
    core.duplicate_agent(&id).await.map_err(err)
}

#[tauri::command]
pub async fn archive_agent(core: CoreState<'_>, id: String, archived: bool) -> Res<()> {
    core.archive_agent(&id, archived).await.map_err(err)
}

#[tauri::command]
pub async fn delete_agent(
    core: CoreState<'_>,
    id: String,
    remove_worktree: bool,
) -> Res<Option<String>> {
    core.delete_agent(&id, remove_worktree).await.map_err(err)
}

/// « Refuser » the deletion its maker asked for (`delete_agent`, ESC-511): the agent stays.
#[tauri::command]
pub fn refuse_delete(core: CoreState<'_>, id: String) -> Res<()> {
    core.refuse_delete(&id).map_err(err)
}

/// What deleting the agent's worktree would lose, as git says it in time (« Supprimer l'agent »).
#[tauri::command]
pub async fn delete_loss(core: CoreState<'_>, id: String) -> Res<crate::deleteask::Loss> {
    core.delete_loss(&id, crate::deleteask::LOSS_TIMEOUT)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn merge_agent(
    core: CoreState<'_>,
    id: String,
    squash: bool,
    switch_to_base: bool,
) -> Res<String> {
    let r = core
        .merge_agent(&id, squash, switch_to_base)
        .await
        .map_err(|e| match e.downcast_ref::<NotOnBase>() {
            // The one refusal the frontend turns into a question rather than an error.
            Some(refused) => refused.wire(),
            None => err(e),
        });
    counted(&core, Event::Merged, r)
}

/// What merging the agent would do in each of its repositories (ESC-169).
#[tauri::command]
pub async fn agent_merge_check(
    core: CoreState<'_>,
    id: String,
) -> Res<Vec<crate::multiwt::RepoMerge>> {
    core.agent_merge_check(&id).await.map_err(err)
}

/// « Merger api seul » (ESC-169): the merge of some of the agent's repositories.
#[tauri::command]
pub async fn merge_agent_repos(
    core: CoreState<'_>,
    id: String,
    squash: bool,
    switch_to_base: bool,
    repos: Vec<String>,
) -> Res<String> {
    let r = core
        .merge_agent_repos(&id, squash, switch_to_base, repos)
        .await
        .map_err(|e| match e.downcast_ref::<NotOnBase>() {
            Some(refused) => refused.wire(),
            None => err(e),
        });
    counted(&core, Event::Merged, r)
}

#[tauri::command]
pub async fn get_commands(core: CoreState<'_>, id: String) -> Res<Vec<Value>> {
    let h = core.agent(&id).map_err(err)?;
    let cached = h.lock().commands.clone();
    if !cached.is_empty() {
        return Ok(cached);
    }
    // A harness's own few (ESC-205: Codex's `/compact`): no process started for them.
    let fixed = crate::engine::fixed_commands(crate::engine::of(&h.lock().meta));
    if !fixed.is_empty() {
        return Ok(fixed);
    }
    core.ensure_process(&id).await.map_err(err)?;
    let cmds = h.lock().commands.clone();
    Ok(cmds)
}

#[tauri::command]
pub async fn file_suggestions(core: CoreState<'_>, id: String, query: String) -> Res<Vec<String>> {
    core.file_suggestions(&id, &query).await.map_err(err)
}

#[tauri::command]
pub async fn git_files(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
) -> Res<Vec<FileChange>> {
    core.git_files(&project_id, agent_id).await.map_err(err)
}

#[tauri::command]
pub async fn git_diff(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    paths: Vec<String>,
) -> Res<String> {
    core.git_diff(&project_id, agent_id, paths)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn git_project_diff(core: CoreState<'_>, project_id: String) -> Res<Vec<OwnedDiff>> {
    core.git_project_diff(&project_id).await.map_err(err)
}

#[tauri::command]
pub async fn git_log(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    repo: Option<String>,
) -> Res<GitLog> {
    core.git_log(&project_id, agent_id, repo).await.map_err(err)
}

#[tauri::command]
pub async fn git_show(
    core: CoreState<'_>,
    project_id: String,
    hash: String,
    repo: Option<String>,
) -> Res<String> {
    core.git_show(&project_id, &hash, repo).await.map_err(err)
}

#[tauri::command]
pub async fn git_fetch(
    core: CoreState<'_>,
    project_id: String,
    repo: Option<String>,
) -> Res<String> {
    let r = core
        .git_sync_in(&project_id, repo.as_deref(), SyncOp::Fetch)
        .await
        .map_err(err);
    counted(&core, Event::GitSync { op: "fetch" }, r)
}

#[tauri::command]
pub async fn git_pull(
    core: CoreState<'_>,
    project_id: String,
    repo: Option<String>,
) -> Res<String> {
    let r = core
        .git_sync_in(&project_id, repo.as_deref(), SyncOp::Pull)
        .await
        .map_err(err);
    counted(&core, Event::GitSync { op: "pull" }, r)
}

#[tauri::command]
pub async fn git_push(
    core: CoreState<'_>,
    project_id: String,
    repo: Option<String>,
) -> Res<String> {
    let r = core
        .git_sync_in(&project_id, repo.as_deref(), SyncOp::Push)
        .await
        .map_err(err);
    // A push of Escouade: the pull requests of the tickets « En revue » are read at once (ESC-59).
    if r.is_ok() {
        core.wake_ticket_prs();
    }
    counted(&core, Event::GitSync { op: "push" }, r)
}

/// A branch operation's error: the refusals the window turns into a question or a message of its
/// own by their code (`BranchRefusal::wire`: `DIRTY`, `IN_WORKTREE:…`, `AGENT_WORKING:…`,
/// `UNMERGED:…`), any other in words.
fn branch_err(e: anyhow::Error) -> String {
    match e.downcast_ref::<crate::core::BranchRefusal>() {
        Some(refused) => refused.wire(),
        None => err(e),
    }
}

/// The project's branches: local ones (the folder's first), then remote ones.
#[tauri::command]
pub async fn branch_list(
    core: CoreState<'_>,
    project_id: String,
    repo: Option<String>,
) -> Res<Vec<crate::git::BranchInfo>> {
    core.branches_in(&project_id, repo.as_deref())
        .await
        .map_err(err)
}

/// Checks a name for a new branch: as git does, and not taken already.
#[tauri::command]
pub async fn branch_check(
    core: CoreState<'_>,
    project_id: String,
    name: String,
    repo: Option<String>,
) -> Res<()> {
    core.branch_check_in(&project_id, repo.as_deref(), &name)
        .await
        .map_err(err)
}

/// Switches the project's folder to a branch; the stash's name when its changes were put aside.
#[tauri::command]
pub async fn branch_switch(
    core: CoreState<'_>,
    project_id: String,
    name: String,
    stash: bool,
    repo: Option<String>,
) -> Res<Option<String>> {
    core.branch_switch_in(&project_id, repo.as_deref(), &name, stash)
        .await
        .map_err(branch_err)
}

/// Creates a branch at `start` (HEAD when empty), and switches the folder to it with `switch`.
#[tauri::command]
pub async fn branch_create(
    core: CoreState<'_>,
    project_id: String,
    name: String,
    start: String,
    switch: bool,
    stash: bool,
    repo: Option<String>,
) -> Res<Option<String>> {
    let r = core
        .branch_create_in(&project_id, repo.as_deref(), &name, &start, switch, stash)
        .await
        .map_err(branch_err);
    counted(&core, Event::BranchCreated, r)
}

/// Deletes a branch (its remote one too with `remote`); unmerged, only with `force`. Returns what
/// is left to tell the user: why a remote branch was kept.
#[tauri::command]
pub async fn branch_delete(
    core: CoreState<'_>,
    project_id: String,
    name: String,
    remote: bool,
    force: bool,
    repo: Option<String>,
) -> Res<Option<String>> {
    core.branch_delete_in(&project_id, repo.as_deref(), &name, remote, force)
        .await
        .map_err(branch_err)
}

/// The local branches « Branches mergées » offers to delete.
#[tauri::command]
pub async fn branches_merged(
    core: CoreState<'_>,
    project_id: String,
    repo: Option<String>,
) -> Res<Vec<String>> {
    core.branches_merged_in(&project_id, repo.as_deref())
        .await
        .map_err(err)
}

/// « Ce qui change » (ESC-846): the pages of `.escouade/spec/` the ticket's work changes, and the two commits of their diff.
#[tauri::command]
pub async fn ticket_spec(
    core: CoreState<'_>,
    ticket_id: String,
) -> Res<crate::spectouch::TicketSpec> {
    core.ticket_spec(&ticket_id).await.map_err(err)
}

/// The diff from `a` to `b`, two branches or commits of the project's repository.
#[tauri::command]
pub async fn git_diff_refs(
    core: CoreState<'_>,
    project_id: String,
    a: String,
    b: String,
    repo: Option<String>,
) -> Res<String> {
    core.diff_refs_in(&project_id, repo.as_deref(), &a, &b)
        .await
        .map_err(err)
}

/// A new agent in a worktree on an existing branch (a local one, or `origin/feat`). Refused for
/// the folder's branch and for one a worktree has: `IN_WORKTREE:…` when an agent's. With
/// `create`, on a new branch of that name, made from where a new agent starts (ESC-155).
#[tauri::command]
pub async fn create_agent_on_branch(
    core: CoreState<'_>,
    project_id: String,
    branch: String,
    model: Option<String>,
    engine: Option<crate::model::EngineId>,
    create: Option<bool>,
    // With `create`: the branch the new one starts from (ESC-160); None: the project's.
    base: Option<String>,
) -> Res<AgentView> {
    let create = create.unwrap_or(false);
    let agent = core
        .create_agent_with(
            &project_id,
            AgentOptions {
                model,
                engine,
                select: true,
                branch: Some(branch),
                new_branch: create,
                base: base.filter(|b| create && !b.trim().is_empty()),
                ..Default::default()
            },
        )
        .await
        .map_err(branch_err)?;
    core.telemetry.track(Event::AgentCreated {
        worktree: agent.meta.worktree.is_some(),
    });
    Ok(agent)
}

/// The reviews written by an agent of a project (ESC-66).
#[tauri::command]
pub fn pr_reviews(core: CoreState<'_>, project_id: String) -> Vec<crate::prreview::PrReview> {
    core.pr_reviews_of(&project_id)
}

/// « Faire relire par un agent » (ESC-66): the review starts; nothing leaves for the host.
#[tauri::command]
pub async fn pr_review_start(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
) -> Res<crate::prreview::PrReview> {
    core.pr_review_start(&project_id, number).await.map_err(err)
}

/// A remark of an agent's review kept, dropped (its thread resolved), opened again or corrected.
#[tauri::command]
pub fn pr_review_note(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    id: u32,
    choice: crate::prreview::NoteChoice,
    body: Option<String>,
) -> Res<crate::prreview::PrReview> {
    core.pr_review_note(&project_id, number, id, choice, body)
        .map_err(err)
}

/// « Publier » (ESC-490): the only way a remark of an agent reaches the host, as a comment of the
/// user, on their click.
#[tauri::command]
pub async fn pr_review_send(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    notes: Vec<crate::prreview::NoteSend>,
) -> Res<crate::prreview::Sent> {
    core.pr_review_send(&project_id, number, notes)
        .await
        .map_err(err)
}

/// « Ta relecture » (ESC-494): the user's review waiting on a pull request, its remarks placed against the diff read last.
#[tauri::command]
pub fn pr_pending(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
) -> crate::myreview::PendingRead {
    core.pr_pending(&project_id, number, host_repo.as_deref().unwrap_or(""))
}

/// A remark of the user's review added, written again or taken out, its text, or all of it given up: kept on this machine,
/// nothing sent to the host.
#[tauri::command]
pub fn pr_pending_change(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
    change: crate::myreview::PendingChange,
) -> Res<crate::myreview::PendingRead> {
    core.pr_pending_change(
        &project_id,
        number,
        host_repo.as_deref().unwrap_or(""),
        change,
    )
    .map_err(err)
}

/// « Publier » of « Ta relecture »: the user's review in one review of the host, its verdict, its text and its remarks, on
/// their click. Only the window calls it: no tool of the MCP server, no agent.
#[tauri::command]
pub async fn pr_review_submit(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
    ask: crate::myreview::ReviewAsk,
) -> Res<crate::prview::Read<crate::myreview::Submitted>> {
    Ok(core
        .pr_review_submit(&project_id, number, host_repo.as_deref().unwrap_or(""), ask)
        .await)
}

/// A review dropped.
#[tauri::command]
pub fn pr_review_discard(core: CoreState<'_>, project_id: String, number: u64) {
    core.pr_review_discard(&project_id, number);
}

/// « Lancer un agent sur cette PR » (ESC-65): an agent in a worktree on the branch of the project's
/// open pull request `number`, a fork's too.
#[tauri::command]
pub async fn create_agent_on_pr(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
) -> Res<AgentView> {
    let agent = core
        .create_agent_on_pr(&project_id, number)
        .await
        .map_err(branch_err)?;
    core.telemetry.track(Event::AgentCreated {
        worktree: agent.meta.worktree.is_some(),
    });
    Ok(agent)
}

/// « Intégrer <base> » on an agent with a worktree: its base branch goes into its branch.
#[tauri::command]
pub async fn integrate_base(core: CoreState<'_>, id: String) -> Res<crate::core::Integration> {
    core.integrate_base(&id).await.map_err(err)
}

/// « Ouvrir une PR » on an ordinary agent's branch: the title and the description proposed.
#[tauri::command]
pub async fn agent_pr_propose(core: CoreState<'_>, id: String) -> Res<crate::agentprs::PrProposal> {
    core.agent_pr_propose(&id).await.map_err(err)
}

/// Pushes the agent's branch and opens its pull request as the user validated it.
#[tauri::command]
pub async fn agent_pr_open(
    core: CoreState<'_>,
    id: String,
    form: crate::agentprs::PrForm,
) -> Res<crate::forge::PullRequest> {
    core.agent_pr_open(&id, form).await.map_err(err)
}

/// Reads the agent's pull requests again (at most every 20 s unless `now`).
#[tauri::command]
pub async fn agent_prs_refresh(core: CoreState<'_>, id: String, now: bool) -> Res<()> {
    core.agent_prs_refresh(&id, now).await.map_err(err)
}

/// Switches the agent's worktree to a branch (the status bar's picker); the branch it is on.
#[tauri::command]
pub async fn agent_branch_switch(core: CoreState<'_>, id: String, name: String) -> Res<String> {
    core.agent_branch_switch(&id, &name)
        .await
        .map_err(branch_err)
}

/// Fetch, pull or push (`op`) of the agent's own folder; a summary for the user.
#[tauri::command]
pub async fn agent_git_sync(core: CoreState<'_>, id: String, op: String) -> Res<String> {
    let (sync, op) = match op.as_str() {
        "pull" => (SyncOp::Pull, "pull"),
        "push" => (SyncOp::Push, "push"),
        _ => (SyncOp::Fetch, "fetch"),
    };
    let r = core.agent_git_sync(&id, sync).await.map_err(err);
    counted(&core, Event::GitSync { op }, r)
}

/// « L'agent corrige » / « L'agent corrige les retours » on pull request `number`.
#[tauri::command]
pub async fn agent_pr_fix(
    core: CoreState<'_>,
    id: String,
    number: u64,
    fix: crate::agentprs::PrFix,
    // The repository it was read in, when not the target's (`PullRequest::host_repo`).
    host_repo: Option<String>,
) -> Res<()> {
    core.agent_pr_fix(&id, number, host_repo.as_deref().unwrap_or(""), fix)
        .await
        .map_err(err)
}

/// The « PR et CI » tab (ESC-305): the checks, reviews, comments and deployments of the agent's
/// pull request `number`, or why the host did not give them.
#[tauri::command]
pub async fn agent_pr_detail(
    core: CoreState<'_>,
    id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<crate::prview::PrDetail>> {
    Ok(core
        .agent_pr_detail(&id, number, host_repo.as_deref().unwrap_or(""))
        .await)
}

/// A pull request of the project read whole (ESC-452): its description, commits, files with their
/// lines (git's) and threads, kept while it does not change; or why the host did not give it. Its
/// texts are a third party's (`PrContents::third_party`).
#[tauri::command]
pub async fn pr_contents(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    // The repository it was read in, when not the target's (`PullRequest::host_repo`).
    host_repo: Option<String>,
) -> Res<crate::prview::Read<crate::prread::PrContents>> {
    Ok(core
        .pr_contents(
            &project_id,
            number,
            host_repo.as_deref().unwrap_or(""),
            true,
        )
        .await)
}

/// The files of one commit of a pull request of the project (ESC-467, its tab « Fichiers »): its
/// diff from its first parent, git's; or why not (a commit the host does not list for it).
#[tauri::command]
pub async fn pr_commit_files(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
    sha: String,
) -> Res<crate::prview::Read<Vec<crate::prread::PrFileRead>>> {
    Ok(core
        .pr_commit_files(
            &project_id,
            number,
            host_repo.as_deref().unwrap_or(""),
            &sha,
        )
        .await)
}

/// A write on a pull request of the project, on the user's click in its view (ESC-474): a comment of the
/// conversation or on lines, an answer, a thread resolved or opened again, in the user's name on its host. Only the
/// window calls it: no tool of the MCP server, no agent.
#[tauri::command]
pub async fn pr_write(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
    write: crate::prwrite::PrWrite,
) -> Res<crate::prview::Read<bool>> {
    Ok(core
        .pr_write(
            &project_id,
            number,
            host_repo.as_deref().unwrap_or(""),
            write,
        )
        .await)
}

/// « Merger », confirmed in the merge box of a pull request's view (ESC-488): merged by its host in the user's name with
/// the strategy chosen, its ticket « Terminé », its branch and its agent's worktree removed when asked. Only the window
/// calls it: no tool of the MCP server, no agent.
#[tauri::command]
pub async fn pr_merge(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
    ask: crate::prwrite::MergeAsk,
) -> Res<crate::prview::Read<crate::prwrite::Merged>> {
    Ok(core
        .pr_merge(&project_id, number, host_repo.as_deref().unwrap_or(""), ask)
        .await)
}

/// The merge box of a pull request's view (ESC-488): where it stands for its merge, how it may merge.
#[tauri::command]
pub async fn pr_control(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<crate::prwrite::PrControlRead>> {
    Ok(core
        .pr_control(&project_id, number, host_repo.as_deref().unwrap_or(""))
        .await)
}

/// Who may be asked for a review and which labels may be put, for the pickers of a pull request's view (ESC-488).
#[tauri::command]
pub async fn pr_candidates(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<crate::forge::Candidates>> {
    Ok(core
        .pr_candidates(&project_id, number, host_repo.as_deref().unwrap_or(""))
        .await)
}

/// The view of a pull request (ESC-457): its checks, reviews, comments and deployments, read by
/// whoever holds it in the project; or why the host did not give them.
#[tauri::command]
pub async fn pr_detail(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<crate::prview::PrDetail>> {
    Ok(core
        .pr_detail(&project_id, number, host_repo.as_deref().unwrap_or(""))
        .await)
}

/// The end of the log of a check's job of a pull request of the project (its view).
#[tauri::command]
pub async fn pr_log(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    job: String,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<String>> {
    Ok(core
        .pr_log(
            &project_id,
            number,
            host_repo.as_deref().unwrap_or(""),
            &job,
        )
        .await)
}

/// « Relancer les échecs » from the view of a pull request: how many runs started.
#[tauri::command]
pub async fn pr_rerun(
    core: CoreState<'_>,
    project_id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<usize> {
    core.pr_rerun(&project_id, number, host_repo.as_deref().unwrap_or(""))
        .await
        .map_err(err)
}

/// The end of the log of a check's job of the agent's pull request `number`.
#[tauri::command]
pub async fn agent_pr_log(
    core: CoreState<'_>,
    id: String,
    number: u64,
    job: String,
    host_repo: Option<String>,
) -> Res<crate::prview::Read<String>> {
    Ok(core
        .agent_pr_log(&id, number, host_repo.as_deref().unwrap_or(""), &job)
        .await)
}

/// « Relancer les échecs » on the agent's pull request `number`: how many runs started.
#[tauri::command]
pub async fn agent_pr_rerun(
    core: CoreState<'_>,
    id: String,
    number: u64,
    host_repo: Option<String>,
) -> Res<usize> {
    core.agent_pr_rerun(&id, number, host_repo.as_deref().unwrap_or(""))
        .await
        .map_err(err)
}

/// Why the agent has no « Ouvrir une PR… »; none when it can open one.
#[tauri::command]
pub async fn agent_no_pr(core: CoreState<'_>, id: String) -> Res<Option<crate::prview::NoPr>> {
    core.agent_no_pr(&id).await.map_err(err)
}

/// The open pull requests of the project, or why they could not be read.
#[tauri::command]
pub async fn project_prs(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::prview::Read<crate::prview::ProjectPrs>> {
    Ok(core.project_prs(&project_id).await)
}

/// The background reading of the project on screen's list, for the PR tab's badge (ESC-403).
#[tauri::command]
pub async fn project_prs_watch(core: CoreState<'_>, project_id: String) -> Res<bool> {
    Ok(core.project_prs_watch(&project_id).await)
}

/// The open pull requests of every project, as recently read, for the overview (ESC-68).
#[tauri::command]
pub async fn overview_prs(core: CoreState<'_>) -> Res<Vec<crate::prview::OverviewPrs>> {
    Ok(core.overview_prs().await)
}

/// The environments of the project's host as last read (ESC-67): the view « Environnements »
/// opens on them, and its project is followed while it is open.
#[tauri::command]
pub fn project_environments(
    core: CoreState<'_>,
    project_id: String,
) -> Option<crate::deploys::ProjectEnvironments> {
    core.project_environments(&project_id)
}

/// « Rafraîchir » of the view « Environnements »: read now.
#[tauri::command]
pub async fn project_environments_read(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::deploys::ProjectEnvironments> {
    core.project_environments(&project_id);
    Ok(core.project_environments_read(&project_id).await)
}

/// The statistics of a period, of every account or (`account`) of one.
#[tauri::command(async)]
pub fn stats(
    core: CoreState,
    range: String,
    account: Option<String>,
    engine: Option<String>,
) -> StatsView {
    let some = |v: &Option<String>| v.as_deref().filter(|a| !a.is_empty()).map(str::to_string);
    let (account, engine) = (some(&account), some(&engine));
    core.stats_view_by(&range, account.as_deref(), engine.as_deref())
}

#[tauri::command]
pub async fn refresh_usage(core: CoreState<'_>) -> Res<()> {
    core.inner().refresh_usage().await;
    Ok(())
}

#[tauri::command]
pub async fn git_discard(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<()> {
    core.git_discard(&project_id, agent_id, &path)
        .await
        .map_err(err)
}

/// What a direct commit of the agent's changes (the project's own checkout without one) takes.
#[tauri::command]
pub async fn commit_preview(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
) -> Res<CommitScope> {
    core.commit_preview(&project_id, agent_id)
        .await
        .map_err(err)
}

/// Haiku's message for a direct commit of `paths`: only proposed.
#[tauri::command]
pub async fn commit_propose(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    paths: Vec<String>,
) -> Res<String> {
    core.commit_propose(&project_id, agent_id, paths)
        .await
        .map_err(err)
}

/// Commits `paths` with the user's message; the commit's short hash.
#[tauri::command]
pub async fn commit_direct(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    paths: Vec<String>,
    message: String,
) -> Res<String> {
    let r = core
        .commit_direct(&project_id, agent_id, paths, message)
        .await
        .map_err(err);
    counted(&core, Event::Committed, r)
}

// ---------- embedded editor ----------

#[tauri::command]
pub async fn fs_tree(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
) -> Res<fsedit::Tree> {
    core.fs_tree(&project_id, agent_id).await.map_err(err)
}

#[tauri::command]
pub async fn fs_read(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<fsedit::FileText> {
    let (root, _) = core.edit_root(&project_id, agent_id).await.map_err(err)?;
    fsedit::read(std::path::Path::new(&root), &path).map_err(|e| {
        match e.downcast_ref::<fsedit::NotFound>() {
            // The editor shows a missing file rather than an error: a code it tells apart.
            Some(missing) => missing.wire(),
            None => err(e),
        }
    })
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn fs_write(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
    text: String,
    eol: String,
    bom: bool,
    expected_hash: Option<String>,
) -> Res<String> {
    let (root, worktrees) = core
        .edit_worktrees(&project_id, agent_id)
        .await
        .map_err(err)?;
    let hash = fsedit::write(
        std::path::Path::new(&root),
        &path,
        &text,
        &eol,
        bom,
        expected_hash.as_deref(),
        &worktrees,
    )
    .map_err(err)?;
    core.git.refresh(&project_id);
    core.telemetry.track(Event::FileSaved);
    Ok(hash)
}

/// What is at `path` of the source (`""`: its root), for the VS Code view (ESC-447): its kind, size
/// and times, which VS Code compares to tell a file changed on disk since it was read.
#[tauri::command]
pub async fn fs_stat(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<fsedit::Stat> {
    let (root, _) = core.edit_root(&project_id, agent_id).await.map_err(err)?;
    fsedit::stat(std::path::Path::new(&root), &path).map_err(|e| {
        match e.downcast_ref::<fsedit::NotFound>() {
            Some(missing) => missing.wire(),
            None => err(e),
        }
    })
}

/// The bytes of a file of the source as they are, text or not, for the VS Code view (ESC-447):
/// raw, no base64 through JSON.
#[tauri::command]
pub async fn fs_read_bytes(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<tauri::ipc::Response> {
    let (root, _) = core.edit_root(&project_id, agent_id).await.map_err(err)?;
    let bytes =
        tokio::task::spawn_blocking(move || fsedit::read_bytes(std::path::Path::new(&root), &path))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| match e.downcast_ref::<fsedit::NotFound>() {
                Some(missing) => missing.wire(),
                None => err(e),
            })?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// One header of a raw call, decoded (`encodeURIComponent` on the window's side: a path may be
/// any text).
fn header(request: &crate::remoteapi::Body, name: &str) -> Option<String> {
    let raw = request.header(name)?;
    percent_decoded(raw)
}

/// `%XX` decoded, the result UTF-8 or nothing.
pub(crate) fn percent_decoded(raw: &str) -> Option<String> {
    let b = raw.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = raw.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Writes the bytes of a file of the source as they are, for the VS Code view (ESC-447):
/// `invoke('fs_write_bytes', bytes, { headers })` with `x-project`, `x-agent` (absent: the
/// project's checkout), `x-path`, and `x-expect`: `absent` (a new file, refused when something is
/// there), `any` (VS Code's « Overwrite »), or `<mtime>:<size>` (refused with `changed` when the
/// file is no longer the one VS Code read). Its new stamp.
#[tauri::command]
pub async fn fs_write_bytes(
    core: CoreState<'_>,
    request: crate::remoteapi::Body<'_>,
) -> Res<fsedit::Stamp> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets d’un fichier viennent bruts, pas en JSON.",
            "The bytes of a file come raw, not as JSON."
        ));
    };
    let (Some(project_id), Some(path)) =
        (header(&request, "x-project"), header(&request, "x-path"))
    else {
        return Err(tr!("Fichier à écrire non dit.", "No file to write said."));
    };
    let agent_id = header(&request, "x-agent").filter(|a| !a.is_empty());
    let expect = header(&request, "x-expect").unwrap_or_default();
    let stamp = match expect.as_str() {
        "absent" | "any" => None,
        s => {
            let parsed = s.split_once(':').and_then(|(m, z)| {
                Some(fsedit::Stamp {
                    mtime: m.parse().ok()?,
                    size: z.parse().ok()?,
                })
            });
            Some(parsed.ok_or_else(|| format!("x-expect: {s}"))?)
        }
    };
    let (root, worktrees) = core
        .edit_worktrees(&project_id, agent_id)
        .await
        .map_err(err)?;
    let bytes = bytes.to_vec();
    let stamp = tokio::task::spawn_blocking(move || {
        let check = match (expect.as_str(), stamp) {
            ("absent", _) => fsedit::Expect::Absent,
            (_, Some(s)) => fsedit::Expect::Stamp(s),
            _ => fsedit::Expect::Any,
        };
        fsedit::write_bytes(
            std::path::Path::new(&root),
            &path,
            &bytes,
            check,
            &worktrees,
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)?;
    core.git.refresh(&project_id);
    core.telemetry.track(Event::FileSaved);
    Ok(stamp)
}

#[tauri::command]
pub async fn fs_create(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<()> {
    let (root, worktrees) = core
        .edit_worktrees(&project_id, agent_id)
        .await
        .map_err(err)?;
    fsedit::create(std::path::Path::new(&root), &path, &worktrees).map_err(err)?;
    core.git.refresh(&project_id);
    Ok(())
}

/// Renames or moves a file or a folder of the source; refused when something else is at `to`, or
/// when only the case of what git tracks changes.
#[tauri::command]
pub async fn fs_rename(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    from: String,
    to: String,
) -> Res<()> {
    let (root, kept) = core.edit_kept(&project_id, agent_id).await.map_err(err)?;
    // An update's restart waits: a folder on a slow disk can take a moment.
    let _working = core.working();
    fsedit::rename_entry(root, from, to, kept)
        .await
        .map_err(err)?;
    core.git.refresh(&project_id);
    Ok(())
}

/// Sends a file or a folder of the source to the system's trash.
#[tauri::command]
pub async fn fs_delete(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<()> {
    let (root, kept) = core.edit_kept(&project_id, agent_id).await.map_err(err)?;
    let _working = core.working();
    // A big folder takes a while to go: off the async workers.
    tokio::task::spawn_blocking(move || {
        fsedit::delete(std::path::Path::new(&root), &path, &kept, fsedit::to_trash)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)?;
    core.git.refresh(&project_id);
    Ok(())
}

/// Shows a file or a folder of the source in the system's file manager, selected; the source's
/// folder opened when no path is given.
#[tauri::command]
pub async fn fs_reveal(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: Option<String>,
) -> Res<()> {
    let what = core
        .reveal_target(&project_id, agent_id, path.as_deref())
        .await
        .map_err(err)?;
    // The file manager can take a moment to answer (WSL's share starts its distribution, D-Bus
    // waits for the file manager): off the async workers.
    let roots = core.open_roots();
    tokio::task::spawn_blocking(move || fsedit::reveal(what, roots))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// The files an agent sent by a call of `SendUserFile` (ESC-171), as shown now: its images
/// read, its other files looked at.
#[tauri::command]
pub async fn sent_files(
    core: CoreState<'_>,
    agent_id: String,
    item_id: String,
) -> Res<Vec<crate::sentfiles::SentView>> {
    core.sent_files(&agent_id, &item_id).await.map_err(err)
}

/// The file `index` an agent sent opened with its application, or shown in its folder.
#[tauri::command]
pub async fn sent_file_open(
    core: CoreState<'_>,
    agent_id: String,
    item_id: String,
    index: usize,
    reveal: bool,
) -> Res<()> {
    core.open_sent_file(&agent_id, &item_id, index, reveal)
        .await
        .map_err(err)
}

/// The file `index` an agent sent, in raw bytes (ESC-538): what a client on a server downloads to its own computer
/// (S12), a program or a script too (kept there, never opened). Binary frames on the remote API, never base64.
#[tauri::command]
pub async fn sent_file_bytes(
    core: CoreState<'_>,
    agent_id: String,
    item_id: String,
    index: usize,
) -> Res<tauri::ipc::Response> {
    core.sent_file_bytes(&agent_id, &item_id, index)
        .await
        .map(tauri::ipc::Response::new)
        .map_err(err)
}

/// The image a message of the agent shows by a local path, in raw bytes (ESC-538), for a client on a server.
#[tauri::command]
pub async fn agent_local_bytes(
    core: CoreState<'_>,
    agent_id: String,
    src: String,
) -> Res<tauri::ipc::Response> {
    core.agent_local_bytes(&agent_id, &src)
        .await
        .map(tauri::ipc::Response::new)
        .map_err(err)
}

/// A notification of the core's host was clicked on the client that showed it (ESC-538): what its click does (the
/// agent shown) is done, its events to the clients. False when it is no longer known.
#[tauri::command(async)]
pub fn host_notification_click(core: CoreState, id: u64) -> bool {
    core.host.clicked(id)
}

/// An image of the web a message shows (https), downloaded by the core at the user's click: its
/// `data:` URL.
#[tauri::command]
pub async fn remote_image(core: CoreState<'_>, src: String) -> Res<String> {
    core.remote_image(&src).await.map_err(err)
}

/// The image a message of the agent shows in Markdown by a local path: its `data:` URL, or none.
#[tauri::command]
pub async fn agent_local_image(
    core: CoreState<'_>,
    agent_id: String,
    src: String,
) -> Res<Option<String>> {
    core.agent_local_image(&agent_id, &src).await.map_err(err)
}

/// That image opened with its application, or shown in its folder (`reveal`): the image viewer.
#[tauri::command]
pub async fn agent_local_open(
    core: CoreState<'_>,
    agent_id: String,
    src: String,
    reveal: bool,
) -> Res<()> {
    core.open_local_image(&agent_id, &src, reveal)
        .await
        .map_err(err)
}

/// « Enregistrer sous… » of the image viewer: the image it shows (a `data:` URL the core made),
/// written where the user picks in the system's dialog, which the core opens: the window never
/// gives a path. False when the user cancels.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn save_image(app: tauri::AppHandle, data_url: String, name: String) -> Res<bool> {
    use tauri_plugin_dialog::DialogExt;
    let (bytes, name) = crate::sentfiles::image_to_save(&data_url, &name).map_err(err)?;
    // No dialog of the system in a run kept out of the user's way (ESC-41): taken as cancelled.
    if !crate::appwindow::dialogs_allowed() {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<bool> {
        let Some(path) = app
            .dialog()
            .file()
            .set_file_name(&name)
            .blocking_save_file()
        else {
            return Ok(false);
        };
        std::fs::write(path.into_path()?, bytes)?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// Creates an empty folder, its parents with it; refused when something is already there.
#[tauri::command]
pub async fn fs_mkdir(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<()> {
    let (root, worktrees) = core
        .edit_worktrees(&project_id, agent_id)
        .await
        .map_err(err)?;
    fsedit::mkdir(std::path::Path::new(&root), &path, &worktrees).map_err(err)
}

#[tauri::command]
pub async fn fs_base(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    path: String,
) -> Res<Option<fsedit::Base>> {
    let (root, base) = core
        .edit_root(&project_id, agent_id.clone())
        .await
        .map_err(err)?;
    // Of several repositories (ESC-169): its repository's version.
    let (root, base, path) = core.edit_route(&project_id, agent_id.as_deref(), root, base, path);
    fsedit::base(&root, base.as_deref(), &path)
        .await
        .map_err(err)
}

/// The lines of the source's files matching `query` (the agent's worktree, else the project).
#[tauri::command]
pub async fn code_search(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    query: search::SearchQuery,
) -> Res<search::SearchResult> {
    let (root, worktrees) = core
        .edit_worktrees(&project_id, agent_id)
        .await
        .map_err(err)?;
    let r = search::search(&root, &query, &worktrees).await.map_err(err);
    counted(&core, Event::CodeSearched, r)
}

#[tauri::command(async)]
pub fn cancel_resume(core: CoreState, id: String) -> Res<()> {
    core.cancel_resume(&id).map_err(err)
}

// ---------- terminals ----------

/// An interactive terminal in the project's folder; in the agent's worktree when `agent_id` has
/// one, and in the folder `subdir` of that (a path of the editor's tree) when it is given.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn term_spawn(
    core: CoreState<'_>,
    project_id: String,
    agent_id: Option<String>,
    subdir: Option<String>,
    shell: String,
    name: String,
    cols: u16,
    rows: u16,
    output: TermChannel,
) -> Res<TermInfo> {
    let cwd = core
        .term_cwd(&project_id, agent_id, subdir.as_deref())
        .await
        .map_err(err)?;
    let settings = core.settings.read().clone();
    let shells = pty::detect_shells(&settings);
    let sh = shells
        .iter()
        .find(|s| s.id == shell)
        .ok_or_else(|| shell_not_found(i18n::ui(), &shell))?;
    let info = TermInfo {
        id: new_id(),
        project_id,
        name,
        shell: sh.id.clone(),
    };
    let mut env = if settings.proxy_terminals {
        settings.proxy_env()
    } else {
        Vec::new()
    };
    // On a server with the gate (RP-1): the gate, whatever « le proxy aussi pour les terminaux » says.
    core.gate_project_env(
        crate::privatenet::Kind::Terminal,
        &info.project_id,
        &cwd,
        &mut env,
    );
    let hub_core = Arc::downgrade(core.inner());
    let id = info.id.clone();
    core.pty
        .spawn(
            info.clone(),
            sh,
            &settings.wsl_distro,
            &cwd,
            (cols, rows),
            env,
            crate::termlog::feed(output.sink()),
            move |code| {
                if let Some(c) = hub_core.upgrade() {
                    c.test_run_ended(&id);
                    c.hub.emit(UiEvent::TerminalExit { id, code });
                }
            },
        )
        .map_err(err)?;
    core.track(Event::TerminalOpened);
    Ok(info)
}

/// Runs one of the project's launch commands in its own terminal; it ends with the command
/// (TerminalExit carries its exit code). Stopped with term_kill, like a terminal.
/// `cursor_row` is the row of its log where it starts. With `agent_id`, it runs in that agent's
/// worktree (`Core::worktree_run`), named after it and with its ports, and stops with its test
/// launches (archive, deletion, validation, worktree removed).
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn run_start(
    core: CoreState,
    project_id: String,
    command_id: String,
    agent_id: Option<String>,
    cols: u16,
    rows: u16,
    cursor_row: Option<u16>,
    output: TermChannel,
) -> Res<TermInfo> {
    // Its launch off (ESC-658): its commands stay, none runs.
    core.part_check(&project_id, crate::parts::Part::Launch)?;
    let project = core.project(&project_id).map_err(err)?;
    let run = project
        .run_commands
        .iter()
        .find(|c| c.id == command_id)
        .ok_or_else(|| {
            tr!(
                "commande de lancement introuvable",
                "launch command not found"
            )
        })?;
    let settings = core.settings.read().clone();
    let shells = pty::detect_shells(&settings);
    // A command set up on another system (PowerShell on Windows, zsh on macOS) runs in the
    // default shell of this one.
    let sh = shells
        .iter()
        .find(|s| s.id == run.shell)
        .or_else(|| shells.first())
        .ok_or_else(|| shell_not_found(i18n::ui(), &run.shell))?;
    let spec = match &agent_id {
        Some(a) => core
            .worktree_run(&project_id, a, &command_id)
            .map_err(err)?,
        None => crate::testlaunch::RunSpec {
            name: run.name.clone(),
            command: run.command.clone(),
            cwd: pty::run_cwd(&project.path, &run.cwd).map_err(err)?,
            env: Vec::new(),
        },
    };
    let info = TermInfo {
        id: new_id(),
        project_id,
        name: spec.name,
        shell: sh.id.clone(),
    };
    // Run for an agent's worktree: under its Windows barrier when it has one (WB-4).
    let fence = match &agent_id {
        Some(a) => core
            .launch_fence(a, std::path::Path::new(&sh.path))
            .map_err(err)?,
        None => None,
    };
    let launch = Launch {
        info,
        shell: sh,
        cwd: &spec.cwd,
        env: spec.env,
        command: &spec.command,
        fence,
    };
    let r = spawn_launch(
        core.inner(),
        &settings,
        launch,
        (cols, rows),
        cursor_row,
        output,
    );
    if let (Some(a), Ok(info)) = (&agent_id, &r) {
        core.track_test_run(a, &info.id, &info.name).map_err(err)?;
    }
    counted(&core, Event::LaunchStarted, r)
}

/// What a launch terminal runs: one of the project's launch commands, or a step of an agent's
/// recipe.
struct Launch<'a> {
    info: TermInfo,
    shell: &'a ShellInfo,
    cwd: &'a str,
    /// Its own variables, after the proxy's when terminals go through it.
    env: Vec<(String, String)>,
    command: &'a str,
    /// The Windows barrier of the agent it runs for (WB-4): its shell behind the launcher.
    fence: Option<crate::engine::Fenced>,
}

/// Starts `launch` in a read-only terminal of its own, which ends with its command
/// (TerminalExit carries its exit code). `cursor_row` is the row of its log where it starts.
fn spawn_launch(
    core: &Arc<Core>,
    settings: &Settings,
    launch: Launch,
    size: (u16, u16),
    cursor_row: Option<u16>,
    output: TermChannel,
) -> Res<TermInfo> {
    let mut env = if settings.proxy_terminals {
        settings.proxy_env()
    } else {
        Vec::new()
    };
    // On a server with the gate (RP-1): the gate, whatever « le proxy aussi pour les terminaux » says.
    core.gate_project_env(
        crate::privatenet::Kind::Launch,
        &launch.info.project_id,
        launch.cwd,
        &mut env,
    );
    env.extend(launch.env);
    let hub_core = Arc::downgrade(core);
    let id = launch.info.id.clone();
    core.pty
        .spawn_command_under(
            launch.info.clone(),
            launch.shell,
            &settings.wsl_distro,
            launch.cwd,
            size,
            env,
            cursor_row.unwrap_or(1),
            launch.command,
            launch.fence.as_ref(),
            crate::termlog::feed(output.sink()),
            move |code| {
                if let Some(c) = hub_core.upgrade() {
                    c.hub.emit(UiEvent::TerminalExit { id, code });
                }
            },
        )
        .map_err(err)?;
    Ok(launch.info)
}

/// Synchronous on purpose: Tauri handles these on the window's main thread, in the order the
/// requests arrive, which keeps the bytes of a terminal in the order they were typed. It costs
/// nothing there: `write` only queues the bytes for the terminal's input thread. Returns the
/// write's number in the terminal's log of writes, which the window sends back with the report of
/// a slow echo (`term_report`).
#[tauri::command]
pub fn term_write(core: CoreState, id: String, data: String) -> Res<u64> {
    core.pty
        .write_from_window(&id, data.as_bytes())
        .map_err(err)
}

/// Synchronous, so that resizes keep their order among themselves (the last one wins); it waits
/// on nothing heavy. It is not in order with the writes queued before it: the terminal's input
/// thread writes those whenever the program reads.
#[tauri::command]
pub fn term_resize(core: CoreState, id: String, cols: u16, rows: u16) -> Res<()> {
    core.pty.resize(&id, cols, rows).map_err(err)
}

/// Off the main thread, and off the async runtime's workers: ending a process tree (listing the
/// machine's processes, its windows…) and closing the pseudo-console take their time.
#[tauri::command]
pub async fn term_kill(core: CoreState<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.kill_terminal(&id))
        .await
        .map_err(|e| err(e.into()))
}

/// What the window measured of a terminal (the renderer it draws with, an echo that was slow to
/// show), for the log.
#[tauri::command(async)]
pub fn term_report(core: CoreState, id: String, report: TermReport) {
    core.pty.report(&id, report);
}

#[tauri::command]
pub fn play_chime() {
    crate::notify::play_chime();
}

/// « Quitter »: with an update downloaded, it installs silently and the app stays closed.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    crate::updates::quit(&app);
}

/// « Redessiner la fenêtre », from the palette (`gpurestart`): macOS alone has it, elsewhere nothing is done.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn redraw_window(app: tauri::AppHandle) {
    use tauri::Manager;
    if let Some(gpu) = app.try_state::<crate::gpurestart::GpuRestart>() {
        gpu.by_hand();
    }
}

/// How many files the editor holds unsaved: "Quitter" asks the window first when there are some.
#[tauri::command]
pub fn set_unsaved(core: CoreState, count: usize) {
    core.unsaved
        .store(count, std::sync::atomic::Ordering::Release);
}

/// The agents the window holds a message for (`outbox.svelte.ts`).
#[tauri::command]
pub fn set_held(core: CoreState, agents: Vec<String>) {
    *core.held.lock() = agents.into_iter().collect();
}

/// Turns Remote Control on or off for the agent. True when, in the Claude Code view, the change
/// waits for the interface's next start: it runs, and was started with the other state.
#[tauri::command]
pub async fn set_remote_control(core: CoreState<'_>, id: String, enabled: bool) -> Res<bool> {
    let at_next_start = core.set_remote_control(&id, enabled).await.map_err(err)?;
    if enabled {
        core.telemetry
            .track(Event::RemoteControlEnabled { from: "agent" });
    }
    Ok(at_next_start)
}

/// « Réveiller » (ESC-544): the agent holds Remote Control with no process; it starts, and takes
/// its remote session back.
#[tauri::command]
pub async fn wake_remote(core: CoreState<'_>, id: String) -> Res<()> {
    core.wake_remote(&id).await.map_err(err)
}

// ---------- board ----------

#[tauri::command]
pub async fn ticket_create(
    core: CoreState<'_>,
    project_id: String,
    draft: TicketDraft,
) -> Res<Ticket> {
    let r = core.ticket_create(&project_id, draft).await.map_err(err);
    counted(&core, Event::TicketCreated, r)
}

/// Its pasted images are written: off the async workers.
#[tauri::command]
pub async fn ticket_update(core: CoreState<'_>, id: String, draft: TicketDraft) -> Res<Ticket> {
    let core = core.inner().clone();
    tokio::task::spawn_blocking(move || core.ticket_update(&id, draft))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// The images of a ticket, with their content, for its form to show: read off the async workers.
#[tauri::command]
pub async fn ticket_images(
    core: CoreState<'_>,
    id: String,
) -> Res<Vec<crate::ticketimages::ImageData>> {
    let core = core.inner().clone();
    tokio::task::spawn_blocking(move || core.ticket_images(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command]
pub async fn ticket_delete(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_delete(&id).await.map_err(err)
}

/// « Nettoyer » in the project's settings: the worktrees its archived agents left (ESC-143).
#[tauri::command]
pub async fn clean_worktrees(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::leftovers::LeftoverReport> {
    core.clean_leftover_worktrees(&project_id)
        .await
        .map_err(err)
}

/// « Partager avec l'équipe », « Arrêter le partage » (ESC-190).
#[tauri::command(async)]
pub fn ticket_share(core: CoreState, id: String, on: bool) -> Res<Ticket> {
    core.ticket_share(&id, on).map_err(err)
}

/// « Kanban de l'équipe » (TS-6): the project's Kanban made its team's, a new journal (`team_project` null) or a
/// teammate's (its id).
#[tauri::command]
pub async fn project_link_team_board(
    core: CoreState<'_>,
    project: String,
    team_project: Option<String>,
) -> Res<crate::model::Project> {
    core.link_team_board(&project, team_project)
        .await
        .map_err(err)
}

/// What « Verser à l'équipe » would pour (TS-7): the tickets of ESC-190's files and those of this machine.
#[tauri::command]
pub async fn project_team_pour_preview(
    core: CoreState<'_>,
    project: String,
) -> Res<crate::teampour::PourPreview> {
    core.team_pour_preview(&project).await.map_err(err)
}

/// « Verser à l'équipe » (TS-7): the tickets of the files (`files`) and those of this machine named, into the team's
/// Kanban, and the docs of `.escouade/` (`docs`) when the team has none on its server yet; the files frozen, named to
/// be removed by hand.
#[tauri::command]
pub async fn project_team_pour(
    core: CoreState<'_>,
    project: String,
    files: bool,
    tickets: Vec<String>,
    docs: Option<bool>,
) -> Res<crate::teampour::Poured> {
    core.team_pour(&project, files, tickets, docs.unwrap_or(false))
        .await
        .map_err(err)
}

/// « Ne plus proposer pour ce projet » on the band of the team a repository names (TS-7).
#[tauri::command(async)]
pub fn project_team_hint_dismiss(core: CoreState, project: String) -> Res<crate::model::Project> {
    core.team_hint_dismiss(&project).map_err(err)
}

/// « Reprendre » a ticket of the team whose holder's lease ran out (TS-6).
#[tauri::command(async)]
pub fn ticket_team_resume(core: CoreState, id: String) -> Res<Ticket> {
    core.team_resume(&id).map_err(err)
}

/// What the window of the passage of a ticket's agent shows (TS-17): its branch, its remote, its work, whom it can go to.
#[tauri::command]
pub async fn ticket_team_handoff_plan(
    core: CoreState<'_>,
    id: String,
) -> Res<crate::teamhandoff::HandoffPlan> {
    core.team_handoff_plan(&id).await.map_err(err)
}

/// « Passer » a ticket's agent to a teammate or to the team's machine (TS-17).
#[tauri::command]
pub async fn ticket_team_handoff(
    core: CoreState<'_>,
    id: String,
    to: String,
    wip: crate::teamhandoff::Wip,
) -> Res<()> {
    core.team_handoff(&id, &to, wip).await.map_err(err)
}

/// « Annuler le passage » of a ticket's agent not taken yet (TS-17).
#[tauri::command]
pub async fn ticket_team_handoff_cancel(core: CoreState<'_>, id: String) -> Res<()> {
    core.team_handoff_cancel(&id).await.map_err(err)
}

/// The harnesses this machine can take a passage on (TS-17).
#[tauri::command(async)]
pub fn ticket_team_handoff_engines(
    core: CoreState,
    id: String,
) -> Res<crate::teamhandoff::TakeChoice> {
    core.team_handoff_engines(&id).map_err(err)
}

/// « Prendre » the agent a teammate passed (TS-17), on `engine` when given.
#[tauri::command]
pub async fn ticket_team_handoff_take(
    core: CoreState<'_>,
    id: String,
    engine: Option<crate::model::EngineId>,
) -> Res<()> {
    core.team_handoff_take(&id, engine).await.map_err(err)
}

/// « Reprendre le mien » (`keepMine`) or « Prendre le sien » of a conflict of a ticket of the team (TS-6).
#[tauri::command(async)]
pub fn ticket_team_settle(
    core: CoreState,
    id: String,
    field: String,
    keep_mine: bool,
) -> Res<Ticket> {
    core.team_settle(&id, &field, keep_mine).map_err(err)
}

/// « Me l'assigner », « Ne plus me l'assigner » (TS-6).
#[tauri::command]
pub async fn ticket_team_assign(
    core: CoreState<'_>,
    id: String,
    me: bool,
    machine: Option<bool>,
) -> Res<Ticket> {
    // « Confier à la machine de l'équipe » (OE-3).
    if machine == Some(true) {
        return core.team_entrust(&id).await.map_err(err);
    }
    core.team_assign(&id, me).await.map_err(err)
}

/// « Accepter » a ticket of the team assigned to me whose text a teammate wrote (ESC-645): `seen`, the stamps of their
/// writes as its card showed them.
#[tauri::command(async)]
pub fn ticket_team_accept(core: CoreState, id: String, seen: Vec<String>) -> Res<Ticket> {
    core.team_accept(&id, &seen).map_err(err)
}

/// « Ne pas partager », « Partager avec l'équipe » of a ticket of a team's Kanban (TS-6).
#[tauri::command(async)]
pub fn ticket_team_local(core: CoreState, id: String, local: bool) -> Res<Ticket> {
    core.team_set_local(&id, local).map_err(err)
}

/// « Masquer chez moi », or back on the board (ESC-190).
#[tauri::command(async)]
pub fn ticket_hide(core: CoreState, id: String, hidden: bool) -> Res<Ticket> {
    core.ticket_hide(&id, hidden).map_err(err)
}

/// « Garder le mien », « Prendre le sien » of a shared ticket's file in conflict (ESC-190).
#[tauri::command(async)]
pub fn shared_resolve(core: CoreState, id: String, keep_mine: bool) -> Res<Ticket> {
    core.shared_resolve(&id, keep_mine).map_err(err)
}

/// `git config user.name`, offered by the first launch's window (ESC-190).
#[tauri::command]
pub async fn git_user_name(core: CoreState<'_>, project_id: Option<String>) -> Res<String> {
    Ok(core.git_user_name(project_id).await)
}

#[tauri::command(async)]
pub fn ticket_prioritize(core: CoreState, id: String) -> Res<()> {
    core.ticket_prioritize(&id).map_err(err)
}

#[tauri::command(async)]
pub fn ticket_start(core: CoreState, id: String) -> Res<()> {
    core.ticket_start(&id).map_err(err)
}

#[tauri::command]
pub async fn ticket_resume(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_resume(&id).await.map_err(err)
}

#[tauri::command]
pub async fn ticket_approve(core: CoreState<'_>, id: String) -> Res<()> {
    let r = core.ticket_approve(&id).await.map_err(err);
    counted(&core, Event::TicketApproved, r)
}

#[tauri::command]
pub async fn ticket_reject(core: CoreState<'_>, id: String, comment: String) -> Res<()> {
    core.ticket_reject(&id, &comment).await.map_err(err)
}

#[tauri::command]
pub async fn ticket_resolve_conflict(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_resolve_conflict(&id).await.map_err(err)
}

#[tauri::command(async)]
pub fn ticket_dismiss(core: CoreState, id: String) -> Res<()> {
    core.ticket_dismiss(&id).map_err(err)
}

/// « Choisir la cible de ce ticket » (ESC-552): its own target, the board's when empty.
#[tauri::command]
pub async fn ticket_set_target(core: CoreState<'_>, id: String, target: String) -> Res<Ticket> {
    core.ticket_set_target(&id, &target).await.map_err(err)
}

/// « Rafraîchir » of the column « En revue » (ESC-59): its pull requests are read now.
#[tauri::command]
pub async fn ticket_prs_refresh(core: CoreState<'_>, project_id: String) -> Res<usize> {
    core.ticket_prs_refresh(Some(&project_id))
        .await
        .map_err(err)
}

/// The CI of each project's target branch as last read (ESC-63): what the headers start with.
#[tauri::command(async)]
pub fn target_cis(
    core: CoreState,
) -> std::collections::BTreeMap<String, crate::branchci::BranchCi> {
    core.target_cis()
}

/// « Rafraîchir » of a CI's pill (ESC-63): the project's target and the branches its tickets
/// pushed are read now.
#[tauri::command]
pub async fn ci_refresh(core: CoreState<'_>, project_id: String) -> Res<()> {
    core.branch_cis_refresh(Some(&project_id), true).await;
    Ok(())
}

/// The checks of a target, of a pushed branch, of a ticket's pull request or of an agent's branch.
#[tauri::command]
pub async fn ci_detail(
    core: CoreState<'_>,
    of: crate::branchci::CiOf,
) -> Res<crate::prview::Read<crate::branchci::CiDetail>> {
    Ok(core.ci_detail(&of).await)
}

/// The end of a job's log, in reading only.
#[tauri::command]
pub async fn ci_job_log(
    core: CoreState<'_>,
    of: crate::branchci::CiOf,
    job: String,
) -> Res<crate::prview::Read<String>> {
    Ok(core.ci_job_log(&of, &job).await)
}

/// « Relancer les jobs en échec », on the user's click: how many runs started.
#[tauri::command]
pub async fn ci_rerun(core: CoreState<'_>, of: crate::branchci::CiOf) -> Res<usize> {
    core.ci_rerun(&of).await.map_err(err)
}

/// « Envoyer à un agent »: a failed job and the end of its log go to an agent of the project.
#[tauri::command]
pub async fn ci_log_to_agent(
    core: CoreState<'_>,
    of: crate::branchci::CiOf,
    job: Option<String>,
    check: String,
    url: Option<String>,
    agent_id: String,
) -> Res<()> {
    core.ci_log_to_agent(&of, job.as_deref(), &check, url.as_deref(), &agent_id)
        .await
        .map_err(err)
}

/// « Merger » / « Merger quand c'est vert » on a ticket « En revue » (ESC-62).
#[tauri::command]
pub async fn ticket_pr_merge(
    core: CoreState<'_>,
    id: String,
    when_green: bool,
) -> Res<crate::ticketprs::MergeHow> {
    core.ticket_pr_merge(&id, when_green).await.map_err(err)
}

#[tauri::command(async)]
pub fn ticket_pr_stop_waiting(core: CoreState, id: String) -> Res<()> {
    core.ticket_pr_stop_waiting(&id).map_err(err)
}

/// « Terminer quand même »: a ticket whose pull request was closed without a merge is done.
#[tauri::command(async)]
pub fn ticket_finish_anyway(core: CoreState, id: String) -> Res<()> {
    core.ticket_finish_anyway(&id).map_err(err)
}

/// « Remettre à faire »: a ticket whose pull request was closed without a merge goes back to do.
#[tauri::command]
pub async fn ticket_pr_back_to_todo(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_pr_back_to_todo(&id).await.map_err(err)
}

/// « L'agent corrige » on a ticket « En revue » whose CI failed (ESC-60): its agent gets the
/// failed jobs and the end of their logs, its worktree made again from its branch.
#[tauri::command]
pub async fn ticket_pr_fix_ci(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_pr_fix_ci(&id).await.map_err(err)
}

/// « L'agent corrige les retours » on a ticket « En revue » (ESC-61): its agent gets the review's
/// comments not resolved that came since its last push of fixes. On a click only.
#[tauri::command]
pub async fn ticket_pr_fix_reviews(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_pr_fix_reviews(&id).await.map_err(err)
}

/// « L'agent met à jour la branche » on a ticket « En revue » in conflict with its target (ESC-61).
#[tauri::command]
pub async fn ticket_pr_update_branch(core: CoreState<'_>, id: String) -> Res<()> {
    core.ticket_pr_update_branch(&id).await.map_err(err)
}

#[tauri::command(async)]
pub fn board_set(core: CoreState, project_id: String, settings: BoardSettings) -> Res<Project> {
    core.board_set(&project_id, settings).map_err(err)
}

/// « En parallèle » of a project's Kanban (ESC-620): its bound, the ceiling imposed and where it comes from, and what
/// the machine holds; a server's for a server's space (served by the remote API).
#[tauri::command(async)]
pub fn board_capacity(
    core: CoreState,
    project_id: Option<String>,
) -> Res<crate::parallel::Capacity> {
    core.board_capacity(project_id.as_deref()).map_err(err)
}

/// « Reprendre maintenant » in the board's header: the autopilot's pause is lifted.
#[tauri::command(async)]
pub fn autopilot_resume(core: CoreState) {
    core.autopilot_resume();
}

#[tauri::command]
pub async fn git_branches(core: CoreState<'_>, project_id: String) -> Res<Vec<String>> {
    core.git_branches(&project_id).await.map_err(err)
}

#[tauri::command]
pub async fn agent_prepare_launch(core: CoreState<'_>, id: String) -> Res<()> {
    core.agent_prepare_launch(&id).await.map_err(err)
}

/// « Lancer » in the test modal: the user read `recipe`, the agent's recipe as the modal showed it,
/// and lets it run. Refused when the agent's recipe is no longer that one.
#[tauri::command(async)]
pub fn test_recipe_approve(core: CoreState, agent_id: String, recipe: TestRecipe) -> Res<()> {
    core.approve_recipe(&agent_id, recipe).map_err(err)
}

/// Runs a step of an agent's recipe ("prep" or "run", its index) in its own read-only terminal,
/// like a launch command, with the system's default shell and the reserved ports exported. One
/// whose agent was archived, deleted or put to validation meanwhile is stopped at once, and the
/// error tells why. A recipe the user did not approve (`test_recipe_approve`) runs nothing.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn test_run_start(
    core: CoreState,
    agent_id: String,
    kind: String,
    index: usize,
    cols: u16,
    rows: u16,
    cursor_row: Option<u16>,
    output: TermChannel,
) -> Res<TermInfo> {
    let spec = core.test_run_spec(&agent_id, &kind, index).map_err(err)?;
    let project_id = core
        .agent(&agent_id)
        .map_err(err)?
        .lock()
        .meta
        .project_id
        .clone();
    // Its project's launch off (ESC-658): nothing runs.
    core.part_check(&project_id, crate::parts::Part::Launch)?;
    let settings = core.settings.read().clone();
    let shells = pty::detect_shells(&settings);
    let sh = shells.first().ok_or_else(no_shell)?;
    let info = TermInfo {
        id: new_id(),
        project_id,
        name: spec.name,
        shell: sh.id.clone(),
    };
    // A step of the agent's recipe: under its Windows barrier when it has one (WB-4).
    let fence = core
        .launch_fence(&agent_id, std::path::Path::new(&sh.path))
        .map_err(err)?;
    let launch = Launch {
        info,
        shell: sh,
        cwd: &spec.cwd,
        env: spec.env,
        command: &spec.command,
        fence,
    };
    let info = spawn_launch(
        core.inner(),
        &settings,
        launch,
        (cols, rows),
        cursor_row,
        output,
    )?;
    core.track_test_run(&agent_id, &info.id, &info.name)
        .map_err(err)?;
    core.telemetry.track(Event::TestRunStarted);
    Ok(info)
}

/// The `.isola.toml` of the agent's worktree, whole, as `isola up` will read it: what the test modal
/// shows before the services start.
#[tauri::command(async)]
pub fn isola_config(core: CoreState, agent_id: String) -> Res<String> {
    core.isola_config(&agent_id).map_err(err)
}

/// « Lancer » in the test modal of an agent whose services isola runs: the user read `config` and the
/// address to open `open`. Refused when the file or the address is no longer what the modal showed.
#[tauri::command(async)]
pub fn isola_approve(core: CoreState, agent_id: String, config: String, open: String) -> Res<()> {
    core.approve_isola(&agent_id, config, open).map_err(err)
}

/// The services isola runs for the agent's worktree, with their addresses.
#[tauri::command]
pub async fn isola_services(
    core: CoreState<'_>,
    agent_id: String,
) -> Res<Vec<crate::isola::Service>> {
    core.isola_services(&agent_id).await.map_err(err)
}

/// Stops the services isola runs for the agent's worktree.
#[tauri::command]
pub async fn isola_down(core: CoreState<'_>, agent_id: String) -> Res<()> {
    core.isola_down(&agent_id).await.map_err(err)
}

/// The setup and teardown Claude suggests for the project's worktrees, from what it reads of it.
#[tauri::command]
pub async fn suggest_worktree_steps(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::worktrees::WorktreeSuggestion> {
    core.suggest_worktree_steps(&project_id).await.map_err(err)
}

/// The launch commands Claude suggests for the project, from what it reads of it (nothing is saved), with how many it gave that were refused.
#[tauri::command]
pub async fn suggest_run_commands(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::worktrees::RunSuggestion> {
    core.suggest_run_commands(&project_id).await.map_err(err)
}

/// The same, for the folder of a project not made yet (the new project's assistant).
#[tauri::command]
pub async fn suggest_worktree_steps_at(
    core: CoreState<'_>,
    path: String,
) -> Res<crate::worktrees::WorktreeSuggestion> {
    core.suggest_worktree_steps_at(&path).await.map_err(err)
}

/// The same, for the folder of a project not made yet (the new project's assistant).
#[tauri::command]
pub async fn suggest_run_commands_at(
    core: CoreState<'_>,
    path: String,
) -> Res<crate::worktrees::RunSuggestion> {
    core.suggest_run_commands_at(&path).await.map_err(err)
}

/// Looks for a newer release, through the network settings as they are now. `manual`: the user
/// asked, a failure is shown whatever the checks before it did; else it is kept quiet until it goes
/// on. A failure is an answer (`failed`, with its cause), not an error of the command.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn update_check(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    updates: State<'_, crate::updates::Updates>,
    manual: bool,
) -> Res<crate::updates::Checked> {
    if !crate::offline::allows(crate::offline::Flow::Updates) {
        // « Mode hors ligne » (ESC-596): nothing asked; said to the user who asked alone.
        return Ok(crate::updates::Checked::Failed {
            trouble: crate::updates::Trouble {
                message: crate::offline::refusal(crate::i18n::ui()),
                show: manual,
                page: None,
            },
        });
    }
    let settings = core.settings.read().clone();
    Ok(crate::updates::check(&app, &settings, &updates, manual).await)
}

/// « Mode hors ligne » (ESC-596): whether the four flows are stopped, and whether by a policy of this device.
#[tauri::command]
pub fn offline_state() -> crate::offline::State {
    crate::offline::read_again();
    crate::offline::state()
}

/// Downloads the update found as `id`, its signature checked, and keeps it until it installs. A
/// download that fails reads latest.json again and is tried once more before it is told (`failed`,
/// with its cause and the release's page, for the browser), under the rule of `update_check`
/// for `manual`.
#[tauri::command]
pub async fn update_download(
    updates: State<'_, crate::updates::Updates>,
    id: u32,
    manual: bool,
) -> Res<crate::updates::Downloaded> {
    Ok(updates.downloaded(id, manual).await)
}

/// « Redémarrer maintenant »: the update downloaded installs, the app stopped cleanly first, and
/// the app starts again on it.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn update_restart(app: tauri::AppHandle) -> Res<()> {
    crate::updates::restart_now(app).await.map_err(err)
}

/// « Plus tard »: the automatic restart planned is called off.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn update_postpone(app: tauri::AppHandle) {
    crate::updates::postpone(&app);
}

/// What the window says of itself for an automatic restart: a modal open, a test launch being
/// prepared, its last key or mouse input.
#[tauri::command]
pub fn update_presence(
    updates: State<crate::updates::Updates>,
    presence: crate::updates::Presence,
) {
    updates.set_presence(presence);
}

/// The update found as `id` is no longer offered.
#[tauri::command]
pub fn update_close(updates: State<crate::updates::Updates>, id: u32) {
    updates.free(id);
}

/// One HTTP request to `url` (http or https only) without proxy, 2 s at most: true for any
/// answer.
#[tauri::command]
pub async fn http_ready(core: CoreState<'_>, url: String, agent_id: Option<String>) -> Res<bool> {
    // The probe of a launch of a project whose launch is off (ESC-658): none.
    if let Some(p) = agent_id
        .as_deref()
        .and_then(|a| core.agent(a).ok())
        .map(|h| h.lock().meta.project_id.clone())
    {
        if !core.part_on(&p, crate::parts::Part::Launch) {
            return Ok(false);
        }
    }
    let up = crate::testlaunch::http_ready(&url).await;
    // An agent's test launch answers: said on the facts' bus (PLG-5).
    if let (true, Some(a)) = (up, agent_id) {
        core.test_run_ready(&a, &url);
    }
    Ok(up)
}

// ---------- code hosts ----------

#[tauri::command]
pub async fn forges(core: CoreState<'_>) -> Res<crate::forge::connect::ForgesView> {
    Ok(core.forges_view().await)
}

#[tauri::command]
pub async fn forge_check(core: CoreState<'_>) -> Res<crate::forge::connect::ForgesView> {
    Ok(core.forge_check().await)
}

#[tauri::command]
pub async fn forge_connect(
    core: CoreState<'_>,
    form: crate::forge::connect::ForgeForm,
) -> Res<crate::forge::connect::ForgesView> {
    let r = core.forge_connect(form).await.map_err(err);
    // An account there: the CI of the targets and the pull requests read at once (ESC-63).
    if r.is_ok() {
        core.wake_ticket_prs();
        // A host known by its account only (a GitLab of its own) is a project's code host now (ESC-390).
        core.hub.emit(crate::model::UiEvent::CodeHosts);
    }
    r
}

#[tauri::command]
pub async fn forge_disconnect(
    core: CoreState<'_>,
    host: String,
) -> Res<crate::forge::connect::ForgesView> {
    let r = core.forge_disconnect(&host).await.map_err(err);
    core.hub.emit(crate::model::UiEvent::CodeHosts);
    r
}

/// The project's code host (ESC-390): none without a remote on a host whose plugin is on.
#[tauri::command]
pub async fn project_code_host(
    core: CoreState<'_>,
    project_id: String,
) -> Res<Option<crate::forge::connect::CodeHost>> {
    Ok(core.project_code_host(&project_id).await)
}

#[tauri::command]
pub async fn forge_guess(core: CoreState<'_>, url: String) -> Res<Option<String>> {
    core.forge_guess(&url).await.map_err(err)
}

#[tauri::command]
pub fn forge_token_page(core: CoreState, kind: String, url: String) -> Res<String> {
    core.forge_token_page(&kind, &url).map_err(err)
}

// ---------- external ticket systems ----------

#[tauri::command]
pub async fn integration_connect(
    core: CoreState<'_>,
    service: Service,
    account: Account,
) -> Res<AccountView> {
    let r = core
        .integration_connect(service, account)
        .await
        .map_err(err);
    // github.com's account is its code host's too: the CI of the targets read at once (ESC-63).
    if r.is_ok() && service == Service::GITHUB {
        core.wake_ticket_prs();
    }
    let service = telemetry::service(service);
    counted(&core, Event::IntegrationConnected { service }, r)
}

#[tauri::command]
pub fn integration_disconnect(
    core: CoreState,
    service: Service,
    account: Option<String>,
) -> Res<Vec<AccountView>> {
    core.integration_disconnect(service, account.as_deref().unwrap_or(""))
        .map_err(err)
}

#[tauri::command]
pub async fn integration_containers(
    core: CoreState<'_>,
    service: Service,
    account: Option<String>,
    project_id: Option<String>,
) -> Res<Vec<Container>> {
    core.integration_containers(
        service,
        account.as_deref().unwrap_or(""),
        project_id.as_deref(),
    )
    .await
    .map_err(err)
}

#[tauri::command]
pub async fn integration_states(
    core: CoreState<'_>,
    service: Service,
    account: Option<String>,
    container: String,
) -> Res<StatesView> {
    core.integration_states(service, account.as_deref().unwrap_or(""), &container)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn integration_issues(
    core: CoreState<'_>,
    project_id: String,
    service: Service,
    text: String,
    filters: Vec<String>,
    page: Option<String>,
) -> Res<IssuePage> {
    let q = Query {
        text,
        filters,
        label: None,
        page,
    };
    core.integration_issues(&project_id, service, q)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn integration_import(
    core: CoreState<'_>,
    project_id: String,
    issues: Vec<ExternalIssue>,
    max_loops: u32,
) -> Res<Vec<Ticket>> {
    let service = issues.first().map(|i| telemetry::service(i.service));
    let r = core
        .integration_import(&project_id, issues, max_loops)
        .await
        .map_err(err);
    match service {
        Some(service) => counted(&core, Event::TicketsImported { service }, r),
        None => r,
    }
}

/// « Resynchroniser » (the ⚠ of an imported ticket's card): its failed syncs go again at once.
#[tauri::command]
pub async fn integration_resync(core: CoreState<'_>, ticket_id: String) -> Res<()> {
    core.integration_resync(&ticket_id).await.map_err(err)
}

/// The MCP server (« Claude et les agents peuvent piloter Escouade »): running or not, its port, why it failed.
// Off the main thread: a start waiting for its port is no reason for the window to wait.
#[tauri::command(async)]
pub fn mcp_status(core: CoreState) -> crate::mcp::McpStatus {
    core.mcp.status()
}

/// The MCP server's activity log, oldest first (the last 200 entries).
#[tauri::command]
pub fn mcp_activity(core: CoreState) -> Vec<crate::mcp::activity::ActivityEntry> {
    core.mcp.activity.entries()
}

/// « Effacer » of the MCP activity log.
#[tauri::command]
pub fn mcp_clear_activity(core: CoreState) {
    core.mcp.activity.clear();
}

/// « Les agents peuvent piloter Escouade » turned on or off: saved at once, not through the
/// settings modal's draft (it writes into the config of each account of every harness installed,
/// which « Annuler » could not take back). The declaration follows by itself (`mcp_declare_status`, `mcpDeclared`).
#[tauri::command(async)]
pub fn mcp_set_enabled(core: CoreState, enabled: bool) -> Res<()> {
    core.set_mcp_enabled(enabled).map_err(err)?;
    if enabled {
        core.track(Event::McpEnabled);
    }
    Ok(())
}

/// The first launch's journey (ESC-504) as the window shows it: open at a new installation's first start, or left half-way.
#[tauri::command(async)]
pub fn onboarding_view(core: CoreState) -> crate::onboarding::OnboardingView {
    core.onboarding_view()
}

/// A gesture on the journey: a station done or passed, « Tout passer », its end, « Refaire le premier lancement ».
#[tauri::command(async)]
pub fn onboarding_act(
    core: CoreState,
    act: crate::onboarding::Act,
) -> crate::onboarding::OnboardingView {
    core.onboarding_act(act)
}

/// What « Ce que tu veux brancher » offers (ESC-512): the sources of tickets, the voice services, the code hosts, read
/// in the registry, the seed and the installed plugins, with what a policy denies.
#[tauri::command(async)]
pub fn onboarding_offers(core: CoreState) -> Vec<crate::onboarding::Offer> {
    core.onboarding_offers()
}

/// A thing chosen on a card of « Ce que tu veux brancher » (ESC-512): its plugin from the seed, with no network, and
/// nothing else; its view, or why it is refused.
#[tauri::command(async)]
pub fn onboarding_need(
    core: CoreState,
    kind: crate::model::Hookup,
    id: String,
) -> Result<Option<crate::plugins::PluginView>, crate::plugins::Refusal> {
    core.onboarding_need(kind, &id)
}

/// The station of the first project (ESC-505) reads a folder: there, written to, a test command it can run.
#[tauri::command(async)]
pub fn onboarding_folder(path: String) -> crate::onboarding::FolderCheck {
    let node = crate::onboarding::on_path("node");
    crate::onboarding::check_folder(std::path::Path::new(path.trim()), node)
}

/// « Cloner » of the station of the first project: a repository by its address, into `parent/folder`.
#[tauri::command]
pub async fn onboarding_clone(
    url: String,
    parent: String,
    folder: String,
) -> crate::onboarding::Cloned {
    crate::onboarding::clone(&url, std::path::Path::new(parent.trim()), &folder).await
}

/// « Un projet de démonstration »: the demonstration written on this machine, without the network, and opened as a
/// project (the one there already, when it is).
#[tauri::command]
pub async fn demo_create(core: CoreState<'_>, color: String) -> Res<Project> {
    core.demo_create(&color).await.map_err(err)
}

/// « Supprimer » of the demonstration's band: its project, its agents and its folder gone; refused for any other project.
#[tauri::command]
pub async fn demo_remove(core: CoreState<'_>, id: String) -> Res<()> {
    core.demo_remove(&id).await.map_err(err)
}

/// The assistant of the features (F-2, ESC-559) as the window shows it: open by itself at the first window of the version
/// that brings the switches, what is used, the features a later version brought.
#[tauri::command(async)]
pub fn features_tour_view(core: CoreState) -> crate::features::TourView {
    core.features_tour_view()
}

/// A gesture on the assistant of the features: ended or passed, features met in the window of the novelties.
#[tauri::command(async)]
pub fn features_tour_act(
    core: CoreState,
    act: crate::features::TourAct,
) -> crate::features::TourView {
    core.features_tour_act(act)
}

/// The discovery of the features (ESC-506) as the window shows it. `microphones`: those the window found (`voice_info`),
/// None when it cannot tell.
#[tauri::command(async)]
pub fn discover_view(core: CoreState, microphones: Option<usize>) -> crate::discover::DiscoverView {
    core.discover_view(microphones)
}

/// A gesture on the discovery: seen by the window, « Écarter », « Remettre », « Tout masquer », a bubble shown, the
/// band « Nouveau dans la … » closed.
#[tauri::command(async)]
pub fn discover_act(
    core: CoreState,
    act: crate::discover::Act,
    microphones: Option<usize>,
) -> crate::discover::DiscoverView {
    core.discover_act(act, microphones)
}

/// The proposal of a feature switched off to show now, if any (F-3, ESC-558), for a client whose screen shows the agents
/// `visible` (never during their turn); the proposals set apart for good. A client of the remote API shows its core's.
#[tauri::command]
pub async fn feature_offer(
    core: CoreState<'_>,
    visible: Option<Vec<String>>,
) -> Res<crate::offers::OfferView> {
    Ok(core.feature_offer(&visible.unwrap_or_default()).await)
}

/// A gesture on a proposal: shown, « Activer », « Pas maintenant », « Ne plus proposer », « Reproposer ».
#[tauri::command(async)]
pub fn feature_offer_act(
    core: CoreState,
    act: crate::offers::OfferAct,
) -> Res<crate::offers::OfferView> {
    core.feature_offer_act(act).map_err(err)
}

/// The proposals as they are, without one to show: those set apart for good (Réglages › Fonctionnalités).
#[tauri::command(async)]
pub fn feature_offers(core: CoreState) -> crate::offers::OfferView {
    core.feature_offers()
}

/// The answer to « Statistiques d’usage », at the first start.
#[tauri::command(async)]
pub fn telemetry_set(core: CoreState, consent: bool) -> Res<()> {
    core.set_telemetry(consent).map_err(err)
}

/// Where the server stands in each active account of each harness installed: declared, or why not
/// and the command to run (or the entry to paste) by hand, its token hidden. Asked when the window
/// shows it: a harness installed since, or a file changed by hand, is seen to by a new run, which
/// the window hears of (`mcpDeclared`).
#[tauri::command]
pub fn mcp_declare_status(core: CoreState) -> Vec<crate::mcp::install::Declaration> {
    core.declare_in_harnesses();
    core.mcp.declared()
}

/// The command that declares the server by hand in the account, with the real token: asked for
/// when the user copies it, never sent with the state.
#[tauri::command(async)]
pub fn mcp_manual_command(core: CoreState, account: String) -> Res<String> {
    core.mcp_manual_command(&account).map_err(err)
}

// ---------------------------------------------------------------------------------------------
// Dictation (`voice`).

type VoiceState<'a> = State<'a, Arc<crate::voice::Voice>>;

/// What Réglages › Voix lists: the microphones and the models (which are downloaded).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    devices: Vec<crate::voice::source::Device>,
    models: Vec<crate::voice::models::ModelView>,
}

#[tauri::command(async)]
pub fn voice_info(voice: VoiceState) -> VoiceInfo {
    VoiceInfo {
        devices: voice.devices(),
        models: voice.models(),
    }
}

/// The settings' choice for a dictation: microphone, model, and the language Whisper is told;
/// on line, the service and its key, from the keychain, and the client of the proxy of the settings.
fn voice_choice(
    settings: &Settings,
    secrets: &dyn crate::integrations::secrets::SecretStore,
    catalog: &crate::voice::online_catalog::CatalogStore,
) -> Result<crate::voice::Choice, crate::voice::VoiceError> {
    let online = crate::voice::online::spec_of(settings, secrets, catalog)?;
    Ok(crate::voice::Choice {
        device: settings.voice.device.clone(),
        model: settings.voice.model.clone(),
        language: crate::voice::whisper_language(&settings.voice.language, i18n::ui()),
        online,
    })
}

fn voice_err(e: crate::voice::VoiceError) -> String {
    e.message(i18n::ui(), std::env::consts::OS)
}

/// Starts listening, on the microphone and with the model of the settings; or says the model is
/// to be downloaded first. Off the main thread: macOS asks the user for the microphone the first
/// time, and the answer waits for them.
#[tauri::command(async)]
pub fn voice_start(core: CoreState, voice: VoiceState) -> Res<crate::voice::Started> {
    // The feature Voix off (F-1).
    core.feature_check(crate::features::Feature::Voice)?;
    // The dictation turned off by this device's policy (TS-12).
    core.locks
        .read()
        .check_dictation()
        .map_err(|e| e.to_string())?;
    let choice =
        voice_choice(&core.settings.read(), &*core.secrets, &voice.catalog).map_err(voice_err)?;
    voice.start(&choice).map_err(voice_err)
}

/// Stops listening and gives the text heard (empty when nothing was said), transcribed on a
/// thread of its own. `target`, where it goes ("composer", "terminal", "ticket"), only for the
/// usage statistics, which never hold the text.
#[tauri::command]
pub async fn voice_stop(
    core: CoreState<'_>,
    voice: VoiceState<'_>,
    session: u64,
    target: String,
) -> Res<String> {
    let v = voice.inner().clone();
    let text = tauri::async_runtime::spawn_blocking(move || v.stop(session))
        .await
        .map_err(|e| e.to_string())?
        .map_err(voice_err)?;
    if !text.is_empty() {
        let target = match target.as_str() {
            "terminal" => "terminal",
            "ticket" => "ticket",
            _ => "composer",
        };
        let settings = core.settings.read().voice.clone();
        // On line, the service stands for the model: never the key nor the text.
        let (model, online_model) = match crate::voice::online_provider(&settings) {
            Some(p) => {
                let chosen = settings
                    .online_models
                    .get(p.id())
                    .map(String::as_str)
                    .unwrap_or("");
                let (m, _) = voice.catalog.checked_model(
                    p,
                    crate::voice::online_catalog::Purpose::Transcribe,
                    chosen,
                );
                (p.id(), Some(m))
            }
            None => (
                crate::voice::models::find(&settings.model)
                    .map(|m| m.id)
                    .unwrap_or(crate::voice::models::DEFAULT_MODEL),
                None,
            ),
        };
        core.track(Event::DictationUsed {
            target,
            model,
            online_model,
        });
    }
    Ok(text)
}

/// Réglages › Voix: the services of « En ligne » whose key is in the keychain (never the keys).
#[tauri::command(async)]
pub fn voice_online_keys(core: CoreState) -> Vec<String> {
    let settings = core.settings.read().clone();
    crate::voice::online::usable_keys(&settings, &*core.secrets)
}

/// Réglages › Voix and the accounts of Mistral Vibe: the Mistral account's key by its end, or the Vibe account the voice
/// goes by (ESC-327).
#[tauri::command(async)]
pub fn voice_mistral_key(core: CoreState) -> crate::voice::online::MistralKey {
    crate::voice::online::mistral_state(&core.settings.read())
}

/// Keeps the key of `service` in the system's keychain, read back to check; never in a file: a
/// keychain that refuses it (or none, on Linux) leaves it unsaved, and says so.
#[tauri::command(async)]
pub fn voice_online_key_set(core: CoreState, service: String, key: String) -> Res<()> {
    // A key given to a service of the first hand: its plugin from the seed if it is not installed (ESC-373).
    core.need_voice_plugin(&service);
    crate::voice::online::save_key(&*core.secrets, &service, &key)
}

/// Forgets the key of `service`.
#[tauri::command(async)]
pub fn voice_online_key_delete(core: CoreState, service: String) -> Res<()> {
    crate::voice::online::delete_key(&*core.secrets, &service)
}

/// Réglages › Voix: the models and the voices of `service` (ESC-132). What was listed is kept; `refresh`, or nothing
/// listed yet with a key kept, reads its API again with the key (only the key goes).
#[tauri::command]
pub async fn voice_online_catalog(
    core: CoreState<'_>,
    voice: VoiceState<'_>,
    service: String,
    refresh: bool,
) -> Res<crate::voice::online_catalog::ServiceCatalog> {
    let svc = crate::voice::service::find(&service)
        .ok_or_else(|| format!("unknown service {service}"))?;
    let p = crate::voice::online::Provider::of(&svc.id());
    let kept = voice.catalog.get(p);
    if !refresh && kept.is_some() {
        return Ok(svc.catalog(kept.as_ref(), None));
    }
    let settings = core.settings.read().clone();
    let spec = match crate::voice::online::keyed(p, &settings, &*core.secrets) {
        Ok(s) => s,
        // No key: the documentation's, said only when asked.
        Err(e) => {
            let error = refresh.then(|| voice_err(e));
            return Ok(svc.catalog(kept.as_ref(), error));
        }
    };
    match svc.list(&spec).await {
        Ok(listed) => {
            if let Err(e) = voice.catalog.put(p, &listed) {
                log::warn!("voice: the catalog of {} not kept: {e:#}", p.label());
            }
            Ok(svc.catalog(Some(&listed), None))
        }
        Err(e) => Ok(svc.catalog(kept.as_ref(), Some(e.message(i18n::kit(i18n::ui()))))),
    }
}

/// Escape, or the field dictated into gone: the listening and the transcription stop, nothing
/// given.
#[tauri::command]
pub fn voice_cancel(voice: VoiceState) {
    voice.cancel();
}

/// « Tester » of Réglages › Voix (ESC-665): listens to `device` (empty: the system's) as the conversation's detector
/// hears it at `sensitivity`, its levels in `UiEvent::Voice` (`meter`); nothing of the sound kept nor sent. Off the
/// main thread: macOS may ask for the microphone first.
#[tauri::command(async)]
pub fn voice_meter_start(
    voice: VoiceState,
    device: String,
    sensitivity: i32,
    silence_ms: u32,
) -> Res<u64> {
    voice
        .meter_start(&device, sensitivity, silence_ms)
        .map_err(voice_err)
}

/// The slider of « Sensibilité du micro » moved while the tester listens: its line moves at once.
#[tauri::command]
pub fn voice_meter_set(voice: VoiceState, session: u64, sensitivity: i32) {
    voice.meter_set(session, sensitivity);
}

/// « Arrêter », or the page left.
#[tauri::command]
pub fn voice_meter_stop(voice: VoiceState, session: u64) {
    voice.meter_stop(session);
}

/// Downloads a model (its progress in `UiEvent::Voice`), through the proxy of the settings.
#[tauri::command]
pub async fn voice_download(core: CoreState<'_>, voice: VoiceState<'_>, model: String) -> Res<()> {
    let client = crate::voice::models::client(&core.settings.read()).map_err(err)?;
    voice.download(&client, &model).await.map_err(err)
}

#[tauri::command]
pub fn voice_download_cancel(voice: VoiceState, model: String) {
    voice.cancel_download(&model);
}

/// « Effacer le modèle »: its file goes (it is downloaded again at the next dictation).
#[tauri::command(async)]
pub fn voice_delete_model(voice: VoiceState, model: String) -> Res<()> {
    voice.delete_model(&model).map_err(err)
}

// ---------------------------------------------------------------------------------------------
// The voice conversation (`voice::conversation`, `voice::speech`, ESC-97).

/// The language a conversation is held in: Whisper's, when it is one the voices speak, else the interface's.
pub(crate) fn speech_lang(settings: &Settings) -> &'static str {
    match crate::voice::whisper_language(&settings.voice.language, i18n::ui()).as_str() {
        "fr" => "fr",
        "en" => "en",
        _ => match i18n::ui() {
            i18n::Lang::Fr => "fr",
            i18n::Lang::En => "en",
        },
    }
}

fn speak_options(settings: &Settings, voice: &str) -> crate::voice::speech::SpeakOptions {
    let s = &settings.voice.speech;
    crate::voice::speech::SpeakOptions {
        speaker: s.speakers.get(voice).copied().unwrap_or(0),
        rate: if s.rate.is_finite() {
            s.rate.clamp(0.5, 2.0)
        } else {
            1.0
        },
    }
}

/// What a conversation is held with, from `settings`, and its language.
pub(crate) fn conv_choice(
    settings: &Settings,
    secrets: &dyn crate::integrations::secrets::SecretStore,
    catalog: &crate::voice::online_catalog::CatalogStore,
) -> (crate::voice::conversation::ConvChoice, &'static str) {
    let lang = speech_lang(settings);
    let id = settings.voice.speech.voice(lang);
    // « Voix générée par » a service on line (ESC-132), with the key of its dictation.
    let online = crate::voice::online_speech::resolve(settings, secrets, catalog, lang);
    // « Transcription : En ligne » (ESC-134): each sentence goes to the service of the dictation, told its language.
    let (transcription, transcription_error) =
        match crate::voice::online::spec_of(settings, secrets, catalog) {
            Ok(spec) => (spec, None),
            Err(e) => (None, Some(e)),
        };
    let language = if transcription.is_some() || transcription_error.is_some() {
        crate::voice::whisper_language(&settings.voice.language, i18n::ui())
    } else {
        lang.to_string()
    };
    let choice = crate::voice::conversation::ConvChoice {
        device: settings.voice.device.clone(),
        model: settings.voice.model.clone(),
        language,
        transcription,
        transcription_error,
        speak: speak_options(settings, &id),
        volume: settings.voice.speech.volume.clamp(0.0, 1.0),
        silence_ms: settings.voice.speech.silence_ms,
        sensitivity: settings.voice.speech.sensitivity,
        voice: id,
        online: online.online,
        online_error: online.error,
        online_notice: online.notice,
    };
    (choice, lang)
}

/// Réglages › Voix: the conversation's voices (which are downloaded), and whether the app can speak here.
#[tauri::command(async)]
pub fn speech_info(voice: VoiceState) -> crate::voice::SpeechInfo {
    voice.speech_info()
}

/// The Overseer's screen starts talking (ESC-468): as `conversation_start`, but never while this device's policy turns
/// the dictation off (TS-12): its voice is cut too.
#[tauri::command(async)]
pub fn overseer_voice_start(
    core: CoreState,
    voice: VoiceState,
) -> Res<crate::voice::conversation::ConvStarted> {
    core.locks
        .read()
        .check_dictation()
        .map_err(|e| e.to_string())?;
    conversation_start(core, voice)
}

/// Starts a conversation with the settings' microphone, model and voice; or says what is to be downloaded first.
#[tauri::command(async)]
pub fn conversation_start(
    core: CoreState,
    voice: VoiceState,
) -> Res<crate::voice::conversation::ConvStarted> {
    // The feature Voix off (F-1).
    core.feature_check(crate::features::Feature::Voice)?;
    let (choice, lang) = conv_choice(&core.settings.read(), &*core.secrets, &voice.catalog);
    // The engine and the model that read, never the text: Piper and its voice, or the service and its model.
    let (engine, model, id) = match &choice.online {
        Some(o) => (
            o.spec.provider.id(),
            o.choice.model.clone(),
            o.choice.voice.clone(),
        ),
        None => ("piper", "piper".to_string(), choice.voice.clone()),
    };
    let started = voice.conversation_start(choice).map_err(voice_err)?;
    if matches!(
        started,
        crate::voice::conversation::ConvStarted::Listening { .. }
    ) {
        core.track(Event::VoiceConversation {
            lang,
            voice: id,
            engine,
            model,
        });
    }
    Ok(started)
}

#[tauri::command]
pub fn conversation_listen(voice: VoiceState, session: u64) {
    voice.conversation_listen(session);
}

#[tauri::command]
pub fn conversation_hold(voice: VoiceState, session: u64) {
    voice.conversation_hold(session);
}

/// Reads `text` aloud; the number of the reading, which its end and its barge-in carry.
#[tauri::command]
pub fn conversation_say(voice: VoiceState, session: u64, text: String) -> Res<u64> {
    voice.conversation_say(session, &text).map_err(voice_err)
}

/// « Raccourci global » of Réglages › Overseer (ESC-468): registered, then kept; refused when another app holds it.
#[tauri::command(async)]
pub fn overseer_shortcut_set(core: CoreState, shortcut: String) -> Res<()> {
    core.overseer_shortcut_set(&shortcut).map_err(err)
}

/// The Overseer's shortcut pressed, in a sandbox only (the end-to-end tests): the system's keys are not reached there.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn overseer_hotkey_press(app: tauri::AppHandle) -> Res<()> {
    if crate::paths::sandbox_dir().is_none() {
        return Err("only in a sandbox".into());
    }
    crate::hotkey::pressed(&app);
    Ok(())
}

/// Ends the sentence being said at once (ESC-468, the Overseer's Space let go): sent, or dropped (Escape).
#[tauri::command]
pub fn conversation_end(voice: VoiceState, session: u64, send: bool) {
    voice.conversation_end(session, send);
}

#[tauri::command]
pub fn conversation_stop(voice: VoiceState) {
    voice.conversation_stop();
}

/// A sentence said in the conversation, sent to the agent with the instruction to end with a passage to be read.
#[tauri::command]
pub async fn conversation_send(core: CoreState<'_>, id: String, text: String) -> Res<()> {
    // The Overseer's screen talks with it (ESC-468): a message of the user « dit », kept for its instructions.
    if core.is_overseer(&id) {
        core.locks
            .read()
            .check_dictation()
            .map_err(|e| e.to_string())?;
        return core.overseer_said(&text).await.map(|_| ()).map_err(err);
    }
    let r = core.send_spoken(&id, text).await.map_err(err);
    counted(&core, Event::MessageSent, r)
}

/// Downloads a voice (its progress in `UiEvent::Voice`), through the proxy of the settings.
#[tauri::command]
pub async fn speech_download(core: CoreState<'_>, voice: VoiceState<'_>, id: String) -> Res<()> {
    let client = crate::voice::models::client(&core.settings.read()).map_err(err)?;
    voice.download_voice(&client, &id).await.map_err(err)
}

#[tauri::command]
pub fn speech_download_cancel(voice: VoiceState, id: String) {
    voice.cancel_voice_download(&id);
}

#[tauri::command(async)]
pub fn speech_delete(voice: VoiceState, id: String) -> Res<()> {
    voice.delete_voice(&id).map_err(err)
}

/// « Écouter »: a sentence read in the voice `id`, with the settings' pace and volume (and `speaker`, for a voice that
/// has several). Returns once it is heard.
#[tauri::command(async)]
pub fn speech_preview(
    core: CoreState,
    voice: VoiceState,
    id: String,
    speaker: Option<u32>,
) -> Res<()> {
    let settings = core.settings.read().clone();
    let mut opts = speak_options(&settings, &id);
    if let Some(s) = speaker {
        opts.speaker = s;
    }
    let lang = crate::voice::speech::catalog::find(&id)
        .map(|v| v.lang.as_str())
        .unwrap_or("fr");
    voice
        .preview(
            &id,
            preview_text(lang),
            &opts,
            settings.voice.speech.volume.clamp(0.0, 1.0),
        )
        .map_err(err)
}

/// « ▶ Écouter » on line (ESC-132): a sentence read by `service` with `model` and `voice_id` in `lang`, at the
/// settings' pace and volume. Returns once it is heard; a voice the service refuses is said at once, with its answer.
#[tauri::command(async)]
pub fn speech_preview_online(
    core: CoreState,
    voice: VoiceState,
    service: String,
    model: String,
    voice_id: String,
    lang: String,
) -> Res<()> {
    let settings = core.settings.read().clone();
    let p =
        crate::voice::online::find(&service).ok_or_else(|| format!("unknown service {service}"))?;
    let spec = crate::voice::online::keyed(p, &settings, &*core.secrets)
        .map_err(voice_err)?
        .with_model(&model);
    let lang = if lang == "en" { "en" } else { "fr" };
    let choice = crate::voice::online_speech::SpeakChoice {
        model: spec.model.clone(),
        voice: voice_id.trim().to_string(),
        lang: lang.into(),
        rate: if settings.voice.speech.rate.is_finite() {
            settings.voice.speech.rate.clamp(0.5, 2.0)
        } else {
            1.0
        },
    };
    voice
        .preview_online(
            &spec,
            &choice,
            preview_text(lang),
            settings.voice.speech.volume.clamp(0.0, 1.0),
        )
        .map_err(|e| e.message(i18n::kit(i18n::ui())))
}

fn preview_text(lang: &str) -> &'static str {
    if lang == "fr" {
        "Bonjour ! C’est la voix qui te lira les réponses de tes agents dans Escouade."
    } else {
        "Hello! This is the voice that will read your agents’ answers to you in Escouade."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_not_opened_is_marked_for_the_window_to_offer_its_folder() {
        let e = crate::sentfiles::not_run(Lang::Fr, "a.msc", crate::sentfiles::Why::Program);
        let text = err(e);
        assert!(
            text.starts_with("not-opened|« a.msc » est un programme"),
            "{text}"
        );
        assert_eq!(err(anyhow::anyhow!("autre")), "autre");
    }

    #[test]
    fn the_refusals_of_a_terminal_read_in_english() {
        use crate::i18n::Lang::{En, Fr};
        assert_eq!(shell_not_found(En, "zsh"), "shell “zsh” not found");
        assert_eq!(shell_not_found(Fr, "zsh"), "shell « zsh » introuvable");
    }

    #[test]
    fn the_commands_of_the_background_tasks_are_in_the_handler_the_window_calls() {
        // A command that is written and not listed there is never reachable from the window: the single list of
        // the commands (`remoteapi::list`, ESC-478) makes the IPC's handler.
        for name in ["stop_bg_task", "task_output"] {
            assert_eq!(
                crate::remoteapi::list::IPC
                    .iter()
                    .filter(|n| **n == name)
                    .count(),
                1,
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn adding_a_folder_is_counted_as_a_project_created_unless_a_history_came_back() {
        let h = crate::core_tests::harness("commands-project-counted");
        h.core.set_telemetry(true).unwrap();
        let created = || {
            h.core
                .telemetry
                .pending()
                .iter()
                .filter(|e| e["eventName"] == "project_created")
                .count()
        };
        let (p, r) = h.project(false).await;
        assert_eq!(created(), 0, "the core itself counts nothing");

        // A new project is counted; so is the next one.
        assert!(project_added(&h.core, Ok((p.clone(), false))).is_ok());
        assert_eq!(created(), 1);
        assert!(project_added(&h.core, Ok((p.clone(), false))).is_ok());
        assert_eq!(created(), 2);
        // One that was refused is not, and neither is a history that came back.
        assert!(project_added(&h.core, Err("non".into())).is_err());
        assert!(project_added(&h.core, Ok((p.clone(), true))).is_ok());
        assert_eq!(created(), 2);

        // What the core says of a real adding: a blank project, then the same folder closed and
        // added again.
        let (_, back) = h
            .core
            .add_project(
                &r.to_string_lossy(),
                "",
                "oklch(0.7 0.1 20)",
                false,
                None,
                false,
                None,
            )
            .await
            .unwrap();
        assert!(!back);
        h.core.remove_project(&p.id, false).await.unwrap();
        let (again, back) = h
            .core
            .add_project(
                &r.to_string_lossy(),
                "",
                "oklch(0.7 0.1 20)",
                false,
                None,
                true,
                None,
            )
            .await
            .unwrap();
        assert!(back && again.id == p.id);
    }
}

/// The project's shared memory (ESC-255), as « Mémoire partagée » of its settings lists it.
#[tauri::command(async)]
pub fn memory_list(core: CoreState, project_id: String) -> Res<Vec<crate::memory::Memory>> {
    core.memories(&project_id).map_err(err)
}

/// « Oublier » of a memory, in the project's settings.
#[tauri::command]
pub async fn memory_forget(core: CoreState<'_>, project_id: String, name: String) -> Res<()> {
    core.forget_memory(&project_id, &name).await.map_err(err)
}

/// What Claude Code remembers of the project, offered once: none once offered.
#[tauri::command(async)]
pub fn claude_memory_offer(
    core: CoreState,
    project_id: String,
) -> Res<Vec<crate::memory::Offered>> {
    core.claude_memory_offer(&project_id).map_err(err)
}

/// « Reprendre » the memories ticked (none: « Pas maintenant »); the offer is not made again.
#[tauri::command]
pub async fn claude_memory_take(
    core: CoreState<'_>,
    project_id: String,
    names: Vec<String>,
) -> Res<Project> {
    core.claude_memory_take(&project_id, &names)
        .await
        .map_err(err)
}

/// The shared memory of a project of a team on its server (TS-10), as Réglages › Projets › Équipe › Mémoire partagée shows it:
/// what this member's agents read with its provenance, the proposals to keep or set aside, what was withdrawn, the
/// quarantines.
#[tauri::command]
pub async fn team_memory_view(
    core: CoreState<'_>,
    project_id: String,
) -> Res<crate::teammemory::TeamMemoryView> {
    core.team_memory_view(&project_id).await.map_err(err)
}

/// « Retirer » or « Garder » a memory whose removal a tool proposed (ESC-647).
#[tauri::command]
pub async fn team_memory_decide_removal(
    core: CoreState<'_>,
    project_id: String,
    id: String,
    remove: bool,
) -> Res<crate::teammemory::TeamMemoryView> {
    core.team_memory_decide_removal(&project_id, &id, remove)
        .await
        .map_err(err)
}

/// « Garder » (`keep`) or « Écarter » a proposed memory of the team: its author or an administrator, in the window
/// alone.
#[tauri::command]
pub async fn team_memory_decide(
    core: CoreState<'_>,
    project_id: String,
    id: String,
    keep: bool,
) -> Res<crate::teammemory::TeamMemoryView> {
    core.team_memory_decide(&project_id, &id, keep)
        .await
        .map_err(err)
}

/// A quarantine of the team's memory (an administrator's): its preview (`apply` false), or the rule written.
#[tauri::command]
pub async fn team_memory_quarantine(
    core: CoreState<'_>,
    project_id: String,
    rule: crate::teammemory::Rule,
    apply: bool,
) -> Res<crate::teammemory::QuarantinePreview> {
    core.team_memory_quarantine(&project_id, rule, apply)
        .await
        .map_err(err)
}

/// « Lever la quarantaine » (an administrator's).
#[tauri::command]
pub async fn team_memory_lift(
    core: CoreState<'_>,
    project_id: String,
    rule_id: String,
) -> Res<crate::teammemory::TeamMemoryView> {
    core.team_memory_lift(&project_id, &rule_id)
        .await
        .map_err(err)
}

/// The memories a ticket's agent proposed (its key), to keep or set aside at its validation.
#[tauri::command]
pub async fn team_memory_of_ticket(
    core: CoreState<'_>,
    project_id: String,
    key: String,
) -> Res<Vec<crate::teammemory::Entry>> {
    core.team_memory_of_ticket(&project_id, &key)
        .await
        .map_err(err)
}

/// « Valider les souvenirs des agents » (C14-B), unless the team imposes it.
#[tauri::command(async)]
pub fn team_memory_set_review(core: CoreState, project_id: String, on: bool) -> Res<Project> {
    core.team_memory_set_review(&project_id, on).map_err(err)
}

/// The links `escouade://` not yet taken (STORE-11): what they ask, for the window, once.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn deep_links_take(inbox: State<'_, crate::deeplink::Inbox>) -> Vec<crate::deeplink::DeepLink> {
    inbox.take()
}

// ---------- The team server (TS-3, `teams`) ----------

type TeamsState<'a> = State<'a, Arc<crate::teams::Teams>>;

/// The teams of this data folder, as the window shows them.
#[tauri::command]
pub async fn team_list(teams: TeamsState<'_>) -> Res<Vec<crate::teams::TeamView>> {
    Ok(teams.list().await)
}

/// Creates a team: the server's address, a token only for a server that still asks one (else none: a refusal is said in
/// words), a name, and the organisation's
/// escrow key if any (the team's half of it, `escouade-escrow-team:2:`, and who holds it). Gives the 24 words of the
/// recovery key, shown once.
#[tauri::command]
pub async fn team_create(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    server: String,
    token: Option<String>,
    name: String,
    escrow_public: Option<String>,
    escrow_holder: Option<String>,
) -> Res<crate::teams::Created> {
    let escrow = match (escrow_public, escrow_holder) {
        (Some(p), Some(h)) if !p.trim().is_empty() => Some((p, h)),
        (Some(p), None) if !p.trim().is_empty() => {
            return Err("Dis qui détient la clé de séquestre.".into())
        }
        _ => None,
    };
    let created = teams
        .create(&server, token.as_deref().unwrap_or(""), &name, escrow)
        .await?;
    // A team of one's own: the discovery « Ton équipe » is done (ESC-506).
    core.discover_done(crate::model::Discovery::Team);
    Ok(created)
}

/// A new escrow key pair for the organisation: the team's half (its public key and the anchor of its wraps), and its
/// secret to give to whoever holds it.
#[tauri::command]
pub fn team_escrow_new(teams: TeamsState<'_>, holder: String) -> Res<crate::teams::EscrowPair> {
    teams.escrow_new(&holder)
}

/// Three of the 24 words typed back (their places from 0): true when they are right.
#[tauri::command]
pub fn team_confirm_words(
    teams: TeamsState<'_>,
    team: String,
    typed: Vec<(usize, String)>,
) -> Res<bool> {
    teams.confirm_words(&team, &typed)
}

/// A new recovery key for the team (an administrator's): its 24 words, shown once.
#[tauri::command]
pub async fn team_new_recovery(teams: TeamsState<'_>, team: String) -> Res<Vec<String>> {
    escouade_team::client::patiently(teams.new_recovery(&team)).await
}

/// Invites a new member: `member` or `admin`, for `hours` (72 by default), one use.
#[tauri::command]
pub async fn team_invite(
    teams: TeamsState<'_>,
    team: String,
    role: String,
    hours: Option<u64>,
) -> Res<crate::teams::InviteView> {
    escouade_team::client::patiently(teams.invite(&team, &role, hours)).await
}

/// The QR code of another device of one's own (an hour).
#[tauri::command]
pub async fn team_own_device(teams: TeamsState<'_>, team: String) -> Res<crate::teams::InviteView> {
    escouade_team::client::patiently(teams.own_device(&team)).await
}

/// « Les mots sont les mêmes » (SR2-08): admits the request of one of this device's invitations, with the six words
/// shown and compared with the invitee's screen. The desktop's only: no admission at a distance.
#[tauri::command]
pub async fn team_admit(
    teams: TeamsState<'_>,
    team: String,
    invitation: String,
    words: Vec<String>,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.admit(&team, &invitation, &words)).await
}

/// « Les mots diffèrent » (SR2-08): the request refused, the invitation cancelled, the administrators told.
#[tauri::command]
pub async fn team_refuse(
    teams: TeamsState<'_>,
    team: String,
    invitation: String,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.refuse(&team, &invitation)).await
}

/// What an invitation link says, before joining: its server, the team's six words.
#[tauri::command]
pub fn team_join_preview(teams: TeamsState<'_>, link: String) -> Res<crate::teams::JoinPreview> {
    teams.join_preview(&link)
}

#[tauri::command]
pub async fn team_join(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    link: String,
    name: String,
) -> Res<crate::teams::TeamView> {
    let team = teams.join(&link, &name).await?;
    core.discover_done(crate::model::Discovery::Team);
    Ok(team)
}

/// Shows a short code for another device of one's own, or, `service`, for a machine of the team (OE-1: an
/// administrator's « Inscrire une machine de l'équipe »; typed on the machine).
#[tauri::command]
pub async fn team_pair_start(
    teams: TeamsState<'_>,
    team: String,
    service: Option<bool>,
) -> Res<crate::teams::PairView> {
    teams.pair_start(&team, service.unwrap_or(false)).await
}

/// « Retirer la machine » (OE-1): an administrator takes a machine of the team out, as a device is revoked. The
/// desktop's only, as an admission: never at a distance, and no tool of the MCP server gives or takes the role.
#[tauri::command]
pub async fn team_machine_remove(
    teams: TeamsState<'_>,
    team: String,
    machine: String,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.remove_machine(&team, &machine)).await
}

/// The members of the team (TU-2): their names, their devices with their type and last passage, their role.
#[tauri::command]
pub async fn team_members(
    teams: TeamsState<'_>,
    team: String,
) -> Res<Vec<crate::teams::TeamMemberView>> {
    teams.members(&team).await
}

/// « Changer le rôle » (TU-2): an entry of the signed journal, an administrator's. The desktop's only, as an admission.
#[tauri::command]
pub async fn team_set_role(
    teams: TeamsState<'_>,
    team: String,
    member: String,
    role: String,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.set_role(&team, &member, &role)).await
}

/// « Retirer » on a person of Membres (ESC-910), the team code replaced with it when `new_code`. An administrator's, the
/// desktop's only, as an admission: no tool of the MCP server does it.
#[tauri::command]
pub async fn team_member_remove(
    teams: TeamsState<'_>,
    team: String,
    member: String,
    new_code: bool,
) -> Res<crate::teams::MemberRemoved> {
    escouade_team::client::patiently(teams.remove_member(&team, &member, new_code)).await
}

/// Membres › « Code d'équipe » (MT-5): the code as this device last read it, its link; an administrator's alone reads
/// the code. The desktop's only, as an admission.
#[tauri::command]
pub async fn team_code(teams: TeamsState<'_>, team: String) -> Res<crate::teams::TeamCodeView> {
    teams.code_of(&team).await
}

/// « Nouveau code » (the first, or one that retires the one before), « Désactiver », the role or the expiry of the code
/// (`gesture`: `new`, `settings`, `disable`), and « Vérifier chaque arrivée » (`verify`, with `on`). An
/// administrator's gesture, the desktop's only.
#[tauri::command]
pub async fn team_code_change(
    teams: TeamsState<'_>,
    team: String,
    gesture: String,
    role: Option<escouade_team::crypto::Arrival>,
    expiry: Option<escouade_team::teamcode::Expiry>,
    on: Option<bool>,
) -> Res<crate::teams::TeamCodeView> {
    use crate::teams::CodeGesture;
    let role = role.unwrap_or_default();
    let gesture = match gesture.as_str() {
        "new" => CodeGesture::New {
            role,
            expiry: expiry.unwrap_or(escouade_team::teamcode::Expiry::Never),
        },
        "settings" => CodeGesture::Settings { role, expiry },
        "disable" => CodeGesture::Disable,
        "verify" => CodeGesture::Verify(on.unwrap_or(false)),
        _ => return Err("Ce geste du code d'équipe n'existe pas.".to_string()),
    };
    // A gesture: a passing 429 is waited out, where its first reading was refused at once (two teams made in a row).
    escouade_team::client::patiently(teams.code_change(&team, gesture)).await
}

/// « Rejoindre avec un code » (MT-6): the team the code opens on its server, before anything is asked of it.
#[tauri::command]
pub async fn team_code_card(
    teams: TeamsState<'_>,
    server: String,
    code: String,
) -> Res<crate::teams::CodeCardView> {
    escouade_team::client::patiently(teams.code_card(&server, &code)).await
}

/// « Demander à entrer » (MT-6): the request bound to the code, its name and message sealed for the administrators.
/// `words`: the team's six words, as the newcomer compared them; asked of a code typed (ESC-910).
#[tauri::command]
pub async fn team_ask_by_code(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    server: String,
    code: String,
    name: String,
    message: String,
    words: Option<Vec<String>>,
) -> Res<crate::teams::TeamView> {
    let team = escouade_team::client::patiently(teams.ask_by_code(
        &server,
        &code,
        &name,
        &message,
        words.as_deref(),
    ))
    .await?;
    core.discover_done(crate::model::Discovery::Team);
    Ok(team)
}

/// « Annuler la demande » (MT-6), and the removal of one that is over.
#[tauri::command]
pub async fn team_ask_cancel(teams: TeamsState<'_>, team: String) -> Res<()> {
    teams.ask_cancel(&team).await
}

/// « Faire entrer » (MT-6): a request by the team code, let in by an administrator in front of the desktop. `words`
/// is the suite chosen among the three when the team verifies each arrival, empty for « Aucune de ces suites ».
#[tauri::command]
pub async fn team_request_admit(
    teams: TeamsState<'_>,
    team: String,
    request: String,
    words: Option<String>,
) -> Res<crate::teams::EntryAnswer> {
    escouade_team::client::patiently(teams.request_admit(&team, &request, words.as_deref())).await
}

/// « Refuser », and « Refuser et bloquer ce compte » (MT-6). The desktop's: a phone refuses from « À toi ».
#[tauri::command]
pub async fn team_request_refuse(
    teams: TeamsState<'_>,
    team: String,
    request: String,
    block: bool,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.request_refuse(&team, &request, block)).await
}

/// « Refuser toutes celles de l'ancien code » (MT-6). The desktop's.
#[tauri::command]
pub async fn team_requests_refuse_old(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.requests_refuse_old(&team)).await
}

#[tauri::command]
pub async fn team_pair_step(teams: TeamsState<'_>, team: String) -> Res<crate::teams::PairView> {
    teams.pair_step(&team).await
}

#[tauri::command]
pub fn team_pair_cancel(teams: TeamsState<'_>, team: String) {
    teams.pair_cancel(&team)
}

/// « Ajouter un appareil à mon compte » (MT-8): a short code for this device's account on a team server.
#[tauri::command]
pub async fn team_account_pair_start(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::AccountPairView> {
    teams.account_pair_start(&server).await
}

/// One step of the account's code: the try read, the answer sent, then the new device's requests and its six words. The
/// desktop's only, as the admission it leads to (ESC-909).
#[tauri::command]
pub async fn team_account_pair_step(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::AccountPairView> {
    teams.account_pair_step(&server).await
}

#[tauri::command]
pub async fn team_account_pair_cancel(teams: TeamsState<'_>, server: String) -> Res<()> {
    teams.account_pair_cancel(&server).await;
    Ok(())
}

/// « Les mots sont les mêmes » for a new device of the account (MT-8): admitted in every team of the account. The
/// desktop's only, as an admission (SR2-08).
#[tauri::command]
pub async fn team_account_pair_admit(
    teams: TeamsState<'_>,
    server: String,
    words: Vec<String>,
) -> Res<crate::teams::AccountPairView> {
    teams.account_pair_admit(&server, &words).await
}

/// « Les mots diffèrent »: nothing admitted, the invitations of the code cancelled, the new device out of the account.
#[tauri::command]
pub async fn team_account_pair_refuse(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::AccountPairView> {
    teams.account_pair_refuse(&server).await
}

/// The new device: it joins the account of the other by the code it shows, and every team of that account.
#[tauri::command]
pub async fn team_account_join(
    teams: TeamsState<'_>,
    server: String,
    code: String,
) -> Res<crate::teams::AccountJoinView> {
    teams.account_join(&server, &code).await
}

/// « Retirer » a device of the account (MT-8): out of every team, refused by the server. The desktop's only, as an
/// admission.
#[tauri::command]
pub async fn team_account_remove_device(
    teams: TeamsState<'_>,
    server: String,
    device: String,
) -> Res<crate::teams::ServerAccountView> {
    teams.account_remove_device(&server, &device).await
}

/// The new device, by the short code shown on the other.
#[tauri::command]
pub async fn team_pair_join(
    teams: TeamsState<'_>,
    server: String,
    code: String,
    name: String,
) -> Res<crate::teams::TeamView> {
    teams.pair_join(&server, &code, &name).await
}

/// Brings a team back by its recovery key: the server's address, the operator's token, the 24 words and the six words
/// of the team (both from the rescue sheet), without those `choice` takes out of the state `team_recover_look` showed.
#[tauri::command]
pub async fn team_recover(
    teams: TeamsState<'_>,
    server: String,
    token: String,
    words: String,
    team_words: String,
    name: String,
    choice: Option<crate::teams::RecoverChoice>,
) -> Res<crate::teams::Created> {
    let choice = choice.unwrap_or_default();
    let back = teams.recover(&server, &token, &words, &team_words, &name, &choice);
    escouade_team::client::patiently(back).await
}

/// What a recovery would bring back: the date of the state found on the server, its members and their devices. Nothing is
/// written.
#[tauri::command]
pub async fn team_recover_look(
    teams: TeamsState<'_>,
    server: String,
    token: String,
    words: String,
    team_words: String,
) -> Res<crate::teams::FoundTeamView> {
    escouade_team::client::patiently(teams.recover_look(&server, &token, &words, &team_words)).await
}

/// Reads the team's stream now (« Réessayer » under an alarm).
#[tauri::command]
pub async fn team_sync(teams: TeamsState<'_>, team: String) -> Res<crate::teams::TeamView> {
    teams.sync(&team).await
}

/// Whether the team's server answers, and how many changes of this device wait to go (TS-5, §2.5): « Hors ligne · 3
/// changements en attente ». Shown by TS-4 and TS-6.
#[tauri::command]
pub async fn team_sync_status(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::SyncStatusView> {
    teams.status(&team).await
}

/// Where a team's project keeps its shared memory (TS-9, TS-10): the team's choice, the repository's files left.
#[tauri::command]
pub async fn team_docs_status(
    core: CoreState<'_>,
    id: String,
) -> Res<crate::teamdocs::TeamDocsView> {
    core.team_docs_view(&id).await.map_err(err)
}

/// « La mémoire sur le serveur d'équipe » (`server`) or « dans le dépôt » (TS-9, C4-B); `journal`: a teammate's
/// journal to follow, for a project that has none yet.
#[tauri::command]
pub async fn team_docs_choose(
    core: CoreState<'_>,
    id: String,
    server: bool,
    journal: Option<String>,
) -> Res<crate::teamdocs::TeamDocsView> {
    core.team_docs_choose(&id, server, journal)
        .await
        .map_err(err)
}

/// Removes a project's snapshot found unreadable from the team's server (an administrator's, SR2-01).
#[tauri::command]
pub async fn team_remove_snapshot(
    teams: TeamsState<'_>,
    team: String,
    project: String,
    upto: u64,
) -> Res<crate::teams::TeamView> {
    teams.remove_snapshot(&team, &project, upto).await
}

/// Hides the alert of a project's snapshot put aside on this device (SR2-01).
#[tauri::command]
pub async fn team_dismiss_snapshot(
    teams: TeamsState<'_>,
    team: String,
    project: String,
    upto: u64,
) -> Res<crate::teams::TeamView> {
    teams.dismiss_snapshot(&team, &project, upto).await
}

/// « Quitter l'équipe » (MT-4): every device of this account goes out of it; its copies stay here until
/// « Retirer de cet appareil ». Refused to the last administrator.
#[tauri::command]
pub async fn team_leave(teams: TeamsState<'_>, team: String) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.leave(&team)).await
}

/// « Effacer l'équipe » (MT-4), an administrator's: its name typed back, then everything its server keeps of it goes.
#[tauri::command]
pub async fn team_delete(
    teams: TeamsState<'_>,
    team: String,
    name: String,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.delete(&team, &name)).await
}

/// Forgets the team on this device.
#[tauri::command]
pub async fn team_forget(teams: TeamsState<'_>, team: String) -> Res<()> {
    teams.forget(&team).await
}

/// « Retirer le serveur » of this device (MT-3): its teams and the device's key for its account go from this device, the
/// account keeps its teams on the server.
#[tauri::command]
pub async fn team_forget_server(teams: TeamsState<'_>, server: String) -> Res<()> {
    teams.forget_server(&server).await
}

/// This device's account on a team server (`GET /v2/me`, MT-3): its devices, and its teams with its role in each.
#[tauri::command]
pub async fn team_server_account(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::ServerAccountView> {
    escouade_team::client::patiently(teams.server_account(&server)).await
}

// ---------- « Gérer le serveur » of a team server (MT-10) ----------

/// The team servers this device's account owns or operates, and what waits there for them (as last read).
#[tauri::command]
pub async fn team_servers_managed(teams: TeamsState<'_>) -> Res<Vec<crate::teams::ManagedServer>> {
    Ok(teams.managed())
}

/// « Gérer le serveur »: what the server says of itself to its owner and its operators (403 to any other account).
#[tauri::command]
pub async fn team_server_manage(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::ServerManageView> {
    escouade_team::client::patiently(teams.server_manage(&server)).await
}

/// The policy and the quotas of the server.
#[tauri::command]
pub async fn team_server_policy(
    teams: TeamsState<'_>,
    server: String,
    policy: crate::teams::ServerPolicyAsk,
) -> Res<crate::teams::ServerManageView> {
    escouade_team::client::patiently(teams.server_policy_set(&server, &policy)).await
}

/// An operator named or no longer (the owner's), an account allowed to make teams or no longer.
#[tauri::command]
pub async fn team_server_role(
    teams: TeamsState<'_>,
    server: String,
    account: String,
    role: String,
    on: bool,
) -> Res<crate::teams::ServerManageView> {
    escouade_team::client::patiently(teams.server_role_set(&server, &account, &role, on)).await
}

/// A team of the server suspended, served again, bounded or erased (`act`: `suspend`, `resume`, `quota`, `erase`).
#[tauri::command]
pub async fn team_server_team(
    teams: TeamsState<'_>,
    server: String,
    team: String,
    act: String,
    quota: Option<u64>,
    confirm: Option<String>,
) -> Res<crate::teams::ServerManageView> {
    escouade_team::client::patiently(teams.server_team_act(
        &server,
        &team,
        &act,
        quota,
        confirm.as_deref(),
    ))
    .await
}

/// A recovery granted or refused, a blocking entry removed or left.
#[tauri::command]
pub async fn team_server_settle(
    teams: TeamsState<'_>,
    server: String,
    id: String,
    grant: bool,
) -> Res<()> {
    escouade_team::client::patiently(teams.server_settle(&server, &id, grant)).await
}

/// « Renouveler le certificat » of a team server: the fingerprint pinned from now on.
#[tauri::command]
pub async fn team_server_rotate(teams: TeamsState<'_>, server: String) -> Res<String> {
    escouade_team::client::patiently(teams.server_rotate(&server)).await
}

/// Whether a newer version of the team server is out, and how this one takes it.
#[tauri::command]
pub async fn team_server_update(
    teams: TeamsState<'_>,
    server: String,
) -> Res<crate::teams::TeamServerUpdateView> {
    escouade_team::client::patiently(teams.server_update(&server)).await
}

/// « Mettre à jour » a team server that does it itself.
#[tauri::command]
pub async fn team_server_update_to(
    teams: TeamsState<'_>,
    server: String,
    to: Option<String>,
) -> Res<crate::teams::TeamServerUpdateView> {
    escouade_team::client::patiently(teams.server_update_to(&server, to)).await
}

/// « Sauvegarder » a team server into a file of this computer, its owner's alone.
#[tauri::command]
pub async fn team_server_backup(
    teams: TeamsState<'_>,
    server: String,
    path: String,
) -> Res<crate::teams::TeamServerTransfer> {
    escouade_team::client::patiently(teams.server_backup(&server, &path)).await
}

/// « Restaurer une sauvegarde » on a new team server, its owner's alone.
#[tauri::command]
pub async fn team_server_restore(
    teams: TeamsState<'_>,
    server: String,
    path: String,
) -> Res<crate::teams::TeamServerTransfer> {
    escouade_team::client::patiently(teams.server_restore(&server, &path)).await
}

/// Where the backup or the restoration of a team server is.
#[tauri::command]
pub async fn team_server_transfer(
    teams: TeamsState<'_>,
    server: String,
) -> Res<Option<crate::teams::TeamServerTransfer>> {
    Ok(teams.server_transfer(&server))
}

/// The new certificate of a team server installed again, proved by the fingerprint of its log.
#[tauri::command]
pub async fn team_server_reprove(teams: TeamsState<'_>, server: String, pasted: String) -> Res<()> {
    teams.reprove(&server, &pasted).await
}

/// « Récupérer une équipe »: asks who runs the server; no token is ever shown.
#[tauri::command]
pub async fn team_recovery_ask(
    teams: TeamsState<'_>,
    server: String,
    team: String,
    pasted: Option<String>,
) -> Res<crate::teams::RecoveryPendingView> {
    escouade_team::client::patiently(teams.recovery_ask(&server, &team, pasted.as_deref())).await
}

/// The recoveries this device asked for, with the operator's answer.
#[tauri::command]
pub async fn team_recoveries(teams: TeamsState<'_>) -> Res<Vec<crate::teams::RecoveryPendingView>> {
    Ok(teams.recoveries().await)
}

/// A recovery granted: the 24 words and the team's six words bring it back on this device.
#[tauri::command]
pub async fn team_recover_asked(
    teams: TeamsState<'_>,
    id: String,
    words: String,
    team_words: String,
    name: String,
    choice: Option<crate::teams::RecoverChoice>,
) -> Res<crate::teams::Created> {
    let choice = choice.unwrap_or_default();
    let back = teams.recover_asked(&id, &words, &team_words, &name, &choice);
    escouade_team::client::patiently(back).await
}

/// The state a recovery granted would bring back (`team_recover_look`).
#[tauri::command]
pub async fn team_recover_look_asked(
    teams: TeamsState<'_>,
    id: String,
    words: String,
    team_words: String,
) -> Res<crate::teams::FoundTeamView> {
    escouade_team::client::patiently(teams.recover_look_asked(&id, &words, &team_words)).await
}

/// A recovery asked, forgotten on this device.
#[tauri::command]
pub async fn team_recovery_forget(teams: TeamsState<'_>, id: String) -> Res<()> {
    teams.recovery_forget(&id).await
}

/// « Demander à l'opérateur de la retirer »: the entry that blocks the team, by one of its administrators.
#[tauri::command]
pub async fn team_ask_drop(
    teams: TeamsState<'_>,
    team: String,
    project: Option<String>,
    seq: u64,
) -> Res<crate::teams::TeamView> {
    escouade_team::client::patiently(teams.ask_drop(&team, project.as_deref(), seq)).await
}

/// The audit key of the team's server inscribed in its register, read from the server: an administrator's.
#[tauri::command]
pub async fn team_audit_inscribe_server(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teamauditor::MachineView> {
    escouade_team::client::patiently(teams.audit_inscribe_server(&team)).await?;
    crate::teamauditor::machine_view(core.inner(), &team).await
}

// ---------- The administrator's circuit breaker (TS-15) ----------

/// A team's breakers with what its revocation list withdraws (TS-14), which the circuit breaker reads.
fn with_withdrawn(
    core: &CoreState<'_>,
    view: Res<crate::teams::BreakersView>,
) -> Res<crate::teams::BreakersView> {
    let mut view = view?;
    view.withdrawn = core
        .team_withdrawn(&view.team)
        .into_iter()
        .map(|(id, reason)| crate::teams::WithdrawnView { id, reason })
        .collect();
    Ok(view)
}

/// A team's circuit breakers as this device read them: those in force, those lifted, what was refused, and what the
/// team's revocation list withdraws.
#[tauri::command]
pub async fn team_breakers(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::BreakersView> {
    with_withdrawn(&core, teams.breakers(&team).await)
}

/// The other devices of the team online now: what the confirmation of a breaker says will stop.
#[tauri::command]
pub async fn team_breaker_online(teams: TeamsState<'_>, team: String) -> Res<usize> {
    teams.breaker_online(&team).await
}

/// An administrator sets a circuit breaker (its scope, what it takes out, its reason), signed by this device. No tool of
/// the MCP server does it.
#[tauri::command]
pub async fn team_breaker_set(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    ask: crate::teams::BreakerAsk,
) -> Res<crate::teams::BreakersView> {
    with_withdrawn(&core, teams.breaker_set(&team, ask).await)
}

/// An administrator lifts a circuit breaker in force. No tool of the MCP server does it.
#[tauri::command]
pub async fn team_breaker_lift(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    breaker: String,
    by: String,
) -> Res<crate::teams::BreakersView> {
    with_withdrawn(&core, teams.breaker_lift(&team, &breaker, &by).await)
}

/// « Réessayer » after an alarm of a team's breakers.
#[tauri::command]
pub async fn team_breakers_retry(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::BreakersView> {
    with_withdrawn(&core, teams.breakers_retry(&team).await)
}

// ---------- The costs and the quotas of the team (TS-16) ----------

/// The table of a team's costs: every device's totals on an administrator's device, this device's own on a member's,
/// with the rules of the team and its budgets weighed.
#[tauri::command]
pub async fn team_costs(core: CoreState<'_>, team: String) -> Res<crate::teamcosts::TeamCostsView> {
    core.team_costs_view(&team).await.map_err(err)
}

/// The member saw that the team sees its totals by day, « par membre » (C15): they carry its name from now on.
#[tauri::command]
pub fn team_costs_ack(core: CoreState<'_>, team: String) {
    core.team_costs_ack(&team);
}

/// The teams « par membre » whose screen this device's member has not seen yet: `[id, name]`.
#[tauri::command]
pub fn team_costs_untold(core: CoreState<'_>) -> Vec<(String, String)> {
    core.team_costs_untold()
}

/// What a start in a project is told of the budgets of its team (80 % or more of one), none otherwise.
#[tauri::command]
pub fn team_cost_notice(
    core: CoreState<'_>,
    project: String,
) -> Option<crate::teamcosts::CostNotice> {
    core.team_cost_notice(&project)
}

/// Sends this device's totals of every team now, then weighs the budgets (« Envoyer maintenant »).
#[tauri::command]
pub async fn team_costs_send(core: CoreState<'_>) -> Res<()> {
    core.inner().clone().team_costs_pass(true).await;
    Ok(())
}

// ---------- The audit of the stations (AU-4) ----------

/// « Ce que l'audit de l'équipe reçoit de ce poste »: whether the team's audit is on, the sorts of facts a station says,
/// what waits, and the last facts that went, as they went.
#[tauri::command]
pub async fn team_audit(core: CoreState<'_>, team: String) -> Res<crate::teamaudit::AuditOf> {
    crate::teamaudit::audit_of(core.inner(), &team).await
}

/// Switches the team's audit on or off, from an emitter's device (AU-5 gives it its screen): a debug build's alone
/// until then, for the e2e.
#[tauri::command]
pub async fn team_audit_switch(
    teams: TeamsState<'_>,
    team: String,
    on: bool,
) -> Res<crate::teamaudit::AuditOf> {
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    teams
        .audit_switch(&team, on)
        .await
        .map(|v| crate::teamaudit::AuditOf::of(&v))
}

// ---------- The audit machine (AU-5) ----------

/// Réglages › Équipe › Audit: whether the team's audit is on and who switched it, what goes out (for every member);
/// for the device that emits it, its outputs and what it did last, the projects it does not follow.
#[tauri::command]
pub async fn team_audit_machine(
    core: CoreState<'_>,
    team: String,
) -> Res<crate::teamauditor::MachineView> {
    crate::teamauditor::machine_view(core.inner(), &team).await
}

/// Sets the audit machine's outputs and switches the team's audit on or off: this device's alone, when it emits the
/// team's audit (its machine, else an administrator's). A pass runs at once: « l'audit est allumé » goes in the journal.
#[tauri::command]
pub async fn team_audit_machine_set(
    core: CoreState<'_>,
    team: String,
    config: crate::teamauditor::MachineConfig,
) -> Res<crate::teamauditor::MachineView> {
    crate::teamauditor::machine_set(core.inner(), &team, config).await
}

/// The keys `escouade-audit verify --keys` reads (the emitters' and the server's, as the journal says them) and the
/// checkpoints read from the team's stream (`--checkpoints`).
#[tauri::command]
pub async fn team_audit_exports(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teamauditor::Exports> {
    let (keys, heads) = teams.audit_exports(&team).await?;
    Ok(crate::teamauditor::Exports {
        keys,
        checkpoints: heads.join("\n"),
    })
}

/// Inscribes the team server's audit key (`escouade-team-server audit-key`) in the journal: an administrator.
#[tauri::command]
pub async fn team_audit_server_key(
    core: CoreState<'_>,
    team: String,
    emitter: String,
    public: String,
) -> Res<crate::teamauditor::MachineView> {
    let teams = core
        .teams_link()
        .ok_or_else(|| "Les équipes ne sont pas prêtes.".to_string())?;
    teams.audit_server_key(&team, &emitter, &public).await?;
    crate::teamauditor::machine_view(core.inner(), &team).await
}

// ---------- The team's thread and its Overseer (OE-4) ----------

/// The screen « Overseer d'équipe »: the discussion, the actions and their « Annuler », the instructions with their
/// author, where the Overseer runs and the machines it may run on.
#[tauri::command]
pub async fn team_overseer_thread(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::OverseerScreen> {
    teams.overseer_screen(&team).await
}

/// A message to the team's Overseer, signed by this device: a member's or an administrator's. No tool of the MCP server
/// writes in the thread in a member's name.
#[tauri::command]
pub async fn team_overseer_say(
    teams: TeamsState<'_>,
    team: String,
    text: String,
    said: Option<bool>,
    project: Option<String>,
    by: String,
) -> Res<crate::teams::OverseerScreen> {
    // A gesture: a passing 429 of the team's server is waited out (ESC-615).
    escouade_team::client::patiently(teams.overseer_say(
        &team,
        &text,
        said.unwrap_or(false),
        project,
        &by,
    ))
    .await
}

/// « Annuler » an action of the Overseer: its asker or an administrator; the machine does it.
#[tauri::command]
pub async fn team_overseer_undo(
    teams: TeamsState<'_>,
    team: String,
    action: String,
    by: String,
) -> Res<crate::teams::OverseerScreen> {
    escouade_team::client::patiently(teams.overseer_undo(&team, &action, &by)).await
}

/// « Retirer » an instruction: its author or an administrator.
#[tauri::command]
pub async fn team_overseer_withdraw(
    teams: TeamsState<'_>,
    team: String,
    directive: String,
    by: String,
) -> Res<crate::teams::OverseerScreen> {
    escouade_team::client::patiently(teams.overseer_withdraw(&team, &directive, &by)).await
}

/// « Activer l'Overseer d'équipe » on a machine of the team, or « Éteindre » (`machine` None): an administrator's alone.
#[tauri::command]
pub async fn team_overseer_switch(
    teams: TeamsState<'_>,
    team: String,
    machine: Option<String>,
    by: String,
) -> Res<crate::teams::OverseerScreen> {
    escouade_team::client::patiently(teams.overseer_switch(&team, machine, &by)).await
}

/// « Réessayer » after an alarm of the thread.
#[tauri::command]
pub async fn team_overseer_retry(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::OverseerScreen> {
    escouade_team::client::patiently(teams.overseer_retry(&team)).await
}

// ---------- The team's signed .escouade.yml (TS-13) ----------

/// The team's settings as this device read them: the version in force, the history, what waits for this device.
#[tauri::command]
pub async fn team_settings(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams.settings(&team).await
}

/// A version written in the window, read before it is signed: its file, what refuses it, the signatures it needs.
#[tauri::command]
pub fn team_settings_check(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    yaml: String,
) -> crate::teams::SettingsDraft {
    let mut draft = teams.settings_check(&team, &yaml);
    // A plugin's setting (ESC-532), judged against the manifests of this device's plugins.
    if let Some(file) = &draft.file {
        draft.warnings.extend(core.team_plugin_warnings(file));
    }
    draft
}

/// An administrator signs a version, chained to the one in force.
#[tauri::command]
pub async fn team_settings_propose(
    teams: TeamsState<'_>,
    team: String,
    yaml: String,
    note: String,
    by: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams.settings_propose(&team, &yaml, &note, &by).await
}

/// An administrator cosigns another's version (the quorum's second signature).
#[tauri::command]
pub async fn team_settings_cosign(
    teams: TeamsState<'_>,
    team: String,
    digest: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams.settings_cosign(&team, &digest).await
}

/// This device accepts a sensitive key or a command proposed, at the fingerprint the member read.
#[tauri::command]
pub async fn team_settings_consent(
    teams: TeamsState<'_>,
    team: String,
    part: String,
    key: String,
    fingerprint: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams
        .settings_consent(&team, &part, &key, &fingerprint)
        .await
}

/// This device takes its consent back.
#[tauri::command]
pub async fn team_settings_withdraw(
    teams: TeamsState<'_>,
    team: String,
    part: String,
    key: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams.settings_withdraw(&team, &part, &key).await
}

/// « Voir » on the band: the member saw the version `number`.
#[tauri::command]
pub fn team_settings_seen(teams: TeamsState<'_>, team: String, number: u64) {
    teams.settings_seen(&team, number)
}

/// « Réessayer » after an alarm of the settings.
#[tauri::command]
pub async fn team_settings_retry(
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teams::TeamSettingsView> {
    teams.settings_retry(&team).await
}

/// « Projet de l'équipe », « Rattacher à l'équipe »: what the team imposes and recommends holds for this project (or no
/// longer); attached, it joins the Kanban the team's list names and the key `team` of its `.escouade.yml` is written
/// (TS-7).
#[tauri::command]
pub async fn project_set_team(
    core: CoreState<'_>,
    project: String,
    team: Option<String>,
) -> Res<crate::model::Project> {
    match team.filter(|t| !t.trim().is_empty()) {
        Some(team) => core.team_attach(&project, &team).await,
        None => core.team_detach(&project),
    }
    .map_err(|e| format!("{e:#}"))
}

// ---------- The team's projects (TS-8) ----------

async fn team_projects_of(
    core: &Core,
    team: &str,
    of: crate::teams::CatalogOf,
) -> crate::team_projects::TeamProjectsView {
    let projects = core.projects.read().clone();
    let locals = crate::team_projects::locals(projects).await;
    crate::team_projects::combine(of, team, &locals)
}

/// The team's private store (TS-14), read from the server: its key, its namespace, its plugins, the proposals.
#[tauri::command]
pub async fn team_plugins(
    core: CoreState<'_>,
    team: String,
) -> Res<crate::teamplugins::TeamPluginsView> {
    // Opening the tab is a gesture: a passing 429 of the team's server is waited out (ESC-72).
    escouade_team::client::patiently(core.team_plugins(&team)).await
}

/// The stores of every team of this device, as last read: what the page Plugins shows of them.
#[tauri::command]
pub async fn team_plugins_all(
    core: CoreState<'_>,
) -> Res<Vec<crate::teamplugins::TeamPluginsView>> {
    Ok(core.team_plugins_all().await)
}

/// What the key's creation answers: the store, and where the backup key was written.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamKeyMade {
    view: crate::teamplugins::TeamPluginsView,
    backup: String,
}

/// An administrator makes the team's key and its backup on this machine (never the server) and declares them with the
/// namespace; the backup key's file goes to `backup_dir`, to keep elsewhere.
#[tauri::command]
pub async fn team_plugin_key_create(
    core: CoreState<'_>,
    team: String,
    namespace: String,
    password: String,
    backup_dir: String,
) -> Res<TeamKeyMade> {
    let (view, backup) = core
        .team_plugin_key_create(
            &team,
            &namespace,
            &password,
            std::path::Path::new(&backup_dir),
        )
        .await?;
    Ok(TeamKeyMade { view, backup })
}

/// Another administrator's machine takes the team's sealed key (or its backup) from a file.
#[tauri::command]
pub async fn team_plugin_key_import(
    core: CoreState<'_>,
    team: String,
    file: String,
    password: String,
) -> Res<crate::teamplugins::TeamPluginsView> {
    core.team_plugin_key_import(&team, std::path::Path::new(&file), &password)
        .await
}

/// A member proposes the plugin of a folder: the checks of the store played here, the compilation twice.
#[tauri::command]
pub async fn team_plugin_submit(
    core: CoreState<'_>,
    team: String,
    folder: String,
    tag: String,
) -> Res<crate::teamplugins::Submitted> {
    core.team_plugin_submit(&team, std::path::Path::new(&folder), &tag)
        .await
}

/// What the signature answers: this machine's checks, and the store.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSigned {
    report: escouade_plugin_cli::team::Report,
    view: crate::teamplugins::TeamPluginsView,
}

/// An administrator plays the checks again and signs a proposal by the team's key when the digests are the same.
#[tauri::command]
pub async fn team_plugin_sign(
    core: CoreState<'_>,
    team: String,
    proposal: String,
    password: String,
    compile_here: bool,
) -> Res<TeamSigned> {
    let (report, view) = core
        .team_plugin_sign(&team, &proposal, &password, compile_here)
        .await?;
    Ok(TeamSigned { report, view })
}

/// An administrator withdraws versions of a team's plugin: the team's revocation list, signed, its serial one further.
#[tauri::command]
pub async fn team_plugin_revoke(
    core: CoreState<'_>,
    team: String,
    plugin: String,
    versions: Option<Vec<String>>,
    reason: String,
    password: String,
    revoke_key: Option<String>,
) -> Res<crate::teamplugins::TeamPluginsView> {
    core.team_plugin_revoke(&team, &plugin, versions, &reason, &password, revoke_key)
        .await
}

/// « Réessayer » after an alarm of the team's store.
#[tauri::command]
pub async fn team_plugins_retry(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::teamplugins::TeamPluginsView> {
    teams.plugins_retry(&team).await?;
    escouade_team::client::patiently(core.team_plugins(&team)).await
}

/// A proposal set aside.
#[tauri::command]
pub async fn team_plugin_dismiss(
    core: CoreState<'_>,
    team: String,
    proposal: String,
) -> Res<crate::teamplugins::TeamPluginsView> {
    core.team_plugin_dismiss(&team, &proposal).await
}

/// What installing a team's plugin would do: checked again, set aside for the window of its permissions
/// (`plugin_install` installs it, the member's gesture).
#[tauri::command]
pub async fn team_plugin_inspect(
    core: CoreState<'_>,
    team: String,
    id: String,
    version: Option<String>,
) -> Result<crate::plugins::Preview, crate::plugins::Refusal> {
    core.team_plugin_inspect(&team, &id, version.as_deref())
        .await
}

/// « Projets de l'équipe »: the team's list, read from the server, next to the projects of this device.
#[tauri::command]
pub async fn team_projects(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::team_projects::TeamProjectsView> {
    let of = escouade_team::client::patiently(teams.catalog(&team)).await?;
    Ok(team_projects_of(&core, &team, of).await)
}

/// An administrator adds a project to the team's list (`project` null) or changes it, whole.
#[tauri::command]
pub async fn team_project_put(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    project: Option<String>,
    listed: escouade_team::catalog::Listed,
) -> Res<crate::team_projects::TeamProjectsView> {
    let (_, of) = teams.catalog_put(&team, project.as_deref(), listed).await?;
    Ok(team_projects_of(&core, &team, of).await)
}

/// « Partager avec l'équipe » (TU-1): the one preview: the address read from the remotes, what would be poured, the
/// team's members, what stops it and why.
#[tauri::command]
pub async fn team_share_preview(
    core: CoreState<'_>,
    project: String,
    team: String,
) -> Res<crate::teamshare::SharePreview> {
    core.team_share_preview(&project, &team)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// « Partager » (TU-1): the project in the team's list, attached, its Kanban the team's, its tickets poured; each
/// step told as it goes (`teamShare`), played again without a double. What the user does after is given, not done.
#[tauri::command]
pub async fn team_share(
    core: CoreState<'_>,
    project: String,
    team: String,
    choice: Option<crate::teamshare::ShareChoice>,
) -> Res<crate::teamshare::ShareDone> {
    core.team_share(&project, &team, choice)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// « Reprendre le partage » (TU-1): a gesture that stopped (offline, a refusal), taken up where it was.
#[tauri::command]
pub async fn team_share_resume(
    core: CoreState<'_>,
    project: String,
) -> Res<crate::teamshare::ShareDone> {
    core.team_share_resume(&project)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// What is left to the user after « Partager » (TU-4): `.escouade.yml` to commit (its diff), `.escouade/tickets/` to take
/// out of the repository. Read again when the bubble of the title bar opens on a shared project; nothing is done.
#[tauri::command]
pub async fn team_share_follow_ups(
    core: CoreState<'_>,
    project: String,
) -> Res<crate::teamshare::FollowUps> {
    let project = core.project(&project).map_err(|e| format!("{e:#}"))?;
    Ok(crate::teamshare::follow_ups(&project).await)
}

/// « Ramener en local » (MT-0): what would be written in the project's folder and what is lost; nothing is done, the
/// server is not read.
#[tauri::command]
pub async fn team_home_preview(
    core: CoreState<'_>,
    project: String,
) -> Res<crate::teamhome::HomePreview> {
    core.team_home_preview(&project)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// « Ramener en local » (MT-0): the team's project written into its folder (tickets with their ids, spec, decisions,
/// documents, memory with its provenance), its Kanban made local. The server is neither read nor written.
#[tauri::command]
pub async fn team_home(core: CoreState<'_>, project: String) -> Res<crate::teamhome::BroughtHome> {
    core.team_home(&project).await.map_err(|e| format!("{e:#}"))
}

/// « Proposer à l'équipe » (TU-3): a member proposes the project to the administrators; nothing else goes before
/// their answer.
#[tauri::command]
pub async fn team_share_propose(
    core: CoreState<'_>,
    project: String,
    team: String,
    choice: Option<crate::teamshare::ShareChoice>,
) -> Res<crate::teampropose::MyProposal> {
    core.team_share_propose(&project, &team, choice)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// The projects members proposed that wait for this administrator's answer (TU-3), every team.
#[tauri::command]
pub fn team_project_asks(core: CoreState<'_>) -> Vec<crate::teampropose::TeamProjectAsk> {
    core.team_project_asks()
}

/// An administrator answers a project a member proposed (TU-3): « Accepter », « Restreindre l'accès… » (`members`)
/// or « Refuser » (`reason`).
#[tauri::command]
pub async fn team_project_answer(
    core: CoreState<'_>,
    team: String,
    proposal: String,
    answer: crate::teampropose::ProposalAnswer,
) -> Res<()> {
    core.team_project_answer(&team, &proposal, answer)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// An administrator's « Inscrire le Kanban »: the Kanban a member proposed for a project of the list (TS-7).
#[tauri::command]
pub async fn team_project_accept_board(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    project: String,
) -> Res<crate::team_projects::TeamProjectsView> {
    core.team_accept_board(&team, &project)
        .await
        .map_err(|e| format!("{e:#}"))?;
    let of = escouade_team::client::patiently(teams.catalog(&team)).await?;
    Ok(team_projects_of(&core, &team, of).await)
}

/// An administrator takes a project out of the team's list (its clones stay).
#[tauri::command]
pub async fn team_project_remove(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    project: String,
) -> Res<crate::team_projects::TeamProjectsView> {
    let of = teams.catalog_remove(&team, &project).await?;
    Ok(team_projects_of(&core, &team, of).await)
}

/// « Réessayer » after an alarm of the team's list.
#[tauri::command]
pub async fn team_projects_retry(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
) -> Res<crate::team_projects::TeamProjectsView> {
    let of = teams.catalog_retry(&team).await?;
    Ok(team_projects_of(&core, &team, of).await)
}

/// « Cloner » in the wizard: the repositories of the project `project` of the team's list (read from the list, never
/// from the window) into `parent/folder`, by the member's own accounts on the host of code.
#[tauri::command]
pub async fn team_project_clone(
    teams: TeamsState<'_>,
    team: String,
    project: String,
    parent: String,
    folder: String,
) -> Res<crate::team_projects::CloneView> {
    let of = escouade_team::client::patiently(teams.catalog(&team)).await?;
    let item = of.catalog.get(&project).ok_or_else(|| {
        tr!(
            "Ce projet n’est plus dans la liste de l’équipe.",
            "This project is no longer in the team’s list."
        )
    })?;
    crate::team_projects::clone_listed(
        &item.project,
        std::path::Path::new(parent.trim()),
        &folder,
        &[],
    )
    .await
}

/// The logo of a project of the team's list as a file, for the wizard to take it as « Choisir une image… » does.
#[tauri::command]
pub async fn team_project_logo(
    core: CoreState<'_>,
    teams: TeamsState<'_>,
    team: String,
    project: String,
) -> Res<Option<String>> {
    let of = escouade_team::client::patiently(teams.catalog(&team)).await?;
    let Some(logo) = of
        .catalog
        .get(&project)
        .and_then(|i| i.project.logo.clone())
    else {
        return Ok(None);
    };
    let dir = core.data.root().join("teams").join("logos");
    Ok(crate::team_projects::logo_file(&dir, &project, &logo)
        .map(|p| p.to_string_lossy().to_string()))
}

// ---------- The launches' pages (ESC-311) ----------

/// Whether an address is Escouade's own (`navigation::destination`), never loaded in a page.
#[cfg(feature = "desktop")]
fn own_of(app: &tauri::AppHandle) -> crate::devpage::Own {
    crate::devpage::own_of(app)
}

/// What happens to the pages, to the window.
fn tell_of(core: &Arc<Core>) -> crate::devpage::Tell {
    let hub = Arc::downgrade(core);
    Arc::new(move |page| {
        if let Some(core) = hub.upgrade() {
            core.hub.emit(UiEvent::DevPage { page });
        }
    })
}

/// Opens the page of agent `agent_id`'s launch at `url` (or loads it in the page already open):
/// in the window at `bounds` (ESC-657: a browser's row; the « Pages » window is gone).
#[cfg(feature = "desktop")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn devpage_open(
    app: tauri::AppHandle,
    core: CoreState,
    pages: State<Arc<crate::devpage::Pages>>,
    agent_id: String,
    title: String,
    url: String,
    bounds: Option<crate::devpage::Bounds>,
    project_id: Option<String>,
) -> Res<crate::devpage::PageView> {
    // A page without an agent (ESC-657), in the window: a browser the user opened alone
    // (`browser:<id>`), or the page of a launch command run in its project
    // (`run:<project>:<command>`, ESC-560).
    let project_id = match project_id {
        Some(p) => {
            crate::devpage::agentless_key(&agent_id, &p)?;
            core.project(&p).map_err(err)?;
            p
        }
        None => core
            .agent(&agent_id)
            .map_err(err)?
            .lock()
            .meta
            .project_id
            .clone(),
    };
    // Its project's launch off (ESC-658): its pages do not open.
    core.part_check(&project_id, crate::parts::Part::Launch)?;
    let own = own_of(&app);
    crate::devpage::open(
        &app,
        &pages,
        crate::devpage::Open {
            agent_id: &agent_id,
            project_id: &project_id,
            title: &title,
            url: &url,
            bounds,
            data_root: core.data.root(),
            visible: bounds.is_some(),
            local: crate::mcp::browsers::local_of(core.inner(), &project_id),
        },
        own,
        tell_of(&core),
    )?;
    pages.get(&agent_id).ok_or_else(|| "no page".into())
}

/// The page of agent `agent_id` in its view: placed at `bounds`, or hidden (none); `placement`:
/// alone, beside or under something else (`list_browsers`, ESC-669).
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn devpage_place(
    app: tauri::AppHandle,
    pages: State<Arc<crate::devpage::Pages>>,
    agent_id: String,
    bounds: Option<crate::devpage::Bounds>,
    placement: Option<crate::devpage::Placement>,
) -> Res<()> {
    crate::devpage::place(&app, &pages, &agent_id, bounds, placement)
}

/// The leaves of the browser `agent_id` and the requests waiting for the user (its band, ESC-669).
#[tauri::command]
pub fn devpage_consents(
    pages: State<Arc<crate::devpage::Pages>>,
    agent_id: String,
) -> crate::devpage::Consents {
    pages.consents(&agent_id)
}

/// The user's answer in the band of the browser `agent_id` to `agent`'s request to read `origin`
/// (« Permettre » or « Refuser », ESC-669): told to the agent by a message. The band's state after.
#[tauri::command]
pub async fn devpage_consent(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    agent_id: String,
    agent: String,
    origin: String,
    allow: bool,
) -> Res<crate::devpage::Consents> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    crate::mcp::browsers::answer(&core, &pages, &agent_id, &agent, &origin, allow).await;
    Ok(pages.consents(&agent_id))
}

/// « Retirer les accords » of the browser `agent_id` (ESC-669): its leaves gone; an agent whose
/// request waited is told it was not given.
#[tauri::command]
pub async fn devpage_revoke(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    agent_id: String,
) -> Res<crate::devpage::Consents> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    crate::mcp::browsers::revoke(&core, &pages, &agent_id).await;
    Ok(pages.consents(&agent_id))
}

/// The agents whose conversation the window shows now (ESC-678): what `open_browser` opens beside
/// while the user looks at it.
#[tauri::command]
pub fn devpage_looking(pages: State<Arc<crate::devpage::Pages>>, agents: Vec<String>) {
    pages.set_looking(agents.into_iter().take(16));
}

/// The user closed the pane of a browser or a page the agent \`agent\` drives, or its row (AB-9): nothing of the
/// agent's opens on screen until the user leaves its conversation and comes back.
#[tauri::command]
pub fn devpage_dismiss(pages: State<Arc<crate::devpage::Pages>>, agent: String) {
    pages.dismiss(&agent);
}

/// « Laisser piloter par… » (AB-9): the user lets \`agent\` drive the browser \`key\` they opened alone, or nobody.
#[tauri::command]
pub async fn devpage_lend(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    key: String,
    agent: Option<String>,
) -> Res<()> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    crate::mcp::browsers_drive::lend(&core, &pages, &key, agent.as_deref()).await
}

/// The agents' requests to open an address outside their project's launch (ESC-678, C3), for the
/// bands of their conversations.
#[tauri::command]
pub fn devpage_open_asks(
    core: CoreState,
    pages: State<Arc<crate::devpage::Pages>>,
) -> Vec<crate::devpage::OpenAsk> {
    crate::mcp::browsers_open::open_asks(&core, &pages)
}

/// The user's answer to the request `id` to open an address (« Permettre une fois » or
/// « Refuser », ESC-678): opened, the agent told by a message. The requests after.
#[tauri::command]
pub async fn devpage_open_answer(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    id: String,
    allow: bool,
) -> Res<Vec<crate::devpage::OpenAsk>> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    crate::mcp::browsers_open::answer(&core, &pages, &id, allow).await?;
    Ok(crate::mcp::browsers_open::open_asks(&core, &pages))
}

/// Back, forward, reload, or `to` (an address typed in its bar).
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn devpage_go(
    app: tauri::AppHandle,
    agent_id: String,
    action: String,
    to: Option<String>,
) -> Res<()> {
    crate::devpage::go(&app, &agent_id, &action, to.as_deref())
}

/// The devtools of the page of agent `agent_id`.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn devpage_devtools(app: tauri::AppHandle, agent_id: String) -> Res<()> {
    crate::devpage::devtools(&app, &agent_id)
}

/// Shows the page of agent `agent_id` at a width: `full`, `tablet` or `mobile`.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn devpage_mode(
    pages: State<Arc<crate::devpage::Pages>>,
    agent_id: String,
    mode: crate::devpage::PageMode,
) -> Res<()> {
    crate::devpage::set_mode(&pages, &agent_id, mode)
}

/// Closes the page of agent `agent_id`.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn devpage_close(
    app: tauri::AppHandle,
    pages: State<Arc<crate::devpage::Pages>>,
    agent_id: String,
) -> Res<()> {
    crate::devpage::close(&app, &pages, &agent_id)
}

// ---------- scheduled tasks (ESC-448) ----------

#[tauri::command]
pub fn scheduled_create(
    core: CoreState,
    project_id: String,
    draft: crate::scheduled::ScheduledDraft,
) -> Res<crate::scheduled::ScheduledView> {
    core.scheduled_create(&project_id, draft).map_err(err)
}

#[tauri::command]
pub fn scheduled_update(
    core: CoreState,
    id: String,
    draft: crate::scheduled::ScheduledDraft,
) -> Res<crate::scheduled::ScheduledView> {
    core.scheduled_update(&id, draft).map_err(err)
}

/// The switch of a task's row: paused, or resumed.
#[tauri::command]
pub fn scheduled_pause(
    core: CoreState,
    id: String,
    paused: bool,
) -> Res<crate::scheduled::ScheduledView> {
    core.scheduled_set_paused(&id, paused).map_err(err)
}

/// The user's go-ahead to a task an agent scheduled (ESC-647), as its row shows it (`print`).
#[tauri::command]
pub fn scheduled_accept(
    core: CoreState,
    id: String,
    print: Option<String>,
) -> Res<crate::scheduled::ScheduledView> {
    core.scheduled_accept(&id, print.as_deref()).map_err(err)
}

#[tauri::command]
pub fn scheduled_delete(core: CoreState, id: String) -> Res<()> {
    core.scheduled_delete(&id).map_err(err)
}

/// « Prochaines » of the form: the next due times of a rhythm, or why it is refused.
#[tauri::command]
pub fn scheduled_preview(core: CoreState, rhythm: crate::model::Rhythm) -> Res<Vec<i64>> {
    core.scheduled_preview(&rhythm).map_err(err)
}

// ---------- the editor's language servers (ESC-446) ----------

type Servers<'a> = State<'a, Arc<crate::lsp::Manager>>;

/// The catalog's servers for a project (or an agent's worktree), or for none (the machine's alone): found or not, where,
/// turned on, trusted.
#[tauri::command]
pub async fn lsp_servers(
    core: CoreState<'_>,
    project_id: Option<String>,
    agent_id: Option<String>,
) -> Res<Vec<crate::lsp::Status>> {
    let inputs = match project_id {
        Some(p) => core.lsp_inputs(&p, agent_id).await.map_err(err)?,
        None => core.lsp_machine_inputs(),
    };
    Ok(inputs.statuses())
}

/// What `lsp_start` did: the server running for the view, or why not (`refused`, said in `message`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStart {
    info: Option<crate::lsp::Info>,
    refused: Option<crate::lsp::Refused>,
    message: Option<String>,
}

/// The server of `server` (a server's id or a language's) in a project, for `view`: the one running there, or one
/// started. Its messages come as `lsp-message`, its states as `lsp-state`.
#[tauri::command]
pub async fn lsp_start(
    core: CoreState<'_>,
    servers: Servers<'_>,
    view: String,
    project_id: String,
    agent_id: Option<String>,
    server: String,
) -> Res<LspStart> {
    // The feature Éditeur off (F-1): no language server starts.
    core.feature_check(crate::features::Feature::Editor)?;
    let inputs = core.lsp_inputs(&project_id, agent_id).await.map_err(err)?;
    let refused = |r: crate::lsp::Refused| LspStart {
        info: None,
        message: Some(r.to_string()),
        refused: Some(r),
    };
    let def = match crate::lsp::server_named(&server) {
        Ok(d) => d,
        Err(r) => return Ok(refused(r)),
    };
    match inputs.launch(def) {
        Ok(launch) => {
            let root = inputs.root.display().to_string();
            let info = servers.acquire(&view, &project_id, def.id, &root, launch);
            Ok(LspStart {
                info: Some(info),
                refused: None,
                message: None,
            })
        }
        Err(r) => Ok(refused(r)),
    }
}

#[tauri::command]
pub async fn lsp_send(servers: Servers<'_>, id: u32, msg: String) -> Res<()> {
    servers.send(id, &msg).await.map_err(err)
}

/// `view` no longer needs the server `id`: it stops a while after the last view lets go of it.
#[tauri::command]
pub async fn lsp_release(servers: Servers<'_>, view: String, id: u32) -> Res<()> {
    servers.release(&view, id);
    Ok(())
}

/// `view` is gone: every server it held is let go of.
#[tauri::command]
pub async fn lsp_release_view(servers: Servers<'_>, view: String) -> Res<()> {
    servers.release_view(&view);
    Ok(())
}

/// Starts the server `id` again, one that failed too.
#[tauri::command]
pub async fn lsp_restart(servers: Servers<'_>, id: u32) -> Res<()> {
    servers.restart(id).map_err(err)
}

#[tauri::command]
pub async fn lsp_running(servers: Servers<'_>) -> Res<Vec<crate::lsp::Info>> {
    Ok(servers.list())
}

/// The log of the server `id`: its stderr, and what the core did with it.
#[tauri::command]
pub async fn lsp_log(servers: Servers<'_>, id: u32) -> Res<Vec<crate::lsp::manager::LogLine>> {
    servers.log(id).map_err(err)
}

/// Trusts the project with its own language servers (a `node_modules/.bin` of its, the path and arguments of its
/// `.escouade.yml`), or no longer: those running of it stop when no longer trusted.
#[tauri::command]
pub async fn lsp_trust(
    core: CoreState<'_>,
    servers: Servers<'_>,
    project_id: String,
    trusted: bool,
) -> Res<()> {
    core.lsp_trust(&project_id, trusted).map_err(err)?;
    if !trusted {
        servers.stop_of_project(&project_id);
    }
    Ok(())
}

/// Trusts the worktree of an agent with the language servers that run what its agent wrote there (a program of its
/// `node_modules/.bin`, its `build.rs`), or no longer (ESC-648): the project's trust never covers them. For this run of
/// the app; those running there stop when no longer trusted.
#[tauri::command]
pub async fn lsp_trust_worktree(
    core: CoreState<'_>,
    servers: Servers<'_>,
    project_id: String,
    agent_id: String,
    trusted: bool,
) -> Res<()> {
    let root = core
        .lsp_trust_worktree(&project_id, &agent_id, trusted)
        .await
        .map_err(err)?;
    if !trusted {
        servers.stop_of_root(&project_id, &root.display().to_string());
    }
    Ok(())
}

// ---------- the Overseer (ESC-462) ----------

/// What the window reads of the Overseer: whether it runs, its instructions, its journal.
#[tauri::command]
pub fn overseer_view(core: CoreState) -> Res<crate::overseer_core::OverseerView> {
    Ok(core.overseer_view())
}

/// A message of the user to the Overseer (its discussion), typed or said: answers its id. `origin` (CAR-1), as the
/// caller says it, wins over `said` (`dictated` for a message said, `car` from the car's native app).
#[tauri::command]
pub async fn overseer_send(
    core: CoreState<'_>,
    text: String,
    said: Option<bool>,
    origin: Option<crate::car::Origin>,
) -> Res<String> {
    let origin = origin.unwrap_or(if said.unwrap_or(false) {
        crate::car::Origin::Dictated
    } else {
        crate::car::Origin::Typed
    });
    core.overseer_send_from(&text, origin).await.map_err(err)
}

/// « Annuler » of one of its actions.
#[tauri::command]
pub async fn overseer_undo(core: CoreState<'_>, id: String) -> Res<()> {
    core.overseer_undo(&id).await.map_err(err)
}

/// « Retirer » of one of its instructions.
#[tauri::command]
pub fn overseer_revoke(core: CoreState, id: String) -> Res<()> {
    core.overseer_revoke(&id).map(|_| ()).map_err(err)
}

// ---------- the agents' pages (ESC-667, AP-1): the shelter; the MCP tools are `mcp::pages` (AP-2) ----------

/// What happens to the agents' pages, to the window.
fn agentpage_tell(core: &Arc<Core>) -> crate::agentpage::Tell {
    let hub = Arc::downgrade(core);
    Arc::new(move |page| {
        if let Some(core) = hub.upgrade() {
            core.hub.emit(UiEvent::AgentPage { page });
        }
    })
}

/// A debug build alone (the end-to-end test): opens the trap of docs/AGENT-PAGES.md § 8.4 as page
/// `p-1` in its shelter, at `bounds`, its listeners on `tcp` and `udp` of the loopback; and `p-13`,
/// a neighbour it tries to read. A release refuses it: no page opens before the MCP tool (AP-2).
#[tauri::command]
#[cfg(feature = "desktop")]
pub fn agentpage_open_trap(
    app: tauri::AppHandle,
    core: CoreState,
    shelter: State<Arc<crate::agentpage::Shelter>>,
    tcp: u16,
    udp: u16,
    bounds: Option<crate::agentpage::Bounds>,
) -> Res<crate::agentpage::PageView> {
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    let root = core.data.root().join("agent-pages-trap");
    let (trap, neighbour) = (root.join("p-1"), root.join("p-13"));
    crate::agentpage::write_trap(&trap, tcp, udp).map_err(|e| err(e.into()))?;
    crate::agentpage::write_neighbour(&neighbour).map_err(|e| err(e.into()))?;
    shelter.put("p-1", trap)?;
    shelter.put("p-13", neighbour)?;
    crate::agentpage::open(
        &app,
        &shelter,
        crate::agentpage::Open {
            page: "p-1",
            bounds,
            visible: bounds.is_some(),
            data_root: core.data.root(),
        },
        own_of(&app),
        agentpage_tell(&core),
    )?;
    shelter.view("p-1").ok_or_else(|| "no page".into())
}

/// Agent's page `page`, as the shelter keeps it; none when it is not open.
#[tauri::command]
pub fn agentpage_view(
    shelter: State<Arc<crate::agentpage::Shelter>>,
    page: String,
) -> Res<Option<crate::agentpage::PageView>> {
    Ok(shelter.view(&page))
}

/// Agent's page `page` in the window: placed at `bounds`, or hidden (none). `placement` says where
/// it is shown (`full` by default), for `list_browsers` and `get_page` (ESC-673).
#[tauri::command]
#[cfg(feature = "desktop")]
pub fn agentpage_place(
    app: tauri::AppHandle,
    core: CoreState,
    page: String,
    bounds: Option<crate::agentpage::Bounds>,
    placement: Option<crate::devpage::Placement>,
) -> Res<()> {
    use crate::devpage::Placement;
    let shown = match (bounds, placement) {
        (Some(b), p) if b.width >= 1.0 && b.height >= 1.0 => match p {
            Some(Placement::Hidden) | None => Placement::Full,
            Some(p) => p,
        },
        _ => Placement::Hidden,
    };
    core.page_placed(&page, shown);
    crate::agentpage::place(&app, &page, bounds)
}

/// The agents' pages whose row is open, in every project (the window's rows of « Navigateurs », AP-3).
#[tauri::command]
pub fn agentpage_rows(core: CoreState) -> Vec<crate::pages::PageRow> {
    core.page_open_rows()
}

/// Agent's page `page` as its card and its view draw it; none once it is no longer kept.
#[tauri::command]
pub fn agentpage_info(core: CoreState, page: String) -> Option<crate::pages::PageRow> {
    core.page_row(&page)
}

/// The user opens agent's page `page` again (its card): its row, on its last version.
#[tauri::command]
pub fn agentpage_reopen(core: CoreState, page: String) -> Res<crate::pages::PageRow> {
    core.inner().page_reopen(&page)
}

/// The row of agent's page `page` shows its version `n` (« v2 ▾ » of its bar).
#[tauri::command]
pub fn agentpage_version(core: CoreState, page: String, n: u32) -> Res<crate::pages::PageRow> {
    core.inner().page_show_version(&page, n)
}

/// The user closes the row of agent's page `page` (its ×): the page stays kept.
#[tauri::command]
pub fn agentpage_close_row(core: CoreState, page: String) -> bool {
    core.page_close_row(&page)
}

/// « Annuler » of the band of the choice (AP-4): what agent's page `page` proposed is let go.
#[tauri::command]
pub fn agentpage_drop_proposal(core: CoreState, page: String) -> bool {
    core.page_drop_proposal(&page)
}

/// A debug build alone (the end-to-end test): a click on the first element `selector` matches in
/// agent's page `page`, as the user's in the page (the page's own scripts answer it).
#[tauri::command]
#[cfg(feature = "desktop")]
pub fn agentpage_click(app: tauri::AppHandle, page: String, selector: String) -> Res<()> {
    use tauri::Manager;
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    let webview = app
        .get_webview(&crate::agentpage::label(&page))
        .ok_or("no such page")?;
    let sel = serde_json::to_string(&selector).map_err(|e| e.to_string())?;
    webview
        .eval(format!(
            "(function(){{var e=document.querySelector({sel});if(e)e.click()}})()"
        ))
        .map_err(|e| e.to_string())
}

/// The user's gesture on « La page veut ouvrir… »: `follow` opens the web address the core kept
/// for page `page` in the system's browser (never one the window gives), else it is let go.
#[tauri::command]
pub fn agentpage_outside(
    shelter: State<Arc<crate::agentpage::Shelter>>,
    page: String,
    follow: bool,
) -> Res<Option<String>> {
    let wanted = crate::agentpage::take_wanted(&shelter, &page);
    if let (true, Some(url)) = (follow, wanted.as_ref()) {
        crate::outside::open_url(url).map_err(err)?;
    }
    Ok(wanted)
}

/// Closes agent's page `page`.
#[tauri::command]
#[cfg(feature = "desktop")]
pub fn agentpage_close(
    app: tauri::AppHandle,
    shelter: State<Arc<crate::agentpage::Shelter>>,
    page: String,
) -> Res<()> {
    crate::agentpage::close(&app, &shelter, &page);
    Ok(())
}

/// A request a template draws, as the end-to-end test gives it (AP-4 takes it from the box).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateChoice {
    key: String,
    title: String,
    options: Vec<TemplateChoiceOption>,
    recommend: Option<String>,
    multi: bool,
    answered: Vec<String>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct TemplateChoiceOption {
    id: String,
    label: String,
    description: Option<String>,
}

/// A debug build alone (the end-to-end test of the templates, ESC-674): renders `template` with
/// `data` (checked by the core: refused with its problems) as page `page` in the shelter, in `lang`
/// and `theme`, with `images` (a name and its bytes in base64) beside it, and opens it at `bounds`.
/// Its anchors come back. A release refuses it: the MCP tool shows pages (AP-2).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[cfg(feature = "desktop")]
pub async fn agentpage_open_template(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    shelter: State<'_, Arc<crate::agentpage::Shelter>>,
    page: String,
    template: String,
    title: String,
    data: serde_json::Value,
    lang: String,
    theme: String,
    choice: Option<TemplateChoice>,
    images: Option<Vec<(String, String)>>,
    bounds: Option<crate::agentpage::Bounds>,
) -> Res<Vec<crate::agentpage_templates::Anchor>> {
    use crate::agentpage_templates as t;
    use base64::Engine;
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    if !crate::agentpage::is_page(&page) {
        return Err(format!("not a page: {page}"));
    }
    let template = t::Template::parse(&template).ok_or("not a template")?;
    let look = t::Look {
        lang: crate::i18n::Lang::named(&lang).unwrap_or(crate::i18n::Lang::Fr),
        theme: if theme == "light" {
            t::Theme::Light
        } else {
            t::Theme::Dark
        },
        tint: None,
        choice: choice.map(|c| t::Choice {
            key: c.key,
            title: c.title,
            options: c
                .options
                .into_iter()
                .map(|o| t::ChoiceOption {
                    id: o.id,
                    label: o.label,
                    description: o.description,
                })
                .collect(),
            recommend: c.recommend,
            multi: c.multi,
            answered: c.answered,
        }),
    };
    let rendered = t::render(template, &title, &data, &look).map_err(|p| t::tell(&p))?;
    let dir = core.data.root().join("agent-pages-templates").join(&page);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| err(e.into()))?;
    std::fs::write(dir.join("index.html"), &rendered.html).map_err(|e| err(e.into()))?;
    for (name, b64) in images.unwrap_or_default() {
        if !rendered.images.contains(&name) {
            continue;
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| e.to_string())?;
        let at = dir.join(&name);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent).map_err(|e| err(e.into()))?;
        }
        std::fs::write(at, bytes).map_err(|e| err(e.into()))?;
    }
    if shelter.view(&page).is_some() {
        crate::agentpage::close(&app, &shelter, &page);
    }
    shelter.put(&page, dir)?;
    crate::agentpage::open(
        &app,
        &shelter,
        crate::agentpage::Open {
            page: &page,
            bounds,
            visible: bounds.is_some(),
            data_root: core.data.root(),
        },
        own_of(&app),
        agentpage_tell(&core),
    )?;
    Ok(rendered.anchors)
}

/// A debug build alone: the HTML or the text of `selector` in agent's page `page`, read in
/// Escouade's world (the read bridge, ESC-668), as the end-to-end test checks what a template drew.
#[tauri::command]
#[cfg(feature = "desktop")]
pub async fn agentpage_read(
    app: tauri::AppHandle,
    page: String,
    selector: Option<String>,
    text: bool,
) -> Res<String> {
    use tauri::Manager;
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    let webview = app
        .get_webview(&crate::agentpage::label(&page))
        .ok_or("no such page")?;
    let what = if text {
        crate::browserread::What::Text
    } else {
        crate::browserread::What::Html
    };
    tokio::task::spawn_blocking(move || {
        crate::browserread::read(&webview, selector.as_deref(), what, Some(200_000))
            .map(|r| r.content)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A debug build alone: a capture of agent's page `page` (its view), written to `path` (PNG or
/// JPEG, as the system gives it); its extension comes back.
#[tauri::command]
#[cfg(feature = "desktop")]
pub async fn agentpage_capture(app: tauri::AppHandle, page: String, path: String) -> Res<String> {
    use tauri::Manager;
    if !cfg!(debug_assertions) {
        return Err("a debug build's alone".into());
    }
    let webview = app
        .get_webview(&crate::agentpage::label(&page))
        .ok_or("no such page")?;
    tokio::task::spawn_blocking(move || {
        let shot = crate::browserread::capture(
            &webview,
            crate::browserread::Ask {
                selector: None,
                full_page: false,
                width: None,
            },
        )?;
        let ext = match shot.format {
            crate::browserread::Format::Png => "png",
            crate::browserread::Format::Jpeg => "jpg",
        };
        std::fs::write(format!("{path}.{ext}"), &shot.bytes).map_err(|e| e.to_string())?;
        Ok::<_, String>(ext.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------- the box « À toi » (ESC-509): the commands its screen (IN-2) reads and acts by ----------

/// The box: the requests of a project, or of all (`project_id` left out); nothing while the MCP
/// server is off.
#[tauri::command(async)]
pub fn inbox_list(core: CoreState, project_id: Option<String>) -> crate::asks::InboxView {
    core.inbox_list(project_id.as_deref())
}

/// A request whole.
#[tauri::command(async)]
pub fn inbox_get(core: CoreState, id: String) -> Res<crate::asks::WindowAsk> {
    core.inbox_get(&id).map_err(err)
}

/// A part of a request's file (4 MB at most), in base64: its images, its PDF.
#[tauri::command(async)]
pub fn inbox_file(
    core: CoreState,
    id: String,
    file: String,
    offset: Option<u64>,
    length: Option<u64>,
) -> Res<crate::asks::InboxChunk> {
    core.inbox_file(&id, &file, offset.unwrap_or(0), length)
        .map_err(err)
}

/// A request's file whole, in raw bytes: binary frames on the remote API (ESC-495), parted beyond
/// 16 MB, never base64.
#[tauri::command]
pub async fn inbox_file_bytes(
    core: CoreState<'_>,
    id: String,
    file: String,
) -> Res<tauri::ipc::Response> {
    let core = core.inner().clone();
    let bytes = tokio::task::spawn_blocking(move || core.inbox_file_bytes(&id, &file))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// « Ouvrir » or « Afficher dans le dossier » of a request's file.
#[tauri::command(async)]
pub fn inbox_open_file(core: CoreState, id: String, file: String, reveal: bool) -> Res<()> {
    core.inbox_open_file(&id, &file, reveal).map_err(err)
}

/// The user's answer: it goes to its author 10 seconds later (`inbox_reopen` takes it back).
#[tauri::command(async)]
pub fn inbox_answer(
    core: CoreState,
    id: String,
    answer: crate::asks::AnswerIn,
    files: Option<Vec<AttachedFile>>,
) -> Res<crate::asks::WindowAsk> {
    let a = core
        .inbox_answer(&id, answer, files.unwrap_or_default())
        .map_err(err)?;
    if let Some(event) = crate::asks::answered_event(&a.ask) {
        core.telemetry.track(event);
    }
    Ok(a)
}

/// The box closed with the server: what its commands say.
fn inbox_open(core: &Core) -> Res<()> {
    if core.inbox_enabled() {
        Ok(())
    } else {
        Err(tr!(
            "La boîte « À toi » est fermée avec le serveur MCP : allume-le dans Réglages › Agents › Piloter Escouade.",
            "The “Your turn” box is closed with the MCP server: turn it on in Settings › Agents › Drive Escouade."
        ))
    }
}

/// « Plus tard » until `until` (ms since 1970); left out, it comes back now.
#[tauri::command(async)]
pub fn inbox_snooze(
    core: CoreState,
    id: String,
    until: Option<i64>,
) -> Res<crate::asks::WindowAsk> {
    inbox_open(&core)?;
    let a = core.ask_snooze(&id, until).map_err(err)?;
    if until.is_some() {
        core.telemetry.track(Event::AskSnoozed);
    }
    core.inbox_get(&a.id).map_err(err)
}

/// « Laisser <agent> trancher » (`agent`), or taken back (left out).
#[tauri::command(async)]
pub fn inbox_delegate(
    core: CoreState,
    id: String,
    agent: Option<String>,
) -> Res<crate::asks::WindowAsk> {
    inbox_open(&core)?;
    let a = core.ask_delegate(&id, agent.as_deref()).map_err(err)?;
    core.inbox_get(&a.id).map_err(err)
}

/// « Revenir sur ma réponse »: before its author read it.
#[tauri::command(async)]
pub fn inbox_reopen(core: CoreState, id: String) -> Res<crate::asks::WindowAsk> {
    inbox_open(&core)?;
    let a = core.ask_reopen(&id).map_err(err)?;
    core.telemetry.track(Event::AskReopened);
    core.inbox_get(&a.id).map_err(err)
}

/// What the window alone sees of the box (ESC-510): opened (`from`: tile, shortcut, settings; `scope`: all, project),
/// « Comparer en grand », a file looked at (`kind`). Only these values are counted: anything else is dropped.
#[tauri::command(async)]
pub fn inbox_track(
    core: CoreState,
    event: String,
    from: Option<String>,
    scope: Option<String>,
    kind: Option<String>,
) {
    let pick = |v: Option<String>, of: &[&'static str]| -> Option<&'static str> {
        v.and_then(|v| of.iter().copied().find(|x| *x == v))
    };
    let tracked = match event.as_str() {
        "opened" => pick(from, &["tile", "shortcut", "settings", "notification"]).map(|from| {
            Event::InboxOpened {
                from,
                scope: pick(scope, &["all", "project"]).unwrap_or("all"),
            }
        }),
        "compare" => Some(Event::InboxCompareOpened),
        "attachment" => pick(kind, &["image", "pdf", "markdown", "word", "csv", "other"])
            .map(|kind| Event::InboxAttachmentOpened { kind }),
        _ => None,
    };
    if let Some(e) = tracked {
        core.telemetry.track(e);
    }
}

/// The user saw the request.
#[tauri::command(async)]
pub fn inbox_seen(core: CoreState, id: String) -> Res<()> {
    inbox_open(&core)?;
    core.ask_seen(&id).map_err(err)
}

/// What the question before turning the MCP server off lists: the requests that wait.
#[tauri::command(async)]
pub fn inbox_closing(core: CoreState) -> crate::asks::InboxClosing {
    core.inbox_closing()
}

/// What the box's files weigh, in bytes (shown with the space the app takes, IN-2).
#[tauri::command(async)]
pub fn inbox_weight(core: CoreState) -> u64 {
    core.asks_weight()
}

/// « Vider les fichiers des demandes closes »: what it freed, in bytes.
#[tauri::command(async)]
pub fn inbox_erase_closed_files(core: CoreState) -> u64 {
    core.asks_erase_closed_files()
}

// ---------- « Se connecter à un serveur » (ESC-537) ----------
//
// The servers this computer knows, their tunnel and their pairing: always this computer's (`desk`), whichever core the
// window speaks to.

#[cfg(feature = "desktop")]
type ServersState<'a> = State<'a, Arc<crate::servers::Servers>>;

/// The servers this computer knows, and the one the window is on.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn servers_view(servers: ServersState, core: CoreState) -> crate::servers::View {
    let mut view = servers.view();
    view.locks = Some(core.locks.read().clone());
    view.lang = Some(core.lang());
    view
}

/// « Ajouter un serveur » (EX-1, ESC-873): the address typed, its kind recognized in the order of `docs/TEAM-MULTI.md`
/// § 4.2 (a team link, `/.well-known/escouade`, the servers published before it), the probe carrying nothing secret.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn servers_recognize(
    core: CoreState<'_>,
    servers: ServersState<'_>,
    input: String,
) -> Res<crate::servers::recognize::Recognition> {
    let settings = core.settings.read().clone();
    let data = core.data.root().to_path_buf();
    let held = core.inner().clone();
    let policy = move |host: &str| held.locks.read().check_run_server(host);
    let mut found = crate::servers::recognize::recognize(&settings, &data, &policy, &input).await;
    // « Ce serveur t'attend » (EX-2): the owner's key it waits for is this computer's.
    if let crate::servers::recognize::Recognition::Recognized(r) = &mut found {
        if let Some(owner) = r.owner.as_deref() {
            use crate::remoteapi::claim::OwnerKey;
            let mine = servers.owner_line().ok();
            let theirs = OwnerKey::parse(owner);
            r.owner_mine =
                Some(theirs.is_some() && theirs == mine.as_deref().and_then(OwnerKey::parse));
        }
    }
    Ok(found)
}

/// The two lines that inscribe this computer in a new server's configuration (EX-2, `docs/TEAM-MULTI.md` § 4.5):
/// `ESCOUADE_OWNER` (public) and `ESCOUADE_CLAIM_KEY` (a secret of one use, kept here until a claim used it).
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn servers_claim_lines(servers: ServersState) -> Res<crate::servers::claim::ClaimLines> {
    servers.claim_lines().map_err(err)
}

/// A server proved again once the file of the fingerprints was lost (ESC-909): by the fingerprint pasted of its own
/// certificate, or by the person's word that it has a public one.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn servers_prove_again(
    core: CoreState<'_>,
    url: String,
    pasted: Option<String>,
) -> Res<()> {
    let settings = core.settings.read().clone();
    let data = core.data.root().to_path_buf();
    crate::servertrust::prove_again(&settings, &data, &url, pasted.as_deref()).await
}

/// « Prendre le serveur » (EX-2): the server recognized at `ask.url` claimed by this computer, by its owner key or by
/// the line of its log; nothing is signed, sent nor pinned before its certificate is proved. Its id, or the problem.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn servers_claim(
    core: CoreState<'_>,
    servers: ServersState<'_>,
    ask: crate::servers::ServerClaimAsk,
) -> Res<crate::servers::Outcome<String>> {
    let settings = core.settings.read().clone();
    let data = core.data.root().to_path_buf();
    Ok(servers.inner().claim(&settings, &data, ask).await)
}

/// « Prendre le serveur » of a new team server (MT-2, ESC-861): the server recognized at `ask.url` claimed by this
/// device, by this computer's owner key (the same as for an execution server, `docs/TEAM-MULTI.md` §5) or by the line
/// of its log; nothing is signed, sent nor pinned before its certificate is proved. Its host and the fingerprint
/// pinned, or the problem; never a secret.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn servers_claim_team(
    servers: ServersState<'_>,
    teams: TeamsState<'_>,
    ask: crate::servers::ServerClaimAsk,
) -> Res<crate::servers::Outcome<crate::teams::TeamClaimed>> {
    Ok(claim_team(servers.inner(), teams.inner(), ask).await)
}

/// « Installer un serveur » (EX-4, ESC-878): what the form opens on (Coolify's address and the project used last,
/// whether a token is kept) and the installation that goes, step by step. Never a secret.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn servers_install_state(servers: ServersState) -> crate::servers::install::InstallState {
    servers.install_state()
}

/// « Installer » (EX-4): the server deployed on the user's Coolify by its API, this computer inscribed in it, then
/// followed in the background until it is taken. The token typed goes to the keychain; one installation at a time.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn servers_install(
    servers: ServersState,
    teams: TeamsState,
    ask: crate::servers::install::InstallAsk,
) -> crate::servers::install::InstallState {
    servers
        .inner()
        .install(teams.inner().clone(), ask, Default::default())
}

/// The installation no longer followed, or its outcome closed (EX-4). What is on Coolify stays there.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn servers_install_close(servers: ServersState) -> crate::servers::install::InstallState {
    servers.install_close()
}

/// « Oublier le jeton » (EX-4): the token of Coolify's API taken out of the keychain.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn servers_coolify_forget(servers: ServersState) -> Res<crate::servers::install::InstallState> {
    servers.forget_coolify_token().map_err(err)?;
    Ok(servers.install_state())
}

/// [`servers_claim_team`], without Tauri (its test drives it against a real `escouade-team-server`).
#[cfg(feature = "desktop")]
pub(crate) async fn claim_team(
    servers: &crate::servers::Servers,
    teams: &crate::teams::Teams,
    ask: crate::servers::ServerClaimAsk,
) -> crate::servers::Outcome<crate::teams::TeamClaimed> {
    use crate::servers::{Outcome, Problem};
    use escouade_team::claim::By;
    let refused = |code: &str, message: String| Outcome::Problem {
        problem: Problem::Refused {
            code: format!("claim-{code}"),
            message,
        },
    };
    // The setup key typed (ESC-977): refused before anything leaves when it is no UUID v4.
    let setup = match ask.setup_key() {
        Ok(s) => s,
        Err(message) => return refused("setup-form", message),
    };
    let line = ask.code.clone().filter(|c| !c.trim().is_empty());
    let pasted = ask.pasted.clone().filter(|p| !p.trim().is_empty());
    let secrets = match (&setup, &line) {
        (Some(_), _) | (None, Some(_)) => None,
        (None, None) => match servers.claim_secrets(&ask.url) {
            Ok(s) => Some(s),
            Err(e) => return refused("keychain", e.to_string()),
        },
    };
    let by = match (&setup, &line, &secrets) {
        (Some(key), _, _) => By::Setup { key },
        (None, Some(line), _) => By::Code { line },
        (None, None, Some((seed, key))) => By::Owner {
            seed,
            claim_key: key.as_ref(),
            pasted: pasted.as_deref(),
        },
        (None, None, None) => return refused("keychain", String::new()),
    };
    let by_key = line.is_none() && setup.is_none();
    let by_setup = setup.is_some();
    match teams.claim_server(&ask.url, by).await {
        Ok(claimed) => {
            if claimed.used_claim_key {
                servers.claim_key_used(&ask.url);
            }
            Outcome::Ok { value: claimed }
        }
        Err(e) => {
            log::info!(
                "teams: a claim of a team server refused: {}",
                claim_reason(&e, by_key, by_setup)
            );
            refused(
                claim_reason(&e, by_key, by_setup),
                claim_said(&e, by_key, by_setup),
            )
        }
    }
}

/// The reason of a refused claim, as the screen tells them (`claim-<reason>`): the same as an execution server's.
#[cfg(feature = "desktop")]
fn claim_reason(e: &escouade_team::claim::ClaimError, by_key: bool, by_setup: bool) -> &str {
    use escouade_team::claim::ClaimError;
    match e {
        ClaimError::Reach(_) | ClaimError::Net(_) | ClaimError::Refusal(_) => "net",
        ClaimError::Proof(_) | ClaimError::NeedsProof if by_setup => "setup-mac",
        ClaimError::Proof(_) if by_key => "mac",
        ClaimError::Proof(_) => "fingerprint",
        ClaimError::NeedsProof => "proof",
        ClaimError::NotACode => "code",
        ClaimError::Keychain(_) => "keychain",
        ClaimError::Refused { error, .. } => error.as_str(),
    }
}

/// What the screen says of a refused claim: never a secret (the client's errors carry none).
#[cfg(feature = "desktop")]
fn claim_said(e: &escouade_team::claim::ClaimError, by_key: bool, by_setup: bool) -> String {
    use escouade_team::claim::ClaimError;
    match e {
        ClaimError::Reach(e) | ClaimError::Net(e) => e.clone(),
        ClaimError::Refusal(r) => crate::servertrust::said(r),
        ClaimError::Proof(_) if by_setup => tr!(
            "La preuve du certificat ne tient pas : ce n’est pas la clé d’installation de ce serveur, ou pas le serveur attendu. Rien n’a été envoyé.",
            "The certificate's proof does not hold: not this server's setup key, or not the server expected. Nothing was sent."
        ),
        ClaimError::NeedsProof if by_setup => tr!(
            "Le serveur ne prouve pas son certificat par la clé d’installation : rien n’a été envoyé. Vérifie que c’est bien ton serveur, ou prends-le par le code de prise de son journal.",
            "The server does not prove its certificate with the setup key: nothing was sent. Check that it is your server, or claim it with the claim code of its log."
        ),
        ClaimError::Proof(_) if by_key => tr!(
            "La preuve du certificat ne tient pas : ce n’est pas la clé de prise de ce poste, ou pas le serveur attendu. Rien n’a été signé.",
            "The certificate's proof does not hold: not this computer's claim key, or not the server expected. Nothing was signed."
        ),
        ClaimError::Proof(_) => tr!(
            "Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. Vérifie que c’est bien ton serveur.",
            "This fingerprint is not the one of the certificate the server presents: nothing was sent. Check that it is your server."
        ),
        ClaimError::NeedsProof => tr!(
            "Ce serveur a son propre certificat : colle l’empreinte de son journal, ou inscris ce poste avec sa clé de prise.",
            "This server has its own certificate: paste the fingerprint of its log, or inscribe this computer with its claim key."
        ),
        ClaimError::NotACode => tr!(
            "Ce n’est pas un code de prise : colle la ligne entière du journal du serveur.",
            "This is not a claim code: paste the whole line of the server's log."
        ),
        ClaimError::Keychain(e) => e.clone(),
        ClaimError::Refused { error, .. } => match error.as_str() {
            "taken" => tr!("Ce serveur a déjà un propriétaire.", "This server already has an owner."),
            "signature" => tr!(
                "Le serveur attend la clé d’un autre poste.",
                "The server waits for another computer's key."
            ),
            "code" => tr!(
                "Ce n’est pas le code de prise de ce serveur : recopie la ligne de son journal à son dernier démarrage.",
                "This is not this server's claim code: copy the line of its log at its last start again."
            ),
            "setup" => tr!(
                "Ce n’est pas la clé d’installation de ce serveur : vérifie ESCOUADE_SETUP_KEY dans sa configuration.",
                "This is not this server's setup key: check ESCOUADE_SETUP_KEY in its configuration."
            ),
            "wait" => tr!("Un essai par minute : réessaie dans une minute.", "One try a minute: try again in a minute."),
            "paused" => tr!(
                "Trop de codes faux : le serveur n’en lit plus pendant 15 minutes.",
                "Too many wrong codes: the server reads none for 15 minutes."
            ),
            "way" => tr!(
                "Ce serveur attend une autre voie de prise (sa clé inscrite, ou le code de son journal).",
                "This server waits for another way (its inscribed key, or the code of its log)."
            ),
            "address" => tr!(
                "Le serveur ne reçoit pas cette adresse : utilise celle par laquelle il est joint.",
                "The server does not receive this address: use the one it is reached by."
            ),
            other => tr!("Le serveur refuse : {other}.", "The server refuses: {other}."),
        },
    }
}

/// « Appairer ce poste » (EX-3): the server at `ask.url`, already taken, paired by the code its owner made, this
/// computer's device there one of its key; nothing sent before its certificate is validated, pinned or proved. Its id,
/// or the problem.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn servers_pair(
    core: CoreState<'_>,
    servers: ServersState<'_>,
    ask: crate::servers::ServerPairAsk,
) -> Res<crate::servers::Outcome<String>> {
    let settings = core.settings.read().clone();
    let data = core.data.root().to_path_buf();
    Ok(servers.inner().pair_https(&settings, &data, ask).await)
}

/// « Renouveler le certificat » (EX-0, EX-3) of the server `id`, reached by its https address: asked by this
/// computer's key, then the rotation followed here. The new fingerprint, or what refused it.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn server_rotate_certificate(servers: ServersState<'_>, id: String) -> Res<String> {
    servers.inner().rotate_certificate(&id).await
}

/// Where a window connects, read before each of its tries: the main window to the server it is on (none on this
/// computer); a space's own window (ESC-539, `space`: a server's id, or `here` for this computer) to that space.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_link(servers: ServersState, space: Option<String>) -> Option<crate::servers::Link> {
    match space.as_deref() {
        None => servers.link(),
        Some(crate::servers::window::HERE) => None,
        Some(id) => servers.link_of(id),
    }
}

/// Where to reach every server known (ESC-539): the switcher of the title bar and « Partout » open a connection of their own
/// to each space the window is not on.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_links(servers: ServersState) -> Vec<crate::servers::Link> {
    servers.links()
}

/// A space in its own window (ESC-539, S14): `space`, a server's id or `here`; one window per space, a second demand
/// bringing back the first (the main window when it is on that space). `existing`: only brought back when there is
/// one, never made. Whether a window of that space is in front now.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn space_window(
    app: tauri::AppHandle,
    servers: ServersState,
    space: String,
    existing: Option<bool>,
) -> Res<bool> {
    use tauri::Manager;
    if existing == Some(true) {
        return Ok(
            // A window being closed may still be listed a moment: only one on screen counts.
            match app
                .get_webview_window(&crate::servers::window::label(&space))
                .filter(|w| w.is_visible().unwrap_or(false))
            {
                Some(w) => {
                    crate::appwindow::front(&w);
                    true
                }
                None => false,
            },
        );
    }
    let here = space == crate::servers::window::HERE;
    let title = if here {
        tr!("Ce poste", "This computer")
    } else {
        servers
            .view()
            .servers
            .into_iter()
            .find(|s| s.known.id == space)
            .map(|s| s.known.name)
            .ok_or_else(|| {
                tr!(
                    "Ce serveur n’est plus connu de ce poste.",
                    "This server is no longer known to this computer."
                )
            })?
    };
    let main_on = match servers.active() {
        Some(active) => active == space,
        None => here,
    };
    crate::servers::window::open(&app, &space, &title, main_on).map(|()| true)
}

/// A notification of another space (ESC-539): what a pile's glance found waiting there, named by its space in its
/// title (« Travail · facturation · relances-impayes »). This computer's settings say whether it shows (its sound, its
/// toast); a click brings the main window back and tells it (`space-focus`) to go to that space and that agent.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn space_notify(
    app: tauri::AppHandle,
    core: CoreState,
    space: String,
    title: String,
    body: String,
    agent_id: Option<String>,
    project_id: Option<String>,
) {
    use tauri::Emitter;
    let settings = core.settings.read().clone();
    if !settings
        .notify_for
        .allows(crate::agent::NotifyKind::Question)
    {
        return;
    }
    if settings.sound {
        crate::notify::play_chime();
    }
    if crate::notify::window_attended(&app) {
        return;
    }
    crate::notify::flash(&app);
    if settings.os_notifications {
        let handle = app.clone();
        crate::notify::toast(&app, &title, &body, move || {
            crate::notify::show_main(&handle);
            let _ = handle.emit_to(
                "main",
                "space-focus",
                serde_json::json!({ "space": space, "agentId": agent_id, "projectId": project_id }),
            );
        });
    }
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn server_open(
    servers: ServersState<'_>,
    id: String,
) -> Res<crate::servers::Outcome<()>> {
    Ok(servers.inner().open(&id).await)
}

/// Back on this computer (the window loads again).
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_leave(servers: ServersState) {
    servers.leave();
}

/// « Réessayer »: the door started again when it failed: the one of the server `id` (the switcher, « Partout », a space's window), or
/// of the server the window is on.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_retry(servers: ServersState, id: Option<String>) {
    match id {
        Some(id) => servers.inner().retry_of(&id),
        None => servers.inner().retry(),
    }
}

/// « Retirer » (S15): the server asked to revoke this computer when it answers, then forgotten here. Whether it
/// revoked it.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn server_forget(servers: ServersState<'_>, id: String) -> Res<bool> {
    Ok(servers.inner().forget(&id).await)
}

/// « Mettre à jour le serveur » (ESC-702) on the server `id`, which refused this computer's version: `version` (this
/// computer's) asked by its token; the version aimed at, or what the server said.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn server_update_ask(
    servers: ServersState<'_>,
    id: String,
    version: String,
) -> Res<String> {
    servers.inner().update_server(&id, &version).await
}

/// What stopped the window's tries on the server `id`, noted for Réglages › Serveurs.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_note(servers: ServersState, id: String, problem: crate::servers::Problem) {
    servers.note(&id, problem);
}

/// A server's name, the user's.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_rename(servers: ServersState, id: String, name: String) {
    servers.rename(&id, &name);
}

/// What Escouade puts in the box of its own (ESC-513): the views on what already waits for the user
/// elsewhere, of a project or of all, with the counts of every project. Nothing while the MCP
/// server is off.
#[tauri::command]
pub async fn inbox_views(
    core: CoreState<'_>,
    project_id: Option<String>,
) -> Res<crate::inboxviews::InboxViews> {
    Ok(core.inbox_views(project_id.as_deref()).await)
}

/// A gesture on a view of the box: the one of its source, on the view the user read.
#[tauri::command]
pub async fn inbox_view_act(
    core: CoreState<'_>,
    key: String,
    act: crate::inboxviews::ViewAct,
) -> Res<()> {
    core.inbox_view_act(&key, act).await.map_err(err)
}

/// « Plus tard » on a view (`until`, epoch ms; none brings it back): its source is not touched.
#[tauri::command]
pub async fn inbox_view_snooze(core: CoreState<'_>, key: String, until: Option<i64>) -> Res<()> {
    core.inbox_view_snooze(&key, until).await.map_err(err)
}

/// « Remettre dans la boîte » (ESC-557): a view the squad lead took in hand or ticked as settled waits for the user
/// again; its source is not touched.
#[tauri::command]
pub async fn inbox_view_reopen(core: CoreState<'_>, key: String) -> Res<()> {
    core.inbox_view_reopen(&key).await.map_err(err)
}

/// « Enregistrer sous… » of a request's file (ESC-510): its copy written where the user picks in the system's dialog,
/// which the core opens; the window never gives a path. False when the user cancels.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn inbox_save_file(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: String,
    file: String,
) -> Res<bool> {
    use tauri_plugin_dialog::DialogExt;
    let (f, from) = core.inbox_file_copy(&id, &file).map_err(err)?;
    // No dialog of the system in a run kept out of the user's way (ESC-41): taken as cancelled.
    if !crate::appwindow::dialogs_allowed() {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<bool> {
        let Some(path) = app
            .dialog()
            .file()
            .set_file_name(&f.name)
            .blocking_save_file()
        else {
            return Ok(false);
        };
        std::fs::copy(from, path.into_path()?)?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

// ---------- « Partout » and the space's devices (ESC-539) ----------
//
// Served: the window asks them of each space through its own connection (this computer's core over the IPC).

/// What waits in this core at a glance: the switcher of the title bar and « Partout » read it of a space the window is not on.
/// `counts`: the numbers alone (the window's policy denies the aggregate view for this space).
#[tauri::command(async)]
pub fn space_glance(core: CoreState, counts: Option<bool>) -> crate::glance::Glance {
    core.glance(counts.unwrap_or(false))
}

/// A project's board as the phone's tab « Kanban » reads it (MO-7): the projects, the one shown (`project_id`, else
/// the first), the counts of its columns and its tickets.
#[tauri::command(async)]
pub fn board_glance(core: CoreState, project_id: Option<String>) -> crate::glance::BoardGlance {
    core.board_glance(project_id.as_deref())
}

/// The devices paired to this core's remote API (Réglages de l'espace › Appareils), then those gone of themselves
/// whose line remains (ESC-951: `leftAt`), each `pairedBy` naming one of the list.
#[tauri::command(async)]
pub fn remote_devices(core: CoreState) -> Vec<crate::remoteapi::devices::Device> {
    crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone()).shown()
}

/// Who asks a revocation, as its trace keeps it (SR1-02): the device of the connection that called, by its name, or
/// the window; never a name the caller gives.
fn revoker(devices: &crate::remoteapi::devices::Devices) -> String {
    match crate::remoteapi::current_device() {
        Some(id) => devices.name_of(&id).unwrap_or(id),
        None => tr!("la fenêtre d’Escouade", "Escouade’s window"),
    }
}

/// The device `id` revoked, and the devices paired from it with it (SR1-02): the API closes their connections within
/// two seconds. Who asked is the caller (`revoker`). False when there was none.
#[tauri::command(async)]
pub fn remote_device_revoke(core: CoreState, id: String) -> Res<bool> {
    admin_caller(&core, "remote_device_revoke")?;
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    let by = revoker(&devices);
    // A device gone of itself is revoked for its line (ESC-951): its name is in what is shown.
    let name = devices
        .shown()
        .into_iter()
        .find(|d| d.id == id)
        .map(|d| d.name);
    let revoked = devices.revoke_by(&id, Some(&by)).map_err(err)?;
    // Its phone's peer goes at once (ESC-570), not at the tunnel's next look.
    if revoked {
        core.phone.drop_revoked();
        crate::server::admin::journal(
            core.data.root(),
            "revoke",
            &by,
            serde_json::json!({ "device": id, "name": name }),
        );
    }
    Ok(revoked)
}

/// Who asks a gesture of the server's administration (ESC-1): the window, or a device of the scope `computer`, by its
/// name. Any other is refused, the refusal journaled (`server::admin`) with the command it asked.
fn admin_caller(core: &crate::core::Core, command: &str) -> Res<String> {
    let Some(id) = crate::remoteapi::current_device() else {
        return Ok(tr!("la fenêtre d’Escouade", "Escouade’s window"));
    };
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    match devices.get(&id) {
        Some(d) if d.scope == crate::remoteapi::Scope::Computer => Ok(d.name),
        other => {
            let who = other.map(|d| d.name).unwrap_or(id);
            crate::server::admin::journal(
                core.data.root(),
                "refused",
                &who,
                serde_json::json!({ "command": command }),
            );
            Err(tr!(
                "Seul un poste appairé administre le serveur : pas un téléphone.",
                "Only a paired computer administers the server: not a phone."
            ))
        }
    }
}

/// The server's state (ESC-1, Réglages › Général of a server's space): its version, since when it runs, where its API
/// listens, what runs it (Docker, Coolify, systemd), its agents in a turn, its devices. None from a core that is not a
/// server's. A computer's alone.
#[tauri::command(async)]
pub fn server_overview(core: CoreState) -> Res<Option<crate::server::admin::Overview>> {
    admin_caller(&core, "server_overview")?;
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    Ok(crate::server::admin::overview(
        &core.data,
        devices.list().len(),
    ))
}

/// The end of the server's log (ESC-1): its last `lines` (200 by default, 1000 at most), the oldest first. A
/// computer's alone: the log names devices and projects.
#[tauri::command(async)]
pub fn server_logs(core: CoreState, lines: Option<usize>) -> Res<crate::server::admin::Logs> {
    admin_caller(&core, "server_logs")?;
    Ok(crate::server::admin::logs(
        core.data.root(),
        lines.unwrap_or(200),
    ))
}

/// Refused from a core that no `escouade-server` runs: the gestures of the team's machine (ESC-34) are a server's.
fn a_server(core: &crate::core::Core) -> Res<()> {
    if crate::server::status::read(&core.data).is_some() {
        Ok(())
    } else {
        Err(tr!(
            "Ce geste est celui d’un serveur : va sur l’espace d’un serveur.",
            "This gesture is a server's: go to a server's space."
        ))
    }
}

/// « Entrer dans l'équipe comme machine » (ESC-34, `escouade-server team pair` without a terminal): the code an
/// administrator shows (« Inscrire une machine de l'équipe ») and the machine's name, left for the server as the command
/// leaves them (`server::teampair`, the same PAKE and the same join, no other path). The id of the request, whose
/// answer `server_team_pair_answer` reads. A computer's alone; journaled without the code.
#[tauri::command(async)]
pub fn server_team_pair(
    core: CoreState,
    server: String,
    code: String,
    name: String,
) -> Res<String> {
    let who = admin_caller(&core, "server_team_pair")?;
    a_server(&core)?;
    let (server, code, name) = (server.trim(), code.trim(), name.trim());
    if server.is_empty() || code.is_empty() {
        return Err(tr!(
            "L’adresse du serveur d’équipe et le code sont demandés.",
            "The team server's address and the code are needed."
        ));
    }
    if server.len() > 300 || code.len() > 40 || name.chars().count() > 80 {
        return Err(tr!("Trop long.", "Too long."));
    }
    let id = format!(
        "{}{}",
        hex::encode(crate::model::now_ms().to_be_bytes()),
        crate::model::new_id()
    );
    crate::server::teampair::ask(
        core.data.root(),
        &crate::server::teampair::Request {
            server: server.to_string(),
            code: code.to_string(),
            name: name.to_string(),
            id: id.clone(),
        },
    )
    .map_err(err)?;
    // Never the code.
    crate::server::admin::journal(
        core.data.root(),
        "team-pair",
        &who,
        serde_json::json!({ "server": server, "name": name }),
    );
    Ok(id)
}

/// The server's answer to « Entrer dans l'équipe comme machine » (ESC-34), once it came: the team and the six words of
/// the machine's request (for the window alone, never journaled), or why not. None while the server waits for the
/// administrator's device: the window asks again.
#[tauri::command(async)]
pub fn server_team_pair_answer(
    core: CoreState,
    id: String,
) -> Res<Option<crate::server::teampair::Answer>> {
    let who = admin_caller(&core, "server_team_pair_answer")?;
    let answer = crate::server::teampair::answer(core.data.root(), &id);
    if let Some(a) = &answer {
        crate::server::admin::journal(
            core.data.root(),
            "team-pair-answer",
            &who,
            serde_json::json!({ "team": a.team, "error": a.error }),
        );
    }
    Ok(answer)
}

/// The window gave up waiting (ESC-34): its request dropped while the server has not taken it.
#[tauri::command(async)]
pub fn server_team_pair_cancel(core: CoreState, id: String) -> Res<()> {
    let who = admin_caller(&core, "server_team_pair_cancel")?;
    crate::server::teampair::forget(core.data.root(), &id);
    crate::server::admin::journal(
        core.data.root(),
        "team-pair-cancel",
        &who,
        serde_json::json!({}),
    );
    Ok(())
}

/// The team's Overseer of this machine (ESC-34), as Réglages › Overseer of a server's space shows it: its setting
/// (`teams/overseer.json`) and what the server last said of it (`teamoverseer::status_text`, the window's words).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamOverseerState {
    pub enabled: bool,
    pub stopped: bool,
    pub engine: String,
    pub model: String,
    /// What it does, in the server's language.
    pub text: String,
    pub status: crate::teamoverseer::Status,
}

fn team_overseer_state(core: &crate::core::Core) -> TeamOverseerState {
    let teams = core.data.root().join("teams");
    let config = crate::teamoverseer_core::read_config(&teams);
    let status = crate::teamoverseer_core::read_status(&teams);
    TeamOverseerState {
        enabled: config.enabled,
        stopped: config.stopped,
        engine: config.engine().as_str().to_string(),
        model: config.model(),
        text: crate::teamoverseer::status_text_for(
            crate::i18n::ui(),
            &status,
            crate::model::now_ms(),
            crate::teamoverseer_core::every().as_millis() as u64,
            crate::teamoverseer::Reader::Window,
        ),
        status,
    }
}

/// The team's Overseer of this machine (ESC-34, `escouade-server team overseer status`). None from a core that no
/// server runs. A computer's alone.
#[tauri::command(async)]
pub fn server_team_overseer(core: CoreState) -> Res<Option<TeamOverseerState>> {
    admin_caller(&core, "server_team_overseer")?;
    if a_server(&core).is_err() {
        return Ok(None);
    }
    Ok(Some(team_overseer_state(&core)))
}

/// Turns the team's Overseer of this machine on (`on`, with its harness and its model), off (`off`) or stops it
/// without the server (`stop`), as `escouade-server team overseer` does (ESC-34): the setting written, which the server
/// reads again within its pass and judges by the policies. A computer's alone; journaled.
#[tauri::command(async)]
pub fn server_team_overseer_set(
    core: CoreState,
    what: String,
    engine: Option<String>,
    model: Option<String>,
) -> Res<TeamOverseerState> {
    use crate::teamoverseer_core::Gesture;
    let who = admin_caller(&core, "server_team_overseer_set")?;
    a_server(&core)?;
    let gesture = match what.as_str() {
        "on" => Gesture::On,
        "off" => Gesture::Off,
        "stop" => Gesture::Stop,
        _ => return Err(format!("{what}?")),
    };
    // A harness's id, never any text: the core keeps each id it meets.
    let engine = engine.map(|e| e.trim().to_string());
    if engine.as_deref().is_some_and(|e| {
        e.len() > 40
            || !e
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    }) {
        return Err(tr!("Harness inconnu.", "Unknown harness."));
    }
    if model.as_deref().is_some_and(|m| m.len() > 200) {
        return Err(tr!("Modèle trop long.", "Model too long."));
    }
    let teams = core.data.root().join("teams");
    let config =
        crate::teamoverseer_core::apply(&teams, gesture, engine.as_deref(), model.as_deref())
            .map_err(err)?;
    crate::server::admin::journal(
        core.data.root(),
        "team-overseer",
        &who,
        serde_json::json!({
            "what": what,
            "engine": config.engine().as_str(),
            "model": config.model(),
        }),
    );
    Ok(team_overseer_state(&core))
}

/// « Sauvegarder le serveur » (ESC-35, docs/REMOTE.md « Sauvegarder le serveur »): the server archives itself while it
/// runs (`server::backup`), its state saved first; the computer reads the archive by chunks (`server_backup_read`) and
/// seals it on its side (`backup_seal_*`). Nothing of it is written on the server. `projects`: the projects and their
/// worktrees go too (the default). A computer's alone, journaled; refused on a core that is not a server's.
#[tauri::command(async)]
pub fn server_backup_start(
    core: CoreState,
    projects: Option<bool>,
) -> Res<crate::server::backup::Started> {
    let who = admin_caller(&core, "server_backup_start")?;
    if crate::server::status::read(&core.data).is_none() {
        return Err(tr!(
            "Ce cœur n’est pas un serveur : il ne se sauvegarde pas ainsi.",
            "This core is not a server: it is not backed up this way."
        ));
    }
    let with = projects.unwrap_or(true);
    core.save_now();
    let data = core.data.root().to_path_buf();
    let home = crate::server::backup::home(&data);
    let mut folders: Vec<std::path::PathBuf> = core
        .projects
        .read()
        .iter()
        .map(|p| std::path::PathBuf::from(&p.path))
        .collect();
    folders.extend(core.agents.read().values().filter_map(|h| {
        h.lock()
            .meta
            .worktree
            .as_ref()
            .map(|w| std::path::PathBuf::from(&w.path))
    }));
    let parts = crate::server::backup::parts(&home, &data, &folders, with);
    let left = if with { Vec::new() } else { folders };
    let started = crate::server::backup::start(&data, parts, left)?;
    crate::server::admin::journal(
        &data,
        "backup-start",
        &who,
        serde_json::json!({ "projects": with, "parts": started.parts }),
    );
    Ok(started)
}

/// The next chunk of the backup `id` (`tar.gz`, about a megabyte), raw; empty once the archive is whole. A computer's
/// alone.
#[tauri::command(async)]
pub fn server_backup_read(core: CoreState, id: String) -> Res<tauri::ipc::Response> {
    admin_caller(&core, "server_backup_read")?;
    let chunk = crate::server::backup::read(core.data.root(), &id)?;
    Ok(tauri::ipc::Response::new(chunk))
}

/// The backup `id` let go, `saved` when the computer kept its file: what it held (none when it stopped before its
/// end), journaled with who asked and the bytes sent.
#[tauri::command(async)]
pub fn server_backup_end(
    core: CoreState,
    id: String,
    saved: bool,
) -> Res<Option<crate::server::backup::Summary>> {
    let who = admin_caller(&core, "server_backup_end")?;
    let (summary, sent) = crate::server::backup::end(core.data.root(), &id)?;
    let (event, what) = match (&summary, saved) {
        (Some(s), true) => (
            "backup",
            serde_json::json!({
                "sent": sent,
                "files": s.files,
                "bytes": s.bytes,
                "bases": s.bases,
                "changed": s.changed_count,
                "unreadable": s.unreadable,
            }),
        ),
        _ => (
            "backup-stopped",
            serde_json::json!({ "sent": sent, "whole": summary.is_some() }),
        ),
    };
    crate::server::admin::journal(core.data.root(), event, &who, what);
    Ok(summary)
}

/// « Sauvegarder le serveur », on the computer (ESC-35): the file `path` (chosen in the system's dialog) begun as a
/// sealed backup under `passphrase` (12 characters at least), written beside it until it is whole. Its handle. The
/// window's alone: never served at a distance.
#[tauri::command(async)]
pub fn backup_seal_open(
    path: String,
    passphrase: String,
    server: String,
    version: String,
) -> Res<String> {
    crate::backupseal::open_file(std::path::Path::new(&path), &passphrase, &server, &version)
        .map_err(err)
}

/// Bytes of the server's archive (raw, `x-handle`), sealed into the file of that handle. The archive's bytes so far.
#[tauri::command(async)]
pub fn backup_seal_write(request: crate::remoteapi::Body) -> Res<u64> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets de la sauvegarde viennent bruts, pas en JSON.",
            "The bytes of the backup come raw, not as JSON."
        ));
    };
    let Some(handle) = header(&request, "x-handle") else {
        return Err(tr!("Sauvegarde non dite.", "No backup said."));
    };
    crate::backupseal::write_file(&handle, bytes).map_err(err)
}

/// The sealed file of `handle` ended: kept in its place (`keep`), else removed. Its path and size when kept.
#[tauri::command(async)]
pub fn backup_seal_finish(handle: String, keep: bool) -> Res<Option<crate::backupseal::Saved>> {
    crate::backupseal::finish_file(&handle, keep).map_err(err)
}

/// « Ouvrir une sauvegarde… » (ESC-35): the sealed backup `from` opened with `passphrase` into the `tar.gz` `to`, for
/// its restoration. A wrong passphrase or a damaged file writes nothing. The window's alone.
#[tauri::command(async)]
pub fn backup_unseal(
    from: String,
    to: String,
    passphrase: String,
) -> Res<crate::backupseal::Saved> {
    crate::backupseal::unseal_file(
        std::path::Path::new(&from),
        std::path::Path::new(&to),
        &passphrase,
    )
    .map_err(err)
}

/// « Restaurer une sauvegarde » (ESC-78, docs/REMOTE.md « Restaurer le serveur »): whether this server may be
/// restored (a new one: no project, no agent), what starts it again, the room left. A computer's alone.
#[tauri::command(async)]
pub fn server_restore_check(core: CoreState) -> Res<crate::server::restore::Check> {
    admin_caller(&core, "server_restore_check")?;
    not_a_server_restored(&core)?;
    Ok(restore_check(&core))
}

fn restore_check(core: &crate::core::Core) -> crate::server::restore::Check {
    crate::server::restore::check(
        core.data.root(),
        core.projects.read().len(),
        core.agents.read().len(),
    )
}

fn not_a_server_restored(core: &crate::core::Core) -> Res<()> {
    if crate::server::status::read(&core.data).is_none() {
        return Err(tr!(
            "Ce cœur n’est pas un serveur : il ne se restaure pas ainsi.",
            "This core is not a server: it is not restored this way."
        ));
    }
    Ok(())
}

/// Refused on a server in use, journaled with why.
fn fresh_or_refused(core: &crate::core::Core, who: &str, step: &str) -> Res<()> {
    let c = restore_check(core);
    if let Some(why) = crate::server::restore::refusal(&c) {
        crate::server::admin::journal(
            core.data.root(),
            "restore-refused",
            who,
            serde_json::json!({ "step": step, "projects": c.projects, "agents": c.agents, "pending": c.pending }),
        );
        return Err(why);
    }
    Ok(())
}

/// A restoration begun on this new server for an archive of `size` bytes at most (the sealed file's): its id. The
/// archive comes by `server_restore_write`, apart from the live folders. A computer's alone, journaled; refused on a
/// server in use.
#[tauri::command(async)]
pub fn server_restore_start(core: CoreState, size: u64) -> Res<String> {
    let who = admin_caller(&core, "server_restore_start")?;
    not_a_server_restored(&core)?;
    fresh_or_refused(&core, &who, "start")?;
    let id = crate::server::restore::start(core.data.root(), size, &who)?;
    crate::server::admin::journal(
        core.data.root(),
        "restore-start",
        &who,
        serde_json::json!({ "size": size }),
    );
    Ok(id)
}

/// Bytes of the archive (raw, `x-restore`: its id), written apart. The bytes so far. A computer's alone.
#[tauri::command(async)]
pub fn server_restore_write(core: CoreState, request: crate::remoteapi::Body) -> Res<u64> {
    admin_caller(&core, "server_restore_write")?;
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets de la sauvegarde viennent bruts, pas en JSON.",
            "The bytes of the backup come raw, not as JSON."
        ));
    };
    let Some(id) = header(&request, "x-restore") else {
        return Err(tr!("Restauration non dite.", "No restoration said."));
    };
    crate::server::restore::write(core.data.root(), &id, bytes)
}

/// The archive `id` whole: checked (its names, its links, its size against the room left) before anything is written,
/// written apart, then the server stops in a moment for its supervisor to start it on the restored folders (the
/// folders of before kept until it serves). What it holds. Refused: nothing kept, journaled with why.
#[tauri::command(async)]
pub fn server_restore_finish(core: CoreState, id: String) -> Res<crate::server::restore::Report> {
    let who = admin_caller(&core, "server_restore_finish")?;
    let root = core.data.root().to_path_buf();
    if let Err(e) = fresh_or_refused(&core, &who, "finish") {
        let _ = crate::server::restore::cancel(&root, &id);
        return Err(e);
    }
    let home = crate::server::backup::home(&root);
    match crate::server::restore::finish(&root, &home, &id) {
        Ok(report) => {
            crate::server::admin::journal(
                &root,
                "restore-ready",
                &who,
                serde_json::json!({
                    "files": report.files,
                    "bytes": report.bytes,
                    "projects": report.projects,
                    "harnesses": report.harnesses,
                    "outside": report.outside,
                }),
            );
            core.save_now();
            crate::server::restore::restart_soon(&root);
            Ok(report)
        }
        Err(e) => {
            crate::server::admin::journal(
                &root,
                "restore-refused",
                &who,
                serde_json::json!({ "step": "check", "error": e }),
            );
            Err(e)
        }
    }
}

/// The restoration `id` let go before its end: nothing kept apart. A computer's alone, journaled.
#[tauri::command(async)]
pub fn server_restore_cancel(core: CoreState, id: String) -> Res<()> {
    let who = admin_caller(&core, "server_restore_cancel")?;
    crate::server::restore::cancel(core.data.root(), &id)?;
    crate::server::admin::journal(
        core.data.root(),
        "restore-stopped",
        &who,
        serde_json::json!({}),
    );
    Ok(())
}

/// The last restoration of this server, as it ended (restored, or undone), none when it never was: what the computer
/// shows once reconnected. A computer's alone.
#[tauri::command(async)]
pub fn server_restore_status(core: CoreState) -> Res<Option<crate::server::restore::Outcome>> {
    admin_caller(&core, "server_restore_status")?;
    Ok(crate::server::restore::outcome(core.data.root()))
}

/// « Restaurer une sauvegarde », on the computer (ESC-78): the sealed backup `from` opened with `passphrase` for its
/// restoration, its first block checked (a wrong passphrase said before anything is sent). Its head and handle. The
/// window's alone: the passphrase never leaves this computer.
#[tauri::command(async)]
pub fn backup_restore_open(from: String, passphrase: String) -> Res<crate::backupseal::Reading> {
    crate::backupseal::read_open(std::path::Path::new(&from), &passphrase).map_err(err)
}

/// The next bytes of the archive of `handle` (raw), empty at its end, which its last block proves.
#[tauri::command(async)]
pub fn backup_restore_read(handle: String) -> Res<tauri::ipc::Response> {
    crate::backupseal::read_next(&handle)
        .map(tauri::ipc::Response::new)
        .map_err(err)
}

/// The reading of `handle` let go.
#[tauri::command(async)]
pub fn backup_restore_close(handle: String) -> Res<()> {
    crate::backupseal::read_close(&handle);
    Ok(())
}

/// Where the server's own update stands (ESC-702, Réglages › Général of a server's space): its version, the version
/// found, its switch and its channel, the image's command. None from a core that is not a server's (the window's own).
/// The window, or a device of the scope `computer`.
#[tauri::command(async)]
pub fn server_update_state(core: CoreState) -> Res<Option<crate::server::autoupdate::State>> {
    computer_caller(&core)?;
    Ok(core.server_update.get().map(|u| u.state()))
}

/// « Mettre à jour le serveur » (ESC-702) from a client on the server: `version` put in place as the automatic update
/// does (signed, never older than the server), the server restarted once at rest. A device of the scope `computer`
/// alone, never a phone; refused in the image (a new image is the update) and without systemd. Answers the version
/// aimed at.
#[tauri::command(async)]
pub fn server_update_start(core: CoreState, version: String) -> Res<String> {
    computer_caller(&core)?;
    let Some(update) = core.server_update.get() else {
        return Err(tr!(
            "Ce cœur n’est pas un serveur : il ne se met pas à jour ainsi.",
            "This core is not a server: it does not update itself this way."
        ));
    };
    log::info!(
        "escouade-server update: {version} asked by {}",
        crate::remoteapi::current_device().unwrap_or_else(|| "the window".into())
    );
    update.ask(&version).map_err(err)
}

/// A phone's QR code (ESC-570, Réglages › Téléphone; Réglages de l'espace › Appareils on a server): ten minutes, one
/// phone; it takes the place of the code that waited. The window, or a device of the scope `computer`.
#[tauri::command(async)]
pub fn phone_pair_qr(core: CoreState) -> Res<crate::phone::PairQr> {
    computer_caller(&core)?;
    let by = crate::remoteapi::current_device();
    core.phone
        .pair_qr(&core.data, by.as_deref(), !core.phone.is_server(), None)
        .map_err(err)
}

// ---------- the notifications of the phone's PWA by Web Push (ESC-6) ----------

/// The browser's device of the call (BC-2), its id: the window and a device of a token are refused (they have no
/// browser's push subscription).
fn web_push_caller(core: &Core) -> Res<String> {
    let refused = || {
        tr!(
            "Seule l’app du téléphone servie par le serveur (PWA) s’abonne aux notifications Web Push.",
            "Only the phone's app served by the server (PWA) subscribes to Web Push notifications."
        )
    };
    let id = crate::remoteapi::current_device().ok_or_else(refused)?;
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    devices.browser(&id).map(|d| d.id).ok_or_else(refused)
}

/// What the PWA needs to subscribe (ESC-6): the server's VAPID public key (made at its first start, or now), and
/// whether this device is subscribed already.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPushState {
    pub key: String,
    pub subscribed: bool,
    /// The endpoint kept, for the page to tell whether it is still its browser's.
    pub endpoint: Option<String>,
}

#[tauri::command(async)]
pub fn push_web_state(core: CoreState) -> Res<WebPushState> {
    let id = web_push_caller(&core)?;
    let vapid = crate::webpush::Vapid::ensure(&*core.secrets).map_err(err)?;
    let kept = crate::webpush::subscription_of(&*core.secrets, &id);
    Ok(WebPushState {
        key: vapid.public_key(),
        subscribed: kept.is_some(),
        endpoint: kept.map(|s| s.endpoint),
    })
}

/// This device's Web Push subscription kept (ESC-6), in place of the one it had: refused for a push service that is
/// not a known one (Google, Mozilla, Apple) or keys that are not RFC 8291's.
#[tauri::command(async)]
pub fn push_web_subscribe(core: CoreState, subscription: crate::webpush::Subscription) -> Res<()> {
    let id = web_push_caller(&core)?;
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    crate::webpush::subscribe(&devices, &*core.secrets, &id, subscription).map_err(err)?;
    log::info!("Web Push: device {id} subscribed");
    Ok(())
}

/// This device's Web Push subscription forgotten (ESC-6): false when it had none.
#[tauri::command(async)]
pub fn push_web_unsubscribe(core: CoreState) -> Res<bool> {
    let id = web_push_caller(&core)?;
    crate::webpush::unsubscribe(&*core.secrets, &id).map_err(err)
}

/// A pairing code (S5): ten minutes, one device; it takes the place of the one that waited. Asked by the window or a
/// device of the scope `computer` (`admin_caller`), never a phone; the device born of it is of the asker's line
/// (`paired_by`), revoked with it, even once the asker left of itself (SR1-02, ESC-951).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairCode {
    pub code: String,
    pub expires_at: i64,
    /// The short fingerprint of the server's own certificate (EX-2, `docs/TEAM-MULTI.md` § 4.5), when it serves one:
    /// shown beside the code (`ABCD-EFGH · AB3D-EF5G-HJ6K-MN7P`), compared by the new device before the code leaves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

/// The window, or a device of the scope `computer` (ESC-570): a phone never makes devices, even should its command's
/// scope be checked elsewhere.
fn computer_caller(core: &crate::core::Core) -> Res<()> {
    let Some(id) = crate::remoteapi::current_device() else {
        return Ok(());
    };
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    match devices.get(&id) {
        Some(d) if d.scope == crate::remoteapi::Scope::Computer => Ok(()),
        _ => Err(phone_makes_no_device(crate::i18n::ui())),
    }
}

/// Why a phone is refused a pairing code: the gesture of the app that makes one (ESC-876), never a command of the server.
pub(crate) fn phone_makes_no_device(lang: crate::i18n::Lang) -> String {
    tr_in!(
        lang,
        "Un téléphone ne crée pas d’appareil. Crée le code sur un poste, dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ».",
        "A phone does not make devices. Create the code on a computer, in a space already paired with this server: Settings › Devices › “Create a code”."
    )
}

#[tauri::command(async)]
pub fn remote_pair_code(core: CoreState) -> Res<PairCode> {
    let who = admin_caller(&core, "remote_pair_code")?;
    let code = crate::remoteapi::pairing::create_by(
        &core.data,
        crate::model::now_ms(),
        crate::remoteapi::current_device().as_deref(),
    )
    .map_err(err)?;
    // Never the code: who made one, and until when it holds.
    crate::server::admin::journal(
        core.data.root(),
        "pair-code",
        &who,
        serde_json::json!({ "expiresAt": code.expires_at }),
    );
    Ok(PairCode {
        code: code.text,
        expires_at: code.expires_at,
        fingerprint: crate::remoteapi::server::fingerprint_for(core.data.root()).map(|f| f.short()),
    })
}

// ---------- Réglages de l'espace › Réseau privé (RP-4, ESC-600) ----------
//
// Served to a computer: a server's window asks them of its core (the interface is RP-5's). No MCP tool reads or writes
// a project's list (R5).

/// The private network of this core: served or not, denied by a policy, the entry's address, the connectors and their
/// state, the codes that wait (never a code), those removed.
#[tauri::command(async)]
pub fn private_network_status(core: CoreState) -> Res<crate::privateentry::Status> {
    Ok(core.private_network_status())
}

/// A pairing code for a connector to be named `name` (« Ajouter un connecteur »): 8 letters, 10 minutes, once, and the
/// entry's address. Refused by the policy `servers.privateNetwork`, and on a core that serves no private network.
#[tauri::command(async)]
pub fn private_network_pair(core: CoreState, name: String) -> Res<crate::privateentry::Code> {
    computer_caller(&core)?;
    let (code, entry) = core.pair_connector(&name).map_err(err)?;
    Ok(crate::privateentry::Code {
        code: code.text,
        expires_at: code.expires_at,
        entry,
    })
}

/// The connector `id` removed: its key no longer holds, its channel is closed, a trace is kept. False when none.
#[tauri::command(async)]
pub fn private_network_remove(core: CoreState, id: String) -> Res<bool> {
    computer_caller(&core)?;
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    let by = revoker(&devices);
    core.remove_connector(&id, &by).map_err(err)
}

/// The private network of `project`, as Réglages du projet › Réseau privé shows it (RP-5): the hosts it reaches, each
/// with its connector, what its `.escouade.yml` (or its team's) proposes and its fingerprint, what its team imposes.
#[tauri::command(async)]
pub fn private_network_project(
    core: CoreState,
    project: String,
) -> Res<crate::privatelist::ProjectNetwork> {
    core.project_network(&project).map_err(err)
}

/// « Accepter cette liste » (RP-5): the list the project's `.escouade.yml` proposes, if it is still the one read (`hash`,
/// its fingerprint), becomes its list; asked for again when it changes.
#[tauri::command(async)]
pub fn private_network_accept(
    core: CoreState,
    project: String,
    hash: String,
) -> Res<crate::privatelist::ProjectNetwork> {
    computer_caller(&core)?;
    core.accept_network_proposal(&project, &hash).map_err(err)
}

/// The list of `project` written, within its connectors' ceilings (empty: it reaches no private network).
#[tauri::command(async)]
pub fn private_network_set_project(
    core: CoreState,
    project: String,
    hosts: Vec<escouade_gate::Allowed>,
) -> Res<escouade_gate::ProjectList> {
    computer_caller(&core)?;
    core.set_project_hosts(&project, hosts).map_err(err)
}

/// The gate's journal: its last connections (1 000), the oldest first, never what went through nor a token.
#[tauri::command(async)]
pub fn private_network_journal(core: CoreState) -> Res<Vec<escouade_gate::Entry>> {
    Ok(core.gate_journal())
}

// ---------- Réglages › Téléphone (ESC-567) ----------
//
// Served: a server's window asks them of its core (Réglages de l'espace › Téléphone), the desktop's of its own.

/// The phone's access as Réglages › Téléphone shows it: on or off, the port, the tunnel, the box, the public address,
/// Tailscale, the phones.
#[tauri::command]
pub async fn phone_status(core: CoreState<'_>) -> Res<crate::phone::Status> {
    let core = core.inner().clone();
    Ok(core.phone.status(&core).await)
}

/// The phone's access changed: on or off, its UDP port, Tailscale on or off, STUN on or off; applied at once. Refused when a policy
/// of the device forbids it (`servers.remoteApi`, `servers.phone`), or when the port does not open (said as such).
#[tauri::command]
pub async fn phone_set(
    core: CoreState<'_>,
    enabled: Option<bool>,
    port: Option<u16>,
    tailscale: Option<bool>,
    stun: Option<bool>,
) -> Res<crate::phone::Status> {
    let core = core.inner().clone();
    if let Some(on) = stun {
        core.phone.set_stun(on).map_err(err)?;
    }
    core.phone
        .set(&core, enabled, port, tailscale)
        .await
        .map_err(err)?;
    Ok(core.phone.status(&core).await)
}

/// The network looked at again now: the box, the public address, Tailscale.
#[tauri::command]
pub async fn phone_check(core: CoreState<'_>) -> Res<crate::phone::Status> {
    let core = core.inner().clone();
    core.phone.check().await;
    Ok(core.phone.status(&core).await)
}

/// The tunnel's key changed: every phone must be paired again.
#[tauri::command]
pub async fn phone_rotate_key(core: CoreState<'_>) -> Res<crate::phone::Status> {
    let core = core.inner().clone();
    core.phone.rotate_key().map_err(err)?;
    Ok(core.phone.status(&core).await)
}

/// A phone removed (Réglages › Téléphone): what was done.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneRemoved {
    /// Its peer was one, and is gone from the tunnel.
    pub removed: bool,
    /// Its peer was paired as a device (`peer.device`): that device's token was revoked with it.
    pub revoked: bool,
    /// Its peer was never paired as a device: no token was tied to it, none was revoked (said so).
    pub never_linked: bool,
}

/// A phone removed from the tunnel, its sessions and connections cut, and the device it was paired as revoked (SR1-03),
/// with the devices paired from it: its token no longer passes by any way (Tailscale, the loopback, another peer).
#[tauri::command(async)]
pub fn phone_remove(core: CoreState, id: String) -> Res<PhoneRemoved> {
    let Some(peer) = core.phone.take_peer(&id).map_err(err)? else {
        return Ok(PhoneRemoved {
            removed: false,
            revoked: false,
            never_linked: false,
        });
    };
    let Some(device) = peer.device else {
        return Ok(PhoneRemoved {
            removed: true,
            revoked: false,
            never_linked: true,
        });
    };
    let devices = crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
    let by = revoker(&devices);
    let revoked = devices.revoke_by(&device, Some(&by)).map_err(err)?;
    Ok(PhoneRemoved {
        removed: true,
        revoked,
        never_linked: false,
    })
}

// ---------- What changes machines on a server (ESC-538) ----------
//
// This computer's side of what a server's window does here: the files of its agents kept in the downloads, its ports
// relayed, its notifications shown. Always this computer's (`desk`).

/// A file of a server's agent received on this computer (S12): its bytes, raw, kept in `Téléchargements/Escouade/<espace>`
/// (headers `x-space`, `x-name`), then opened (`x-open: 1`) when it is an image or a PDF (ESC-629), else shown in its
/// folder (as with `x-reveal: 1`). What it became.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn received_save(
    core: CoreState,
    request: crate::remoteapi::Body,
) -> Res<crate::servers::received::Received> {
    let Some(bytes) = request.raw() else {
        return Err(tr!(
            "Les octets d’un fichier reçu viennent bruts, pas en JSON.",
            "The bytes of a received file come raw, not as JSON."
        ));
    };
    let space = header(&request, "x-space").unwrap_or_default();
    let name = header(&request, "x-name").unwrap_or_else(|| "fichier".into());
    let downloads = crate::servers::received::downloads();
    let mut got = crate::servers::received::save(&downloads, &space, &name, bytes).map_err(err)?;
    let path = std::path::PathBuf::from(&got.path);
    // Come from another computer: Gatekeeper judges it as any download (macOS).
    crate::quarantine::mark(&path);
    // Opened only when it is on the list of what Escouade opens by the system (ESC-629): an image or a PDF.
    if request.header("x-open") == Some("1")
        && got.opens == crate::servers::received::Opening::System.as_str()
    {
        core.host
            .open(
                crate::host::Opened::Path(path),
                std::slice::from_ref(&downloads),
            )
            .map_err(err)?;
        got.opened = true;
    } else if request.header("x-reveal") == Some("1") || request.header("x-open") == Some("1") {
        core.host
            .open(crate::host::Opened::Reveal(path), &[downloads])
            .map_err(err)?;
    }
    Ok(got)
}

/// A copy received before, opened again or shown in its folder: only one of Escouade's downloads, only an image or a PDF
/// opened (ESC-629).
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn received_show(core: CoreState, path: String, reveal: bool) -> Res<()> {
    let downloads = crate::servers::received::downloads();
    let file = crate::servers::received::shown(&downloads, std::path::Path::new(&path), reveal)
        .map_err(err)?;
    core.host
        .open(
            if reveal {
                crate::host::Opened::Reveal(file)
            } else {
                crate::host::Opened::Path(file)
            },
            &[downloads],
        )
        .map_err(err)
}

/// The port `port` of the server the window is on relayed to this computer's 127.0.0.1 (a test server; `same`: the
/// return of a sign-in on `localhost`, only on the same port). The ports, or why not.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn server_relay(
    servers: ServersState<'_>,
    port: u16,
    same: Option<bool>,
) -> Res<crate::servers::Outcome<crate::servers::Relayed>> {
    Ok(match servers.relay(port, same.unwrap_or(false)).await {
        Ok(value) => crate::servers::Outcome::Ok { value },
        Err(problem) => crate::servers::Outcome::Problem { problem },
    })
}

/// What a server's host published, shown on this computer (ESC-538): `chime`, `flash`, `notify` (`title` already named
/// by its space, `body`; `clicked` told when the user clicks it), `waiting` (the tray's count). The taskbar and the
/// notification only when the window is not looked at, as the desktop does. Whether it was shown.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn server_alert(
    core: CoreState,
    kind: String,
    title: Option<String>,
    body: Option<String>,
    count: Option<usize>,
    clicked: Channel<bool>,
) -> bool {
    // The e2e read what would be shown, nothing shown for real.
    if cfg!(debug_assertions) {
        if let Some(log) = std::env::var_os("ESCOUADE_ALERT_LOG").filter(|v| !v.is_empty()) {
            use std::io::Write;
            let line =
                serde_json::json!({ "kind": kind, "title": title, "body": body, "count": count });
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log)
            {
                let _ = writeln!(f, "{line}");
            }
            if kind == "notify" {
                let _ = clicked.send(true);
            }
            return true;
        }
    }
    match kind.as_str() {
        "chime" => core.host.chime(),
        "waiting" => core
            .host
            .show_waiting(count.unwrap_or(0), crate::i18n::ui()),
        "flash" if !core.host.attended() => core.host.flash(),
        "notify" if !core.host.attended() => {
            core.host.notify(
                &title.unwrap_or_default(),
                &body.unwrap_or_default(),
                Box::new(move || {
                    let _ = clicked.send(true);
                }),
            );
        }
        _ => return false,
    }
    true
}

/// The voice's settings of this computer (ESC-538): on a server, the window shows and saves these, not the server's —
/// the microphone, the transcription and the keys of the voice are this computer's.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn local_voice_get(core: CoreState) -> crate::model::VoiceSettings {
    core.settings.read().voice.clone()
}

/// The voice's settings of this computer saved (ESC-538), the others as they are.
#[cfg(feature = "desktop")]
#[tauri::command(async)]
pub fn local_voice_set(
    core: CoreState,
    voice_state: Maybe<Arc<crate::voice::Voice>>,
    voice: crate::model::VoiceSettings,
) -> Res<()> {
    let mut settings = core.settings.read().clone();
    settings.voice = voice;
    core.save_window_settings(settings).map_err(err)?;
    if let Some(v) = voice_state.get() {
        v.conversation_tune(&conv_choice(&core.settings.read(), &*core.secrets, &v.catalog).0);
    }
    Ok(())
}

/// The driving of the row `key` (`drive_browser`, ESC-679): who drives it, who has the hand, the last gesture,
/// whether « Continuer » waits, the requests to fill a password. For the band of AB-8.
#[tauri::command]
pub fn browser_drive_state(
    pages: State<Arc<crate::devpage::Pages>>,
    key: String,
) -> crate::browserdrive::DriveView {
    pages.drives.view(&key)
}

/// A move of the user's on the row `key`: « Reprendre la main » (`take`), « La rendre » (`give`), « Ne plus laisser
/// piloter » (`stop`), « Continuer » (`continue`). The agent is told when the hand comes back or the driving ends.
#[tauri::command]
pub async fn browser_drive_hand(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    key: String,
    hand: crate::browserdrive::HandMove,
) -> Res<crate::browserdrive::DriveView> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    Ok(crate::mcp::browsers_drive::hand(&core, &pages, &key, hand).await)
}

/// The user's answer to `agent`'s request to fill a password in the row `key` (choice C2, once per browser).
#[tauri::command]
pub async fn browser_drive_password(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    key: String,
    agent: String,
    allow: bool,
) -> Res<crate::browserdrive::DriveView> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    Ok(crate::mcp::browsers_drive::password(&core, &pages, &key, &agent, allow).await)
}

/// Where the page of the row `key` is: its scroll, height and view (ESC-680), for the rail of an agent's page.
#[tauri::command]
pub async fn browser_drive_place(
    core: CoreState<'_>,
    key: String,
) -> Res<Option<serde_json::Value>> {
    let core = core.inner().clone();
    Ok(crate::mcp::browsers_drive::place(&core, &key).await)
}

/// A pin of the rail of an agent's page clicked (ESC-680): the page goes back where its agent had put it.
#[tauri::command]
pub async fn browser_drive_revisit(
    core: CoreState<'_>,
    pages: State<'_, Arc<crate::devpage::Pages>>,
    key: String,
    n: u32,
) -> Res<()> {
    let core = core.inner().clone();
    let pages = pages.inner().clone();
    crate::mcp::browsers_drive::revisit(&core, &pages, &key, n).await
}

/// The review of an agent's turn (LR-1, ESC-53): the files its turn wrote, with +N −M, their blocks, their state and
/// their hash.
#[tauri::command(async)]
pub fn review_turn(core: CoreState, agent: String) -> Res<crate::review::TurnView> {
    core.agent(&agent).map_err(err)?;
    core.reviews.view(&agent).map_err(err)
}

/// The start of the turn of a file (LR-2, ESC-54): what the editor's diff of the turn shows on its left; null for a file
/// the turn created.
#[tauri::command(async)]
pub fn review_start(core: CoreState, agent: String, file: String) -> Res<Option<String>> {
    core.agent(&agent).map_err(err)?;
    core.reviews.start_text(&agent, &file).map_err(err)
}

/// The bytes of a file of the turn (LR-6, ESC-58: an image shown before / after), at the start of the turn (`now`
/// false) or now; raw frames on the remote API, never base64. Empty when it is not there.
#[tauri::command]
pub async fn review_bytes(
    core: CoreState<'_>,
    agent: String,
    file: String,
    now: bool,
) -> Res<tauri::ipc::Response> {
    core.agent(&agent).map_err(err)?;
    let core = core.inner().clone();
    let bytes = tokio::task::spawn_blocking(move || core.reviews.bytes(&agent, &file, now))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes.unwrap_or_default()))
}

/// The request to edit of the agent that waits (LR-3, ESC-55): what the editor shows before it writes, the files now and
/// proposed with their blocks; null when none waits.
#[tauri::command(async)]
pub fn review_proposal(core: CoreState, agent: String) -> Res<Option<crate::proposal::View>> {
    core.review_proposal(&agent).map_err(err)
}

/// The request to edit accepted from the editor, the blocks `dropped` left out (by file, then their ids), `message` why
/// (LR-3): Claude Code writes the rest and gets a note; the others are refused, told what to keep.
#[tauri::command]
pub async fn answer_edit(
    core: CoreState<'_>,
    agent: String,
    request_id: String,
    dropped: std::collections::HashMap<String, std::collections::BTreeSet<String>>,
    message: Option<String>,
) -> Res<()> {
    core.inner()
        .clone()
        .answer_edit(&agent, &request_id, dropped, message)
        .await
        .map_err(err)
}

/// Keeps a block of a file of the turn (`block`: its id, or `"all"`): reviewed, nothing changes on the disk.
#[tauri::command(async)]
pub fn review_keep(
    core: CoreState,
    agent: String,
    file: String,
    block: String,
) -> Res<crate::review::TurnView> {
    core.agent(&agent).map_err(err)?;
    let view = core.reviews.keep(&agent, &file, &block);
    core.emit_review(&agent);
    view.map_err(err)
}

/// « Tout garder » (LR-5, ESC-57): every file of `expected` (its path → the hash the window showed) kept whole, unless
/// it changed since or was modified out of the turn (left to review, listed). Nothing changes on the disk.
#[tauri::command(async)]
pub fn review_keep_all(
    core: CoreState,
    agent: String,
    expected: std::collections::HashMap<String, String>,
) -> Res<crate::review::KeptAll> {
    core.agent(&agent).map_err(err)?;
    let done = core.reviews.keep_all(&agent, &expected);
    core.emit_review(&agent);
    done.map_err(err)
}

/// Refuses a block of a file of the turn (`block`: its id, or `"file"` for the whole file): undone on the disk if the
/// file is still the one of `expectedHash`, else refused (« Le bloc a changé depuis : relis-le ») and the block is to
/// review again.
#[tauri::command(async)]
pub fn review_refuse(
    core: CoreState,
    agent: String,
    file: String,
    block: String,
    expected_hash: String,
) -> Res<crate::review::Refusal> {
    core.agent(&agent).map_err(err)?;
    let refusal = core.reviews.refuse(
        &agent,
        &file,
        &block,
        &expected_hash,
        crate::model::now_ms(),
    );
    core.emit_review(&agent);
    refusal.map_err(err)
}

/// Puts back what a refusal undid (`undo`: what it gave; the last one when absent), within 10 s of it.
#[tauri::command(async)]
pub fn review_undo(
    core: CoreState,
    agent: String,
    undo: Option<String>,
) -> Res<crate::review::TurnView> {
    core.agent(&agent).map_err(err)?;
    let view = core
        .reviews
        .undo(&agent, undo.as_deref(), crate::model::now_ms());
    core.emit_review(&agent);
    view.map_err(err)
}

/// The note the refusals `parts` of `file` send the agent (LR-4, ESC-56), in the language of the texts for the agent:
/// what the outbox holds, modifiable, until it goes (`review_send`).
#[tauri::command(async)]
pub fn review_note(
    core: CoreState,
    agent: String,
    file: String,
    parts: Vec<crate::reviewnote::NotePart>,
) -> Res<String> {
    core.agent(&agent).map_err(err)?;
    Ok(crate::reviewnote::note(core.lang().claude, &file, &parts))
}

/// The note of a review sent to the agent as a message (LR-4): read as its harness reads a message during a turn, never
/// an interruption; its item in the conversation is a line of the turn's work (`review`: what it says).
#[tauri::command]
pub async fn review_send(
    core: CoreState<'_>,
    agent: String,
    text: String,
    review: crate::reviewnote::ReviewMeta,
) -> Res<()> {
    core.send_review(&agent, text, review).await.map_err(err)
}

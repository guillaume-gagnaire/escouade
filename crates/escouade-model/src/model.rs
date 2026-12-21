//! Types persisted on disk and exchanged with the frontend.

use crate::notify::NotifyKind;
use escouade_plan::canvas::Canvas;
use escouade_plan::plan::PlanState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Empty = auto-detect `claude` on PATH.
    pub claude_path: String,
    /// The model, effort and mode of new agents before they were each account's (ESC-128): read
    /// once, to give them to the Claude Code accounts kept by the update (`accounts::migrate`),
    /// never written again.
    #[serde(skip_serializing)]
    pub default_model: String,
    #[serde(skip_serializing)]
    pub default_effort: String,
    #[serde(skip_serializing)]
    pub default_mode: String,
    pub sound: bool,
    pub os_notifications: bool,
    /// "Me prévenir pour": what the chime and the system notifications are for.
    pub notify_for: NotifyFor,
    /// « Résumé de la boîte « À toi » » (ESC-513, docs/INBOX.md § 11): how often the summary of the
    /// requests left in the box tells the user, never one alert per request; it is said only while
    /// the MCP server is on.
    pub inbox_summary: InboxSummary,
    /// Stop idle Claude processes after N minutes (0 = never). Sessions stay resumable.
    pub idle_stop_minutes: u32,
    /// « Ouvrir les nouveaux agents dans l'interface de Claude Code »: a new agent (not a
    /// ticket's) starts in the Claude Code view (`AgentMeta::terminal`).
    pub terminal_view: bool,
    pub pwsh_path: String,
    pub bash_path: String,
    pub wsl_distro: String,
    /// HTTP(S) proxy URL, e.g. `http://user:pass@proxy:3128`. Empty = direct connection. Its password is in memory
    /// alone: the file and the window get the address without it (SEC-10, `crate::proxy`), the keychain keeps it.
    #[serde(serialize_with = "crate::proxy::serialize_without_password")]
    pub proxy_url: String,
    /// The proxy's password, on a machine whose keychain refused it (Linux without a Secret Service, WSL): kept in the
    /// settings' file, readable by its owner only, apart from the address. Empty when the keychain keeps it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub proxy_password_in_file: String,
    /// The proxy's password went to the keychain: a start that does not find it there knows it is lost, rather than
    /// that the address never had one (a proxy with a user's name alone).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub proxy_password_kept: bool,
    /// Kept in the keychain, and not found there at this start: the address is in memory without its password. Never
    /// written; with « Ne jamais sortir sans le proxy », no agent starts (`proxy_held_back`).
    #[serde(skip)]
    pub proxy_password_missing: bool,
    /// « Ne jamais sortir sans le proxy » (SEC-14, ESC-595): with a proxy in the settings, an update or a download that
    /// cannot go through it fails with its reason, never tried directly. None until the user sets it: on
    /// (`never_direct`).
    pub proxy_never_direct: Option<bool>,
    /// Comma-separated hosts that bypass the proxy (NO_PROXY).
    pub no_proxy: String,
    /// Also export the proxy variables in integrated terminals.
    pub proxy_terminals: bool,
    /// « Mode hors ligne » (audit SEC-18, ESC-596): the four flows the app starts by itself stop at once, the updates
    /// of the app and of the plugins, the store's catalogue, the revocation list and the usage statistics. A managed
    /// device may impose it (the policy `network.offline`, `offline.rs` of the app), whatever this says.
    pub offline: bool,
    /// « Ignorer la vérification des certificats TLS » (a proxy that decrypts the traffic with a
    /// certificate of its own): kept for the installations that have it, it holds for the
    /// connections through `proxy_url` alone, and does nothing with no proxy (`crate::tls`).
    /// `extra_ca_file` is the way to prefer.
    pub insecure_tls: bool,
    /// « Autorités de certification supplémentaires »: a `.pem` file trusted as well as the
    /// system's store (a corporate proxy's root, Zscaler's), by the app, the plugins' network and
    /// the agents (`NODE_EXTRA_CA_CERTS`, `CODEX_CA_CERTIFICATE`). Empty, none.
    pub extra_ca_file: String,
    /// « Autoriser le mode Bypass » (SEC-09): the mode where a harness asks nothing is open to the agents, and Claude
    /// Code gets `--allow-dangerously-skip-permissions`. None until the first start that knows it settles it
    /// (`Core::settle_bypass`): on for an installation that already used the mode, off otherwise and for a new one.
    pub allow_bypass: Option<bool>,
    /// « Mode par défaut des agents », chosen in the assistant of the first start (SEC-09): the mode of the new agents of
    /// an account that says none, when its harness has it (`accounts::defaults_with`). Empty, not answered yet:
    /// `accounts::RECOMMENDED_MODE`; an installation that existed before it was asked has `auto`, as it had.
    pub agent_mode: String,
    /// Send "continue" by itself to an agent stopped by the usage limit, once the quota resets.
    pub auto_resume: bool,
    /// « Reprendre les agents coupés par un arrêt brutal » (ESC-81): after a crash, a power cut or a process killed,
    /// the agents it cut go on by themselves at the start, one at a time. Off, the notice offers « Reprendre ».
    pub resume_after_crash: bool,
    /// "Pause au-delà du quota", in percent (80, 90, 95 or 100): no ticket of any board starts
    /// while the 5-hour or the weekly window is used this much or more (`board::autopilot_pause`).
    pub quota_pause: u32,
    /// « Changer de compte à », in percent (80, 90, 95, or 100: « À la limite »): an agent whose
    /// account has a quota meter used this much or more goes on, at the end of its turn, on another
    /// usable account of its harness (`switching`), and new agents go to another one (ESC-148).
    /// At 100, nothing moves before the limit, where « Reprendre sur un autre compte… »
    /// (`switch_on_limit`) decides, as before: settings saved before it have 100.
    pub switch_at: u32,
    /// "Installer les mises à jour automatiquement": a downloaded update restarts the app by
    /// itself once it is at rest (`updates::busy`). Off, the user restarts it, or the update
    /// installs when the app is closed.
    pub auto_update: bool,
    /// « Recevoir les versions bêta » (ESC-374): off, a version with a pre-release suffix
    /// (`2.2.0-beta.1`) is never offered, and the check reads latest.json alone; on, it reads the
    /// beta channel (beta.json) first (`updates::endpoints_for`, `updates::accepts`).
    pub beta_updates: bool,
    /// What the external ticket systems' links do (their accounts are kept apart, with their
    /// secrets: `integrations::Accounts`).
    pub integrations: IntegrationSettings,
    /// « Récupérer automatiquement (git fetch) » (ESC-561): the background fetch of every project
    /// with a remote, its interval and its time limit; each project may say its own
    /// (`Project::git_fetch`).
    pub git_fetch: GitFetchSettings,
    /// "Langue de l'interface": "system" (French when the system is, English otherwise), "fr" or
    /// "en" (`i18n::resolve`).
    pub language: String,
    /// "Langue des textes rédigés par Claude": "ui" (the interface's), "fr" or "en". Many teams
    /// commit in English with an interface in French.
    pub claude_language: String,
    /// « Modèle des textes rédigés »: the harness the one-shot questions go to (`engine::oneshot`).
    /// None, or one not found: Claude Code when it is found (its Haiku), else the first found.
    pub writer_engine: Option<EngineId>,
    /// The model of the texts, for a harness that takes the one Escouade chooses (OpenCode:
    /// `<provider>/<model>`); empty, or none of its models: its default one.
    pub writer_model: String,
    /// « Les agents peuvent piloter Escouade »: the MCP server runs (`mcp`), given to Escouade's
    /// agents and declared in the user config of every harness installed, account by account
    /// (`mcp::install`). A `mcpHarnesses` of before (« <harness> peut piloter Escouade », ESC-50)
    /// is dropped at the load: the one switch says for all (ESC-119).
    pub mcp_enabled: bool,
    /// « Les agents peuvent répondre aux demandes des autres agents » (ESC-423):
    /// who among the agents may use `answer_permission` and `answer_question` on another agent.
    /// Nobody by default, for a new installation as for settings saved before it: Claude outside
    /// Escouade (`Caller::External`) always answers.
    pub agents_answer: AgentsAnswer,
    /// « Agents et navigateurs » (ESC-669, docs/AGENT-BROWSERS.md § 9), under « Les agents peuvent
    /// piloter Escouade »: the tools of the browsers (`list_browsers`, `read_browser`…) answer the
    /// agents, and the server's instructions name them. On by default, for settings saved before it
    /// too. In 2.3 it becomes the switch of Réglages › Fonctionnalités, under the same key.
    pub agent_browsers: bool,
    /// « Pages des agents » (ESC-673, docs/AGENT-PAGES.md § 9), under « Les agents peuvent piloter
    /// Escouade »: `show_page`, `get_page` and `close_page` are offered to the agents, and the server's
    /// instructions name them. Off, the tools leave the list, the pages' rows close, nothing is erased.
    /// On by default, for settings saved before it too. In 2.3 it becomes the switch of Réglages ›
    /// Fonctionnalités, under the same key.
    pub agent_pages: bool,
    /// « Garder les fichiers des demandes closes » (ESC-510): 7, 30 or 90 days after a request of
    /// the box closed, its files are erased (`asks_sweep`). 30 by default.
    pub inbox_keep_days: u32,
    /// The MCP server's port on 127.0.0.1: 0 until its first start chooses a free one (47000 to
    /// 47999), kept from then on. The backend's own: a save from the window leaves it as it is.
    pub mcp_port: u16,
    /// The accounts of every harness, in the order new agents try them: only those the user added
    /// (ESC-128), none on a first installation.
    pub accounts: Vec<Account>,
    /// How far the accounts were brought by the updates (`accounts::ACCOUNTS_VERSION`): 0 for
    /// settings saved before 1.8.1, whose Principals `accounts::migrate` keeps or drops once.
    /// A new installation starts at the current one.
    #[serde(default)]
    pub accounts_version: u32,
    /// « Ordre des harness »: the harnesses one after the other, every one Escouade knows listed
    /// once (`accounts::normalize`). It gives a project its fallback harnesses after its default
    /// one (`accounts::fallback_engines`, ESC-88) and the order of the groups of « Comptes ».
    pub engine_order: Vec<EngineId>,
    /// « Les agents tiennent une liste de tâches »: Claude Code's task list tools are switched on
    /// for the agents that start (`CLAUDE_CODE_ENABLE_TODO_TOOLS`, see `Settings::agent_env`), so
    /// that their progress can be shown (`plan`).
    pub todo_tools: bool,
    /// « Mettre à jour Claude Code automatiquement » (ESC-133): Escouade runs `claude update` at its
    /// start, then once a day, in a process of its own (`selfupdate`), every `claude` it launches
    /// having its own update turned off. Unless the user turned it off in Claude Code itself.
    pub claude_self_update: bool,
    /// « Reprendre sur un autre compte un agent de ticket arrêté par la limite »: such an agent
    /// goes on by itself on the account `accounts::pick` gives, when another is usable, rather than
    /// wait for its own to reset. Off unless the user switches it on (not verified with a second
    /// real account): settings saved before it have it off too.
    pub switch_on_limit: bool,
    /// « Continuer sur le harness suivant quand tous les comptes d’un harness sont épuisés »: an
    /// agent stopped by the usage limit, none of whose harness's accounts serving its project can
    /// take it, goes on by itself on the next of the project's fallback harnesses (a handover,
    /// `handover`); the autopilot follows it for the tickets. Off unless the user switches it on.
    pub handover_on_limit: bool,
    /// « Modèle de passation »: the model an agent handed over to a harness runs on there, by
    /// harness; none (or one it does not list): its best (`Engine::handover_model`).
    pub handover_models: std::collections::BTreeMap<EngineId, String>,
    /// The models marked as favorites, by harness (OpenCode lists every model of its connected
    /// providers): first in the composer's menu, in the order they were marked.
    pub favorite_models: std::collections::BTreeMap<EngineId, Vec<String>>,
    /// « Statistiques d’usage » (`telemetry`): None until the user answered the question
    /// of the first start (settings saved before it have none: they are asked too).
    pub telemetry: Option<bool>,
    /// « Taille maximale d’un fichier joint », in MB (0: none): a bigger file is refused
    /// (`attachfiles`).
    pub attach_max_mb: u32,
    /// « Avertir au-delà de », in MB (0: never): a file this big is joined, with a warning (the
    /// window's).
    pub attach_warn_mb: u32,
    /// « Joindre le fichier d’origine »: a file dropped is joined by the path it has, nothing copied;
    /// off, it is always copied (`attachfiles`).
    pub attach_origin: bool,
    /// « Texte de plus de 256 Ko »: "path" (sent by its path, as any file) or "refuse" (refused, as
    /// before 1.8). Any other value is "path" (`normalize_attachments`).
    pub attach_big_text: String,
    /// « Effacer les copies après », in days (0: they stay as long as their owner does): the copies
    /// of joined files older than this go (`attachfiles::purge`).
    pub attach_keep_days: u32,
    /// « Délai avant l'envoi pendant un tour », in seconds (0: off), one of `MID_TURN_DELAYS`.
    pub mid_turn_delay_secs: u32,
    /// « Remote control pour tous les agents »: every agent, those of tickets too, is reachable
    /// from claude.ai (`AgentMeta::remote_control`, `RemoteSource::Global`).
    pub remote_control_all: bool,
    /// « Process gardés au plus » (Réglages › Agents › Remote control, ESC-417): how many live
    /// processes of agents that are not active the Remote Control keeps (`Core::trim_remote`);
    /// beyond, the least recently active stop first, their remote session kept to be reattached.
    pub remote_keep_max: u32,
    /// « Serveurs MCP des agents » (ESC-417): all of the user's (as before), or Escouade's alone,
    /// which Claude Code is told by `--strict-mcp-config`.
    pub agents_mcp: AgentsMcp,
    /// « Nouveaux projets privés » (Réglages › Tous les projets): a project added is private
    /// (`Project::private`) from the start. Off by default.
    pub private_projects: bool,
    /// « Thème » (Réglages › Général › Apparence): the window's look, the system's by default.
    pub theme: ThemeChoice,
    /// « Couleurs » (Réglages › Général › Apparence, PLG-7): the theme of a plugin the window takes,
    /// `<plugin id>/<theme id>`; empty, Escouade's. Its values are filtered by the window
    /// (src/lib/plugin-themes.ts); a plugin switched off or gone leaves Escouade's colours, the choice kept.
    pub plugin_theme: String,
    /// « N'installer que des versions vérifiées » (la vue Plugins, STORE-9): a version from the store
    /// without the seal « Vérifié par Escouade » is refused, at an install as at an update. On for a
    /// new installation (`Settings::default`, ESC-424); settings saved before without it keep it off,
    /// as it was (the field's own default), and the user's choice stays.
    #[serde(default)]
    pub plugins_verified_only: bool,
    /// « N'installer que des versions vérifiées » settled once (audit SEC-01, ESC-589): an installation updated from a
    /// version before it, that has no plugin of a third party installed, has it turned on at its first start
    /// (`Core::settle_verified_only`); one that has one keeps its choice. A new installation has it settled already.
    #[serde(default)]
    pub plugins_verified_settled: bool,
    /// « Mettre à jour tout seuls » (la vue Plugins, beside « N'installer que des versions vérifiées », ESC-700): off by
    /// default, for a new installation as for one before it.
    #[serde(default)]
    pub plugins_auto_update: PluginsAutoUpdate,
    /// « Harness des plugins tiers » (Réglages › Plugins, SEC-01, ESC-589): a harness a plugin of a third party
    /// describes runs a program of this machine out of the sandbox; it asks the user at its first launch, its whole
    /// command said (`Ask`), or none of them runs (`Refuse`, what the policy of a managed device will impose).
    #[serde(default)]
    pub third_party_harnesses: ThirdPartyHarnesses,
    /// « Zoom de l’interface », in percent (`ZOOM_LEVELS`): the whole window's, as the WebView's
    /// zoom (text, spacing and icons together); Ctrl+= / Ctrl+- / Ctrl+0 change it too.
    pub ui_zoom: u32,
    /// « Taille du texte des terminaux », in CSS pixels, before the zoom (`FONT_SIZE_RANGE`).
    pub terminal_font_size: f64,
    /// « Taille du texte de l’éditeur », in CSS pixels, before the zoom (`FONT_SIZE_RANGE`).
    pub editor_font_size: f64,
    /// The width of the projects' rail, in CSS pixels (ESC-168), its right edge dragged:
    /// `RAIL_WIDTH_RANGE`, the same for all projects; 0 is its usual width (52 px, 72 with a
    /// label under a tile), until the edge is dragged.
    pub rail_width: u32,
    /// The width of the sidebar of the agents and the Kanban, in CSS pixels (ESC-204), its right
    /// edge dragged: `SIDE_WIDTH_RANGE`, the same for all projects; 0 is its usual width (276 px).
    pub side_width: u32,
    /// The width of the side panel (Git, history, workflow, PR and CI) beside the conversation,
    /// in CSS pixels (ESC-659), its left edge dragged: `PANEL_WIDTH_RANGE`, the same for all
    /// projects; 0 is its usual width (340 px).
    pub panel_width: u32,
    /// The same, the panel docked side by side (ESC-659); 0 is its usual share of the work (44 %).
    pub split_panel_width: u32,
    /// « Projection des quotas »: where each quota would end at the pace used so far (« → 64 % »),
    /// and the day's cost where it would end the day, in the status bar past 80 % or always, or
    /// nowhere (`QuotaProjection`).
    pub quota_projection: QuotaProjection,
    /// « Économies du cache dans la barre d’état » (Réglages › Comptes et harness › Avancé,
    /// ESC-421): what the agents' cache saved today, after the day's cost. Off by default, settings
    /// saved before it too.
    pub cache_savings_in_bar: bool,
    /// « Voix »: the dictation (`voice`).
    pub voice: VoiceSettings,
    /// « Serveurs de langage » (ESC-446): by the id of the server in the catalog (`lsp::catalog`), turned on or off,
    /// its path, its arguments. What is not set is the catalog's; a project's `.escouade.yml` goes first, but for the
    /// path set here, which wins.
    pub language_servers: BTreeMap<String, LanguageServerSetting>,
    /// The projects (by id) whose own language servers may run: a `node_modules/.bin` of theirs, the path or the
    /// arguments of their `.escouade.yml` (ESC-446). The backend's alone (`lsp_trust`), as `mcp_port`.
    pub language_servers_trusted: Vec<String>,
    /// « Extensions permises de l’éditeur » (ESC-481): VS Code's `extensions.allowed`, an object (by publisher or by
    /// extension); `null` allows every extension. Crossed with the projects' `.escouade.yml`, the team's and the managed
    /// device's (`vsx::layers`).
    pub extensions_allowed: Value,
    /// « Ton nom » (Réglages › Général › Toi, ESC-190): written in the tickets shared with
    /// the team and in those this machine moves on; a project may have its own
    /// (`Project::user_name`). Empty until given: the name git knows stands in (ESC-243).
    pub user_name: String,
    /// « Ton nom » emptied on purpose in the settings (ESC-243): its field is no longer filled from git.
    pub user_name_cleared: bool,
    /// The id beside the name (`sharing::person_id`): from the git e-mail, else drawn once.
    pub user_id: String,
    /// The first launch's window asking the name was shown (answered or put off).
    pub name_asked: bool,
    /// « Overseer » (Réglages › Overseer, ESC-462): the agent that drives every project but the private ones.
    pub overseer: OverseerSettings,
    /// « Fonctionnalités » (Réglages › Fonctionnalités, F-1, ESC-550): each whole feature on or off. None in settings
    /// saved before it: the first start that knows them settles them from what the installation uses
    /// (`Core::settle_features`); a new installation has them as `features::NEW_INSTALL` says (off), until the
    /// assistant of the first launch (F-2) switches them on.
    pub features: Option<crate::features::Features>,
    /// What the installation already used when the switches were settled at an update (`Core::settle_features`): kept
    /// on, and said by the assistant of F-2. Written once, by the backend alone. A feature gone since (the Docs, ESC-848)
    /// is left out.
    #[serde(deserialize_with = "crate::features::lenient::uses")]
    pub features_used: Vec<crate::features::FeatureUse>,
    /// The projects each invitation of a team chose (TU-6), by invitation id (hex): `team_invite` takes a role and a
    /// life alone; the device that invites keeps the rest, and opens them to the newcomer it lets in. Written by the
    /// window.
    pub team_invite_projects: BTreeMap<String, TeamInviteProjects>,
}

/// The projects an invitation of a team chose (TU-6): those kept to some members, opened to the newcomer once let in.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamInviteProjects {
    pub team: String,
    /// The team projects ids.
    pub projects: Vec<String>,
    /// When it was chosen, in milliseconds since the epoch: forgotten past the longest life of a link.
    pub at: u64,
}

impl Settings {
    /// Whether the feature `f` is on (`Features::on`): on until the switches are settled.
    pub fn feature(&self, f: crate::features::Feature) -> bool {
        self.features.as_ref().is_none_or(|s| s.on(f))
    }
}

/// The Overseer's settings (ESC-462, docs/OVERSEER.md § « Comment il est fait »): whether it runs, and on what. Off
/// until the user turns it on: it spends the quota of its account at every event that wakes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverseerSettings {
    pub enabled: bool,
    /// Its harness: Claude Code by default.
    pub engine: EngineId,
    /// Its account, of its harness: empty, the first usable one.
    pub account: String,
    /// Its model: a small and quick one, Haiku on Claude Code.
    pub model: String,
    /// Its effort: empty, its harness's own.
    pub effort: String,
    /// The global shortcut that opens its screen from anywhere (ESC-468), as the dictation's is kept (`Mod+Alt+KeyO`,
    /// `Mod` Ctrl or Cmd); empty: none.
    pub shortcut: String,
}

/// The Overseer's global shortcut by default: ⌘⌥O on macOS; Alt+Maj+O elsewhere, as Ctrl+Alt is AltGr on many
/// keyboards (it types « ó », « œ »…).
pub fn default_overseer_shortcut() -> String {
    if cfg!(target_os = "macos") {
        "Mod+Alt+KeyO".into()
    } else {
        "Alt+Shift+KeyO".into()
    }
}

impl Default for OverseerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: EngineId::CLAUDE,
            account: String::new(),
            model: "haiku".into(),
            effort: String::new(),
            shortcut: default_overseer_shortcut(),
        }
    }
}

/// « Mettre à jour tout seuls » (`Settings::plugins_auto_update`, ESC-700): which plugins install their updates without a
/// gesture, those only that ask for nothing more and whose version is verified (`escouade_plugins::auto`). Off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginsAutoUpdate {
    /// « Jamais »: every update offered, installed by a gesture.
    #[default]
    Never,
    /// « Les plugins d'Escouade »: `dev.escouade.*` alone, signed at the store.
    Escouade,
    /// « Tous les plugins vérifiés ».
    Verified,
}

/// « Harness des plugins tiers » (`Settings::third_party_harnesses`, ESC-589).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThirdPartyHarnesses {
    /// Asked at its first launch, its whole command said, and again when the command changes.
    #[default]
    Ask,
    /// None runs: its agents do not start, said.
    Refuse,
}

/// The widths the projects' rail is dragged to (ESC-168): its tiles alone, up to a list of names.
pub const RAIL_WIDTH_RANGE: (u32, u32) = (52, 300);

/// The widths the sidebar of the agents and the Kanban is dragged to (ESC-204).
pub const SIDE_WIDTH_RANGE: (u32, u32) = (220, 480);

/// The widths the side panel is dragged to (ESC-659): its tabs held, up to a wide screen's.
pub const PANEL_WIDTH_RANGE: (u32, u32) = (340, 1200);

/// « Projection des quotas »: where the status bar writes the projection of each quota (the
/// panel of the accounts and the tooltips always do, unless `Off`). Read from the switch of
/// before 2.0.2 too: `true` was `Alert`, `false` is `Off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaProjection {
    /// Past 80 % only (orange, red past 100 %): a green one asks for nothing.
    #[default]
    Alert,
    /// Every one, green ones too.
    Always,
    /// None anywhere.
    Off,
}

impl<'de> Deserialize<'de> for QuotaProjection {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Switch(bool),
            Name(String),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Switch(false) => Self::Off,
            Raw::Name(n) if n == "always" => Self::Always,
            Raw::Name(n) if n == "off" => Self::Off,
            // `true`, "alert", or a value of a later version: the default.
            _ => Self::Alert,
        })
    }
}

/// The steps of « Zoom de l’interface », in percent: the window's own (`Settings::normalize_display`).
pub const ZOOM_LEVELS: [u32; 8] = [80, 90, 100, 110, 125, 150, 175, 200];
/// The font sizes the terminals and the editor may have, in CSS pixels.
pub const FONT_SIZE_RANGE: (f64, f64) = (9.0, 24.0);
/// Their font size by default (what they had before it could be set).
pub const DEFAULT_FONT_SIZE: f64 = 12.5;
/// The least room the interface is laid out for, in CSS pixels: the window's minimum size.
pub const MIN_ROOM: (f64, f64) = (1000.0, 600.0);

/// The zoom `zoom` as a window of `width` × `height` logical pixels can show it: the biggest
/// step up to it that leaves the interface its `MIN_ROOM`, never under 100 % (as the window's
/// `fitZoom`).
/// How many processes the Remote Control keeps by default (`Settings::remote_keep_max`).
pub const DEFAULT_REMOTE_KEEP_MAX: u32 = 8;

/// « Serveurs MCP des agents » (ESC-417): what MCP servers an agent's process loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentsMcp {
    /// « Seulement Escouade »: Escouade's server alone. Only Claude Code has a way to say it
    /// (`--strict-mcp-config`); the other harnesses keep their own configuration.
    Escouade,
    /// « Tous les miens »: the user's own configuration (and the project's `.mcp.json`), with
    /// Escouade's server added. What a later version may write is this one.
    #[default]
    #[serde(other)]
    All,
}

/// « Thème »: the system's (and its changes, at once), light or dark. What a later version may
/// write, or a hand, is the system's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Light,
    Dark,
    #[default]
    #[serde(other)]
    System,
}

pub fn fit_zoom(zoom: u32, width: f64, height: f64) -> u32 {
    let fits = |z: u32| {
        let f = f64::from(z) / 100.0;
        width / f >= MIN_ROOM.0 - 0.5 && height / f >= MIN_ROOM.1 - 0.5
    };
    ZOOM_LEVELS
        .iter()
        .copied()
        .filter(|&z| z <= zoom && (z <= 100 || fits(z)))
        .max()
        .unwrap_or(100)
}

/// An account of a harness: the harness with a configuration folder of its own (`accounts`), as
/// Claude Code with its `CLAUDE_CONFIG_DIR`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    /// `accounts::PRINCIPAL` for the user's own Claude Code (`accounts::principal_id` for another
    /// harness's).
    pub id: String,
    pub name: String,
    /// Its harness; Claude Code for an account saved before 1.8.
    pub engine: EngineId,
    /// Its configuration folder, given to its harness's processes by the variable the harness
    /// declares (`Engine::config_var`: `CLAUDE_CONFIG_DIR`); empty for Principal, launched
    /// without one.
    pub config_dir: String,
    /// Its own `claude`; empty: the settings' one.
    pub claude_path: String,
    /// New agents may go to it.
    pub active: bool,
    /// « Réservé aux projets »: the ids of the only projects whose new agents and tickets may go
    /// to it (a client's account kept to that client's projects); empty: every project. Principal's
    /// too: a project no active account serves then starts nothing (`accounts::serves_any`).
    pub projects: Vec<String>,
    /// « Budget par jour ($) », for a harness without a quota (OpenCode): once its turns of the day
    /// cost this much, the autopilot pauses until midnight, as at a quota used up
    /// (`board::account_pause`). None (or 0): no budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_budget: Option<f64>,
    /// The model, the effort and the permission mode of its new agents unless they say theirs
    /// (ESC-128); empty: its harness's default (`accounts::defaults`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_effort: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_mode: String,
    /// Gemini CLI (ESC-275): it goes by its API key (in the keychain, given once with « Clé
    /// d’API »), not by the Google sign-in made by `gemini` in its folder.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub api_key: bool,
    /// Why its harness refused the Remote Control for good (ESC-417: « Remote Control requires a
    /// claude.ai subscription »): nothing is started nor linked for it again until its settings
    /// or its sign-in change (`accounts::keep_remote_refusals`, `Core::forget_remote_refusal`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_refused: Option<String>,
}

/// The Whisper model of a first dictation: `voice::models::DEFAULT_MODEL` (the app's test checks they agree).
pub const DEFAULT_WHISPER_MODEL: &str = "base";

/// A language server's settings (ESC-446).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LanguageServerSetting {
    /// None: on.
    pub enabled: Option<bool>,
    /// Empty: found (`lsp::locate`). An absolute path, or the name of a program of the `PATH`.
    pub path: String,
    /// None: the catalog's.
    pub args: Option<Vec<String>>,
}

/// The dictation's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    /// The microphone (its cpal id); empty: the system's default one.
    pub device: String,
    /// The Whisper model (`voice::models::CATALOG`), downloaded at the first dictation.
    pub model: String,
    /// What Whisper is told the speech is in: "ui" (the interface's language), "auto" (found
    /// by Whisper), or a language's code ("fr", "en", "de"…).
    pub language: String,
    /// The shortcut that starts and stops a dictation, held down to talk: "Mod" is Ctrl, Cmd on
    /// macOS (the window reads it, `shortcuts.ts`).
    pub shortcut: String,
    /// The conversation's voice (ESC-97).
    pub speech: SpeechSettings,
    /// Who transcribes a dictation: "local" (Whisper, on the machine) or "online" (the service
    /// `online_service`, with the user's key kept in the keychain, ESC-110). Off by default.
    pub transcription: String,
    /// The service of « En ligne » (`voice::online::Provider::id`).
    pub online_service: String,
    /// The model chosen for each service, by its id (ESC-132); none: its default (`Provider::model`).
    pub online_models: std::collections::BTreeMap<String, String>,
    /// « Transcription en temps réel » of each service that offers it, by its id (ESC-136); none: on.
    pub online_live: std::collections::BTreeMap<String, bool>,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            device: String::new(),
            model: DEFAULT_WHISPER_MODEL.into(),
            language: "ui".into(),
            shortcut: "Mod+Shift+Space".into(),
            speech: SpeechSettings::default(),
            transcription: "local".into(),
            online_service: "openai".into(),
            online_models: Default::default(),
            online_live: Default::default(),
        }
    }
}

/// How the agent's passages are read aloud in a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpeechSettings {
    /// The voice of each language (`fr`, `en`) by its id (`voice::speech::catalog`); none: the default one.
    pub voices: std::collections::BTreeMap<String, String>,
    /// The speaker of each voice that has several, by the voice's id.
    pub speakers: std::collections::BTreeMap<String, u32>,
    /// How fast it reads: 1 is the voice's own pace (0.5 to 2).
    pub rate: f32,
    /// How loud (0 to 1).
    pub volume: f32,
    /// The silence that ends what the user says, and sends it, in milliseconds.
    pub silence_ms: u32,
    /// « Sensibilité du micro » (ESC-665): how loud over the room's noise the user must be heard, from -5 (less
    /// sensitive) to 5 (more); 0, the detector as it always was. The conversation's (a sentence's start and end, the
    /// user speaking over the agent), whatever transcribes it; kept on the machine.
    pub sensitivity: i32,
    /// Who makes the voice (ESC-132): "local" (Piper, on the machine) or "online" (the service `online_service`, with
    /// the key of its dictation).
    pub engine: String,
    pub online_service: String,
    /// The model chosen for each service, by its id; none: its default (`online_catalog::default_speak_model`).
    pub online_models: std::collections::BTreeMap<String, String>,
    /// The voice chosen, by `<service>|<lang>` (`<service>|<model>|<lang>` for a service whose voices are models of
    /// their own); none: the service's default voice.
    pub online_voices: std::collections::BTreeMap<String, String>,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            voices: Default::default(),
            speakers: Default::default(),
            rate: 1.0,
            volume: 1.0,
            silence_ms: 1200,
            sensitivity: 0,
            engine: "local".into(),
            online_service: "openai".into(),
            online_models: Default::default(),
            online_voices: Default::default(),
        }
    }
}

impl Account {
    /// Whether a new agent of `project` (none: one of no project) may go to it.
    pub fn serves(&self, project: Option<&str>) -> bool {
        self.projects.is_empty() || project.is_some_and(|p| self.projects.iter().any(|x| x == p))
    }
}

impl Default for Account {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            engine: EngineId::CLAUDE,
            config_dir: String::new(),
            claude_path: String::new(),
            active: true,
            projects: Vec::new(),
            daily_budget: None,
            default_model: String::new(),
            default_effort: String::new(),
            default_mode: String::new(),
            api_key: false,
            remote_refused: None,
        }
    }
}

/// "Me prévenir pour": which kinds of event chime and show a system notification. A kind switched
/// off does neither; the other signals stay: the agent's tab and card blink, and the taskbar
/// flashes (the Dock bounces).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct NotifyFor {
    /// "Questions et autorisations".
    pub questions: bool,
    /// "Tâches terminées".
    pub done: bool,
    /// "Erreurs".
    pub errors: bool,
    /// "Tickets (prêt à tester, bloqué)".
    pub tickets: bool,
    /// The news of the code hosts (ESC-68), one by one: "CI en échec", "Changements demandés",
    /// "PR approuvée", "PR mergée", "Conflit", "Relecture demandée", "Déploiement en production
    /// réussi", "Déploiement en échec".
    pub pr_ci_failed: bool,
    pub pr_changes: bool,
    pub pr_approved: bool,
    pub pr_merged: bool,
    pub pr_conflict: bool,
    pub pr_review: bool,
    pub deploy_ok: bool,
    pub deploy_failed: bool,
}

impl Default for NotifyFor {
    fn default() -> Self {
        Self {
            questions: true,
            done: true,
            errors: true,
            tickets: true,
            pr_ci_failed: true,
            pr_changes: true,
            pr_approved: true,
            pr_merged: true,
            pr_conflict: true,
            pr_review: true,
            deploy_ok: true,
            deploy_failed: true,
        }
    }
}

impl NotifyFor {
    /// All on but `kind`, for the tests of the choices.
    #[cfg(any(test, feature = "testing"))]
    pub fn all_but(kind: NotifyKind) -> Self {
        let mut n = Self::default();
        *match kind {
            NotifyKind::Question => &mut n.questions,
            NotifyKind::Done => &mut n.done,
            NotifyKind::Error => &mut n.errors,
            NotifyKind::Ticket => &mut n.tickets,
            NotifyKind::PrCiFailed => &mut n.pr_ci_failed,
            NotifyKind::PrChanges => &mut n.pr_changes,
            NotifyKind::PrApproved => &mut n.pr_approved,
            NotifyKind::PrMerged => &mut n.pr_merged,
            NotifyKind::PrConflict => &mut n.pr_conflict,
            NotifyKind::PrReview => &mut n.pr_review,
            NotifyKind::DeployOk => &mut n.deploy_ok,
            NotifyKind::DeployFailed => &mut n.deploy_failed,
        } = false;
        n
    }

    /// The user wants to be told of this kind of event.
    pub fn allows(&self, kind: NotifyKind) -> bool {
        match kind {
            NotifyKind::Question => self.questions,
            NotifyKind::Done => self.done,
            NotifyKind::Error => self.errors,
            NotifyKind::Ticket => self.tickets,
            NotifyKind::PrCiFailed => self.pr_ci_failed,
            NotifyKind::PrChanges => self.pr_changes,
            NotifyKind::PrApproved => self.pr_approved,
            NotifyKind::PrMerged => self.pr_merged,
            NotifyKind::PrConflict => self.pr_conflict,
            NotifyKind::PrReview => self.pr_review,
            NotifyKind::DeployOk => self.deploy_ok,
            NotifyKind::DeployFailed => self.deploy_failed,
        }
    }
}

/// The sync with the external ticket systems and their automatic import, for every project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct IntegrationSettings {
    /// "Mettre à jour le statut externe": a ticket that changes column gives its external one the
    /// state its project's link says.
    pub sync_states: bool,
    /// "Publier un résumé à chaque boucle".
    pub loop_comments: bool,
    /// "Extraire les critères d'acceptation" of an imported ticket's description or checklists.
    pub extract_criteria: bool,
    /// "Importer les tickets étiquetés": the open tickets of the linked sources that carry
    /// `import_label` come in by themselves.
    pub auto_import: bool,
    pub import_label: String,
    /// Minutes between two automatic imports.
    pub import_every: u32,
}

impl Default for IntegrationSettings {
    fn default() -> Self {
        Self {
            sync_states: true,
            loop_comments: false,
            extract_criteria: true,
            auto_import: false,
            import_label: "claude-ready".into(),
            import_every: 15,
        }
    }
}

/// The bounds of the background fetch's interval, in minutes (1 min to 24 h), and of its time
/// limit, in seconds (30 s to 30 min) (ESC-561).
pub const FETCH_EVERY_MIN: u32 = 1;
pub const FETCH_EVERY_MAX: u32 = 24 * 60;
pub const FETCH_TIMEOUT_MIN: u32 = 30;
pub const FETCH_TIMEOUT_MAX: u32 = 30 * 60;
/// The interval of before ESC-561, still the default.
pub const DEFAULT_FETCH_EVERY: u32 = 5;
/// The time limit of a background fetch, in seconds: 5 min. This repository eight days behind
/// (9 700 objects, 120 MB) is fetched in 5 to 10 s when its transport does not stall; 5 min
/// leaves a slow or far link (0.5 MB/s) the time to bring as much, where the 60 s of before
/// killed it and began it again from nothing at each interval. A gesture keeps its 3 min.
pub const DEFAULT_FETCH_TIMEOUT: u32 = 5 * 60;

/// « Récupérer automatiquement (git fetch) » for every project (ESC-561).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GitFetchSettings {
    /// On by default, as the background fetch always was.
    pub auto: bool,
    /// Minutes between two fetches of a repository (`FETCH_EVERY_MIN` to `FETCH_EVERY_MAX`).
    pub every_min: u32,
    /// Seconds a background fetch may take before it is stopped (`FETCH_TIMEOUT_MIN` to
    /// `FETCH_TIMEOUT_MAX`).
    pub timeout_secs: u32,
}

impl Default for GitFetchSettings {
    fn default() -> Self {
        Self {
            auto: true,
            every_min: DEFAULT_FETCH_EVERY,
            timeout_secs: DEFAULT_FETCH_TIMEOUT,
        }
    }
}

impl GitFetchSettings {
    /// Its values brought within their bounds.
    pub fn clamped(&self) -> Self {
        Self {
            auto: self.auto,
            every_min: fetch_every_clamped(self.every_min),
            timeout_secs: fetch_timeout_clamped(self.timeout_secs),
        }
    }
}

/// An interval brought within its bounds (0 included: the lowest).
pub fn fetch_every_clamped(min: u32) -> u32 {
    min.clamp(FETCH_EVERY_MIN, FETCH_EVERY_MAX)
}

/// A time limit brought within its bounds.
pub fn fetch_timeout_clamped(secs: u32) -> u32 {
    secs.clamp(FETCH_TIMEOUT_MIN, FETCH_TIMEOUT_MAX)
}

/// A project's « Récupérer automatiquement » (ESC-561).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FetchMode {
    /// « Comme le réglage général ».
    #[default]
    Default,
    /// « Toujours », even with the general setting off.
    Always,
    /// « Jamais ».
    Never,
}

impl FetchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            FetchMode::Default => "default",
            FetchMode::Always => "always",
            FetchMode::Never => "never",
        }
    }

    pub fn from_text(s: &str) -> Self {
        match s {
            "always" => FetchMode::Always,
            "never" => FetchMode::Never,
            _ => FetchMode::Default,
        }
    }
}

/// A project's own fetch: on or not, and an interval and a time limit of its own (0: the general
/// one's), for a heavy repository or one behind a VPN.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectFetch {
    pub mode: FetchMode,
    pub every_min: u32,
    pub timeout_secs: u32,
}

/// What the background fetch does with a repository, from the general setting and its project's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchPlan {
    pub on: bool,
    pub every_min: u32,
    pub timeout_secs: u32,
}

impl ProjectFetch {
    /// Its own values brought within their bounds (0 stays 0: the general one's).
    pub fn clamped(&self) -> Self {
        Self {
            mode: self.mode,
            every_min: if self.every_min == 0 {
                0
            } else {
                fetch_every_clamped(self.every_min)
            },
            timeout_secs: if self.timeout_secs == 0 {
                0
            } else {
                fetch_timeout_clamped(self.timeout_secs)
            },
        }
    }

    /// The project's own over the general setting, each value within its bounds.
    pub fn plan(&self, general: &GitFetchSettings) -> FetchPlan {
        let on = match self.mode {
            FetchMode::Default => general.auto,
            FetchMode::Always => true,
            FetchMode::Never => false,
        };
        let every = if self.every_min == 0 {
            general.every_min
        } else {
            self.every_min
        };
        let timeout = if self.timeout_secs == 0 {
            general.timeout_secs
        } else {
            self.timeout_secs
        };
        FetchPlan {
            on,
            every_min: fetch_every_clamped(every),
            timeout_secs: fetch_timeout_clamped(timeout),
        }
    }
}

impl FetchPlan {
    /// The plan of a repository several projects share: fetched when one of them wants it, as
    /// often as the most eager, given as long as the most patient. None: none wants it.
    pub fn merge(plans: impl IntoIterator<Item = FetchPlan>) -> Option<FetchPlan> {
        plans.into_iter().filter(|p| p.on).reduce(|a, b| FetchPlan {
            on: true,
            every_min: a.every_min.min(b.every_min),
            timeout_secs: a.timeout_secs.max(b.timeout_secs),
        })
    }
}

/// Why the last background fetch of a repository failed (ESC-561), told in the Git panel.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FetchFailureKind {
    /// It asks for credentials (a password, a key's passphrase, a key not loaded): never asked in
    /// the background, it waits for a fetch of the user's.
    Credentials,
    /// Still not done within its time limit.
    Timeout,
    /// The network or the remote cannot be reached.
    Network,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FetchFailure {
    pub kind: FetchFailureKind,
    /// git's words, for the tooltip.
    pub message: String,
    /// When, ms since epoch.
    pub at: i64,
    /// The time limit it ran within, in seconds.
    pub timeout_secs: u32,
}

/// The steps of « Délai avant l'envoi pendant un tour », in seconds (0: off).
pub const MID_TURN_DELAYS: [u32; 5] = [0, 5, 10, 20, 30];
const DEFAULT_MID_TURN_DELAY: u32 = 5;

/// The variable that turns on Claude Code's task list tools (read in its binary, not documented).
pub const TODO_TOOLS_VAR: &str = "CLAUDE_CODE_ENABLE_TODO_TOOLS";

impl Settings {
    /// What the settings of the attached files say that they may not (a value saved by a later
    /// version, or written by hand): « Texte de plus de 256 Ko » is "path" unless it is "refuse".
    pub fn normalize_attachments(&mut self) {
        if self.attach_big_text != "refuse" {
            self.attach_big_text = "path".into();
        }
    }

    /// A delay off its steps becomes the default.
    pub fn normalize_mid_turn_delay(&mut self) {
        if !MID_TURN_DELAYS.contains(&self.mid_turn_delay_secs) {
            self.mid_turn_delay_secs = DEFAULT_MID_TURN_DELAY;
        }
    }

    /// What the display settings say that they may not (written by hand, or by a later version):
    /// a zoom off the steps is the nearest one, a font size out of range its nearest bound (not a
    /// number: the default), to the half pixel; the rail's and the sidebar's widths in their
    /// ranges, 0 (their usual ones) left as it is.
    pub fn normalize_display(&mut self) {
        if self.rail_width != 0 {
            self.rail_width = self
                .rail_width
                .clamp(RAIL_WIDTH_RANGE.0, RAIL_WIDTH_RANGE.1);
        }
        if self.side_width != 0 {
            self.side_width = self
                .side_width
                .clamp(SIDE_WIDTH_RANGE.0, SIDE_WIDTH_RANGE.1);
        }
        for width in [&mut self.panel_width, &mut self.split_panel_width] {
            if *width != 0 {
                *width = (*width).clamp(PANEL_WIDTH_RANGE.0, PANEL_WIDTH_RANGE.1);
            }
        }
        let z = self.ui_zoom;
        self.ui_zoom = *ZOOM_LEVELS
            .iter()
            .min_by_key(|l| l.abs_diff(z))
            .unwrap_or(&100);
        for size in [&mut self.terminal_font_size, &mut self.editor_font_size] {
            *size = if size.is_finite() {
                ((*size * 2.0).round() / 2.0).clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1)
            } else {
                DEFAULT_FONT_SIZE
            };
        }
    }

    /// The network settings of a harness's process: its proxy, the file of extra authorities,
    /// and its TLS verification off when asked and a proxy is configured (with none, the setting
    /// does nothing, `crate::tls`).
    pub fn claude_env(&self) -> Vec<(String, String)> {
        let mut env = self.network_env();
        if crate::tls::Net::of(self).unchecked_by_proxy() {
            env.push(("NODE_TLS_REJECT_UNAUTHORIZED".into(), "0".into()));
        }
        env
    }

    /// Whether the mode of no question is open to the agents (`crate::bypass`).
    pub fn bypass_allowed(&self) -> bool {
        self.allow_bypass.unwrap_or(false)
    }

    /// The proxy and the file of extra authorities, as each harness reads it: Node's (Claude
    /// Code, Copilot CLI, Cursor, Gemini CLI, OpenCode on Bun) adds it to its own authorities,
    /// Codex's `CODEX_CA_CERTIFICATE` as well.
    pub fn network_env(&self) -> Vec<(String, String)> {
        let mut env = self.proxy_env();
        let ca = self.extra_ca_file.trim();
        if !ca.is_empty() {
            for k in EXTRA_CA_VARS {
                env.push((k.to_string(), ca.to_string()));
            }
        }
        env
    }

    /// What a Claude Code process that runs an agent is started with: its network settings, and
    /// the variable that gives it the task list tools (`TaskCreate`, `TaskUpdate`…) when the
    /// setting is on. Claude Code 2.1.296 has none of them for the current models without it. Off,
    /// nothing is added (the user's own environment decides); the other Claude Code processes
    /// (naming, commit messages, sign-in) have no use for the tools and get `claude_env` alone.
    pub fn agent_env(&self) -> Vec<(String, String)> {
        let mut env = self.claude_env();
        if self.todo_tools {
            env.push((TODO_TOOLS_VAR.into(), "1".into()));
        }
        env
    }

    /// Whether nothing goes out without the proxy (« Ne jamais sortir sans le proxy », SEC-14): a proxy is in the
    /// settings and the setting is on, as it is until the user turns it off. Without a proxy, nothing to go through.
    pub fn never_direct(&self) -> bool {
        !self.proxy_url.trim().is_empty() && self.proxy_never_direct.unwrap_or(true)
    }

    /// Whether no agent may start (SEC-14): « Ne jamais sortir sans le proxy » is on and the proxy's password, kept in
    /// the keychain, was not found there at this start. Its process would go out with an address the proxy refuses, or
    /// around it.
    pub fn proxy_held_back(&self) -> bool {
        self.never_direct() && self.proxy_password_missing
    }

    /// Environment variables to inject into child processes for the configured proxy.
    pub fn proxy_env(&self) -> Vec<(String, String)> {
        let url = self.proxy_url.trim();
        if url.is_empty() {
            return Vec::new();
        }
        let mut env = Vec::new();
        for k in ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy"] {
            env.push((k.to_string(), url.to_string()));
        }
        let no = self.no_proxy.trim();
        if !no.is_empty() {
            env.push(("NO_PROXY".into(), no.to_string()));
            env.push(("no_proxy".into(), no.to_string()));
        }
        env
    }
}

/// The variables that give a harness the file of extra authorities (`Settings::network_env`).
pub const EXTRA_CA_VARS: [&str; 2] = ["NODE_EXTRA_CA_CERTS", "CODEX_CA_CERTIFICATE"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            claude_path: String::new(),
            default_model: "sonnet".into(),
            default_effort: "medium".into(),
            default_mode: "auto".into(),
            accounts_version: crate::accounts::ACCOUNTS_VERSION,
            sound: true,
            os_notifications: true,
            notify_for: NotifyFor::default(),
            inbox_summary: InboxSummary::default(),
            idle_stop_minutes: 30,
            terminal_view: false,
            pwsh_path: String::new(),
            bash_path: String::new(),
            wsl_distro: String::new(),
            proxy_url: String::new(),
            proxy_password_in_file: String::new(),
            proxy_password_kept: false,
            proxy_password_missing: false,
            proxy_never_direct: None,
            no_proxy: "localhost,127.0.0.1".into(),
            proxy_terminals: false,
            offline: false,
            insecure_tls: false,
            extra_ca_file: String::new(),
            allow_bypass: None,
            agent_mode: String::new(),
            auto_resume: true,
            resume_after_crash: true,
            quota_pause: 100,
            switch_at: 100,
            auto_update: true,
            beta_updates: false,
            integrations: IntegrationSettings::default(),
            git_fetch: GitFetchSettings::default(),
            language: "system".into(),
            claude_language: "ui".into(),
            writer_engine: None,
            writer_model: String::new(),
            mcp_enabled: false,
            agents_answer: AgentsAnswer::Nobody,
            agent_browsers: true,
            agent_pages: true,
            inbox_keep_days: 30,
            mcp_port: 0,
            accounts: Vec::new(),
            engine_order: Vec::new(),
            todo_tools: true,
            claude_self_update: true,
            switch_on_limit: false,
            handover_on_limit: false,
            handover_models: Default::default(),
            favorite_models: Default::default(),
            telemetry: None,
            attach_max_mb: 0,
            attach_warn_mb: 200,
            attach_origin: true,
            attach_big_text: "path".into(),
            attach_keep_days: 0,
            mid_turn_delay_secs: DEFAULT_MID_TURN_DELAY,
            remote_control_all: false,
            remote_keep_max: DEFAULT_REMOTE_KEEP_MAX,
            agents_mcp: AgentsMcp::All,
            private_projects: false,
            theme: ThemeChoice::System,
            plugin_theme: String::new(),
            plugins_verified_only: true,
            plugins_verified_settled: true,
            plugins_auto_update: PluginsAutoUpdate::Never,
            third_party_harnesses: ThirdPartyHarnesses::Ask,
            ui_zoom: 100,
            terminal_font_size: DEFAULT_FONT_SIZE,
            editor_font_size: DEFAULT_FONT_SIZE,
            rail_width: 0,
            side_width: 0,
            panel_width: 0,
            split_panel_width: 0,
            quota_projection: QuotaProjection::Alert,
            cache_savings_in_bar: false,
            voice: VoiceSettings::default(),
            language_servers: BTreeMap::new(),
            language_servers_trusted: Vec::new(),
            extensions_allowed: Value::Null,
            user_name: String::new(),
            user_id: String::new(),
            name_asked: false,
            user_name_cleared: false,
            overseer: OverseerSettings::default(),
            features: None,
            features_used: Vec::new(),
            team_invite_projects: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub color: String,
    /// « Lettres de la tuile » (ESC-167): what its tile on the rail says; empty is the initials of
    /// its name. Of this machine, as its colour.
    #[serde(default)]
    pub tile_letters: String,
    /// « Logo » (ESC-167): the file of its copy under the project in the app's data folder
    /// (`projectlogo`), shown in place of the letters; empty for none. Set by `set_project_logo`
    /// alone, never by `update_project`.
    #[serde(default)]
    pub logo: String,
    /// « Libellé sous la tuile » (ESC-168): its label under its tile on a narrow rail; off by
    /// default. Of this machine, as its colour.
    #[serde(default)]
    pub tile_label: bool,
    /// The label's text, shorter than its name; empty is its name. The rail widened to a list shows
    /// it beside the tile, on or not.
    #[serde(default)]
    pub tile_label_text: String,
    /// « Ton nom dans ce projet » (ESC-190): the name its shared tickets carry; empty is the
    /// app's (`Settings::user_name`). Of this machine, never in `.escouade.yml`.
    #[serde(default)]
    pub user_name: String,
    /// « Partager chaque nouveau ticket »: a ticket made here is shared from the start.
    #[serde(default)]
    pub share_new: bool,
    #[serde(default)]
    pub worktree_per_agent: bool,
    #[serde(default)]
    pub created_at: i64,
    /// Commands that launch the project (dev servers, watchers…), each in its own read-only terminal.
    #[serde(default)]
    pub run_commands: Vec<RunCommand>,
    /// The board: what validating a ticket does, its agents, its tickets' key.
    #[serde(default)]
    pub board: BoardSettings,
    /// Untracked files of the project copied into every new worktree (glob patterns).
    #[serde(default = "default_worktree_copy")]
    pub worktree_copy: Vec<String>,
    /// The starts of the commands Codex runs without a card behind the barrier of « Projet privé » (`codexallow`).
    #[serde(default = "default_codex_commands")]
    pub codex_commands: Vec<String>,
    /// Run in every new worktree, one after the other, before its agent's first message
    /// (dependencies, generated code…).
    #[serde(default)]
    pub worktree_setup: Vec<WorktreeStep>,
    /// Run in a worktree before the app removes it (what its setup made outside of it).
    #[serde(default)]
    pub worktree_teardown: Vec<WorktreeStep>,
    /// The external ticket systems its tickets come from, and what moving them does there.
    #[serde(default)]
    pub integrations: ProjectIntegrations,
    /// "Commit": who writes the commits of the files panel's « Commit… » and « Commit tout… ».
    #[serde(default)]
    pub commit_mode: CommitMode,
    /// « Ouvrir les pages des lancements » (ESC-311): where the page of a launch opens once it answers.
    /// Kept on this machine, never in its `.escouade.yml`.
    #[serde(default)]
    pub pages_open: PagesOpen,
    /// « Compte préféré »: the Claude account its new agents and its tickets go to (an
    /// `Account`'s id); empty is « Automatique » (`accounts::pick`).
    #[serde(default)]
    pub account: String,
    /// « Créer le worktree au premier message, au nom de l’agent » (ESC-156): an ordinary new
    /// agent gets its worktree once its first message named it, its branch and its folder under
    /// that name. Off: at once, as `agent-N`, as before. On by default, for the projects saved
    /// before it too.
    #[serde(default = "crate::model::yes")]
    pub worktree_at_first_message: bool,
    /// « Branche de départ des nouveaux worktrees » (ESC-160): where a new agent's worktree starts.
    /// It took the place of `BoardSettings::agents_from_target` (`settle_legacy`).
    #[serde(default)]
    pub worktree_base: WorktreeBase,
    /// « Dossier des worktrees »: where its new worktrees go, from its folder when relative
    /// (`../app-worktrees`, `.worktrees`) or absolute; empty is `.claude/worktrees`
    /// (`paths::worktrees_root`). Those made already stay where they are.
    #[serde(default)]
    pub worktree_dir: String,
    /// « Préfixe des branches des agents »: a new agent's branch is `<prefix><name>`.
    #[serde(default = "default_agent_branch_prefix")]
    pub agent_branch_prefix: String,
    /// « Préfixe des branches des tickets »: a ticket's own branch is `<prefix><key>`.
    #[serde(default = "default_ticket_branch_prefix")]
    pub ticket_branch_prefix: String,
    /// « Remote control pour les agents de ce projet »: its agents, those of tickets too, are
    /// reachable from claude.ai (`RemoteSource::Project`).
    #[serde(default)]
    pub remote_control: bool,
    /// « Harness par défaut »: the one its new agents and its tickets' run on, unless they say
    /// theirs. None: Claude Code (and for a project saved before 1.8).
    #[serde(default)]
    pub engine: Option<EngineId>,
    /// « Projet privé »: through the MCP server, the agents of the other projects do not know it,
    /// and its own agents know it alone (`mcp::resolve::Sight`). Claude outside Escouade and the
    /// window see every project.
    #[serde(default)]
    pub private: bool,
    /// The team this project is of (TS-13): its id on this device. What the team imposes (rank 5) and recommends (rank 2)
    /// holds for its projects alone (`docs/TEAM-SERVER.md` §6.1); none for a project of one's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// The project of the team its Kanban is (TS-6): the opaque id (hex) of its journal on the team's server. Its tickets
    /// are the team's, live, unless one stays on this machine (`Ticket::team_local`). None: a Kanban of this machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_project: Option<String>,
    /// « Chef d’escouade » (ESC-423): the agent the user chose, by id, the only one that answers
    /// the other agents' permissions and questions when `Settings::agents_answer` is `Chef`.
    /// Set by the window alone (`update_project`), never by a tool of the MCP server; the
    /// principal of a folder is not it. Of this machine: never in `.escouade.yml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chef: Option<String>,
    /// « Branche des docs » (ESC-256), until ESC-848: the branch where `.escouade/spec`, `decisions` and `documents`
    /// lived; empty, the branch checked out. No setting any more: read once by the migration (`docsmigrate`), which
    /// brings them into the project's folder, and kept as it was.
    #[serde(default)]
    pub docs_branch: String,
    /// « Comptes partagés à la limite » (a private project, ESC-141): its agents may go on on an
    /// account it shares with other projects when its own reach the usage limit. Off: they wait
    /// for the reset (`accounts::confined`).
    #[serde(default)]
    pub shared_on_limit: bool,
    /// The memory Claude Code kept for this project was offered to its shared memory (ESC-255): once,
    /// taken or not. Set by `claude_memory_take` and `claude_memory_dismiss` alone.
    #[serde(default)]
    pub claude_memory_asked: bool,
    /// Its `.escouade.yml` (ESC-146): the keys kept on this machine, the commands trusted, the file
    /// as last read.
    #[serde(default)]
    pub shared: crate::projectfile::ProjectShared,
    /// Its repositories (ESC-169), from its folder with `/` (`repos::detect`): empty for a project
    /// of one repository (or none), as before; the root's own as `""`, first, when it holds others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<String>,
    /// Those found once and gone since (« retiré »), until the user forgets them: the worktrees
    /// agents have of them stay until the cleaning.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos_gone: Vec<String>,
    /// The user's corrections of its workflows (ESC-195): ahead of what the reading finds. Kept in
    /// the files of its workflows (`workflowfiles`), read from them; here, the window's copy.
    #[serde(default)]
    pub workflow_fixes: crate::workflowfix::Fixes,
    /// « Où garder la configuration des workflows » (ESC-195): in the repository,
    /// `.escouade/workflows/`, for the team (by default), or on this machine alone.
    #[serde(default = "crate::model::yes")]
    pub workflows_in_repo: bool,
    /// « Relire quand les fichiers changent » (ESC-195): its workflows read again when the window
    /// comes back to the front and a file read changed. Off: by « Relire » alone.
    #[serde(default = "crate::model::yes")]
    pub workflows_auto_read: bool,
    /// « Pas de workflow pour ce projet » (ESC-309) when off: its workflows are neither read nor
    /// written, their files left as they are, nothing followed. In its `.escouade.yml` when shared
    /// (`workflows.enabled`).
    #[serde(default = "crate::model::yes")]
    pub workflows_enabled: bool,
    /// « Valider les souvenirs des agents » turned off (TS-10, C14-B). On (false here, the default), in a project of a
    /// team, a memory an agent writes is born proposed and becomes the team's once a human accepts it; the team may
    /// turn it off, or impose it (its `.escouade.yml`, `memory.review`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub memory_review_off: bool,
    /// « Récupérer automatiquement » of this project (ESC-561): as the general setting, always or
    /// never, with an interval and a time limit of its own. In its `.escouade.yml` when shared
    /// (`git.auto_fetch`, `git.fetch_every`, `git.fetch_timeout`).
    #[serde(default)]
    pub git_fetch: ProjectFetch,
    /// « Parties du projet » (ESC-658): what this device chose of its Docs, shared memory, Kanban, launch and browsers;
    /// a part it chose nothing of follows the repository's `.escouade.yml` (`parts.<id>`), else is on
    /// (`crate::parts::state`). Of this device: never in `.escouade.yml`.
    #[serde(default, skip_serializing_if = "crate::parts::PartChoices::is_empty")]
    pub parts: crate::parts::PartChoices,
    /// « Page à soi » (AP-7, ESC-677): the `.html` this machine chose for `show_page(template:
    /// "custom")`, absolute or relative to the project's folder; empty: none. Of this machine, never
    /// in `.escouade.yml`, and ahead of what the file proposes (`file_custom_page`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub custom_page: String,
    /// `pages.custom` of its `.escouade.yml` (AP-7): a page relative to the repository, set only once
    /// the user trusted the file (it counts with its commands), never by the window.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file_custom_page: String,
    /// Its agent folders (`folders`): groups of agents in the sidebar, with a principal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_folders: Vec<AgentFolder>,
    /// The sidebar's order: the ids of the agents out of any folder and of the folders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_order: Vec<String>,
}

/// A group of agents in the sidebar.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentFolder {
    pub id: String,
    pub name: String,
    /// Renamed (by the user or `update_folder`): it no longer follows its principal's name.
    pub named: bool,
    /// Always one of `agents`.
    pub principal: Option<String>,
    /// Its members in their order, archived ones included.
    pub agents: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

impl Project {
    /// The harness of its new agents and tickets that do not say theirs.
    pub fn engine(&self) -> EngineId {
        self.engine.unwrap_or_default()
    }

    /// A project of several repositories (ESC-169).
    pub fn is_multi(&self) -> bool {
        !self.repos.is_empty()
    }

    /// Its checkouts in its own folder: each repository, or the folder itself.
    pub fn checkouts(&self) -> Vec<Checkout> {
        if self.repos.is_empty() {
            return vec![Checkout {
                repo: String::new(),
                dir: self.path.clone(),
                base: String::new(),
            }];
        }
        self.repos
            .iter()
            .map(|r| Checkout {
                repo: r.clone(),
                dir: crate::repos::join(&self.path, r),
                base: String::new(),
            })
            .collect()
    }

    /// The folder its new worktrees go to.
    pub fn worktrees_root(&self) -> std::path::PathBuf {
        crate::paths::worktrees_root(&self.path, &self.worktree_dir)
    }

    /// A project saved before ESC-160 with « Les agents partent de la branche cible » on starts its
    /// new worktrees from the board's target: the choice is kept as « Branche de départ des
    /// nouveaux worktrees », the old switch never saved again.
    pub fn settle_legacy(&mut self) {
        if std::mem::take(&mut self.board.agents_from_target)
            && self.worktree_base == WorktreeBase::Head
        {
            self.worktree_base = WorktreeBase::Target;
        }
    }
}

/// « Branche de départ des nouveaux worktrees » (ESC-160): where a new agent's worktree starts,
/// and so its base (what « Intégrer », its merge and its pull request go to).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", content = "branch", rename_all = "lowercase")]
pub enum WorktreeBase {
    /// « Branche actuelle du dossier »: the branch the project's folder is on (HEAD).
    #[default]
    Head,
    /// « Branche cible du Kanban ».
    Target,
    /// A branch named: a local one, or a remote one (`origin/x`).
    Branch(String),
}

impl WorktreeBase {
    /// As `.escouade.yml` writes it: `head`, `target`, or the branch's name (`refs/heads/<name>`
    /// for a branch named `head` or `target`).
    pub fn to_text(&self) -> String {
        match self {
            Self::Head => "head".into(),
            Self::Target => "target".into(),
            Self::Branch(b) if b == "head" || b == "target" => format!("refs/heads/{b}"),
            Self::Branch(b) => b.clone(),
        }
    }

    /// From what `to_text` writes; empty is `head`.
    pub fn from_text(text: &str) -> Self {
        match text.trim() {
            "" | "head" => Self::Head,
            "target" => Self::Target,
            b => Self::Branch(b.strip_prefix("refs/heads/").unwrap_or(b).to_string()),
        }
    }
}

pub fn default_agent_branch_prefix() -> String {
    crate::paths::AGENT_BRANCH_PREFIX.into()
}

pub fn default_ticket_branch_prefix() -> String {
    crate::paths::TICKET_BRANCH_PREFIX.into()
}

/// Where the page of a project's launch opens once it answers (ESC-311).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PagesOpen {
    /// « Dans l'agent »: the agent's view « Page », inside the window.
    #[default]
    Agent,
    /// « Dans une fenêtre à part »: the project's « Pages » window, one tab per worktree.
    Window,
    /// « Dans le navigateur du système »: as before the browser inside Escouade.
    System,
}

/// « Résumé de la boîte « À toi » » (ESC-513): a summary at most every 30 minutes (the default), at
/// most every hour, or never (the counter alone).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum InboxSummary {
    #[default]
    Every30,
    Hourly,
    Never,
}

impl InboxSummary {
    /// The least time between two summaries, in minutes; None: never.
    pub fn minutes(self) -> Option<i64> {
        match self {
            Self::Every30 => Some(30),
            Self::Hourly => Some(60),
            Self::Never => None,
        }
    }
}

/// « Les agents peuvent répondre aux demandes des autres agents » (ESC-423).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AgentsAnswer {
    /// « Personne »: no agent answers for another, the chef neither.
    #[default]
    Nobody,
    /// « Seulement le chef d’escouade »: the agent its project names (`Project::chef`) alone.
    Chef,
    /// « Tous les agents »: every agent, which takes the human out of the loop.
    All,
}

/// Who writes a project's commits asked from the files panel.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum CommitMode {
    /// "Rédigé par l'agent": the agent is asked to commit its changes.
    #[default]
    Agent,
    /// "Direct, avec un message proposé": the app commits, with the message the user read (Haiku
    /// proposes one).
    Direct,
}

/// What a direct commit takes: the files it commits, and the files copied into the worktrees
/// (`.env`…) among the changes, which it never commits.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitScope {
    pub files: Vec<FileChange>,
    pub left_out: Vec<String>,
}

/// An external ticket system, by its id (`jira`, `trello`, `github`…): one of the registry of
/// the sources (`integrations::source::registry()`), and the data may name one this version does
/// not have (a later version's, a plugin's gone), which it keeps as it is. Kept as the string it
/// is, as when it was an enumeration: nothing to migrate (`ExternalRef`, the links, the accounts).
/// Its text is interned, so that it stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Service(&'static str);

impl Service {
    pub const JIRA: Service = Service("jira");
    pub const TRELLO: Service = Service("trello");
    pub const GITHUB: Service = Service("github");
    pub const LINEAR: Service = Service("linear");
    pub const CLICKUP: Service = Service("clickup");
    /// GitLab Issues: its account is the GitLab code host's (`forge::accounts`).
    pub const GITLAB: Service = Service("gitlab");
    /// Azure Boards: its account is the Azure DevOps code host's (`forge::accounts`).
    pub const AZURE: Service = Service("azure");

    /// The id `text` names, whether a source of this version bears it or not.
    pub fn new(text: &str) -> Service {
        use parking_lot::Mutex;
        use std::collections::HashSet;
        static SEEN: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
        let mut seen = SEEN.lock();
        let seen = seen.get_or_insert_with(HashSet::new);
        if let Some(s) = seen.get(text) {
            return Service(s);
        }
        let s: &'static str = Box::leak(text.to_owned().into_boxed_str());
        seen.insert(s);
        Service(s)
    }

    /// As the data says it (`jira`, `github`…).
    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// Its name, as the window and the comments say it: the registry's
    /// (`TicketSourceKind::label`), the id itself for a source this version does not have.
    pub fn label(self) -> &'static str {
        SOURCES
            .iter()
            .find(|(id, _)| *id == self.0)
            .map_or(self.0, |(_, label)| label)
    }
}

/// The sources of this version, in the registry’s order (`integrations::source::registry()`, whose test checks it
/// is the same), each with its name.
pub const SOURCES: [(&str, &str); 7] = [
    ("jira", "Jira"),
    ("trello", "Trello"),
    ("github", "GitHub"),
    ("linear", "Linear"),
    ("clickup", "ClickUp"),
    ("gitlab", "GitLab"),
    ("azure", "Azure Boards"),
];

impl Default for Service {
    fn default() -> Self {
        Service::JIRA
    }
}

impl PartialOrd for Service {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The registry's order first (Jira, Trello…: the enumeration's), the unknown after, by id.
impl Ord for Service {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let at = |s: &Service| {
            SOURCES
                .iter()
                .position(|(id, _)| *id == s.0)
                .unwrap_or(usize::MAX)
        };
        at(self).cmp(&at(other)).then_with(|| self.0.cmp(other.0))
    }
}

impl<'de> Deserialize<'de> for Service {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(d)?;
        if text.is_empty() {
            return Err(serde::de::Error::custom("an empty source id"));
        }
        Ok(Service::new(&text))
    }
}

impl std::fmt::Display for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// A state of an external ticket: a Jira status, a Trello list, or for GitHub "open", "closed"
/// or "label:<name>".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExternalState {
    pub id: String,
    pub name: String,
}

/// A project's source of tickets in an external system: a Jira project, a Trello board, a GitHub
/// repository.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceLink {
    pub service: Service,
    /// The Jira project's key, the Trello board's id, `owner/repo`.
    pub container: String,
    /// As the window shows it.
    pub name: String,
    /// The state an imported ticket's external one is given when it comes into each column
    /// (none: left as it is).
    pub states: BTreeMap<Column, ExternalState>,
    /// The account of its service that serves it (`AccountView::id`, ESC-397); empty: the
    /// service's first one (a link from before). GitLab Issues and Azure Boards have none: their
    /// container names its instance.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
}

/// What a project's tickets have to do with external ticket systems.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectIntegrations {
    /// One per service at most.
    pub links: Vec<SourceLink>,
    /// The columns whose arrival writes a comment on the external ticket.
    pub comments: Vec<Column>,
    /// Every external ticket imported into the project (`<service>|<id>`), even those deleted
    /// since: the automatic import never brings one back.
    pub imported: Vec<String>,
}

impl Default for ProjectIntegrations {
    fn default() -> Self {
        Self {
            links: Vec::new(),
            comments: vec![Column::Review, Column::Done],
            imported: Vec::new(),
        }
    }
}

impl ProjectIntegrations {
    pub fn link(&self, service: Service) -> Option<&SourceLink> {
        self.links.iter().find(|l| l.service == service)
    }
}

/// Where an imported ticket comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExternalRef {
    pub service: Service,
    /// What its API knows it by: the Jira issue's key, the Trello card's id, the GitHub issue's
    /// number.
    pub id: String,
    /// As it is shown: ATL-1287, #142, #42.
    pub key: String,
    /// Its Jira project, Trello board or GitHub repository (`SourceLink::container`).
    pub container: String,
    pub url: String,
    /// Why its last sync failed, until one succeeds.
    pub error: Option<String>,
    /// The account it was imported with (`SourceLink::account`), which it keeps; empty: the
    /// service's first one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RunCommand {
    pub id: String,
    pub name: String,
    pub command: String,
    /// Shell id ("pwsh", "powershell", "bash", "wsl").
    pub shell: String,
    /// Folder relative to the project's, empty for the project itself.
    pub cwd: String,
    /// « Ouvrir à son lancement » (ESC-560): an http or https address opened once it answers,
    /// empty for none. It may name the ports a worktree gives its launches, as a shell does:
    /// `${ESCOUADE_PORT_BASE}`, `${ESCOUADE_PORT_END}`, with a value for the project after `:-`.
    pub url: String,
    /// Where `url` opens: the page of a launch inside Escouade, or the system's browser.
    pub open_in: RunOpen,
}

/// Where the address of a launch command opens (ESC-560).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RunOpen {
    /// The page of a launch, as « ▶ Tester » opens it (where the project's « Ouvrir les pages
    /// des lancements » says).
    #[default]
    Page,
    /// The system's browser.
    Browser,
}

/// A command run in a worktree once it is made (its setup) or before it is removed (its
/// teardown).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WorktreeStep {
    pub id: String,
    pub command: String,
    /// Shell id ("pwsh", "powershell", "bash", "wsl"…), the system's default one when not found.
    pub shell: String,
    /// Folder relative to the worktree's, empty for the worktree itself.
    pub cwd: String,
}

/// What a new worktree gets from the project when nothing was set: its `.env` files.
/// `true`, for a setting on by default.
pub fn yes() -> bool {
    true
}

/// Tests, builds, and git's readings.
pub fn default_codex_commands() -> Vec<String> {
    [
        "git status",
        "git diff",
        "git log",
        "git show",
        "npm test",
        "npm run test",
        "npm run build",
        "npm run lint",
        "pnpm test",
        "pnpm build",
        "pnpm lint",
        "yarn test",
        "yarn build",
        "bun test",
        "cargo test",
        "cargo build",
        "cargo check",
        "cargo clippy",
        "go test",
        "go build",
        "dotnet test",
        "dotnet build",
        "pytest",
        "python -m pytest",
    ]
    .map(String::from)
    .to_vec()
}

pub fn default_worktree_copy() -> Vec<String> {
    vec![".env*".into()]
}

/// Where a ticket stands on the board.
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    /// « À faire »
    #[default]
    Todo,
    /// « En cours »
    Doing,
    /// « À tester »
    Review,
    /// « En revue » (ESC-59): its pull request is open on its host, until it is merged.
    Pr,
    /// « Terminé »
    Done,
}

/// An acceptance criterion, with what the agent last said of it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Criterion {
    pub text: String,
    pub ok: bool,
    pub note: String,
}

/// A ticket of a project's board.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Ticket {
    pub id: String,
    pub project_id: String,
    /// `<PRÉFIXE>-<n>`, e.g. ATL-42.
    pub key: String,
    pub title: String,
    pub description: String,
    pub criteria: Vec<Criterion>,
    /// The features in place so far, as its agent last listed them (1 to 8 short lines); the
    /// agent writes it `avancement`.
    #[serde(alias = "avancement")]
    pub progress: Vec<String>,
    /// 3, 5 or 8.
    pub max_loops: u32,
    pub column: Column,
    /// Order in "À faire": the lowest first.
    pub rank: i64,
    /// The tickets of its project it comes after ("Après"), by id: the autopilot starts it once
    /// they are all "Terminé". Empty for a ticket saved before.
    pub after: Vec<String>,
    pub agent_id: Option<String>,
    /// n of "Boucle n/max" (0 before the start).
    pub iteration: u32,
    /// Every loop its agent began, sent back or not ("Renvoyer", failed tests, a conflict handed
    /// over start again at 1): what "n boucles" says once it is done. 0 for a ticket saved before
    /// they were counted.
    pub loops: u32,
    /// Sent to "À tester" without all its criteria (loop limit).
    pub partial: bool,
    /// Why it no longer moves on by itself.
    pub blocked: Option<String>,
    /// The block is a merge conflict: the card offers "L'agent résout" and "Annuler".
    pub conflict: bool,
    /// The validation step running ("Tests…", "Commit…", "Merge…", "Push…").
    pub step: Option<String>,
    /// What its validation did ("⤵ Mergé dans main · squash"…), and its link.
    pub outcome: Option<String>,
    /// The same, in the language of the texts for Claude: what the comment published for the team
    /// quotes, for it not to mix two languages. None for a ticket done before 1.7 (its `outcome`
    /// is quoted then).
    pub outcome_claude: Option<String>,
    pub outcome_url: Option<String>,
    /// The commit its merge made on the target (the merge commit, the squash commit, or the last
    /// commit rebased), here or by its pull request on its host when the host tells it (ESC-67);
    /// None when it was not merged (push, kept, nothing to merge) or before 1.8.
    pub outcome_commit: Option<String>,
    /// Done and merged: the environments of its project's host and whether it is deployed in
    /// each (ESC-67), as last read; empty while none is known.
    pub environments: Vec<TicketEnv>,
    /// "Lancer" was clicked while the autopilot is off.
    pub forced: bool,
    /// Its agent was reminded once to end with its report.
    pub reminded: bool,
    /// What its agents cost together (archived ones included), once done.
    pub cost: f64,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub review_at: Option<i64>,
    pub done_at: Option<i64>,
    /// Imported from an external ticket system: the ticket there, kept in step.
    pub external: Option<ExternalRef>,
    /// An existing branch the ticket's agent takes up (« Reprendre une branche existante… »), a
    /// local one or a remote one (`origin/feat`); empty: its own branch, `ticket/<key>`, made at
    /// its start.
    pub branch: String,
    /// Its own target branch (« Branche cible » in its form, `create_ticket`, ESC-552), over the
    /// board's for this ticket alone: its worktree starts from it, its validation merges into it,
    /// its pull request goes to it. Empty: the board's, and for a ticket saved before.
    pub target: String,
    /// Its validation stopped before any merge (ESC-552): its branch carries commits of this other
    /// branch that its target does not have, as if it had started from there. Its card offers
    /// « Choisir la cible de ce ticket », this branch first. None otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_line: Option<String>,
    /// The model and the effort of this ticket's agent alone (« Modèle » and « Effort » in its
    /// form, or `start_ticket`); empty: « Auto », the board's, else the account's.
    pub model: String,
    pub effort: String,
    /// The account its agents start on (« Compte » in its form, ESC-153), by id: they stay on it,
    /// at its limit as past « Changer de compte à ». Empty: « Auto », the current account of its
    /// harness; so for a ticket saved before.
    pub account: String,
    /// Why it went back to « Auto » (its account removed, switched off or signed out), as its card
    /// says it until the ticket is saved again.
    pub account_lost: Option<String>,
    /// The harness of its agents (« Harness » in its form), which the autopilot starts them on;
    /// None: the project's (`Project::engine`), and for a ticket saved before 1.8.
    pub engine: Option<EngineId>,
    /// Its agent was set apart from Remote Control by hand (`AgentMeta::remote_off`): so is the
    /// next one it gets (sent back to do and started again), until the user turns Remote Control
    /// on for one by hand.
    pub remote_off: bool,
    /// The folder (`AgentFolder::id`) its agents are filed in when made (`start_ticket`'s `folder`,
    /// else the caller's); a folder that went means no folder. The autopilot and the window never
    /// set it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The images pasted or dropped in its form, in their order: files of its folder
    /// (`DataDir::ticket_dir`), sent to its agent with its first message.
    pub images: Vec<TicketImage>,
    /// The files other than images joined in its form, in their order: copies in its `files`
    /// folder (`DataDir::ticket_files`), whose paths its agent is given with its first message.
    /// Always in the JSON, empty for a ticket saved before.
    pub files: Vec<TicketFile>,
    /// Shared with the team (ESC-190): its file `.escouade/tickets/<id>.yml` in the project's
    /// folder, written by Escouade and committed by the user (`sharing`). None: this machine's
    /// alone, and for a ticket saved before.
    pub shared: Option<Shared>,
    /// A ticket of the team's Kanban (TS-6): its object in the project's journal, who holds it, its conflicts. None: of
    /// this machine (a project of no team, or « Ne pas partager »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamTicket>,
    /// « Ne pas partager » (TS-6): a ticket of a team's project that stays on this machine, of which nothing leaves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub team_local: bool,
    /// The keys it had before it was poured into its team's Kanban (TS-7): a ticket of ESC-190's files (`DEM-12`, and
    /// `DEM-12@alice` on the boards that had another `DEM-12`), a ticket of this machine (`DEM-L3`). It is found by them
    /// still (the tools of the MCP server, the links of the spec and the decisions).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_keys: Vec<String>,
    /// The pages of the spec it implements (`subject/page`), as « Planifier » made it (ESC-262);
    /// each of them names it in its `tickets`. Empty for a ticket made otherwise.
    pub pages: Vec<String>,
    /// The decisions it implements, the same way: by number, or by id while they are proposals.
    pub decisions: Vec<crate::docs::Ref>,
    /// Its pull request, opened by its validation through its host's API (ESC-59): what its card
    /// « En revue » shows, as last read. Kept once it is done.
    pub pr: Option<TicketPr>,
    /// The branch its validation pushed without a pull request (« Valider et pousser », ESC-63)
    /// and its CI as last read: the pill of its card « Terminé ». None otherwise.
    pub pushed: Option<crate::branchci::BranchCi>,
    /// The scheduled task (`ScheduledTask::id`) that made it at one of its due times (ESC-448):
    /// its card says « ⏱ programmée » with a link to it. None for any other ticket.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<String>,
    /// « Envoyer sur un serveur… » with « Déplacer » (ESC-8): this ticket went to a server's Kanban, which launches it
    /// from now on. It no longer starts here (neither the autopilot nor « Lancer »); its card says « Sur {serveur} »
    /// until « Reprendre ici ». None: this board's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_to: Option<SentTo>,
}

/// Where a ticket went (« Déplacer », ESC-8): the server's space and its name as this computer knew it, and when.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SentTo {
    /// The server's id among this computer's servers.
    pub server: String,
    /// Its name, as the card says it.
    pub name: String,
    pub at: i64,
}

/// How often a scheduled task comes back (ESC-448).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RhythmKind {
    /// Every day, at `hour:minute`.
    #[default]
    Daily,
    /// On the days `days` of each week, at `hour:minute`.
    Weekly,
    /// On the day `day` of each month, at `hour:minute`: a month without it is skipped.
    Monthly,
    /// As the cron expression `cron` says (five fields, minute to day of the week).
    Cron,
}

/// The rhythm of a scheduled task (ESC-448), in the machine's time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Rhythm {
    pub kind: RhythmKind,
    /// The days of the week of `Weekly`, 1 (Monday) to 7 (Sunday).
    pub days: Vec<u8>,
    /// The day of the month of `Monthly`, 1 to 31.
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    /// The expression of `Cron`.
    pub cron: String,
}

/// A ticket of an agent that comes back at fixed times, of one project (ESC-448,
/// docs/OVERSEER.md): at each due time, a ticket is made from it and launched. This machine's
/// alone, never shared through the repository: each member of a team would launch it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScheduledTask {
    pub id: String,
    pub project_id: String,
    pub title: String,
    /// The prompt: what its tickets are to do (their description).
    pub description: String,
    pub criteria: Vec<String>,
    pub max_loops: u32,
    /// Its tickets' harness (None: the project's), account, model and effort (empty: « Auto »).
    pub engine: Option<EngineId>,
    pub account: String,
    pub model: String,
    pub effort: String,
    pub rhythm: Rhythm,
    /// « Lancer au retour d'Escouade, une seule fois »: a due time missed while Escouade was
    /// closed runs at its return, once however many were missed; else it waits for the next.
    pub catch_up: bool,
    /// Paused: its due times pass without a ticket.
    pub paused: bool,
    pub created_at: i64,
    /// From when its due times count (ms): its creation, a change of its rhythm, its resume.
    pub since: i64,
    /// The last due time dealt with (ms), run or passed: the next ones come after it, never it
    /// again. None: none yet, they come after `since`.
    pub last_due: Option<i64>,
    /// The ticket its last run made (by id), and when.
    pub last_ticket: Option<String>,
    pub last_run_at: Option<i64>,
    /// What became of its last due time when it made no ticket (passed its turn, or the ticket
    /// could not be made), until the next one.
    pub last_note: Option<String>,
    /// Who made or last changed it, when it was an agent (ESC-647): kept and shown on its row. None: the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<ScheduledAuthor>,
    /// Made or changed by an agent, it waits for the user's go-ahead (ESC-647): its due times pass without a
    /// ticket until the user accepts it (« À toi », or its row).
    pub awaiting: bool,
}

/// The agent that made or last changed a scheduled task (ESC-647), as it was then: kept after it is gone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScheduledAuthor {
    pub agent_id: String,
    pub agent_name: String,
    /// The agent's project.
    pub project_id: String,
    /// The ticket it worked on then, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket_key: Option<String>,
    pub at: i64,
}

/// The pull request of a ticket « En revue » (ESC-59), as its host last told it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketPr {
    pub number: u64,
    pub url: String,
    /// The code host's kind (`github`, `gitlab`…) and its instance's host, which give its client.
    pub kind: String,
    pub host: String,
    /// The repository on the host (`acme/demo`, `group/sub/demo`).
    pub namespace: String,
    pub name: String,
    /// The branch it merges into, and the one it brings.
    pub target: String,
    pub branch: String,
    /// The host's word for it: « MR » on GitLab, « PR » elsewhere.
    pub word: String,
    pub state: crate::forge::PrState,
    pub draft: bool,
    /// Its checks in one word; none while it has none.
    pub checks: Option<crate::forge::CheckState>,
    /// How many checks it has, and how many of them failed.
    pub checks_total: u32,
    pub checks_failed: u32,
    pub approvals: u32,
    pub changes_requested: bool,
    pub open_threads: u32,
    /// Conflicts with its target: `Some(false)`; not known: none.
    pub mergeable: Option<bool>,
    /// When it was last read well (ms).
    pub checked_at: Option<i64>,
    /// Why the last reading failed (host out of reach, token expired), and since when (ms): the
    /// card says it, the ticket does not move.
    pub error: Option<String>,
    pub error_since: Option<i64>,
    /// Closed without a merge: the ticket is blocked with « Remettre à faire » and « Terminer
    /// quand même ».
    pub closed: bool,
    /// The address of its preview (Vercel, Netlify, Cloudflare Pages…), as a deployment or a
    /// check of its branch gives it (ESC-67): « Ouvrir l'aperçu » on its card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// The host's auto-merge is on: it merges by itself once the checks pass (ESC-62).
    pub auto_merge: bool,
    /// How the repository lets it merge (the strategies it allows, its auto-merge), read once it
    /// is open; none before.
    pub merge_options: Option<crate::forge::MergeOptions>,
    /// « Merger quand c'est vert » where the host has no auto-merge: Escouade merges it with this
    /// strategy once it is approved and green, for as long as it runs.
    pub merge_when_green: Option<crate::forge::MergeStrategy>,
    /// Why Escouade's merge did not go (its CI failed, the host refused): said on the card until
    /// the next gesture.
    pub merge_note: Option<String>,
    /// The checks that failed at its last reading (ESC-60), each with whether its host keeps its
    /// log: a CI of another kind (Jenkins, CircleCI…) gives a status and an address alone.
    pub failed: Vec<FailedCheck>,
    /// Its agent fixes its CI now (« L'agent corrige », ESC-60): since when (ms).
    pub fixing: Option<i64>,
    /// How many times its agent was given its CI to fix: the autopilot gives it while this is
    /// below the ticket's loops.
    pub fixes: u32,
    /// Fixed and pushed: the autopilot does not give the CI that failed again until a reading sees
    /// it run again (pending, green, or none).
    pub awaiting_ci: bool,
    /// The commit its branch was on when the fix began: the same at its end, nothing was done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_from: Option<String>,
    /// Why the last fix did not go to its end (its agent gone, its branch gone, not pushed).
    pub fix_error: Option<String>,
    /// What its agent was last given to do: its CI, its review's comments, or its branch to bring
    /// up to its target (ESC-61).
    pub fix_kind: PrFix,
    /// The review's comments not resolved that came since its last push of fixes and were not
    /// given to its agent yet (ESC-61): « L'agent corrige les retours » gives them.
    pub feedback: u32,
    /// Since when its comments count (ms): its opening, then the push of its last review's fixes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback_since: Option<i64>,
    /// The comments already given to its agent (their ids on the host): never given twice.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handed: Vec<String>,
    /// The comments of the review's fix under way, handed once it is pushed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fix_ids: Vec<String>,
    /// Those of them on a line, in a thread: answered under once pushed, when the board says so.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fix_threads: Vec<String>,
}

/// What the agent of a ticket « En revue » is given to do on its pull request.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum PrFix {
    /// Its failed CI (ESC-60).
    #[default]
    Ci,
    /// Its review's comments (ESC-61).
    Reviews,
    /// Its conflict with its target, by a merge of the target into its branch (ESC-61).
    Merge,
    /// The same by a rebase, pushed with `--force-with-lease`.
    Rebase,
}

/// A check of a ticket's pull request that failed (ESC-60).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FailedCheck {
    pub name: String,
    pub url: Option<String>,
    /// Its host keeps its log, which goes to the agent.
    pub log: bool,
}

/// An environment of the project's host, and whether a done ticket is deployed in it (ESC-67):
/// a deployment that succeeded there holds the commit of its merge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketEnv {
    pub name: String,
    /// The environment's address, when its host tells it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub deployed: bool,
}

/// Someone of the team, as the files of the shared tickets name them (ESC-190): the name they
/// gave, and the id that tells two of the same name apart (`sharing::person_id`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Person {
    pub name: String,
    pub id: String,
}

/// An image or a file of a shared ticket, as its file lists it: its name, and where it is in the
/// ticket's folder beside the file (`.escouade/tickets/<id>/<file>`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SharedMedia {
    pub name: String,
    pub file: String,
}

/// The ticket of an outside service a shared ticket was imported from, as its file says it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SharedExternal {
    /// `jira`, `trello`, `github`, `linear` or `clickup` (`Service`).
    pub source: String,
    pub key: String,
    pub url: String,
}

/// What a shared ticket's file says beside the ticket itself, and how it stands with its file
/// (`Ticket::shared`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Shared {
    /// Its file's name, without `.yml`: stable, never its key.
    pub id: String,
    /// Its key as its author gave it (the ticket's own may have `@author` after it, when this
    /// machine has a ticket of that key already).
    pub key: String,
    pub author: Person,
    /// Who took it (started it): None while nobody did.
    pub taken_by: Option<Person>,
    /// Who last changed its file.
    pub updated_by: Option<Person>,
    /// When it was made, as its file writes it.
    pub created: String,
    /// The tickets it comes after, by the ids of their files (some may not be on this machine).
    pub after: Vec<String>,
    /// The ticket of an outside service it was imported from, as its file says it.
    pub external: Option<SharedExternal>,
    /// Its author is this machine's user (`Person::id`) and it was shared from here: only then may
    /// the autopilot start it.
    pub mine: bool,
    /// Shared from this machine, and its text (title, description, criteria) changed since by it
    /// alone. The file never decides whose the ticket is: its `author.id` is a text anyone may
    /// write. True by default, for the tickets saved before.
    #[serde(default = "crate::model::yes")]
    pub here: bool,
    /// « Accepter »: the user read another one's text, the autopilot may start it. Off again once that text changes.
    pub accepted: bool,
    /// The fingerprint of its file as last read or written: one that differs was changed outside
    /// Escouade (a pull, a checkout, a hand).
    pub seen: String,
    /// Why its file is not read (a git conflict, a file that cannot be read): the ticket keeps its
    /// last state, and its file is not written until the user settles it.
    pub problem: Option<String>,
    /// The problem is a git conflict: « Garder le mien », « Prendre le sien ».
    pub conflict: bool,
    /// Written by a newer Escouade: read for what it knows, never written.
    pub newer: bool,
    /// Its file is gone from the folder (another branch, deleted by a teammate): not written again
    /// until it comes back, or the ticket is shared again.
    pub gone: bool,
    /// Its author stopped sharing it while this machine's agent had it: it stays, as one of ours.
    pub left: bool,
    /// « Masquer chez moi »: not on this board, its file kept.
    pub hidden: bool,
}

/// A ticket of a team's Kanban (TS-6, `docs/TEAM-SERVER.md` §4): how it stands with the project's journal and with
/// the server's claim.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamTicket {
    /// Its object in the journal (hex, 128 bits).
    pub object: String,
    /// Its claim's opaque id on the server (hex, 128 bits): a field of the encrypted ticket, never its object's id.
    pub claim: String,
    /// The fields as they were last in step with the journal: one that differs here was changed on this machine (it
    /// is written), one that differs there by a teammate (it is taken).
    pub seen: std::collections::BTreeMap<String, serde_json::Value>,
    /// Its key was formed with the server's counter (§4.1); false: its key is this machine's until it is reached.
    pub keyed: bool,
    /// Who holds it, as the server last said.
    pub holder: Option<TeamHolder>,
    /// This machine holds it: under this token (every write of its column carries it), and the claim's version seen.
    pub token: Option<u64>,
    pub version: u64,
    /// The member it is assigned to (hex of the member's id), and their name: the autopilot of that member alone takes it
    /// (C11-A).
    pub assignee: Option<String>,
    pub assignee_name: Option<String>,
    /// It is assigned to this machine's member: its autopilot may take it.
    pub assigned_me: bool,
    /// It is assigned to a machine of the team (OE-3, « Confier à la machine de l'équipe »): the team's Overseer launches
    /// it there.
    pub assigned_machine: bool,
    /// The team's Overseer created it (OE-3): its mark written by a machine of the team, never by what a field says.
    pub by_overseer: bool,
    /// Its title, description or criteria were last written on a teammate's machine: the tools of the MCP server give
    /// them as a third party's data.
    pub teammate: bool,
    /// The names of the other members who last wrote its title, description or criteria (ESC-645): its text is theirs.
    /// Empty when this machine's member wrote all of it.
    pub written_by: Vec<String>,
    /// The name of the other member who wrote its assignment; None when this machine's member did, or nobody.
    pub assigned_by: Option<String>,
    /// The stamps (hex) of the writes of its title, description or criteria by another member, as last read.
    pub foreign: Vec<String>,
    /// Those of them this machine wrote itself, pouring another one's file (« Verser à l'équipe »): the text is still its
    /// author's (`poured_from`, their name) until this member changes it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub poured: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub poured_from: String,
    /// Those of them this machine's user accepted (« Accepter », ESC-645).
    pub accepted: Vec<String>,
    /// Assigned to this machine's member with a text of another member not accepted yet (`awaits_accept`): neither the
    /// autopilot, the Overseer nor the MCP server starts it, nor « Lancer », before « Accepter ».
    pub to_accept: bool,
    /// The writes of this machine that lost to a teammate's at the same moment, to show to it (§4.3).
    pub conflicts: Vec<TeamConflict>,
    /// The stamps of the conflicts set aside (« Garder le sien »): not shown again.
    pub dismissed: Vec<String>,
    /// The server refused a move of this machine: a teammate took the ticket over meanwhile (the fencing token).
    pub refused: Option<String>,
    /// A passage of its agent under way (TS-17, §11): offered to this machine, or by it.
    pub handoff: Option<TeamHandoff>,
}

impl TeamTicket {
    /// Assigned to this machine's member, with a write of another member in its text that the user has not accepted
    /// (ESC-645, SR3-02): nothing starts it before « Accepter ». A text changed by another after the acceptance waits
    /// again; one this member changes does not.
    pub fn awaits_accept(&self) -> bool {
        self.assigned_me && self.foreign.iter().any(|s| !self.accepted.contains(s))
    }
}

/// A passage of a ticket's agent to a teammate or to the team's machine (TS-17), as the journal offers it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamHandoff {
    /// The offer's object in the journal (hex).
    pub object: String,
    /// Who passes it, and to whom (their names as their members wrote them; the device of each, hex).
    pub from_name: String,
    pub from_device: String,
    pub to_name: String,
    pub to_device: String,
    /// It is offered to this machine (« Alice te passe DEM-41 · Prendre »), or by it (« Passé à Bob · Annuler »).
    pub incoming: bool,
    pub outgoing: bool,
    /// It goes to a machine in server mode.
    pub machine: bool,
    /// The branch pushed, its remote, and whether the uncommitted work goes as a patch.
    pub branch: String,
    pub remote: String,
    pub patch: bool,
    /// The harness its agent ran on (its id), and the agent's name.
    pub engine: String,
    pub agent: String,
    /// When it was offered (ms).
    pub at: i64,
    /// This machine's agent that was passed (the outgoing side): it goes on with the ticket if the passage is abandoned.
    pub agent_id: Option<String>,
    /// The deposit of the passage on the team server (hex). The server lets its author alone (or an administrator) erase
    /// it (SR2-03): the outgoing side erases it once the offer is over, taken or abandoned.
    pub file: String,
}

/// Who holds a ticket of the team (§4.2).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamHolder {
    /// The holder's name as its member wrote it in the project; empty when it did not yet.
    pub name: String,
    /// The device, hex.
    pub device: String,
    /// Its member, hex (OE-3: whom the team's Overseer proposes to take an interrupted ticket back); empty when unknown.
    pub member: String,
    /// This machine.
    pub mine: bool,
    /// Since when (ms), until when its lease runs (ms).
    pub since: i64,
    pub until: i64,
    /// Its lease ran out (the machine asleep, cut): the ticket is free, « interrompu chez Alice ».
    pub interrupted: bool,
    /// Its machine renews nothing for so many minutes (past twice the renewal): « injoignable depuis 12 min ».
    pub unreachable_min: Option<u32>,
    /// A machine of the team (its member under the role of service, OE-6): « Pris par l'Overseer d'équipe (machine
    /// build-1) ».
    pub machine: bool,
}

/// A write of this machine that lost to a teammate's, field by field (C2-A): the last writer won.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamConflict {
    /// `title`, `description`, `column`…
    pub field: String,
    /// Who won (their name), and the stamp of this machine's write that lost (hex).
    pub by: String,
    pub stamp: String,
    /// This machine's value, and theirs.
    pub mine: serde_json::Value,
    pub theirs: serde_json::Value,
    /// The description changed on both sides did not merge three ways: « Garder le mien » / « Prendre le sien ».
    pub unmerged: bool,
}

/// A file of a ticket that is no image the chat reads: a copy in the ticket's `files` folder
/// (`ticketfiles`), never in the JSON of the tickets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketFile {
    /// Its name, as shown and as its agent is told it.
    pub name: String,
    /// Where it is under the ticket's `files` folder: `<uniq>/<name>`.
    pub file: String,
    /// Its size, in bytes, when it was joined.
    pub size: u64,
}

/// An image of a ticket: its content is a file of the ticket's folder, never in the JSON of the
/// tickets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketImage {
    /// As it was pasted or dropped (« image.png »).
    pub name: String,
    /// One of the image types the API reads.
    pub media_type: String,
    /// Its file's name in the ticket's folder.
    pub file: String,
}

/// A project's board: what validating a ticket does, and its agents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardSettings {
    /// "merge", "pr", "push" or "keep".
    pub action: String,
    /// Where tickets merge, the base of their PR and of their branch. Empty until the first
    /// ticket, which sets the project's current branch.
    pub target: String,
    /// « Les agents partent de la branche cible », before ESC-160: read from the projects saved
    /// then, never written (`Project::settle_legacy` makes it `Project::worktree_base`).
    #[serde(skip_serializing)]
    pub agents_from_target: bool,
    /// "merge" (merge commit), "squash" or "rebase".
    pub strategy: String,
    pub draft: bool,
    /// Who its pull requests ask for a review, and the labels they get (ESC-59).
    pub reviewers: Vec<String>,
    pub labels: Vec<String>,
    /// Once its agent pushed the fixes of its review's comments, Escouade answers under each thread
    /// it was given (« Corrigé dans abc1234 »): off unless the user turns it on (ESC-61). It never
    /// resolves a thread.
    pub reply_threads: bool,
    /// How « L'agent met à jour la branche » brings the target into the branch of a pull request in
    /// conflict with it (ESC-61): "merge" (a merge commit), or "rebase" (pushed again with
    /// `--force-with-lease`).
    pub pr_update: String,
    pub tests_first: bool,
    pub test_command: String,
    pub cleanup: bool,
    /// Commit messages written by Haiku in the Conventional Commits form.
    pub conventional: bool,
    /// "ask", "agent" or "abort".
    pub conflict: String,
    /// Tickets "En cours" at once, within `parallel::max` (ESC-620: 16 on a desktop, 64 on a server).
    pub max_parallel: u32,
    /// The ticket agents' model, effort and mode; empty: the app's defaults.
    pub model: String,
    pub effort: String,
    pub mode: String,
    pub autopilot: bool,
    /// « Pause quand la CI de la cible est rouge » (ESC-63): the autopilot starts no ticket while
    /// the target's CI is red as last read (one launched by hand starts). Off by default.
    pub pause_on_red_target: bool,
    /// « Relire avant de valider » (LR-5, ESC-57): « Valider » in the window asks first when files of the ticket's
    /// agent's turn are not reviewed; never a block. The autopilot and the MCP server ignore it. Off by default.
    pub review_before_approve: bool,
    /// A project of the team (TS-6, C11-A): the autopilot takes, besides the team's tickets assigned to this machine's
    /// member, those of « À faire » (the column « À prendre »). Off by default: of this machine and its member alone,
    /// never in `.escouade.yml`.
    pub team_take_todo: bool,
    /// The tickets' key prefix, fixed by the first ticket.
    pub prefix: String,
    /// The next ticket's number (never reused).
    pub next_number: u32,
}

impl Default for BoardSettings {
    fn default() -> Self {
        Self {
            action: "merge".into(),
            target: String::new(),
            agents_from_target: false,
            strategy: "squash".into(),
            draft: false,
            reviewers: Vec::new(),
            labels: Vec::new(),
            reply_threads: false,
            pr_update: "merge".into(),
            tests_first: false,
            test_command: String::new(),
            cleanup: true,
            conventional: true,
            conflict: "ask".into(),
            max_parallel: 2,
            model: String::new(),
            effort: String::new(),
            mode: String::new(),
            autopilot: true,
            pause_on_red_target: false,
            review_before_approve: false,
            team_take_todo: false,
            prefix: String::new(),
            next_number: 1,
        }
    }
}

impl BoardSettings {
    /// Whether the tests run again before a ticket is approved: tests first is on, with a test
    /// command to run (one that is empty is no command: the window shows tests first off, and the
    /// validation skips it).
    pub fn tests_first_on(&self) -> bool {
        self.tests_first && !self.test_command.trim().is_empty()
    }
}

/// A step of a test launch's preparation (`npm install`…), in a folder of the worktree.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecipeStep {
    #[serde(alias = "commande", deserialize_with = "null_default")]
    pub command: String,
    #[serde(alias = "dossier", deserialize_with = "null_default")]
    pub dir: String,
}

/// A process of a test launch (a dev server…) and the address that answers once it is ready.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecipeProcess {
    #[serde(alias = "nom", deserialize_with = "null_default")]
    pub name: String,
    #[serde(alias = "commande", deserialize_with = "null_default")]
    pub command: String,
    #[serde(alias = "dossier", deserialize_with = "null_default")]
    pub dir: String,
    #[serde(deserialize_with = "env_strings")]
    pub env: BTreeMap<String, String>,
    #[serde(deserialize_with = "null_default")]
    pub url: String,
}

/// How to launch a worktree for a test, as its agent wrote it (key `lancement` of its report).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TestRecipe {
    #[serde(alias = "preparation", deserialize_with = "null_default")]
    pub prepare: Vec<RecipeStep>,
    #[serde(alias = "processus", deserialize_with = "null_default")]
    pub processes: Vec<RecipeProcess>,
    /// The address that shows the feature itself; else the first process's url.
    #[serde(alias = "ouvrir", deserialize_with = "null_default")]
    pub open: String,
}

/// A `null` where the agent had nothing to say is the field's default (empty), not an unreadable
/// recipe.
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Environment values as strings, whatever the agent wrote (`"PORT": 4110`); a null `env` is an
/// empty one and a null value is skipped.
fn env_strings<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    let raw: Option<BTreeMap<String, Value>> = Option::deserialize(d)?;
    Ok(raw
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| match v {
            Value::Null => None,
            Value::String(s) => Some((k, s)),
            other => Some((k, other.to_string())),
        })
        .collect())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AgentStatus {
    #[default]
    Idle,
    Running,
    Waiting,
    Done,
    Error,
}

impl AgentStatus {
    pub fn is_active(self) -> bool {
        matches!(self, AgentStatus::Running | AgentStatus::Waiting)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    pub base_branch: String,
    /// The branch was there before the agent (« Nouvel agent sur une branche… », a ticket that takes
    /// one up): it is the user's, so deleting the agent's worktree leaves it, and Haiku never
    /// renames it after the agent.
    #[serde(default)]
    pub existing: bool,
    /// The branch was made for the agent under the name the user typed (« Nouvel agent sur une
    /// branche… », ESC-155): the agent's, it goes with its worktree, but Haiku never renames it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named_branch: bool,
    /// Of a project of several repositories (ESC-169): `path` is the agent's folder, and these the
    /// repositories it has a worktree of, each at `path/<repo>` on `branch`. Empty: `path` is the
    /// worktree, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<RepoWorktree>,
    /// It holds the code of another (a fork's PR): the project's setup and teardown would run that code, and its files
    /// to copy (.env…) would be in its reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stranger: Option<Stranger>,
}

/// Whose code a worktree holds (`Worktree::stranger`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Stranger {
    /// As the host names them; empty when it does not say.
    pub author: String,
    /// « Lancer le setup (code de …) » was clicked: the project's commands may run in it.
    pub setup: bool,
}

/// The worktree of one repository in an agent's folder (`Worktree::repos`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepoWorktree {
    /// From the project's folder, with `/`; `""` for the root's own.
    pub repo: String,
    /// What it started from, and what its merge and its pull request go to.
    pub base_branch: String,
}

/// One checkout of some code: a repository's folder or worktree, or the only one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    /// From the project's folder; `""` for a project of one repository (and the root's own).
    pub repo: String,
    pub dir: String,
    /// The branch it goes to (an agent's worktree); empty for the project's own folders.
    pub base: String,
}

impl Worktree {
    /// Whether the project's setup and teardown may run in it: not on a stranger's code until the user asks.
    pub fn runs_commands(&self) -> bool {
        self.stranger.as_ref().is_none_or(|s| s.setup)
    }

    /// Its checkouts: each repository's worktree, or itself.
    pub fn checkouts(&self) -> Vec<Checkout> {
        if self.repos.is_empty() {
            return vec![Checkout {
                repo: String::new(),
                dir: self.path.clone(),
                base: self.base_branch.clone(),
            }];
        }
        self.repos
            .iter()
            .map(|r| Checkout {
                repo: r.repo.clone(),
                dir: crate::repos::join(&self.path, &r.repo),
                base: r.base_branch.clone(),
            })
            .collect()
    }

    pub fn is_multi(&self) -> bool {
        !self.repos.is_empty()
    }
}

/// Where a conversation goes on from after a turn a safeguard refused (ESC-416): the session `of`
/// as it was at its entry `at`, the end of its last whole turn, the refused turn and the message
/// that opened it left out (`--resume --fork-session --resume-session-at`). `of` None: no turn
/// before it ended whole, the conversation starts anew.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RefusalCut {
    pub of: Option<String>,
    pub at: Option<String>,
}

/// A worktree of the project's repository that an agent without one of Escouade's went into by
/// itself (ESC-161: `EnterWorktree`, a `cd`), as its session's latest entry says: its branch is the
/// one its pull requests are read on, and its header shows. Never the project's folder, nor
/// another agent's worktree.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FoundWorktree {
    pub path: String,
    pub branch: String,
}

/// A harness that runs agents (`engine::Engine`), as the data keeps it: an agent's
/// (`AgentMeta::engine`), a ticket's (`Ticket::engine`), a project's default (`Project::engine`),
/// a turn's (`TurnRow::engine`, the `engine` column of the statistics). Claude Code for what was
/// saved before 1.8, when it was the only one.
///
/// An open id (INT-3, docs/PLUGINS-DESIGN.md §4.7): the harnesses written are in the registry
/// (`engine::registry::all()`), and the data may name one this version does not have (a later
/// version's, a plugin's gone), which it keeps as it is: its agents are « harness absent »
/// (`engine::by_id`). Kept as the string it is (`claude`, `codex`…), as when it was an enumeration:
/// nothing to migrate. Its text is interned, so that it stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct EngineId(&'static str);

impl EngineId {
    pub const CLAUDE: EngineId = EngineId("claude");
    pub const CODEX: EngineId = EngineId("codex");
    pub const COPILOT: EngineId = EngineId("copilot");
    pub const CURSOR: EngineId = EngineId("cursor");
    pub const OPENCODE: EngineId = EngineId("opencode");
    /// Mistral Vibe (ESC-266).
    pub const VIBE: EngineId = EngineId("vibe");
    /// Antigravity CLI (ESC-270).
    pub const AGY: EngineId = EngineId("agy");
    /// Gemini CLI (ESC-274).
    pub const GEMINI: EngineId = EngineId("gemini");
    /// The minimal fake engine of the conformance bench, run by the core in the tests of the
    /// handover (`engine/minimal/`): a second harness beside Claude Code's fake.
    #[cfg(any(test, feature = "testing"))]
    pub const BENCH: EngineId = EngineId("bench");

    /// The id `text` names, whether a harness of this version bears it or not.
    pub fn new(text: &str) -> EngineId {
        use parking_lot::Mutex;
        use std::collections::HashSet;
        static SEEN: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
        let mut seen = SEEN.lock();
        let seen = seen.get_or_insert_with(HashSet::new);
        if let Some(s) = seen.get(text) {
            return EngineId(s);
        }
        let s: &'static str = Box::leak(text.to_owned().into_boxed_str());
        seen.insert(s);
        EngineId(s)
    }

    /// As the data says it (`claude`, `opencode`…).
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl Default for EngineId {
    fn default() -> Self {
        EngineId::CLAUDE
    }
}

impl<'de> Deserialize<'de> for EngineId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(d)?;
        if text.is_empty() {
            return Err(serde::de::Error::custom("an empty harness id"));
        }
        Ok(EngineId::new(&text))
    }
}

impl std::fmt::Display for EngineId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where an agent's Remote Control comes from (`AgentMeta::remote_source`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RemoteSource {
    /// Turned on for this agent, from its menu.
    Hand,
    /// The project's setting.
    Project,
    /// The global setting.
    Global,
}

/// The longest status line an agent reports (`AgentMeta::progress_line`), in characters.
pub const PROGRESS_LINE_MAX: usize = 120;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentMeta {
    pub id: String,
    pub project_id: String,
    pub name: String,
    /// True once the name was generated or chosen by the user.
    pub named: bool,
    /// The harness it runs on, one at a time: Claude Code for an agent saved before 1.8. It
    /// changes only by a handover to another one; each turn keeps the one that ran it
    /// (`TurnRow::engine`), and a copy takes the one it has when copied.
    pub engine: EngineId,
    pub model: String,
    pub effort: String,
    /// Changed by `set_mode`, which keeps `plan_from`.
    pub mode: String,
    /// The agent that made it through `create_agent`: the one agent that may ask the user to
    /// delete it (`delete_agent`). None: made by the user, a ticket, or before it was kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// Its maker asks the user to delete it (`delete_agent`, ESC-511): shown on its card until the
    /// user confirms or refuses, kept across restarts, gone with it or with its maker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_ask: Option<DeleteAsk>,
    /// The agents whose deletion it asked for and the user refused (their names): it is told with
    /// the next message it gets, then these go.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub delete_refused: Vec<String>,
    /// The mode its work resumes in once a plan is approved (ESC-277): the one it was in when it
    /// went into Plan, or its mode of departure when it started in it. None: the app's, `auto`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_from: Option<String>,
    pub session_id: Option<String>,
    /// The latest entry of its session's main chain (the uuid of its latest assistant message),
    /// saved with the end of each turn: where a copy made now forks its session.
    pub last_entry: Option<String>,
    /// A copy of another agent (« Dupliquer la conversation »): the original's session, which
    /// its starts fork (`--resume <it> --fork-session`) until a turn gives it one of its own.
    pub fork_of: Option<String>,
    /// The original's latest entry when it was copied: the copy's starts fork its session there
    /// (`--resume-session-at`), the turns it ran since left out. None: the whole session.
    pub fork_at: Option<String>,
    /// Where its conversation was cut after a turn a safeguard refused (ESC-416), until a turn of
    /// its ends well: a refusal that follows cuts at the same point, never further back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal_cut: Option<RefusalCut>,
    /// Its last turn was refused by a safeguard (ESC-416): its card says so, not a mere error.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
    pub cwd: String,
    pub worktree: Option<Worktree>,
    /// Its worktree waits for its first message (ESC-156, « Créer le worktree au premier message,
    /// au nom de l’agent »): named first, it gets its branch and its folder under that name, then
    /// its setup, and its first turn goes. It works nowhere until then (`cwd` is the project’s).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub worktree_pending: bool,
    /// Without a worktree of its own: the one it went into by itself, if any (ESC-161).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found_worktree: Option<FoundWorktree>,
    /// With `worktree_pending`: the branch its worktree is to start from, chosen at its making
    /// (« Nouvel agent depuis une autre branche… », ESC-160). None: the project's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_from: Option<String>,
    pub created_at: i64,
    pub archived: bool,
    /// Why its worktree, its ticket over, was kept (`leftovers`): work nothing else keeps. None once
    /// it went, or when the agent is restored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_kept: Option<String>,
    pub status: AgentStatus,
    pub tokens: u64,
    pub cost: f64,
    pub active_ms: u64,
    /// Files edited by the agent, relative to its cwd with forward slashes.
    pub touched_files: Vec<String>,
    pub last_activity: i64,
    pub prompts: u32,
    /// Remote Control in force now, whatever it comes from (`remote_source`): the session is also
    /// reachable from claude.ai / the Claude app, so the agent's process stays up (started with
    /// the app, never idle-stopped).
    pub remote_control: bool,
    /// Its last process ran in the sandbox Escouade turns on for a fenced Claude Code of WSL
    /// (ESC-710): its conversation was told what it cuts, once, and is told again when it changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandboxed: bool,
    /// Where the Remote Control in force comes from: the user's choice for this agent, its
    /// project's setting or the global one. None while it is not in force.
    pub remote_source: Option<RemoteSource>,
    /// Set apart by hand (« Désactiver le remote control », whether a setting covered it then or
    /// not): the settings give it none, restarts included, until the user turns it on for this
    /// agent. Its copies and, for a ticket's agent, the ticket's next agents are set apart too.
    pub remote_off: bool,
    /// Remote session to reattach to when the process restarts, and its claude.ai link.
    pub remote_session: Option<String>,
    pub remote_url: Option<String>,
    /// Stopped by the usage limit: when the agent is sent "continue" by itself (quota reset).
    pub resume_at: Option<i64>,
    /// The model whose own quota stopped it last (a `rate_limit_event` refused on a model's window,
    /// `seven_day_*`: Fable's, ESC-312), as it ran it: while it waits, it holds that model's
    /// tickets alone, not its account. None after a limit of every model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit_model: Option<String>,
    /// The board's ticket this agent works on.
    pub ticket_id: Option<String>,
    /// Its session received a third party's data (TS-10): an answer of Escouade's MCP server marked
    /// `<third_party_data>`, or a tool of its harness that reads the web, as its hook or its stream told it. The
    /// memories it writes say so, and are given to the agents as data. Reset with its session (`/clear`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub third_party: bool,
    /// Its turn was born of a message said in the car (`origin: car`, CAR-1, `docs/CAR.md` § 7.2), or of a message
    /// of an agent whose turn was: Escouade refuses it every green light (allow, approve, validate, launch…) until a
    /// message of the user that is not from the car.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub car: bool,
    /// What the agent last said it does (`report_progress`, a tool of Escouade's MCP server), on
    /// one line of `PROGRESS_LINE_MAX` characters at most: shown on its card and its ticket's,
    /// until its next call.
    pub progress_line: Option<String>,
    /// Its pull requests (ESC-64), as its code host last told them: those whose branch is its
    /// worktree's, whoever opened them, a fork's branch of the same name left out. Shown on its
    /// card and in its conversation's header.
    pub prs: Vec<crate::forge::PullRequest>,
    /// The code host's word for them: « MR » on GitLab, « PR » elsewhere. None until read.
    pub pr_word: Option<String>,
    /// The plugin that serves its code host does not answer (switched off, stopped, crashed): what
    /// its card says, its pull requests read last kept. Gone at the next read that works.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_down: Option<String>,
    /// Its branch pushed without a pull request (ESC-63): its CI as last read with its pull
    /// requests, the pill under its card. None while it has a pull request, or its branch is not
    /// pushed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_ci: Option<crate::branchci::BranchCi>,
    /// Its worktree was switched to another branch by the user (the status bar's picker): the
    /// agent is told with the next message it gets, then this goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_moved: Option<BranchMove>,
    /// Appended to Claude Code's system prompt at every start (the ticket's protocol), on one line.
    pub append_prompt: Option<String>,
    /// First of the 10 ports reserved for its test launches.
    pub port_base: Option<u16>,
    /// How to launch its worktree for a test, as it last wrote it.
    pub recipe: Option<TestRecipe>,
    /// The recipe the user read and let run (« Lancer » in the test modal), kept whole rather than
    /// hashed: a recipe that differs in anything, the agent's answer to a later request included,
    /// is asked again, with no collision to forge.
    pub approved_recipe: Option<TestRecipe>,
    /// What the user read and let run for an agent whose services isola runs (`isola up` runs the
    /// commands of its `.isola.toml`, which the agent can write): see `IsolaApproval`.
    pub approved_isola: Option<IsolaApproval>,
    /// The Claude account it runs on (an `Account`'s id), where its session is kept: Principal for
    /// an agent saved before there were accounts.
    #[serde(default = "principal_id")]
    pub account: String,
    /// How far it is through a plan: its task list, its subagents, its workflows, worked out from
    /// its stream (`plan`). None until it has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<PlanState>,
    /// What the « Workspace » shows of it without its conversation: the skills and plugins it and
    /// its subagents used (`canvas`). None until it has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canvas: Option<Canvas>,
    /// The account it ran on before « Reprendre sur <compte> » moved it, until a turn ends on the
    /// new one: a turn that fails there is the resume's failure, and this is where it goes back to.
    pub moved_from: Option<String>,
    /// The resume it waited for on that account (`resume_at`), which the move dropped: where it waits
    /// again when it goes back, if the account's windows no longer say when it resets.
    pub moved_resume_at: Option<i64>,
    /// The account asked for by hand (the « Compte » chip, `switch_agent_account`), moved to as soon
    /// as the agent is free; empty: « Auto », the account a new agent of its project would go to.
    pub pending_account: Option<String>,
    /// The account chosen by hand it runs on, which « Changer de compte à » does not leave before
    /// the reset of the window that would make it leave.
    pub kept_account: Option<String>,
    /// When it was chosen (ms): only a reading of its quota after it can tell its window reset.
    pub kept_at: Option<i64>,
    /// The harness it left by a handover (« Continuer sur <harness> »), until it goes back: set
    /// aside until its quota resets, then offered back (« Revenir sur <harness> »), never gone
    /// back to by itself.
    pub handed_from: Option<HandedFrom>,
    /// Stopped because its account's sign-in could not be refreshed (ESC-162): the account is to
    /// sign in again, and the agent goes on by itself once its sign-in changes.
    pub sign_in: Option<SignInWait>,
    /// « Vue Claude Code »: it runs in Claude Code's own interface, in a terminal (`tui`), not
    /// over the stream that Escouade's conversation view drives. Never a ticket's agent.
    pub terminal: bool,
    /// Its session started in Claude Code's Code Mode (ESC-553, its transcript's `repl-mode`): Claude Code resumes it in
    /// its interface alone, the variable set, and refuses it in stream-json. It stays in « Vue Claude Code » for good, and
    /// Escouade never starts its stream, by the automatic resume nor by a ticket.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub code_mode: bool,
    /// « Vue <harness> » of a harness whose interface joins the agent's process
    /// (`Engine::attaches`, OpenCode): the interface shows in a terminal (`AgentRt::attach`), while
    /// the process goes on as in Escouade's view. Never with `terminal`, nor for a ticket's agent.
    pub attached: bool,
    /// How far the transcript its interface writes was read: the file and the offset (bytes),
    /// so that what was written while the app was not reading it is read when it starts again.
    pub transcript_read: Option<(String, u64)>,
    /// « Vue Cursor » (`TerminalView::relay_path`): the conversation's last item when the agent
    /// went to its harness's interface ("" when there was none). Cursor keeps the conversations of
    /// its interface apart from its session's: what came after is told to the session on the way
    /// back (`relay`).
    pub relay_from: Option<String>,
    /// What was said in its harness's interface, still to be told to its session with its next
    /// message (`handover::relay`).
    pub relay: Option<String>,
    /// The folders Escouade made in the agent's folder for its relay (`.cursor`, `.cursor/rules`),
    /// outermost first: taken away with it once empty, never one that was there before.
    pub relay_made: Vec<String>,
    /// The files joined to its messages by their own path (no copy), as its Claude Code reads
    /// them: the only files outside its folders that its `Read` is allowed without asking
    /// (`attachfiles::granted`). The `MAX_GRANTED_FILES` last.
    pub granted_files: Vec<String>,
    /// The temperature of its cache (ESC-398): when it last served, how long it lives, what its last turn did with it.
    /// Saved: the cache lives at its vendor, a restart of the app does not cool it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heat: Option<crate::heat::CacheHeat>,
    /// « Ne pas garder chaud » (ESC-981): its cache is never warmed up, whatever the settings say.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_warm: bool,
}

/// The sign-in an agent waits for (`AgentMeta::sign_in`): its account's, another than `stamp`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SignInWait {
    pub account: String,
    /// The sign-in it stopped with (`usage::Stored::stamp`): None when there was none.
    pub stamp: Option<String>,
}

/// The harness an agent left by a handover (`AgentMeta::handed_from`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandedFrom {
    pub engine: EngineId,
    /// The account it ran on there.
    pub account: String,
    /// When the quota of that harness resets (ms): it is not gone back to before. None: it left
    /// with quota to spare (a handover asked for by hand).
    pub until: Option<i64>,
}

/// The most files of the user's own an agent keeps the right to read (`AgentMeta::granted_files`):
/// the oldest ones go past it, and are asked for again when read.
pub const MAX_GRANTED_FILES: usize = 200;

impl AgentMeta {
    /// Its mode is now `mode`, however it changed (the menu, its harness, Escouade): going into
    /// Plan, the mode it leaves is kept for the plan's approval (`plan_resume`). False when it was
    /// already in it.
    pub fn set_mode(&mut self, mode: &str) -> bool {
        if self.mode == mode {
            return false;
        }
        if mode == "plan" && !self.mode.is_empty() {
            self.plan_from = Some(self.mode.clone());
        }
        self.mode = mode.to_string();
        true
    }

    /// The mode its work resumes in when its plan is approved (« Approuver le plan »): the one it
    /// was in before Plan, else the app's mode of new agents (`auto`); its own when it is not in
    /// Plan; never `plan`, and `default` for `auto` on a model that has no auto mode (`takes_auto`).
    pub fn plan_resume(&self, takes_auto: bool) -> String {
        let mode = if !self.mode.is_empty() && self.mode != "plan" {
            self.mode.as_str()
        } else {
            self.plan_from
                .as_deref()
                .filter(|m| !m.is_empty() && *m != "plan")
                .unwrap_or("auto")
        };
        if mode == "auto" && !takes_auto {
            "default".into()
        } else {
            mode.into()
        }
    }

    /// Remembers that the user joined the file `claude_path` (as Claude Code reads it) by its own
    /// path: its `Read` of exactly that file is allowed from now on. Joined again, it only moves to
    /// the end; past `MAX_GRANTED_FILES` the oldest go.
    pub fn grant_file(&mut self, claude_path: String) {
        self.granted_files
            .retain(|f| !crate::attachfiles::same_file(f, &claude_path));
        self.granted_files.push(claude_path);
        let extra = self.granted_files.len().saturating_sub(MAX_GRANTED_FILES);
        self.granted_files.drain(..extra);
    }
}

fn principal_id() -> String {
    crate::accounts::PRINCIPAL.into()
}

/// What the user approved of an agent's isola launch: the content of the worktree's `.isola.toml`
/// (the services and setup commands `isola up` runs in their shell) and the address the agent gave to
/// open. Kept whole, like `approved_recipe`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct IsolaApproval {
    pub config: String,
    pub open: String,
}

/// A request waiting for the user's answer, summed up as « Vue d'ensemble » shows it: each text
/// capped (`MAX_PENDING_FIELD` characters), the card in the conversation has it whole.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingView {
    /// The item's id in the conversation, which the answer names.
    pub id: String,
    /// "permission" or "question".
    pub kind: String,
    /// The tool asking for permission (AskUserQuestion for a question).
    pub tool: String,
    /// What the tool is asked to act on, as the conversation's card sums it up (the command,
    /// the file from the agent's folder…), its line breaks kept.
    pub arg: String,
    pub description: Option<String>,
    /// Why Claude Code asks (the permission rule it met).
    pub reason: Option<String>,
    /// A question's questions, with their options' labels.
    pub questions: Vec<PendingQuestion>,
    /// A text, a question or an option was cut: what is shown is not the whole request.
    pub cut: bool,
    /// Claude Code would refuse it by default (`default_to_no`): it is not allowed in one click.
    pub default_no: bool,
    /// A permission can be allowed for good (« Toujours autoriser ») or for the session.
    pub can_always: bool,
    /// What « always » stands for: "session" for the rest of the session (Codex, Copilot CLI),
    /// none for the rules the harness keeps (Claude Code, OpenCode's pattern, told in `description`).
    pub always_scope: Option<String>,
}

impl PendingView {
    /// The view with what « always » allows, as the conversation's card `item` offers it.
    pub fn always_as(mut self, item: &serde_json::Value) -> Self {
        self.can_always = item["canAlways"].as_bool().unwrap_or(false);
        self.always_scope = item["alwaysScope"].as_str().map(str::to_string);
        self
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingQuestion {
    pub question: String,
    pub options: Vec<String>,
    /// Several options can be ticked.
    pub multi: bool,
}

/// The most characters a field of a `PendingView` carries.
pub const MAX_PENDING_FIELD: usize = 2000;
/// The most questions, and options of a question, a `PendingView` carries.
pub const MAX_PENDING_ITEMS: usize = 10;

/// Agent as shown by the UI: persisted metadata plus live runtime fields.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    #[serde(flatten)]
    pub meta: AgentMeta,
    pub active_since: Option<i64>,
    pub alive: bool,
    /// « Outils d'Escouade au prochain démarrage »: its live process has none of Escouade's tools,
    /// which its next one gets (« Claude et les agents peuvent piloter Escouade » was turned on
    /// since it started).
    pub escouade_next: bool,
    /// Ids of the question/permission items awaiting an answer, in the order they were asked.
    pub pending: Vec<String>,
    /// The same requests summed up, in the same order: what « Vue d'ensemble » shows of them
    /// without loading the conversation.
    pub requests: Vec<PendingView>,
    pub context_tokens: u64,
    /// Size of the context window of the conversation's model (0 until a turn told it).
    pub context_window: u64,
    /// Tokens of the running turn so far (not yet in `tokens`, which the turn's end updates).
    pub live_tokens: u64,
    /// Estimated cost of the running turn so far, from list prices (not yet in `cost`).
    pub live_cost: f64,
    /// Remote Control link state reported by Claude Code ("ready", "connected"…).
    pub remote_state: Option<String>,
    /// What it does right now ("Lit src/db.ts", "Lance npm test"…), during a turn.
    pub activity: Option<String>,
    /// The terminal of Claude Code's interface running for it (« Vue Claude Code »).
    pub terminal_id: Option<String>,
    /// Its interface runs (Claude Code view) and was started with Remote Control or not; None: no
    /// interface runs.
    pub interface_remote: Option<bool>,
    /// How the last interface it ran ended, until the next one starts (not saved).
    pub tui_exit: Option<TuiExit>,
    /// The setup of its new worktree under way: the command running ("npm ci (1/2)").
    pub setup: Option<String>,
    /// isola runs its worktree's services (installed, and an `.isola.toml` in the worktree): its
    /// test launches go through it, with no recipe nor reserved ports.
    pub isola: bool,
}

/// How Claude Code's interface of an agent ended (« Vue Claude Code »), as the window reads it to
/// decide whether to start it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TuiExit {
    /// Its exit code; None when it was killed.
    pub code: Option<u32>,
    /// It stopped soon after it started, and not by the user's wish (`/exit`, code 0).
    pub quick: bool,
    /// Claude Code refused the session to resume (« No conversation found »), at once: the agent's
    /// session was given up, its next start is a new one.
    pub session_lost: bool,
}

/// How many of the last lines of the step running a worktree's setup keeps for the window.
pub const SETUP_LINES: usize = 500;

/// What the step of a worktree's setup under way wrote, as the window shows it (its whole output
/// goes to the agent's setup log).
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct SetupOutput {
    /// The step's rank, from 0.
    pub step: usize,
    /// How many lines it wrote so far: the window takes the lines it is sent once.
    pub total: usize,
    /// Its last lines, `SETUP_LINES` at most.
    pub lines: std::collections::VecDeque<String>,
}

impl SetupOutput {
    /// Step `step`, before it wrote anything.
    pub fn new(step: usize) -> Self {
        Self {
            step,
            ..Self::default()
        }
    }

    /// `lines`, just written: the oldest beyond `SETUP_LINES` go.
    pub fn push(&mut self, lines: &[String]) {
        self.total += lines.len();
        let kept = &lines[lines.len().saturating_sub(SETUP_LINES)..];
        self.lines.extend(kept.iter().cloned());
        let excess = self.lines.len().saturating_sub(SETUP_LINES);
        self.lines.drain(..excess);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UiState {
    pub active_project: Option<String>,
    pub view: String,
    pub selected_agent: HashMap<String, String>,
    /// "split" (conversation | files) or "" (classic).
    pub layout: String,
    /// The split screen of each project (ESC-392), by project id: its tree of panes as the interface wrote it
    /// (`lib/panes.ts`), kept whole and read back at the start. Absent: one content fills the work area.
    pub panes: HashMap<String, Value>,
    /// What was seen of each project's pull requests (ESC-403), by project id, as the interface wrote
    /// it (`lib/prnew.ts`), kept whole: the PR tab's badge counts the new ones from it.
    pub pr_seen: HashMap<String, Value>,
    /// The files marked « Vu » in the tab « Fichiers » of each pull request (ESC-467), by
    /// `<project>#<repository>#<number>`, as the interface wrote it (`lib/prfiles.ts`), kept
    /// whole: for the pull request, each file's mark of its lines; for each commit, its paths.
    pub pr_viewed: HashMap<String, Value>,
    /// The cards of the Kanban the user unfolded or folded by hand (ESC-73), by ticket id: true
    /// open (its criteria and its steps shown), false folded. Absent: « Cartes repliées par défaut ».
    pub cards_open: HashMap<String, bool>,
    /// « Cartes repliées par défaut » (ESC-73): None (never set) folds them, as true does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_folded: Option<bool>,
}

/// A choice of Claude Code's model picker (`initialize`): an alias or a full id, and the model
/// it runs (an alias follows the version of Claude Code).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelInfo {
    pub value: String,
    pub resolved_model: String,
    /// Whether it takes the permission mode `auto`, as Claude Code tells it (`supportsAutoMode`,
    /// absent for a model without it); None when it says nothing of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_auto_mode: Option<bool>,
    /// Its name in Claude Code's `/model` (`Opus 5.5`, `Default (recommended)`), empty when it
    /// tells none (ESC-124).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    /// Whether it takes an effort (`supportsEffort`, absent for a model without one), and which
    /// (`supportedEffortLevels`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_effort: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supported_effort_levels: Vec<String>,
}

/// What the `claude` of an account told of its models at its last reading (ESC-121, ESC-124): the
/// version that told it, its models with their mode `auto` (`engine::claude::told_auto`), and
/// the menu of its agents they make (`engine::claude::catalog`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountModels {
    /// Its version (`2.1.302`), empty when it was not read.
    pub version: String,
    pub models: Vec<ModelInfo>,
    /// The composer's menu of the account's agents, as `claude` told them: empty while it told
    /// none (a list read before ESC-124, which kept no names), when the fixed one serves.
    pub catalog: Vec<crate::registry::ToldModel>,
    /// When they were last read (ms since the epoch), 0 when unknown: the menu of a Codex agent
    /// reads its account's again once they are a day old (ESC-186).
    pub read_at: i64,
}

impl AccountModels {
    /// What `claude` at `version` told of `models`, with the menu they make.
    pub fn new(version: String, models: Vec<ModelInfo>) -> Self {
        let catalog = crate::registry::claude_catalog(&models);
        AccountModels {
            version,
            models,
            catalog,
            read_at: chrono::Utc::now().timestamp_millis(),
        }
    }
}

impl ModelInfo {
    /// The models of an `initialize` response, skipping the entries that say no model.
    pub fn list(reported: &Value) -> Vec<Self> {
        reported
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| serde_json::from_value::<Self>(m.clone()).ok())
            .filter(|m| !m.value.is_empty() && !m.resolved_model.is_empty())
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PersistedState {
    pub projects: Vec<Project>,
    pub agents: Vec<AgentMeta>,
    pub ui: UiState,
    /// Claude Code's models as it last reported them, to label the aliases from the start.
    pub models: Vec<ModelInfo>,
    /// The models of the harnesses that list those of their account (Codex: `model/list`), as
    /// they last listed them: the composer's menu of their agents from the start.
    pub engine_models: BTreeMap<EngineId, Vec<crate::registry::ToldModel>>,
    /// What the `claude` of each account (by its id) last told of its models: which take the mode
    /// `auto`, from the start.
    pub account_models: BTreeMap<String, AccountModels>,
    /// Every project's tickets.
    pub tickets: Vec<Ticket>,
    /// The autopilot's pause as the app stopped: the next start holds the tickets back the same.
    pub pause: SavedPause,
    /// The closed projects' histories (by project id) the state holds the truth of, whose file
    /// could not be removed: given back to their project, or erased. The next start tries again
    /// to remove them, and never reads them (`closed::scan`).
    pub leftover_histories: Vec<String>,
    /// The reviews written by an agent, waiting for the user or published (ESC-66).
    pub pr_reviews: Vec<crate::prreview::PrReview>,
    /// The user's own reviews waiting to be published (« Ta relecture », ESC-494), one by pull request.
    pub pending_reviews: Vec<crate::myreview::PendingReview>,
    /// The scheduled tasks of every project (ESC-448): this machine's alone.
    pub scheduled: Vec<ScheduledTask>,
    /// The first launch's journey (ESC-504): where it stands on this installation, never in a project's file.
    pub onboarding: Onboarding,
    /// The agents' asynchronous requests (« À toi », ESC-509): open, answered, and the closed ones
    /// still kept (`asks::KEPT_DAYS`).
    pub asks: Vec<crate::asks::Ask>,
    /// The number of the last request left (`a-<n>`): never given twice.
    pub ask_seq: u64,
    /// « Plus tard » on a view of the box (ESC-513): until when (epoch ms), by the view's key. Its
    /// source is not touched.
    pub inbox_snoozes: BTreeMap<String, i64>,
    /// What the squad lead said of a view of the box (ESC-557): « Le chef s'en occupe », or
    /// « Réglé par … », by the view's key. It falls once its source changes.
    pub inbox_marks: BTreeMap<String, crate::asks::ViewMark>,
    /// The agents' pages (ESC-673, docs/AGENT-PAGES.md § 3): who showed them, their versions. Their files are in
    /// `<données>/pages/`.
    pub pages: Vec<crate::agentpages::AgentPage>,
    /// The number of the last page shown (`p-<n>`): never given twice.
    pub page_seq: u64,
}

/// A station of the first launch's journey (ESC-504, `docs/ONBOARDING.md` § 4), in its order.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingStep {
    /// The program the agents run on.
    Harness,
    /// The account they go out on.
    Account,
    /// The mode of the new agents (the model and the effort said, not asked).
    Defaults,
    /// « Ce que tu veux brancher » (ESC-512): the ticket sources, the voice, the code host, a card each, none ticked.
    Hookups,
    /// Where the first agent works.
    Project,
    /// The first agent: a message proposed, sent by the user's click, its answer, its first permission, its diff (ESC-505).
    Agent,
    /// The features (F-2, ESC-559): the assistant, one feature per screen, each switched on or left off.
    Features,
    /// The usage statistics' agreement.
    Telemetry,
}

/// What the user did at a station: what the real state says is never kept here, but a station done stays done.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StepOutcome {
    Done,
    /// « Plus tard », or « Tout passer »: it never comes back by itself, it waits in Aide › Premier lancement.
    Skipped,
}

/// A card of the station « Ce que tu veux brancher » (ESC-512): what the first launch offers to plug in, nothing ticked.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Hookup {
    /// A source of tickets (Jira, Trello, GitHub Issues…): its account, connected by Réglages › Services connectés' form.
    Sources,
    /// The dictation and the voice: Whisper on the machine, or a service on line with its key.
    Voice,
    /// A code host, for the pull requests and the CI.
    Forge,
}

/// The first launch's journey of this installation (ESC-504, `docs/ONBOARDING.md` § 5), kept in `state.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Onboarding {
    /// The version of the journey (a later one that changes a station raises it).
    pub version: u32,
    /// When it was opened first (ms since the epoch); None: never opened.
    pub started: Option<i64>,
    /// When its last station was passed, or « Tout passer » (ms); None while it is under way.
    pub finished: Option<i64>,
    /// Opened again from Aide or Réglages (« Refaire le premier lancement »): every station is shown, from the first.
    pub redo: bool,
    /// What the user did at each station.
    pub steps: BTreeMap<OnboardingStep, StepOutcome>,
    /// The statistics' question passed at the journey was asked once more at a later start: never again.
    pub telemetry_asked_again: bool,
    /// What the user did with each card of « Ce que tu veux brancher » (ESC-512): a card passed waits in the discovery.
    pub hookups: BTreeMap<Hookup, StepOutcome>,
    /// The discovery of the features (ESC-506, `docs/ONBOARDING.md` § 7): what became of each, kept done once the real
    /// state made it so, or dismissed (it never comes back by itself).
    pub discover: BTreeMap<Discovery, DiscoverOutcome>,
    /// « Tout masquer »: no bubble, no dot on « Aide »; the map stays in Aide › À découvrir.
    pub discover_hidden: bool,
    /// The discoveries already offered by a bubble at the right moment: never twice.
    pub tipped: BTreeSet<Discovery>,
    /// The last release (« 2.3 ») whose band « Nouveau dans la … » was seen or closed; a new installation starts at its own.
    pub seen_release: Option<String>,
    /// The funnel of the journey (ESC-507, `docs/ONBOARDING.md` § 9), told by the usage statistics once a run of it ends,
    /// with the user's consent only (asked at its last station: nothing leaves before). When this run began (the first,
    /// or « Refaire le premier lancement »; ms).
    pub run_started: Option<i64>,
    /// What Escouade found when this run began: a harness signed in, installed only, none, or a policy over it.
    pub profile: Option<OnboardingProfile>,
    /// At the stations that recommend a choice, whether the user kept it.
    pub choices: BTreeMap<OnboardingStep, OnboardingChoice>,
    /// When the first agent ended its first turn during the journey (ms), and whether in the demonstration project.
    pub first_reply_at: Option<i64>,
    pub first_reply_demo: bool,
    /// The funnel of this run told (sent with the consent, or dropped with a no): never twice.
    pub told: bool,
    /// The assistant of the features (F-2, ESC-559) to open by itself at the next window: this installation was updated to
    /// the version that brings the switches (`Core::settle_features`). Ended or passed, never again by itself.
    pub features_due: bool,
    /// The features this installation has met, as the switches came to it or in the assistant: one a later version brings
    /// is not among them until the window of the novelties gives it its screen. Read leniently: a feature this version no
    /// longer has (« docs » after ESC-848) is left out, never a state that does not read (as with 2.3.0-beta.16).
    #[serde(deserialize_with = "crate::features::lenient::set")]
    pub features_known: BTreeSet<crate::features::Feature>,
    /// The proposals of a feature switched off, at the right moment (F-3, ESC-558): what was noticed and answered.
    pub offers: crate::features::FeatureOffers,
}

/// What Escouade found of the harnesses when the journey began (ESC-507).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingProfile {
    /// A harness signed in on the machine.
    Ready,
    /// A harness installed, signed in nowhere.
    Installed,
    /// No harness found.
    None,
    /// A policy imposes the harness or the mode.
    Managed,
}

/// Whether the user kept the choice a station recommended (ESC-507).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingChoice {
    Recommended,
    Other,
}

/// A feature to discover by doing it (ESC-506, `docs/ONBOARDING.md` § 7), in the order of its map.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Discovery {
    /// Plan: a ticket and its criteria.
    Ticket,
    Autopilot,
    /// The spec and the decisions (the tab Docs): on no lane since the tab left (ESC-848), kept to read the onboarding of
    /// before.
    Docs,
    /// A source of tickets connected (Jira, Trello, GitHub Issues…): its tickets on the board (ESC-512, the card of
    /// « Ce que tu veux brancher » passed comes back here).
    Sources,
    /// Code: dictate a message.
    Dictation,
    /// A spoken conversation with an agent.
    Voice,
    Terminal,
    Editor,
    SecondAgent,
    /// Review: the commands that run the project.
    Launch,
    /// A code host connected (its PRs and its CI).
    Forge,
    PrView,
    PrReview,
    /// Ship: a ticket validated.
    Approve,
    OpenPr,
    /// Drive: a plugin of the store.
    Plugin,
    /// The MCP server, for another client.
    Mcp,
    /// A second account, or another harness: the handover when one hits its limit.
    Account,
    /// Escouade remote (the remote API, the phone).
    Remote,
    Team,
}

/// What became of a discovery.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DiscoverOutcome {
    /// Its gesture made for real (or the real state says so): it stays done.
    Done,
    /// « Écarter »: never offered again by itself; « Remettre » on its map brings it back.
    Dismissed,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    pub is_repo: bool,
    /// "(detached)" for a detached HEAD.
    pub branch: String,
    /// The remote branch it tracks ("origin/main"), if any.
    pub upstream: Option<String>,
    /// The upstream no longer exists on the remote (deleted, e.g. once merged).
    pub upstream_gone: bool,
    /// Commits to push / to pull, against the upstream as last fetched.
    pub ahead: u32,
    pub behind: u32,
    pub has_remote: bool,
    /// When the repository was last fetched, ms since epoch.
    pub last_fetch: Option<i64>,
    /// Why its last background fetch failed, since its last success (ESC-561); None when it
    /// went well, or never ran.
    pub fetch_failure: Option<FetchFailure>,
    /// The background fetch goes through Windows' ssh, the one of this Git for Windows stalling
    /// on a big fetch (`git::ssh_stalls`): the panel says to update Git.
    pub fetch_ssh_note: bool,
    pub modified: u32,
    pub added: u32,
    pub deleted: u32,
    pub total: u32,
    /// Dirty file count attributed to each agent of the project.
    pub agents: HashMap<String, u32>,
    /// The checkout of each agent that works in a folder of its own (its worktree, or the one it
    /// went into by itself, ESC-161), as git tells it: what the status bar shows of the agent
    /// open. None for an agent in the project's folder: the fields above are its.
    pub agent_git: HashMap<String, AgentGit>,
    /// Of a project of several repositories (ESC-169), each one's: the fields above are then
    /// their sums, and `branch` theirs when they share it (empty otherwise).
    pub repos: Vec<RepoGit>,
}

/// A deletion an agent asks of the user (`AgentMeta::delete_ask`, `delete_agent`): who asks, since
/// when, and whether its worktree is to go too (None: as the window has it).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAsk {
    /// The agent that asks (its id): the one that made it.
    pub by: String,
    pub at: i64,
    pub worktree: Option<bool>,
}

/// An agent's worktree switched from one branch to another (`AgentMeta::branch_moved`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BranchMove {
    pub from: String,
    pub to: String,
}

/// The checkout of an agent's own folder (`GitInfo::agent_git`): the branch HEAD is really on,
/// whatever the agent's worktree was made on.
#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentGit {
    /// "(detached)" for a detached HEAD. Of several repositories, theirs when they share it
    /// (empty otherwise).
    pub branch: String,
    pub upstream: Option<String>,
    pub upstream_gone: bool,
    pub ahead: u32,
    pub behind: u32,
    pub has_remote: bool,
    /// Of an agent of several repositories (ESC-169), each one's: the fields above are then
    /// their sums.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<RepoGit>,
}

/// The state of one repository of a project of several (`GitInfo::repos`).
#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoGit {
    pub repo: String,
    /// "(detached)" for a detached HEAD; empty when the folder is gone.
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_remote: bool,
    pub has_commit: bool,
    /// Its own changes (`modified + added + deleted`), the agents' worktrees apart.
    pub modified: u32,
    pub added: u32,
    pub deleted: u32,
    /// Its folder is no longer there (« retiré »).
    pub gone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub add: u32,
    pub del: u32,
    pub agent_id: Option<String>,
    /// Listed from `agent_id`'s worktree rather than the project's repository.
    pub in_worktree: bool,
    /// Its repository, in a project of several (ESC-169): `path` starts with it.
    pub repo: String,
}

/// The unified diff of the files of the files panel that one agent owns in one checkout (the
/// project's own, or the agent's worktree); `agent_id` is `None` for files no agent is credited with.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedDiff {
    pub agent_id: Option<String>,
    /// Read from `agent_id`'s worktree rather than the project's repository.
    pub in_worktree: bool,
    pub diff: String,
}

/// One commit of the repository graph.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Author date, Unix seconds.
    pub time: i64,
    /// Branches and tags pointing at it ("HEAD", "main", "origin/main", "tag: v1.0").
    pub refs: Vec<String>,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitLog {
    pub commits: Vec<Commit>,
    /// The branch the agent works on (its worktree's, else the project's current branch).
    pub head: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RateWindow {
    /// 0-100.
    pub pct: f64,
    /// Epoch milliseconds.
    pub resets_at: Option<i64>,
}

/// The length of Claude Code's 5-hour window, in minutes (`QuotaMeter::minutes`).
pub const FIVE_HOURS: u32 = 300;
/// The length of a weekly window, in minutes.
pub const WEEK: u32 = 10_080;

/// One meter of an account's quota (docs/ENGINES.md, « Le quota »): a window of a length
/// (`minutes`: 300 for 5 hours, 10 080 for a week), used in percent until it starts again, or the
/// month's credits (`minutes`: none), used in percent until they are given again. What a harness
/// has of them is in its capabilities (`EngineCaps::quota`: windows, credits or none). A meter of
/// one model (`model`: Claude Code's weekly « Fable », ESC-312) counts for that model's agents and
/// tickets alone (`counts_for`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct QuotaMeter {
    /// The window's length; none for the month's credits.
    pub minutes: Option<u32>,
    /// 0-100.
    pub pct: f64,
    /// Epoch milliseconds.
    pub resets_at: Option<i64>,
    /// The model it is the quota of alone, as the server names it (« Fable »): its scope. None
    /// for a meter of every model (a state saved before ESC-312 has none). Empty for a model's
    /// window a `rate_limit_event` tells without naming the model (`MODEL_UNNAMED`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// The scope of a model's window that a `rate_limit_event` tells without its name
/// (`seven_day_overage_included`): `merge_meters` gives it the name of the account's only meter of
/// a model of that length.
pub const MODEL_UNNAMED: &str = "";

impl QuotaMeter {
    /// The window of `minutes` as `w` reads it.
    pub fn window(minutes: u32, w: RateWindow) -> Self {
        Self {
            minutes: Some(minutes),
            pct: w.pct,
            resets_at: w.resets_at,
            model: None,
        }
    }

    /// The window of `minutes` of the model `model` alone, as `w` reads it.
    pub fn of_model(minutes: u32, w: RateWindow, model: &str) -> Self {
        Self {
            model: Some(model.to_string()),
            ..Self::window(minutes, w)
        }
    }

    /// The month's credits as `w` reads them (Copilot CLI: its plugin reads them now, the tests build them).
    #[cfg(any(test, feature = "testing"))]
    pub fn credits(w: RateWindow) -> Self {
        Self {
            minutes: None,
            pct: w.pct,
            resets_at: w.resets_at,
            model: None,
        }
    }

    /// Its use and its end.
    pub fn rate(&self) -> RateWindow {
        RateWindow {
            pct: self.pct,
            resets_at: self.resets_at,
        }
    }

    /// What tells it from the account's other meters: its length, `credits` for the credits, and
    /// the model of a model's own (`10080:Fable`).
    pub fn key(&self) -> String {
        let length = self
            .minutes
            .map_or_else(|| "credits".to_string(), |m| m.to_string());
        match &self.model {
            Some(model) => format!("{length}:{model}"),
            None => length,
        }
    }

    /// Of the same kind as `other`: the same length and the same scope.
    fn same_kind(&self, other: &QuotaMeter) -> bool {
        self.minutes == other.minutes && self.model == other.model
    }

    /// Whether it counts for an agent or a ticket whose model is of the family `family`
    /// (`model_family`): a meter of every model always; a model's own only for that model's
    /// family, never for an unknown model (None).
    pub fn counts_for(&self, family: Option<&str>) -> bool {
        match &self.model {
            None => true,
            Some(model) => family.is_some_and(|f| model_family(model).as_deref() == Some(f)),
        }
    }
}

/// The family of a model as a name of it says it, lower case: `fable` for « Fable »,
/// `claude-fable-5-1`, `fable` or `Fable 5.1`; `opus` for `opus[1m]`. The first word that is
/// neither `claude` nor a number: no list of models, a new one is found by its name. None for a
/// name without one.
pub fn model_family(name: &str) -> Option<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| !w.is_empty() && *w != "claude" && !w.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

/// `old` with what a partial reading found (`new`, a `rate_limit_event`): each meter read takes the
/// place of the one of the same kind (length and scope), the others stay as last read (they still
/// say what was used until their end). A model's window told without its name (`MODEL_UNNAMED`)
/// is the account's only meter of a model of that length; with none or several, it is left out.
/// The shortest window first (in the order read among those of a length), the credits last. A
/// complete reading replaces them all instead (`usage::Reading::Full`).
pub fn merge_meters(old: &[QuotaMeter], new: &[QuotaMeter]) -> Vec<QuotaMeter> {
    let named: Vec<QuotaMeter> = new
        .iter()
        .filter_map(|n| {
            if n.model.as_deref() != Some(MODEL_UNNAMED) {
                return Some(n.clone());
            }
            let mut scoped = old.iter().filter(|m| {
                m.minutes == n.minutes && m.model.as_deref().is_some_and(|s| s != MODEL_UNNAMED)
            });
            match (scoped.next(), scoped.next()) {
                (Some(only), None) => Some(QuotaMeter {
                    model: only.model.clone(),
                    ..n.clone()
                }),
                _ => None,
            }
        })
        .collect();
    // In its place: the order of a complete reading (the server's) stays.
    let mut all = old.to_vec();
    for n in named {
        match all.iter().position(|m| m.same_kind(&n)) {
            Some(at) => all[at] = n,
            None => all.push(n),
        }
    }
    all.sort_by_key(|m| m.minutes.unwrap_or(u32::MAX));
    all
}

/// Two windows ending this close to each other are one: the endpoint tells its end to the microsecond, the
/// headers of a request to the second. The next one ends a whole window later.
const SAME_WINDOW_MS: i64 = 30 * 60_000;

/// What a process saw (`usage::Reading::Seen`) over the meters `old`. Its age is unknown, so it only tells what
/// shows it is newer: a window's use only grows until its end, so less of the same window is older, and a window
/// that ended before is over; a later one has begun since. A meter not read yet is taken.
pub fn seen_meters(old: &[QuotaMeter], seen: &[QuotaMeter]) -> Vec<QuotaMeter> {
    let mut all = old.to_vec();
    for n in seen {
        let Some(m) = all.iter_mut().find(|m| m.same_kind(n)) else {
            all.push(n.clone());
            continue;
        };
        let gap = n.resets_at.zip(m.resets_at).map_or(0, |(n, m)| n - m);
        if gap > SAME_WINDOW_MS {
            *m = n.clone();
        } else if gap >= -SAME_WINDOW_MS {
            m.pct = m.pct.max(n.pct);
        }
    }
    all.sort_by_key(|m| m.minutes.unwrap_or(u32::MAX));
    all
}

/// Claude Code's two windows (5 hours, week) as meters, those it read.
pub fn claude_meters(
    five_hour: Option<RateWindow>,
    seven_day: Option<RateWindow>,
) -> Vec<QuotaMeter> {
    [(FIVE_HOURS, five_hour), (WEEK, seven_day)]
        .into_iter()
        .filter_map(|(m, w)| w.map(|w| QuotaMeter::window(m, w)))
        .collect()
}

/// What holds the autopilot back: one of the quota's windows or its credits over « Pause
/// au-delà du quota », or the pause after a usage limit with no resume planned.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PauseReason {
    /// A window, of `AutopilotPause::minutes`.
    Window,
    /// The month's credits.
    Credits,
    Limit,
    /// The day's budget of an account of a harness without a quota (`Account::daily_budget`).
    Budget,
}

/// What holds the autopilot back on one account besides the quota windows read, or no longer does
/// (`board::autopilot_pause`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountHold {
    /// After a usage limit with no resume planned: until then.
    pub limit_until: Option<i64>,
    /// "Reprendre maintenant": the 5-hour and the weekly window hold nothing back until the end
    /// they had then (the next window holds again).
    pub lifted: [Option<i64>; 2],
    /// The same for the quota's other meters (`QuotaMeter::key`): windows of another length, the
    /// month's credits. Apart from `lifted`, which the versions before 1.8 read.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lifted_other: BTreeMap<String, i64>,
}

impl AccountHold {
    /// Until when "Reprendre maintenant" lifted the meter `m`.
    pub fn lifted_until(&self, m: &QuotaMeter) -> Option<i64> {
        match (m.minutes, &m.model) {
            (Some(FIVE_HOURS), None) => self.lifted[0],
            (Some(WEEK), None) => self.lifted[1],
            _ => self.lifted_other.get(&m.key()).copied(),
        }
    }

    /// "Reprendre maintenant" lifted the meter `m` until `end`.
    pub fn lift(&mut self, m: &QuotaMeter, end: i64) {
        match (m.minutes, &m.model) {
            (Some(FIVE_HOURS), None) => self.lifted[0] = Some(end),
            (Some(WEEK), None) => self.lifted[1] = Some(end),
            _ => {
                self.lifted_other.insert(m.key(), end);
            }
        }
    }
}

/// What holds the autopilot back besides the quota windows read, or no longer does, account by
/// account: a ticket may start on one account while another waits (`board::autopilot_pause`).
/// Principal's is where the versions before the accounts kept the only one.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Hold {
    /// Principal's: after a usage limit with no resume planned, until then.
    pub limit_until: Option<i64>,
    /// Principal's: "Reprendre maintenant" lifted its 5-hour and its weekly window until the end
    /// they had then.
    pub lifted: [Option<i64>; 2],
    /// Principal's other meters lifted (`AccountHold::lifted_other`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lifted_other: BTreeMap<String, i64>,
    /// The other accounts', by account (only those that hold something).
    pub accounts: BTreeMap<String, AccountHold>,
}

/// The autopilot's pause, kept across a restart: the quota windows last read on each account (a
/// reading holds until its window's end, and with an API key none comes again) and what else
/// holds it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedPause {
    /// Principal's windows, where the versions before the accounts kept the only ones: a state
    /// they saved gives them to Principal, and a version rolled back still reads them.
    pub five_hour: Option<RateWindow>,
    pub seven_day: Option<RateWindow>,
    /// Principal's other meters (`SavedWindows::other`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<QuotaMeter>,
    pub hold: Hold,
    /// The other accounts' windows, by account.
    pub accounts: BTreeMap<String, SavedWindows>,
}

/// An account's quota meters, as last read: Claude Code's two windows where the versions before
/// 1.8 kept them, the others beside them.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedWindows {
    pub five_hour: Option<RateWindow>,
    pub seven_day: Option<RateWindow>,
    /// Its other meters: windows of another length or of one model (ESC-312), the month's credits.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<QuotaMeter>,
}

impl Hold {
    /// What holds the account `id` back (Principal's are the top-level ones).
    pub fn of(&self, id: &str) -> AccountHold {
        if id == crate::accounts::PRINCIPAL {
            AccountHold {
                limit_until: self.limit_until,
                lifted: self.lifted,
                lifted_other: self.lifted_other.clone(),
            }
        } else {
            self.accounts.get(id).cloned().unwrap_or_default()
        }
    }

    /// What holds the account `id` back, as `hold` now says (an account that holds nothing is
    /// not kept).
    pub fn set(&mut self, id: &str, hold: AccountHold) {
        if id == crate::accounts::PRINCIPAL {
            self.limit_until = hold.limit_until;
            self.lifted = hold.lifted;
            self.lifted_other = hold.lifted_other;
        } else if hold == AccountHold::default() {
            self.accounts.remove(id);
        } else {
            self.accounts.insert(id.to_string(), hold);
        }
    }

    /// A usage limit with no resume planned on the account: none of its tickets start until
    /// `until`.
    pub fn limit(&mut self, id: &str, until: i64) {
        let hold = self.of(id);
        self.set(
            id,
            AccountHold {
                limit_until: Some(until),
                ..hold
            },
        );
    }
}

impl SavedWindows {
    /// The meters to keep, as saved.
    pub fn of(meters: &[QuotaMeter]) -> Self {
        // Claude Code's two windows of every model where the versions before 1.8 read them; a
        // model's own (ESC-312) among the others.
        let fixed = |x: &QuotaMeter| {
            x.model.is_none() && (x.minutes == Some(FIVE_HOURS) || x.minutes == Some(WEEK))
        };
        let at = |m: u32| {
            meters
                .iter()
                .find(|x| fixed(x) && x.minutes == Some(m))
                .map(QuotaMeter::rate)
        };
        Self {
            five_hour: at(FIVE_HOURS),
            seven_day: at(WEEK),
            other: meters.iter().filter(|x| !fixed(x)).cloned().collect(),
        }
    }

    /// The meters saved.
    pub fn meters(&self) -> Vec<QuotaMeter> {
        merge_meters(&claude_meters(self.five_hour, self.seven_day), &self.other)
    }

    pub fn is_empty(&self) -> bool {
        self.five_hour.is_none() && self.seven_day.is_none() && self.other.is_empty()
    }
}

/// Why no ticket starts, and until when (`board::autopilot_pause`).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotPause {
    pub reason: PauseReason,
    /// The window's length, for `PauseReason::Window`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// The window's use, 0-100 (none after a limit).
    pub pct: Option<f64>,
    /// When the tickets start again: the window's end, or about then after a limit.
    pub until: i64,
    /// The accounts a ticket could start on, all held back (the reason and the end are those of
    /// the first to be free again); empty with a single account, which there is nothing to tell
    /// from.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ConvOp {
    Append {
        item: Value,
    },
    Patch {
        id: String,
        patch: Value,
    },
    /// Text appended to the `text` field of an item (streaming).
    Delta {
        id: String,
        text: String,
    },
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..12].to_string()
}

/// Merges consecutive text deltas of the same item, keeping every other op in order.
pub fn coalesce_ops(ops: Vec<ConvOp>) -> Vec<ConvOp> {
    let mut out: Vec<ConvOp> = Vec::with_capacity(ops.len());
    for op in ops {
        if let (
            ConvOp::Delta { id, text },
            Some(ConvOp::Delta {
                id: last_id,
                text: last,
            }),
        ) = (&op, out.last_mut())
        {
            if id == last_id {
                last.push_str(text);
                continue;
            }
        }
        out.push(op);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn delta(id: &str, t: &str) -> ConvOp {
        ConvOp::Delta {
            id: id.into(),
            text: t.into(),
        }
    }

    #[test]
    fn a_plan_approved_resumes_in_the_mode_before_plan_never_in_ask_by_default() {
        let mut a = AgentMeta {
            mode: "auto".into(),
            ..Default::default()
        };
        // Auto → Plan (by the menu or by its harness): Auto again once approved.
        assert!(a.set_mode("plan"));
        assert!(!a.set_mode("plan"));
        assert_eq!(a.plan_from.as_deref(), Some("auto"));
        assert_eq!(a.plan_resume(true), "auto");
        // A model with no auto mode (Claude Code's Haiku 4.5): « Demander ».
        assert_eq!(a.plan_resume(false), "default");
        // Bypass only where it was.
        a.set_mode("bypassPermissions");
        a.set_mode("plan");
        assert_eq!(a.plan_resume(true), "bypassPermissions");
        // Out of Plan without Escouade knowing it went in: its own mode.
        a.set_mode("acceptEdits");
        assert_eq!(a.plan_resume(true), "acceptEdits");
        // In Plan with nothing kept (saved before ESC-277): the app's mode of new agents.
        let old = AgentMeta {
            mode: "plan".into(),
            ..Default::default()
        };
        assert_eq!(old.plan_resume(true), "auto");
        // Its Plan's mode of departure never `plan`.
        let odd = AgentMeta {
            mode: "plan".into(),
            plan_from: Some("plan".into()),
            ..Default::default()
        };
        assert_eq!(odd.plan_resume(true), "auto");
        // Saved and read again, with its mode kept.
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!(v["planFrom"], "bypassPermissions");
    }

    #[test]
    fn settings_saved_with_an_external_editor_still_load() {
        let s: Settings =
            serde_json::from_str(r#"{"editorCommand":"code","sound":false}"#).unwrap();
        assert!(!s.sound);
        // The field is gone: saved again, it is not written back.
        assert!(!serde_json::to_string(&s).unwrap().contains("editorCommand"));
        // Saved before the TLS setting: certificates are checked.
        assert!(!s.insecure_tls);
    }

    #[test]
    fn settings_without_the_languages_are_the_defaults_and_the_load_decides_for_an_old_file() {
        // (A file of before 1.7 is read as French when the app loads it, `Core::load`: here it is
        // only the fields that are not there.)
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(
            (s.language.as_str(), s.claude_language.as_str()),
            ("system", "ui")
        );
        let d = Settings::default();
        assert_eq!(
            (d.language.as_str(), d.claude_language.as_str()),
            ("system", "ui")
        );
        let v = serde_json::to_value(Settings {
            language: "en".into(),
            claude_language: "fr".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            (&v["language"], &v["claudeLanguage"]),
            (&json!("en"), &json!("fr"))
        );
    }

    #[test]
    fn what_was_saved_before_the_notification_choices_notifies_for_everything() {
        let s: Settings =
            serde_json::from_str(r#"{"sound":false,"osNotifications":true}"#).unwrap();
        assert_eq!(s.notify_for, NotifyFor::default());
        for kind in [
            NotifyKind::Question,
            NotifyKind::Done,
            NotifyKind::Error,
            NotifyKind::Ticket,
        ] {
            assert!(s.notify_for.allows(kind), "{kind:?}");
        }
        // A choice saved alone leaves the others on.
        let s: Settings = serde_json::from_str(r#"{"notifyFor":{"done":false}}"#).unwrap();
        assert_eq!(
            s.notify_for,
            NotifyFor {
                done: false,
                ..NotifyFor::default()
            }
        );
        assert_eq!(
            serde_json::to_value(&s).unwrap()["notifyFor"],
            json!({
                "questions": true, "done": false, "errors": true, "tickets": true,
                "prCiFailed": true, "prChanges": true, "prApproved": true, "prMerged": true,
                "prConflict": true, "prReview": true, "deployOk": true, "deployFailed": true,
            })
        );
    }

    #[test]
    fn a_notification_kind_is_let_through_by_its_own_choice_only() {
        let (all_but, kinds) = (NotifyFor::all_but, NotifyKind::ALL);
        for off in kinds {
            let n = all_but(off);
            for kind in kinds {
                assert_eq!(n.allows(kind), kind != off, "{kind:?} with {off:?} off");
            }
        }
    }

    #[test]
    fn an_agent_saved_before_the_accounts_runs_on_principal() {
        let m: AgentMeta =
            serde_json::from_value(json!({ "id": "a1", "sessionId": "s1" })).unwrap();
        assert_eq!(m.account, "principal");
        let v = serde_json::to_value(AgentMeta {
            account: "pro".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["account"], json!("pro"));
        // Settings saved before them have none: the load puts Principal in (`accounts::normalize`).
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert!(s.accounts.is_empty());
    }

    #[test]
    fn usage_statistics_wait_for_the_users_answer() {
        // A new install, and settings saved before the question existed: not asked yet.
        assert_eq!(Settings::default().telemetry, None);
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(s.telemetry, None);
        for answer in [true, false] {
            let s: Settings = serde_json::from_value(json!({ "telemetry": answer })).unwrap();
            assert_eq!(s.telemetry, Some(answer));
        }
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(v["telemetry"], Value::Null);
    }

    #[test]
    fn only_verified_plugins_for_a_new_installation_and_an_existing_one_keeps_its_choice() {
        // A new installation: no settings saved.
        assert!(Settings::default().plugins_verified_only);
        // Settings saved before the default changed, without it: off, as they had it.
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert!(!s.plugins_verified_only);
        for choice in [true, false] {
            let s: Settings =
                serde_json::from_value(json!({ "pluginsVerifiedOnly": choice })).unwrap();
            assert_eq!(s.plugins_verified_only, choice);
            let v = serde_json::to_value(&s).unwrap();
            assert_eq!(v["pluginsVerifiedOnly"], json!(choice));
        }
        // ESC-589: a new installation has it settled; settings saved before it are settled once, at the next start.
        assert!(Settings::default().plugins_verified_settled);
        let s: Settings = serde_json::from_value(json!({ "pluginsVerifiedOnly": false })).unwrap();
        assert!(!s.plugins_verified_settled);
    }

    #[test]
    fn plugins_update_by_themselves_never_by_default() {
        assert_eq!(
            Settings::default().plugins_auto_update,
            PluginsAutoUpdate::Never
        );
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(s.plugins_auto_update, PluginsAutoUpdate::Never);
        for (word, choice) in [
            ("never", PluginsAutoUpdate::Never),
            ("escouade", PluginsAutoUpdate::Escouade),
            ("verified", PluginsAutoUpdate::Verified),
        ] {
            let s: Settings = serde_json::from_value(json!({ "pluginsAutoUpdate": word })).unwrap();
            assert_eq!(s.plugins_auto_update, choice);
            assert_eq!(
                serde_json::to_value(&s).unwrap()["pluginsAutoUpdate"],
                json!(word)
            );
        }
    }

    #[test]
    fn third_party_harnesses_ask_unless_refused() {
        assert_eq!(
            Settings::default().third_party_harnesses,
            ThirdPartyHarnesses::Ask
        );
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(s.third_party_harnesses, ThirdPartyHarnesses::Ask);
        let s: Settings =
            serde_json::from_value(json!({ "thirdPartyHarnesses": "refuse" })).unwrap();
        assert_eq!(s.third_party_harnesses, ThirdPartyHarnesses::Refuse);
        assert_eq!(
            serde_json::to_value(&s).unwrap()["thirdPartyHarnesses"],
            json!("refuse")
        );
    }

    #[test]
    fn a_tickets_agent_stopped_by_the_limit_goes_to_another_account_only_when_the_user_says_yes() {
        // Off unless the user asks (not verified with a second real account): settings saved
        // before the setting, and a new install, have it off.
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert!(!s.switch_on_limit);
        assert!(!Settings::default().switch_on_limit);
        let on: Settings =
            serde_json::from_value(json!({ "switchOnLimit": true, "autoResume": false })).unwrap();
        assert!(on.switch_on_limit);
        let v = serde_json::to_value(Settings {
            switch_on_limit: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["switchOnLimit"], json!(true));
        // An agent saved before it was ever moved has no account it came from.
        let m: AgentMeta =
            serde_json::from_value(json!({ "id": "a1", "sessionId": "s1" })).unwrap();
        assert_eq!((m.moved_from, m.moved_resume_at), (None, None));
        let v = serde_json::to_value(AgentMeta {
            moved_from: Some("principal".into()),
            moved_resume_at: Some(1_790_000_000_000),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["movedFrom"], json!("principal"));
        assert_eq!(v["movedResumeAt"], json!(1_790_000_000_000_i64));
        // Nor an account asked for by hand, nor one kept from the threshold's switch.
        let m: AgentMeta =
            serde_json::from_value(json!({ "id": "a1", "sessionId": "s1" })).unwrap();
        assert_eq!((m.pending_account, m.kept_account), (None, None));
        let v = serde_json::to_value(AgentMeta {
            pending_account: Some("equipe".into()),
            kept_account: Some("pro".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["pendingAccount"], json!("equipe"));
        assert_eq!(v["keptAccount"], json!("pro"));
        let v = serde_json::to_value(AgentMeta::default()).unwrap();
        assert_eq!(v["pendingAccount"], json!(null));
    }

    #[test]
    fn settings_saved_before_the_quota_pause_hold_tickets_back_at_100_percent_only() {
        let s: Settings =
            serde_json::from_value(json!({ "sound": false, "autoResume": false })).unwrap();
        assert_eq!(s.quota_pause, 100);
        assert_eq!(Settings::default().quota_pause, 100);
        let v = serde_json::to_value(Settings {
            quota_pause: 90,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["quotaPause"], json!(90));
    }

    #[test]
    fn settings_saved_before_the_switch_threshold_change_account_at_the_limit_only_and_keep_the_rest(
    ) {
        // ESC-148: « À la limite », the behaviour of before; the move at the limit kept as it was.
        for on in [true, false] {
            let s: Settings = serde_json::from_value(
                json!({ "quotaPause": 90, "switchOnLimit": on, "handoverOnLimit": on }),
            )
            .unwrap();
            assert_eq!(
                (s.switch_at, s.switch_on_limit, s.handover_on_limit),
                (100, on, on)
            );
            assert_eq!(s.quota_pause, 90);
        }
        assert_eq!(Settings::default().switch_at, 100);
        let v = serde_json::to_value(Settings {
            switch_at: 95,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["switchAt"], json!(95));
    }

    #[test]
    fn the_cache_savings_stay_out_of_the_status_bar_unless_switched_on() {
        let missing: Settings =
            serde_json::from_value(json!({ "quotaProjection": "always" })).unwrap();
        assert!(!missing.cache_savings_in_bar);
        assert!(!Settings::default().cache_savings_in_bar);
        let on: Settings = serde_json::from_value(json!({ "cacheSavingsInBar": true })).unwrap();
        assert!(on.cache_savings_in_bar);
        assert_eq!(
            serde_json::to_value(&on).unwrap()["cacheSavingsInBar"],
            json!(true)
        );
    }

    #[test]
    fn the_quota_projection_shows_past_80_percent_unless_chosen_otherwise() {
        let read = |v: Value| {
            serde_json::from_value::<Settings>(json!({ "quotaProjection": v }))
                .unwrap()
                .quota_projection
        };
        let missing: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(missing.quota_projection, QuotaProjection::Alert);
        assert_eq!(Settings::default().quota_projection, QuotaProjection::Alert);
        // The switch of before: on, its default; off, none.
        assert_eq!(read(json!(true)), QuotaProjection::Alert);
        assert_eq!(read(json!(false)), QuotaProjection::Off);
        assert_eq!(read(json!("always")), QuotaProjection::Always);
        assert_eq!(read(json!("off")), QuotaProjection::Off);
        // A value of a later version is read as the default, not as an error that loses the settings.
        assert_eq!(read(json!("later")), QuotaProjection::Alert);
        let saved = serde_json::to_value(Settings {
            quota_projection: QuotaProjection::Always,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(saved["quotaProjection"], json!("always"));
        assert_eq!(
            read(saved["quotaProjection"].clone()),
            QuotaProjection::Always
        );
    }

    #[test]
    fn settings_saved_before_the_attached_files_get_the_defaults_of_the_spec() {
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        let d = Settings::default();
        for s in [&s, &d] {
            assert_eq!(
                (s.attach_max_mb, s.attach_warn_mb, s.attach_origin),
                (0, 200, true)
            );
            assert_eq!(
                (s.attach_big_text.as_str(), s.attach_keep_days),
                ("path", 0)
            );
        }
        let v = serde_json::to_value(Settings {
            attach_max_mb: 500,
            attach_warn_mb: 50,
            attach_origin: false,
            attach_big_text: "refuse".into(),
            attach_keep_days: 30,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["attachMaxMb"], json!(500));
        assert_eq!(v["attachWarnMb"], json!(50));
        assert_eq!(v["attachOrigin"], json!(false));
        assert_eq!(v["attachBigText"], json!("refuse"));
        assert_eq!(v["attachKeepDays"], json!(30));
    }

    #[test]
    fn the_display_settings_default_to_the_sizes_of_before_and_stay_in_their_range() {
        let s: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(
            (s.ui_zoom, s.terminal_font_size, s.editor_font_size),
            (100, 12.5, 12.5)
        );
        let mut s: Settings = serde_json::from_value(json!({
            "uiZoom": 133, "terminalFontSize": 3, "editorFontSize": 13.3
        }))
        .unwrap();
        s.normalize_display();
        assert_eq!(
            (s.ui_zoom, s.terminal_font_size, s.editor_font_size),
            (125, 9.0, 13.5)
        );
        s.ui_zoom = 1000;
        s.terminal_font_size = f64::NAN;
        s.editor_font_size = 40.0;
        s.normalize_display();
        assert_eq!(
            (s.ui_zoom, s.terminal_font_size, s.editor_font_size),
            (200, 12.5, 24.0)
        );
        s.ui_zoom = 0;
        s.normalize_display();
        assert_eq!(s.ui_zoom, 80);
        // The rail's width (ESC-168): its usual one until dragged, then in its range.
        assert_eq!(s.rail_width, 0);
        for (kept, read) in [(0, 0), (10, 52), (180, 180), (900, 300)] {
            s.rail_width = kept;
            s.normalize_display();
            assert_eq!(s.rail_width, read);
        }
        // The sidebar’s (ESC-204): the same.
        assert_eq!(s.side_width, 0);
        for (kept, read) in [(0, 0), (10, 220), (320, 320), (900, 480)] {
            s.side_width = kept;
            s.normalize_display();
            assert_eq!(s.side_width, read);
        }
        // The side panel’s, beside the conversation and docked (ESC-659): the same.
        assert_eq!((s.panel_width, s.split_panel_width), (0, 0));
        for (kept, read) in [(0, 0), (10, 340), (520, 520), (5000, 1200)] {
            s.panel_width = kept;
            s.split_panel_width = kept;
            s.normalize_display();
            assert_eq!((s.panel_width, s.split_panel_width), (read, read));
        }
        s.panel_width = 420;
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(
            (v["panelWidth"].clone(), v["splitPanelWidth"].clone()),
            (json!(420), json!(1200))
        );
        s.rail_width = 180;
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(
            (
                v["uiZoom"].clone(),
                v["editorFontSize"].clone(),
                v["railWidth"].clone(),
                v["sideWidth"].clone()
            ),
            (json!(80), json!(24.0), json!(180), json!(480))
        );
    }

    #[test]
    fn the_theme_is_the_system_s_by_default_and_for_what_it_does_not_know() {
        let s: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(s.theme, ThemeChoice::System);
        for (written, theme) in [
            ("light", ThemeChoice::Light),
            ("dark", ThemeChoice::Dark),
            ("system", ThemeChoice::System),
            ("sepia", ThemeChoice::System),
        ] {
            let s: Settings = serde_json::from_value(json!({ "theme": written })).unwrap();
            assert_eq!(s.theme, theme, "{written}");
        }
        let v = serde_json::to_value(Settings {
            theme: ThemeChoice::Light,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["theme"], json!("light"));
    }

    #[test]
    fn the_colours_are_escouade_s_until_a_plugin_s_theme_is_chosen() {
        let s: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(s.plugin_theme, "");
        let s: Settings =
            serde_json::from_value(json!({ "pluginTheme": "dev.exemple.hc/high-contrast" }))
                .unwrap();
        assert_eq!(s.plugin_theme, "dev.exemple.hc/high-contrast");
        assert_eq!(
            serde_json::to_value(&s).unwrap()["pluginTheme"],
            json!("dev.exemple.hc/high-contrast")
        );
    }

    #[test]
    fn the_zoom_is_held_to_what_leaves_the_interface_its_room() {
        assert_eq!(fit_zoom(200, 1440.0, 1080.0), 125);
        assert_eq!(fit_zoom(200, 1920.0, 1080.0), 175);
        assert_eq!(fit_zoom(150, 2560.0, 1400.0), 150);
        assert_eq!(fit_zoom(200, 2560.0, 700.0), 110);
        assert_eq!(fit_zoom(80, 1000.0, 600.0), 80);
        assert_eq!(fit_zoom(125, 1000.0, 600.0), 100);
    }

    #[test]
    fn the_delay_before_a_message_sent_during_a_turn_is_five_seconds_and_one_of_its_steps() {
        assert_eq!(Settings::default().mid_turn_delay_secs, 5);
        let read: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(read.mid_turn_delay_secs, 5);
        for (saved, kept) in [(7, 5), (0, 0), (10, 10), (20, 20), (30, 30), (45, 5)] {
            let mut s = Settings {
                mid_turn_delay_secs: saved,
                ..Default::default()
            };
            s.normalize_mid_turn_delay();
            assert_eq!(s.mid_turn_delay_secs, kept, "{saved}");
        }
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(v["midTurnDelaySecs"], json!(5));
    }

    #[test]
    fn a_big_text_setting_the_app_does_not_know_is_sent_by_path() {
        let mut s = Settings {
            attach_big_text: "whatever".into(),
            ..Default::default()
        };
        s.normalize_attachments();
        assert_eq!(s.attach_big_text, "path");
        s.attach_big_text = "refuse".into();
        s.normalize_attachments();
        assert_eq!(s.attach_big_text, "refuse");
    }

    #[test]
    fn the_files_granted_to_an_agent_are_saved_and_the_oldest_go_past_the_cap() {
        let old: AgentMeta = serde_json::from_value(json!({ "id": "a1" })).unwrap();
        assert!(old.granted_files.is_empty());
        let mut m = AgentMeta::default();
        for n in 0..MAX_GRANTED_FILES + 5 {
            m.grant_file(format!("C:/docs/f{n}.xlsx"));
        }
        assert_eq!(m.granted_files.len(), MAX_GRANTED_FILES);
        assert_eq!(m.granted_files[0], "C:/docs/f5.xlsx");
        // One granted again moves to the end rather than twice in the list.
        m.grant_file("C:/docs/f5.xlsx".into());
        assert_eq!(m.granted_files.len(), MAX_GRANTED_FILES);
        assert_eq!(m.granted_files.last().unwrap(), "C:/docs/f5.xlsx");
        assert_eq!(m.granted_files[0], "C:/docs/f6.xlsx");
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(
            v["grantedFiles"].as_array().unwrap().len(),
            MAX_GRANTED_FILES
        );
    }

    #[test]
    fn a_state_saved_before_the_autopilots_pause_still_loads_without_one() {
        let s: PersistedState = serde_json::from_value(json!({ "projects": [] })).unwrap();
        assert_eq!(s.pause, SavedPause::default());
        let saved = SavedPause {
            five_hour: Some(RateWindow {
                pct: 100.0,
                resets_at: Some(9),
            }),
            seven_day: None,
            hold: Hold {
                limit_until: Some(5),
                lifted: [None, Some(7)],
                ..Default::default()
            },
            ..Default::default()
        };
        let v = serde_json::to_value(PersistedState {
            pause: saved.clone(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["pause"]["fiveHour"]["resetsAt"], json!(9));
        assert_eq!(v["pause"]["hold"]["limitUntil"], json!(5));
        let back: PersistedState = serde_json::from_value(v).unwrap();
        assert_eq!(back.pause, saved);
        // Saved with only part of it.
        let part: SavedPause = serde_json::from_value(json!({ "hold": {} })).unwrap();
        assert_eq!(part, SavedPause::default());
    }

    #[test]
    fn the_quota_windows_are_saved_by_account_and_an_older_state_keeps_principals() {
        let full = RateWindow {
            pct: 100.0,
            resets_at: Some(9),
        };
        // Saved before the accounts: the windows of the only account there was.
        let old: SavedPause =
            serde_json::from_value(json!({ "fiveHour": { "pct": 100.0, "resetsAt": 9 },
                                           "hold": {} }))
            .unwrap();
        assert_eq!(old.five_hour, Some(full));
        assert!(old.accounts.is_empty());
        // The other accounts' beside them, by id.
        let saved = SavedPause {
            seven_day: Some(full),
            accounts: BTreeMap::from([(
                "pro".to_string(),
                SavedWindows {
                    five_hour: Some(full),
                    seven_day: None,
                    ..Default::default()
                },
            )]),
            ..Default::default()
        };
        let v = serde_json::to_value(&saved).unwrap();
        assert_eq!(v["sevenDay"]["resetsAt"], json!(9));
        assert_eq!(
            v["accounts"],
            json!({ "pro": { "fiveHour": { "pct": 100.0, "resetsAt": 9 }, "sevenDay": null } })
        );
        assert_eq!(serde_json::from_value::<SavedPause>(v).unwrap(), saved);
    }

    #[test]
    fn settings_saved_before_automatic_updates_install_them() {
        let s: Settings = serde_json::from_str(r#"{"sound":false}"#).unwrap();
        assert!(s.auto_update);
        assert_eq!(serde_json::to_value(&s).unwrap()["autoUpdate"], json!(true));
        let off: Settings = serde_json::from_str(r#"{"autoUpdate":false}"#).unwrap();
        assert!(!off.auto_update);
    }

    #[test]
    fn the_betas_are_off_until_the_user_asks_for_them() {
        let s: Settings = serde_json::from_str(r#"{"autoUpdate":true}"#).unwrap();
        assert!(!s.beta_updates);
        assert!(!Settings::default().beta_updates);
        assert_eq!(
            serde_json::to_value(&s).unwrap()["betaUpdates"],
            json!(false)
        );
        let on: Settings = serde_json::from_str(r#"{"betaUpdates":true}"#).unwrap();
        assert!(on.beta_updates);
    }

    #[test]
    fn claude_code_gets_the_proxy_and_skips_tls_verification_only_when_asked_and_by_a_proxy() {
        let mut s = Settings::default();
        assert!(s.claude_env().is_empty());
        // No proxy: « Ignorer la vérification » does nothing (`crate::tls`).
        s.insecure_tls = true;
        assert!(s.claude_env().is_empty());
        s.proxy_url = "http://proxy:3128".into();
        let env = s.claude_env();
        assert!(env.contains(&("HTTPS_PROXY".to_string(), "http://proxy:3128".to_string())));
        assert!(env.contains(&("NODE_TLS_REJECT_UNAUTHORIZED".to_string(), "0".to_string())));
        // The terminals' proxy stays the proxy alone.
        assert!(s
            .proxy_env()
            .iter()
            .all(|(k, _)| k != "NODE_TLS_REJECT_UNAUTHORIZED"));
        assert_eq!(
            serde_json::to_value(&s).unwrap()["insecureTls"],
            json!(true)
        );
    }

    /// SEC-14: « Ne jamais sortir sans le proxy » is on as soon as a proxy is in the settings, until the user turns it
    /// off; without a proxy there is nothing to go through.
    #[test]
    fn never_direct_is_on_by_default_with_a_proxy_and_off_without_one() {
        let mut s = Settings::default();
        assert_eq!(s.proxy_never_direct, None);
        assert!(!s.never_direct());
        s.proxy_url = " http://proxy:3128 ".into();
        assert!(s.never_direct());
        s.proxy_never_direct = Some(false);
        assert!(!s.never_direct());
        s.proxy_never_direct = Some(true);
        s.proxy_url = "  ".into();
        assert!(!s.never_direct());
        let read: Settings = serde_json::from_value(json!({ "proxyNeverDirect": false })).unwrap();
        assert_eq!(read.proxy_never_direct, Some(false));
    }

    /// SEC-10: the settings serialized (their file, the window) hold the proxy's address without its password, and the
    /// password apart only while the keychain refuses it.
    #[test]
    fn the_settings_serialized_never_hold_the_proxys_password_in_its_address() {
        let mut s = Settings {
            proxy_url: "http://ada:secret@proxy:3128".into(),
            ..Default::default()
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["proxyUrl"], json!("http://ada@proxy:3128"));
        assert!(v.get("proxyPasswordInFile").is_none());
        assert!(!v.to_string().contains("secret"));
        s.proxy_password_in_file = "secret".into();
        assert_eq!(
            serde_json::to_value(&s).unwrap()["proxyPasswordInFile"],
            json!("secret")
        );
    }

    #[test]
    fn agents_get_the_task_list_tools_while_the_setting_is_on_and_nothing_else_does() {
        let mut s = Settings::default();
        assert!(s.todo_tools);
        let var = (TODO_TOOLS_VAR.to_string(), "1".to_string());
        assert_eq!(s.agent_env(), vec![var.clone()]);
        // The other Claude Code processes (naming, commit messages, sign-in) have no use for them.
        assert!(s.claude_env().is_empty());
        // Added to the network settings, not instead of them.
        s.proxy_url = "http://proxy:3128".into();
        s.insecure_tls = true;
        assert!(s.agent_env().contains(&var));
        assert!(s.agent_env().len() > 2);
        assert!(!s.claude_env().contains(&var));
        // Off: nothing is added, and no value is forced the other way (the user's environment decides).
        s.todo_tools = false;
        assert_eq!(s.agent_env(), s.claude_env());
        assert!(s.agent_env().iter().all(|(k, _)| k != TODO_TOOLS_VAR));
    }

    #[test]
    fn settings_saved_before_the_pages_switch_have_it_on() {
        let s: Settings = serde_json::from_str(r#"{"sound":false}"#).unwrap();
        assert!(s.agent_pages);
        assert_eq!(serde_json::to_value(&s).unwrap()["agentPages"], json!(true));
        let off: Settings = serde_json::from_str(r#"{"agentPages":false}"#).unwrap();
        assert!(!off.agent_pages);
    }

    #[test]
    fn settings_saved_before_the_browsers_switch_have_it_on() {
        let s: Settings = serde_json::from_str(r#"{"sound":false}"#).unwrap();
        assert!(s.agent_browsers);
        assert_eq!(
            serde_json::to_value(&s).unwrap()["agentBrowsers"],
            json!(true)
        );
        let off: Settings = serde_json::from_str(r#"{"agentBrowsers":false}"#).unwrap();
        assert!(!off.agent_browsers);
    }

    #[test]
    fn settings_saved_before_the_task_list_setting_keep_it_on() {
        let s: Settings = serde_json::from_str(r#"{"sound":false}"#).unwrap();
        assert!(s.todo_tools);
        assert_eq!(serde_json::to_value(&s).unwrap()["todoTools"], json!(true));
        let off: Settings = serde_json::from_str(r#"{"todoTools":false}"#).unwrap();
        assert!(!off.todo_tools);
    }

    #[test]
    fn consecutive_deltas_of_one_item_are_merged_in_order() {
        let ops = vec![
            delta("a", "Bon"),
            delta("a", "jour"),
            delta("b", "x"),
            delta("a", " !"),
            ConvOp::Patch {
                id: "a".into(),
                patch: json!({ "streaming": false }),
            },
            delta("a", "?"),
        ];
        let out = serde_json::to_value(coalesce_ops(ops)).unwrap();
        assert_eq!(
            out,
            json!([
                { "op": "delta", "id": "a", "text": "Bonjour" },
                { "op": "delta", "id": "b", "text": "x" },
                { "op": "delta", "id": "a", "text": " !" },
                { "op": "patch", "id": "a", "patch": { "streaming": false } },
                { "op": "delta", "id": "a", "text": "?" },
            ])
        );
    }

    #[test]
    fn the_models_claude_code_reports_are_read_one_by_one() {
        let reported = json!([
            { "value": "sonnet", "resolvedModel": "claude-sonnet-5-5", "displayName": "Sonnet 5.5" },
            { "value": "odd", "resolvedModel": null },
            "garbage",
            { "value": "bare" },
            { "value": "haiku", "resolvedModel": "claude-haiku-4-5-20251001" },
        ]);
        let values: Vec<String> = ModelInfo::list(&reported)
            .into_iter()
            .map(|m| m.value)
            .collect();
        assert_eq!(values, ["sonnet", "haiku"]);
        assert!(ModelInfo::list(&Value::Null).is_empty());
    }

    #[test]
    fn ui_layout_is_kept_and_defaults_to_classic_for_older_state_files() {
        let ui: UiState =
            serde_json::from_value(json!({ "view": "project", "layout": "split" })).unwrap();
        assert_eq!(serde_json::to_value(&ui).unwrap()["layout"], "split");
        let old: UiState = serde_json::from_value(json!({ "view": "project" })).unwrap();
        assert_eq!(serde_json::to_value(&old).unwrap()["layout"], "");
    }

    #[test]
    fn the_folded_cards_of_the_kanban_are_kept_and_an_older_state_folds_them() {
        let ui: UiState = serde_json::from_value(json!({
            "view": "project",
            "cardsOpen": { "t1": true, "t2": false },
            "cardsFolded": false,
        }))
        .unwrap();
        let back = serde_json::to_value(&ui).unwrap();
        assert_eq!(back["cardsOpen"], json!({ "t1": true, "t2": false }));
        assert_eq!(back["cardsFolded"], false);
        let old: UiState = serde_json::from_value(json!({ "view": "project" })).unwrap();
        assert!(old.cards_open.is_empty());
        assert_eq!(old.cards_folded, None);
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("cardsFolded")
            .is_none());
    }

    #[test]
    fn what_was_saved_before_the_harnesses_runs_on_claude_code() {
        let a: AgentMeta =
            serde_json::from_value(json!({ "id": "a1", "sessionId": "s1" })).unwrap();
        assert_eq!(a.engine, EngineId::CLAUDE);
        let t: Ticket = serde_json::from_value(json!({ "id": "t1", "key": "DEM-1" })).unwrap();
        assert_eq!(t.engine, None);
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        assert_eq!((p.engine, p.engine()), (None, EngineId::CLAUDE));
        // Each harness is kept by its id, and read back.
        for (engine, id) in [
            (EngineId::CLAUDE, "claude"),
            (EngineId::CODEX, "codex"),
            (EngineId::COPILOT, "copilot"),
            (EngineId::CURSOR, "cursor"),
            (EngineId::OPENCODE, "opencode"),
            (EngineId::VIBE, "vibe"),
            (EngineId::AGY, "agy"),
            (EngineId::GEMINI, "gemini"),
        ] {
            assert_eq!(engine.as_str(), id);
            let v = serde_json::to_value(AgentMeta {
                engine,
                ..Default::default()
            })
            .unwrap();
            assert_eq!(v["engine"], json!(id));
            assert_eq!(
                serde_json::from_value::<AgentMeta>(v).unwrap().engine,
                engine
            );
            let v = serde_json::to_value(Ticket {
                engine: Some(engine),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(v["engine"], json!(id));
            assert_eq!(
                serde_json::from_value::<Ticket>(v).unwrap().engine,
                Some(engine)
            );
            let v = serde_json::to_value(Project {
                engine: Some(engine),
                ..p.clone()
            })
            .unwrap();
            assert_eq!(
                serde_json::from_value::<Project>(v).unwrap().engine(),
                engine
            );
        }
    }

    #[test]
    fn tickets_and_worktrees_saved_before_existing_branches_still_load() {
        let t: Ticket = serde_json::from_value(json!({ "id": "t1", "key": "DEM-1" })).unwrap();
        assert_eq!(t.branch, "");
        let t: Ticket =
            serde_json::from_value(json!({ "id": "t1", "branch": "feat/login" })).unwrap();
        assert_eq!(t.branch, "feat/login");
        // An agent's worktree made before them has its own branch.
        let wt: Worktree = serde_json::from_value(
            json!({ "path": "C:/demo/.claude/worktrees/x", "branch": "escouade/x", "baseBranch": "main" }),
        )
        .unwrap();
        assert!(!wt.existing);
        let kept: Worktree = serde_json::from_value(json!({
            "path": "C:/demo/.claude/worktrees/x", "branch": "feat/x", "baseBranch": "main", "existing": true
        }))
        .unwrap();
        assert!(kept.existing);
        assert_eq!(serde_json::to_value(&kept).unwrap()["existing"], true);
    }

    #[test]
    fn projects_agents_and_states_saved_before_the_board_still_load() {
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        assert_eq!(p.worktree_copy, vec![".env*".to_string()]);
        assert!(p.worktree_setup.is_empty() && p.worktree_teardown.is_empty());
        assert_eq!(p.board, BoardSettings::default());
        assert_eq!(
            (
                p.board.action.as_str(),
                p.board.strategy.as_str(),
                p.board.conflict.as_str()
            ),
            ("merge", "squash", "ask")
        );
        assert_eq!((p.board.max_parallel, p.board.next_number), (2, 1));
        assert!(p.board.autopilot && p.board.cleanup && p.board.conventional);
        assert!(!p.board.tests_first && !p.board.draft);
        let a: AgentMeta = serde_json::from_value(json!({ "id": "a1", "name": "x" })).unwrap();
        assert_eq!((a.ticket_id, a.port_base, a.recipe), (None, None, None));
        let s: PersistedState = serde_json::from_value(json!({ "projects": [] })).unwrap();
        assert!(s.tickets.is_empty());
    }

    #[test]
    fn a_project_saved_before_the_commit_choice_has_its_agent_write_the_commits() {
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        assert_eq!(p.commit_mode, CommitMode::Agent);
        let direct = Project {
            commit_mode: CommitMode::Direct,
            ..p
        };
        let v = serde_json::to_value(&direct).unwrap();
        assert_eq!(v["commitMode"], json!("direct"));
        let back: Project = serde_json::from_value(v).unwrap();
        assert_eq!(back.commit_mode, CommitMode::Direct);
    }

    #[test]
    fn a_project_saved_before_the_preferred_account_goes_to_any_account() {
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        // Empty: « Automatique ».
        assert_eq!(p.account, "");
        let pro = Project {
            account: "pro".into(),
            ..p
        };
        let v = serde_json::to_value(&pro).unwrap();
        assert_eq!(v["account"], json!("pro"));
        let back: Project = serde_json::from_value(v).unwrap();
        assert_eq!(back.account, "pro");
    }

    #[test]
    fn a_project_saved_before_the_worktrees_settings_keeps_its_folder_and_its_prefixes() {
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        assert_eq!(
            (
                p.worktree_dir.as_str(),
                p.agent_branch_prefix.as_str(),
                p.ticket_branch_prefix.as_str()
            ),
            ("", "escouade/", "ticket/")
        );
        assert_eq!(
            p.worktrees_root(),
            std::path::Path::new("C:/demo")
                .join(".claude")
                .join("worktrees")
        );
        let own = Project {
            worktree_dir: "../demo-worktrees".into(),
            agent_branch_prefix: String::new(),
            ticket_branch_prefix: "gg/".into(),
            ..p
        };
        let v = serde_json::to_value(&own).unwrap();
        assert_eq!(
            (
                &v["worktreeDir"],
                &v["agentBranchPrefix"],
                &v["ticketBranchPrefix"]
            ),
            (&json!("../demo-worktrees"), &json!(""), &json!("gg/"))
        );
        // An emptied prefix stays empty: the name alone.
        let back: Project = serde_json::from_value(v).unwrap();
        assert_eq!(back.agent_branch_prefix, "");
        assert_eq!(
            back.worktrees_root(),
            std::path::Path::new("C:/demo-worktrees")
        );
    }

    #[test]
    fn what_holds_the_autopilot_back_is_kept_by_account_and_an_older_state_gives_it_to_principal() {
        // Saved before the accounts: the pauses of the only account there was.
        let old: Hold =
            serde_json::from_value(json!({ "limitUntil": 5, "lifted": [null, 7] })).unwrap();
        assert!(old.accounts.is_empty());
        assert_eq!(
            old.of("principal"),
            AccountHold {
                limit_until: Some(5),
                lifted: [None, Some(7)],
                ..Default::default()
            }
        );
        assert_eq!(old.of("pro"), AccountHold::default());
        // The other accounts' beside them, by id.
        let mut hold = old.clone();
        hold.accounts.insert(
            "pro".into(),
            AccountHold {
                limit_until: Some(9),
                lifted: [Some(3), None],
                ..Default::default()
            },
        );
        let v = serde_json::to_value(&hold).unwrap();
        assert_eq!(v["limitUntil"], json!(5));
        assert_eq!(
            v["accounts"],
            json!({ "pro": { "limitUntil": 9, "lifted": [3, null] } })
        );
        assert_eq!(serde_json::from_value::<Hold>(v).unwrap(), hold);
        // Saved with only part of it.
        let part: Hold = serde_json::from_value(json!({ "accounts": { "pro": {} } })).unwrap();
        assert_eq!(part.of("pro"), AccountHold::default());
    }

    #[test]
    fn an_agent_saved_before_recipes_were_approved_loads_with_nothing_approved() {
        // A state.json of 1.5: the agent has a recipe, and no approval was ever asked.
        let s: PersistedState = serde_json::from_value(json!({
            "agents": [{
                "id": "a1",
                "name": "x",
                "recipe": { "prepare": [], "processes": [{ "name": "web", "command": "node web.js" }], "open": "" }
            }]
        }))
        .unwrap();
        assert!(s.agents[0].recipe.is_some());
        assert_eq!(s.agents[0].approved_recipe, None);
        assert_eq!(s.agents[0].approved_isola, None);
    }

    #[test]
    fn an_agent_saved_before_copies_has_no_session_to_fork() {
        // A state.json of 1.5: an agent with a session of its own, and no copy ever made.
        let s: PersistedState = serde_json::from_value(json!({
            "agents": [{ "id": "a1", "name": "x", "sessionId": "s1" }]
        }))
        .unwrap();
        let a = &s.agents[0];
        assert_eq!(a.session_id.as_deref(), Some("s1"));
        // No entry recorded yet: a copy made before its next turn forks its whole session.
        assert_eq!(
            (&a.fork_of, &a.fork_at, &a.last_entry),
            (&None, &None, &None)
        );
        // A copy's are saved with it, in camel case.
        let copy = AgentMeta {
            fork_of: Some("s1".into()),
            fork_at: Some("e1".into()),
            last_entry: Some("e2".into()),
            ..Default::default()
        };
        let v = serde_json::to_value(&copy).unwrap();
        assert_eq!(
            (&v["forkOf"], &v["forkAt"], &v["lastEntry"]),
            (&json!("s1"), &json!("e1"), &json!("e2"))
        );
        let back: AgentMeta = serde_json::from_value(v).unwrap();
        assert_eq!(
            (
                back.fork_of.as_deref(),
                back.fork_at.as_deref(),
                back.last_entry.as_deref()
            ),
            (Some("s1"), Some("e1"), Some("e2"))
        );
    }

    #[test]
    fn the_approved_recipe_is_saved_with_the_agent_and_travels_in_camel_case() {
        let recipe = TestRecipe {
            prepare: vec![RecipeStep {
                command: "npm install".into(),
                dir: "web".into(),
            }],
            open: "http://localhost:4111".into(),
            ..Default::default()
        };
        let state = PersistedState {
            agents: vec![AgentMeta {
                id: "a1".into(),
                recipe: Some(recipe.clone()),
                approved_recipe: Some(recipe.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let saved = serde_json::to_string_pretty(&state).unwrap();
        let back: PersistedState = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.agents[0].approved_recipe, Some(recipe));
        let sent = serde_json::to_value(&state.agents[0]).unwrap();
        assert_eq!(
            sent["approvedRecipe"]["prepare"][0]["command"],
            "npm install"
        );
    }

    #[test]
    fn a_projects_worktree_steps_travel_in_camel_case() {
        let p: Project = serde_json::from_value(json!({
            "id": "p1", "name": "demo", "path": "C:/demo", "color": "red",
            "worktreeSetup": [{ "id": "s1", "command": "npm ci", "shell": "pwsh", "cwd": "web" }],
            "worktreeTeardown": [{ "command": "docker compose down" }],
        }))
        .unwrap();
        assert_eq!(
            p.worktree_setup,
            [WorktreeStep {
                id: "s1".into(),
                command: "npm ci".into(),
                shell: "pwsh".into(),
                cwd: "web".into(),
            }]
        );
        assert_eq!(p.worktree_teardown[0].command, "docker compose down");
        let sent = serde_json::to_value(&p).unwrap();
        assert_eq!(sent["worktreeSetup"][0]["cwd"], "web");
        assert_eq!(sent["worktreeTeardown"][0]["shell"], "");
    }

    #[test]
    fn a_ticket_and_a_recipe_travel_in_camel_case() {
        let t = Ticket {
            id: "t1".into(),
            key: "ATL-42".into(),
            max_loops: 5,
            column: Column::Review,
            agent_id: Some("a1".into()),
            ..Default::default()
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(
            (
                v["maxLoops"].clone(),
                v["column"].clone(),
                v["agentId"].clone()
            ),
            (json!(5), json!("review"), json!("a1"))
        );
        // As the agent writes it, in French (a port may come as a number)…
        let r: TestRecipe = serde_json::from_value(json!({
            "preparation": [{ "commande": "npm install", "dossier": "web" }],
            "processus": [{ "nom": "api", "commande": "npm run dev", "env": { "PORT": 4110 },
                            "url": "http://localhost:4110" }],
            "ouvrir": "http://localhost:4111/connexion"
        }))
        .unwrap();
        assert_eq!(r.prepare[0].dir, "web");
        assert_eq!(r.processes[0].env["PORT"], "4110");
        assert_eq!(r.open, "http://localhost:4111/connexion");
        // …sent to the window in English.
        let sent = serde_json::to_value(&r).unwrap();
        assert_eq!(sent["processes"][0]["name"], "api");
        assert_eq!(sent["prepare"][0]["command"], "npm install");
    }

    #[test]
    fn a_ticket_saved_before_the_progress_still_loads_and_keeps_it_in_english() {
        let t: Ticket = serde_json::from_value(json!({ "id": "t1", "key": "ATL-42" })).unwrap();
        assert!(t.progress.is_empty());
        // As the agent names it, in French…
        let t: Ticket =
            serde_json::from_value(json!({ "id": "t1", "avancement": ["a", "b"] })).unwrap();
        assert_eq!(t.progress, ["a", "b"]);
        // …and as it is saved and sent to the window.
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["progress"], json!(["a", "b"]));
        assert!(v.get("avancement").is_none());
        let back: Ticket = serde_json::from_value(v).unwrap();
        assert_eq!(back, t);
        // A new ticket has none to show.
        assert_eq!(
            serde_json::to_value(Ticket::default()).unwrap()["progress"],
            json!([])
        );
    }

    #[test]
    fn what_was_saved_before_the_integrations_still_loads_with_their_defaults() {
        let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
        assert_eq!(s.integrations, IntegrationSettings::default());
        assert!(s.integrations.sync_states && s.integrations.extract_criteria);
        assert!(!s.integrations.auto_import && !s.integrations.loop_comments);
        assert_eq!(
            (
                s.integrations.import_label.as_str(),
                s.integrations.import_every
            ),
            ("claude-ready", 15)
        );
        let p: Project = serde_json::from_value(
            json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" }),
        )
        .unwrap();
        assert!(p.integrations.links.is_empty());
        assert_eq!(p.integrations.comments, [Column::Review, Column::Done]);
        let t: Ticket = serde_json::from_value(json!({ "id": "t1", "key": "ATL-42" })).unwrap();
        assert_eq!(t.external, None);
    }

    #[test]
    fn a_links_states_travel_by_column_and_an_external_ref_in_camel_case() {
        let mut states = BTreeMap::new();
        states.insert(
            Column::Doing,
            ExternalState {
                id: "3".into(),
                name: "In Progress".into(),
            },
        );
        let link = SourceLink {
            account: "jira-1".into(),
            service: Service::JIRA,
            container: "ATL".into(),
            name: "Atlas".into(),
            states,
        };
        let v = serde_json::to_value(&link).unwrap();
        assert_eq!(v["service"], "jira");
        assert_eq!(v["states"]["doing"]["name"], "In Progress");
        let back: SourceLink = serde_json::from_value(v).unwrap();
        assert_eq!(back, link);
        let r = ExternalRef {
            service: Service::GITHUB,
            id: "42".into(),
            key: "#42".into(),
            container: "acme/api".into(),
            url: "https://github.com/acme/api/issues/42".into(),
            error: None,
            account: String::new(),
        };
        let t = serde_json::to_value(Ticket {
            external: Some(r),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(t["external"]["service"], "github");
        assert_eq!(t["external"]["container"], "acme/api");
    }

    #[test]
    fn a_ticket_saved_before_its_loops_were_counted_still_loads_with_none() {
        let t: Ticket =
            serde_json::from_value(json!({ "id": "t1", "key": "ATL-42", "iteration": 3 })).unwrap();
        assert_eq!((t.loops, t.iteration), (0, 3));
        let v = serde_json::to_value(Ticket {
            loops: 4,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["loops"], json!(4));
    }

    #[test]
    fn a_ticket_done_before_1_7_loads_with_the_outcome_of_its_card_only() {
        // A state.json of 1.6: its done tickets have an `outcome` and no other language of it.
        let s: PersistedState = serde_json::from_value(json!({
            "projects": [],
            "tickets": [{
                "id": "t1", "projectId": "p1", "key": "DEM-1", "column": "done",
                "outcome": "⤵ Mergé dans main · squash"
            }]
        }))
        .unwrap();
        let t = &s.tickets[0];
        assert_eq!(
            (t.outcome.as_deref(), t.outcome_claude.as_deref()),
            (Some("⤵ Mergé dans main · squash"), None)
        );
        // Saved from now on with both, and read back.
        let v = serde_json::to_value(Ticket {
            outcome: Some("⤵ Mergé dans main · squash".into()),
            outcome_claude: Some("⤵ Merged into main · squash".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["outcomeClaude"], json!("⤵ Merged into main · squash"));
        let back: Ticket = serde_json::from_value(v).unwrap();
        assert_eq!(
            back.outcome_claude.as_deref(),
            Some("⤵ Merged into main · squash")
        );
    }

    #[test]
    fn a_ticket_done_before_1_8_has_no_merge_commit_and_one_kept_is_saved_and_read_back() {
        // A state.json of 1.7: its done tickets have an `outcome` and no commit.
        let s: PersistedState = serde_json::from_value(json!({
            "projects": [],
            "tickets": [{
                "id": "t1", "projectId": "p1", "key": "DEM-1", "column": "done",
                "outcome": "⤵ Mergé dans main · squash"
            }]
        }))
        .unwrap();
        assert_eq!(s.tickets[0].outcome_commit, None);
        let v = serde_json::to_value(Ticket {
            outcome_commit: Some("0a1b2c".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["outcomeCommit"], json!("0a1b2c"));
        let back: Ticket = serde_json::from_value(v).unwrap();
        assert_eq!(back.outcome_commit.as_deref(), Some("0a1b2c"));
    }

    #[test]
    fn a_ticket_saved_before_its_files_still_loads_with_none_and_always_tells_its_files() {
        // A state.json of 1.7: its tickets have images, and no `files`.
        let s: PersistedState = serde_json::from_value(json!({
            "projects": [],
            "tickets": [{ "id": "t1", "projectId": "p1", "key": "DEM-1", "column": "todo" }]
        }))
        .unwrap();
        assert!(s.tickets[0].files.is_empty());
        // The window reads `ticket.files.map(…)`: the field is there even when empty.
        let v = serde_json::to_value(&s.tickets[0]).unwrap();
        assert_eq!(v["files"], json!([]));
        let v = serde_json::to_value(Ticket {
            files: vec![TicketFile {
                name: "rapport.xlsx".into(),
                file: "4f2a9c01/rapport.xlsx".into(),
                size: 4096,
            }],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            v["files"],
            json!([{ "name": "rapport.xlsx", "file": "4f2a9c01/rapport.xlsx", "size": 4096 }])
        );
        let back: Ticket = serde_json::from_value(v).unwrap();
        assert_eq!(back.files[0].file, "4f2a9c01/rapport.xlsx");
    }

    #[test]
    fn a_state_saved_before_dependencies_still_loads_with_tickets_waiting_for_none() {
        // A state.json of 1.5: its tickets have no `after`.
        let s: PersistedState = serde_json::from_value(json!({
            "projects": [],
            "tickets": [{ "id": "t1", "projectId": "p1", "key": "DEM-1", "column": "todo" }]
        }))
        .unwrap();
        assert!(s.tickets[0].after.is_empty());
        let v = serde_json::to_value(Ticket {
            after: vec!["t2".into(), "t3".into()],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["after"], json!(["t2", "t3"]));
        let back: Ticket = serde_json::from_value(v).unwrap();
        assert_eq!(back.after, ["t2", "t3"]);
    }

    #[test]
    fn a_null_env_or_a_null_value_in_it_does_not_spoil_the_recipe() {
        let r: TestRecipe = serde_json::from_value(json!({
            "processus": [
                { "nom": "web", "commande": "npm run dev", "env": null },
                { "nom": "api", "commande": "npm start",
                  "env": { "PORT": 4110, "DEBUG": null, "NAME": "x" } }
            ]
        }))
        .unwrap();
        assert!(r.processes[0].env.is_empty());
        let env = &r.processes[1].env;
        assert_eq!(
            (env.len(), env["PORT"].as_str(), env["NAME"].as_str()),
            (2, "4110", "x")
        );
    }

    #[test]
    fn a_null_text_or_list_in_the_recipe_is_an_absent_one() {
        let r: TestRecipe = serde_json::from_value(json!({
            "preparation": [{ "commande": "npm install", "dossier": null },
                            { "commande": null, "dossier": "web" }],
            "processus": [{ "nom": null, "commande": "npm run dev", "dossier": null,
                            "env": null, "url": null }],
            "ouvrir": null
        }))
        .unwrap();
        assert_eq!(
            r.prepare,
            [
                RecipeStep {
                    command: "npm install".into(),
                    dir: String::new()
                },
                RecipeStep {
                    command: String::new(),
                    dir: "web".into()
                }
            ]
        );
        let p = &r.processes[0];
        assert_eq!(p.command, "npm run dev");
        assert!(p.name.is_empty() && p.dir.is_empty() && p.url.is_empty() && p.env.is_empty());
        assert!(r.open.is_empty());
        // The lists themselves may be null.
        let r: TestRecipe = serde_json::from_value(json!({
            "preparation": null, "processus": null, "ouvrir": null
        }))
        .unwrap();
        assert_eq!(r, TestRecipe::default());
        // The English names the window sends back are as tolerant.
        let r: TestRecipe = serde_json::from_value(json!({
            "prepare": null, "processes": [{ "name": null, "url": null }], "open": null
        }))
        .unwrap();
        assert_eq!(r.processes, [RecipeProcess::default()]);
    }
}

#[cfg(test)]
mod run_command_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projects_saved_before_launch_commands_still_load() {
        let p: Project = serde_json::from_value(json!({
            "id": "p1", "name": "demo", "path": "C:/demo", "color": "red"
        }))
        .unwrap();
        assert!(p.run_commands.is_empty());
        let with = json!({ "id": "p1", "name": "demo", "path": "C:/demo", "color": "red",
            "runCommands": [{ "id": "c1", "name": "Front", "command": "npm run dev", "shell": "pwsh", "cwd": "web" }] });
        let p: Project = serde_json::from_value(with.clone()).unwrap();
        assert_eq!(p.run_commands[0].cwd, "web");
        // Saved again with no address to open, in a page (ESC-560).
        let mut again = with["runCommands"].clone();
        again[0]["url"] = json!("");
        again[0]["openIn"] = json!("page");
        assert_eq!(serde_json::to_value(&p).unwrap()["runCommands"], again);
    }

    // ----- INT-3: an open harness id, kept as it was -----

    #[test]
    fn a_harness_id_is_kept_as_the_string_it_was_as_an_enumeration() {
        let ids = [
            (EngineId::CLAUDE, "claude"),
            (EngineId::CODEX, "codex"),
            (EngineId::COPILOT, "copilot"),
            (EngineId::CURSOR, "cursor"),
            (EngineId::OPENCODE, "opencode"),
            (EngineId::VIBE, "vibe"),
            (EngineId::AGY, "agy"),
            (EngineId::GEMINI, "gemini"),
        ];
        for (id, text) in ids {
            assert_eq!(serde_json::to_value(id).unwrap(), json!(text));
            assert_eq!(serde_json::from_value::<EngineId>(json!(text)).unwrap(), id);
            assert_eq!(id.as_str(), text);
            assert_eq!(EngineId::new(text), id);
        }
        assert_eq!(EngineId::default(), EngineId::CLAUDE);
    }

    #[test]
    fn a_harness_id_this_version_does_not_have_is_read_and_written_back_as_it_was() {
        let later: EngineId = serde_json::from_value(json!("hermes")).unwrap();
        assert_eq!(later.as_str(), "hermes");
        assert_eq!(later.to_string(), "hermes");
        assert_eq!(later, EngineId::new("hermes"));
        assert_ne!(later, EngineId::CLAUDE);
        assert_eq!(serde_json::to_value(later).unwrap(), json!("hermes"));
        // No id: refused, as the enumeration refused it.
        assert!(serde_json::from_value::<EngineId>(json!("")).is_err());
        assert!(serde_json::from_value::<EngineId>(json!(3)).is_err());
    }

    #[test]
    fn an_agent_a_ticket_or_a_project_on_a_harness_this_version_lacks_is_read_and_kept() {
        // An agent of 1.7 (no harness: Claude Code), of 2.1 (Codex), of a later version (one this
        // version does not have, kept as it is).
        let old: AgentMeta =
            serde_json::from_value(json!({"id": "a1", "projectId": "p1"})).unwrap();
        assert_eq!(old.engine, EngineId::CLAUDE);
        let codex: AgentMeta =
            serde_json::from_value(json!({"id": "a2", "projectId": "p1", "engine": "codex"}))
                .unwrap();
        assert_eq!(codex.engine, EngineId::CODEX);
        let later: AgentMeta =
            serde_json::from_value(json!({"id": "a3", "projectId": "p1", "engine": "hermes"}))
                .unwrap();
        assert_eq!(later.engine.as_str(), "hermes");
        assert_eq!(
            serde_json::to_value(&later).unwrap()["engine"],
            json!("hermes")
        );
        let ticket: Ticket = serde_json::from_value(json!({
            "id": "t1", "projectId": "p1", "key": "ATL-1", "engine": "hermes"
        }))
        .unwrap();
        assert_eq!(ticket.engine.map(EngineId::as_str), Some("hermes"));
        assert_eq!(
            serde_json::to_value(&ticket).unwrap()["engine"],
            json!("hermes")
        );
        let project: Project = serde_json::from_value(json!({
            "id": "p1", "name": "P", "path": "/p", "color": "red", "engine": "hermes"
        }))
        .unwrap();
        assert_eq!(project.engine.map(EngineId::as_str), Some("hermes"));
        assert_eq!(
            serde_json::to_value(&project).unwrap()["engine"],
            json!("hermes")
        );
    }
}

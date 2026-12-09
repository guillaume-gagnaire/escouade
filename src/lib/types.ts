// Mirrors the Rust types in src-tauri/src/model.rs.

import type { ThemeChoice } from './appearance';
import type { Lang } from './i18n/locale.svelte';
import type { PaneLayout } from './panes';
import type { PrSeen } from './prnew';

export type AgentStatus = 'idle' | 'running' | 'waiting' | 'done' | 'error';

/** « Serveurs MCP des agents »: `all`, the user's own with Escouade's; `escouade`, Escouade's alone (Claude Code only). */
export type AgentsMcp = 'all' | 'escouade';

/** Who among the agents answers another agent's permissions and questions (ESC-423). */
export type AgentsAnswer = 'nobody' | 'chef' | 'all';

/** « Mettre à jour tout seuls » (ESC-700). */
export type PluginsAutoUpdate = 'never' | 'escouade' | 'verified';

export interface Settings {
  claudePath: string;
  sound: boolean;
  osNotifications: boolean;
  /** « Me prévenir pour »: what the chime and the system notifications are for. */
  notifyFor: NotifyFor;
  /** « Résumé de la boîte « À toi » » (ESC-513): how often its summary tells, never one alert per request. */
  inboxSummary: InboxSummary;
  idleStopMinutes: number;
  /** « Taille maximale d'un fichier joint », in MB: 0 = no limit. */
  attachMaxMb: number;
  /** « Avertir au-delà de », in MB: a file this big is attached with a warning; 0 = never. */
  attachWarnMb: number;
  /** « Joindre le fichier d'origine »: a file dropped is attached where it is, not copied (when its path is known). */
  attachOrigin: boolean;
  /** « Texte de plus de 256 Ko »: sent by its path like any file, or refused. */
  attachBigText: 'path' | 'refuse';
  /** « Purger les copies après », in days: 0 = kept as long as their owner (agent, project, ticket). */
  attachKeepDays: number;
  /** « Délai avant l’envoi pendant un tour », in seconds (0: off). */
  midTurnDelaySecs: number;
  pwshPath: string;
  bashPath: string;
  wslDistro: string;
  /** The proxy's address, without its password: the keychain keeps it, the backend puts it back (SEC-10). */
  proxyUrl: string;
  /** « Ne jamais sortir sans le proxy » (SEC-14): null until the user sets it, on with a proxy (`neverDirect`). */
  proxyNeverDirect: boolean | null;
  noProxy: string;
  proxyTerminals: boolean;
  /** « Mode hors ligne » (ESC-596): the updates, the store, the revocation list and the statistics stop. */
  offline?: boolean;
  /** « Ignorer la vérification des certificats TLS »: through the proxy alone, nothing without one (SEC-07). */
  insecureTls: boolean;
  /** « Autorités de certification supplémentaires »: a `.pem` file trusted as well as the system's store; empty, none. */
  extraCaFile: string;
  /** « Autoriser le mode Bypass » (SEC-09): off, no agent goes in `bypassPermissions`. Settled at the first start. */
  allowBypass: boolean | null;
  /** « Mode par défaut des agents », chosen at the first start (SEC-09); empty: not answered yet. */
  agentMode: string;
  /** Send "continue" by itself to an agent stopped by the usage limit, once the quota resets. */
  autoResume: boolean;
  /** « Reprendre les agents coupés par un arrêt brutal » (ESC-81). */
  resumeAfterCrash: boolean;
  /** « Reprendre sur un autre compte un agent de ticket arrêté par la limite »: such an agent goes on by itself on another usable account, rather than wait for its own to reset. */
  switchOnLimit: boolean;
  /** « Continuer sur le harness suivant quand tous les comptes d’un harness sont épuisés »: an agent whose harness is spent for its project goes on by itself on the next fallback harness (a handover). Off by default. */
  handoverOnLimit: boolean;
  /** « Modèle de passation », by harness: the model an agent handed over to it runs on; absent: its best (the first of its menu). */
  handoverModels: Partial<Record<EngineId, string>>;
  /** The models marked as favorites, by harness, in the order they were marked: first in the composer's menu. */
  favoriteModels?: Partial<Record<EngineId, string[]>>;
  /** « Pause au-delà du quota », in percent (80, 90, 95 or 100): no ticket of any board starts while the 5-hour or the weekly window is used this much. */
  quotaPause: number;
  /** « Changer de compte à » (ESC-148): 80, 90, 95, or 100 for « À la limite » (nothing moves before the limit). */
  switchAt: number;
  /** « Installer les mises à jour automatiquement »: the app restarts by itself for an update once at rest. */
  autoUpdate: boolean;
  /** « Recevoir les versions bêta » (ESC-374): off by default; off, a version with a suffix (`2.2.0-beta.1`) is never offered. */
  betaUpdates: boolean;
  /** « Statistiques d’usage »: null until the user answered the question of the first start. */
  telemetry: boolean | null;
  /** What the external ticket systems' links do (their accounts are kept apart, with their secrets). */
  integrations: IntegrationSettings;
  /** « Récupérer automatiquement (git fetch) » (ESC-561): for every project, each one may say its own (`Project.gitFetch`). */
  gitFetch: GitFetchSettings;
  /** « Langue de l’interface »: the system's (French when it is, English otherwise), or a language of its own. */
  language: 'system' | Lang;
  /** « Langue des textes rédigés par Claude »: the interface's, or a language of its own. */
  claudeLanguage: 'ui' | Lang;
  /** « Modèle des textes rédigés »: the harness the texts written by a model go to; null, or one not found: Claude Code
   * when it is found (its Haiku), else the first found (`writerOf`). */
  writerEngine: EngineId | null;
  /** The model of the texts, for a harness that takes the one Escouade chooses (OpenCode: `<provider>/<model>`); empty: its default one. */
  writerModel?: string;
  /** The accounts of every harness, in the order new agents try them; Principal (id "principal") always among them. */
  accounts: Account[];
  /**
   * « Ordre des harness »: every harness once. It gives a project its fallback harnesses after its default one, and the order
   * of the groups of « Comptes ». Changed by `engine_order_set`, not by the settings modal's draft.
   */
  engineOrder?: EngineId[];
  /** « Les agents peuvent piloter Escouade »: the MCP server runs, given to the agents and declared in each active account of every harness installed. Changed by `mcp_set_enabled`, not by the settings modal's draft. */
  mcpEnabled: boolean;
  /** « Les agents peuvent répondre aux demandes des autres agents » (ESC-423): nobody by default. */
  agentsAnswer?: AgentsAnswer;
  /** « Agents et navigateurs » (ESC-669), under « Les agents peuvent piloter Escouade »: the tools of the browsers answer the agents (`list_browsers`, `read_browser`). On unless false. */
  agentBrowsers?: boolean;
  /** « Pages des agents » (ESC-673), under « Les agents peuvent piloter Escouade »: `show_page`, `get_page` and `close_page` are offered to the agents. On unless false. */
  agentPages?: boolean;
  /** « Garder les fichiers des demandes closes », in days: 7, 30 (by default) or 90. */
  inboxKeepDays?: number;
  /** The port of the MCP server on 127.0.0.1 (0 until its first start): the backend's own. */
  mcpPort: number;
  /** « Les agents tiennent une liste de tâches »: Claude Code's task list tools are on for the agents that start, so their progress can be shown (`Agent.plan`). */
  todoTools: boolean;
  /** « Mettre à jour Claude Code automatiquement »: Escouade runs `claude update` at its start then once a day, apart from its agents, each `claude` it launches having its own update off (ESC-133). */
  claudeSelfUpdate: boolean;
  /** « Ouvrir les nouveaux agents dans l'interface de Claude Code »: a new agent (not a ticket's) starts in the Claude Code view. */
  terminalView: boolean;
  /** « Remote control pour tous les agents »: every agent of every project is reachable from claude.ai and the Claude app, unless set apart by hand (`Agent.remoteOff`). */
  remoteControlAll: boolean;
  /** « Process gardés au plus » (ESC-417): how many live processes of agents that are not active the remote control keeps; beyond, the least recently active stop, their remote session kept. 8 by default. */
  remoteKeepMax: number;
  /** « Serveurs MCP des agents » (ESC-417): all of the user's (by default), or Escouade's alone, which Claude Code is told by `--strict-mcp-config`. */
  agentsMcp: AgentsMcp;
  /** « Nouveaux projets privés »: a project added is private (`Project.private`) from the start. */
  privateProjects: boolean;
  /** « Thème »: Système (the system's, and its changes), Clair or Sombre; applied at once, the window with it (lib/appearance.ts). */
  theme: ThemeChoice;
  /** « Couleurs » (PLG-7): the theme of a plugin the window takes, `<plugin id>/<theme id>`; empty or absent, Escouade's (lib/plugin-theme.svelte.ts). */
  pluginTheme?: string;
  /** « N'installer que des versions vérifiées » (STORE-9): a version of the store without the seal is refused. */
  pluginsVerifiedOnly?: boolean;
  /**
   * « Mettre à jour tout seuls » (ESC-700): `never` (the default), `escouade` (`dev.escouade.*` alone) or `verified` (every
   * plugin): the updates of the store, verified, that ask for nothing more install by themselves.
   */
  pluginsAutoUpdate?: PluginsAutoUpdate;
  /**
   * « Harness des plugins tiers » (SEC-01, ESC-589): `ask`, a harness a third party describes asks at its first launch,
   * its whole command said; `refuse`, none runs.
   */
  thirdPartyHarnesses?: 'ask' | 'refuse';
  /** « Zoom de l’interface », in percent (`ZOOM_LEVELS`): the WebView's zoom, text, spacing and icons together. */
  uiZoom: number;
  /** « Taille du texte des terminaux », in CSS pixels before the zoom. */
  terminalFontSize: number;
  /**
   * « Projection des quotas »: after each quota, where it would end at the pace used so far (« → 64 % »), in the status
   * bar past 80 % (`alert`) or always, or nowhere (`off`). Read through `projectionMode`, which takes the switch of before
   * 2.0.2 (a boolean) too.
   */
  quotaProjection: QuotaProjection;
  /** « Économies du cache dans la barre d’état » (ESC-421): what the agents' cache saved today, after the day's cost; off by default. */
  cacheSavingsInBar: boolean;
  /** « Taille du texte de l’éditeur », in CSS pixels before the zoom. */
  editorFontSize: number;
  /** The width of the projects’ rail chosen by its edge (ESC-168), in CSS pixels; 0 (or absent) is its usual width. */
  railWidth?: number;
  /** The width of the sidebar (agents, Kanban) chosen by its edge (ESC-204), in CSS pixels; 0 (or absent) is its usual width. */
  sideWidth?: number;
  /** The width of the side panel (Git, history, workflow, PR and CI) beside the conversation, chosen by its left edge (ESC-659); 0 (or absent) is its usual width. */
  panelWidth?: number;
  /** The same docked side by side (ESC-659); 0 (or absent) is its usual share of the work. */
  splitPanelWidth?: number;
  /** « Ton nom » (ESC-190): written in the tickets shared with the team. Absent from the window’s tests made before it. */
  userName?: string;
  /** The id beside the name: from the git e-mail, else drawn once. */
  userId?: string;
  /** The first launch’s window asking the name was shown. */
  nameAsked?: boolean;
  /** « Ton nom » emptied on purpose in the settings (ESC-243): its field is no longer filled from git. */
  userNameCleared?: boolean;
  /** « Voix »: the dictation. */
  voice: VoiceSettings;
  /** « Overseer » (ESC-462): the agent that drives every project but the private ones. Absent from the tests made before it. */
  overseer?: OverseerSettings;
  /** « Fonctionnalités » (F-1, ESC-550): each whole feature on or off; null until the core settled them (`lib/features.ts`). */
  features?: Features | null;
  /** What the installation used when it was updated to the version that brought them: the backend's alone. */
  featuresUsed?: FeatureUse[];
  /** « Serveurs de langage » (ESC-446), by the id of the server: on or off, its path, its arguments. */
  languageServers?: Record<string, LanguageServerSetting>;
  /** The projects trusted with their own language servers: the backend’s (`lsp_trust`), never saved from the window. */
  languageServersTrusted?: string[];
  /**
   * « Extensions permises de l’éditeur » (ESC-481): VS Code’s `extensions.allowed`, by publisher or by extension; null
   * allows them all. Crossed by the core with each project’s `.escouade.yml`, the team’s and the managed device’s.
   */
  extensionsAllowed?: Record<string, unknown> | null;
  /** The projects each invitation of a team chose (TU-6), by invitation id: opened to the newcomer once let in. */
  teamInviteProjects?: Record<string, { team: string; projects: string[]; at: number }>;
}

/** A language server’s settings (ESC-446); what is left out is the catalog’s. */
export interface LanguageServerSetting {
  enabled?: boolean | null;
  /** Empty: found. An absolute path, or the name of a program of the PATH. */
  path?: string;
  args?: string[] | null;
}

/** Where a language server was found. */
export type LspOrigin = 'manual' | 'projectFile' | 'nodeModules' | 'path' | 'standard';

/** Why it was not. */
export type LspNotFound = { kind: 'manual'; path: string } | { kind: 'projectFile'; path: string } | { kind: 'absent'; install: string };

/** A server of the catalog, for a project (`lsp_servers`). */
export interface LspStatus {
  id: string;
  name: string;
  languages: string[];
  enabled: boolean;
  enabledBy: 'project' | 'app' | 'default';
  found: { program: string; origin: LspOrigin } | null;
  missing: LspNotFound | null;
  install: string;
  args: string[];
  /** The repository chose what runs: asked to the user first. */
  ofProject: boolean;
  /** It runs code of the project (rust-analyzer, typescript-language-server, gopls): asked to the user first too. */
  runsProjectCode: boolean;
  /** It waits for the project’s trust to start in it: `ofProject` or `runsProjectCode`. */
  needsTrust: boolean;
  /** What it would run is trusted: the project, or the agent’s worktree it runs in. */
  trusted: boolean;
  /** It runs in an agent’s worktree: what the agent wrote there waits for that worktree’s trust, never the project’s (ESC-648). */
  worktree: boolean;
}

export type LspState = 'starting' | 'running' | 'restarting' | 'failed' | 'stopped';

/** A server running (`lsp_running`, the event `lsp-state`). */
export interface LspInfo {
  id: number;
  project: string;
  server: string;
  root: string;
  program: string;
  state: LspState;
  /** Its process, from 1: grown, the server is initialized again. */
  run: number;
  restarts: number;
  error: string | null;
  retryInMs: number | null;
}

/** Why `lsp_start` started nothing. */
export type LspRefused =
  | { code: 'unknown'; name: string }
  | { code: 'disabled'; by: 'project' | 'app' | 'default' }
  | { code: 'notFound'; missing: LspNotFound }
  | {
      code: 'needsTrust';
      server: string;
      program: string;
      args: string[];
      reason: 'chosen' | 'runsProjectCode' | 'agentProgram' | 'agentCode';
    };

export interface LspStart {
  info: LspInfo | null;
  refused: LspRefused | null;
  message: string | null;
}

export interface LspLogLine {
  at: number;
  source: 'stderr' | 'core';
  text: string;
}

/** The dictation's settings (Réglages › Voix). */
export interface VoiceSettings {
  /** The microphone (its id); empty: the system's default one. */
  device: string;
  /** The Whisper model, downloaded at the first dictation. */
  model: string;
  /** What Whisper is told the speech is in: "ui" (the interface's language), "auto", or a language's code. */
  language: string;
  /** Starts and stops a dictation, held down to talk: `Mod+Shift+Space` (Mod: Ctrl, Cmd on macOS). */
  shortcut: string;
  /** The conversation's voice (ESC-97). */
  speech: SpeechSettings;
  /** Who transcribes a dictation: Whisper on the machine (the default), or the service `onlineService` with the user's key (ESC-110). */
  transcription: 'local' | 'online';
  /** The service of « En ligne »: `openai`, `groq`, `mistral`, `elevenlabs`, `deepgram`. */
  onlineService: string;
  /** The model chosen for each service, by its id (ESC-132); none: its default. */
  onlineModels: Record<string, string>;
  /** « Transcription en temps réel » of each service that offers it, by its id (ESC-136); none: on. */
  onlineLive?: Record<string, boolean>;
}

/** How the agent's passages are read aloud in a conversation. */
export interface SpeechSettings {
  /** The voice of each language (`fr`, `en`) by its id; none: the default one. */
  voices: Record<string, string>;
  /** The speaker of each voice that has several, by the voice's id. */
  speakers: Record<string, number>;
  /** 1: the voice's own pace (0.5 to 2). */
  rate: number;
  /** 0 to 1. */
  volume: number;
  /** The silence that ends what the user says, and sends it (ms). */
  silenceMs: number;
  /** « Sensibilité du micro » (ESC-665): -5 (less sensitive) to 5 (more); 0, the detector as it always was. */
  sensitivity: number;
  /** « Voix générée par » (ESC-132): Piper on the machine (the default), or the service `onlineService` with the key of its dictation. */
  engine: 'local' | 'online';
  onlineService: string;
  /** The model chosen for each service; none: its default. */
  onlineModels: Record<string, string>;
  /** The voice chosen, by `<service>|<lang>` (`<service>|<model>|<lang>` when the voices are models of their own); none: the service's default. */
  onlineVoices: Record<string, string>;
}

/** A model of a service on line (ESC-132). */
/** The Mistral account, shared by the voice and Mistral Vibe (ESC-327): its key by its end, or the Vibe account the voice goes by. */
export interface MistralKey {
  own: string | null;
  borrowed: { account: string; hint: string } | null;
}

export interface OnlineModel {
  id: string;
  label: string;
  /** What sets it apart (fast, quality, languages), when the service says it. */
  note: string;
  /** The languages it speaks; empty: those of the service. */
  langs: string[];
}

/** A voice a service on line lists. */
export interface OnlineVoice {
  id: string;
  name: string;
  /** Empty: any language. */
  langs: string[];
  /** The model it belongs to (Deepgram); empty: any. */
  model: string;
  /** Its gender, accent, description. */
  note: string;
  /** Made or cloned on the user's account. */
  own: boolean;
}

/** What Réglages › Voix shows of a service on line: its models, its voices when its API lists them. */
export interface ServiceCatalog {
  service: string;
  transcribe: OnlineModel[];
  speak: OnlineModel[];
  defaultTranscribe: string;
  defaultSpeak: string;
  /** Null: its API lists no voice, the field is free. */
  voices: OnlineVoice[] | null;
  /** The default voice by `<model>|<lang>`; a language missing: the model does not speak it. */
  defaultVoices: Record<string, string>;
  voicesByModel: boolean;
  voiceExample: string;
  voicesUrl: string;
  /** The pace it takes (its bounds); null: its own pace. */
  speed: [number, number] | null;
  /** Read from its API (else the documentation's), and when. */
  listed: boolean;
  listedAt: number;
  error: string | null;
}

/** A voice of the conversation (`voice::speech::catalog`), as Réglages › Voix lists it. */
export interface SpeechVoice {
  id: string;
  lang: string;
  locale: string | null;
  name: string;
  quality: string;
  speakers: number;
  speakerNames: string[];
  sampleRate: number;
  repo: string;
  onnxSize: number;
  jsonSize: number;
  license: string;
  datasetLicense: string | null;
  datasetUrl: string | null;
  /** What must be shown with it (CC BY). */
  attribution: string | null;
  /** Offered by a decision of the user against the rule of the licences (absent otherwise). */
  exception?: boolean;
  downloaded: boolean;
}

export interface SpeechInfo {
  /** Whether the app can speak on this machine (not on Intel Macs). */
  available: boolean;
  voices: SpeechVoice[];
}

/** What starting a conversation answers. */
export type ConvStarted =
  | { kind: 'listening'; session: number; notice: string | null }
  | { kind: 'needsModel'; model: string; size: number }
  | { kind: 'needsVoice'; voice: string; size: number }
  | { kind: 'unavailable' };

/** A microphone, as Réglages › Voix lists it. */
export interface VoiceDevice {
  id: string;
  name: string;
  default: boolean;
}

/** A Whisper model: its size, how fast and how good (1 to 5), and whether it is on the disk. */
export interface VoiceModel {
  id: string;
  size: number;
  speed: number;
  quality: number;
  downloaded: boolean;
}

export interface VoiceInfo {
  devices: VoiceDevice[];
  models: VoiceModel[];
}

/** What starting a dictation answers: it listens, or the model is to be downloaded first. */
export type VoiceStarted = { kind: 'listening'; session: number } | { kind: 'needsModel'; model: string; size: number };

/** The dictation's events: the level while it listens, a listening that ended by itself, a model's download. */
export type VoiceEvent =
  | { kind: 'level'; session: number; level: number; ms: number }
  | { kind: 'ended'; session: number; error: string | null }
  /** What the service has understood of the dictation so far, as one speaks (ESC-136). */
  | { kind: 'partial'; session: number; text: string }
  | { kind: 'download'; model: string; done: number; total: number }
  | { kind: 'speechDownload'; voice: string; done: number; total: number }
  | { kind: 'convLevel'; session: number; level: number; played: number }
  | { kind: 'convSentence'; session: number; reading: number; index: number; text: string }
  | { kind: 'convSpeech'; session: number }
  | { kind: 'convTranscribing'; session: number }
  /** What the service has understood of the sentence under way so far, as one speaks (ESC-136). */
  | { kind: 'convPartial'; session: number; text: string }
  | { kind: 'convHeard'; session: number; text: string; error: string | null }
  | { kind: 'convSpoken'; session: number; reading: number; error: string | null; paused: boolean }
  | { kind: 'convNotice'; session: number; message: string }
  | { kind: 'convBargeIn'; session: number; reading: number }
  | { kind: 'convEnded'; session: number; error: string | null }
  /** The tester of « Sensibilité du micro » (ESC-665): levels (RMS) only, never the sound. */
  | { kind: 'meter'; session: number; level: number; noise: number; threshold: number; speech: boolean }
  | { kind: 'meterEnded'; session: number; error: string | null };

/** A Claude account: Claude Code with a configuration folder of its own (its own sign-in, sessions and quota). */
export interface Account {
  id: string;
  name: string;
  /** Its harness (Claude Code for an account saved before 1.8). */
  engine?: EngineId;
  /** Its configuration folder (`CLAUDE_CONFIG_DIR` for Claude Code); empty for Principal, launched without one. */
  configDir: string;
  /** Its own `claude`; empty: the settings' one. */
  claudePath: string;
  /** New agents may go to it. */
  active: boolean;
  /** « Réservé aux projets »: the only projects whose new agents and tickets may go to it; empty: every project. Never Principal's. */
  projects?: string[];
  /**
   * « Budget par jour ($) », for a harness without a quota (OpenCode): once its turns of the day cost this much, the
   * autopilot pauses until midnight. None: no budget.
   */
  dailyBudget?: number | null;
  /** The model, effort and permission mode of its new agents unless they say theirs (ESC-128); empty: its harness's default. */
  defaultModel?: string;
  defaultEffort?: string;
  defaultMode?: string;
  /** Gemini CLI (ESC-275): it goes by its API key, not by the Google sign-in of its folder. */
  apiKey?: boolean;
}

/** What « Ajouter un compte… » says of the machine's account of a harness (its Principal, `accounts::MachineAccount`). */
export interface MachineAccount {
  /** Its harness's program is found. */
  found: boolean;
  /** It is among the accounts already. */
  added: boolean;
  /** Its harness is signed in there (OpenCode, which signs in to none: found). */
  connected: boolean;
  /** Its harness signs in to an account of its own (not OpenCode, whose providers are its config's). */
  signsIn: boolean;
  /** It may be added before it is signed in there, then signed in by its program in a terminal (Antigravity CLI, ESC-271). */
  signsInLater?: boolean;
  /** Its sign-in is out of Escouade's reach (Gemini CLI's Google sign-in, in `~/.gemini`): a new account is to add instead (ESC-275). */
  apart?: boolean;
  /** Who it is signed in as, when the harness says: an email, a GitHub `@login`. */
  email: string | null;
  /** Its folder. */
  dir: string;
}

/** Whether a Claude account is signed in to claude.ai, as its tab shows it. */
export interface AccountStatus {
  /** Claude Code keeps a sign-in for it (an expired one too: it gets a new token when it runs). */
  connected: boolean;
  /** The email of the claude.ai account, when signed in. */
  email: string | null;
  /** Its configuration folder (Principal's: the app's `CLAUDE_CONFIG_DIR`, else `~/.claude`). */
  dir: string;
  /** Which sign-in it is (a fingerprint, never the token): the same while the sign-in is, even out of date, another once the user signs in again. */
  stamp: string | null;
}

/** Where the `claude` of a path of the settings is, as the line under its field says it. */
export interface ClaudeLocated {
  /** Its path (its Linux path for one of WSL); null when it is not found. */
  path: string | null;
  /** Its distribution, for one of WSL. */
  wsl: string | null;
  /** For one of WSL: its network is NAT, out of reach of Escouade's MCP server and of the hooks of the Claude Code view. */
  nat: boolean;
  /** A `claude` of WSL may be named (under Windows). */
  canWsl: boolean;
}

/** Where Escouade's update of Claude Code stands (`claude_update_status`, ESC-133). */
export interface ClaudeUpdateStatus {
  /** Not run yet, under way, up to date, updated, failed; off by the setting, off by the user in Claude Code itself (`line` says how), or no `claude` found (`line` says what to do). */
  state: 'waiting' | 'running' | 'upToDate' | 'updated' | 'failed' | 'off' | 'userOff' | 'missing';
  /** The version it runs (the new one once updated). */
  version: string | null;
  /** The version it was updated from. */
  from: string | null;
  /** The error in a line, or why it is not run. */
  line: string | null;
  /** When it ended, in milliseconds since the epoch. */
  at: number | null;
}

/** A run of « Installer » of a harness not found (`harness_install`, ESC-733), on the machine of the space. */
export interface HarnessInstallRun {
  engine: EngineId;
  state: 'running' | 'done' | 'failed';
  /** The command run, as its plugin's manifest gives it. */
  command: string;
  /** The plugin of anyone's that words it (SEC-30). */
  from?: string;
  /** The system it runs on. */
  os: 'windows' | 'mac' | 'linux';
  /** Its output and errors, as they are now. */
  output: string;
  code?: number;
  error?: string;
  startedAt: number;
  endedAt?: number;
}

/** How a new account shares Principal's items: linked (one change for both accounts) or copied. */
export type ShareMode = 'link' | 'copy';

/** The languages as the backend resolved them: the interface's, the system's, and that of the texts Claude writes. */
export interface LangInfo {
  ui: Lang;
  system: Lang;
  claude: Lang;
}

/**
 * Which kinds of event chime and show a system notification. One switched off does neither; the agent's tab and card
 * still blink, and the taskbar (the Dock) still signals it.
 */
export interface NotifyFor {
  /** « Questions et autorisations ». */
  questions: boolean;
  /** « Tâches terminées ». */
  done: boolean;
  /** « Erreurs ». */
  errors: boolean;
  /** « Tickets (prêt à tester, bloqué) ». */
  tickets: boolean;
  /** The news of the code hosts (ESC-68), one by one. */
  prCiFailed: boolean;
  prChanges: boolean;
  prApproved: boolean;
  prMerged: boolean;
  prConflict: boolean;
  prReview: boolean;
  deployOk: boolean;
  deployFailed: boolean;
}

/** The sync with the external ticket systems and their automatic import, for every project. */
export interface IntegrationSettings {
  /** « Mettre à jour le statut externe ». */
  syncStates: boolean;
  /** « Publier un résumé à chaque boucle ». */
  loopComments: boolean;
  /** « Extraire les critères d'acceptation ». */
  extractCriteria: boolean;
  /** « Importer les tickets étiquetés ». */
  autoImport: boolean;
  importLabel: string;
  /** Minutes between two automatic imports. */
  importEvery: number;
}

/** An external ticket system. */
/** A source of tickets, by its id (`jira`, `github`…): one of the core's registry. */
export type Service = string;

/** What the core tells of a kind of source (`InitialState::sources`). */
export interface SourceDecl {
  id: Service;
  name: string;
  short: string;
  /** The code host whose accounts serve it. */
  host: string | null;
  /** It has an account of its own; false when it is connected as its code host. */
  ownAccount: boolean;
}

/** A Jira status, a Trello list, or for GitHub "open", "closed" or "label:<name>". */
export interface ExternalState {
  id: string;
  name: string;
}

/** A project's source of tickets: a Jira project, a Trello board, a GitHub repository. */
export interface SourceLink {
  service: Service;
  /** The Jira project's key, the Trello board's id, owner/repo. */
  container: string;
  name: string;
  /** The state an imported ticket's external one gets when it comes into each column (none: left as it is). */
  states: Partial<Record<Column, ExternalState>>;
  /** The account of its service that serves it (AccountView.id, ESC-397); none: the service's first. */
  account?: string;
}

export interface ProjectIntegrations {
  /** One per service at most. */
  links: SourceLink[];
  /** The columns whose arrival writes a comment on the external ticket. */
  comments: Column[];
  /** Every external ticket imported into the project (« service|id »): the backend's own, kept when the links are saved. */
  imported?: string[];
}

/** Where an imported ticket comes from. */
export interface ExternalRef {
  service: Service;
  id: string;
  /** As shown: ATL-1287, #142, #42. */
  key: string;
  container: string;
  url: string;
  /** Why its last sync failed, until one succeeds. */
  error: string | null;
  /** The account it was imported with, which it keeps; none: the service's first. */
  account?: string;
}

export interface AccountView {
  service: Service;
  /** Its id among its service's accounts (SourceLink.account); empty for a service without any, and for GitLab Issues and Azure Boards. */
  id?: string;
  connected: boolean;
  /** « ada@atlas.dev · atlas.atlassian.net », « @ada ». */
  label: string;
  /** Its token stays in integrations.json: the system keychain refused it. */
  inFile?: boolean;
  /** The system keychain did not give its token at this start: no call goes out for it. */
  unread?: boolean;
  /** The plugin that serves it, when another than Escouade's own hand. */
  plugin?: string;
  /** The plugins that may serve a new account of it, Escouade's first: chosen in the form when there are several. */
  servers?: AccountServer[];
}

/** A plugin that can serve the accounts of a kind (INT-6). */
export interface AccountServer {
  plugin: string;
  /** The plugin's name, as the form offers it. */
  name: string;
  /** Of Escouade's own hand: offered first. */
  firstHand: boolean;
}

/** The form of « Connecter… »: the fields its service asks for. */
/** What a code host can do, as its provider declares it. */
export interface ForgeCapabilities {
  draft: boolean;
  autoMerge: boolean;
  checks: boolean;
  jobLogs: boolean;
  reviews: boolean;
  reviewThreads: boolean;
  deployments: boolean;
  mergeStrategies: ('merge' | 'squash' | 'rebase' | 'semiLinear')[];
}

/** A code host Escouade knows (GitHub, GitLab, Bitbucket, Gitea / Forgejo, Azure DevOps). */
export interface ForgeProvider {
  kind: string;
  name: string;
  /** « MR » on GitLab, « PR » elsewhere. */
  requestWord: string;
  /** Its public instance (github.com), if it has one. */
  defaultHost: string | null;
  /** Its tokens belong to an e-mail (Bitbucket). */
  needsEmail: boolean;
  /** Its CLI, whose token serves when none is given (gh, glab, az). */
  cli: string | null;
  /** How its CLI is logged in (`gh auth login`, `az login`). */
  cliLogin?: string | null;
  /** What its address field shows when empty (`dev.azure.com/acme`). */
  addressHint?: string | null;
  /** The rights its tokens need. */
  scopes: string[];
  capabilities: ForgeCapabilities;
  /** The plugins that may serve a new account of it, Escouade's first. */
  servers?: AccountServer[];
  /** The plugin the app gives that serves its accounts, once its client left the core (GitHub's), read from the
   * plugins' registry: whether it is on, and why it stopped by itself. */
  servedBy?: { plugin: string; name: string; on: boolean; stopped: string | null };
}

export type ForgeHealth = 'unchecked' | 'connected' | 'expired' | 'missingScopes' | 'unreachable' | 'unread';

/** A code host's account: one per instance. */
export interface ForgeAccountView {
  kind: string;
  name: string;
  host: string;
  url: string;
  label: string;
  viaCli: boolean;
  inFile: boolean;
  /** It serves its plugin's ticket source too: github.com's GitHub Issues, a GitLab's GitLab Issues, an Azure DevOps organization's Azure Boards. */
  issues: boolean;
  /** The plugin that serves it, when another than Escouade's own hand. */
  plugin?: string;
  status: { health: ForgeHealth; missing: string[]; error: string | null };
  /** The projects whose remote is on its instance. */
  projects: string[];
}

/** A host of the projects' remotes without an account. */
export interface UnknownForgeHost {
  host: string;
  /** Its instance's address, as the remote tells it. */
  url: string;
  kind: string | null;
  projects: string[];
}

export interface ForgesView {
  providers: ForgeProvider[];
  accounts: ForgeAccountView[];
  unknown: UnknownForgeHost[];
  /** The ticket systems' accounts (github.com's is GitHub Issues' one). */
  issues: AccountView[];
}

export interface ForgeForm {
  kind: string;
  url: string;
  email: string;
  token: string;
  /** The plugin chosen to serve it; empty or left out: Escouade's own hand. */
  plugin?: string;
}

export interface AccountForm {
  site: string;
  email: string;
  key: string;
  token: string;
  /** The plugin chosen to serve it; empty or left out: Escouade's own hand. */
  plugin?: string;
}

/** A Jira project, a Trello board, a GitHub repository. */
export interface Container {
  id: string;
  name: string;
  /** Where it is in its service's hierarchy (a ClickUp list's « Space › Folder »): the group of its menu. */
  group?: string;
  /** The project's own repository (its remote's): the import offers to link it at once. */
  own?: boolean;
}

export interface StatesView {
  states: ExternalState[];
  defaults: Partial<Record<Column, ExternalState>>;
}

export interface IssueFilter {
  id: string;
  label: string;
}

/** An external ticket as the import lists it. */
export interface ExternalIssue {
  service: Service;
  id: string;
  key: string;
  title: string;
  /** As shown: Story, Bug, Tâche ; Carte ; Issue (in the interface's language for the names Escouade knows). */
  kind: string;
  /** What the type is coloured by, the same in every language: task, subtask, bug, story, epic, card, issue; '' unknown. */
  kindCode: string;
  meta: string[];
  url: string;
  description: string;
  criteria: string[];
  container: string;
  /** Already on the project's Kanban. */
  imported: boolean;
}

export interface IssuePage {
  issues: ExternalIssue[];
  filters: IssueFilter[];
  /** What asks for the next page (« Afficher plus »), when the service has more. */
  next: string | null;
  /** How many tickets match in all, when the service says so. */
  total: number | null;
}

/** The harnesses written into the app: Claude Code, Codex, Copilot CLI, Cursor CLI, OpenCode, Mistral Vibe, Antigravity CLI, Gemini CLI. */
export type KnownEngineId = 'claude' | 'codex' | 'copilot' | 'cursor' | 'opencode' | 'vibe' | 'agy' | 'gemini' | 'grok';

/**
 * A harness that runs agents (« Harness » in the interface): an open id (INT-3), one of the app's or another the data names
 * (a later version's, a plugin's), which the backend's registry declares or not (`engineOf`).
 */
export type EngineId = KnownEngineId | (string & {});

/** A mode of Escouade a harness takes, and what it means there (null: what Escouade's menu says of it, Claude Code's meaning). */
export interface ModeCap {
  id: string;
  meaning: string | null;
}

/** What a harness can do, as it declares it: the window shows a function from these, never from the harness's name. A function it lacks is hidden, not greyed out. */
export interface EngineCaps {
  modes: ModeCap[];
  /** Its models take an effort (each model may still have none). */
  effort: boolean;
  images: boolean;
  pdf: boolean;
  /** Copying an agent (« Dupliquer la conversation »), and up to where; 'none': hidden. */
  fork: 'none' | 'entry' | 'turn' | 'event' | 'message';
  resumeOtherAccount: boolean;
  /** A message sent while a turn runs: queued, read at once, held until the turn ends, or refused. */
  midTurn: 'queued' | 'immediate' | 'turnEnd' | 'refused';
  slashCommands: boolean;
  quota: 'windows' | 'credits' | 'none';
  /** The lengths of the windows of its quota, in minutes: the bars the status bar shows before their first reading. */
  quotaWindows: number[];
  /** What a turn costs: told by the harness, estimated, or unknown (nothing shown). */
  cost: 'exact' | 'estimated' | 'none';
  /** Its own interface in a terminal (« Vue Claude Code »). */
  terminalView: boolean;
  remoteControl: boolean;
  /** Background tasks and workflows, and stopping a subagent. */
  backgroundTasks: boolean;
  todoTools: boolean;
  /** It tells which requests it would refuse by default. */
  defaultRefusal: boolean;
  /** Its commands run in a sandbox, which the modes set (Codex): « Bac à sable » in the agent's header. */
  sandbox: boolean;
  /** Where the usage of its accounts is seen, when it tells Escouade neither quota nor cost (Cursor CLI: its dashboard, ESC-43). */
  usagePage: string | null;
  /** Its accounts but the machine's go by an API key, kept in the keychain (Cursor CLI), rather than a sign-in of their own. */
  accountsByKey: boolean;
  /**
   * Escouade can keep it from writing a file or running a command, in any mode: a discussion of the Docs tab runs on it
   * (ESC-261). Not one that writes the files of its folder without going through Escouade.
   */
  readOnly: boolean;
}

/** The versions of a harness Escouade was tested with. */
export interface EngineTested {
  oldest: string;
  newest: string;
}

/** A model of the composer's menu for a harness, by the id its harness takes, and what it takes. */
export interface ModelDecl {
  id: string;
  /** Its name in the menu until the harness tells which version it runs. */
  label: string;
  effort: boolean;
  auto: boolean;
}

/** A model as its harness lists it for the account (Codex: `model/list`), in place of the declared ones. */
export interface ToldModel {
  id: string;
  /** Its name in the menu (`GPT-6-Luna`). */
  label: string;
  /** The efforts it takes, in its harness's order (none: no menu « Effort »). */
  efforts: string[];
  defaultEffort: string | null;
  /** It reads images. */
  images: boolean;
  /** The one its harness runs unless told otherwise. */
  default: boolean;
  /** The provider it comes from, when its harness has several (OpenCode: `Ollama (local)`). */
  provider?: string;
  /** What it costs beside the others (Copilot: `billing.multiplier`, `1` the base rate). */
  multiplier?: string;
  /** Its tier of price, when its harness tells no multiplier (Copilot). */
  price?: 'low' | 'medium' | 'high' | 'very_high';
  /** Not listed by its harness: the model the account's config names (Codex's `config.toml`, ESC-186). */
  fromConfig?: boolean;
}

/** What a harness declares, as the window gets it at its start. */
export interface EngineDecl {
  id: EngineId;
  name: string;
  /** Its agents' name, as the texts speak of them (« Claude attend ta réponse »): `Claude`, `Codex`. */
  speaker: string;
  tested: EngineTested;
  caps: EngineCaps;
  /** The command that installs it, on Windows and elsewhere (« Aucun harness trouvé »). */
  install: { windows: string; unix: string };
  /** The plugin of anyone's whose manifest gives that command, by its id (SEC-30): the window says it is its, not Escouade's. */
  installFrom?: string;
  /** The models of the composer's menu, in its order. */
  models: ModelDecl[];
  /** The efforts of the composer's menu, in its order (empty without `caps.effort`). */
  efforts: string[];
  /** The model that writes the texts (« Modèle des textes rédigés »): `Claude Haiku`. */
  writer: string;
  /** Its texts go to the model chosen in the settings (`writerModel`): OpenCode. */
  writerTakesModel?: boolean;
}

/** A harness with what is found of it here (Réglages). */
export interface EngineInfo extends EngineDecl {
  located: ClaudeLocated;
  /** Its version as it tells it, null when not found or not told. */
  version: string | null;
  /** absent, refused for a version older than the tested ones, no account signed in, ready (a newer version too, ESC-159). */
  state: 'absent' | 'tooOld' | 'unsupported' | 'notConnected' | 'ready';
  /** What its state means: the refusal and its reason. */
  note: string | null;
}

/** A group of agents in the sidebar. */
export interface AgentFolder {
  id: string;
  name: string;
  /** Renamed: it no longer follows its principal's name. */
  named: boolean;
  principal: string | null;
  agents: string[];
  folded?: boolean;
}

/** « Récupérer automatiquement (git fetch) » for every project (ESC-561). */
export interface GitFetchSettings {
  auto: boolean;
  /** Minutes between two fetches, 1 to 1440. */
  everyMin: number;
  /** Seconds a background fetch may take, 30 to 1800. */
  timeoutSecs: number;
}

/** A project's: as the general setting, always or never; its own interval and time limit (0: the general one's). */
export interface ProjectFetch {
  mode: 'default' | 'always' | 'never';
  everyMin: number;
  timeoutSecs: number;
}

/** Why a background fetch failed (ESC-561). */
export interface FetchFailure {
  kind: 'credentials' | 'timeout' | 'network' | 'other';
  /** git's words. */
  message: string;
  /** ms epoch. */
  at: number;
  /** The time limit it ran within, in seconds. */
  timeoutSecs: number;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  color: string;
  /** Its repositories (ESC-169), from its folder with `/`, the root's own as `""`: absent for a project of one repository. */
  repos?: string[];
  /** Those found once and gone since (« retiré »), until forgotten. */
  reposGone?: string[];
  /** « Lettres de la tuile » (ESC-167): empty is the initials of the name. Absent from a project of the window’s tests made before it. */
  tileLetters?: string;
  /** « Logo » (ESC-167): the file of its copy in the app’s data folder, empty for none; set by `setProjectLogo` alone. */
  logo?: string;
  /** « Libellé sous la tuile » (ESC-168): off by default. Absent from a project of the window’s tests made before it. */
  tileLabel?: boolean;
  /** Its text, shorter than the name; empty is the name. */
  tileLabelText?: string;
  /** « Ton nom dans ce projet » (ESC-190): empty is the app’s. Of this machine. */
  userName?: string;
  /** « Partager chaque nouveau ticket » (ESC-190). */
  shareNew?: boolean;
  worktreePerAgent: boolean;
  /** « Créer le worktree au premier message, au nom de l’agent » (ESC-156): on unless switched off. Absent from a project of the window’s tests made before it. */
  worktreeAtFirstMessage?: boolean;
  /** « Branche de départ des nouveaux worktrees » (ESC-160). Absent from a project of the window’s tests made before it: the folder’s branch. */
  worktreeBase?: WorktreeBase;
  createdAt: number;
  /** Commands that launch the project, each in its own read-only terminal. */
  runCommands: RunCommand[];
  /** The board: what validating a ticket does, its agents, its tickets' key. */
  board: BoardSettings;
  /** Untracked files of the project copied into every new worktree (glob patterns). */
  worktreeCopy: string[];
  /** Run in every new worktree, one after the other, before its agent's first message. */
  worktreeSetup: WorktreeStep[];
  /** Run in a worktree before the app removes it. */
  worktreeTeardown: WorktreeStep[];
  /** The external ticket systems its tickets come from, and what moving them does there. */
  integrations: ProjectIntegrations;
  /** « Récupérer automatiquement » of this project (ESC-561); absent from a project saved before it. */
  gitFetch?: ProjectFetch;
  /** « Commit »: who writes the commits of the files panel's « Commit… » and « Commit tout… ». */
  commitMode: CommitMode;
  /** « Ouvrir les pages des lancements » (ESC-311): where a launch's page opens once it answers. Kept on this machine. */
  pagesOpen?: PagesOpen;
  /** « Page à soi » (AP-7): the .html this machine chose for show_page(template: "custom"), absolute or relative to its folder; absent: none. Kept on this machine, ahead of the file's. */
  customPage?: string;
  /** `pages.custom` of its .escouade.yml, once trusted: never set by the window. */
  fileCustomPage?: string;
  /** « Compte préféré »: the Claude account its new agents and tickets go to (an `Account`'s id); empty is « Automatique ». */
  account: string;
  /** « Dossier des worktrees »: where its new worktrees go, from its folder or absolute; empty is `.claude/worktrees`. */
  worktreeDir: string;
  /** « Préfixe des branches des agents »: a new agent's branch is `<prefix><name>`. */
  agentBranchPrefix: string;
  /** « Préfixe des branches des tickets »: a ticket's own branch is `<prefix><key>`. */
  ticketBranchPrefix: string;
  /** « Remote control pour les agents de ce projet »: each of its agents is reachable from claude.ai and the Claude app, unless set apart by hand (`Agent.remoteOff`). */
  remoteControl: boolean;
  /** « Harness par défaut »: the one its new agents and tickets run on unless they say theirs; null: Claude Code. */
  engine: EngineId | null;
  /** « Projet privé »: the agents of the other projects do not see it through the MCP server, and its own see it alone. */
  private: boolean;
  /** The team this project is of (TS-13): what the team imposes and recommends holds for it alone. */
  team?: string | null;
  /** The journal of the team its Kanban is (TS-6), hex; absent: a Kanban of this machine. */
  teamProject?: string | null;
  /** « Chef d’escouade » (ESC-423): the agent, by id, that answers the other agents' requests when `Settings.agentsAnswer` is `chef`; set by the window alone. */
  chef?: string | null;
  /** « Branche des docs » (ESC-256): the branch that holds `.escouade/spec`, `decisions` and `documents`; empty is the branch checked out. */
  docsBranch?: string;
  /** Its `.escouade.yml`: the keys kept on this machine, the commands trusted, the file as last read. Absent from a project of the window’s tests made before ESC-146. */
  shared?: ProjectShared;
  /**
   * « Comptes partagés à la limite » (a private project): its agents may go on on an account it shares with other projects
   * when its own reach the usage limit (`accounts::confined`).
   */
  sharedOnLimit: boolean;
  /** Claude Code's memory of this project was offered to its shared memory (ESC-255): once, taken or not. */
  claudeMemoryAsked?: boolean;
  /** The corrections of its workflows (ESC-195), ahead of the reading. Absent from a project of the window’s tests made before it. */
  workflowFixes?: WorkflowFix[];
  /** « Relire quand les fichiers changent » (ESC-195): on unless switched off. Absent from a project of the window’s tests made before it. */
  workflowsAutoRead?: boolean;
  /** « Où garder la configuration des workflows » (ESC-195): in the repository (`.escouade/workflows/`, by default) or on this machine. Absent from a project of the window’s tests made before it. */
  workflowsInRepo?: boolean;
  /** Off: « Pas de workflow pour ce projet » (ESC-309), nothing read nor written of its workflows; `workflows.enabled` of its .escouade.yml when shared. Absent: on. */
  workflowsEnabled?: boolean;
  /** « Parties du projet » (ESC-658): what this device chose of each part; a part absent follows its .escouade.yml (`parts.<id>`), else is on (`partState`). */
  parts?: Partial<Record<Part, boolean>>;
  /** Its agent folders; absent when it has none. */
  agentFolders?: AgentFolder[];
  /** The sidebar's order: the agents out of any folder and the folders. */
  agentOrder?: string[];
}

/** The vectors' model of « Recherche par le sens » (ESC-254): one for every project of this machine. */
export interface VectorsModelInfo {
  id: string;
  license: string;
  size: number;
  /** What is on the disk toward it (a download cut keeps its part). */
  have: number;
  downloaded: boolean;
  downloading: boolean;
}

/** What tells a step added by hand (ESC-195): a command typed, a subagent launched, a file written. */
export type WorkflowSignal = { command: string } | { agent: string } | { file: string };

/** A step as corrected: the steps of the reading it stands for (several once merged; none, added by hand). */
export interface WorkflowFixStep {
  name: string;
  from?: string[];
  signals?: WorkflowSignal[];
}

/** The corrections of one workflow (`workflowfix::Fix`), by its id. */
export interface WorkflowFix {
  workflow: string;
  /** « Ce n'est pas un workflow ». */
  dismissed?: boolean;
  /** Its steps in their order; absent: the reading's. */
  steps?: WorkflowFixStep[];
  /** Steps of the reading taken out. */
  removed?: string[];
}

/** What « Affiner… » will do, said before (`workflowrefine::RefinePlan`). */
export interface WorkflowRefinePlan {
  workflows: number;
  files: number;
  harness: EngineId;
  model: string;
  account: string;
  accountId: string;
  inputTokens: number;
  outputTokens: number;
  /** Dollars at the list price; none when the model's is unknown. */
  cost: number | null;
  private: boolean;
}

/** What an « Affiner… » did (`workflowrefine::Outcome`). */
export interface WorkflowRefineOutcome {
  scan: WorkflowScan;
  refined: { id: string; name: string; added: string[]; described: number; transitions: number }[];
  rejected: string[];
}

/** Something of a `.escouade.yml` that was left out, with its line. */
export interface SharedWarning {
  line: number | null;
  text: string;
}

/** Commands of a `.escouade.yml` the user has not trusted yet: inactive until then. */
export interface SharedPending {
  /** What « Faire confiance à ces commandes » trusts, no other. */
  hash: string;
  /** By key (`worktrees.setup`, `launch`, `board.test_command`…), as the file writes them. */
  commands: Record<string, unknown>;
}

/** A `.escouade.yml` as its project last read it. */
export interface SharedFile {
  /** The keys it sets (`board.merge_strategy`…). */
  keys: string[];
  /** Their values in the file. */
  values: Record<string, unknown>;
  warnings: SharedWarning[];
  /** Why it could not be read at all. */
  error: SharedWarning | null;
  version: number;
  pending: SharedPending | null;
}

export interface ProjectShared {
  /** The keys of the file set otherwise on this machine: their value goes first. */
  local: string[];
  trusted: string;
  /** None while the project has no `.escouade.yml`. */
  file: SharedFile | null;
  /** The team its `.escouade.yml` names (its key `team`, TS-7), checked by the backend: the band of the invitation. */
  team?: TeamHint | null;
  /** « Ne plus proposer pour ce projet »: the fingerprint of the team the band named. */
  teamDismissed?: string | null;
  /** What the project's team sets on its plugins (TS-13, ESC-532): the keys `plugins.<id>.<key>` of its file, by part. */
  teamPlugins?: TeamPlugins | null;
  /** What the project's team says of its parts (ESC-658): the keys `parts.<id>` of its file. */
  teamParts?: TeamPlugins | null;
}

/** A part of a project that may be switched off (ESC-658, `escouade_model::parts::Part`). */
export type Part = 'docs' | 'memory' | 'kanban' | 'launch';

/** The keys `plugins.<id>.<key>` a team's file sets on its projects: `defaults` recommends (rank 2), `enforced` imposes
 *  (rank 5). Judged against each plugin's manifest where they are read (`teamRefusal`). */
export interface TeamPlugins {
  team: string;
  defaults: Record<string, unknown>;
  enforced: Record<string, unknown>;
}

/** The key `team` of a repository's `.escouade.yml` (TS-7): from the repository, so never trusted. */
export interface TeamHint {
  /** The server's base (`https://team.acme.fr`) and its host (`team.acme.fr`). */
  server: string;
  host: string;
  /** The team's id (hex). */
  team: string;
  /** The project's id in the team's list, when the file gives one. */
  project?: string | null;
  /** Cleaned by the backend: no control nor direction character, 60 characters at most. */
  name: string;
  fingerprint: string;
}

/** « Rédigé par l'agent » (the agent is asked to commit) or « Direct, avec un message proposé ». */
export type CommitMode = 'agent' | 'direct';

/** Where a launch's page opens (ESC-311): the agent's view « Page », the project's « Pages » window, the system's browser. */
/**
 * « Ouvrir les pages des lancements »: in Escouade (`agent`: a browser's row, ESC-657) or in the system's browser.
 * `window`, the « Pages » window of before, is read as `agent`.
 */
export type PagesOpen = 'agent' | 'window' | 'system';

/** A launch's page, as the backend keeps it (ESC-311). */
export interface PageView {
  agentId: string;
  projectId: string;
  /** « pagination-users · web ». */
  title: string;
  url: string;
  /** The width it is shown at: the whole room, a tablet's, a phone's. */
  mode?: 'full' | 'tablet' | 'mobile';
  /** Its last load finished (ESC-657): its events may have come before the window knew it. */
  loaded?: boolean;
  /** Its document's title, once the page gave one. */
  docTitle?: string;
  /** The agent that opened it by `open_browser` (ESC-678): a `browser:<id>` of its own. */
  opener?: string;
  /** The agent that drives it (ESC-678). */
  driver?: string;
}

/** Where an agent wants a browser it opens (`open_browser`, ESC-678). */
export type BrowserWish = 'full' | 'beside' | 'below' | 'quiet';

/** A browser an agent opened or showed again (ESC-678): its row, and where it goes (`waiting`: until the user looks at
 * the agent's conversation). */
export interface BrowserOpened {
  view: PageView;
  agent: string;
  wish: BrowserWish;
  place: 'full' | 'beside' | 'below' | 'waiting' | 'quiet';
}

/** An agent's request to open an address outside its project's launch (ESC-678, choice C3): the band of its conversation. */
export interface BrowserOpenAsk {
  id: string;
  agent: string;
  projectId: string;
  /** `scheme://host[:port]`. */
  origin: string;
  url: string;
  wish: BrowserWish;
}

/** Where the window shows a browser (ESC-669, `list_browsers`): alone, in a pane beside or under something else, or nowhere. */
export type PagePlacement = 'full' | 'beside' | 'below' | 'hidden';

/** An agent's leave to read an origin in one browser, or its request of it (ESC-669, outside the project's launch). */
export interface PageConsent {
  /** The agent's id. */
  agent: string;
  /** `scheme://host[:port]`. */
  origin: string;
}

/** The band of a browser: the requests waiting for the user, the leaves given (they fall with the browser). */
export interface PageConsents {
  asks: PageConsent[];
  grants: PageConsent[];
}

/** What happened to a page: a load (`started`, `finished`), a link opened outside or refused, its devtools. */
/** A gesture of an agent on a row of « Navigateurs », numbered (ESC-680): what it did, where the page was after it. */
export interface DrivePin {
  n: number;
  what: string;
  /** The page’s scroll, height and view after it, in CSS pixels. */
  y: number;
  height: number;
  view: number;
}

/** The driving of a row of « Navigateurs » (`drive_browser`, ESC-679; drawn by AB-8). */
export interface DriveView {
  browser: string;
  /** The agent that drives it, once it made a gesture. */
  agent: string | null;
  hand: 'agent' | 'user';
  /** « Ne plus laisser piloter »: until the row closes. */
  stopped: boolean;
  step: number;
  what: string;
  /** « Continuer » waits for the user (`wait_user`). */
  waiting: boolean;
  /** The agents asking to fill a password (C2). */
  passwordAsks: string[];
  pins: DrivePin[];
}

/** What the user did with the hand of a row. */
export type HandMove = 'take' | 'give' | 'stop' | 'continue';

/** Where the page of a row is: its scroll, its height, its view (the rail of an agent’s page). */
export interface DrivePlace {
  y: number;
  height: number;
  view: number;
}

export interface PageEvent {
  /** The page's key: its agent's id, or `browser:<id>` for a browser opened alone (ESC-657). */
  agentId: string;
  /** `consents`: an agent asked to read it, or its leaves changed (ESC-669): the window reads them again. `width`: an agent's capture shows it at the width in `url` (`full`, `tablet`, `mobile`) for its time, an empty `url` gives it back its own (ESC-670). `opens`: an
   * agent asked to open an address, or was answered (ESC-678, keyed by the agent): the bands read them again. `closed`:
   * its agent closed it; `undriven`: its agent no longer drives it. `mode`: its agent shows it at the width in `url`, for good
   * (`drive_browser`, ESC-679). `drive`: its driving changed (a gesture, the hand, « Continuer »; AB-8 draws it). */
  phase:
    | 'started'
    | 'finished'
    | 'outside'
    | 'popups'
    | 'refused'
    | 'responsive'
    | 'title'
    | 'consents'
    | 'width'
    | 'opens'
    | 'closed'
    | 'undriven'
    | 'mode'
    | 'drive';
  url: string;
  /** Its document's title, with `title` (cleaned by the backend). */
  title?: string;
}

/** What happened to an agent's page (ESC-667): a load, a web address it asked for (`wants`: the window offers it, opened
 * by a gesture of the user alone), another refused, a download or a permission refused, its title as the page wrote it. */
export interface AgentPageEvent {
  /** Its number, `p-<n>`. */
  page: string;
  /** `shown`: an agent showed it or a version of it, its row opened (ESC-673); `closed`: its row closed; `erased`: no
   * longer kept (its agent or its project gone, room made), its cards say so (AP-3); `version`: its agent showed another of its versions (`drive_browser`, ESC-679). */
  phase:
    | 'started'
    | 'finished'
    | 'wants'
    | 'refused'
    | 'download'
    | 'permission'
    | 'title'
    | 'shown'
    | 'closed'
    | 'erased'
    | 'proposed'
    | 'version';
  url?: string;
  title?: string;
}

/** An agent's page as the window draws it (AP-3, `pages::PageRow`): its row of « Navigateurs », its bar, its card. */
export interface AgentPageRow {
  /** `p-<n>`. */
  page: string;
  projectId: string;
  agentId: string;
  /** Its agent's name when it showed the page. */
  agentName: string;
  ticketId: string | null;
  title: string;
  /** `review`, `diagram`, `compare`, `html` or `custom`. */
  template: string;
  /** Its versions kept, the oldest first. */
  versions: { n: number; at: number }[];
  /** The version its row shows: the last, unless the user went back to another. */
  shown: number;
  /** Its row is open in « Navigateurs ». */
  open: boolean;
  /** The agent asked its row to wait (`open: quiet`). */
  quiet: boolean;
  loaded: boolean;
  /** The request of the box it carries (`a-<n>`, AP-4). */
  ask?: string | null;
  /** What the page proposed (`_/choose`, checked by the core), not sent yet: the band shows it in the request's words. */
  proposal?: PageProposal | null;
}

/** A page's proposal (`pages::PageProposal`): options of its request, and the note it joined. */
export interface PageProposal {
  ask: string;
  options: string[];
  note: string | null;
  at: number;
}

/** Where a page goes in the window, in its logical pixels. */
export interface PageBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** What a direct commit takes: the files it commits, and the files copied into the worktrees it never does. */
export interface CommitScope {
  files: FileChange[];
  leftOut: string[];
}

export interface RunCommand {
  id: string;
  name: string;
  command: string;
  /** Shell id: pwsh, powershell, bash, wsl. */
  shell: string;
  /** Folder relative to the project's, empty for the project itself. */
  cwd: string;
  /**
   * « Ouvrir à son lancement » (ESC-560): an http(s) address opened once it answers, empty for none. It may name the
   * ports of a worktree, `${ESCOUADE_PORT_BASE:-3000}` (`run-url.ts`).
   */
  url?: string;
  /** Where `url` opens: the page of a launch, or the system's browser (the page when absent). */
  openIn?: RunOpen;
}

export type RunOpen = 'page' | 'browser';

/** The launch commands Claude suggests for a project, and how many it gave that were refused (not one plain line, or too long). */
export interface RunSuggestion {
  commands: RunCommand[];
  refused: number;
}

/** A newer release found by the backend, kept there for its install. */
export interface FoundRelease {
  id: number;
  version: string;
  notes: string;
}

/** An update check or download that failed, as the backend explains it. */
export interface UpdateTrouble {
  /** The cause, in the language of the interface. */
  message: string;
  /** Whether to tell the user now: a check asked for, or failures in a row for long enough. Otherwise it is retried in silence. */
  show: boolean;
  /** The page of the release, to take the installer from in the browser when the download is what failed. */
  page: string | null;
}

export type CheckedUpdate = { kind: 'found'; update: FoundRelease } | { kind: 'none' } | { kind: 'failed'; trouble: UpdateTrouble };

export type DownloadedUpdate = { kind: 'ready' } | { kind: 'superseded' } | { kind: 'failed'; trouble: UpdateTrouble };

/** A command run in a worktree once it is made (setup) or before it is removed (teardown). */
export interface WorktreeStep {
  id: string;
  command: string;
  /** Shell id; the system's default one when not found. */
  shell: string;
  /** Folder relative to the worktree's, empty for the worktree itself. */
  cwd: string;
}

/** The setup and teardown Claude suggests for a project's worktrees, and how many steps it gave that were refused (not one plain line, or too long). */
export interface WorktreeSuggestion {
  setup: WorktreeStep[];
  teardown: WorktreeStep[];
  refused: number;
}

/** A service isola runs for a worktree. */
export interface IsolaService {
  name: string;
  /** "running", "stopped"…, as isola says it. */
  status: string;
  /** Its address through isola's proxy, else on its port; empty for a background process. */
  url: string;
  /** What tells it is up: its own port (the proxy answers before it does), else `url`. */
  probe: string;
}

/** `pr`: « En revue » (ESC-59), its pull request open on its host until it is merged there. */
export type Column = 'todo' | 'doing' | 'review' | 'pr' | 'done';

export interface Criterion {
  text: string;
  ok: boolean;
  note: string;
}

/** A page of the spec a ticket changes (`spectouch::SpecTouch`, ESC-846). */
export interface SpecTouch {
  /** From the repository's root: `.escouade/spec/a-distance/en-voiture.md`. */
  path: string;
  added: number;
  removed: number;
  /** Its first changed lines, `+ ` or `- ` first. */
  excerpt: string[];
}

/** What a ticket's work changes of the spec (`spectouch::TicketSpec`): its pages and their unified diff. */
export interface TicketSpec {
  pages: SpecTouch[];
  diff: string;
}

export interface Ticket {
  id: string;
  projectId: string;
  key: string;
  title: string;
  description: string;
  criteria: Criterion[];
  /** The features in place so far, as its agent last listed them (1 to 8 short lines). */
  progress: string[];
  maxLoops: number;
  column: Column;
  /** Order in "À faire": the lowest first. */
  rank: number;
  /** The ids of the tickets of its project it comes after ("Après"): the autopilot starts it once they are all done. */
  after: string[];
  agentId: string | null;
  /** n of "Boucle n/max". */
  iteration: number;
  /** Every loop its agent began, rounds sent back included; 0 for a ticket saved before they were counted. */
  loops: number;
  partial: boolean;
  blocked: string | null;
  /** The block is a merge conflict: "L'agent résout" and "Annuler". */
  conflict: boolean;
  /** The validation step running ("Tests…"…). */
  step: string | null;
  outcome: string | null;
  /** The same in the language of the texts for Claude (what the comment published for the team quotes); the window shows `outcome`. */
  outcomeClaude: string | null;
  outcomeUrl: string | null;
  /** The commit its merge made on the target, here or by its pull request (ESC-67); null when it was not merged (push, kept, nothing to merge) or before 1.8. */
  outcomeCommit: string | null;
  /** Done and merged: the environments of its project's host, and whether it is deployed in each (ESC-67). */
  environments?: TicketEnv[];
  forced: boolean;
  reminded: boolean;
  cost: number;
  createdAt: number;
  startedAt: number | null;
  reviewAt: number | null;
  doneAt: number | null;
  /** Imported from an external ticket system: the ticket there, kept in step. */
  external: ExternalRef | null;
  /** An existing branch its agent takes up; empty: its own, `ticket/<key>`, made at its start. */
  branch: string;
  /** Its own target branch, over the Kanban's (« Branche cible », ESC-552); empty or absent: the Kanban's. */
  target?: string;
  /** Its validation stopped before any merge (ESC-552): its branch carries commits of this branch that its target lacks. */
  otherLine?: string | null;
  /** The model its agent runs, over the Kanban's (« Modèle » in its form, or the MCP `start_ticket`); empty: « Auto », the Kanban's, else the account's. */
  model: string;
  /** The effort its agent runs at, over the Kanban's; empty: « Auto », the Kanban's, else the account's. */
  effort: string;
  /** The account its agents start on and stay on (« Compte », ESC-153), by id; empty: « Auto », the current account of its harness. */
  account: string;
  /** Why it went back to « Auto » (its account removed, switched off or signed out), until it is saved again. */
  accountLost: string | null;
  /** The harness its agents run on (the autopilot starts them on it); null: the project's. */
  engine: EngineId | null;
  /** The images pasted or dropped in its form, in their order: its agent gets them with its first message. */
  images: TicketImage[];
  /** The files attached in its form that are no image it can show (any format, any size): its agent gets their paths with its first message. */
  files: TicketFile[];
  /** Shared with the team (ESC-190): its file `.escouade/tickets/<id>.yml`. Absent or null: this machine's alone. */
  shared?: Shared | null;
  /** A ticket of a team's Kanban (TS-6): who holds it, its conflicts. Absent: of this machine. */
  team?: TeamTicket | null;
  /** « Ne pas partager » (TS-6): a ticket of a team's Kanban that stays on this machine. */
  teamLocal?: boolean;
  /** The keys it had before it was poured into its team's Kanban (TS-7): it is found by them still. */
  formerKeys?: string[];
  /** The pages of the spec and the decisions it implements, as « Planifier » made it (ESC-262). */
  pages?: string[];
  decisions?: DecisionRef[];
  /** Its pull request, opened through its host's API by its validation (ESC-59), as last read. */
  pr?: TicketPr | null;
  /** The branch its validation pushed without a pull request (« Valider et pousser », ESC-63), and its CI as last read. */
  pushed?: BranchCi | null;
  /** The scheduled task that made it at one of its due times (ESC-448): « ⏱ programmée » on its card. */
  scheduled?: string;
  /** « Déplacer » of « Envoyer sur un serveur… » (ESC-8): it went to that server, which launches it; « Sur {serveur} » here. */
  sentTo?: { server: string; name: string; at: number } | null;
}

/** How often a scheduled task comes back (ESC-448). */
export type RhythmKind = 'daily' | 'weekly' | 'monthly' | 'cron';

/** The rhythm of a scheduled task, in the machine's time: `days` 1 (Monday) to 7 (Sunday), `day` 1 to 31. */
export interface Rhythm {
  kind: RhythmKind;
  days: number[];
  day: number;
  hour: number;
  minute: number;
  cron: string;
}

/** A ticket of an agent that comes back at fixed times, of one project (ESC-448), this machine's alone. */
export interface ScheduledTask {
  id: string;
  projectId: string;
  title: string;
  /** The prompt its tickets get (their description). */
  description: string;
  criteria: string[];
  maxLoops: number;
  engine: EngineId | null;
  account: string;
  model: string;
  effort: string;
  rhythm: Rhythm;
  /** « Lancer au retour d'Escouade, une seule fois ». */
  catchUp: boolean;
  paused: boolean;
  createdAt: number;
  since: number;
  lastDue: number | null;
  /** The ticket its last run made (by id). */
  lastTicket: string | null;
  lastRunAt: number | null;
  /** What became of its last due time when it made no ticket. */
  lastNote: string | null;
  /** Its next due time (ms), none while paused or awaiting the user's go-ahead. */
  next: number | null;
  /** The agent that made or last changed it (ESC-647); absent: the user. */
  author?: ScheduledAuthor | null;
  /** Made or changed by an agent, it waits for the user's go-ahead (ESC-647): no ticket until then. */
  awaiting?: boolean;
  /** What the user reads of it, that « Accepter » sends back (a task changed since is refused). */
  print?: string;
}

/** The agent that made or last changed a scheduled task (ESC-647). */
export interface ScheduledAuthor {
  agentId: string;
  agentName: string;
  projectId: string;
  ticketId?: string | null;
  ticketKey?: string | null;
  at: number;
}

/** A scheduled task as its form gives it: what is absent stays as it is. */
export interface ScheduledDraft {
  title?: string;
  description?: string;
  criteria?: string[];
  maxLoops?: number;
  engine?: EngineId | null;
  account?: string;
  model?: string;
  effort?: string;
  rhythm?: Rhythm;
  catchUp?: boolean;
  paused?: boolean;
}

/** The CI of a branch without a pull request (ESC-63, `branchci::BranchCi`): a project's target, or a ticket's pushed branch. */
export interface BranchCi {
  kind: string;
  host: string;
  namespace: string;
  name: string;
  branch: string;
  checks: CheckState | null;
  checksTotal: number;
  checksFailed: number;
  failed: FailedCheck[];
  /** Red since when (ms); null while it is not red. */
  redSince: number | null;
  checkedAt: number | null;
  /** Why its last reading failed, and since when (ms): the last state stays. */
  error: string | null;
  errorSince: number | null;
  /** Its host runs failed jobs again. */
  rerun: boolean;
}

/** Whose CI a window shows (`branchci::CiOf`): a project's target, a ticket's pushed branch or pull request, an agent's branch. */
export interface CiOf {
  kind: 'target' | 'pushed' | 'ticketPr' | 'agent';
  id: string;
}

/** The checks of a CI, as its window shows them (`branchci::CiDetail`). */
export interface CiDetail {
  branch: string;
  number?: number;
  word: string;
  hostName: string;
  checks: PrCheck[];
  can: PrDetail['can'];
}

/** The pull request of a ticket « En revue » (ESC-59), as its host last told it. */
export interface TicketPr {
  number: number;
  url: string;
  kind: string;
  host: string;
  namespace: string;
  name: string;
  target: string;
  branch: string;
  /** The host's word: « MR » on GitLab, « PR » elsewhere. */
  word: string;
  state: PrState;
  draft: boolean;
  checks: CheckState | null;
  checksTotal: number;
  checksFailed: number;
  approvals: number;
  changesRequested: boolean;
  openThreads: number;
  mergeable: boolean | null;
  checkedAt: number | null;
  /** Why its last reading failed (host out of reach, token expired), and since when (ms). */
  error: string | null;
  errorSince: number | null;
  /** Closed without a merge: « Remettre à faire » and « Terminer quand même ». */
  closed: boolean;
  /** Its preview's address (Vercel, Netlify, Cloudflare Pages…), from a deployment or a check of its branch (ESC-67). */
  preview?: string | null;
  /** The host's auto-merge is on: it merges by itself once the checks pass (ESC-62). */
  autoMerge?: boolean;
  /** How the repository lets it merge, read once it is open; null before. */
  mergeOptions?: MergeOptions | null;
  /** « Merger quand c'est vert » without the host's auto-merge: Escouade merges it with this strategy once approved and green. */
  mergeWhenGreen?: MergeStrategy | null;
  /** Why Escouade's merge did not go (its CI failed, the host refused), until the next gesture. */
  mergeNote?: string | null;
  /** The checks that failed at its last reading (ESC-60); `log`: its host keeps its log (not a CI of another kind). */
  failed: FailedCheck[];
  /** Its agent fixes its CI now: since when (ms). */
  fixing: number | null;
  /** How many times its agent was given its CI to fix (the autopilot: while below the ticket's loops). */
  fixes: number;
  /** Fixed and pushed: the autopilot waits for its CI to run again. */
  awaitingCi: boolean;
  /** Why the last fix did not go to its end. */
  fixError: string | null;
  /** What its agent was last given (ESC-61): its CI, its review's comments, or its branch to bring up to its target. */
  fixKind: TicketPrFix;
  /** The review's comments not resolved that came since its last push of fixes, not given to its agent yet (ESC-61). */
  feedback: number;
}

export type TicketPrFix = 'ci' | 'reviews' | 'merge' | 'rebase';

export interface FailedCheck {
  name: string;
  url: string | null;
  log: boolean;
}

/** An environment of the project's host, and whether a done ticket is deployed in it (ESC-67). */
export interface TicketEnv {
  name: string;
  url?: string | null;
  deployed: boolean;
}

/** A deployment in an environment (`forge::Deployment`). */
export interface Deployment {
  environment: string;
  state: string;
  url: string | null;
  /** The commit it deployed, when the host tells it. */
  sha?: string;
  /** When it was made (seconds since 1970). */
  created?: number;
  author?: string;
  /** Its job's address. */
  log?: string | null;
}

/** A project's code host (`forge::connect::CodeHost`, ESC-390): its remote recognised by a host whose plugin is on. */
export interface CodeHost {
  kind: string;
  name: string;
  /** Its word for a pull request: « PR », « MR » on GitLab. */
  word: string;
  pullRequests: boolean;
  deployments: boolean;
}

/** An environment as the view « Environnements » shows it (`deploys::Environment`). */
export interface Environment {
  name: string;
  url?: string | null;
  production: boolean;
  /** What runs there: its newest deployment that succeeded. */
  running?: Deployment | null;
  /** Its newest deployment, when it is not the one that runs (under way, or failed). */
  latest?: Deployment | null;
  failed: boolean;
}

/** The environments of a project, as last read (`deploys::ProjectEnvironments`). */
export interface ProjectEnvironments {
  projectId: string;
  environments: Environment[];
  readAt?: number | null;
  error?: string | null;
  /** The host has no deployments (Gitea, Forgejo, Azure DevOps). */
  unsupported: boolean;
  host: string;
  /** The deployments of a commit of the agents' own branches, previews included. */
  branches?: BranchDeployment[];
}

/** A deployment of a commit of these agents' own branches. */
export interface BranchDeployment {
  deployment: Deployment;
  agents: string[];
}

export type MergeStrategy = 'merge' | 'squash' | 'rebase' | 'semiLinear';

/** How a repository lets a pull request merge (ESC-62). */
export interface MergeOptions {
  strategies: MergeStrategy[];
  autoMerge: boolean;
}

/** How « Merger » or « Merger quand c'est vert » went: merged now, by the host's auto-merge, or Escouade waits. */
export type MergeHow = 'merged' | 'host' | 'escouade';

/** Someone of the team, as the shared tickets' files name them (ESC-190). */
export interface Person {
  name: string;
  id: string;
}

/** What a shared ticket's file says beside the ticket, and how it stands with it (ESC-190). */
export interface Shared {
  /** Its file's name, without `.yml`. */
  id: string;
  /** Its key as its author gave it. */
  key: string;
  author: Person;
  takenBy: Person | null;
  updatedBy: Person | null;
  created: string;
  after: string[];
  external: { source: string; key: string; url: string } | null;
  /** Its author is this machine's user: only then does the autopilot start it. */
  mine: boolean;
  seen: string;
  /** Why its file is not read (a git conflict, a file that cannot be read). */
  problem: string | null;
  conflict: boolean;
  newer: boolean;
  /** Its file is gone from the folder. */
  gone: boolean;
  /** Its author stopped sharing it while this machine's agent had it. */
  left: boolean;
  /** « Masquer chez moi ». */
  hidden: boolean;
}

/** Who holds a ticket of the team (TS-6). */
export interface TeamHolder {
  name: string;
  device: string;
  mine: boolean;
  /** Since when, until when its lease runs (ms). */
  since: number;
  until: number;
  /** Its lease ran out: free, « interrompu chez Alice ». */
  interrupted: boolean;
  /** Its machine renewed nothing for so many minutes. */
  unreachableMin: number | null;
  /** A machine of the team (OE-6): « Pris par l'Overseer d'équipe (machine build-1) ». */
  machine?: boolean;
}

/** A write of this machine that lost to a teammate's (TS-6, §4.3). */
export interface TeamConflict {
  field: string;
  by: string;
  stamp: string;
  mine: unknown;
  theirs: unknown;
  /** A description changed on both sides that did not merge three ways. */
  unmerged: boolean;
}

/** A ticket of a team's Kanban (TS-6). */
export interface TeamTicket {
  object: string;
  claim: string;
  keyed: boolean;
  holder: TeamHolder | null;
  token: number | null;
  version: number;
  assignee: string | null;
  assigneeName: string | null;
  assignedMe: boolean;
  /** Assigned to a machine of the team (OE-3, « Confier à la machine de l'équipe »): its team's Overseer launches it. */
  assignedMachine?: boolean;
  /** Created by the team's Overseer (OE-3): its mark written by a machine of the team. */
  byOverseer?: boolean;
  teammate: boolean;
  /** The other members who last wrote its title, description or criteria (ESC-645): its text is theirs. */
  writtenBy?: string[];
  /** The other member who wrote its assignment; null when I did, or nobody. */
  assignedBy?: string | null;
  /** The stamps of those writes, as last read, and those I accepted. */
  foreign?: string[];
  accepted?: string[];
  /** Assigned to me with a teammate's text not accepted: nothing starts it before « Accepter ». */
  toAccept?: boolean;
  conflicts: TeamConflict[];
  dismissed: string[];
  refused: string | null;
  /** A passage of its agent under way (TS-17): offered to this machine, or by it. */
  handoff?: TeamHandoff | null;
}

/** A passage of a ticket's agent to a teammate or to the team's machine (TS-17). */
export interface TeamHandoff {
  object: string;
  fromName: string;
  fromDevice: string;
  toName: string;
  toDevice: string;
  /** Offered to this machine (« Alice te passe DEM-41 · Prendre »), or by it (« Passé à Bob · Annuler »). */
  incoming: boolean;
  outgoing: boolean;
  /** To a machine in server mode. */
  machine: boolean;
  branch: string;
  remote: string;
  patch: boolean;
  engine: string;
  agent: string;
  at: number;
  agentId: string | null;
  /** The passage's deposit on the team server (hex): its author erases it once the offer is over (SR2-03). */
  file?: string;
}

/** Whom an agent can be passed to (TS-17). */
export interface HandoffTarget {
  device: string;
  name: string;
  machine: boolean;
  mine: boolean;
}

/** What the window of the passage shows (TS-17). */
export interface HandoffPlan {
  ticketId: string;
  key: string;
  title: string;
  agentId: string | null;
  agentName: string;
  engine: EngineId | null;
  branch: string;
  remote: string;
  dirty: string[];
  running: boolean;
  /** Its session of Claude Code goes with it, encrypted (TS-17b). */
  session: boolean;
  targets: HandoffTarget[];
  refusal: string | null;
}

/** The harnesses this machine can take a passage on (TS-17). */
export interface TakeChoice {
  preferred: EngineId | null;
  engines: EngineId[];
}

/** A file of a ticket other than an image: a copy in the ticket's folder, `files/<file>`. */
export interface TicketFile {
  name: string;
  /** `<uniq>/<name>`, under the ticket's `files/` folder. */
  file: string;
  /** In bytes. */
  size: number;
}

/**
 * A file a ticket's form sends: one the ticket has (`file`, `path` empty), or a copy the form made in the drafts (`path`, the
 * copy's own, `file` empty). The backend moves the copies into the ticket's folder and erases the files left out of the list.
 */
export interface DraftFile {
  name: string;
  file: string;
  path: string;
}

/** An image of a ticket: its content is a file of the ticket's folder, never in the tickets' JSON. */
export interface TicketImage {
  name: string;
  mediaType: string;
  /** Its file in the ticket's folder. */
  file: string;
}

/** An image of a ticket with its content (base64), for its form to show. */
export interface TicketImageData extends TicketImage {
  data: string;
}

/** An image a ticket's form sends: one the ticket has (`file`), or one pasted or dropped (`data`, base64); the other one empty. */
export interface DraftImage {
  name: string;
  mediaType: string;
  file: string;
  data: string;
}

/** Where a new agent's worktree starts, its base: the folder's branch (HEAD), the board's target, or a branch named (local, or remote such as `origin/x`). */
export type WorktreeBase = { kind: 'head' } | { kind: 'target' } | { kind: 'branch'; branch: string };

export type BoardAction = 'merge' | 'pr' | 'push' | 'keep';

export interface BoardSettings {
  action: BoardAction;
  target: string;
  strategy: 'merge' | 'squash' | 'rebase';
  draft: boolean;
  /** Who its pull requests ask for a review, and their labels (ESC-59). */
  reviewers: string[];
  labels: string[];
  /** Once the review's fixes are pushed, « Corrigé dans abc1234 » under each thread (ESC-61): off by default; never resolved. */
  replyThreads: boolean;
  /** How « L'agent met à jour la branche » brings the target in (ESC-61): a merge, or a rebase pushed with --force-with-lease. */
  prUpdate: 'merge' | 'rebase';
  testsFirst: boolean;
  testCommand: string;
  cleanup: boolean;
  conventional: boolean;
  conflict: 'ask' | 'agent' | 'abort';
  maxParallel: number;
  model: string;
  effort: string;
  mode: string;
  autopilot: boolean;
  /** « Pause quand la CI de la cible est rouge » (ESC-63): off by default. */
  pauseOnRedTarget?: boolean;
  /** « Relire avant de valider » (LR-5, ESC-57): « Valider » asks first when files of the agent's turn are not reviewed; never blocks. Off by default. */
  reviewBeforeApprove?: boolean;
  /** A team's Kanban (TS-6, C11-A): the autopilot takes the team's « À faire » too, not only what is assigned to me. */
  teamTakeTodo?: boolean;
  prefix: string;
  nextNumber: number;
}

export interface TicketDraft {
  title: string;
  description: string;
  criteria: string[];
  maxLoops: number;
  /** The ids of the tickets it comes after, the whole list. */
  after: string[];
  /** An existing branch for its agent to take up; absent or empty: the ticket's own. Given again when editing, to keep it. */
  branch?: string;
  /** Its own target branch (ESC-552); empty: the Kanban's; absent: it stays as it is. */
  target?: string;
  /** Its images, the whole list; absent: they stay as they are. */
  images?: DraftImage[];
  /** Its other files, the whole list; absent: they stay as they are. */
  files?: DraftFile[];
  /** Its harness (« Harness »), null for the project's; absent: it stays as it is. */
  engine?: EngineId | null;
  /** Its account, model and effort (ESC-153), empty for « Auto »; absent: they stay as they are. */
  account?: string;
  model?: string;
  effort?: string;
  /** « Partager avec l’équipe » (ESC-190): absent, as it is (a new ticket: as the project’s « Partager chaque nouveau ticket »). */
  shared?: boolean;
  /** « Ne pas partager » of a new ticket of a team's Kanban (TS-6). */
  teamLocal?: boolean;
}

export interface RecipeStep {
  command: string;
  /** Relative to the worktree. */
  dir: string;
}

export interface RecipeProcess {
  name: string;
  command: string;
  dir: string;
  env: Record<string, string>;
  /** Answers over HTTP once the process is ready (not waited for when empty). */
  url: string;
}

export interface TestRecipe {
  prepare: RecipeStep[];
  processes: RecipeProcess[];
  /** The address that shows the feature itself; else the first process's url. */
  open: string;
}

/** What the user read and let run of an isola launch: the worktree's .isola.toml and the address to open. */
export interface IsolaApproval {
  config: string;
  open: string;
}

export type LaunchStatus = 'running' | 'stopped' | 'done' | 'crashed';

/** A launch command's latest run (none before its first launch). */
export interface LaunchState {
  status: LaunchStatus;
  /** Terminal of the running process. */
  ptyId: string | null;
  name: string;
  /** Stopped on purpose: its exit is not a crash. */
  stopping: boolean;
  code: number | null;
  startedAt: number;
  /** When the user last typed Ctrl+C in its view (ESC-396): an exit soon after is a stop, not a crash. */
  interruptedAt?: number;
}

export interface Worktree {
  path: string;
  branch: string;
  baseBranch: string;
  /** The branch was there before the agent (« Nouvel agent sur une branche… »): deleting the worktree leaves it. */
  existing?: boolean;
  /** The branch was made for the agent under the name the user typed (ESC-155): the agent's, never renamed. */
  namedBranch?: boolean;
  /** Of a project of several repositories (ESC-169): `path` is its folder, with a worktree of each of these at `path/<repo>`, all on `branch`. */
  repos?: RepoWorktree[];
}

/** The worktree of one repository in an agent's folder (ESC-169). */
export interface RepoWorktree {
  repo: string;
  baseBranch: string;
}

/** The state of one repository of a project of several (ESC-169). */
export interface RepoGit {
  repo: string;
  /** "(detached)" for a detached HEAD; empty when its folder is gone. */
  branch: string;
  upstream: string | null;
  ahead: number;
  behind: number;
  hasRemote: boolean;
  hasCommit: boolean;
  modified: number;
  added: number;
  deleted: number;
  gone: boolean;
}

/** What merging an agent would do in one of its repositories (ESC-169). */
export interface RepoMerge {
  repo: string;
  base: string;
  /** Commits of its branch not in the base: none, nothing to merge there. */
  commits: number;
  add: number;
  del: number;
  /** Why it can't be merged. */
  problem: string | null;
  conflicts: string[];
}

/** A worktree of the project's repository an agent without one of its own went into by itself (ESC-161: `EnterWorktree`, a `cd`), as its session last said. */
export interface FoundWorktree {
  path: string;
  branch: string;
}

/** What « Intégrer <base> » did: the base was in the agent's branch already, went in, or stopped on conflicts the agent was asked to resolve (a rebase is undone). */
export type Integration = { kind: 'upToDate' } | { kind: 'done' } | { kind: 'conflict'; files: string[]; rebase: boolean };

/** A request waiting for the user, as the agent's view sums it up: each text capped, the card in the conversation has it whole. */
/** « Résumé de la boîte « À toi » » (ESC-513). */
export type InboxSummary = 'every30' | 'hourly' | 'never';

export interface PendingRequest {
  /** The item's id in the conversation, which the answer names. */
  id: string;
  kind: 'permission' | 'question';
  /** The tool asking (AskUserQuestion for a question). */
  tool: string;
  /** What the tool is asked to act on, as the card sums it up, its line breaks kept. */
  arg: string;
  description: string | null;
  /** Why Claude Code asks. */
  reason: string | null;
  /** `multi`: several options can be ticked. */
  questions: { question: string; options: string[]; multi?: boolean }[];
  /** A text was cut: what is shown is not the whole request. */
  cut: boolean;
  /** Claude Code would refuse it by default: it is not allowed in one click. */
  defaultNo: boolean;
  /** A permission can be allowed for good (« Toujours autoriser ») or, with `alwaysScope`, for the session. */
  canAlways?: boolean;
  /** What « always » stands for: the rest of the session (Codex, Copilot CLI), the agent alone (Cursor CLI), else the rules the harness keeps. */
  alwaysScope?: 'session' | 'agent' | null;
}

/** Where an agent’s remote control comes from. */
export type RemoteSource = 'hand' | 'project' | 'global';

export interface Agent {
  id: string;
  projectId: string;
  name: string;
  named: boolean;
  /** The harness it runs on, one at a time ('claude' for an agent saved before 1.8); a copy takes the original's. */
  engine: EngineId;
  model: string;
  effort: string;
  mode: string;
  /** The mode its work resumes in once a plan is approved (`planResume`, ESC-277): the one before Plan. */
  planFrom?: string;
  sessionId: string | null;
  /** The latest entry of its session (the uuid of its latest assistant message): where a copy made now forks it. */
  lastEntry: string | null;
  /** A copy of another agent: the original’s session, which its starts fork until a turn gives it its own. */
  forkOf: string | null;
  /** Where the copy forks it: the original’s latest entry when it was copied (null: the whole session). */
  forkAt: string | null;
  /** Where its conversation goes on from after a turn a safeguard refused (ESC-416), until a turn ends well. */
  refusalCut?: { of: string | null; at: string | null };
  /** Its last turn was refused by a safeguard of Anthropic: its card says « Refusé ». */
  refused?: boolean;
  cwd: string;
  worktree: Worktree | null;
  /** Its worktree waits for its first message (ESC-156): named first, it gets its branch and its folder under that name. Absent once made, or never waited for. */
  worktreePending?: boolean;
  /** Without a worktree of its own: the one it went into by itself (ESC-161), whose pull requests it follows. */
  foundWorktree?: FoundWorktree;
  createdAt: number;
  archived: boolean;
  /** Why its worktree, its ticket over, was kept: work nothing else keeps (ESC-143). */
  worktreeKept?: string;
  status: AgentStatus;
  tokens: number;
  cost: number;
  activeMs: number;
  touchedFiles: string[];
  lastActivity: number;
  prompts: number;
  activeSince: number | null;
  alive: boolean;
  /** « Outils d’Escouade au prochain démarrage »: its live process has none of Escouade’s tools, which its next one gets (ESC-91). */
  escouadeNext: boolean;
  /** Ids of the question and permission items waiting for an answer, in the order they were asked. */
  pending: string[];
  /** The same requests summed up, in the same order: what « Vue d’ensemble » shows without the conversation. */
  requests: PendingRequest[];
  /** The temperature of its cache (ESC-398): absent until a turn told something cached. */
  heat?: CacheHeat | null;
  contextTokens: number;
  /** Size of the context window of the conversation's model (0 until a turn told it). */
  contextWindow: number;
  /** Tokens of the running turn so far; `tokens` includes them once the turn ends. */
  liveTokens: number;
  /** Estimated cost (list prices) of the running turn so far; `cost` gets the exact figure at its end. */
  liveCost: number;
  /** Remote Control: reachable from claude.ai / the Claude app (its process stays up), whatever turned it on. */
  remoteControl: boolean;
  /** What turned it on: the user by hand, its project’s setting, or the setting for all agents; null while it is off. */
  remoteSource: RemoteSource | null;
  /** Set apart by hand (« Désactiver le remote control », a setting covering the agent or not): off in spite of a setting, until turned on by hand. */
  remoteOff: boolean;
  /** The Claude Code interface (« Vue Claude Code ») that runs was started with the remote control; null while no interface runs. */
  interfaceRemote: boolean | null;
  remoteSession: string | null;
  /** The session on claude.ai. */
  remoteUrl: string | null;
  /**
   * Link state reported by Claude Code ("ready", "connected"…), null without a live link. In Claude Code's view it is the interface's,
   * whatever the agent's remote control says (an open interface keeps its link until its next launch): "connected" (then `remoteUrl` is
   * its session), "unavailable" when the interface runs but Claude Code did not open the remote control (no claude.ai subscription,
   * network, proxy or organization policy; the agent's conversation says so in a notification), or null.
   */
  remoteState: string | null;
  /** Stopped by the usage limit: when it is sent "continue" by itself (epoch ms). */
  resumeAt: number | null;
  /** The board's ticket it works on. */
  ticketId: string | null;
  /** What the agent last reported of its work through Escouade's MCP server (120 characters at most), until its next report. */
  progressLine: string | null;
  /**
   * The agent that made it asks the user to delete it (`delete_agent`, ESC-511): `by` is that agent's id, `at` since when,
   * `worktree` the box it asks for (null: as the window has it). Shown on its card until the user confirms or refuses.
   */
  deleteAsk?: DeleteAsk;
  /** Its pull requests (ESC-64), as its code host last told them, the ones to merge first: none when its host has no client yet. */
  prs: PullRequest[];
  /** The code host's word for them: « MR » on GitLab, « PR » elsewhere; null until read. */
  prWord: string | null;
  /** The plugin that serves its code host does not answer (switched off, stopped, crashed): why, said on its card; its
   * pull requests read last stay. Absent when it answers. */
  prDown?: string;
  /** Its branch pushed without a pull request (ESC-63): its CI as last read, the pill under its card. */
  branchCi?: BranchCi | null;
  /** The ticket's protocol, appended to Claude Code's system prompt. */
  appendPrompt: string | null;
  /** First of the 10 ports reserved for its test launches. */
  portBase: number | null;
  /** How to launch its worktree for a test, as it last wrote it. */
  recipe: TestRecipe | null;
  /** The recipe the user read and let run: the same content as `recipe`, else it is asked again. */
  approvedRecipe: TestRecipe | null;
  /** The .isola.toml (and the address to open) the user read before isola ran the worktree's services. */
  approvedIsola: IsolaApproval | null;
  /** The Claude account it runs on (an `Account`'s id), where its session is kept. */
  account: string;
  /** The account it ran on before « Reprendre sur <compte> » moved it, until a turn ends on the new one: a turn that fails there is the resume’s failure. */
  movedFrom: string | null;
  /** The harness it left by a handover (« Continuer sur <harness> »): set aside until `until` (the reset of its quota; null: left with quota to spare), then offered back, never gone back to by itself. */
  handedFrom: HandedFrom | null;
  /** Stopped by a sign-in of its account that Claude Code could not refresh (ESC-162): the account is to sign in again, and the agent goes on by itself once it has. */
  signIn: SignInWait | null;
  /** What it is doing right now ("Lit src/db.ts", "Lance npm test"…), during a turn. */
  activity: string | null;
  /** The setup of its new worktree under way: the step running ("1/2 · npm ci"). */
  setup: string | null;
  /** isola runs its worktree's services: its test launch goes through it, with no recipe. */
  isola: boolean;
  /** How far it is through a plan (its task list, its subagents, its workflows), worked out by the backend from its stream; absent until it has any. */
  plan?: PlanState;
  /** The skills and plugins it and its subagents used, for the « Workspace » (the backend's canvas summary); absent until it has any. */
  canvas?: CanvasSummary;
  /** « Vue Claude Code »: it runs in Claude Code's own interface, in a terminal, not in Escouade's conversation view. */
  terminal: boolean;
  /**
   * Its session started in Claude Code's Code Mode (ESC-553): it is resumed in its terminal alone, never in the
   * conversation's stream. Absent when it did not.
   */
  codeMode?: boolean;
  /**
   * « Vue OpenCode »: its harness's interface, in a terminal, joined to the process Escouade drives, which goes on (the
   * conversation keeps up with what is done there). Never with `terminal`.
   */
  attached: boolean;
  /** The terminal of that interface (either) while it runs. */
  terminalId: string | null;
  /** How the last run of that interface ended; null until it ended (the backend puts it back to null when it starts one). */
  tuiExit: TuiExit | null;
  /** A discussion of the Docs tab (ESC-261): its role, its subject and what it proposes for the spec. Absent for any other agent. */
  discussion?: Discussion;
}

/** The role of a discussion of the Docs tab (ESC-261): the spec writer, or the product agent of a brainstorm. */
export type DiscussionKind = 'discussion' | 'brainstorm';

/** What makes an agent a discussion of the Docs tab (ESC-261). */
export interface Discussion {
  kind: DiscussionKind;
  subject: string;
  /** The pages it proposes, a change each, not poured yet. */
  pages: DiscussionPage[];
  /** The decisions it proposes, not poured yet (no number until poured). */
  decisions: DocsDecision[];
  /** What « Verser dans la spec » wrote so far; absent until then. */
  poured?: DiscussionPoured;
  /** What « Planifier » made of it (ESC-262); absent until then, and once cancelled. */
  planned?: DocsPlan;
}

/** A ticket « Planifier » made (ESC-262). */
export interface DocsPlanMade {
  id: string;
  key: string;
  title: string;
}

/** What a « Planifier » did (ESC-262): the tickets made in « À faire », those left out because the board has them. */
export interface DocsPlan {
  id: string;
  /** When (ms). */
  at: number;
  /** The discussion it was asked from (its agent); absent: from the Specification. */
  discussion?: string;
  pages: string[];
  decisions: DecisionRef[];
  made: DocsPlanMade[];
  /** Proposed again by the planner, left out: `key` is the ticket of the board it repeats. */
  skipped: { title: string; key: string }[];
  cancelled: boolean;
}

/** What the Specification shows of the planning (ESC-262): the changes without tickets, the latest plan. */
export interface DocsPlanning {
  pages: string[];
  decisions: DecisionRef[];
  last?: DocsPlan;
  running: boolean;
}

/** What « Annuler » of a planning did: the tickets removed, and those kept because they started. */
export interface DocsPlanCancelled {
  removed: string[];
  kept: string[];
}

export interface DiscussionPage {
  path: string;
  /** The page's text before its first change; null: a new page. */
  before: string | null;
  /** The page as it would be written. */
  page: DocsPage;
  added: number;
  removed: number;
}

export interface DiscussionPoured {
  /** When it was last poured (ms). */
  at: number;
  pages: string[];
  /** The decisions proposed in the register (their ids, ESC-303). */
  decisions: DecisionRef[];
}

/** A gap of a page (its index) that a discussion settles: gone from the page once its change is poured. */
export interface DiscussionGap {
  page: string;
  index: number;
}

/** What a gesture of the spec gives « Nouvelle discussion »: its role, its subject, its first message, the gap it settles. */
export interface DiscussionPreset {
  kind: DiscussionKind;
  subject: string;
  message?: string;
  gap?: DiscussionGap;
}

/** What « Nouvelle discussion » asks for. */
export interface DiscussionStart {
  kind: DiscussionKind;
  subject: string;
  /** The documents joined, already filed in the drive. */
  documents: string[];
  /** The first message, when it is not the subject (a gesture of the spec). */
  message?: string | null;
  gap?: DiscussionGap | null;
  engine?: EngineId | null;
  account?: string | null;
  model?: string | null;
}

/** The end of Claude Code's interface (« Vue Claude Code »), as the backend saw it. */
export interface TuiExit {
  /** The exit code of its process (null: none, it was killed). */
  code: number | null;
  /** It stopped less than 20 s after it started: something is wrong, it is not the user quitting. */
  quick: boolean;
  /** Claude Code found no conversation for the session to resume: the backend already replaced it with a new one. */
  sessionLost: boolean;
}

/** Where a plan's task list comes from: the agent's task tools (what the stream tells), or a plan file of its folder. */
export type PlanSource = 'tools' | 'plan';

export type PlanTaskStatus = 'pending' | 'inProgress' | 'done';

/** How a subagent or a workflow run is going; 'interrupted': the process that ran it is gone, or its turn was stopped, before it ended. */
export type RunStatus = 'running' | 'done' | 'failed' | 'stopped' | 'interrupted';

export interface PlanTask {
  /** Claude Code's id for it (a number as text with the task tools, the rank with TodoWrite). */
  id: string;
  title: string;
  status: PlanTaskStatus;
  /** What it is doing while in progress ("Running tests"). */
  active?: string;
  /** Steps done and in all, when a plan file counts them. */
  steps?: [done: number, total: number];
  /** The ids of the tasks it waits for. */
  blockedBy?: string[];
}

/** A subagent the agent launched (a `Task` / `Agent` call). */
export interface SubAgent {
  /** The id of the call that launched it. */
  id: string;
  title: string;
  /** Its type ("Explore"…). */
  kind?: string;
  /**
   * The model it runs on: the one its messages tell ("claude-haiku-5-5"), once one came, else the one its call asked for,
   * as it wrote it ("haiku"). Its call may name none (its agent's definition chooses, or it inherits the agent's).
   */
  model?: string;
  status: RunStatus;
  background: boolean;
  /** Tools it used. */
  tools: number;
  tokens?: number;
  startedAt: number;
  endedAt?: number;
  /** What it does now ("Édite src/a.ts"), while it runs, in the language of the moment. */
  doing?: string;
  /** The id of the task it works on, when it can be told. */
  planTask?: string;
  /** The call of the subagent that launched it, when one did (a subagent's subagent). */
  parent?: string;
  /** Claude Code's id of its task, once a frame told it: what « Arrêter » stops and what the agent writes to. */
  taskId?: string;
}

/** What the conversation keeps of a subagent once it ended, on the item of its call: the plan forgets its row (30 at most, none after a reset). */
export interface SubagentRun {
  status: RunStatus;
  /** The model it ran on, as its row last had it. */
  model?: string;
  tokens?: number;
  tools: number;
  startedAt: number;
  endedAt?: number | null;
}

/** How a subagent's files stood when its transcript was last read (Claude Code view): the transcript's size in bytes, and when it last changed in ms (the later of it and its meta file). Given back to the next read, which answers `null` while nothing changed. */
export interface TranscriptCursor {
  len: number;
  mtime: number;
}

/** What a read of a subagent's transcript gives in the Claude Code view (`subagent_transcript`; `null` instead when the cursor given is still current). */
export interface SubagentRead {
  /** Its whole thread, which replaces the one shown. */
  items: ConvItem[];
  /** The cursor to give back; null while there is no file yet (the next read looks for it again). */
  cursor: TranscriptCursor | null;
  /** How its files say it ended, which the view's frames never do (stopped in Claude Code's interface, an API error): the backend has ended its row of the plan then, if it still ran, and sent the agent. */
  ended: 'stopped' | 'failed' | null;
  /** The model its messages tell (the backend has put it on its row of the plan then). */
  model?: string | null;
}

/** A workflow of Claude Code the agent runs. */
export interface WorkflowRun {
  /** Claude Code's id of its task. */
  id: string;
  name?: string;
  title: string;
  status: RunStatus;
  /** The phase and the agent running now ("Phase 1 : lecteur A"). */
  now?: string;
  tools: number;
  tokens: number;
  startedAt: number;
  endedAt?: number;
}

/**
 * What a background task is: `command` = a Bash call run in the background, `monitor` = the Monitor tool, `remote` = a
 * remote agent, `teammate` = an in-process teammate. (A workflow is a `WorkflowRun`; a subagent has its own row.)
 */
export type BgKind = 'command' | 'monitor' | 'remote' | 'teammate';

/** A task Claude Code runs in the background for an agent (ESC-14). */
export interface BgTask {
  /** Claude Code's id of the task. */
  id: string;
  kind: BgKind;
  /** The tool's description ("Ticker"). */
  title: string;
  /** The command line, 2000 characters at most; absent when unknown. */
  command?: string;
  status: RunStatus;
  /** In ms (epoch). */
  startedAt: number;
  endedAt?: number;
  /** Claude Code's last words on it: 'Background command "Ticker" completed (exit code 0)', 'Monitor "Watch" stream ended'; for one stopped, only its description. */
  summary?: string;
  /** The id of the tool call that launched it. */
  call?: string;
  /** The task id of the subagent that owns it, when one does. */
  parent?: string;
  outputFile?: string;
}

/** A time Claude Code will start a turn of the agent by itself (ESC-138): a job of its session (`CronCreate`) or the next wake-up of a dynamic loop (`ScheduleWakeup`). */
export interface Wake {
  /** The job's id, `loop` for a loop's wake-up. */
  id: string;
  kind: 'cron' | 'loop';
  /** When it fires (the next time, for a recurring job), in ms (epoch). */
  at: number;
  recurring: boolean;
  /** Written down by Claude Code: it outlives the process. */
  durable: boolean;
  /** The job's schedule as Claude Code tells it ("17 8 22 10 *"). */
  schedule?: string;
  /** The job's prompt, the reason of a loop's wake-up. */
  prompt?: string;
}

/** An agent of Escouade the agent set to work through the MCP server (ESC-138): by its id, or by the ticket whose agent it started, sent back or resumed (a key or an id). */
export interface Driven {
  agent?: string;
  ticket?: string;
  /** When it was last driven, in ms (epoch). */
  at: number;
}

/** The end of the output of a background task (`task_output`): 8 KiB at most while it runs, 256 KiB at most once it ended. */
export interface TaskOutput {
  output: string;
  /** The size of the whole output, in bytes. */
  totalBytes: number;
  /** The start of the output is missing. */
  truncated: boolean;
  /** Where it was read: the running process, its output file (the process is gone, or the Claude Code view), or nowhere (a workflow, a remote agent, no file). */
  source: 'process' | 'file' | 'none';
}

/** A skill (a call of `Skill`) or a plugin (the server of a tool `mcp__<server>__<tool>`) a thread used. */
export interface KitUse {
  kind: 'skill' | 'plugin';
  name: string;
  calls: number;
  /** Its calls running now. */
  running: number;
  /** Its first call (absent: saved before it was kept). */
  firstAt?: number;
  lastAt: number;
}

/** What the « Workspace » reads of an agent without its conversation: its tools, and each subagent's by its call. */
export interface CanvasSummary {
  tools: KitUse[];
  /** Each subagent's tools and latest terminal calls. */
  subs: { call: string; tools: KitUse[]; commands?: CommandRun[] }[];
  /** The pages published with `Artifact`, by address, by any thread. */
  artifacts?: { url: string; title: string; versions: number; at: number }[];
  /** The publications running: their address comes with their result. */
  publishing?: { call: string; name: string; since: number }[];
  /** The agent's own latest terminal calls (5 at most). */
  commands?: CommandRun[];
}

/** A terminal call (`Bash` in the foreground) of a thread: the window tells the test runs among them. */
export interface CommandRun {
  call: string;
  command: string;
  startedAt: number;
  endedAt?: number | null;
  failed: boolean;
  /** Cut short by the end of the process (a restart): neither passed nor failed. */
  stopped?: boolean;
}

/** How far an agent is through a plan: its task list, its subagents, its workflows. */
export interface PlanState {
  source: PlanSource | null;
  /** The plan file of the agent's folder (relative to it) that the tasks come from (source 'plan'), or that an agent keeping its own task list (source 'tools') is following, when one of its tasks is the plan's. Whether there is a task list is `tasks.length`, not `source`. */
  planFile?: string;
  /** The plan's title (the first heading of its file, without « Implementation Plan »), whatever the source; else the window falls back to the ticket's, then the agent's name. */
  title?: string;
  /** At most 100. */
  tasks: PlanTask[];
  /** All the subagents running, then the latest ended: 30 at most. */
  agents: SubAgent[];
  /** Every subagent launched since the plan was reset, those whose row went included. */
  launched: number;
  /** At most 10. */
  workflows: WorkflowRun[];
  /** The tasks running in the background (commands, monitors, remote agents, teammates), then the 10 latest ended: 40 at most. */
  bgTasks: BgTask[];
  /** The times Claude Code will start a turn by itself, 10 at most; absent when none. */
  wakes?: Wake[];
  /** The agents of Escouade it drives, the latest last, 20 at most; absent when none. */
  driven?: Driven[];
}

/** A choice of Claude Code's model picker: an alias or a full id, and the model it stands for. */
export interface ModelInfo {
  value: string;
  /** Full model id, e.g. "claude-sonnet-5-5". */
  resolvedModel: string;
  /** It takes the permission mode `auto`, as Claude Code tells it (absent for a model without it, or a version that tells it of none). */
  supportsAutoMode?: boolean;
  /** Its name in Claude Code's `/model` ("Opus 5.5"), absent when it tells none. */
  displayName?: string;
  /** It takes an effort (absent: none), and which. */
  supportsEffort?: boolean;
  supportedEffortLevels?: string[];
}

/** What the `claude` of an account told of its models at its last reading: its version, its models, and the menu they make. */
export interface AccountModels {
  /** "2.1.302", empty when it was not read. */
  version: string;
  models: ModelInfo[];
  /** The composer's menu of the account's agents, in its order (`default` aside, marking the one it runs): empty while it told none, when the declared models serve (`engine::claude::catalog`). */
  catalog?: ToldModel[];
  /** When they were last read (ms since the epoch), 0 when unknown (ESC-186). */
  readAt?: number;
}

export interface UiState {
  activeProject: string | null;
  view: string;
  selectedAgent: Record<string, string>;
  /** 'split': conversation on the left half, uncommitted files and their diff on the right. */
  layout?: '' | 'split';
  /** The split screen of each project (ESC-392), by project id (`lib/panes.ts`); absent: one content fills the work area. */
  panes?: Record<string, PaneLayout>;
  /** What was seen of each project's pull requests (ESC-403), by project id (`lib/prnew.ts`): the PR tab's badge. */
  prSeen?: Record<string, PrSeen>;
  /** The files marked « Vu » in each pull request's tab « Fichiers » (ESC-467), by `<project>#<repository>#<number>` (`lib/prfiles.ts`). */
  prViewed?: Record<string, PrViewed>;
  /** The Kanban's cards unfolded (true) or folded (false) by hand (ESC-73), by ticket id (`lib/card-fold.ts`). */
  cardsOpen?: Record<string, boolean>;
  /** « Cartes repliées par défaut » (ESC-73): absent folds them, as true does. */
  cardsFolded?: boolean;
}

/** What was marked « Vu » of a pull request (ESC-467): of the whole, each file's mark of its lines; of each commit, its paths. */
export interface PrViewed {
  /** When it was last marked (ms): the oldest go first past the bound. */
  at: number;
  pr: Record<string, string>;
  commits: Record<string, string[]>;
}

/** The checkout of an agent's own folder (`GitInfo.agentGit`): the branch HEAD is really on, whatever its worktree was made on. */
export interface AgentGit {
  /** "(detached)" for a detached HEAD; of several repositories, theirs when they share it (empty otherwise). */
  branch: string;
  upstream: string | null;
  upstreamGone: boolean;
  ahead: number;
  behind: number;
  hasRemote: boolean;
  /** Of an agent of several repositories (ESC-169), each one's: the fields above are then their sums. */
  repos?: RepoGit[];
}

export interface GitInfo {
  isRepo: boolean;
  /** "(detached)" for a detached HEAD. */
  branch: string;
  /** The remote branch it tracks ("origin/main"), null when it tracks none. */
  upstream: string | null;
  /** The upstream no longer exists on the remote (deleted, e.g. once merged). */
  upstreamGone: boolean;
  /** Commits to push / to pull, against the upstream as last fetched. */
  ahead: number;
  behind: number;
  hasRemote: boolean;
  /** When the repository was last fetched (ms epoch). */
  lastFetch: number | null;
  /** Why its last background fetch failed, since its last success (ESC-561). */
  fetchFailure?: FetchFailure | null;
  /** The background fetch goes through Windows' ssh, the one of this Git for Windows stalling on a big fetch: update Git. */
  fetchSshNote?: boolean;
  modified: number;
  added: number;
  deleted: number;
  total: number;
  agents: Record<string, number>;
  /**
   * The checkout of each agent that works in a folder of its own (its worktree, or the one it went into by itself,
   * ESC-161), as git tells it: what the status bar shows of the agent open. None for an agent in the project's folder.
   */
  agentGit?: Record<string, AgentGit>;
  /** Of a project of several repositories (ESC-169): each one's; the fields above are their sums, `branch` theirs when they share it (empty otherwise). */
  repos?: RepoGit[];
}

export interface Commit {
  hash: string;
  parents: string[];
  author: string;
  /** Author date, Unix seconds. */
  time: number;
  /** Branches and tags pointing at it ("HEAD", "main", "origin/main", "tag: v1.0"). */
  refs: string[];
  subject: string;
}

export interface GitLog {
  commits: Commit[];
  /** The branch the agent works on. */
  head: string | null;
}

/** A branch of the project's repository (`branchList`): a local one, or a remote one named with its remote ("origin/feat"). */
export interface BranchInfo {
  name: string;
  remote: boolean;
  /** Checked out in the project's folder. */
  current: boolean;
  /** The remote branch a local one tracks ("origin/feat"), null when it tracks none. */
  upstream: string | null;
  /** That upstream no longer exists on the remote (as of the last fetch). */
  upstreamGone: boolean;
  /** Commits to push / to pull, against the upstream as last fetched. */
  ahead: number;
  behind: number;
  /** The folder of the worktree that has it checked out, the project's own folder included. */
  worktree: string | null;
  /** A remote one: the local branch that tracks it (switching to the remote one goes there). */
  trackedBy: string | null;
  /** The id of the agent whose worktree holds it: neither switched to nor deleted (« utilisée par l'agent X »). */
  agent: string | null;
  /** When its latest commit was made (ms epoch). */
  lastCommitAt: number;
}

export interface FileChange {
  path: string;
  status: 'M' | 'A' | 'D';
  add: number;
  del: number;
  agentId: string | null;
  /** Listed from the worktree of `agentId` rather than the project's repository. */
  inWorktree: boolean;
  /** Its repository, in a project of several (ESC-169): `path` starts with it. */
  repo?: string;
}

/** The unified diff of the listed files that one agent owns in one checkout (null: no agent). */
export interface OwnedDiff {
  agentId: string | null;
  inWorktree: boolean;
  diff: string;
}

/** The files of an editor source, relative to `root`. */
export interface FileTree {
  root: string;
  files: string[];
  truncated: boolean;
  /** The files of `files` that git ignores: the ones the project copies into its worktrees (« Fichiers copiés dans les worktrees »). */
  ignored: string[];
}

/** A file as the editor reads it: its text with LF line endings, and how to write it back. */
export interface FileText {
  kind: 'text' | 'binary' | 'tooLarge';
  text: string | null;
  size: number;
  hash: string;
  eol: 'lf' | 'crlf';
  bom: boolean;
}

/** What is at a path of an editor source, for the VS Code view (`fs_stat`, ESC-447): times in ms since 1970. */
export interface FileStat {
  kind: 'file' | 'dir';
  size: number;
  mtime: number;
  ctime: number;
  readonly: boolean;
}

/** When a file was written last and its size: what the VS Code view gives back to write over the file it read. */
export interface FileStamp {
  mtime: number;
  size: number;
}

/**
 * What `code_search` looks for in a source's files: `pattern` as written, or with `regex` an expression as JavaScript
 * writes them (git's Perl expressions when it has them, else translated for its extended ones: what these cannot say
 * is refused with « Cette expression n'est pas prise en charge par git sur ce poste : … »). A pattern holds on one line.
 * At most 5 000 matches, whatever is asked.
 */
export interface SearchQuery {
  pattern: string;
  regex: boolean;
  caseSensitive: boolean;
  wholeWord: boolean;
  maxResults: number;
}

/**
 * A matching line: its file from the source's root, its line and the column of its first match (1-based, in
 * characters: code points, an emoji being one). All offsets are in characters too.
 */
export interface SearchMatch {
  path: string;
  line: number;
  col: number;
  /** At most 300 characters of the line: all of it, or a stretch starting 40 characters before its first match. */
  text: string;
  /** Where `text` starts in the line (0 for the line's start). */
  offset: number;
  /** Each match in `text`, `[start, end)` from the start of `text`, as git found them. */
  ranges: [number, number][];
}

export interface SearchResult {
  matches: SearchMatch[];
  /** More lines matched than were asked for, or the search was stopped after 10 s. */
  truncated: boolean;
  /** The 10 s limit stopped the search (`truncated` is set too). */
  timedOut: boolean;
}

/** The version a file is compared with ("HEAD", or the branch a worktree left). */
export interface FileBase {
  reference: string;
  text: string | null;
}

/** A block of a file of an agent's turn (LR-1, `review_turn`): a run of changed lines, its state. */
export interface ReviewBlock {
  id: string;
  state: 'toReview' | 'kept' | 'refused';
  oldStart: number;
  oldLines: number;
  /** Its first line in the file now (from 1; with `newLines` 0, the line it comes before). */
  newStart: number;
  newLines: number;
  lines: string[];
}

/** A file of an agent's turn to review (LR-1). */
export interface ReviewFile {
  /** From its source's root, with `/`. */
  path: string;
  root: string;
  created: boolean;
  deleted: boolean;
  add: number;
  del: number;
  state: 'toReview' | 'reviewed' | 'partlyRefused' | 'refused' | 'generated' | 'outside';
  hash: string | null;
  origin: 'kept' | 'reconstructed' | 'base';
  mark: 'tooLarge' | 'generated' | 'binary' | 'deleted' | null;
  /** Its size now, in bytes (LR-6: a binary listed with it); null: not there. */
  size: number | null;
  blocks: ReviewBlock[];
}

/** The review of an agent's turn (LR-1, `review_turn`). */
export interface TurnView {
  agent: string;
  /** Its turn is going on. */
  open: boolean;
  files: ReviewFile[];
  reviewed: number;
  total: number;
}

/** A block of a file a request to edit proposes (LR-3, `review_proposal`). */
export interface ProposedBlock {
  id: string;
  /** Its first line in the file now (from 1; with `oldLines` 0, the line it comes before). */
  oldStart: number;
  oldLines: number;
  /** Its first line in the content proposed (from 1; with `newLines` 0, the line it comes before). */
  newStart: number;
  newLines: number;
  lines: string[];
}

/** A file a request to edit would write: now and proposed. */
export interface ProposedFile {
  /** From the agent's folder, with `/` (absolute when outside it). */
  path: string;
  /** In the agent's folder: the editor opens it. */
  inside: boolean;
  created: boolean;
  deleted: boolean;
  current: string;
  proposed: string;
  blocks: ProposedBlock[];
}

/** The agent's request to edit that waits, read in the editor before it writes (LR-3, ESC-55). */
export interface EditProposal {
  /** The request: the same as the conversation's card. */
  request: string;
  tool: string;
  /** Blocks left out are left out of what is written (Claude Code); else the request is refused, the agent told what to keep. */
  partial: boolean;
  files: ProposedFile[];
}

/** What « Tout garder » did (LR-5, `review_keep_all`): the files it kept, those left to review (written since, or modified out of the turn), the turn after it. */
export interface KeptAll {
  kept: number;
  left: string[];
  turn: TurnView;
}

/** What a refusal did (LR-1, `review_refuse`): what « Annuler » takes, until when, the turn after it. */
export interface Refusal {
  undo: string;
  until: number;
  turn: TurnView;
}

/** A refusal the note to the agent tells (LR-4, `review_note`). */
export interface NotePart {
  kind: 'block' | 'file' | 'putBack';
  /** The lines of the block in the file the agent left (from 1); `to < from`: none written there. */
  from: number;
  to: number;
  old: string;
  new: string;
  reason: string;
  /** For 'file': a new file, deleted. */
  created: boolean;
}

/** What the line of a review's note says in the conversation (LR-4, the item's `review`). */
export interface ReviewMeta {
  file: string;
  kind: 'blocks' | 'file' | 'putBack';
  count: number;
  reasons: string[];
  created: boolean;
}

/** « Projection des quotas » (`Settings.quotaProjection`). */
export type QuotaProjection = 'alert' | 'always' | 'off';

export interface RateWindow {
  pct: number;
  resetsAt: number | null;
}

/**
 * One meter of an account's quota: a window of a length (`minutes`: 300 for 5 hours, 10080 for a week), used in percent
 * until it starts again, or the month's credits (`minutes`: null).
 */
export interface QuotaMeter extends RateWindow {
  minutes: number | null;
  /** The model it is the quota of alone, as the server names it (« Fable », ESC-312); absent for a meter of every model. */
  model?: string;
}

export interface Usage {
  /** What the turns cost today, on every account. */
  todayCost: number;
  /** Every account, of every harness, in the settings' order. */
  accounts: AccountUsage[];
  /**
   * The account new agents of each harness would go to (the first active one under the pause threshold, else the first
   * active one): the one whose meters the status bar shows for that harness.
   */
  current: Partial<Record<EngineId, string>>;
}

/** One account's quota, as last read. */
export interface AccountUsage {
  id: string;
  /** Its harness. */
  engine: EngineId;
  /** Its meters as last read, the shortest window first; none for a harness without a quota, or not read yet. */
  meters: QuotaMeter[];
  /** Signed in, as the last reading tells (an account not read yet counts as signed in). */
  connected: boolean;
  /** Why its quota is not read (not signed in, sign-in expired), in the interface's language. */
  reason: string | null;
  /** What its turns cost today. */
  todayCost: number;
  /** Its « Budget par jour ($) », when it has one. */
  dailyBudget?: number | null;
  /** When its windows were last read (0: not since the app started). */
  updatedAt: number;
  /** Its agents go on answering over their window, as billed extra usage (`rate_limit_event`). */
  overage?: boolean;
}

/** Why no ticket of any board starts, and until when: a quota window over « Pause au-delà du quota », or a usage limit with no resume planned. */
export interface AutopilotPause {
  /** A window over the threshold (of `minutes`), the month's credits, a usage limit, or the day's budget of an account without a quota. */
  reason: 'window' | 'credits' | 'limit' | 'budget';
  /** The window's length, for a window. */
  minutes?: number;
  /** The window's use, 0-100 (null after a limit). */
  pct: number | null;
  /** When the tickets start again: the window's end, or about then after a limit. */
  until: number;
  /** The accounts a ticket could start on, all held back (the reason and the end are those of the first to be free again); none with a single account. */
  accounts?: string[];
}

/** What the running Claude processes use (each with what it started), per agent and in all. */
export interface Resources {
  instances: number;
  /** Bytes. */
  memory: number;
  /** Share of the whole machine, in percent. */
  cpu: number;
  agents: { id: string; memory: number; cpu: number }[];
}

export interface ShellInfo {
  id: string;
  label: string;
  path: string;
}

export interface TermInfo {
  id: string;
  projectId: string;
  name: string;
  shell: string;
}

export interface PatchHunk {
  oldStart: number;
  newStart: number;
  lines: string[];
}

export interface ToolResult {
  text?: string;
  isError: boolean;
  add?: number;
  del?: number;
  patch?: PatchHunk[];
  filePath?: string;
}

export interface QuestionOption {
  label: string;
  description?: string;
  preview?: string;
}

export interface Question {
  question: string;
  header?: string;
  options: QuestionOption[];
  multiSelect?: boolean;
  /** A field of a form (Copilot: `elicitation`): its name, and what is written in it when it has no choices. */
  id?: string;
  field?: 'text' | 'number';
  required?: boolean;
}

interface Base {
  id: string;
  parent?: string | null;
}

export interface UserItem extends Base {
  kind: 'user';
  text: string;
  images: number;
  /** Names of the other attached files (PDF, text); absent from older logs. */
  files?: string[];
  ts: number;
  queued: boolean;
  /** "remote": sent from claude.ai / the Claude app (Remote Control); "ask": the answer to a request of the box « À toi » (ESC-509). */
  /** "dictated": the app's dictation; "car": said in the car, from its native app (CAR-1). */
  /** "review": the note of a refusal of the live review (LR-4), drawn as a line of the turn's work, never a bubble. */
  origin?: 'remote' | 'handover' | 'resume' | 'ask' | 'dictated' | 'car' | 'review';
  /** The note of a review: what its line says (LR-4). */
  review?: ReviewMeta;
}
export interface TextItem extends Base {
  kind: 'text';
  text: string;
  streaming: boolean;
  /** In a voice conversation: the passage the agent wrote to be read aloud, taken out of `text` (ESC-97). */
  spoken?: string;
}
export interface ThinkingItem extends Base {
  kind: 'thinking';
  text: string;
  streaming: boolean;
}
export interface ToolItem extends Base {
  kind: 'tool';
  name: string;
  input: Record<string, any>;
  status: 'running' | 'ok' | 'error' | 'interrupted';
  result?: ToolResult;
  ts: number;
  /** The call of a subagent (`Agent` / `Task`): the report it handed back (`handback_report`, else the `summary` of a notification with no hand-back), 16 000 bytes of UTF-8 at most. */
  report?: string;
  /** The call of a subagent: what it was once it ended. */
  run?: SubagentRun;
  /** A call of `SendUserFile` (ESC-171): its files as the core delivered them (its images copied). Read through `sentFiles`. */
  sent?: unknown[];
}

/** A file an agent sent (`sentFiles`): an image with its `data:` URL, or a file; there (`ok`), gone (`missing`), of a private project (`fenced`). */
export interface SentView {
  name: string;
  kind: 'image' | 'file';
  state: 'ok' | 'missing' | 'fenced';
  size?: number;
  /** An image too heavy for a preview: shown as a file. */
  big?: boolean;
  url?: string;
  /** A program or a script: never opened, only shown in its folder. */
  runnable?: boolean;
}
export interface QuestionItem extends Base {
  kind: 'question';
  toolUseId: string;
  /** Asked by a subagent: the call that launched it. Shown in the agent's conversation and in the subagent's. */
  sub?: string;
  questions: Question[];
  answers: Record<string, string> | null;
  /** A form of an MCP server (Copilot: `elicitation`): its message and the server that asks. */
  form?: { message?: string; source?: string };
  /** Who answered, when it was a client of the MCP server and not the user in the window (an agent's name, « Claude (hors Escouade) »). */
  by?: string;
  cancelled?: boolean;
  ts: number;
}
export interface PermissionItem extends Base {
  kind: 'permission';
  toolUseId: string;
  /** Asked by a subagent: the call that launched it. Shown in the agent's conversation and in the subagent's. */
  sub?: string;
  toolName: string;
  title?: string | null;
  description?: string | null;
  input: Record<string, any>;
  reason?: string | null;
  canAlways: boolean;
  /** What « always » stands for: for the rest of the session (Codex: `acceptForSession`), for the agent alone (Cursor CLI: its own config folder), else the rules Claude Code suggested. */
  alwaysScope?: 'session' | 'agent';
  /** A change of files asked: its diff, in the lines of a tool's `result.patch`. */
  patch?: { oldStart: number; newStart: number; lines: string[] }[];
  defaultNo: boolean;
  decision: 'allow' | 'always' | 'deny' | null;
  message?: string | null;
  /** Who answered, when it was a client of the MCP server and not the user in the window (an agent's name, « Claude (hors Escouade) »). */
  by?: string;
  /** Answered from the editor with blocks left out (LR-3): how many; `redo`: refused, the agent told to make it again without them. */
  dropped?: number;
  redo?: boolean;
  /** The note Claude Code got with its change accepted in part. */
  note?: string;
  cancelled?: boolean;
  ts: number;
}
export interface TurnItem extends Base {
  kind: 'turn';
  ts: number;
  durationMs: number | null;
  cost: number;
  tokens: number;
  isError: boolean;
  interrupted: boolean;
  error: string | null;
  /** Stopped by the usage limit (absent from turns saved before the accounts): the card offers to go on, on another account. */
  limited?: boolean;
  /** Stopped by a sign-in Claude Code could not refresh (ESC-162): its process started again, or the card asks for a new sign-in. */
  signIn?: boolean;
  /** Refused by a safeguard of Anthropic (ESC-416), and, with `cut`, left out of the agent's history by Escouade. */
  refused?: boolean;
  cut?: boolean;
  /** The harness that ran it (absent from turns saved before 1.8, all Claude Code's). */
  engine?: EngineId;
}
/** A handover to another harness: « Suite sur Codex · quota Claude Code épuisé jusqu’à 18:00 ». */
export interface HandoverItem extends Base {
  kind: 'handover';
  ts: number;
  from: EngineId;
  to: EngineId;
  /** It left because every account of its harness serving the project was spent. */
  limited: boolean;
  /** When that quota resets (ms), if known. */
  until: number | null;
  /** Passed by a teammate (TS-17): their name. */
  by?: string;
  /** Its session of Claude Code resumed here (TS-17b), not the handover file. */
  native?: boolean;
}
/** The sign-in an agent waits for (`Agent.signIn`): its account's, another than `stamp`. */
export interface SignInWait {
  account: string;
  stamp: string | null;
}
/** The harness an agent left by a handover (`Agent.handedFrom`). */
export interface HandedFrom {
  engine: EngineId;
  account: string;
  until: number | null;
}
export interface NoticeItem extends Base {
  kind: 'notice';
  ts: number;
  /** 'output': what a local command printed (`/cost`, `! ls`), its lines kept (ESC-154). 'switch': the agent went on on
   * another account past the threshold (ESC-148), a separator. 'barrier': the Windows barrier of « Projet privé » refused
   * its launch (W3) or a tool (W4), said with its gesture (WB-6). */
  level: 'info' | 'warn' | 'error' | 'output' | 'switch' | 'barrier';
  text: string;
  /** The project of a 'barrier' notice: its « Projet privé » is the gesture. */
  project?: string;
}

/** What « Ses fichiers » shows of the Windows barrier for a project (WB-6), as the core says it (`barrier_status`). */
export interface BarrierStatus {
  /** Native Windows, as the app shipped poses it. */
  applies: boolean;
  /** It holds for the project's agents. */
  holds: boolean;
  /** Why it can't hold (W3), with the gesture. */
  refusal: string | null;
  /** The folder of that refusal when the Administrators group owns it (ESC-82): « Prendre la propriété » offered. */
  takeOwnership: string | null;
  /** Escouade's harnesses: 'barrier' behind it, 'refused' not started (Copilot CLI). */
  harnesses: { id: EngineId; kind: 'barrier' | 'refused' }[];
}

/** Passed on to Claude by Claude Code itself: a background task that ended, a subagent's message. */
export interface EventItem extends Base {
  kind: 'event';
  /** 'task' (a background task), 'agent' (a subagent or another session), 'wake' (the wake-up of a loop, its command as text), else the origin Claude Code gave. */
  source: string;
  /** The subagent that sent it. */
  from?: string;
  text: string;
  ts: number;
}

export type ConvItem =
  UserItem | TextItem | ThinkingItem | ToolItem | QuestionItem | PermissionItem | TurnItem | NoticeItem | EventItem | HandoverItem;

/** A run of a conversation's items (ESC-829): ranks `start..start + items.length` among its `total`. */
export interface ConvPage {
  items: ConvItem[];
  start: number;
  total: number;
}

export type ConvOp =
  | { op: 'append'; item: ConvItem }
  | { op: 'patch'; id: string; patch: Record<string, unknown> }
  | { op: 'delta'; id: string; text: string };

/** A message of a conversation that matches a search (Ctrl+K). */
export interface ConvHit {
  agentId: string;
  projectId: string;
  agentName: string;
  archived: boolean;
  /** Its rank among the conversation's items. */
  eventIndex: number;
  itemId: string;
  /** The text around the match, on one line. */
  snippet: string;
  /** Where the match is in `snippet` (string indices). */
  mark: [number, number];
  /** When it was written (epoch ms). */
  at: number;
}

export interface ConvSearchResult {
  /** Agent by agent, the most recently active first; in each, the newest messages first. */
  hits: ConvHit[];
  /** More messages match than the results given (200). */
  capped: boolean;
  /** Stopped after 5 s, before the end of the conversations. */
  timedOut: boolean;
}

/** A page of the spec or a decision that matches a search (Ctrl+K, ESC-845). */
export interface DocHit {
  kind: 'page' | 'decision';
  /** Its file, from the project's folder: what the editor opens. */
  path: string;
  title: string;
  /** A decision's number. */
  number: number | null;
  /** The line found, cleared of its Markdown marks, around the match. */
  snippet: string;
  /** Where the match is in `snippet` (string indices); empty when the title alone matched. */
  mark: [number, number];
  /** The line of the file the snippet comes from (1-based). */
  line: number;
}

export interface DocSearchResult {
  /** The best first: a decision asked by its number, then the titles, then the texts. */
  hits: DocHit[];
  /** More pages or decisions match than the results given (30 of each). */
  capped: boolean;
}

/** A door of a workflow (ESC-192): a command, a skill or a prompt one types; `other`: of the family, no step of it (the « +38 »). */
export interface WorkflowDoor {
  name: string;
  /** As typed: `/gsd:plan-phase`. */
  command: string;
  kind: 'command' | 'skill' | 'agent';
  scope: 'project' | 'user';
  path: string;
  description: string;
  role: 'entry' | 'step' | 'other';
  /** For an entry that runs several steps: which. */
  enters: string[];
}

/** A step of a workflow: its door, its subagents, the files it reads and writes. */
export interface WorkflowStep {
  name: string;
  command: string;
  order: number;
  description: string;
  path: string;
  agents: { name: string; path: string | null; description: string }[];
  reads: string[];
  writes: string[];
  /** « deviné »: dotted until « Garder » or « Retirer » (Réglages › Projets › Kanban › Workflow). */
  guessed?: boolean;
  /** What else signals it once corrected (ESC-195): the steps merged in, its name as read when renamed. */
  also?: string[];
  /** Named by the user (the window's own mark, ESC-194): its name is shown as is. */
  named?: boolean;
  /** What the rail says of it in words, for a workflow of Escouade's own (« Tickets », ESC-197). */
  note?: string;
}

export interface WorkflowTransition {
  from: string;
  to: string;
  /** A way back to a step already passed (or to the same one, again). */
  back: boolean;
  condition: string | null;
  max: number | null;
  /** How the rail says it, for a workflow of Escouade's own (« Renvoyer : retour à En cours », ESC-197). */
  say?: string;
}

export interface WorkflowProgress {
  done: number;
  total: number;
}

export interface WorkflowStateFile {
  path: string;
  exists: boolean;
  writtenBy: string[];
  readBy: string[];
  says: { phase: WorkflowProgress | null; checked: WorkflowProgress | null; status: string | null } | null;
}

/** A workflow of a project, as the rules read it (ESC-192). */
export interface Workflow {
  id: string;
  name: string;
  kind: 'cycle' | 'prompt';
  harness: EngineId | null;
  /** The repository of a project of several; empty for the root. */
  repo: string;
  doors: WorkflowDoor[];
  steps: WorkflowStep[];
  transitions: WorkflowTransition[];
  stateFiles: WorkflowStateFile[];
  /** The line that says when it is over. */
  exit: string | null;
  promptLoop: {
    via: string;
    prompt: string;
    list: WorkflowStateFile | null;
    steps: { n: number; text: string }[];
    returns: WorkflowTransition[];
    maxTurns: number | null;
  } | null;
}

/** The reading of a project's workflows: what was found, and where it was looked for. */
export interface WorkflowScan {
  readAt: number;
  workflows: Workflow[];
  alone: { name: string; command: string; harness: EngineId; repo: string; path: string; description: string }[];
  untraced: { name: string; harness: EngineId; steps: number }[];
  sources: { path: string; kind: string; modified: number; len: number }[];
  searched: string[];
  /** Where the sources' paths start: the project's folder, Claude Code's folder, the home folder (absent before ESC-195). */
  root?: string;
  claude?: string;
  home?: string;
  /** The files of the workflows (ESC-195): one per workflow; `local` when this machine reads it too; `updated`, what the last reading changed of it. */
  files?: { id: string; path: string; local: boolean; inRepo: boolean; updated: string | null }[];
  /** The files that could not be read, with why. */
  unreadable?: { path: string; why: string }[];
  /** The workflows the user removed (ESC-309): never written again by a reading; `changed` when what found one changed since (proposed again). */
  removed?: { id: string; name: string; changed: boolean }[];
  /** « Pas de workflow pour ce projet » (ESC-309): nothing was read. */
  off?: boolean;
}

/** How an agent's stay in a step, or outside the workflow (`step` null), ended. */
export type WorkflowOutcome = 'running' | 'done' | 'back' | 'failed' | 'stopped' | 'left';

/** One stay of an agent in a step of its project's workflow (ESC-193). */
export interface WorkflowPassage {
  n: number;
  workflow: string;
  step: string | null;
  /** The version of the workflow when it began. */
  version: string;
  /** The nth stay of the agent in this step. */
  pass: number;
  door: string | null;
  at: number;
  ended: number | null;
  ms: number;
  cost: number;
  /** `agent:<subagent_type>`, `skill:<name>`, `file:<path>`. */
  did: string[];
  outcome: WorkflowOutcome;
  /** Why it went back, as the step wrote it, and the file that decided it. */
  reason: string | null;
  decidedBy: string | null;
  backTo: string | null;
  /** What the agent did, outside the workflow. */
  doing: string | null;
}

/** One turn of a prompt run over and over. */
export interface WorkflowTurn {
  n: number;
  at: number;
  ended: number | null;
  ms: number;
  cost: number;
  checked: { done: number; total: number } | null;
  ticked: boolean | null;
  outcome: WorkflowOutcome;
}

/** Where an agent is in its project's workflow, and where it has been; `behind`: the workflow changed since its step began. */
export interface WorkflowTrack {
  agentId: string;
  projectId: string;
  workflow: string | null;
  step: string | null;
  version: string;
  outside: string | null;
  subagents: string[];
  passages: WorkflowPassage[];
  turns: WorkflowTurn[];
  /** `partial`: the harness tells only part (`missing`: subagents, cost, timing). */
  support: { partial: boolean; missing: string[] };
  since: number;
  ms: number;
  cost: number;
  ticketLoop: [number, number] | null;
  updated: number;
  behind: boolean;
}

export type UiEvent =
  /** The notice of the last brutal stop changed (ESC-81): an agent resumed, « Reprendre », closed (null). */
  | { type: 'crash'; notice: CrashNotice | null }
  | { type: 'overseer'; view: OverseerView }
  | { type: 'workflowTrack'; track: WorkflowTrack }
  | { type: 'agent'; agent: Agent }
  /** The review of an agent's turn changed (LR-1): `review_turn` reads it again. */
  | { type: 'review'; agentId: string; total: number; reviewed: number }
  | { type: 'agentRemoved'; id: string; projectId: string }
  | { type: 'conv'; agentId: string; ops: ConvOp[] }
  | { type: 'memory'; projectId: string }
  /** The box « À toi » changed (ESC-509): `inbox_list` reads it again. */
  | { type: 'inbox'; projectId: string }
  /** A click on the summary of the box (ESC-513): the box opens, on this project when it was of one alone. */
  | { type: 'inboxOpen'; projectId: string | null }
  | { type: 'vectorsDownload'; done: number; total: number }
  /** The pose of the Windows barrier at the switching on of « Projet privé » (W8, WB-6): where it is, then its end. */
  | { type: 'barrier'; projectId: string; path: string | null; done: number; total: number; finished: boolean; refusal: string | null }
  | { type: 'git'; projectId: string; git: GitInfo }
  /** Files and folders of a project changed on disk, by their absolute path as the watcher saw them; null: too many to tell (ESC-447). */
  | { type: 'fsChanged'; projectId: string; paths: string[] | null }
  | { type: 'usage'; usage: Usage }
  | { type: 'focus'; projectId: string; agentId: string | null }
  | { type: 'terminalExit'; id: string; code: number | null }
  | { type: 'resources'; resources: Resources }
  | { type: 'models'; models: ModelInfo[] }
  | { type: 'engineModels'; engine: EngineId; models: ToldModel[] }
  | { type: 'accountModels'; account: string; models: AccountModels }
  | { type: 'accounts'; accounts: Settings['accounts']; engineOrder: EngineId[] }
  | { type: 'quitRequested'; unsaved: number }
  /** The automatic restart for the update downloaded: when it comes, or null once called off. */
  | { type: 'updateRestart'; at: number | null }
  /** The update downloaded did not install, the app still running: no automatic restart for it any more. */
  | { type: 'updateFailed'; version: string }
  | { type: 'ticket'; ticket: Ticket }
  /** The scheduled tasks of every project, all of them, once one changed (ESC-448). */
  | { type: 'scheduled'; tasks: ScheduledTask[] }
  | { type: 'ticketRemoved'; id: string; projectId: string }
  | { type: 'project'; project: Project }
  | { type: 'devPage'; page: PageEvent }
  | { type: 'browserOpened'; browser: BrowserOpened }
  | { type: 'agentPage'; page: AgentPageEvent }
  | { type: 'openUrl'; url: string }
  | { type: 'focusBoard'; projectId: string }
  | { type: 'focusPrs'; projectId: string }
  /** A reading of the project's list of pull requests, whoever made it: its open ones (ESC-403). */
  | { type: 'prsRead'; projectId: string; numbers: number[] }
  /** A pull request read whole changed on its host, as the following of the pull requests saw it: read it again (ESC-452). */
  | { type: 'prChanged'; projectId: string; number: number }
  /** Why no ticket of the project's board starts (its target branch), or null once they may. */
  | { type: 'boardIssue'; projectId: string; issue: string | null }
  | { type: 'environments'; environments: ProjectEnvironments }
  /** The code hosts may have changed (a host's plugin on or off, an account connected or gone): read again (ESC-390). */
  | { type: 'codeHosts' }
  | { type: 'prReview'; review: AgentReview }
  | { type: 'prReviewGone'; projectId: string; number: number }
  /** Why no ticket of a project that goes to any account starts for now, or null once they may; `projects`: the same for the paused projects that prefer an account. */
  | { type: 'autopilotPause'; pause: AutopilotPause | null; projects?: Record<string, AutopilotPause> }
  /** The CI of a project's target branch as last read (ESC-63), or null when there is none to show. */
  | { type: 'targetCi'; projectId: string; ci: BranchCi | null }
  /** « Réparer la barrière » under way (WB-5): the refused folder it goes through, `done` objects of `total`. */
  | { type: 'barrierRepair'; path: string; done: number; total: number }
  /** A plugin of the seed installed for a gesture that needs it (ESC-373): said in a line, the plugins read again. */
  | { type: 'pluginSeeded'; id: string; text: string }
  /** Plugins updated by themselves, or one that failed (ESC-700): the plugins read again, without a word. */
  | { type: 'pluginsAutoUpdated' }
  | { type: 'toast'; text: string }
  /** The settings changed a language: the window switches to it at once. */
  | { type: 'language'; lang: LangInfo }
  /** What the policies of this device or a team lock changed (TS-11). */
  | { type: 'locks'; locks: Locks; teams?: Record<string, Locks>; settings?: Settings }
  /** The MCP server started, stopped, could not start, or listens on another port. */
  | { type: 'mcpStatus'; status: McpStatus }
  /** A call to the MCP server, or a request refused. */
  | { type: 'mcpActivity'; entry: McpActivityEntry }
  /** Where the MCP server stands in each active account's Claude Code. */
  | { type: 'mcpDeclared'; declared: McpDeclaration[] }
  /** The dictation: its level, its end, a model's download. */
  | { type: 'voice'; voice: VoiceEvent }
  /** A link `escouade://` came (STORE-11): taken by `deep_links_take`. */
  | { type: 'deepLink' }
  /** A team of the team server changed on this device (TS-3): read again by `team_list`. */
  | { type: 'teams' }
  /** A discovery of the features done by a fact of the core (ESC-506): read it again. */
  | { type: 'discoverChanged' }
  | { type: 'featureOffer' }
  /** What a project's docs have to share (the changes not shared yet), and the conflict a « Partager » stopped on. */
  | { type: 'docsShare'; projectId: string; pending: number; conflict: DocsConflict | null }
  | { type: 'teamDocs'; projectId: string }
  /** A step of « Partager avec l'équipe » (TU-1): running, done, already done (played again) or failed with its error. */
  | {
      type: 'teamShare';
      projectId: string;
      team: string;
      step: 'list' | 'attach' | 'board' | 'pour';
      status: 'running' | 'done' | 'already' | 'failed';
      error: string | null;
    }
  /** A member's proposal of a project answered (TU-3): accepted (and shared by this device) or refused, with its reason. */
  | { type: 'teamProposal'; projectId: string; team: string; state: 'pending' | 'accepted' | 'refused'; reason: string }
  /** The pages of a project being compared to the code (ESC-263), told when one starts or ends. */
  | { type: 'docsCompared'; projectId: string; comparing: string[] }
  /** Lines a step of the setup of an agent's worktree wrote since the last event, `total` counting all it wrote; a step starts with none. */
  | ({ type: 'setupOutput'; agentId: string } & SetupOutput);

/** The MCP server as the backend reports it. */
export interface McpStatus {
  running: boolean;
  /** The port it listens on; stopped, the one saved for its next start (0 before the first). */
  port: number;
  /** Why it does not run though the settings want it to. */
  error: string | null;
}

/** One line of the MCP activity log: a call to a tool, or a request refused. */
export interface McpActivityEntry {
  at: number;
  /** The agent's name, « Claude (hors Escouade) », or « Client inconnu ». */
  caller: string;
  /** The tool called; empty for a request refused before it reached one. */
  tool: string;
  summary: string;
  outcome: 'ok' | 'refused' | 'error';
  /** Why it was refused or how it failed. */
  message: string | null;
}

/** Where the server stands in one account's Claude Code. */
export interface McpDeclaration {
  /** The id of the account. */
  account: string;
  /** Its harness. */
  engine: EngineId;
  ok: boolean;
  error: string | null;
  /**
   * The command that declares it by hand (for a harness whose user config Escouade writes itself, the entry to paste in
   * `file`), its token already hidden (`mcp_manual_command` gives the real one when it is copied).
   */
  command: string;
  /** The user config the entry is in, the token written there in plain text: `.claude.json`, `config.toml`, `opencode.json`, `mcp-config.json`. */
  file: string;
  /** `command` is the entry to paste in `file`; else a command to run. */
  paste: boolean;
}

/** What the step running of a worktree's setup wrote: its rank (from 0), how many lines so far, and the last of them. */
export interface SetupOutput {
  step: number;
  total: number;
  lines: string[];
}

export interface InitialState {
  projects: Project[];
  tickets: Ticket[];
  /** The scheduled tasks of every project (ESC-448). */
  scheduled?: ScheduledTask[];
  agents: Agent[];
  ui: UiState;
  settings: Settings;
  usage: Usage;
  git: Record<string, GitInfo>;
  shells: ShellInfo[];
  terminals: TermInfo[];
  /** The last terminals that ended (ESC-495): a client back after a cut missed their `terminalExit`. */
  exitedTerminals?: { id: string; code: number | null }[];
  /** Claude Code is found for the account new agents go to (its own `claude`, else the settings'). */
  claudeFound: boolean;
  /** The settings' own path to Claude Code (empty: the PATH) leads to it: what the « Chemin de l'exécutable » field's hint says. */
  claudePathFound?: boolean;
  version: string;
  /** Claude Code's models as it last reported them, empty until a process has started. */
  models: ModelInfo[];
  /** The models the harnesses that list them told (Codex: `model/list`), absent before 1.8. */
  engineModels?: Partial<Record<EngineId, ToldModel[]>>;
  /** What the `claude` of each account (by its id) told of its models, absent before ESC-121. */
  accountModels?: Record<string, AccountModels>;
  /** What each harness declares: its capabilities. */
  engines: EngineDecl[];
  /** The harnesses whose program is found: the only ones offered (absent before 1.8: Claude Code, when found). */
  enginesFound?: EngineId[];
  /** The harnesses whose plugin is off or not installed (absent before ESC-391: none). */
  enginesOff?: EngineId[];
  /** The harnesses not on for a project, by project (absent before ESC-404: none). */
  harnessScope?: Record<string, HarnessScope>;
  /** The harnesses of a third party whose command does not run now (SEC-01, ESC-589). */
  harnessLaunches?: Partial<Record<EngineId, LaunchHeld>>;
  /** The kinds of ticket sources the core knows (absent before INT-1: the seven of the window). */
  sources?: SourceDecl[];
  /** Why no ticket of a project's board starts, by project (none: they may). */
  boardIssues?: Record<string, string>;
  /** Why no ticket of a project that goes to any account starts for now (none: they may). */
  autopilotPause?: AutopilotPause | null;
  /** The same for the paused projects that prefer an account, by project. */
  projectPauses?: Record<string, AutopilotPause>;
  /** The external ticket systems' accounts. */
  accounts?: AccountView[];
  /** The update installed since the app's last start, told once. */
  installed?: InstalledUpdate | null;
  /** When the automatic restart planned for an update comes. */
  restartAt?: number | null;
  /** A version that did not install at the last try. */
  failedUpdate?: string | null;
  /** What the step running of each worktree setup under way wrote, by agent. */
  setupOutput?: Record<string, SetupOutput>;
  /** The languages of the interface, of the system and of the texts Claude writes. */
  lang?: LangInfo;
  /** What the page showed when its process last ended (ESC-290): offered again, never reopened by itself. */
  pageCrash?: { projectId: string | null; agentId: string | null } | null;
  /** What the policies of this device and a team lock (TS-11); absent before it. */
  locks?: Locks;
  /** The locks of each team's projects, by team id (TS-13). */
  teamLocks?: Record<string, Locks>;
  /** The files found unreadable at a start and recovered from their copies (ESC-469), until the notice is closed. */
  recovered?: Recovery[];
  /** The notice of the last brutal stop (ESC-81), until the user closes it. */
  crash?: CrashNotice | null;
  /** The copies taken back by hand from the screen of the copies at the last starts (ESC-487), told by the same band. */
  restored?: Restored[];
  /** The first launch's journey (ESC-504); absent from the tests made before it. */
  onboarding?: OnboardingView;
}

/** Who imposes a lock (TS-11): the policy of this device (rank 6), or a team (rank 5). */
export type LockedBy =
  | { kind: 'device'; source: string }
  | { kind: 'team'; team: string }
  /** A team's circuit breaker (TS-15): who set it and why. */
  | { kind: 'breaker'; team: string; by: string; reason: string }
  /** The team's revocation list (TS-14), read by the circuit breaker: a plugin withdrawn in every version. */
  | { kind: 'withdrawn'; team: string; reason: string };

/** One rank's list of a bound: what it allows. */
export interface LockBound {
  by: LockedBy;
  allowed: string[];
}

/** What ranks 5 and 6 impose on a key (`permissions.modes`): a value, or bounds. */
export interface Lock {
  key: string;
  value: unknown;
  by: LockedBy | null;
  bounds: LockBound[];
  /** What a team's circuit breaker takes out of it (TS-15): denied whatever the bounds allow. */
  denies?: { by: LockedBy; denied: string[] }[];
}

/** The locks of the moment (`locks::Locks`): by key, the keys locking each row of `SETTINGS_ROWS`, the warnings. */
export interface Locks {
  locks: Record<string, Lock>;
  rows: Record<string, string[]>;
  warnings: string[];
  /** A team's circuit breaker that stops every agent (TS-15). */
  halt?: LockedBy;
}

/** « En parallèle » of a Kanban (ESC-620, `parallel::Capacity`): its bound (16 on a desktop, 64 on a server), the ceiling
 *  imposed and who imposes it, and what the machine holds (the server's, for a server's space). */
export interface ParallelCapacity {
  server: boolean;
  /** The machine's bound: 16 or 64. */
  limit: number;
  /** The bound with the ceiling: the most the setting takes. */
  max: number;
  ceiling: { value: number; by: LockedBy } | null;
  /** Beyond it, the warning. */
  warnAbove: number;
  machine: { cores: number; memoryMb: number };
  /** About how many agents that compile and run tests the machine holds. */
  fits: number;
  /** The room an agent takes, measured (MB). */
  agentMb: number;
}

/** Where an agent of the notice of a brutal stop is (`crash::State`, ESC-81). */
export type CrashState = 'queued' | 'resumed' | 'failed' | 'manual' | 'waiting' | 'skipped';

/** Why an agent the brutal stop cut is not resumed (`crash::Why`). */
export type CrashWhy =
  | { kind: 'gone' }
  | { kind: 'projectClosed' }
  | { kind: 'archived' }
  | { kind: 'ticketBlocked' }
  | { kind: 'harnessOff'; reason: string }
  | { kind: 'overseerOff' }
  | { kind: 'signIn' };

/** An agent of the notice of a brutal stop (`crash::NoticeAgent`). */
export interface CrashAgent {
  id: string;
  name: string;
  projectId: string;
  projectName: string;
  ticket?: string | null;
  overseer: boolean;
  terminal: boolean;
  state: CrashState;
  why?: CrashWhy | null;
  /** Its quota's reset, while it waits for it (ms). */
  at?: number | null;
  /** What went wrong, or what could not be said to it in its terminal. */
  note?: string | null;
  /** What was lost, in a sentence or two. */
  lost?: string;
}

/** The notice of a brutal stop (`crash::Notice`, ESC-81): the window shows it until the user closes it. */
export interface CrashNotice {
  /** The stop's hour: the run's last sign of life (ms). */
  at: number;
  cause?: { kind: 'memory' } | { kind: 'panic'; message: string } | null;
  /** A second brutal stop soon after an automatic resume: nothing went on by itself. */
  looped: boolean;
  /** « Reprendre les agents coupés par un arrêt brutal » was on. */
  auto: boolean;
  agents: CrashAgent[];
}

/** A file of the data folder found unreadable at a start, and what was done (`backups::Recovery`, ESC-469). */
export interface Recovery {
  /** As named in the data folder: `state.json`, `settings.json`, `plugins.json`, `integrations.json`. */
  file: string;
  damage: 'zeros' | 'cut' | 'invalid';
  /** RFC 3339 times. */
  foundAt: string;
  writtenAt: string | null;
  /** Where the unreadable file was set aside. */
  keptAs: string | null;
  /** The copy put in its place, and its time; null when no copy read (the app started without it). */
  restored: string | null;
  restoredAt: string | null;
  /** Newer copies that did not read either, passed over. */
  skipped: number;
  /** The folder of the file's copies. */
  copies: string;
}

/** What a copy (or today's file) holds, in counts (`backup_view::Summary`, ESC-487): never a value of a field. */
export interface BackupSummary {
  readable: boolean;
  projects?: number;
  agents?: number;
  tickets?: number;
  accounts?: number;
  plugins?: number;
  entries?: number;
  /** The name of the project a closed project's history is of. */
  name?: string;
}

/** A copy of a file of the data folder. */
export interface BackupCopy {
  /** Its name in its folder: what « Comparer » and « Reprendre » name it by. */
  name: string;
  /** RFC 3339. */
  at: string;
  size: number;
  summary: BackupSummary;
}

/** A file of the data folder and its copies, newest first. */
export interface BackupFile {
  /** As named in the data folder: `state.json`, `closed-projects/<id>.json`… */
  file: string;
  exists: boolean;
  today: BackupSummary;
  folder: string;
  copies: BackupCopy[];
}

/** A closed project's history the disk no longer has, a copy of it left. */
export interface LostHistory {
  id: string;
  file: string;
  name: string;
  agents: number;
  tickets: number;
  copy: string;
  at: string;
}

/** The copy chosen to be taken back at the next start. */
export interface PendingRestore {
  file: string;
  copy: string;
  copyAt: string;
  askedAt: string;
}

/** A file set aside by a start that found it unreadable, or by a copy taken back in its place. */
export interface SetAsideFile {
  path: string;
  file: string;
  why: 'unreadable' | 'before-restore';
  size: number;
  at: string | null;
}

/** The screen of the copies (`copies::BackupsView`). */
export interface BackupsView {
  data: string;
  folder: string;
  total: number;
  max: number;
  files: BackupFile[];
  pending: PendingRestore | null;
  setAside: SetAsideFile[];
  lost: LostHistory[];
  /** The agents at work: a copy of a file the app holds is not taken back while there are. */
  atWork: number;
}

/** What taking a copy back would change, by name. */
export interface BackupDiff {
  copy: BackupSummary;
  today: BackupSummary;
  kinds: { kind: 'projects' | 'tickets' | 'agents' | 'accounts' | 'plugins'; gained: string[]; lost: string[] }[];
}

/** What « Reprendre » did. */
export interface RestoreOutcome {
  done: boolean;
  restart: boolean;
  setAside: string | null;
  closedId: string | null;
}

/** A copy taken back by hand, told after the start that put it in place. */
export interface Restored {
  file: string;
  copyAt: string;
  doneAt: string;
  setAside: string | null;
  error: string | null;
}

/** An update installed: its version and its release notes (markdown). */
export interface InstalledUpdate {
  version: string;
  notes: string;
}

export interface Bucket {
  label: string;
  start: number;
  input: number;
  cache: number;
  output: number;
  cost: number;
  prompts: number;
}

export interface Share {
  key: string;
  tokens: number;
  cost: number;
}

/** What an agent used over the period; `name` is null once the agent is gone. */
export interface AgentShare {
  agentId: string;
  name: string | null;
  projectId: string;
  tokens: number;
  cost: number;
}

/** What the agents of a ticket used over the period, added up. */
export interface TicketShare {
  id: string;
  key: string;
  title: string;
  loops: number;
  cost: number;
}

/** What an account used over the period: its tokens and cost, the turns it ran and for how many agents. */
export interface AccountShare {
  /** The account's id: one the settings no longer list is possible (its turns remain). */
  account: string;
  tokens: number;
  cost: number;
  turns: number;
  agents: number;
}

export interface StatsView {
  range: string;
  buckets: Bucket[];
  tokens: number;
  tokensPrev: number;
  cost: number;
  costAll: number;
  firstTs: number | null;
  prompts: number;
  byProject: Share[];
  byModel: Share[];
  /** Every harness side by side (« Par harness »), the one that ran each turn, whichever harness the other fields are for. */
  byEngine: EngineShare[];
  byAgent: AgentShare[];
  byTicket: TicketShare[];
  /** Every account side by side, dearest first, whichever account the other fields are for. */
  byAccount: AccountShare[];
  /** Every account that ever ran a turn (ids), whichever period or account the view is for. */
  accounts: string[];
  /** Every harness that ever ran a turn (ids), whichever period or harness the view is for. */
  engines: string[];
}

/** What a harness ran over the period. */
export interface EngineShare {
  engine: string;
  tokens: number;
  cost: number;
  turns: number;
  agents: number;
}

export interface FolderInfo {
  exists: boolean;
  isRepo: boolean;
  branch: string;
  dirty: number;
  name: string;
  /** The closed project this folder was (its history, kept), if it was one. */
  history: ClosedProject | null;
  /** Its repositories when it holds several (ESC-169); empty otherwise. */
  repos?: string[];
  /** Those of `repos` without any commit. */
  reposWithoutCommit?: string[];
}

/** What the new project's assistant found in the folder (`inspect_setup`). */
export interface SetupInfo {
  /** A repository with a commit: worktrees, so tickets, can start from it. */
  hasCommit: boolean;
  /** Its local branches, the checked-out one first. */
  branches: string[];
  /** Those of the folders asked about that are no folder there. */
  missingDirs: string[];
  /** The worktrees folder is one git tracks files in: none can go there. */
  worktreesTracked: boolean;
}

/** A project closed with its history kept: what adding its folder again brings back. */
export interface ClosedProject {
  id: string;
  name: string;
  color: string;
  path: string;
  worktreePerAgent: boolean;
  /** Its agents, the archived ones left out. */
  agents: number;
  tickets: number;
  /** The latest of its agents' and tickets' dates (ms), else when it was closed. */
  lastActivity: number;
  closedAt: number;
  /** What its history takes on the disk (bytes): its file, its conversations and its setup logs. */
  size: number;
  /**
   * A file of the closed projects the app cannot read: `id` is its name without `.json`, the name, the color and
   * the folder are empty, `size` is the file's alone and the dates are its last change. It can only be erased.
   */
  unreadable: boolean;
}

export interface SlashCommand {
  name: string;
  description: string;
  argumentHint?: string;
}

/** A file attached to a message: `data` is base64 for images and PDFs, the text itself for
 * text files (`text/plain`). */
export interface Attachment {
  name: string;
  mediaType: string;
  data: string;
}

/** A file attached to a message by its path (any file): a copy kept by the backend, or the original (`origin`). */
export interface AttachedFile {
  /** Shown, and given to Claude. */
  name: string;
  /** On this machine (Windows here). */
  path: string;
  /** The same, as the agent's Claude Code reads it (a Linux path under WSL); empty for a draft's. */
  claudePath: string;
  /** In bytes. */
  size: number;
  /** The file itself: nothing was copied. */
  origin: boolean;
}

/** A pull request's state on its code host. */
export type PrState = 'open' | 'closed' | 'merged';

/** The checks of a pull request's last commit, in one word. */
export type CheckState = 'pending' | 'success' | 'failure' | 'skipped';

/** A pull request (a merge request on GitLab) as its code host tells it (`forge::PullRequest`). */
/** A project's list of open pull requests, for the overview's group (ESC-68). */
export interface OverviewPrs {
  projectId: string;
  word: string;
  prs: PullRequest[];
  /** The account the host was read with (its login). */
  me: string;
}

export interface PullRequest {
  number: number;
  url: string;
  title: string;
  state: PrState;
  draft: boolean;
  head: string;
  base: string;
  /** Conflicts with its base: false; not known yet: null. */
  mergeable: boolean | null;
  approvals: number;
  changesRequested: boolean;
  /** Threads of comments on lines not resolved yet. */
  openThreads: number;
  autoMerge: boolean;
  /** Null when it has no check. */
  checks: CheckState | null;
  fork: boolean;
  /** Of an agent of several repositories (ESC-169): the repository it was opened in. */
  repo?: string;
  /** The repository on the host its branch is in (`ada/demo`), when the host tells it: a fork's, for one opened from a fork. */
  headRepo?: string;
  /**
   * The repository on the host it is in (`acme/demo`), when it was read elsewhere than on the remote of the project's
   * target: on the remote the agent's branch tracks, or the repository that one was forked from.
   */
  hostRepo?: string;
  /** Who opened it, when the host says it. */
  author?: string;
  /** When it was opened (Unix seconds), when the host says it. */
  created?: number;
  /** Whose review is asked and not given yet (logins; names on Azure DevOps), when the host says it (ESC-65). */
  reviewers?: string[];
}

/** The open pull requests of a project (`prview::ProjectPrs`): its host's word, and whose account read them. */
export interface ProjectPrs {
  word: string;
  prs: PullRequest[];
  /** The login of the account they were read with; empty when it does not say. */
  me?: string;
}

/** What the user decided of a remark of an agent's review (`prreview::NoteChoice`, ESC-490): still open, kept to publish
 * with the others, dropped (its thread resolved here), published (its thread is the host's). */
export type NoteChoice = 'open' | 'kept' | 'dropped' | 'published';

/** How much a remark of an agent weighs, the heaviest first (`prreview::Severity`). */
export type Severity = 'security' | 'bug' | 'spec' | 'detail';

/** A line of the diff above a comment (`prreview::DiffLine`). */
export interface ReviewDiffLine {
  kind: '+' | '-' | ' ' | '@';
  /** Its number in the new version; none for a line removed. */
  line?: number;
  text: string;
}

/** A remark of an agent's review (`prreview::ReviewNote`): on a line (from `startLine` for a range), on a file (`line` 0)
 * or on the pull request (`path` empty). */
export interface ReviewNote {
  id: number;
  path: string;
  line: number;
  startLine?: number;
  severity: Severity;
  body: string;
  /** What the agent wrote. */
  proposed: string;
  choice: NoteChoice;
  excerpt: ReviewDiffLine[];
  /** Its line is not in the diff it was read on: it goes in the conversation. */
  outside: boolean;
  /** What the agent proposes in place of its lines, whole: read and copied, never run. */
  suggestion?: string;
  /** The text of its lines when it was written. */
  code: string[];
  /** Its code changed since (a reading after a push). */
  stale: boolean;
  publishedAt?: number;
}

/** The review of a pull request written by an agent (`prreview::PrReview`, ESC-66, ESC-490). */
export interface AgentReview {
  projectId: string;
  number: number;
  word: string;
  host: string;
  kind: string;
  author: string;
  title: string;
  head: string;
  base: string;
  url: string;
  headSha: string;
  phase: 'reading' | 'ready' | 'publishing' | 'failed' | 'published';
  error?: string;
  summary: string;
  notes: ReviewNote[];
  leftOut: string[];
  by: string;
  at: number;
  readAt?: number;
  publishedAt?: number;
}

/** A check or a status of a pull request's last commit (`forge::Check`). */
export interface PrCheck {
  name: string;
  state: CheckState;
  url: string | null;
  /** What its log is asked by, when the host keeps it. */
  job: string | null;
  /** Unix seconds, when the host says them: a pending one that started is running. */
  started: number | null;
  finished: number | null;
  /** Stopped before its end (a failure to the rest of the app). */
  cancelled: boolean;
}

export interface PrReview {
  author: string;
  state: 'approved' | 'changesRequested' | 'commented';
  body: string;
}

/** A comment of a pull request, on one of its lines or not. */
export interface PrComment {
  id: string;
  author: string;
  body: string;
  path: string | null;
  line: number | null;
  resolved: boolean;
}

export interface PrDeployment {
  environment: string;
  state: string;
  url: string | null;
}

/** The « PR et CI » tab's read of the agent's pull request (`prview::PrDetail`). */
export interface PrDetail {
  checks: PrCheck[];
  reviews: PrReview[];
  comments: PrComment[];
  deployments: PrDeployment[];
  can: { checks: boolean; jobLogs: boolean; rerun: boolean; reviews: boolean; deployments: boolean };
  rateLimit?: { limit: number; remaining: number; reset: number };
}

/** Why the host's answer is missing (`prview::Failure`). */
export interface PrFailure {
  kind:
    | 'refused'
    | 'rateLimit'
    | 'unreachable'
    | 'other'
    | 'unavailable'
    | 'forbidden'
    | 'gone'
    // A merge or an update of the branch refused (ESC-488): a conflict since, the protected branch's rules, a check required.
    | 'conflict'
    | 'protected'
    | 'checkRequired'
    // A review whose remark is on a line the host no longer has (its 422, « Ta relecture », ESC-494).
    | 'lines';
  message: string;
  /** When the host's limit starts over (Unix seconds). */
  reset?: number;
  /** Réglages › Services connectés settles it. */
  settings?: boolean;
}

/** A remark of the user's review, waiting under its line (`myreview::PendingNote`, ESC-494). */
export interface PendingNote {
  id: number;
  path: string;
  line: number;
  startLine?: number;
  side: 'left' | 'right';
  body: string;
  /** The text of its lines when it was written. */
  code: string[];
  created: number;
  /** Its line is no longer in the diff read: it goes as a comment of the pull request, or is taken out. */
  stale?: boolean;
}

/** « Ta relecture » waiting on this machine (`myreview::PendingReview`). */
export interface PendingReview {
  projectId: string;
  hostRepo?: string;
  number: number;
  body: string;
  notes: PendingNote[];
  updatedAt: number;
}

/** The review waiting as the core places it, and whether the pull request is the user's own (a comment alone). */
export interface PendingRead {
  review: PendingReview;
  own: boolean;
}

/** A verdict of a review (`forge::ReviewState`). */
export type ReviewVerdict = 'commented' | 'approved' | 'changesRequested';

/** What a publication of « Ta relecture » did (`myreview::Submitted`). */
export interface ReviewSubmitted {
  lines: number;
  stale: number;
  agentTicket?: string;
  agentFailure?: string;
}

/** What a read of the tab gave: the data, else why it is missing. */
export interface PrRead<T> {
  data?: T;
  failure?: PrFailure;
}

/** A pull request read whole (`prread::PrContents`, ESC-452), by `pr_contents`. Every text of it is a third party's. */
export interface PrContents {
  thirdParty: true;
  word: string;
  pr: PullRequest;
  description?: {
    body: string;
    headSha?: string;
    baseSha?: string;
    updated?: number;
    labels?: string[];
    additions?: number;
    deletions?: number;
    changedFiles?: number;
    commits?: number;
  };
  commits: { sha: string; message: string; author: string; created?: number; url?: string }[];
  files: PrContentsFile[];
  /** On lines, then the conversation's (no `path`). */
  threads: PrThread[];
  /** What the host reads: a part it does not is missing, not empty. */
  reading: { description: boolean; commits: boolean; files: boolean; threads: boolean };
  /** What the host writes in the user's name, on a click (ESC-474): no button for the rest. */
  writing?: import('./prthreads').PrWriting;
  diff: boolean;
  tip?: string;
  diffFailure?: string;
  readAt: number;
  checkedAt: number;
  rateLimit?: { limit: number; remaining: number; reset: number };
}

/** A line of a file's diff: `+`, `-`, a space, or `@` a hunk's head; its number in the base and in the tip. */
export interface PrLine {
  kind: '+' | '-' | ' ' | '@';
  old?: number;
  new?: number;
  text: string;
}

export interface PrContentsFile {
  path: string;
  previousPath?: string;
  status: 'added' | 'modified' | 'removed' | 'renamed' | 'copied';
  additions: number;
  deletions: number;
  lines: PrLine[];
  binary: boolean;
  generated: boolean;
  cut: boolean;
}

export interface PrThread {
  id: string;
  path?: string;
  line?: number;
  startLine?: number;
  originalLine?: number;
  side: 'left' | 'right';
  state: 'open' | 'resolved' | 'outdated';
  comments: { id: string; author: string; body: string; created?: number; updated?: number }[];
  excerpt?: string;
}

/** Why an agent has no « Ouvrir une PR… » (`prview::NoPr`). */
export interface NoPr {
  reason: string;
  settings: boolean;
}

/** « Ouvrir une PR »: what the model proposes, which the user reads and edits (`agentprs::PrProposal`). */
export interface PrProposal {
  title: string;
  body: string;
  head: string;
  base: string;
  word: string;
  host: string;
  canDraft: boolean;
  /** Files of its worktree not committed: not in the pull request. */
  uncommitted: number;
  /** The model did not answer: made from the commits. */
  fallback: boolean;
  /** Of an agent of several repositories (ESC-169): one pull request in each. */
  repos?: PrRepo[];
}

/** One repository of an agent's pull requests (ESC-169). */
export interface PrRepo {
  repo: string;
  /** Its repository on the host (`acme/api`). */
  remote: string;
  base: string;
  commits: number;
}

/** What a correction hands the agent: the failed checks, or the review's feedback. */
export type PrFix = 'checks' | 'reviews';

/** What « Nettoyer » found in a project's worktrees (ESC-143): those removed, and those kept with why. */
export interface LeftoverReport {
  removed: number;
  kept: { agentId: string; name: string; reason: string }[];
}

/** What a memory of the shared memory is about (ESC-255), as Claude Code sorts its own. */
export type MemoryKind = 'feedback' | 'project' | 'reference' | 'user';

/** A memory of a project's shared memory: `.escouade/memory/<name>.md` of its folder. */
export interface Memory {
  name: string;
  description: string;
  kind: MemoryKind;
  body: string;
}

/** A memory of Claude Code's offered to the project's; `exists`: one of that name is there, which it replaces. */
export interface OfferedMemory extends Memory {
  exists: boolean;
}

/** A page of the spec (`docs::Page`, ESC-256), under `.escouade/spec` of the branch of the docs. */
export interface DocsPage {
  /** `subject/page`, without `.md`. */
  path: string;
  title: string;
  subject: string;
  sources: string[];
  tickets: string[];
  decisions: DecisionRef[];
  /** When it was last compared to the code (ISO 8601); empty: never. */
  compared: string;
  /** What the last comparison found the code does otherwise (ESC-258). */
  gaps: DocsGap[];
  /** Not settled yet. */
  draft: boolean;
  /** Its place in its subject (0: by name). */
  order: number;
  body: string;
}

/** A gap between a page of the spec and the code (ESC-258). */
export interface DocsGap {
  text: string;
  /** The files of the code concerned, relative to the project. */
  code: string[];
}

export interface DocsPageInfo {
  path: string;
  title: string;
  compared: string;
  tickets: string[];
  decisions: DecisionRef[];
  /** How many gaps with the code its last comparison found. */
  gaps: number;
  draft: boolean;
}

export interface DocsSubject {
  /** Its folder under `spec/`. */
  name: string;
  /** The name it is shown under. */
  title: string;
  pages: DocsPageInfo[];
}

/** A page as an import of an existing spec would write it (ESC-258). */
export interface DocsDraft {
  path: string;
  subject: string;
  title: string;
  source: string;
  lines: number;
  /** A page of that path is already there: left alone. */
  exists: boolean;
}

export interface DocsImported {
  written: string[];
  skipped: string[];
}

/** A committed change of the spec (« Ce qui a bougé »). */
export interface DocsMoved {
  /** Seconds since the epoch. */
  when: number;
  author: string;
  message: string;
  pages: string[];
}

/** A spec the project already has (`SPEC.md`, a `docs/` folder…), offered for import. */
export interface DocsCandidate {
  path: string;
  kind: 'file' | 'folder';
  files: number;
  bytes: number;
}

export interface DocsTree {
  /** The fixed docs branch; empty: the branch checked out. */
  branch: string;
  pages: number;
  subjects: DocsSubject[];
  /** Only when the spec has no page. */
  existingSpec: DocsCandidate[];
  /** The pages being compared to the code now (ESC-263). */
  comparing?: string[];
  /** The changes without tickets and the latest plan (ESC-262). */
  planning?: DocsPlanning | null;
}

/** What a « Comparer au code » did (ESC-263). */
export interface DocsCompared {
  pages: number;
  gaps: number;
  failed: number;
  error?: string;
}

export interface DocsHit {
  path: string;
  title: string;
  lines: string[];
}

export type DecisionState = 'proposed' | 'accepted' | 'superseded';

export interface DecisionChange {
  page: string;
  added: number;
  removed: number;
}

/** How a decision is cited (`docs::Ref`, ESC-303): an accepted one by its number, a proposal by its id (it has no number until accepted). */
export type DecisionRef = number | string;

/** A decision of the register (`docs::Decision`): an accepted one is never rewritten, a new one replaces it. */
export interface DocsDecision {
  /** Given when it is accepted (ESC-303); null for a proposal (but those numbered before). */
  number: number | null;
  /** The slug of its title, unique in the register: how a proposal is cited; kept once accepted. */
  id: string;
  title: string;
  date: string;
  state: DecisionState;
  origin: string;
  originRef: string;
  pages: string[];
  tickets: string[];
  documents: string[];
  supersedes: number[];
  supersededBy: number | null;
  changes: DecisionChange[];
  acceptedAt: string;
  acceptedBy: string;
  context: string;
  decision: string;
  consequences: string;
}

export interface DocsFile {
  /** Under `documents/`. */
  path: string;
  name: string;
  folder: string;
  size: number;
  kind: 'text' | 'pdf' | 'word' | 'image' | 'other';
  /** Escouade reads its text (text, PDF, Word, OpenDocument). */
  readable: boolean;
  /** When its file last changed, in milliseconds since the epoch. */
  modified: number;
  /** Who added it last, as git says (this machine's user while it is not committed). */
  author: string;
  /** Times the agents read it. */
  reads: number;
  /** Pages of the spec and decisions that cite it. */
  cited: number;
}

/** A folder of the drive (ESC-260). */
export interface DocsFolder {
  /** Under `documents/`. */
  path: string;
  name: string;
  /** The files in it and in its folders. */
  files: number;
}

export interface DocsDrive {
  folders: DocsFolder[];
  files: DocsFile[];
}

/** Where a file dropped went, and why: chosen (dropped in it), name, sort, meaning, words, or new. */
export interface DocsPlacement {
  folder: string;
  /** The folder was made for it. */
  new: boolean;
  by: 'chosen' | 'name' | 'sort' | 'meaning' | 'words' | 'new';
}

export interface DocsDropped {
  file: DocsFile;
  placement: DocsPlacement;
  /** The repository's LFS rules take it. */
  lfs: boolean;
}

/** What the window learns of a file before it drops it. */
export interface DocsCheck {
  name: string;
  size: number;
  lfs: boolean;
  /** Over 50 MB and no LFS rule takes it: asked first. */
  large: boolean;
}

/** A document found by « Rechercher dans les documents ». */
export interface DocsDocHit {
  path: string;
  name: string;
  folder: string;
  kind: string;
  excerpt: string;
}

export interface DocsText {
  path: string;
  kind: string;
  /** Null: Escouade does not extract the text of this format (yet). */
  text: string | null;
  total: number;
  from: number;
  truncated: boolean;
  /** What is known of a file whose content is not read (an image: its format and size). */
  meta?: string;
}

/** A conflict between two versions of a page of the docs, handed to the writer agent (« L'agent résout » / « Annuler »). */
export interface DocsConflict {
  /** The pages both sides changed. */
  files: string[];
  /** The branch that was being merged in. */
  target: string;
  /** The writer agent resolving it, once « L'agent résout » was clicked. */
  agentId: string | null;
}

/** The changes of a project's docs not shared yet. */
export interface DocsPending {
  files: string[];
  count: number;
  /** Commits of code not pushed yet: « Partager » asks to be confirmed (`withCode`) before publishing them. */
  codeCommits: number;
  conflict: DocsConflict | null;
}

/** How a « Partager » ended. */
export type DocsShared =
  | { kind: 'nothing' }
  | { kind: 'done'; committed: number; message: string; pulled: boolean; received: number }
  | { kind: 'conflict'; conflict: DocsConflict };

/** Why a cache went cold before its time (ESC-398). */
export type HeatBroken = 'model' | 'compaction' | 'prompt' | 'account' | 'conversation';

/** The state of an agent's cache as the backend keeps it (`heat.rs`): the window counts its degrees down. */
export interface CacheHeat {
  /** When it last served (ms). */
  at: number;
  /** How long it lives without a request (s); null: its harness does not tell. */
  ttl: number | null;
  broken?: HeatBroken | string | null;
  /** Tokens of its last turn read from the cache, and written to it; null when told only together (`cached`). */
  read: number | null;
  written: number | null;
  cached: number;
  /** Its input at full price. */
  fresh: number;
  /** What a next message reads again. */
  context: number;
  /** USD; null when the price or the tokens read are not known. */
  saved: number | null;
  warm: number | null;
  cold: number | null;
  model: string;
  /** The local day (YYYY-MM-DD) of `savedToday`. */
  day: string;
  savedToday: number;
}

/**
 * The harnesses of a project whose plugin is not on there (ESC-404): `off`, turned off by the user, not offered; `asks`, a
 * private project's not turned on yet, offered behind the question of its first agent.
 */
export interface HarnessScope {
  off: EngineId[];
  asks: EngineId[];
  /** A third party’s harnesses, in a private project: never launched there (SEC-02, ESC-590). */
  thirdParty?: EngineId[];
}

/** Why the command of a harness of a third party does not run now (SEC-01, ESC-589). */
export type LaunchHeld = 'asks' | 'refused';

/**
 * The whole command of a harness a plugin of a third party describes (SEC-01, ESC-589), as the window of the agreement
 * shows it: the program found, its arguments, those it resumes a session with and those that read its version, the
 * variables it adds and takes off, those Escouade sets; `fingerprint` is what the agreement keeps.
 */
export interface LaunchAsk {
  engine: EngineId;
  harness: string;
  plugin: string;
  pluginName: string;
  program: string;
  args: string[];
  resumeArgs: string[];
  versionArgs: string[];
  env: { name: string; value: string }[];
  removeEnv: string[];
  escouadeEnv: string[];
  fingerprint: string;
  held: LaunchHeld | null;
}

// ---------- the Overseer (ESC-462) ----------

/** Réglages › Overseer: whether it runs, and on what (Haiku on Claude Code by default). */
export interface OverseerSettings {
  enabled: boolean;
  engine: EngineId;
  /** Its account: empty, the first usable one of its harness. */
  account: string;
  model: string;
  /** Empty: its harness's own. */
  effort: string;
  /** The global shortcut that opens its screen (ESC-468), as the dictation's is kept; empty: none. Absent before it. */
  shortcut?: string;
}

/** An action that goes out, which needs an instruction of the user. */
export type Outgoing = 'merge' | 'push' | 'tag' | 'publish' | 'approve';

/** A durable instruction of the user (« consigne »), with where it comes from and what it covers. */
export interface OverseerDirective {
  id: string;
  summary: string;
  actions: Outgoing[];
  scope: { projectId?: string; ticketId?: string; release?: string; until?: number; once?: boolean };
  source: { message: string; quote: string; at: number };
  createdAt: number;
  /** Its project's name and its ticket's key, when its scope names them; the message it was born of. */
  project: string | null;
  ticket: string | null;
  message: string | null;
}

export type OverseerOutcome = 'done' | 'refused' | 'failed' | 'held' | 'undone';

/** One of its actions, as its discussion shows it. */
export interface OverseerAction {
  id: string;
  at: number;
  tool: string;
  text: string;
  outcome: OverseerOutcome;
  why?: string;
  undo?: { what: { kind: string }; until: number };
  undoable: boolean;
}

/** What a piece of news says of its ticket (ESC-468). */
export type OverseerNewsKind = 'review' | 'done' | 'blocked' | 'ci';

/** A piece of news of a ticket: a card of its discussion, with ready answers. */
export interface OverseerNews {
  id: string;
  at: number;
  kind: OverseerNewsKind;
  ticketId: string;
  ticket: string;
  title: string;
  projectId: string;
  project: string;
  /** What happened, for a block or a pull request's news. */
  text?: string;
}

/** Its global shortcut: registered, or why not; none at all here (Wayland). */
export interface OverseerShortcut {
  active: string | null;
  error: string | null;
  unsupported: boolean;
}

export interface OverseerMessage {
  id: string;
  text: string;
  said: boolean;
  /** How it came (CAR-1): "car" for one said in the car. */
  origin?: 'typed' | 'dictated' | 'car';
  at: number;
}

/** What the window reads of the Overseer. */
export interface OverseerView {
  enabled: boolean;
  running: boolean;
  /** Turned on while « Claude et les agents peuvent piloter Escouade » is off: it has no tool. */
  needsMcp: boolean;
  agentId: string | null;
  directives: OverseerDirective[];
  actions: OverseerAction[];
  messages: OverseerMessage[];
  /** The news of the tickets, oldest first (ESC-468). Absent from the tests made before it. */
  news?: OverseerNews[];
  shortcut?: OverseerShortcut;
}

/** A station of the first launch's journey (ESC-504, `docs/ONBOARDING.md` § 4), in its order. */
export type OnboardingStep = 'harness' | 'account' | 'defaults' | 'hookups' | 'project' | 'agent' | 'features' | 'telemetry';

/** Where a station stands (`onboarding::StepStatus`): done by the real state, passed, or imposed by a policy. */
export type StepStatus = 'todo' | 'done' | 'skipped' | 'policy';

/** A card of « Ce que tu veux brancher » (ESC-512, `model::Hookup`), in its order. */
export type Hookup = 'sources' | 'voice' | 'forge';

/** A thing a card offers (`onboarding::Offer`): read in the registry, the seed and the installed plugins, never written down here. */
export interface HookupOffer {
  kind: Hookup;
  /** The source's service, the voice service's id, the code host's kind. */
  id: string;
  name: string;
  plugin: string | null;
  installed: boolean;
  /** The seed holds it: it installs with no network. */
  seed: boolean;
  /** Why a policy denies it. */
  denied: string | null;
}

/** The journey as the core tells it (`onboarding::OnboardingView`). */
export interface OnboardingView {
  open: boolean;
  trigger: 'first' | 'resume' | 'redo' | null;
  steps: { id: OnboardingStep; status: StepStatus }[];
  resumeAt: OnboardingStep | null;
  /** Opened once at least on this installation. */
  started: boolean;
  finished: boolean;
  askTelemetryAgain: boolean;
  /** The cards of « Ce que tu veux brancher » (ESC-512): a card passed waits in the discovery. */
  hookups?: { id: Hookup; status: StepStatus }[];
  /** Where the demonstration project lives (ESC-505), made or not: its band knows it by its folder. */
  demo: string;
}

/** What the station of the first project reads of a folder (`onboarding::FolderCheck`, ESC-505). */
export interface FolderCheck {
  exists: boolean;
  /** Escouade can write in it. */
  writable: boolean;
  /** A test command Escouade recognizes, that can run here (a package.json's only with Node). */
  tests: boolean;
}

/** What « Cloner » of the station gives (`onboarding::Cloned`): the folder of the clone, or why there is none. */
export interface Cloned {
  path: string | null;
  failure: { kind: 'offline' | 'access' | 'place' | 'address' | 'error'; detail: string } | null;
}

/** A gesture on the journey (`onboarding::Act`). */
/** At a station that recommends a choice, whether the user kept it (ESC-507: the funnel of the statistics). */
export type OnboardingChoice = 'recommended' | 'other';
/** What Escouade found of the harnesses when the journey began (ESC-507). */
export type OnboardingProfile = 'ready' | 'installed' | 'none' | 'managed';

export type OnboardingAct =
  | { kind: 'step'; step: OnboardingStep; outcome: 'done' | 'skipped'; choice?: OnboardingChoice }
  | { kind: 'profile'; profile: OnboardingProfile }
  | { kind: 'skipAll' }
  | { kind: 'finish' }
  | { kind: 'redo' }
  | { kind: 'telemetryAskedAgain' }
  | { kind: 'hookup'; hookup: Hookup; outcome: 'done' | 'skipped' };

/** A deletion an agent asks of the user (`Agent.deleteAsk`): who asks (an agent's id), since when, and for its worktree. */
export interface DeleteAsk {
  by: string;
  at: number;
  worktree: boolean | null;
}

/** What deleting an agent's worktree would lose, as git said it in time (`delete_loss`); `known` false: unknown. */
export interface DeleteLoss {
  known: boolean;
  dirty: number;
  names: string[];
  unmerged: number;
  base: string;
}

/** A feature to discover by doing it (ESC-506, `docs/ONBOARDING.md` § 7), in the order of its map. */
export type Discovery =
  | 'ticket'
  | 'autopilot'
  | 'docs'
  | 'sources'
  | 'dictation'
  | 'voice'
  | 'terminal'
  | 'editor'
  | 'secondAgent'
  | 'launch'
  | 'forge'
  | 'prView'
  | 'prReview'
  | 'approve'
  | 'openPr'
  | 'plugin'
  | 'mcp'
  | 'account'
  | 'remote'
  | 'team';

/** The moments of the cycle, the map's lanes. */
export type DiscoverLane = 'plan' | 'code' | 'review' | 'ship' | 'drive';

/** Why a discovery is not on this device (`discover::Absent`). */
export type DiscoverAbsent = { kind: 'noMicrophone' } | { kind: 'noTeamServer' } | { kind: 'policy'; why: string };

/** A discovery as the core tells it (`discover::DiscoverItem`). */
export interface DiscoverItem {
  id: Discovery;
  lane: DiscoverLane;
  status: 'todo' | 'done' | 'dismissed' | 'absent';
  absent: DiscoverAbsent | null;
  /** What it needs done first (« après GitHub »). */
  after: Discovery | null;
  /** New in the release of the band. */
  new: boolean;
}

/** The discovery as the core tells it (`discover::DiscoverView`). */
export interface DiscoverView {
  items: DiscoverItem[];
  /** « Tout masquer ». */
  hidden: boolean;
  done: number;
  total: number;
  /** The dot on « Aide ». */
  dot: boolean;
  /** The bubbles at the right moment still allowed. */
  tips: Discovery[];
  /** The band « Nouveau dans la 2.3 » to show: its release. */
  band: string | null;
}

/** A gesture on the discovery (`discover::Act`). */
export type DiscoverAct =
  | { kind: 'seen'; id: Discovery }
  | { kind: 'dismiss'; id: Discovery }
  | { kind: 'restore'; id: Discovery }
  | { kind: 'hide'; hidden: boolean }
  | { kind: 'tipped'; id: Discovery }
  | { kind: 'bandSeen' };

// ---------- the box « À toi » (ESC-509, ESC-510: docs/INBOX.md) ----------

export type AskKind = 'choice' | 'confirm' | 'answer' | 'task';
export type AskState = 'open' | 'snoozed' | 'answered' | 'read' | 'withdrawn' | 'expired' | 'retired';
export type AskFileKind = 'image' | 'pdf' | 'markdown' | 'word' | 'csv' | 'other';
export type AskVia = 'click' | 'keyboard' | 'voice' | 'phone' | 'delegated';

export interface AskOption {
  id: string;
  label: string;
  description: string;
}

/** A file of a request (`asks::AskFile`): its copy is the core's, read by `inbox_file`. */
export interface AskFile {
  file: string;
  name: string;
  kind: AskFileKind;
  mediaType: string;
  size: number;
  option: string | null;
  byUser: boolean;
}

export interface AskAnswer {
  options: string[];
  yes: boolean | null;
  text: string | null;
  done: boolean | null;
  steps: boolean[];
  note: string | null;
  by: string | null;
  byName: string | null;
  via: AskVia;
  at: number;
  sendAt: number | null;
  sentAt: number | null;
}

export interface AskEvent {
  at: number;
  what: string;
  detail: string;
}

/** Where a request that changed hands came from (`asks::AskHandover`, ESC-585). */
export interface AskHandover {
  /** Its first author, by name. */
  from: string;
  fromAgent: string | null;
  cause: 'ticket' | 'archived' | 'deleted';
  ticketKey: string | null;
  at: number;
}

/** A request as the window shows it (`asks::WindowAsk`). */
export interface WindowAsk {
  id: string;
  projectId: string;
  ticketId: string | null;
  author: { agent: string | null; name: string; chef: boolean };
  kind: AskKind;
  title: string;
  body: string;
  options: AskOption[];
  multi: boolean;
  steps: string[];
  recommend: { option: string | null; text: string | null; why: string } | null;
  unblocks: string;
  tickets: string[];
  urgency: 'normal' | 'today';
  expiresAt: number;
  decision: boolean;
  wake: boolean;
  yesLabel: string;
  noLabel: string;
  gate: boolean;
  files: AskFile[];
  state: AskState;
  createdAt: number;
  updatedAt: number;
  snoozedUntil: number | null;
  woke: boolean;
  delegatedTo: string | null;
  answer: AskAnswer | null;
  readAt: number | null;
  closedAt: number | null;
  reason: string | null;
  filesErasedAt: number | null;
  seen: boolean;
  history: AskEvent[];
  /** It changed hands (ESC-585): its author went while it was still due. */
  handed: AskHandover | null;
  projectName: string;
  private: boolean;
  ticketKey: string | null;
  delegatedName: string | null;
  /** The agents the user may leave it to, by id and name. */
  delegates: [string, string][];
  /** The agent's page that carries it (AP-4): « Ouvrir la page » and its thumbnail. */
  page?: { page: string; title: string; template: string; version: number } | null;
}

/** The box as the window reads it (`asks::InboxView`). */
export interface InboxView {
  enabled: boolean;
  asks: WindowAsk[];
  open: number;
}

/** A part of a request's file (`asks::InboxChunk`), its bytes in base64. */
export interface InboxChunk {
  name: string;
  kind: AskFileKind;
  mediaType: string;
  size: number;
  offset: number;
  data: string;
}

/** An answer as the window gives it (`asks::AnswerIn`). */
export interface AskAnswerIn {
  options?: string[];
  yes?: boolean;
  text?: string;
  done?: boolean;
  steps?: boolean[];
  note?: string;
  via?: AskVia;
}

/** A feature switched on or off as a whole (F-1, ESC-550, `escouade_model::features::Feature`). */
export type Feature = 'kanban' | 'docs' | 'editor' | 'cost' | 'stats' | 'workflows' | 'scheduled' | 'overseer' | 'voice';

/** The switches of the features (`Settings.features`). */
export type Features = Record<Feature, boolean>;

/** A feature the installation already used when it was updated (`Core::settle_features`). */
export interface FeatureUse {
  feature: Feature;
  /** On how many projects; 0 when not by project. */
  projects: number;
}

/** The assistant of the features (F-2, ESC-559, `features::TourView`). */
export interface FeaturesTourView {
  /** To open by itself now: the first window of the version that brings the switches, on an installation updated to it. */
  open: boolean;
  /** What the installation uses: noted at the update, and now (a source of tickets, the voice set). « Il reste allumé ». */
  used: FeatureUse[];
  /** The features a later update brought, not met yet: the window of the novelties gives each its screen. */
  new: Feature[];
}

/** A gesture on the assistant of the features (`features::TourAct`). */
export type FeaturesTourAct = { kind: 'end' } | { kind: 'met'; features: Feature[] };
/** What Escouade noticed of a feature switched off (F-3, ESC-558, `offers::Signal`). */
export type OfferSignal =
  'mcpTickets' | 'longPrompts' | 'specEdits' | 'documents' | 'usageLimit' | 'agentFiles' | 'sameMessage' | 'waitingProjects';

/** A proposal of a feature switched off, at the right moment (`offers::Offer`). */
export interface Offer {
  feature: Feature;
  signal: OfferSignal;
  /** How much was noticed: tickets, agents, days, documents, projects… */
  count: number;
  /** The project it was noticed in, when it is one's. */
  project?: string;
}

/** The proposals as the core tells them (`offers::OfferView`). */
export interface OfferView {
  /** The one to show now, if any. */
  offer: Offer | null;
  /** « Ne plus proposer »: Réglages › Fonctionnalités › « Propositions écartées ». */
  never: Feature[];
  /** The settings as « Activer » left them. */
  settings?: Settings;
}

/** A gesture on a proposal (`offers::OfferAct`). */
export type OfferAct = { kind: 'shown' | 'enable' | 'later' | 'never' | 'restore'; feature: Feature };

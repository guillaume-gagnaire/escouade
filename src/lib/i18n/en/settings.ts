import { defineZone } from '../types';

// The settings window and the settings of a project.
export default defineZone('settings', {
  pages: {
    general: { label: 'General', desc: 'Theme, zoom, language, updates and what concerns you' },
    features: { label: 'Features', desc: 'What Escouade shows you: each feature turns on or off as a whole.' },
    servers: {
      label: 'Servers',
      desc: 'The Escouade servers this computer knows. Each one is a space: its projects, agents, accounts and settings stay on it.',
    },
    phone: {
      label: 'Phone',
      desc: 'The access from the phone: the built-in WireGuard tunnel, its UDP port, the box, the public address, Tailscale, the phones.',
    },
    devices: {
      label: 'Devices',
      desc: 'The devices paired with this space’s server: list them, remove one, create a code for a new one.',
    },
    network: {
      label: 'Private network',
      desc: 'The connectors that open a company’s network to this server’s agents: their state, their ceiling, their pairing and the gate’s journal.',
    },
    agents: { label: 'Agents', desc: 'New agents, their permissions, written texts, remote control and driving Escouade' },
    sshKeys: {
      label: 'SSH keys',
      desc: 'The SSH keys of the space’s machine, its known hosts and its config by host: for git, without a terminal.',
    },
    accounts: {
      label: 'Accounts and harnesses',
      desc: 'This machine’s harnesses, their accounts, and what happens at the limit',
    },
    services: {
      label: 'Connected services',
      desc: 'Code hosts and ticket sources (Jira, Trello, GitHub, Linear, ClickUp, GitLab, Azure Boards)',
    },
    overseer: {
      label: 'Overseer',
      desc: 'The agent that drives all your projects: its harness, its account, its model and your instructions',
    },
    voice: { label: 'Voice', desc: 'Dictation and voice conversation, on your machine or online' },
    notifications: { label: 'Notifications', desc: 'What alerts you, and how' },
    plugins: { label: 'Plugins', desc: 'What they add to Escouade, where they come from and what they can do' },
    advanced: { label: 'Advanced', desc: 'Network, terminals, attachments, search by meaning and local data' },
    about: { label: 'About', desc: 'Version, credits and links' },
    project: { label: 'Project', desc: 'This project only: its name, its tile, its harness and its account' },
    parts: {
      label: 'Project parts',
      desc: 'What this project takes of Escouade: its Docs, its shared memory, its Kanban, its launch and its browsers',
    },
    git: { label: 'Git and worktrees', desc: 'Its agents’ worktrees, their branches, their commits and its repositories' },
    launch: { label: 'Launch', desc: 'The commands that launch this project, and where its pages open' },
    board: { label: 'Kanban', desc: 'Approved tickets, the autopilot, the tickets’ agents and the workflow' },
    tickets: { label: 'Imported tickets', desc: 'The sources linked to this project and how their statuses map' },
    projectPlugins: {
      label: 'Plugins',
      desc: 'What the plugins on in this project ask you for it. A plugin’s other settings are on its page.',
    },
    team: { label: 'Team', desc: 'The shared Kanban, the shared settings (.escouade.yml) and the shared memory' },
    projectNetwork: {
      label: 'Private network',
      desc: 'The hosts of a company’s network this project reaches, within each connector’s ceiling',
    },
    privacy: { label: 'Privacy', desc: 'What this project keeps to itself: its files, its accounts, its plugins' },
    allProjects: { label: 'All projects', desc: 'What a new project starts with, the automatic fetch and the closed projects' },
  },

  nav: {
    search: 'Search settings',
    projects: 'Projects',
    results: 'Settings found',
    none: 'No setting matches “{query}”',
    inAdvanced: '{page} › Advanced',
    alerts: {
      noAccount: '{harness} has no account: no agent or ticket starts on it',
      projectNoAccount: 'No {harness} account serves this project: its agents and tickets don’t start',
      unread: 'Token unreadable in the keychain · {label}',
      sourcePaused: '{service} source “{name}” paused: its account is disconnected',
      plugin: '{name}: {state}',
    },
  },

  fold: {
    advanced: 'Advanced',
  },

  groups: {
    appearance: 'Appearance',
    updates: 'Updates',
    you: 'You',
    newAgents: 'New agents',
    remote: 'Remote control',
    pilot: 'Drive Escouade',
    network: 'Network',
    terminals: 'Terminals',
    localData: 'Local data',
  },

  modal: {
    noProject: 'No project open.',
  },

  problem: {
    projectName: 'A project needs a name: “{name}” stays saved.',
    command: 'Each command needs a name and a command line: the saved commands stay as they were until none is missing one.',
    number: 'A whole number, 0 or more: {value} stays saved.',
  },

  suggest: {
    nothing: 'Claude found no command to run for this project.',
    proposed: {
      one: '1 command suggested: review it before replacing the commands.',
      other: '{count} commands suggested: review them before replacing the commands.',
    },
    proposedLeftOne: {
      one: '1 command suggested, 1 left out (invisible characters or too long): review it before replacing the commands.',
      other: '{count} commands suggested, 1 left out (invisible characters or too long): review them before replacing the commands.',
    },
    proposedLeftMany: {
      one: '1 command suggested, {refused} left out (invisible characters or too long): review it before replacing the commands.',
      other:
        '{count} commands suggested, {refused} left out (invisible characters or too long): review them before replacing the commands.',
    },
  },

  fields: {
    shell: 'Shell',
    shellNotFound: '{name} (not found)',
    subfolder: 'Subfolder',
    addCommand: '+ Add a command',
    addLaunch: 'Add a command',
  },

  app: {
    display: 'Display',
    theme: 'Theme',
    themeDesc: 'System follows the Windows, macOS or Linux theme, and its changes. Applied at once, title bar included.',
    themeSystem: 'System',
    themeLight: 'Light',
    themeDark: 'Dark',
    colors: 'Colors',
    colorsDesc: 'Escouade’s, or those of a theme a plugin brings, light and dark. What a theme leaves out keeps Escouade’s color.',
    colorsEscouade: 'Escouade',
    colorsNone: 'No theme installed. A plugin can bring one: its colors and its palette of project colors.',
    colorsFind: 'Browse themes',
    colorsGone: 'The chosen theme is gone: its plugin ({plugin}) is turned off or uninstalled. Escouade’s colors are back.',
    colorsDropped: {
      one: 'One value of this theme is left out: it is not an allowed token or color.',
      other: '{count} values of this theme are left out: they are not allowed tokens or colors.',
    },
    zoom: 'Interface zoom',
    zoomDesc: 'Text, spacing, and icons across the whole app grow together, terminals and editor included. Applied and saved right away.',
    zoomKeys: 'Also from the keyboard: {in} to zoom in, {out} to zoom out, {reset} to go back to 100%.',
    zoomTooBig: 'Too big for the size of the window',
    zoomHeld: 'The window is too small for {zoom}: the interface is at {shown} until it grows.',
    percent: '{n}%',
    terminalFontSize: 'Terminal text size',
    editorFontSize: 'Editor text size',
    fontSizeHint: 'in pixels, {n} by default',
    fontSizeDesc: 'From 9 to 24, before the interface zoom, which adds to it.',
    language: 'Language',
    uiLanguage: 'Interface language',
    system: 'System ({lang})',
    claudeLanguage: 'Language of texts written by the agents',
    sameAsUi: 'Same as the interface (default)',
    claudeLanguageHelp:
      'Proposed commit messages and pull request descriptions, comments posted to Jira, Trello, GitHub, Linear, ClickUp, and GitLab, instructions given to agents (by default, the proposed commit message follows the language of the repository’s latest commits).',
    langName: { fr: 'French', en: 'English' },
    writing: 'Written texts',
    writer: 'Model for written texts',
    writerHelp:
      'Name given to a new agent, proposed commit messages and pull request descriptions, worktree commands filled in automatically. Only the harnesses that can be used are offered: program installed, plugin on and at least one account.',
    writerModel: 'Model',
    writerModelHelp:
      'A model of the providers connected to OpenCode, always given: without one, OpenCode would pick one itself. With no model at all, no written text.',
    writerModelDefault: 'Default ({model})',
    writerModelNone: 'Default (read at the first text)',
  },

  /** The harness already chosen in a menu « Harness » that cannot be used any more, and why (ESC-391). */
  noPlugin: {
    open: 'Open Settings › Plugins',
    harnesses: 'No harness installed: a harness is installed with its plugin.',
    forges: 'No code host installed: a code host is installed with its plugin.',
    sources: 'No ticket source installed: a source is installed with its plugin.',
    voice: 'No online voice service installed: a service is installed with its plugin.',
  },
  engineWhy: {
    notFound: '{name} (program not found)',
    pluginOff: '{name} (plugin off)',
    noAccount: '{name} (no account)',
    projectOff: '{name} (off for this project)',
    thirdParty: '{name} (third-party plugin: a private project exists)',
  },
  permissions: {
    title: 'Permissions',
    agentMode: 'Default mode of agents',
    agentModeDesc: 'The mode of the new agents of an account that sets none. Running agents and tickets keep theirs.',
    allowBypass: 'Allow Bypass mode',
    allowBypassDesc:
      'In Bypass mode, the harness waits for no permission: it reads, writes and runs commands without showing you anything, including what a booby-trapped content would make it do. Off, no agent goes into it and Claude Code is not given --allow-dangerously-skip-permissions. Keep it for a throwaway machine or container.',
    firstTitle: 'How should your agents ask?',
    firstBody: 'The permission mode of new agents. You can change it agent by agent, and in Settings › Agents.',
    recommended: 'Recommended',
    choose: 'Choose',
    first: {
      acceptEdits:
        'Edits in the agent’s folder go through without asking (they stay in its worktree, visible in its diff); every command asks for your approval. The most careful choice that lets a ticket move forward.',
      default: 'Every sensitive action asks for your approval, edits included: a ticket stops at every file.',
      plan: 'The agent analyzes and proposes a plan, without changing or running anything, until you approve it.',
      auto: 'A classifier approves what it deems safe, commands included, and asks only for the rest.',
    },
  },

  claude: {
    models: {
      label: 'Models',
      desc: 'Those of the providers connected to {engine}. Favorites (★) come first in the composer’s menu, then the others by provider.',
      search: 'Search a model',
      none: 'No model read yet: they are with the first agent of this harness.',
    },
    states: {
      absent: 'Not found',
      missing: '{id} (harness missing)',
      ready: 'Ready',
      notConnected: 'No account',
      tooOld: 'Too old',
      unsupported: 'Not supported',
    },
    allHarnesses: 'All harnesses',
    allHarnessesNote:
      'New agents’ model, effort and mode are set account by account, in Settings › Accounts and harnesses, where each account signs in.',
    remoteOnly: '{harness} only: the other harnesses have no remote control.',
    install: 'Installation',
    installDesc: 'Not found on this machine: install it with this command, then set its path here if it isn’t on the PATH.',
    installDescServer: 'Not found on {machine}: “Install” runs this command there, or run it yourself in a terminal of the server.',
    installRun: {
      button: 'Install',
      buttonLabel: 'Install {harness}',
      title: 'Install {harness} on {machine}?',
      runs: 'Escouade runs this command on {machine}, in the home folder of the account it runs as (never root):',
      fromEscouade: 'A command given by the plugin {plugin}, published by Escouade.',
      fromEscouadeNoId: 'A command given by its plugin, published by Escouade.',
      journal: 'The gesture is written in the installation journal of {machine}.',
      confirm: 'Install',
      running: 'Installing {harness}…',
      output: 'Output of the installation of {harness}',
      done: 'Installed. Escouade read the harness again.',
      doneFound: 'Installed: {harness} {version}, {path}.',
      doneNotFound:
        'The command ended without an error, but {harness} is still not found: its folder may not be on the PATH. Set its path, or restart Escouade.',
      failed: 'The installation failed (code {code}): see its output.',
      failedNoCode: 'The installation failed: {error}',
      thisComputer: 'this computer',
      theServer: 'the server',
    },
    executable: 'Executable',
    path: 'Executable path',
    pathHint: 'blank = detect automatically',
    pathFound: 'claude (found in PATH)',
    pathMissing: 'not found — enter the path to claude.exe',
    /** Under the path: where its `claude` is. */
    located: 'Found: {path}',
    locatedWsl: 'Found in WSL ({distro}): {path}',
    nat: 'WSL’s network is NAT: Escouade’s MCP server and the tracking of the Claude Code view can’t reach the app. Switch it to mirrored (networkingMode=mirrored under [wsl2] in %UserProfile%\\.wslconfig), then run wsl --shutdown.',
    notLocated:
      'Not found. Give the path to claude.exe, or to Claude Code installed in WSL: ~/.local/bin/claude, /home/<user>/…, or \\\\wsl.localhost\\<distribution>\\….',
    notLocatedHere: 'Not found. Give the path to claude.',
    notLocatedOther: 'Not found.',
    /** The version found of the saved path, alone: no word of the tested versions (ESC-159). */
    version: 'Version',
    versionUnknown: 'Unknown version: claude didn’t tell it.',
    versionNotConnected: 'No account signed in: sign in one of its accounts below, or add one.',
    processes: 'Processes',
    autoResume: 'Auto-resume after the usage limit',
    autoResumeDesc: '“continue” is sent once the quota has reset',
    idleStop: 'Stop idle agent processes after',
    idleStopHint: 'minutes, 0 = never',
    idleStopLabel: 'Stop idle agent processes after (minutes)',
    agentsMcp: 'Agents’ MCP servers',
    agentsMcpDesc:
      'Escouade only: Claude Code loads Escouade’s server alone (--strict-mcp-config), not those of your configuration, nor the project’s .mcp.json, nor your claude.ai account’s connectors. Each agent weighs less. The other harnesses keep their configuration. Applies at each agent’s next launch.',
    agentsMcpAll: 'All of mine',
    agentsMcpEscouade: 'Escouade only',
    midTurnDelay: 'Delay before sending during a turn',
    midTurnDelayDesc:
      'A message sent while an agent works waits this long: you can edit or cancel it until then. Cursor and OpenCode keep it until the end of the turn, whatever this setting.',
    midTurnDelayOff: 'Off',
    /** `{s}`: seconds. */
    midTurnDelaySecs: '{s} s',
    terminalView: 'New agents’ view',
    terminalViewDesc:
      'Escouade: Escouade’s conversation. Harness terminal: the harness’s own interface (Claude Code’s…), in a terminal. Each agent switches views from its header; ticket agents, and those of a harness with no terminal view, stay in Escouade’s view.',
    terminalViewEscouade: 'Escouade',
    terminalViewHarness: 'Harness terminal',
    /** Escouade's update of Claude Code (ESC-133). */
    selfUpdate: 'Update Claude Code automatically',
    selfUpdateDesc:
      'Escouade runs claude update when it starts, then every day, apart from its agents. The Claude Code processes it launches no longer update themselves: stopping them could cut an installation halfway.',
    selfUpdateStates: {
      waiting: 'Not run yet since Escouade started.',
      running: 'Updating…',
      upToDate: 'Up to date ({version}).',
      upToDateNoVersion: 'Up to date.',
      updated: 'Updated to {version} (from {from}).',
      failed: 'The update failed: {line}',
      off: 'Off: Claude Code is no longer updated, neither by Escouade nor by itself. Run claude update from time to time.',
      userOff: 'Turned off in Claude Code itself ({line}): Escouade doesn’t update it either.',
    },
    resumeAfterCrash: 'Resume agents cut off by an abrupt stop',
    resumeAfterCrashDesc:
      'After a crash, a power cut or a forced stop of Escouade, each agent that was working goes on by itself at launch, one at a time, and is told what was lost. Off, the notice offers “Resume”.',
    todoTools: 'Agents keep a task list',
    todoToolsDesc:
      'Gives agents Claude Code’s task list tool: if they keep a list, Escouade shows their progress in the “Plan” banner (the model does not have to use it). Applies to agents started afterwards.',
    attachments: 'Attachments',
    attachmentsNote:
      'Images, PDFs and text files within their limits go in the message. Any other file, or one too big for the message, is attached by its path: the agent reads it with its tools.',
    attachMax: 'Largest attached file',
    attachMaxHint: 'MB, 0 = no limit',
    attachMaxLabel: 'Largest attached file (MB)',
    attachWarn: 'Warn above',
    attachWarnHint: 'MB, 0 = never',
    attachWarnLabel: 'Warn for an attached file over (MB)',
    attachOrigin: 'Attach the original file',
    attachOriginDesc:
      'A file you drop is attached where it is, without a copy: the agent reads it at its location. When off, Escouade always keeps a copy. Tickets and the Claude Code view always copy.',
    attachBigText: 'Text over 256 KB',
    attachBigTextDesc: 'A text file too big for the message is attached by its path, or refused.',
    attachBigTextPath: 'Attached by its path',
    attachBigTextRefuse: 'Refused',
    attachKeep: 'Purge copies after',
    attachKeepHint: 'days, 0 = as long as their owner exists',
    attachKeepLabel: 'Purge copies after (days)',
    cost: 'Cost',
    costEstimated:
      'Estimated from the tokens and the public prices: {engine} does not tell what its turns cost. It is written “≈” everywhere.',
    costNoPdf: 'no attached PDF',
    costNoBackground: 'no background tasks',
    remoteTitle: 'Remote control',
    remoteAll: 'Remote control for all agents',
    remoteKeepMax: 'Processes kept at most',
    remoteKeepMaxDesc:
      'Processes of agents that are not active the remote control keeps running. Beyond, the least recently active stop: their remote session stays, and comes back with their next message.',
    remoteKeepMaxLabel: 'Processes kept at most by the remote control',
    remoteKeepMaxHint: 'processes',
    remoteAllDesc:
      'Every agent of every project, existing or new (ticket agents included), is reachable from claude.ai and the Claude app. Escouade starts the claude process of the active agents; a done or idle agent keeps its remote session, which it gets back with its next message. The session appears on claude.ai as “project · agent” (for a ticket agent, the name comes from the ticket). In Claude Code view, an interface that is already open only picks it up at its next launch. To set an agent apart: right-click, “Turn off remote control”.',
  },

  notifications: {
    notifyFor: 'Notify me about',
    noteMac: 'Off: no system notification or chime for this type; the tab, the card, and the Dock still flag the agent.',
    noteOther: 'Off: no system notification or chime for this type; the tab, the card, and the taskbar still flag the agent.',
    questions: 'Questions and permissions',
    done: 'Finished tasks',
    errors: 'Errors',
    tickets: 'Tickets (ready to review, blocked)',
    hosts: 'Pull requests and deployments',
    hostsNote:
      'Escouade tells these when it reads again what it follows: the PRs of the tickets in review, those of the agent shown, the project’s while their view or the overview is open. A type turned off says nothing more.',
    prCiFailed: 'CI failed',
    prChanges: 'Changes requested',
    prApproved: 'PR approved',
    prMerged: 'PR merged',
    prConflict: 'Conflict',
    prReview: 'Review requested',
    deployOk: 'Deployment to production succeeded',
    deployFailed: 'Deployment failed',
    channels: 'Channels',
    system: '{os} notifications when the app is not in the foreground',
    /** Its name in the register (« Avancé », the search). */
    systemName: 'System notifications',
    systemLabel: 'System notifications',
    sound: 'Sound',
    soundOn: 'Sound on',
    soundOnDesc: 'When an agent asks a question or a turn ends',
    soundTest: 'Test the sound',
    soundTestButton: 'Test the sound',
  },

  terminals: {
    paths: 'Paths',
    detected: 'Detected: {list}',
    none: 'none',
    auto: 'blank = auto',
    wsl: 'WSL distribution',
    wslHint: 'blank = default distribution',
  },

  network: {
    proxy: 'Proxy',
    proxyNote:
      'Claude Code processes, quota reads, integrations, and updates all go through the proxy. It applies to agents the next time their process (re)starts.',
    proxyUrl: 'HTTP(S) proxy',
    proxyUrlHint: 'e.g. http://user:password@proxy:3128',
    proxyUrlNone: 'none',
    proxyPasswordNote:
      'The address’s password is kept in the system keychain, never in the settings: the address shows without it. To change it, type the address with the new one.',
    neverDirect: 'Never go out without the proxy',
    neverDirectDesc:
      'On by default with a proxy. If the proxy doesn’t answer, an update or a download fails with its reason instead of going out directly.',
    neverDirectNoProxy: 'With no proxy set, there is nothing to enforce: every connection is direct.',
    exclusions: 'Exclusions',
    exclusionsHint: 'NO_PROXY, separated by commas',
    proxyTerminals: 'Also apply the proxy to the built-in terminals',
    offline: 'Offline mode',
    offlineDesc:
      'Escouade no longer contacts by itself the updates, the store, the revocation list or the statistics. What you ask for by a gesture (installing a plugin, showing an image) and the agents’ work do not change.',
    offlineImposed: 'Imposed by the policy of this device.',
    certificates: 'Certificates',
    certificatesNote:
      'Escouade trusts recognized certificates, those installed on this system and those of the authorities file. Agents get the file the next time their process starts.',
    extraCa: 'Extra certificate authorities',
    extraCaDesc:
      'With Zscaler or a corporate proxy: choose its root certificate (a .pem file). Escouade, its plugins and its agents trust it on top of the system’s store.',
    extraCaHint: 'path to a .pem file',
    extraCaChoose: 'Choose…',
    extraCaClear: 'Remove',
    extraCaTitle: 'Root certificate of the proxy',
    extraCaFilter: 'PEM certificates',
    extraCaCount: { one: '1 certificate read', other: '{count} certificates read' },
    insecureTls: 'Skip TLS certificate verification',
    insecureTlsDesc:
      'Only for the connections that go through the proxy above; with no proxy, it does nothing. An intercepted connection, tokens included, would no longer be detected: prefer the authorities file.',
    insecureBanner: 'TLS certificates not checked through the proxy {proxy}: an interception, tokens included, would go unnoticed.',
    insecureBannerNoProxy: '“Skip TLS certificate verification” is on, with no proxy: it does nothing.',
    insecureBannerAction: 'Choose the root certificate',
  },

  about: {
    updateTrouble: 'Update {version}',
    updateTroubleDesc: 'Download failed: {error}',
    updateFound: 'Escouade {version} available',
    updateDownloading: 'Downloading…',
    updateReady: 'Escouade {version} ready',
    updateReadyDesc: 'It installs when Escouade restarts.',
    updateFoundLive: 'Escouade {version} available: downloading…',
    updateReadyLive: 'Escouade {version} ready: restart to install it.',
    seeNotes: 'See what’s new',
    hideNotes: 'Hide what’s new',
    credits: 'Credits and licenses',
    creditsDesc: 'Piper, eSpeak NG, ONNX Runtime, whisper.cpp, tokensave, and the license and credit of each voice',
    creditsOpen: 'Open',
    enginesFound: 'Harnesses detected: {list}',
    noEngine: 'No harness found',
    checking: 'Checking…',
    check: 'Check for updates',
    noUpdate: 'No update available.',
    autoUpdate: 'Install updates automatically',
    autoUpdateDesc: 'Escouade restarts itself when no agent is working and everything is saved.',
    betaUpdates: 'Receive beta versions',
    betaUpdatesDesc:
      'Betas come before everyone else’s update and may have flaws. Unticked, Escouade stays on its beta until the stable version that follows it.',
    localData: 'Local data',
    telemetry: 'Usage statistics',
    telemetryDesc:
      'The features used, the version of Escouade and the system, under an id drawn at random: nothing that identifies you, nor your projects or your code.',
    telemetryMore: 'In detail',
    site: 'Website',
    siteDesc: 'escouade.dev: the documentation, what’s new and the roadmap',
    siteOpen: 'Open',
    siteOpenLabel: 'Open the website',
    discord: 'Discord',
    discordDesc: 'Ask a question, report a problem, follow what’s coming',
    discordJoin: 'Join',
    discordJoinLabel: 'Join the Discord server',
    support: 'Support Escouade',
    supportDesc: 'Escouade is free and open source: a coffee helps it move forward',
    supportOpen: 'Buy a coffee',
  },

  project: {
    pluginFields: 'Plugins’ profiles and settings for this project',
    pluginFieldsDesc: 'What the plugins on in this project ask you for it: a profile, a route, a channel.',
    identity: 'Identity',
    nameLabel: 'Project name',
    engine: 'Default harness',
    colorDesc: 'It tints the whole window while the project is open.',
    engineDesc: 'The one the project’s new agents and tickets run on, unless they choose another.',
    colorN: 'Color {n}',
    lettersLabel: 'Tile letters',
    lettersDesc: 'One to three letters or digits, or an emoji. Empty: the initials of the name.',
    logoLabel: 'Logo',
    logoDesc: 'PNG, JPEG, WebP, SVG or ICO, 1 MB at most. It takes the place of the letters; Escouade keeps a copy of it.',
    logoChoose: 'Choose an image…',
    logoRemove: 'Remove',
    /** « Libellé sous la tuile » (ESC-168). */
    labelLabel: 'Label under the tile',
    labelDesc: 'The project’s name, or a shorter text (12 characters at most). Widened, the rail shows it on the tile’s right, on or not.',
    labelText: 'Label text',
    logoTitle: 'Project logo',
    logoFilter: 'Images',
    tilePreview: 'Project tile',
    remoteTitle: 'Remote control',
    remote: 'Remote control for this project’s agents',
    remoteDesc:
      'Every agent of this project, existing or new (ticket agents included), is reachable from claude.ai and the Claude app. Escouade starts the claude process of the active agents; a done or idle agent keeps its remote session, which it gets back with its next message. The session appears on claude.ai as “project · agent” (for a ticket agent, the name comes from the ticket). In Claude Code view, an interface that is already open only picks it up at its next launch. To set an agent apart: right-click, “Turn off remote control”.',
    remoteGlobal: 'On for all projects in Settings › Agents',
    private: 'Private project',
    privateDesc:
      'The agents of the other projects do not see it through Escouade’s MCP server: not in the lists, nor by its name, its tickets or its agents. Its own agents see it alone. You, Claude outside Escouade and the app’s views see everything.',
    privateWindows:
      'On Windows, the agents of Escouade’s harnesses run behind a barrier of the system: Windows refuses the other projects’ folders to all their commands. Only what stays a guard (the files a harness keeps itself for every project) is an instruction a command can get around. To keep two clients apart, one Windows account per client is still one more separation: the clipboard, the network and the windows stay shared within one account.',
    privateWindowsGuard:
      'On Windows, an agent’s fence is an instruction given to its harness, not a partition of the system: a command can get around it. To keep two clients apart, one Windows account per client.',
    barrierOn:
      'On Windows, Escouade sets on the projects’ folders a deny rule for the other projects’ agents, and a low integrity label where its agents write.',
    barrierPosing: 'Setting the rule: {done} of {total} items',
    barrierPosingStart: 'Setting the rule…',
    barrierPosed: 'Rule set.',
    barrierRefused: 'The barrier doesn’t hold for this project. {why}',
    privateThirdParty:
      'A harness from a third-party plugin can’t guarantee the fence of a private project: while one exists on this machine, it isn’t launched in any project, and an agent on one stops.',
    fenceTitle: 'Its files',
    fenceDesc:
      'The agents of the other projects neither read nor write its folder, its worktrees, its data in Escouade’s folder or its harness sessions. Its own read none of these for the other projects, nor the rest of Escouade’s folder. A guard is a rule of the harness, which a command can get around; a barrier holds for all its commands.',
    fenceKind: { guard: 'Guard', barrier: 'Barrier', refused: 'Not started' },
    fenceBarrier:
      'On Windows, it runs behind the system’s barrier, with all it starts: Windows refuses these paths to all its commands, and it writes only in the agent’s folder, its temporary folder and its account’s folder.',
    fenceLeft: {
      claude:
        'Still a guard: what Claude Code keeps itself for every project in its account’s folder (.claude.json, history.jsonl, file-history, todos…), refused to its tools only.',
      codex:
        'Left open on an account shared with other projects: its sessions and its history (sessions, history.jsonl, its databases), as under the barrier Codex runs without its own sandbox. An account reserved to this project keeps them apart.',
      opencode:
        'Still a guard: what OpenCode keeps itself for every project (storage, log, snapshot, its databases), refused to its tools only.',
      perAgent: 'Its configuration folder is the agent’s own: nothing shared by the projects stays there, but its sign-in and its quota.',
    },
    fenceCopilotWindows:
      'On Windows, while a private project exists, Copilot CLI isn’t started in any project: behind the barrier, Windows refuses its network (its TLS). Choose another Escouade harness.',
    fenceBarrierNote:
      'The barrier closes neither the clipboard, nor the network, nor the windows of the same Windows account. In the Security tab of a project folder, the denied “Unknown account (S-1-9-…)” entry is its own. An agent already running takes this setting before its next turn (its process starts again behind the barrier, its conversation stays); a terminal view, at its next launch.',
    fenceClaudeWsl: 'Claude Code (WSL)',
    fenceHow: {
      claude:
        'Refused to its file tools and to the commands it recognizes (cat, sed…), not to a script that opens a file itself. With its sandbox turned on (macOS, Linux), all its commands are refused too; in WSL, Escouade turns it on itself.',
      claudeWindows:
        'On Windows: refused to its file tools and to the commands it recognizes (cat, sed…), not to a script that opens a file itself. Escouade doesn’t turn its sandbox on there.',
      claudeWsl:
        'Escouade turns its sandbox on for a fenced agent: all its commands are refused these paths, with no fallback outside the sandbox, and the interop to cmd.exe and powershell.exe is closed. For its commands, it also cuts the network outside the allowed domains, Unix sockets (Docker, ssh-agent), a server it starts (reachable from the sandbox alone) and writing outside the agent’s folder and its repository’s .git. Escouade’s MCP server stays reachable, in WSL’s mirrored networking. It needs bubblewrap and socat in the distribution: without them, Claude Code doesn’t start.',
      codex: 'Its sandbox refuses them to all its commands, except in Bypass mode, which has none.',
      opencode: 'Refused to its tools and to the commands that name them. It has no sandbox.',
      copilot:
        'Escouade refuses what it asks about these paths right away. Nothing is guaranteed in Bypass mode, nor in the Copilot CLI view, where its requests don’t go through Escouade.',
      cursor:
        'Escouade refuses right away its commands that name these paths, and what it submits about them, even in Bypass mode. Its reads and writes ask nothing, even outside the agent’s folder: Cursor doesn’t pass them through Escouade, which therefore can’t guard them.',
      vibe: 'Refused to its read and write tools by the agent’s config, and Escouade refuses right away what it asks about them. In Bypass mode, Vibe stays in its ask agent so that these refusals hold. A command of its list (cat, ls…) that reads them without asking isn’t guarded.',
      agy: 'Refused to read (and so to write) by the agent’s rules, which its Bypass mode doesn’t lift, and Escouade refuses right away what it asks about them. Its commands that would read them aren’t guarded.',
      gemini:
        'Refused to its file tools and to its commands that name them by the agent’s rules (--policy), which its Bypass mode (yolo) doesn’t lift, and Escouade refuses right away what it asks about them. A script that opens a file itself isn’t guarded; not yet tried with an account.',
    },
    fenceNote:
      'A barrier for every harness would take a system account per project: Escouade doesn’t offer it, as the harnesses and their accounts wouldn’t follow. An agent already running takes this setting before its next turn (its process starts again, its conversation stays); a terminal view, at its next launch.',
    repairBarrier: 'Repair the barrier',
    repairBarrierDesc:
      'A file moved into a refused folder from the same drive keeps its former rights, without the barrier’s rule. Escouade sets it again on the top of each folder when an agent starts; this sets it again on every refused folder, whole.',
    repairBarrierRunning: '{done} of {total} · {path}',
    repairBarrierDone: '{paths} refused folders gone through, {objects} files and folders.',
    repairBarrierFailed: 'Not repaired: {list}',
    takeOwnership: 'Take ownership',
    takeOwnershipTitle: 'Take ownership of this folder?',
    takeOwnershipBody:
      'Escouade will make your account the owner of {path}, instead of the Administrators group. Only the owner changes: the folder’s access rights and what it holds stay as they are.',
    takeOwnershipDone: '{path} is your account’s: the barrier will hold there at an agent’s next launch.',
    worktreePerAgent: 'One worktree per agent',
    worktreePerAgentDesc: 'Keeps each new agent’s changes in its own branch.',
    worktreeAtFirstMessage: 'Create the worktree at the first message, under the agent’s name',
    worktreeAtFirstMessageDesc:
      'The first message names the agent, then its branch and its folder take that name before the setup. Off, the worktree is created at once, as agent-N.',
    worktreeBase: 'Starting branch of new worktrees',
    worktreeBaseDesc:
      'A new agent’s worktree starts from this branch, which is also its base: “Integrate”, its merge and its PR go to it. “New agent” can choose another one for an agent.',
    worktreeBases: {
      head: 'Current branch of the folder',
      target: 'Board’s target branch',
      branch: 'A branch…',
    },
    worktreeBaseBranch: '{branch}',
    worktreeBaseChoose: 'Starting branch: {branch}. Choose another branch',
    worktreeBaseHeadAt: 'They start from the branch the project’s folder is on when they are created.',
    worktreeBaseTargetAt: 'They start from {branch}, brought up to date from the remote when it is only behind.',
    worktreeBaseBranchAt:
      'They start from {branch}, brought up to date from the remote when it is only behind. A remote branch alone goes through the local branch made to track it; a branch that is gone makes them start from the folder’s branch, as the agent says.',
    worktreeDir: 'Worktrees folder',
    worktreeDirDesc:
      'Relative to the project’s folder (../app-worktrees, .worktrees), to your home folder (~/worktrees/app), or full. Empty: .claude/worktrees, as claude --worktree does. Worktrees made already stay where they are; out of the project, the Claude Code view first asks you to trust each of them.',
    worktreeDirAt: 'The next one: {path}',
    worktreeDirItself: 'This is the project’s own folder.',
    worktreeDirContains: 'This folder holds the project’s: pick one beside it (../app-worktrees) or in it (.worktrees).',
    worktreeDirGit: 'This folder is in a .git folder.',
    worktreeDirPartial: 'Write a path relative to the project’s folder, or a full one (C:\\…).',
    agentPrefix: 'Agents’ branch prefix',
    agentPrefixDesc: 'A new agent’s branch: {prefix}<name>. Empty: its name alone.',
    ticketPrefix: 'Tickets’ branch prefix',
    ticketPrefixDesc: 'A ticket’s branch, the one its PR comes from: {prefix}<key>. Empty: its key alone.',
    prefixInvalid:
      'No branch name starts like this: no spaces, “..”, “~”, “^”, “:”, “?”, “*”, “[”, “\\” or “{at}”, no “-” or “/” at the start, no “//”, no part starting with “.” or ending with “.lock”.',
    nextName: '<name>',
    copy: 'Files copied into worktrees',
    copyDesc: 'Only files git ignores, never committed. One pattern per line: .env* at the root, **/.env* everywhere.',
    commit: 'Commit',
    commitDesc: 'Direct: Escouade suggests a message, you review it, and you commit yourself.',
    pagesOpen: 'Open the launches’ pages',
    pagesOpenDesc:
      'When “▶ Test” or a launch command is ready, the page opens by itself. In Escouade, it’s its row of the “Browsers” section, apart: neither Escouade’s commands nor your cookies.',
    agentPagesGroup: 'Agents’ pages',
    customPage: 'Page of your own',
    customPageDesc:
      'An .html document your agents fill with their data (show_page, custom template). It is copied and shown in the same shelter as their pages: no network, no access to Escouade or your files. Kept on this machine, it comes before the one of .escouade.yml.',
    customPagePlaceholder: 'design/my-review.html',
    customPagePick: 'Choose a file…',
    customPagePickTitle: 'Page of your own',
    customPageFilter: 'HTML document',
    customPageClear: 'Remove',
    customPageNone: 'No page of your own: an agent asking for it is told to take review, diagram, compare or html.',
    customPageRepo: 'Proposed by the repository (.escouade.yml): {path}',
    customPageWaiting: 'Proposed by the repository (.escouade.yml): {path}, waiting for your trust (.escouade.yml, above).',
    customPageAhead: 'This machine’s setting: it comes before the page .escouade.yml proposes ({path}).',
    customPageNotHtml: 'A page of your own is an .html document.',
    pagesOpens: {
      agent: 'In Escouade',
      system: 'In the system browser',
    },
    commitModes: {
      agent: 'Written by the agent',
      direct: 'Direct, with a suggested message',
    },
    worktrees: 'Worktrees',
    worktreesNote:
      'Available variables: ESCOUADE_PROJECT_DIR (the project), ESCOUADE_WORKTREE_DIR, ESCOUADE_BRANCH, and the ports reserved for a ticket (ESCOUADE_PORT_BASE, ESCOUADE_PORT_END). A failure is reported in the agent’s conversation.',
    fill: 'Fill in automatically',
    fillButton: '✦ Fill in automatically',
    fillAuto: 'Fill in automatically',
    filling: 'Claude is reading the project…',
    fillWorktreesDesc:
      'Claude reads the project (manifests, lockfiles, README…) without changing anything and suggests the commands. Review them before replacing yours.',
    fillLaunchDesc:
      'Claude reads the project (manifests, scripts, docker-compose, README…) without changing anything and suggests the commands to run. Review them before replacing yours.',
    proposedWorktrees: 'Suggested worktree commands',
    proposedWorktreesNote:
      'Claude’s suggestion: read each command in full. They replace both lists and, once taken, run on their own: the setup when each new worktree opens, the teardown before it is removed.',
    proposedLaunch: 'Suggested launch commands',
    proposedLaunchNote: 'Claude’s suggestion: read each command in full. They replace the ones in the list.',
    ignore: 'Ignore',
    replace: 'Replace the commands',
    noCommands: 'No commands.',
    worktreeRoot: 'the worktree root',
    projectFolder: 'the project folder',
    setupTitle: 'When a worktree opens',
    setupDesc: 'In order, before its agent’s first message: dependencies, generated code… Messages wait for them to finish.',
    teardownTitle: 'Before a worktree is removed',
    teardownDesc: 'What the setup created outside the worktree (database, containers…); often nothing.',
    leftovers: 'Leftover worktrees',
    leftoversDesc:
      'Deletes those of archived agents, after their teardown commands, except those holding uncommitted changes or commits neither merged nor pushed.',
    leftoversButton: 'Clean up',
    leftoversRunning: 'Cleaning up…',
    leftoversNone: 'No worktree to delete.',
    leftoversRemoved: { one: '1 worktree deleted.', other: '{count} worktrees deleted.' },
    leftoversKept: { one: '1 kept:', other: '{count} kept:' },
    launch: 'Launch',
    launchNote: 'Each command runs in its own terminal, read-only. Start them from the “Launch” section of the sidebar.',
    commandN: 'Command {n}',
    namePlaceholder: 'e.g. Front',
    commandPlaceholder: 'e.g. npm run dev',
    subfolderHint: '(blank = project folder)',
    /** “Open on launch” of a launch command (ESC-560). `{example}`: an address that follows a worktree's ports. */
    openOnLaunch: 'Open on launch',
    openUrl: 'Address to open',
    openUrlPlaceholder: 'http://localhost:3000',
    openUrlHint:
      'Opened as soon as it answers, as “▶ Test” does; nothing opens if the command stops first. In an agent’s worktree, the command gets its ports: {example} follows its ESCOUADE_PORT_BASE (ESCOUADE_PORT_END too), 3000 in the project.',
    openIn: 'Where to open it',
    openIns: { page: 'Launch page', browser: 'Browser' },
    subfolderPlaceholder: 'e.g. apps/web',
    noCommandsYet: 'No commands yet.',
    close: 'Close the project',
    closeDesc:
      'The project leaves the app: its agents, terminals and launches stop. Its history (conversations, tickets, settings) is kept: adding this folder again brings it back. The files and worktrees on disk are not touched.',
    closeButton: 'Close the project…',
  },

  newProjects: {
    title: 'New projects',
    private: 'New projects are private',
    privateDesc: 'Each project added is private from the start. Existing ones keep their setting.',
  },

  closed: {
    title: 'Closed projects',
    note: 'Their history is kept: adding a project in their folder brings it back.',
    detail: '{size} · last activity on {date}',
    erase: 'Erase history…',
    eraseTitle: 'Erase the history of “{name}”?',
    eraseBody: 'Its conversations, tickets, and settings are erased for good. The files and worktrees on disk are not touched.',
    eraseConfirm: 'Erase history',
    reopen: 'Reopen',
    unreadable: 'Unreadable history',
    eraseFile: 'Erase',
    eraseFileTitle: 'Erase the file “{file}”?',
    eraseFileBody:
      'This file, which the app cannot read, is erased for good. The other histories, and the files and worktrees on disk, are not touched.',
    eraseFileConfirm: 'Erase the file',
  },

  steps: {
    upKeys: '{alt}↑',
    downKeys: '{alt}↓',
    altMac: '⌥',
    setup: {
      group: 'Setup command {n}',
      add: 'Add a setup command',
    },
    teardown: {
      group: 'Teardown command {n}',
      add: 'Add a teardown command',
    },
    commandPlaceholder: 'e.g. npm ci',
    subfolderTitle: 'Worktree subfolder (blank: its root)',
    subfolderPlaceholder: 'subfolder',
    up: 'Move up ({keys})',
    upN: 'Move command {n} up',
    down: 'Move down ({keys})',
    downN: 'Move command {n} down',
    deleteN: 'Delete command {n}',
  },
  shared: {
    title: 'Shared settings',
    /** Under the title: the file they are in. */
    file: '.escouade.yml',
    none: 'This repository has no .escouade.yml. Export this project’s settings to share them with your team: the file is committed with the code.',
    read: {
      one: 'Settings read from .escouade.yml (version {version}): {count} setting defined by the file.',
      other: 'Settings read from .escouade.yml (version {version}): {count} settings defined by the file.',
    },
    error: '.escouade.yml can’t be read, nothing of it applies: {text}',
    warningAt: 'Line {line}: {text}',
    warningsTitle: 'To check in the file',
    pendingTitle: 'Commands waiting for your approval',
    pendingDesc:
      'These commands come from .escouade.yml. Escouade won’t run them until you trust them: read them in full. If the file changes them, you’ll be asked again.',
    trust: 'Trust these commands',
    trusted: 'Commands approved: they apply to the project.',
    keys: {
      setup: 'Worktree setup',
      teardown: 'Worktree teardown',
      launch: 'Launch',
      test: 'Test command',
      page: 'Page of your own (agents’ pages)',
    },
    export: 'Export to .escouade.yml',
    exportDesc:
      'Writes this project’s shareable settings into the file, at the root of the repository (comments and unknown keys kept). Nothing personal: no name, color, account, remote control or private project.',
    exported: '.escouade.yml written. Commit it to share it.',
    fromFile: 'Defined by .escouade.yml',
    fromFilePending: 'Defined by .escouade.yml, waiting for your approval',
    local: 'Local setting of this machine: it goes before .escouade.yml.',
    writeKey: 'Write into .escouade.yml',
    useFile: 'Use the file’s value',
    written: 'Written into .escouade.yml.',
    banner: 'The commands of .escouade.yml wait for your approval: they don’t run yet.',
    bannerButton: 'Read them',
  },
  /** A setting imposed by the policies of this device or by a team (TS-11): greyed, with who imposes it. */
  locks: {
    byDevice: 'Imposed by this device’s policy',
    byTeam: 'Imposed by the team {team}',
    deniedDevice: 'not allowed by this device’s policy',
    deniedTeam: 'not allowed by the team {team}',
    byBreaker: 'Taken out by the circuit breaker of {by} (team {team}): {reason}',
    deniedBreaker: 'taken out by the circuit breaker of {by} (team {team})',
    byWithdrawn: 'Withdrawn by the revocation list of the team {team}: {reason}',
    deniedWithdrawn: 'withdrawn by the revocation list of the team {team}',
    warnings: 'Policies of this device',
    warningsDesc: 'What the IT department set and Escouade could not apply.',
  },
  extensions: {
    title: 'Editor’s allowed extensions',
    titleDesc:
      'As VS Code’s extensions.allowed: a JSON object whose keys are * (all), a publisher of Open VSX or an extension (publisher.name), and whose values are true, false, stable or the list of the versions allowed. Empty: all. A project’s .escouade.yml, the team and the managed device add their own list: an extension must be allowed by each.',
    placeholder: 'For example: {example}',
    invalid: 'This is not a JSON object: {error}',
    saved: 'List taken into account.',
  },
  // « Serveurs de langage » (Général › Avancé, ESC-446): what the editor starts to read the code.
  lsp: {
    title: 'Language servers',
    titleDesc:
      'What the editor starts to understand the code, one per language, found on this computer. Nothing is downloaded. A project’s .escouade.yml can set them.',
    on: 'On',
    path: 'Path',
    pathPlaceholder: 'found automatically',
    args: 'Arguments',
    argsPlaceholder: 'the catalog’s',
    /** Where it was found: « Found: /usr/bin/rust-analyzer (PATH) ». */
    found: 'Found: {program} ({origin})',
    origin: {
      manual: 'set by hand',
      projectFile: 'the project’s .escouade.yml',
      nodeModules: 'the project’s node_modules',
      path: 'PATH',
      standard: 'its tool’s location',
    },
    absent: 'Not found. To install it: {install}',
    manualMissing: 'The path set leads to no program: {path}',
    fileMissing: 'The path of .escouade.yml leads to no program of the repository: {path}',
    byProject: 'Turned on or off by the project’s .escouade.yml.',
    needsTrust:
      'This server comes from the project: it only starts once you trust the project, as a cloned repository can hold a fake server.',
    trust: 'Trust the project',
    untrust: 'Stop trusting it',
    trusted: 'You trust this project with its servers.',
    /** A server that runs code of the project (`what`: `runs.<id>`), even installed on the computer. */
    runsProjectCode: 'This server runs code of the project ({what}): it only starts in a project once you trust the project.',
    runs: {
      rust: 'build.rs, macros',
      typescript: 'the tsserver of the project’s node_modules',
      go: 'the toolchain of its go.mod, cgo',
    },
    running: 'Running',
    state: {
      starting: 'Starting',
      running: 'Running',
      restarting: 'Restarting in {s} s',
      failed: 'Stopped after too many crashes',
      stopped: 'Stopped',
    },
    log: 'Log',
    closeLog: 'Close the log',
    noLog: 'Nothing in the log.',
    restart: 'Restart',
  },
});

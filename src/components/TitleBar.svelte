<script lang="ts">
  import { paneDrag } from '../lib/pane-drag.svelte';
  import { dictation } from '../lib/dictation.svelte';
  import { t } from '../lib/i18n';
  import { deltaDetail } from '../lib/repos';
  import { menu } from '../lib/menu.svelte';
  import { IS_MAC, keyLabel } from '../lib/platform';
  import { projectMenu } from '../lib/project-rail';
  import { app } from '../lib/state.svelte';
  import { overseer } from '../lib/overseer.svelte';
  import { tip } from '../lib/tip';
  import Icon from './Icon.svelte';
  import PrivateMark from './PrivateMark.svelte';
  import TitleMachine from './servers/TitleMachine.svelte';
  import { knowsServers, openConnect, servers } from '../lib/servers.svelte';
  import { spacesShown, spacesState } from '../lib/spaces.svelte';
  import { windowSpace } from '../lib/transport';
  import { poste } from '../lib/poste';
  import { shareTeams } from '../lib/team-share.svelte';
  import { teams } from '../lib/teams.svelte';
  import ShareButton from './team/ShareButton.svelte';

  // The title bar of the 2.0 design (ESC-158), with no tabs: over the projects' rail, the logo (Windows, Linux) or the
  // room of macOS's traffic lights; over the agents' sidebar, the active project's name and its menu; the search in the
  // middle; the editor and the window's buttons on the right. The projects themselves are on the rail (ProjectRail).

  // Escouade's window (none in a browser, BC-2: it keeps its own, and its buttons are not offered).
  const win = poste().hasWindow ? poste().window() : null;
  let maximized = $state(false);
  let nameButton = $state<HTMLButtonElement>();
  /** Its menu is the one open. */
  let menuOpen = $state(false);
  $effect(() => {
    if (!menu.open) menuOpen = false;
  });

  $effect(() => {
    if (!win) return;
    win.isMaximized().then((m) => (maximized = m));
    const un = win.onResized(() => win.isMaximized().then((m) => (maximized = m)));
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  });

  /** The first start: the logo and the window's buttons alone (choice 49). */
  const first = $derived(app.projects.length === 0);
  // The project on screen (none behind « Vue d'ensemble » or the statistics).
  const activeProject = $derived(app.ui.view === 'project' ? (app.projects.find((p) => p.id === app.ui.activeProject) ?? null) : null);
  const changes = $derived(activeProject ? (app.git[activeProject.id]?.total ?? 0) : 0);
  /** « Partager » (TU-4) is in the bar: a project open, and a team on this device. At 1024 px the buttons after it
   *  lose their labels to make room for it (the editor's first, as on the maquette). */
  const sharing = $derived(!!activeProject && !first && shareTeams(teams.list).length > 0);
  /** A shortcut as the bar writes it: « Ctrl K ». */
  const kbd = (s: string) => keyLabel(s).split('+').join(' ');

  // The machine (ESC-537, then ESC-732: direction A of docs/SERVER-UX.md § 4 to 6): once this computer knows a server,
  // the space before the project, and the button of the switcher (TitleMachine). This computer alone: nothing more in
  // the bar, the logo's menu has « Se connecter à un serveur ».
  const machineShown = $derived(knowsServers());
  const logoMenu = $derived(!machineShown && !windowSpace && !first);
  // « Partout » (ESC-539, kept by ESC-732): no machine in particular, each row says its own.
  const everywhere = $derived(app.ui.view === 'overview' && spacesShown() && spacesState.filter === 'all');

  function openLogoMenu(anchor: HTMLElement) {
    const device = servers.view?.thisDevice?.split(' · ')[0];
    menu.showAt(anchor, [
      { label: t('servers.thisComputer'), icon: 'monitor', detail: device || undefined, checked: true, disabled: true },
      { label: '', separator: true },
      { label: t('spaces.logo.connect'), icon: 'server', onClick: () => openConnect() },
      { label: t('spaces.logo.settings'), icon: 'sliders', hint: keyLabel('Ctrl+,'), onClick: () => (app.modal = { kind: 'settings' }) },
      { label: t('spaces.logo.about'), icon: 'info', onClick: () => (app.modal = { kind: 'settings', page: 'about' }) },
    ]);
  }

  function openMenu() {
    if (!activeProject || !nameButton) return;
    menu.showAt(nameButton, projectMenu(activeProject));
    menuOpen = true;
  }
</script>

<header class="bar" class:mac={IS_MAC} class:sharing data-tauri-drag-region>
  <div class="left" data-tauri-drag-region>
    <!-- macOS draws its own buttons (traffic lights) in this corner. -->
    <div class="corner" data-tauri-drag-region>
      {#if !IS_MAC && logoMenu}
        <!-- This computer alone (direction A, ESC-732): the logo is where « Se connecter à un serveur » is found, without
             a pixel more in the bar. -->
        <button
          class="logo-btn"
          aria-haspopup="menu"
          aria-label={t('spaces.logo.label')}
          onclick={(e) => openLogoMenu(e.currentTarget)}
          data-testid="logo-menu"
        >
          <img class="mark" src="/logo.svg" alt="Escouade" draggable="false" />
        </button>
      {:else if !IS_MAC}<img class="mark" src="/logo.svg" alt="Escouade" draggable="false" />{/if}
    </div>
    {#if everywhere}
      <TitleMachine everywhere />
      <span class="slash" aria-hidden="true">/</span><b class="view">{t('common.overview')}</b>
    {:else if machineShown}
      <TitleMachine />
      {#if activeProject && !first}<span class="slash" aria-hidden="true">/</span>{/if}
    {/if}
    {#if activeProject && !first}
      <button
        class="proj"
        bind:this={nameButton}
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        aria-label={t('nav.titleBar.projectMenu', { name: activeProject.name })}
        onclick={openMenu}
        oncontextmenu={(e) => menu.show(e, projectMenu(activeProject))}
      >
        <span class="sw" aria-hidden="true"></span>
        <span class="name">{activeProject.name}</span>
        {#if activeProject.private}<PrivateMark />{/if}
        {#if changes > 0}<span
            class="delta"
            use:tip={app.git[activeProject.id]?.repos?.length ? deltaDetail(app.git[activeProject.id]) : t('nav.titleBar.delta')}
          >
            Δ {changes}
          </span>{/if}
        <span class="chev"><Icon name="down" size={14} /></span>
      </button>
    {/if}
  </div>
  {#if !first}
    <button
      class="search"
      aria-label={t('nav.titleBar.searchLabel', { key: keyLabel('Ctrl+K') })}
      onclick={() => (app.modal = { kind: 'convSearch' })}
    >
      <Icon name="search" size={14} />
      <span class="what">{t('nav.titleBar.search')}</span>
      <kbd>{kbd('Ctrl+K')}</kbd>
    </button>
  {:else}
    <span data-tauri-drag-region></span>
  {/if}
  <div class="right" data-tauri-drag-region>
    {#if app.settings.overseer?.enabled && app.feature('overseer') && !first}
      <!-- The Overseer's discussion (ESC-462): its screen comes with OV-2. -->
      <button
        class="btn-bar"
        class:on={overseer.open}
        aria-pressed={overseer.open}
        aria-label={t('overseer.panel.openTitle')}
        use:tip={t('overseer.panel.openTitle')}
        onclick={() => (overseer.open = !overseer.open)}
        data-overseer-button
      >
        <Icon name="sparkle" />
        <span class="lbl">{t('overseer.panel.open')}</span>
      </button>
    {/if}
    {#if activeProject && !first}
      <!-- « Partager » (TU-4): the project's state with the team, and its bubble. -->
      <ShareButton project={activeProject} />
      <!-- « Workspace » and « Éditeur », two buttons of their own like the Overseer's: each opens its view of the
           project, or closes it when it is on screen. The editor's only when its feature is on (F-1). -->
      <button
        class="btn-bar"
        class:on={app.workspaceOn}
        aria-pressed={app.workspaceOn}
        aria-label={t('nav.titleBar.openWorkspace')}
        use:tip={t('nav.titleBar.openWorkspaceTitle')}
        onclick={() => (app.workspaceOn ? app.closeWorkspace(activeProject.id) : app.openWorkspace(activeProject.id))}
        data-workspace-button
      >
        <Icon name="diagram" />
        <span class="lbl">{t('workspace.open')}</span>
      </button>
      {#if app.feature('editor')}
        <button
          class="btn-bar"
          class:on={app.editorOn}
          data-discover="editor"
          aria-pressed={app.editorOn}
          aria-label={t('nav.titleBar.openEditor')}
          use:tip={t('nav.titleBar.openEditorTitle')}
          onclick={() =>
            app.editorOn ? app.closeEditor(activeProject.id) : app.openEditor({ projectId: activeProject.id, source: 'project' })}
          onpointerdown={(e) => paneDrag.press(e, { kind: 'editor' }, t('common.editor'))}
        >
          <Icon name="code" />
          <span class="lbl">{t('common.editor')}</span>
        </button>
      {/if}
    {/if}
    {#if !IS_MAC && win}
      <div class="controls">
        <button class="ctl" use:tip={t('nav.titleBar.minimize')} aria-label={t('nav.titleBar.minimize')} onclick={() => win.minimize()}>
          <Icon name="min" size={14} />
        </button>
        <button
          class="ctl"
          use:tip={maximized ? t('nav.titleBar.restore') : t('nav.titleBar.maximize')}
          aria-label={t('nav.titleBar.maximize')}
          onclick={() => win.toggleMaximize()}
        >
          <Icon name={maximized ? 'restore' : 'max'} size={14} />
        </button>
        <button
          class="ctl close"
          use:tip={t('nav.titleBar.closeWindow')}
          aria-label={t('common.close')}
          onclick={() => {
            // Closed to the tray: no one sees a dictation under way any more.
            dictation.cancel();
            // A space's own window (ESC-539) closes; the main one goes to the tray.
            void (windowSpace ? win.close() : win.hide());
          }}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    {/if}
  </div>
</header>

<style>
  .bar {
    grid-column: 1 / -1;
    grid-row: 1;
    height: 44px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    user-select: none;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    align-self: stretch;
  }
  .right {
    grid-column: 3;
    justify-content: flex-end;
  }
  /* Windows and Linux: the logo over the rail. macOS: the room of its three buttons. */
  .corner {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--rail);
    align-self: stretch;
    container: corner / inline-size;
  }
  /* The rail widened to a list (ESC-168): the logo stays over its tiles. */
  @container corner (min-width: 160px) {
    .mark {
      justify-self: start;
      margin-left: 15px;
    }
  }
  .bar.mac .corner {
    width: var(--mac-corner);
  }
  .bar.mac .right {
    padding-right: 8px;
  }
  .mark {
    width: 22px;
    height: 22px;
    display: block;
    pointer-events: none;
  }
  /* This computer alone: the logo opens its menu (« Se connecter à un serveur »), the same 22 px mark in a 30 px hit. */
  .logo-btn {
    display: grid;
    place-items: center;
    width: var(--control-h-md);
    height: var(--control-h-md);
    padding: 0;
    border: none;
    border-radius: 8px;
    background: transparent;
    cursor: pointer;
    transition: background-color 0.15s;
  }
  .logo-btn:hover,
  .logo-btn:focus-visible {
    background: var(--hover);
  }
  .logo-btn:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 0;
  }
  @container corner (min-width: 160px) {
    .logo-btn {
      justify-self: start;
      margin-left: 11px;
    }
    .logo-btn .mark {
      margin-left: 0;
    }
  }
  .view {
    font-size: 13px;
    font-weight: 620;
    white-space: nowrap;
  }
  .slash {
    color: var(--dim);
    margin: 0 2px;
  }
  /* The active project, over its sidebar: its name, its changes, the same menu as its tile. */
  .proj {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 30px;
    margin-left: 2px;
    padding: 0 8px 0 9px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font: 600 13px/1 var(--font);
    letter-spacing: -0.005em;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color 0.15s;
  }
  .proj:hover,
  .proj[aria-expanded='true'] {
    background: var(--hover);
  }
  .sw {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2.5px;
    background: var(--p);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .delta {
    color: var(--dim);
    font-size: 11.5px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .chev {
    display: inline-flex;
    color: var(--muted);
  }
  .search {
    grid-column: 2;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    width: min(340px, 33vw);
    height: 30px;
    padding: 0 6px 0 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.025);
    color: var(--muted);
    font: 400 13px/1 var(--font);
    cursor: pointer;
    transition: border-color 0.15s;
  }
  .search:hover {
    border-color: var(--line-2);
  }
  .what {
    flex: 1;
    text-align: left;
  }
  .btn-bar {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    --control-h: var(--control-h-sm);
    --control-pad: var(--control-pad-sm);
    padding: 0 9px;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    font-family: var(--font);
    font-size: var(--control-fs);
    font-weight: var(--control-fw);
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .btn-bar:hover {
    background: var(--hover);
    color: var(--text);
  }
  /* « Partager » in the bar (TU-4): up to 1180 px the buttons after it keep their icon alone (their name stays their
     label and their tooltip), as the editor on the maquette at 1024. */
  @media (max-width: 1180px) {
    .bar.sharing .btn-bar {
      padding: 0 7px;
    }
    .bar.sharing .btn-bar .lbl {
      display: none;
    }
  }
  .controls {
    display: flex;
    align-self: stretch;
    margin-left: 6px;
  }
  .ctl {
    width: 46px;
    display: grid;
    place-items: center;
    border: none;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .ctl :global(.icon) {
    stroke-width: 1.1;
  }
  .ctl:hover {
    background: var(--hover);
    color: var(--text);
  }
  .ctl.close:hover {
    background: var(--win-close);
    color: var(--on-win-close);
  }
</style>

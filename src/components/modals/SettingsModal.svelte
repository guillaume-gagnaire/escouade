<script lang="ts">
  import ServersPage from '../settings/ServersPage.svelte';
  import { adding, creating, installing, joining, managing, openConnect, openInstall } from '../../lib/servers.svelte';
  import DevicesPage from '../settings/DevicesPage.svelte';
  import BrowserForget from '../browser/BrowserForget.svelte';
  import BrowserMissing from '../browser/BrowserMissing.svelte';
  import { poste } from '../../lib/poste';
  import PhonePage from '../settings/PhonePage.svelte';
  import NetworkPage from '../settings/NetworkPage.svelte';
  import SshKeysPage from '../settings/SshKeysPage.svelte';
  import ProjectNetworkPage from '../settings/ProjectNetworkPage.svelte';
  import { onDestroy, tick, untrack } from 'svelte';
  import { trapFocus } from '../../lib/focus';
  import { t } from '../../lib/i18n';
  import { tileText } from '../../lib/project-rail';
  import { pageInfo, SAVE_PAUSE_MS, settingsForm, type RowInfo, type SettingsPage } from '../../lib/settings.svelte';
  import { pageOfPartShown } from '../../lib/settings-pages';
  import { rowElement } from '../../lib/settings-search';
  import { app } from '../../lib/state.svelte';
  import { teams } from '../../lib/teams.svelte';
  import { applyTheme } from '../../lib/theme';
  import AboutPage from '../settings/AboutPage.svelte';
  import AccountsTab from '../settings/AccountsTab.svelte';
  import AdvancedPage from '../settings/AdvancedPage.svelte';
  import AgentsPage from '../settings/AgentsPage.svelte';
  import BoardTab from '../settings/BoardTab.svelte';
  import ClosedProjects from '../settings/ClosedProjects.svelte';
  import GitPage from '../settings/GitPage.svelte';
  import FeaturesPage from '../settings/FeaturesPage.svelte';
  import GeneralPage from '../settings/GeneralPage.svelte';
  import LaunchPage from '../settings/LaunchPage.svelte';
  import NewProjects from '../settings/NewProjects.svelte';
  import FetchSettings from '../settings/FetchSettings.svelte';
  import NotificationsPage from '../settings/NotificationsPage.svelte';
  import OverseerPage from '../settings/OverseerPage.svelte';
  import PluginsPage from '../settings/PluginsPage.svelte';
  import PrivacyPage from '../settings/PrivacyPage.svelte';
  import PartsPage from '../settings/PartsPage.svelte';
  import ProjectPluginsPage from '../settings/ProjectPluginsPage.svelte';
  import ProjectPage from '../settings/ProjectPage.svelte';
  import ServicesPage from '../settings/ServicesPage.svelte';
  import SettingsNav from '../settings/SettingsNav.svelte';
  import TeamPage from '../settings/TeamPage.svelte';
  import TicketsPage from '../settings/TicketsPage.svelte';
  import VoiceTab from '../settings/VoiceTab.svelte';
  import Icon from '../Icon.svelte';
  import TileFace from '../TileFace.svelte';

  // All the settings, the app's and each project's, in one place (direction A, design/settings-2-2/index.html#a-*):
  // the bar of the pages on the left, a page at a time on the right. Each setting is saved as it changes (ESC-380): a
  // choice at once, a text when it loses the focus or after a pause in the typing; no « Enregistrer ». Each page has its
  // file; a link of the app gives the page (« Projets › demo-api › Lancement ») and, at times, the group it is about.
  let {
    page,
    projectId,
    at,
    resume = false,
    suggest = false,
  }: {
    page?: SettingsPage;
    projectId?: string;
    /** The group of the page it opens on (its `anchor`). */
    at?: string;
    resume?: boolean;
    suggest?: boolean;
  } = $props();

  // Read again from the app each time the modal opens, unless it comes back from a modal it opened. Asked for it, Claude reads
  // the project to fill the launch commands of the draft (only a fresh one: coming back is not asking again).
  untrack(() => {
    if (resume) return settingsForm.resume({ page, projectId });
    settingsForm.open({ page, projectId });
    if (suggest && settingsForm.projectId) void settingsForm.suggestLaunch(settingsForm.projectId);
  });

  const info = $derived(pageInfo(settingsForm.page));
  const project = $derived(app.projects.find((p) => p.id === settingsForm.projectId));
  const draft = $derived(settingsForm.project);
  /** A page of a project shows that project: its tile beside the title, its colour on the window. */
  const ofProject = $derived(info.scope === 'project' && !!project && !!draft);
  // A page of a part switched off in the project (ESC-658: Kanban, Tickets importés, Lancement) leaves for its parts.
  $effect(() => {
    if (info.scope === 'project' && project && !pageOfPartShown(info.id, project)) untrack(() => (settingsForm.page = 'parts'));
  });

  // The tint follows the page: Escouade's teal on its pages, the project's colour (as in the draft) on the project's.
  // The app's own tint comes back when the window closes.
  $effect(() => applyTheme(ofProject && draft ? draft.color : null));
  // A change of the fields: typed (an `input`), saved after a pause in the typing; else (a switch, a choice, a command
  // added, a shortcut recorded, a proposal taken) at once. A `change` (a field left, a menu chosen) or a click saves
  // what waits at once. Closed, what waits is saved.
  let typing = false;
  $effect(() => {
    JSON.stringify(settingsForm.settings);
    JSON.stringify(settingsForm.projects);
    untrack(() => {
      settingsForm.schedule(typing ? SAVE_PAUSE_MS : 0);
      typing = false;
    });
  });
  const flush = () => {
    typing = false;
    void settingsForm.flush();
  };

  // Its tint held while it is open: a project changed under it (an event) does not take it back.
  app.tintHeld = true;
  onDestroy(() => {
    flush();
    app.tintHeld = false;
    app.applyTheme();
  });

  let body = $state<HTMLElement>();

  // Each page, and each project's, starts at its top, or at the group the link asked for (on the page it opened on), or
  // at the row a search opened, lit.
  const opened = untrack(() => settingsForm.page);
  $effect(() => {
    const anchor = settingsForm.page === opened ? at : undefined;
    void settingsForm.projectId;
    const found = settingsForm.found;
    if (!body) return;
    if (found && found.row.page === settingsForm.page) {
      void light(body, found.row);
      return;
    }
    const target = anchor ? body.querySelector(`[data-anchor="${anchor}"]`) : null;
    if (target) target.scrollIntoView({ block: 'start' });
    else body.scrollTop = 0;
  });

  /**
   * The row found, brought into view and lit for a moment. Its page may still be reading what it shows (the accounts,
   * the plugins): looked for along a few frames, the top of the page meanwhile.
   */
  async function light(panel: HTMLElement, row: RowInfo) {
    panel.scrollTop = 0;
    await tick();
    for (let i = 0; i < 30; i++) {
      const el = rowElement(panel, row);
      if (el) {
        el.scrollIntoView({ block: 'center' });
        el.classList.remove('s-found');
        void el.offsetWidth;
        el.classList.add('s-found');
        setTimeout(() => el.classList.remove('s-found'), 2400);
        return;
      }
      await new Promise((r) => requestAnimationFrame(r));
    }
  }

  // Only a click on the overlay closes it: not the end of a selection dragged out of a field.
  let downOnOverlay = false;

  const close = () => (app.modal = null);
  // Neither « Ajouter un serveur » nor « Gérer le serveur » outlives the settings: they open on the list next time.
  onDestroy(() => {
    adding.open = false;
    installing.open = false;
    joining.open = false;
    managing.server = '';
    creating.open = false;
  });
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="overlay"
  onmousedown={(e) => (downOnOverlay = e.target === e.currentTarget)}
  onclick={(e) => downOnOverlay && e.target === e.currentTarget && close()}
>
  <div
    class="settings"
    use:trapFocus
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label={t('common.settings')}
    data-scope={info.scope}
    data-saving={settingsForm.saving}
    oninput={() => (typing = true)}
    onchange={flush}
    onclick={flush}
  >
    <SettingsNav />
    <div class="s-main">
      <div class="s-head">
        {#if ofProject && project && draft}
          <span class="tile" style:--c={draft.color} aria-hidden="true">
            <TileFace
              text={tileText({ name: draft.name.trim() || project.name, tileLetters: draft.tileLetters })}
              logo={settingsForm.logoOf(project.id)}
            />
          </span>
        {/if}
        <div class="hd">
          {#if info.id === 'servers' && adding.open}
            <!-- « Ajouter un serveur » (EX-1): its crumb back to the list. -->
            <button class="crumb" onclick={() => (adding.open = false)} data-testid="add-server-back">
              <Icon name="left" size={12} />{info.label}<span class="sep" aria-hidden="true">›</span><span>{t('servers.add.crumb')}</span>
            </button>
            <h1 id="settings-title">{t('servers.add.title')}</h1>
            <p>{t('servers.add.intro')}</p>
          {:else if info.id === 'servers' && installing.open}
            <!-- « Installer un serveur » (EX-4): its crumb back to the list. -->
            <button class="crumb" onclick={() => (installing.open = false)} data-testid="install-back">
              <Icon name="left" size={12} />{info.label}<span class="sep" aria-hidden="true">›</span><span>
                {t('servers.install.crumb')}
              </span>
            </button>
            <h1 id="settings-title">{t('servers.install.title')}</h1>
            <p>{t('servers.install.intro')}</p>
          {:else if info.id === 'servers' && joining.open}
            <!-- « Rejoindre avec un code » (MT-7): its crumb back to the list, through its server when it has one. -->
            <button class="crumb" onclick={() => (joining.open = false)} data-testid="join-back">
              <Icon name="left" size={12} />{info.label}<span class="sep" aria-hidden="true">›</span><span>
                {joining.server || t('servers.join.crumb')}
              </span>
            </button>
            {@const asked = joining.team ? teams.byId(joining.team) : undefined}
            {#if asked?.asking?.state === 'waiting'}
              <!-- The request sent (MT-6, design/team-multi `attente`, `b-attente`). -->
              <h1 id="settings-title">{t('teamEntry.wait.title', { team: asked.name })}</h1>
              <p>{asked.asking.words.length ? t('teamEntry.wait.leadVerify', { team: asked.name }) : t('teamEntry.wait.lead')}</p>
            {:else if joining.team}
              <h1 id="settings-title">{asked?.name ?? t('servers.join.title')}</h1>
              {#if asked}<p>{t('teamEntry.card.on', { server: asked.server })}</p>{/if}
            {:else}
              <h1 id="settings-title">{t('servers.join.title')}</h1>
              <p>{t('servers.join.intro')}</p>
            {/if}
          {:else if info.id === 'servers' && managing.server}
            <!-- « Gérer le serveur » (MT-10): its crumb back to the list, through its server. -->
            <button class="crumb" onclick={() => (managing.server = '')} data-testid="manage-back">
              <Icon name="left" size={12} />{info.label}<span class="sep" aria-hidden="true">›</span><span>{managing.server}</span>
            </button>
            <h1 id="settings-title">{t('teamServer.title')}</h1>
          {:else if info.id === 'servers' && creating.open}
            <!-- « Créer une équipe » (MT-4), under its server: its crumb back to the list. -->
            <button class="crumb" onclick={() => (creating.open = false)} data-testid="create-back">
              <Icon name="left" size={12} />{info.label}<span class="sep" aria-hidden="true">›</span><span>{creating.server}</span>
            </button>
            {#if creating.step === 'name'}
              <h1 id="settings-title">{t('team.create.title')}</h1>
              <p>{t('team.create.intro', { server: creating.server })}</p>
            {:else if creating.step === 'words'}
              <h1 id="settings-title">{t('team.title.words')}</h1>
              <p>{t('team.create.stepOf', { n: 2, name: creating.name, server: creating.server })}</p>
            {:else}
              <h1 id="settings-title">{t('team.created.title')}</h1>
              <p>{t('team.create.stepOf', { n: 3, name: creating.name, server: creating.server })}</p>
            {/if}
          {:else}
            <h1 id="settings-title">{ofProject && info.id === 'project' ? draft?.name.trim() || project?.name : info.label}</h1>
            <p>{info.desc}</p>
          {/if}
        </div>
        {#if info.id === 'servers' && !adding.open && !installing.open && !joining.open && !creating.open && !managing.server && poste().kind !== 'browser'}
          <!-- « Installer un serveur » (EX-4), then « Ajouter un serveur », at the head of the list (MT-7,
               design/team-multi `serveurs`). -->
          <button class="btn head-act" onclick={() => openInstall()} data-testid="servers-install">
            <Icon name="server" size={13} />{t('servers.install.open')}
          </button>
          <button class="btn primary head-act" onclick={() => openConnect()} data-testid="servers-add">
            <Icon name="plus" size={13} />{t('servers.connect')}
          </button>
        {/if}
        <button class="icon-btn close" onclick={close} aria-label={t('common.close')}><Icon name="close" size={14} /></button>
      </div>
      <div class="s-body" bind:this={body} role="region" id="settings-panel" aria-labelledby="settings-title">
        <div class="inner">
          {#if info.scope === 'project'}
            {#if project && draft}
              {#if info.id === 'parts'}
                <PartsPage {project} />
              {:else if info.id === 'git'}
                <GitPage {project} />
              {:else if info.id === 'launch'}
                <LaunchPage {project} />
              {:else if info.id === 'board'}
                <BoardTab {project} />
              {:else if info.id === 'tickets'}
                <TicketsPage {project} />
              {:else if info.id === 'projectPlugins'}
                <ProjectPluginsPage {project} />
              {:else if info.id === 'team'}
                <TeamPage {project} />
              {:else if info.id === 'projectNetwork'}
                <ProjectNetworkPage {project} />
              {:else if info.id === 'privacy'}
                <PrivacyPage {project} />
              {:else}
                <ProjectPage {project} />
              {/if}
            {:else}
              <p class="none">{t('settings.modal.noProject')}</p>
            {/if}
          {:else if info.id === 'general'}
            <GeneralPage />
          {:else if info.id === 'features'}
            <FeaturesPage />
          {:else if info.id === 'servers'}
            <!-- In the browser's page (BC-2): this browser and « Oublier ce serveur », never the desktop's servers. -->
            <!-- BC-3: what the page does not do, said, with the line `ssh -L` of a tunnel. -->
            {#if poste().kind === 'browser'}<BrowserForget /><BrowserMissing />{:else}<ServersPage />{/if}
          {:else if info.id === 'devices'}
            <DevicesPage />
          {:else if info.id === 'phone'}
            <PhonePage />
          {:else if info.id === 'network'}
            <NetworkPage />
          {:else if info.id === 'agents'}
            <AgentsPage />
          {:else if info.id === 'accounts'}
            <AccountsTab />
          {:else if info.id === 'sshKeys'}
            <SshKeysPage />
          {:else if info.id === 'services'}
            <ServicesPage />
          {:else if info.id === 'overseer'}
            <OverseerPage />
          {:else if info.id === 'voice'}
            <!-- In the browser's page (BC-3): the voice is the desktop's, said. -->
            {#if poste().kind === 'browser'}<BrowserMissing only="voice" />{:else}<VoiceTab />{/if}
          {:else if info.id === 'notifications'}
            <NotificationsPage />
          {:else if info.id === 'plugins'}
            <PluginsPage />
          {:else if info.id === 'advanced'}
            <AdvancedPage />
          {:else if info.id === 'allProjects'}
            <NewProjects />
            <FetchSettings />
            <ClosedProjects />
          {:else}
            <AboutPage />
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  /* The window of direction A (design/settings-2-2/index.html#a-*): the bar of the pages on a darker side
     (settings/SettingsNav), the page's title, the settings in rows under hairlines (settings/Group, settings/Row).
     No foot: each setting is saved as it changes. 1120 × 780, or the room there is. */
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: var(--scrim);
    animation: fade 0.2s ease-out;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.985);
    }
  }
  .settings {
    display: grid;
    grid-template-columns: 252px minmax(0, 1fr);
    width: min(1120px, 100vw - 32px);
    height: min(780px, 100vh - 32px);
    overflow: hidden;
    border-radius: 14px;
    background: var(--raise);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 24px 64px -12px rgba(0, 0, 0, calc(0.75 * var(--shade)));
    animation: rise 0.35s var(--ease);
  }
  .s-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .s-head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 20px 14px 14px 32px;
    border-bottom: 1px solid var(--line);
  }
  /* `position: relative`: the logo of TileFace is absolute, the whole window without it. */
  .tile {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--c);
    color: var(--on-tile);
    font: 700 11.5px/1 var(--font);
    overflow: hidden;
  }
  .hd {
    min-width: 0;
  }
  .s-head h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 640;
    letter-spacing: -0.02em;
  }
  .s-head p {
    margin: 3px 0 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .s-head .close {
    margin-left: auto;
  }
  /* « Ajouter un serveur » on the right of the title, the close button after it. */
  .s-head .head-act {
    flex: none;
    margin-left: auto;
    white-space: nowrap;
  }
  .s-head .head-act + .head-act,
  .s-head .head-act + .close {
    margin-left: 0;
  }
  .s-body {
    flex: 1;
    min-height: 0;
    padding: 20px 40px 20px 32px;
    overflow: auto;
  }
  .inner {
    max-width: 720px;
    container: settings / inline-size;
  }
  /* The room under the hairline of the title is the window's, the same for every page (Général's, 20 px; ESC-730):
     whatever a page starts with — a group, an intro, an empty state, a list, a notice — adds none of its own. A group
     loses the room it keeps above its title, an element its top margin. A page that starts with something not shown yet (a
     live region still empty, `data-quiet`) is measured from what follows it. A first row that keeps room above itself
     (a list's, an identity's) drops it in its page. Kept by tests/e2e/settings-gap.spec.ts. */
  /* The first child shown: one after none but quiet ones (empty, `hidden`, `data-quiet`). */
  .inner > :global(:not(:empty, [hidden], [data-quiet]):not(:not(:empty, [hidden], [data-quiet]) ~ *)) {
    margin-top: 0;
  }
  .inner > :global(.sg:not(:not(:empty, [hidden], [data-quiet]) ~ *)),
  /* A first group without a title (« Projet privé »): its first row, the room it keeps above itself. */
  .inner > :global(.sg:not(:not(:empty, [hidden], [data-quiet]) ~ *) > .sr:first-child) {
    padding-top: 0;
  }
  .none {
    margin: 0;
    font-size: 12.5px;
    color: var(--muted);
  }
  /* The menus of the settings, as the preview's `.select`: a ring on the window, not a well. */
  /* A path, a command: the mono of the 2.0 design is a size smaller. */
  .s-body :global(.field.mono) {
    font-size: 12px;
  }
  .s-body :global(select.field) {
    height: 30px;
    max-width: 100%;
    padding: 0 6px 0 9px;
    border-radius: 8px;
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font-size: 13px;
    font-weight: 550;
    cursor: pointer;
  }
  .s-body :global(select.field:hover) {
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  .s-body :global(select.field option) {
    background: var(--raise-2);
    color: var(--text);
  }
  /* The row a search opened: lit in amber, then back to the page's (the tint of something waiting, `--wait`). */
  .s-body :global(.s-found) {
    border-radius: 8px;
    animation: found 2.4s ease-out;
  }
  @keyframes found {
    0%,
    40% {
      background: var(--wait-bg);
      box-shadow:
        0 0 0 6px var(--wait-bg),
        inset 0 0 0 1px var(--wait-line);
    }
    100% {
      background: transparent;
      box-shadow:
        0 0 0 6px transparent,
        inset 0 0 0 1px transparent;
    }
  }
  /* Still with prefers-reduced-motion: it is there at once; the row found stays lit without fading. */
  @media (prefers-reduced-motion: reduce) {
    .overlay,
    .settings {
      animation: none;
    }
    .s-body :global(.s-found) {
      animation: none;
      background: var(--wait-bg);
      box-shadow: 0 0 0 6px var(--wait-bg);
    }
  }
  .crumb {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    margin: 0 0 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }
  .crumb:hover {
    color: var(--text);
  }
  .crumb .sep {
    color: var(--dim);
  }
</style>

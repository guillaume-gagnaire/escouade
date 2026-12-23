<script lang="ts">
  // The phone's shell, direction B « le fil » (MO-1, docs/MOBILE.md § 6 and design/mobile-2-3/): the header (the tab's
  // title and the « + »), the chips of the spaces (on the Kanban, its project and its columns: MO-7), the band of a
  // space that is cut, the tab's content, and the four tabs at the bottom; the sheet of the « + » (or of the Kanban's
  // projects) above. « Réglages » (ESC-835) has neither « + » nor chips: its spaces say their state themselves. An
  // agent's conversation and the sheets of MO-5 (a render in the viewer, a PDF, a file, a command read in full screen)
  // above the tabs; the screens of the « + », a project on a server and an agent (MO-10), « Nouveau ticket » (MO-11); a
  // space's screen from « Réglages », its car mode (ESC-80). With no space paired, « Escouade sur ce téléphone » and its
  // pairing (MO-4); a space that revoked this phone, its own screen above all.
  import { untrack } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import IconSprite from '$shared/components/IconSprite.svelte';
  import { t } from '$shared/lib/i18n';
  import { applyTheme } from '$shared/lib/theme';
  import AgentsTab from './components/AgentsTab.svelte';
  import ClonedBand from './components/ClonedBand.svelte';
  import CommandSheet from './components/CommandSheet.svelte';
  import CreateSheet from './components/CreateSheet.svelte';
  import FileSheet from './components/FileSheet.svelte';
  import InboxTab from './components/InboxTab.svelte';
  import KanbanHead from './components/KanbanHead.svelte';
  import KanbanTab from './components/KanbanTab.svelte';
  import Logo from './components/Logo.svelte';
  import NewTicket from './components/NewTicket.svelte';
  import NewAgent from './components/NewAgent.svelte';
  import NewProject from './components/NewProject.svelte';
  import ProjectSheet from './components/ProjectSheet.svelte';
  import CarBand from './components/CarBand.svelte';
  import SpaceBands from './components/SpaceBands.svelte';
  import SpaceScreen from './components/SpaceScreen.svelte';
  import SpaceChips from './components/SpaceChips.svelte';
  import SettingsTab from './components/SettingsTab.svelte';
  import Pairing from './components/Pairing.svelte';
  import PdfSheet from './components/PdfSheet.svelte';
  import Revoked from './components/Revoked.svelte';
  import TabBar from './components/TabBar.svelte';
  import Tally from './components/Tally.svelte';
  import { watchClones } from './lib/create.svelte';
  import { kanban } from './lib/board.svelte';
  import { tintOf } from './lib/tint';
  import Talk from './components/Talk.svelte';
  import Viewer from './components/Viewer.svelte';
  import { pairing } from './lib/pairing.svelte';
  import { nav, openSheet, spaceScreen } from './lib/nav.svelte';
  import { checkCar } from './lib/car.svelte';
  import { phone, revokedSpaces } from './lib/phone-spaces.svelte';
  import PwaBands from './components/pwa/PwaBands.svelte';
  import PwaPairing from './components/pwa/PwaPairing.svelte';
  import { pwaClient } from './lib/pwa/client.svelte';
  import { pwa } from './lib/pwa/mode';

  let body = $state<HTMLElement>();
  // The PWA (ESC-5): its one server; a revocation brings its own pairing back, never the app's screen of a space.
  const revoked = $derived(pwa ? null : (revokedSpaces(phone.spaces)[0] ?? null));
  const pwaPairing = $derived(pwa && pwaClient.screen !== 'app');
  const settings = $derived(nav.tab === 'settings');

  // The clones this phone started, read again while they run (MO-10).
  $effect(() => watchClones());

  // The light of the project in front (ESC-838): a conversation, the Kanban; Escouade's own elsewhere.
  $effect(() => applyTheme(tintOf(nav.talk, nav.tab, phone.spaces, kanban.choice, kanban.lists)));

  // The app opens, or a space is paired: a car mode already on without the microphone is told (ESC-985).
  const ids = $derived(phone.spaces.map((s) => s.id).join('\n'));
  $effect(() => {
    if (ids) untrack(() => void checkCar(phone.spaces));
  });

  // A tab opens at its top.
  $effect(() => {
    void nav.tab;
    body?.scrollTo({ top: 0 });
  });
</script>

<IconSprite />
{#if pwaPairing}
  {#if pwaClient.screen === 'pairing'}<PwaPairing />{:else if pwaClient.screen === 'version'}<p class="version" role="alert">
      {t('mobile.pwa.version', { server: pwaClient.versions?.server ?? '', client: pwaClient.versions?.client ?? '' })}
    </p>{/if}
{:else if revoked}
  <Revoked space={revoked} />
{:else if !pwa && (!phone.spaces.length || pairing.open)}
  <Pairing />
{:else}
  <div class="shell m-lit" inert={nav.sheet !== null || nav.talk !== null}>
    <header class="head">
      <div class="r">
        {#if nav.tab !== 'kanban'}<Logo />{/if}
        <h1>{t(`mobile.tabs.${nav.tab}`)}</h1>
        {#if !settings}
          <button
            type="button"
            class="plus"
            aria-label={t('mobile.create.label')}
            aria-haspopup="dialog"
            onclick={() => openSheet('create')}
          >
            <Icon name="plus" size={22} />
          </button>
        {/if}
      </div>
      {#if nav.tab === 'kanban'}<KanbanHead />{:else if !settings}<Tally resting={nav.tab === 'agents'} /><SpaceChips />{/if}
    </header>
    <div class="body" id="panel" role="tabpanel" aria-labelledby="tab-{nav.tab}" bind:this={body}>
      {#if pwa}<PwaBands />{/if}
      {#if !settings}<SpaceBands /><CarBand /><ClonedBand />{/if}
      {#if nav.tab === 'inbox'}
        <InboxTab />
      {:else if nav.tab === 'agents'}
        <AgentsTab />
      {:else if settings}
        <SettingsTab />
      {:else}
        <KanbanTab />
      {/if}
    </div>
    <TabBar />
  </div>
{/if}
{#if nav.talk && !revoked && !pwaPairing}
  {#key `${nav.talk.space}:${nav.talk.agent}`}<div class="layer" inert={nav.sheet !== null}><Talk talk={nav.talk} /></div>{/key}
{/if}
{#if nav.sheet === 'create'}<CreateSheet />{:else if nav.sheet === 'project'}<ProjectSheet />{:else if nav.sheet === 'viewer'}<Viewer
  />{:else if nav.sheet === 'pdf'}<PdfSheet />{:else if nav.sheet === 'file'}<FileSheet />{:else if nav.sheet === 'command'}<CommandSheet
  />{:else if nav.sheet === 'newProject'}<NewProject />{:else if nav.sheet === 'newAgent'}<NewAgent
  />{:else if nav.sheet === 'ticket'}<NewTicket />{:else if nav.sheet === 'space' && spaceScreen.id}{#key spaceScreen.id}<SpaceScreen
      id={spaceScreen.id}
    />{/key}{/if}

<style>
  .version {
    margin: 0;
    padding: calc(24px + var(--safe-top)) var(--gut);
    font-size: var(--body);
    line-height: 1.5;
  }
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  /* The header on the frame, lit by the project (ESC-838): the mark, the tab's title at the desktop's scale, the line of
     its numbers, then the spaces as underlined tabs; the content on its panel below, as the desktop's work. */
  .head {
    flex: none;
    display: grid;
    gap: 2px;
    padding: calc(2px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 0 calc(var(--gut) + var(--safe-left));
  }
  .r {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--target);
  }
  h1 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: var(--title);
    font-weight: 600;
    letter-spacing: -0.015em;
    line-height: 1.2;
  }
  .plus {
    flex: none;
    width: var(--target);
    height: var(--target);
    margin-right: -6px;
    border: 0;
    border-radius: var(--r-m);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--soft);
    cursor: pointer;
  }
  .plus:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .plus:active {
    background: var(--hover);
  }
  .body {
    flex: 1;
    min-height: 0;
    background: var(--panel);
    box-shadow: inset 0 1px 0 var(--line);
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0 var(--safe-right) 12px var(--safe-left);
  }
</style>

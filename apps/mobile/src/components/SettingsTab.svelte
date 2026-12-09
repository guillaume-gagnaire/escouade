<script module lang="ts">
  // The app's version, given by Vite (vite.config.ts).
  declare const __ESCOUADE_VERSION__: string;
</script>

<script lang="ts">
  // « Réglages » (ESC-835, direction A of design/mobile-menu-2-3/, chosen in a-107; ESC-841, the style of direction B of
  // design/mobile-style-2-3/): the settings of this phone, out of the « + ». Its spaces, each with its state (a dot and a
  // word, never the colour alone), its plate, its machine and « Voiture » when its car mode is on; touched, its screen
  // (ESC-80: its car mode, « Retirer cet espace »). Then « Appairer un autre poste », and the app's version. In the PWA
  // (ESC-5), its one server in place of the spaces, its notifications, its install.
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { serves } from '$shared/lib/connection.svelte';
  import { t } from '$shared/lib/i18n';
  import { car, carShown, readCarMode } from '../lib/car.svelte';
  import { openSpace } from '../lib/nav.svelte';
  import { openPairing } from '../lib/pairing.svelte';
  import { phone, stateOf, type PhoneSpace } from '../lib/phone-spaces.svelte';
  import { pwa } from '../lib/pwa/mode';
  import PwaManage from './pwa/PwaManage.svelte';

  const version = typeof __ESCOUADE_VERSION__ === 'string' ? __ESCOUADE_VERSION__ : '';
  // The car mode of each space, read from the native side; a phone's alone, and of a core that serves it (ESC-834:
  // hidden on a core of before it, as on the space's screen).
  const native = carShown();
  const hasCar = (s: PhoneSpace): boolean => native && serves(s.conn, 'device_car_state');
  const anyCar = $derived(phone.spaces.some(hasCar));

  onMount(() => {
    for (const s of phone.spaces) if (hasCar(s)) void readCarMode(s.id);
  });

  /** The dot of a state, as « Agents »: green when it answers, a ring of amber when it does not, grey on its way. */
  function toneOf(state: ReturnType<typeof stateOf>): 'run' | 'wait' | 'idle' {
    if (state === 'open') return 'run';
    return state === 'connecting' ? 'idle' : 'wait';
  }

  function stateWord(s: PhoneSpace): string {
    switch (stateOf(s)) {
      case 'open':
        return t('mobile.space.connected');
      case 'connecting':
        return t('mobile.settings.connecting');
      case 'refused':
        return t('mobile.settings.refused');
      default:
        return t('mobile.space.cut');
    }
  }
</script>

<div class="page">
  {#if pwa}
    <div class="pwa"><PwaManage /></div>
  {:else}
    <h2 class="gh" id="settings-spaces">
      {t('mobile.settings.spaces')}<span class="n" aria-hidden="true"><span class="s">·</span>{phone.spaces.length}</span>
    </h2>
    <ul aria-labelledby="settings-spaces">
      {#each phone.spaces as s (s.id)}
        {@const state = stateOf(s)}
        {@const host = s.glance?.machine?.host}
        {@const tone = toneOf(state)}
        <li>
          <button type="button" class="it" data-space={s.id} data-state={state} onclick={() => openSpace(s.id)}>
            <i class="m-dot {tone === 'idle' ? '' : tone}" aria-hidden="true"></i>
            <span class="nm">{s.name}</span>
            <span class="st {tone}">{stateWord(s)}</span>
            <span class="mt">
              <SpacePlate name={s.name} here={s.here} cut={state === 'cut' || state === 'refused'} size={16} />
              {#if host}<span class="host">{host}</span>{/if}
              {#if hasCar(s) && car.on[s.id]}
                <span class="s" aria-hidden="true">·</span>
                <span class="car"><Icon name="car" size={14} />{t('mobile.settings.carOn')}</span>
              {/if}
            </span>
          </button>
        </li>
      {/each}
      <li>
        <button type="button" class="it add" onclick={openPairing}>
          <span class="k" aria-hidden="true"><Icon name="plus" size={16} /></span>
          <span class="nm">{t('mobile.settings.add')}</span>
          <span class="mt wrap">{t('mobile.settings.addHint')}</span>
        </button>
      </li>
    </ul>
    <p class="foot">{anyCar ? t('mobile.settings.foot') : t('mobile.settings.footNoCar')}</p>
  {/if}

  {#if version}
    <h2 class="gh" id="settings-about">{t('mobile.settings.about')}</h2>
    <dl class="about" aria-labelledby="settings-about">
      <div class="it small">
        <dt>{t('mobile.settings.version')}</dt>
        <dd>{version}</dd>
      </div>
    </dl>
  {/if}
</div>

<style>
  /* ESC-841, direction B: as « Agents », the groups in small capitals over a hairline, the rows the whole width of the
     sheet in fixed columns: the state's dot, the space, its state in a coloured word; under them, its plate, its
     machine and its car mode. */
  .page {
    padding: 0 var(--safe-right) 16px var(--safe-left);
  }
  /* The PWA's server, its notifications and its install keep the sheet's margins. */
  .pwa {
    padding: 0 var(--gut);
  }
  ul,
  .about {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .gh {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 16px var(--gut) 7px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--muted);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .n {
    display: inline-flex;
    gap: 6px;
    font-variant-numeric: tabular-nums;
  }
  .it {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) auto;
    gap: 3px 12px;
    align-items: baseline;
    width: 100%;
    min-height: 64px;
    padding: 11px var(--gut);
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: inset 0 -1px 0 var(--line);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .it:active {
    background: var(--hover);
  }
  .it:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .it > .m-dot,
  .k {
    align-self: center;
    justify-self: center;
  }
  .nm {
    min-width: 0;
    font-weight: 600;
    font-size: var(--body);
    line-height: 1.32;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st {
    font-size: var(--meta);
    font-weight: 550;
    color: var(--muted);
    white-space: nowrap;
  }
  .st.run {
    color: var(--run);
  }
  .st.wait {
    color: var(--wait-ink);
  }
  .mt {
    grid-column: 2 / 4;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--small);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
  }
  .mt.wrap {
    display: block;
    white-space: normal;
    line-height: 1.4;
  }
  .host {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .s {
    opacity: 0.6;
  }
  .car {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--p-ink);
    font-weight: 600;
  }
  .k {
    display: grid;
    color: var(--p-ink);
  }
  .add .nm {
    color: var(--p-ink);
  }
  .foot {
    margin: 0;
    padding: 10px var(--gut) 12px;
    font-size: var(--small);
    line-height: 1.42;
    color: var(--muted);
  }
  .it.small {
    display: flex;
    align-items: center;
    min-height: 52px;
    padding-top: 0;
    padding-bottom: 0;
    cursor: default;
  }
  dt {
    flex: 1;
    font-weight: 600;
  }
  dd {
    margin: 0;
    font-family: var(--mono);
    font-size: 13px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>

<script module lang="ts">
  // The app's version, given by Vite (vite.config.ts).
  declare const __ESCOUADE_VERSION__: string;
</script>

<script lang="ts">
  // « Réglages » (ESC-835, direction A of design/mobile-menu-2-3/, chosen in a-107): the settings of this phone, out of
  // the « + ». Its spaces, each with its plate, its state (a dot and a word, never the colour alone), its machine and
  // « Voiture » when its car mode is on; touched, its screen (ESC-80: its car mode, « Retirer cet espace »). Then
  // « Appairer un autre poste », and the app's version. In the PWA (ESC-5), its one server in place of the spaces, its
  // notifications, its install.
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
    <PwaManage />
  {:else}
    <h2 class="gl" id="settings-spaces">
      {t('mobile.settings.spaces')}<span class="n" aria-hidden="true">{phone.spaces.length}</span>
    </h2>
    <ul class="grp" aria-labelledby="settings-spaces">
      {#each phone.spaces as s (s.id)}
        {@const state = stateOf(s)}
        {@const host = s.glance?.machine?.host}
        <li>
          <button type="button" class="it" data-space={s.id} data-state={state} onclick={() => openSpace(s.id)}>
            <SpacePlate name={s.name} here={s.here} cut={state === 'cut' || state === 'refused'} size={36} />
            <span class="tx">
              <span class="tt">
                <span class="nm">{s.name}</span>
                {#if hasCar(s) && car.on[s.id]}<span class="pill"><Icon name="car" size={14} />{t('mobile.settings.carOn')}</span>{/if}
              </span>
              <span class="ht">
                <i class="dot" class:cut={state !== 'open'} aria-hidden="true"></i>
                <span class="st" class:warn={state === 'cut' || state === 'refused'}>{stateWord(s)}</span>
                {#if host}<span class="host">· {host}</span>{/if}
              </span>
            </span>
            <span class="go" aria-hidden="true"><Icon name="right" size={16} /></span>
          </button>
        </li>
      {/each}
      <li>
        <button type="button" class="it add" onclick={openPairing}>
          <span class="k" aria-hidden="true"><Icon name="plus" size={18} /></span>
          <span class="tx">
            <span class="tt">{t('mobile.settings.add')}</span>
            <span class="ht">{t('mobile.settings.addHint')}</span>
          </span>
        </button>
      </li>
    </ul>
    <p class="foot">{anyCar ? t('mobile.settings.foot') : t('mobile.settings.footNoCar')}</p>
  {/if}

  {#if version}
    <h2 class="gl" id="settings-about">{t('mobile.settings.about')}</h2>
    <dl class="grp about" aria-labelledby="settings-about">
      <div class="it small">
        <dt>{t('mobile.settings.version')}</dt>
        <dd>{version}</dd>
      </div>
    </dl>
  {/if}
</div>

<style>
  .page {
    padding: 0 calc(var(--gut) + var(--safe-right)) 16px calc(var(--gut) + var(--safe-left));
  }
  .gl {
    display: flex;
    justify-content: space-between;
    margin: 18px 4px 8px;
    font-size: var(--small);
    font-weight: 650;
    color: var(--muted);
  }
  .gl:first-child {
    margin-top: 6px;
  }
  .n {
    font-variant-numeric: tabular-nums;
  }
  .grp {
    list-style: none;
    margin: 0;
    padding: 0;
    border-radius: var(--r-l);
    background: rgba(var(--fg-rgb), 0.035);
    box-shadow: inset 0 0 0 1px var(--line);
    overflow: hidden;
  }
  li {
    position: relative;
  }
  /* A hairline between two rows, from the text's edge, as the desktop's lists. */
  li + li::before {
    content: '';
    position: absolute;
    top: 0;
    left: 64px;
    right: 0;
    height: 1px;
    background: var(--line);
  }
  .it {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: max(64px, calc(var(--target) + 12px));
    padding: 10px 14px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .it:active {
    background: var(--hover);
  }
  /* The focus inside the group's rounded edge. */
  .it:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
    border-radius: var(--r-l);
  }
  .tx {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 3px;
  }
  .tt {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-weight: 620;
  }
  .nm {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ht {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--small);
    line-height: 1.38;
    color: var(--muted);
  }
  .st {
    flex: none;
  }
  .st.warn {
    color: var(--wait);
    font-weight: 600;
  }
  .host {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--run);
  }
  .dot.cut {
    background: var(--wait);
  }
  .go {
    flex: none;
    display: grid;
    color: var(--muted);
  }
  .pill {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px 2px 6px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 620;
    background: color-mix(in oklch, var(--p) 14%, transparent);
    color: var(--p-ink);
  }
  .k {
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    background: color-mix(in oklch, var(--p) 16%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--p) 40%, transparent);
    color: var(--p-ink);
  }
  .add .tt {
    color: var(--p-ink);
  }
  .foot {
    margin: 0;
    padding: 8px 4px 0;
    font-size: var(--small);
    line-height: 1.42;
    color: var(--muted);
  }
  .about {
    margin: 0;
  }
  .it.small {
    min-height: 52px;
    cursor: default;
  }
  dt {
    flex: 1;
    font-weight: 620;
  }
  dd {
    margin: 0;
    font-family: var(--mono);
    font-size: 13px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>

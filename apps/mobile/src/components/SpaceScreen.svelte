<script lang="ts">
  // A space's screen (ESC-80, direction B of design/mobile-2-3/voiture/, chosen in a-101): opened from « Réglages »
  // (ESC-835), over the whole screen. Its plate, name and machine; « Mode voiture » (a phone's alone: never in a
  // browser), off by default, read from the native side when it opens, greyed with why under the space's policy;
  // « Retirer cet espace ». Turning the car mode on asks first, in a sheet: what it implies, then « Allumer » or « Pas
  // maintenant ». The system's back closes that sheet, then goes back to « Réglages ».
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import type { IconName } from '$shared/lib/icons';
  import { cancelCar, car, carDenied, carLocked, carShown, confirmCar, readCarMode, toggleCar } from '../lib/car.svelte';
  import { closeSheet, closeSpace } from '../lib/nav.svelte';
  import { keptSpaces } from '../lib/paired';
  import { removeSpace } from '../lib/pairing.svelte';
  import { phone, stateOf } from '../lib/phone-spaces.svelte';
  import { serves } from '$shared/lib/connection.svelte';

  let { id }: { id: string } = $props();
  const space = $derived(phone.spaces.find((s) => s.id === id) ?? null);
  const kept = keptSpaces().some((s) => s.id === id);
  const native = carShown();
  // The car mode of a core that serves it (ESC-834): hidden on a core of before it, never offered to fail.
  const shown = $derived(native && (!space || serves(space.conn, 'device_car_state')));
  let screen = $state<HTMLElement>();
  let ask = $state<HTMLElement>();
  let confirming = $state(false);
  let removing = $state(false);

  const on = $derived(car.on[id] === true);
  const denied = $derived(space ? carDenied(space) : false);
  const locked = $derived(space ? carLocked(space) : true);
  const reach = $derived(space ? stateOf(space) : 'cut');
  const machine = $derived(space?.glance?.machine?.host ?? '');

  /** What the car mode implies, said before it turns on (docs/CAR.md § 4.4, § 7.1). */
  const implies = $derived.by((): { icon: IconName; title: string; text: string }[] => {
    if (!space) return [];
    return [
      { icon: 'sound', title: t('mobile.car.aloudTitle'), text: t('mobile.car.aloudText') },
      {
        icon: 'remote',
        title: space.here ? t('mobile.car.voiceHere') : t('mobile.car.voiceServer', { name: space.name }),
        text: t('mobile.car.voiceText'),
      },
      {
        icon: 'trash',
        title: t('mobile.car.keptTitle'),
        text: space.here ? t('mobile.car.keptHere') : t('mobile.car.keptServer', { name: space.name }),
      },
      { icon: 'lock', title: t('mobile.car.greenTitle'), text: t('mobile.car.greenText') },
    ];
  });

  onMount(() => {
    if (shown) void readCarMode(id);
    const before = document.activeElement as HTMLElement | null;
    screen?.focus();
    return () => before?.focus?.();
  });

  // The question before turning on takes the focus, and gives it back to the switch.
  $effect(() => {
    if (car.asking === id) ask?.focus();
  });

  async function remove() {
    removing = true;
    try {
      await removeSpace(id, true);
      closeSheet();
    } finally {
      removing = false;
      confirming = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    if (car.asking) cancelCar();
    else closeSpace();
  }
</script>

<div
  class="screen"
  role="dialog"
  aria-modal="true"
  aria-labelledby="space-title"
  tabindex="-1"
  bind:this={screen}
  onkeydown={onKey}
  inert={car.asking === id}
>
  <header>
    <button type="button" class="back" aria-label={t('mobile.space.back')} onclick={closeSpace}>
      <Icon name="left" size={20} />{t('mobile.tabs.settings')}
    </button>
  </header>
  {#if space}
    <div class="body">
      <div class="who">
        <SpacePlate name={space.name} here={space.here} cut={reach === 'cut' || reach === 'refused'} size={52} />
        <div class="id">
          <h2 id="space-title">{space.name}</h2>
          <span class="m">
            <i class="dot" class:cut={reach !== 'open'} aria-hidden="true"></i>
            <span class="st">{reach === 'open' ? t('mobile.space.connected') : t('mobile.space.cut')}</span>
            {#if machine}<span class="host">· <span class="mono">{machine}</span></span>{/if}
          </span>
        </div>
      </div>

      {#if shown}
        <h3 class="gl">{t('mobile.space.carGroup')}</h3>
        <div class="grp">
          <div class="it">
            <span class="k"><Icon name="car" size={18} /></span>
            <span class="tx">
              <span class="tt" id="car-title">{t('mobile.car.title')}</span>
              <span class="ht" id="car-hint">{denied ? t('mobile.car.denied') : t('mobile.car.hint', { name: space.name })}</span>
            </span>
            <button
              type="button"
              class="switch"
              role="switch"
              data-testid="car-switch"
              aria-checked={on}
              aria-labelledby="car-title"
              aria-describedby="car-hint"
              disabled={locked || car.busy === id}
              onclick={() => toggleCar(space)}
            ></button>
          </div>
        </div>
        {#if car.failed === id}
          <p class="note bad" role="alert">{t('mobile.car.failed')}</p>
        {/if}
        {#if denied}
          <p class="note" data-testid="car-denied">
            <Icon name="lock" size={16} />
            <span>
              {on ? t('mobile.car.deniedOn', { name: space.name }) : t('mobile.car.deniedWhy', { name: space.name })}
              <code>servers.carMode</code>
            </span>
          </p>
        {:else}
          <p class="foot">{t('mobile.car.foot')}</p>
        {/if}
      {/if}

      {#if kept}
        <h3 class="gl">{t('mobile.space.phoneGroup')}</h3>
        <div class="grp">
          {#if confirming}
            <div class="it">
              <span class="tx"><span class="ht" role="alert">{t('mobile.manage.confirm', { name: space.name })}</span></span>
              <button type="button" class="act danger" disabled={removing} onclick={remove}>{t('mobile.manage.confirmYes')}</button>
            </div>
          {:else}
            <button type="button" class="it row danger" onclick={() => (confirming = true)}>
              <span class="k"><Icon name="unlink" size={18} /></span>
              <span class="tx">
                <span class="tt">{t('mobile.space.remove')}</span>
                <span class="ht">{t('mobile.space.removeHint', { name: space.name })}</span>
              </span>
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if space && car.asking === id}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" aria-hidden="true" onclick={cancelCar}></div>
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="car-ask-title"
    tabindex="-1"
    bind:this={ask}
    onkeydown={onKey}
    data-testid="car-ask"
  >
    <span class="grab" aria-hidden="true"></span>
    <h2 id="car-ask-title"><Icon name="car" size={22} />{t('mobile.car.title')}</h2>
    <p class="lead">{t('mobile.car.askLead', { name: space.name })}</p>
    <ul class="implies">
      {#each implies as item (item.icon)}
        <li>
          <Icon name={item.icon} size={20} />
          <span><b>{item.title}</b>{item.text}</span>
        </li>
      {/each}
    </ul>
    <div class="acts">
      <button type="button" class="btn" onclick={cancelCar}>{t('mobile.car.later')}</button>
      <button type="button" class="btn pri" onclick={() => confirmCar(space)}>{t('mobile.car.turnOn')}</button>
    </div>
  </div>
{/if}

<style>
  .screen {
    position: fixed;
    inset: 0;
    z-index: 12;
    max-width: 600px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    outline: none;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    padding: calc(4px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 2px calc(var(--gut) + var(--safe-left));
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: var(--target);
    padding: 0 10px 0 4px;
    margin-left: -10px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--p-ink);
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 4px calc(var(--gut) + var(--safe-right)) calc(16px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    display: grid;
    align-content: start;
    grid-template-columns: minmax(0, 1fr);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 4px 0 18px;
    min-width: 0;
  }
  .id {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
    letter-spacing: -0.022em;
    line-height: 1.1;
    overflow-wrap: anywhere;
  }
  .m {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--small);
    color: var(--muted);
  }
  .host {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st {
    flex: none;
  }
  .mono {
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .back:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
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
  .gl {
    margin: 14px 4px 6px;
    font-size: var(--small);
    font-weight: 650;
    color: var(--muted);
  }
  .gl:first-of-type {
    margin-top: 4px;
  }
  .grp {
    border-radius: var(--r-l);
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .it {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: calc(var(--target) + 12px);
    padding: 8px 14px;
    border: 0;
    border-radius: var(--r-l);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
  }
  .it.row {
    cursor: pointer;
  }
  .it.row:active {
    background: var(--hover);
  }
  .k {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--muted);
  }
  .tx {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .tt {
    font-weight: 620;
  }
  .ht {
    font-size: var(--small);
    color: var(--muted);
    line-height: 1.38;
  }
  .danger .tt,
  .act.danger {
    color: var(--del);
  }
  .act {
    flex: none;
    min-height: var(--target);
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  /* The switch at a finger's scale (a target of 44 or 48 px around a track of 51 × 31): the app's colour when on
     (src/app.css's, larger). */
  .switch {
    position: relative;
    flex: none;
    width: 59px;
    height: var(--target);
    margin-right: -4px;
    padding: 0;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    cursor: pointer;
  }
  .switch::before {
    content: '';
    position: absolute;
    left: 4px;
    top: calc(50% - 15.5px);
    width: 51px;
    height: 31px;
    border-radius: 16px;
    background: rgba(var(--fg-rgb), 0.16);
    transition: background-color 0.2s;
  }
  .switch::after {
    content: '';
    position: absolute;
    top: calc(50% - 13.5px);
    left: 6px;
    width: 27px;
    height: 27px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, calc(0.45 * var(--shade) + 0.1));
    transition: left 0.25s var(--ease);
  }
  .switch[aria-checked='true']::before {
    background: color-mix(in oklch, var(--p) 72%, black);
  }
  .switch[aria-checked='true']::after {
    left: 26px;
  }
  .switch:disabled {
    opacity: 0.38;
    cursor: default;
  }
  .switch:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 0;
  }
  .foot {
    margin: 0;
    padding: 8px 4px 0;
    font-size: var(--small);
    color: var(--muted);
    line-height: 1.4;
  }
  .note {
    margin: 8px 0 0;
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    border-radius: var(--r-m);
    font-size: 13.5px;
    line-height: 1.4;
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
  }
  .note :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--muted);
  }
  .note code {
    font-family: var(--mono);
    font-size: 0.88em;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .note.bad {
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--text);
  }

  /* The question before turning on: a sheet over the screen. */
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 13;
    background: var(--scrim);
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 14;
    max-width: 600px;
    max-height: 92%;
    margin: 0 auto;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--raise);
    border-radius: 18px 18px 0 0;
    box-shadow:
      inset 0 1px 0 var(--line-2),
      0 -20px 50px -12px rgba(0, 0, 0, calc(0.6 * var(--shade)));
    padding: 0 calc(var(--gut) + var(--safe-right)) calc(12px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    outline: none;
  }
  .grab {
    display: block;
    width: 38px;
    height: 5px;
    border-radius: 3px;
    background: var(--line-3);
    margin: 8px auto 8px;
  }
  .sheet h2 {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 19px;
    font-weight: 680;
    letter-spacing: -0.015em;
  }
  .lead {
    margin: 8px 0 16px;
    color: var(--soft);
  }
  .implies {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .implies li {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
    line-height: 1.42;
    color: var(--soft);
  }
  .implies li :global(svg) {
    margin-top: 1px;
    color: var(--p-ink);
  }
  .implies b {
    display: block;
    color: var(--text);
    font-weight: 620;
  }
  .acts {
    display: flex;
    gap: 8px;
    margin-top: 18px;
  }
  .btn {
    flex: 1;
    min-height: calc(var(--target) + 4px);
    border: 0;
    border-radius: var(--r-m);
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: inherit;
    font-weight: 620;
    cursor: pointer;
  }
  .btn.pri {
    background: var(--primary);
    color: var(--on-primary);
    box-shadow: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .switch::before,
    .switch::after {
      transition: none;
    }
  }
</style>

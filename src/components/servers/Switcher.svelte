<script lang="ts">
  // L'aiguillage (ESC-732, direction A of docs/SERVER-UX.md § 5, 6 and 11; the comps are design/server-2-3/captures/a-*):
  // opened by the machine of the title bar or by `Ctrl+²`, a lane per space — its plate, its name, « Ici » for the one
  // the window is on, what waits there, its way (this computer, or its address and its latency, « reconnexion » while
  // cut), its projects, its shortcut and « Fenêtre » — with its first two requests. It never answers them (S8): `Entrée`
  // goes to the space, `Ctrl+Entrée` opens it in its own window, `Échap` closes it and gives the focus back to the
  // machine. A space whose policy denies the aggregate view gives its numbers alone (safeguard 2).
  import { onMount } from 'svelte';
  import { connection } from '../../lib/connection.svelte';
  import { t } from '../../lib/i18n';
  import { IS_MAC, keyLabel } from '../../lib/platform';
  import { initials } from '../../lib/project-rail';
  import { openConnect } from '../../lib/servers.svelte';
  import {
    countsOnly,
    glanceOf,
    goToSpace,
    openWindow,
    spaceList,
    spacesState,
    stateOf,
    waitingEverywhere,
    waitingIn,
    waitsOf,
    type Space,
  } from '../../lib/spaces.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import SpacePlate from './SpacePlate.svelte';

  let {
    anchor,
    onclose,
  }: {
    /** The machine of the title bar: the switcher opens under it, and its clicks are its own. */
    anchor: HTMLElement | undefined;
    /** Closed; `back`: the focus goes back to the machine (`Échap`). */
    onclose: (back: boolean) => void;
  } = $props();

  const list = $derived(spaceList());
  /** The lane chosen by the arrows: the space after the one the window is on, so that `Ctrl+²` `Entrée` goes there. */
  let active = $state(0);
  let box = $state<HTMLElement>();
  let lanes = $state<HTMLElement>();
  let busy = $state(false);
  let place = $state({ left: 52, top: 42 });

  /** « Alt 2 », « ⌃2 ». */
  const keyOf = (s: Space) => (IS_MAC ? `⌃${s.index}` : `Alt ${s.index}`);
  const switchKey = IS_MAC ? '⌃ ²' : 'Ctrl ²';
  const kbd = (s: string) => keyLabel(s).split('+').join(' ');
  const waitPill = (n: number) => (n === 1 ? t('spaces.waits.one') : t('spaces.waits.many', { n }));
  const optionId = (s: Space) => `switcher-${s.id}`;

  onMount(() => {
    const cur = list.findIndex((s) => s.current);
    active = list.length > 1 ? (cur + 1) % list.length : 0;
    if (anchor) {
      const r = anchor.getBoundingClientRect();
      place = { left: Math.max(8, r.left - 4), top: r.bottom + 6 };
    }
    lanes?.focus();
    const outside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target || box?.contains(target) || anchor?.contains(target)) return;
      onclose(false);
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  // The lane chosen stays in view (five spaces at 728 px).
  $effect(() => {
    const id = list[active] ? optionId(list[active]) : null;
    if (id) document.getElementById(id)?.scrollIntoView?.({ block: 'nearest' });
  });

  async function go(s: Space) {
    if (busy) return;
    onclose(false);
    if (s.current) return;
    busy = true;
    try {
      // Refused (revoked, another version…): Réglages › Serveurs says why.
      if (await goToSpace(s.id)) app.modal = { kind: 'settings', page: 'servers' };
    } finally {
      busy = false;
    }
  }

  function inWindow(s: Space) {
    onclose(false);
    void openWindow(s.id);
  }

  function onLanesKey(e: KeyboardEvent) {
    const n = list.length;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      active = (active + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      active = e.key === 'Home' ? 0 : n - 1;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const s = list[active];
      if (!s) return;
      if ((e.ctrlKey || e.metaKey) && !s.current) inWindow(s);
      else void go(s);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
    }
  }

  /** A click on a lane goes to its space (its « Fenêtre » button has its own). */
  function onLanesClick(e: MouseEvent) {
    const lane = (e.target as HTMLElement).closest<HTMLElement>('[role="option"]');
    const s = list.find((x) => x.id === lane?.dataset.space);
    if (s) void go(s);
  }

  function hostLine(s: Space): { latency: number | null; cut: boolean } {
    const cut = stateOf(s) !== 'open';
    const latency = s.current ? connection.latency : (spacesState.watched[s.id]?.conn.latency ?? null);
    return { latency, cut };
  }

  function optionLabel(s: Space): string {
    const n = waitingIn(s);
    const state = stateOf(s) !== 'open' ? t('servers.reconnecting') : n ? waitPill(n) : t('spaces.switcher.nothing');
    return t('spaces.switcher.option', { name: s.current ? `${s.name} (${t('spaces.switcher.here')})` : s.name, state, key: keyOf(s) });
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="switcher"
  role="dialog"
  aria-label={t('spaces.switcher.label')}
  tabindex="-1"
  bind:this={box}
  style:left="{place.left}px"
  style:top="{place.top}px"
  onkeydown={onKey}
  data-testid="switcher"
>
  <div class="sh">
    <Icon name="swap" size={14} />
    <b>{t('spaces.switcher.title')}</b>
    <span class="muted">· {t('spaces.switcher.waiting', { count: waitingEverywhere() })}</span>
    <span class="sp"></span>
    <kbd>{switchKey}</kbd>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="lanes"
    role="listbox"
    tabindex="0"
    aria-label={t('spaces.switcher.title')}
    aria-activedescendant={list[active] ? optionId(list[active]) : undefined}
    bind:this={lanes}
    onkeydown={onLanesKey}
    onclick={onLanesClick}
  >
    {#each list as s, i (s.id)}
      {@const g = glanceOf(s)}
      {@const n = waitingIn(s)}
      {@const way = hostLine(s)}
      {@const counts = !s.current && countsOnly(s, g)}
      {@const waits = g && !counts ? waitsOf(g) : []}
      <div
        class="lane"
        class:cur={s.current}
        class:sel={i === active}
        class:cut={way.cut}
        id={optionId(s)}
        role="option"
        tabindex="-1"
        aria-selected={i === active}
        aria-current={s.current ? 'true' : undefined}
        aria-label={optionLabel(s)}
        aria-keyshortcuts={IS_MAC ? `Control+${s.index}` : `Alt+${s.index}`}
        onpointermove={() => (active = i)}
        data-testid="switcher-lane"
        data-space={s.id}
      >
        <SpacePlate name={s.name} here={s.here} cut={way.cut} size={36} />
        <div class="who">
          <span class="nm">
            <b>{s.name}</b>
            {#if s.current}<span class="tag">{t('spaces.switcher.here')}</span>{/if}
            {#if n > 0}<span class="tag wt" data-testid="lane-count">{waitPill(n)}</span>{/if}
          </span>
          <span class="st">
            {#if s.here}
              <Icon name="monitor" size={12} /><span class="ell">{s.host ? `${s.host} · ` : ''}{t('spaces.switcher.onHere')}</span>
            {:else}
              <Icon name="tunnel" size={12} /><span class="ell">{t('spaces.switcher.address', { host: s.address || s.host })}</span>
              {#if way.cut}
                <span class="re"><Icon name="refresh" size={11} />{t('servers.reconnecting')}</span>
              {:else if way.latency != null}
                · <i class="ok" aria-hidden="true"></i>{t('spaces.switcher.latency', { ms: way.latency })}
              {/if}
            {/if}
          </span>
        </div>
        <span class="right">
          {#if g?.projects.length}
            <span class="tiles" aria-hidden="true">
              {#each g.projects.slice(0, 5) as p (p.id)}<i style:background={p.color}>{initials(p.name)}</i>{/each}
            </span>
          {/if}
          {#if !s.current}
            <button
              class="btn sm ghost win"
              tabindex="-1"
              aria-label={t('spaces.switcher.windowLabel', { name: s.name })}
              onclick={(e) => {
                e.stopPropagation();
                inWindow(s);
              }}
            >
              <Icon name="ext" size={12} />{t('spaces.switcher.window')}
            </button>
          {/if}
          <kbd>{keyOf(s)}</kbd>
        </span>
        {#if counts && g}
          <div class="waits counts" data-testid="lane-counts">
            <span>{t('spaces.counts', { waiting: g.waiting, running: g.running })}</span>
            <span class="why">{t('spaces.countsWhy', { name: s.name })}</span>
          </div>
        {:else if waits.length}
          <div class="waits">
            {#each waits as w (w.key)}
              <span class="w" data-testid="lane-wait">
                <i class="pd" style:background={w.color} aria-hidden="true"></i>
                <span class="k">{w.kind}</span>
                <span class="ell">{[w.project, w.agent, w.text].filter(Boolean).join(' · ')}</span>
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </div>
  <div class="sf">
    <button
      class="btn sm"
      onclick={() => {
        onclose(false);
        openConnect();
      }}
    >
      <Icon name="plus" size={12} />{t('servers.connect')}
    </button>
    <button
      class="btn sm ghost"
      onclick={() => {
        onclose(false);
        app.modal = { kind: 'settings', page: 'servers' };
      }}
    >
      <Icon name="sliders" size={12} />{t('spaces.switcher.manage')}
    </button>
    <span class="hint" aria-hidden="true">
      <kbd>↑</kbd><kbd>↓</kbd>
      {t('spaces.switcher.choose')} · <kbd>{kbd('Enter')}</kbd>
      {t('spaces.switcher.open')} · <kbd>{kbd('Ctrl+Enter')}</kbd>
      {t('spaces.switcher.inWindow')}
    </span>
  </div>
</div>

<style>
  .switcher {
    position: fixed;
    z-index: 80;
    width: min(820px, calc(100vw - 104px));
    max-height: calc(100vh - 64px);
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    overflow: hidden;
    border-radius: 14px;
    background: var(--panel);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 18px 48px -10px rgba(0, 0, 0, calc(0.8 * var(--shade)));
    animation: ccFadeIn 0.16s var(--ease);
    outline: none;
  }
  .sh {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    color: var(--text);
    font-size: 13px;
  }
  .sh b {
    font-size: 13.5px;
    font-weight: 640;
  }
  .sh :global(.icon) {
    color: var(--muted);
  }
  .muted {
    color: var(--muted);
  }
  .sp {
    flex: 1;
  }
  .lanes {
    min-height: 0;
    overflow-y: auto;
    outline: none;
    overscroll-behavior: contain;
  }
  .lane {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px 14px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    cursor: pointer;
  }
  .lane.cur {
    background: rgba(var(--fg-rgb), 0.035);
  }
  .lane.sel {
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  /* The lane chosen by the keyboard, while the list has the focus: the focus ring of the app on it. */
  .lanes:focus-visible .lane.sel {
    box-shadow: inset 0 0 0 2px var(--p-ink);
  }
  .who {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .nm {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .nm b {
    overflow: hidden;
    font-size: 14px;
    font-weight: 650;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    flex: none;
    padding: 2px 6px;
    border-radius: 6px;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 600;
    box-shadow: inset 0 0 0 1px var(--line-2);
    white-space: nowrap;
  }
  .tag.wt {
    color: var(--wait);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .st {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }
  .st :global(.icon) {
    flex: none;
  }
  .ok {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--run);
  }
  .re {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--wait);
    font-weight: 600;
  }
  .lane.cut .nm b {
    color: var(--wait);
  }
  .ell {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .right {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tiles {
    display: flex;
    gap: 5px;
  }
  .tiles i {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 5px;
    color: var(--on-tile);
    font: 700 8.5px/1 var(--font);
    font-style: normal;
  }
  .btn.sm {
    --control-h: var(--control-h-sm);
    --control-pad: var(--control-pad-sm);
    padding: 0 9px;
  }
  .waits {
    grid-column: 2 / -1;
    display: grid;
    gap: 4px;
    min-width: 0;
    margin-top: 4px;
  }
  .w {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--soft);
    font-size: 12.5px;
    white-space: nowrap;
  }
  .w .k {
    flex: none;
    color: var(--wait);
    font-weight: 600;
  }
  .pd {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2.5px;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    color: var(--soft);
    font-size: 12.5px;
  }
  .counts .why {
    color: var(--muted);
  }
  .sf {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
  }
  .hint {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-left: auto;
    color: var(--muted);
    font-size: 11.5px;
  }
  /* At 1024, the lanes keep their name, their way and their requests: the projects and « Fenêtre » leave
     (`Ctrl+Entrée` still opens a window). */
  @media (max-width: 1100px) {
    .tiles,
    .win {
      display: none;
    }
  }
</style>

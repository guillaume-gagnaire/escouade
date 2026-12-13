<script lang="ts">
  // The machine, first word of the title bar (ESC-537, then ESC-732: direction A « l'aiguillage », docs/SERVER-UX.md
  // § 4, 5, 6 and 11). From two spaces on, in the main window, it is the button of the switcher: its plate, its name, its
  // address (not at 1024), amber with « reconnexion » while cut, and the number of what waits in the other spaces; a
  // click or `Ctrl+²` opens the switcher, `Échap` brings the focus back here. Its tooltip details that number space by
  // space, its right click opens the space's menu (the two borrowings from C). In a space's own window, it only says
  // the machine (`status`). On « Partout », it says « Tous les espaces ».
  import { connection } from '../../lib/connection.svelte';
  import { t } from '../../lib/i18n';
  import { menu, type MenuItem } from '../../lib/menu.svelte';
  import { IS_MAC } from '../../lib/platform';
  import {
    goToSpace,
    openWindow,
    retrySpace,
    spaceList,
    spacesShown,
    stateOf,
    switcher,
    waitingElsewhere,
    waitingIn,
    type Space,
  } from '../../lib/spaces.svelte';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import Icon from '../Icon.svelte';
  import SpacePlate from './SpacePlate.svelte';
  import Switcher from './Switcher.svelte';

  let { everywhere = false }: { everywhere?: boolean } = $props();

  let button = $state<HTMLButtonElement>();
  const server = $derived(connection.server);
  const cut = $derived(server !== null && connection.state !== 'open');
  const name = $derived(server ? server.name : t('servers.thisComputer'));
  const switching = $derived(spacesShown());
  const elsewhere = $derived(switching ? waitingElsewhere() : 0);
  const switchKey = IS_MAC ? '⌃²' : 'Ctrl+²';
  const keyOf = (s: Space) => (IS_MAC ? `⌃${s.index}` : `Alt ${s.index}`);

  /** The tooltip: what waits in each other space, then the key. Gone while the switcher is open. */
  const tipContent = $derived.by(() => {
    if (switcher.open) return '';
    const rows = spaceList()
      .filter((s) => !s.current && waitingIn(s) > 0)
      .map((s) => ({
        icon: s.here ? ('monitor' as const) : ('server' as const),
        text: `${s.name} · ${waitingIn(s) === 1 ? t('spaces.waits.one') : t('spaces.waits.many', { n: waitingIn(s) })}`,
      }));
    return { title: name, rows: [...rows, t('spaces.machineTip', { key: IS_MAC ? '⌃ ²' : 'Ctrl ²' })], aria: false };
  });

  function close(back: boolean) {
    switcher.open = false;
    if (back) button?.focus();
  }

  /** The menu of a space (right click, or the menu key): in its own window, « Réessayer » while cut, its settings, removing it. */
  function items(): MenuItem[] {
    const list = spaceList();
    const here = list.find((s) => s.current) ?? list[0];
    const out: MenuItem[] = list
      .filter((s) => !s.current)
      .map((s) => ({ label: t('spaces.menu.go', { name: s.name }), icon: 'right' as const, hint: keyOf(s), onClick: () => void goTo(s) }));
    if (out.length) out.push({ label: '', separator: true });
    if (!here.here && stateOf(here) !== 'open')
      out.push({ label: t('spaces.menu.retry'), icon: 'refresh', onClick: () => void retrySpace(here.id) });
    if (!here.here)
      out.push({
        label: t('spaces.menu.settings', { name: here.name }),
        icon: 'sliders',
        onClick: () => (app.modal = { kind: 'settings', page: 'devices' }),
      });
    out.push({ label: t('spaces.switcher.manage'), icon: 'server', onClick: () => (app.modal = { kind: 'settings', page: 'servers' }) });
    for (const s of list.filter((x) => !x.current))
      out.push({ label: `${t('spaces.menu.window')} · ${s.name}`, icon: 'ext', onClick: () => void openWindow(s.id) });
    if (!here.here) {
      out.push({ label: '', separator: true });
      out.push({
        label: t('spaces.menu.remove', { name: here.name }),
        icon: 'trash',
        danger: true,
        onClick: () => (app.modal = { kind: 'settings', page: 'servers' }),
      });
    }
    return out;
  }

  async function goTo(s: Space) {
    if (await goToSpace(s.id)) app.modal = { kind: 'settings', page: 'servers' };
  }

  function openMenu(e: MouseEvent | KeyboardEvent) {
    e.preventDefault();
    switcher.open = false;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu.open = { x: r.left, y: r.bottom + 6, items: items(), keyboard: e instanceof KeyboardEvent };
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) openMenu(e);
  }
</script>

{#if switching}
  <button
    class="machine"
    class:cut={cut && !everywhere}
    class:open={switcher.open}
    bind:this={button}
    aria-haspopup="dialog"
    aria-expanded={switcher.open}
    aria-keyshortcuts="Control+Backquote"
    aria-label={t('spaces.machine', { name: everywhere ? t('spaces.all') : name, count: elsewhere, key: switchKey })}
    use:tip={tipContent}
    onclick={() => (switcher.open = !switcher.open)}
    oncontextmenu={openMenu}
    onkeydown={onKey}
    data-testid="title-machine"
    data-space={server?.id ?? 'here'}
  >
    {#if everywhere}
      <Icon name="overview" size={13} /><b>{t('spaces.all')}</b>
    {:else}
      <SpacePlate name={server?.name ?? ''} here={!server} {cut} size={20} />
      <b>{name}</b>
      {#if server}<span class="host">{server.address}</span>{/if}
      {#if cut && connection.state !== 'refused'}<span class="re"><Icon name="refresh" size={11} />{t('servers.reconnecting')}</span>{/if}
    {/if}
    {#if elsewhere > 0}<span class="else" data-testid="title-machine-else">{elsewhere}</span>{/if}
    <span class="chev"><Icon name="down" size={13} /></span>
  </button>
  {#if switcher.open}<Switcher anchor={button} onclose={close} />{/if}
{:else if everywhere}
  <span class="machine still" role="status" data-testid="title-machine"><Icon name="overview" size={13} /><b>{t('spaces.all')}</b></span>
{:else}
  <!-- A space's own window: the machine is said, there is nothing to switch to from here. -->
  <span
    class="machine still"
    class:cut
    role="status"
    aria-label={t('servers.machineLabel', { name })}
    data-testid="title-machine"
    data-space={server?.id ?? 'here'}
  >
    <SpacePlate name={server?.name ?? ''} here={!server} {cut} size={20} />
    <b>{name}</b>
    {#if server}<span class="host">{server.address}</span>{/if}
    {#if cut && connection.state !== 'refused'}<span class="re"><Icon name="refresh" size={11} />{t('servers.reconnecting')}</span>{/if}
  </span>
{/if}

<style>
  /* The machine (ESC-537, A of ESC-732): the space's plate and name, its address; amber while cut. */
  .machine {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    height: 30px;
    margin-left: 2px;
    padding: 0 7px 0 5px;
    border: none;
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: 500 13px/1 var(--font);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 0.15s,
      box-shadow 0.15s;
  }
  .machine.still {
    padding-right: 9px;
    background: transparent;
    cursor: default;
  }
  button.machine:hover,
  .machine.open {
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  button.machine:focus-visible {
    outline: none;
    box-shadow:
      inset 0 0 0 1px var(--line-3),
      0 0 0 2px var(--p-ink);
  }
  .machine b {
    font-weight: 620;
  }
  .machine :global(.icon) {
    color: var(--muted);
  }
  .host {
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }
  .machine.cut {
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .machine.cut b,
  .machine.cut .re,
  .machine.cut :global(.re .icon) {
    color: var(--wait);
  }
  .re {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    font-weight: 600;
  }
  /* What waits in the other spaces: the amber of « en attente », a number and a ring, never the colour alone. */
  .else {
    display: inline-grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    padding: 0 6px;
    border-radius: 9px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--wait);
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .chev {
    display: inline-flex;
  }
  @media (prefers-reduced-motion: no-preference) {
    .chev {
      transition: transform 0.15s var(--ease);
    }
    .machine.open .chev {
      transform: rotate(180deg);
    }
  }
  /* At 1024, the host leaves the bar: the plate and the name stay (§ 11). */
  @media (max-width: 1100px) {
    .host {
      display: none;
    }
  }
</style>

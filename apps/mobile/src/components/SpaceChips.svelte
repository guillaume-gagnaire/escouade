<script lang="ts">
  // The chips of the spaces (MO-1, direction B): « Partout » and each space, its plate and what waits there; a space
  // that is cut says it (an icon and a word for a screen reader, never the colour alone). One chip at a time: the
  // thread and the agents show its spaces.
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import { unfold } from '../lib/nav.svelte';
  import { ALL, phone, stateOf, waitingIn } from '../lib/phone-spaces.svelte';

  /** Another chip: the thread of other spaces, every line folded. */
  function show(filter: string) {
    if (phone.filter !== filter) unfold(null);
    phone.filter = filter;
  }

  const total = $derived(phone.spaces.reduce((n, s) => n + waitingIn(s), 0));

  function labelOf(s: (typeof phone.spaces)[number]): string {
    const state = stateOf(s);
    if (state === 'cut' || state === 'refused') return t('mobile.spaces.chipCut', { name: s.name });
    if (state === 'connecting') return t('mobile.spaces.chipConnecting', { name: s.name });
    return t('mobile.spaces.chip', { name: s.name, count: waitingIn(s) });
  }
</script>

<div class="chips" role="radiogroup" aria-label={t('mobile.spaces.label')}>
  <button
    type="button"
    role="radio"
    class="chip"
    aria-checked={phone.filter === ALL}
    aria-label={t('mobile.spaces.everywhereLabel', { count: total })}
    onclick={() => show(ALL)}
  >
    {t('mobile.spaces.everywhere')} <span class="c">{total}</span>
  </button>
  {#each phone.spaces as s (s.id)}
    {@const state = stateOf(s)}
    {@const cut = state === 'cut' || state === 'refused'}
    <button
      type="button"
      role="radio"
      class="chip"
      class:cut
      class:connecting={state === 'connecting'}
      data-space={s.id}
      data-state={state}
      aria-checked={phone.filter === s.id}
      aria-label={labelOf(s)}
      onclick={() => show(s.id)}
    >
      <SpacePlate name={s.name} here={s.here} {cut} size={18} />
      <span class="name">{s.name}</span>
      {#if cut}<Icon name="unlink" size={14} />{:else if state === 'open'}<span class="c">{waitingIn(s)}</span>{/if}
    </button>
  {/each}
</div>

<style>
  /* Underlined tabs (ESC-838), as the desktop's Git and settings tabs: the chosen one in ink, a 2 px line in the
     project's ink under it; never a filled pill. */
  .chips {
    display: flex;
    gap: 2px;
    overflow-x: auto;
    margin: 2px calc(-1 * var(--gut)) 0;
    padding: 0 calc(var(--gut) - 10px);
    scrollbar-width: none;
    scroll-padding-inline: var(--gut);
  }
  .chips::-webkit-scrollbar {
    display: none;
  }
  .chip {
    position: relative;
    flex: none;
    min-height: var(--target);
    border: 0;
    border-radius: 8px 8px 0 0;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    font-weight: 550;
    white-space: nowrap;
    cursor: pointer;
  }
  .chip:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .chip[aria-checked='true'] {
    color: var(--text);
  }
  .chip[aria-checked='true']::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 0;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: var(--p-ink);
  }
  .c {
    font-variant-numeric: tabular-nums;
    font-weight: 500;
    color: var(--muted);
  }
  .chip.cut {
    color: var(--wait-ink);
  }
  .chip.connecting .name {
    opacity: 0.6;
  }
</style>

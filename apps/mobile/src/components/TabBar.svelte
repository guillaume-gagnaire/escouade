<script lang="ts">
  // The tabs of direction B (MO-1), at the bottom, above the system's gesture bar: À toi (what waits, its count in
  // amber), Agents, Kanban, and Réglages (ESC-835: an amber dot, and its name for a screen reader, while a space is
  // unreachable or refuses this phone).
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import type { IconName } from '$shared/lib/icons';
  import { goTab, nav, TABS, type Tab } from '../lib/nav.svelte';
  import { phone, stateOf, waitingIn } from '../lib/phone-spaces.svelte';

  const ICON: Record<Tab, IconName> = { inbox: 'inbox', agents: 'agents', kanban: 'kanban', settings: 'sliders' };
  const waiting = $derived(phone.spaces.reduce((n, s) => n + waitingIn(s), 0));
  const cut = $derived(phone.spaces.filter((s) => ['cut', 'refused'].includes(stateOf(s))).length);

  function label(tab: Tab): string {
    if (tab === 'inbox' && waiting) return t('mobile.tabs.inboxWaiting', { count: waiting });
    if (tab === 'settings' && cut) return t('mobile.tabs.settingsCut', { count: cut });
    return t(`mobile.tabs.${tab}`);
  }

  /** The arrows move between the tabs, as a tab list does. */
  function onKey(e: KeyboardEvent, i: number) {
    const to = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : null;
    if (to === null) return;
    e.preventDefault();
    const tab = TABS[(to + TABS.length) % TABS.length];
    goTab(tab);
    document.getElementById(`tab-${tab}`)?.focus();
  }
</script>

<nav class="bar">
  <div class="tabs" role="tablist" aria-label={t('mobile.tabs.label')}>
    {#each TABS as tab, i (tab)}
      <button
        type="button"
        role="tab"
        id="tab-{tab}"
        aria-selected={nav.tab === tab}
        aria-controls="panel"
        aria-label={label(tab)}
        tabindex={nav.tab === tab ? 0 : -1}
        onclick={() => goTab(tab)}
        onkeydown={(e) => onKey(e, i)}
      >
        <span class="ic">
          <Icon name={ICON[tab]} size={22} />
          {#if tab === 'inbox' && waiting}<span class="badge" aria-hidden="true">{waiting}</span>{/if}
          {#if tab === 'settings' && cut}<span class="dot" aria-hidden="true" data-testid="settings-dot"></span>{/if}
        </span>
        <span class="lb" aria-hidden="true">{t(`mobile.tabs.${tab}`)}</span>
      </button>
    {/each}
  </div>
</nav>

<style>
  .bar {
    flex: none;
    background: var(--frame);
    box-shadow: inset 0 1px 0 var(--line);
    padding: 4px calc(6px + var(--safe-right)) var(--safe-bottom) calc(6px + var(--safe-left));
  }
  .tabs {
    display: flex;
    gap: var(--gap-target);
  }
  button {
    position: relative;
    flex: 1;
    min-width: var(--target);
    min-height: max(var(--target), var(--tabbar) - 4px);
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 3px;
    color: var(--muted);
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  button[aria-selected='true'] {
    color: var(--text);
  }
  /* The tab shown (ESC-838): its word in ink and a line of the project's ink above it, as the desktop's underlined tabs. */
  button[aria-selected='true']::before {
    content: '';
    position: absolute;
    top: -4px;
    left: 28%;
    right: 28%;
    height: 2px;
    border-radius: 0 0 2px 2px;
    background: var(--p-ink);
  }
  .ic {
    position: relative;
  }
  .lb {
    font-size: 12px;
    font-weight: 550;
  }
  .dot {
    position: absolute;
    top: -2px;
    right: -3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--wait);
    box-shadow: 0 0 0 2px var(--frame);
  }
  .badge {
    position: absolute;
    top: -6px;
    left: calc(100% - 4px);
    min-width: 19px;
    height: 19px;
    padding: 0 5px;
    border-radius: 10px;
    background: var(--wait);
    color: var(--on-wait);
    font-size: 11.5px;
    font-weight: 700;
    display: inline-grid;
    place-items: center;
    font-variant-numeric: tabular-nums;
  }
</style>

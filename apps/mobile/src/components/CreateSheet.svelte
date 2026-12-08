<script lang="ts">
  // The sheet of the header's « + » (MO-1, MO-10, docs/MOBILE.md § 3.12): what the phone creates, and nothing else
  // (ESC-835: the spaces, their car mode and the pairing live in « Réglages »). A project on a server, an agent and its
  // first message (MO-10), a dictated ticket (MO-11): each opens its screen. The system's back, the scrim, Échap and
  // « Fermer » close it; the focus comes back to the « + ».
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import type { IconName } from '$shared/lib/icons';
  import { serves } from '$shared/lib/connection.svelte';
  import { closeSheet, openSheet } from '../lib/nav.svelte';
  import { phone } from '../lib/phone-spaces.svelte';

  let sheet = $state<HTMLElement>();
  // « Nouveau projet » and « Nouvel agent » open their screen (MO-10), « Nouveau ticket » its own (MO-11).
  // Each with the command it makes with: shown when a space serves it, or none says (ESC-834: a core of before it hides it).
  const ITEMS: { icon: IconName; title: 'project' | 'agent' | 'ticket'; sheet: 'newProject' | 'newAgent' | 'ticket'; cmd: string }[] = [
    { icon: 'folder-plus', title: 'project', sheet: 'newProject', cmd: 'clone_start' },
    { icon: 'agents', title: 'agent', sheet: 'newAgent', cmd: 'agent_launch' },
    { icon: 'mic', title: 'ticket', sheet: 'ticket', cmd: 'ticket_create' },
  ];
  const items = $derived(ITEMS.filter((i) => !phone.spaces.length || phone.spaces.some((s) => serves(s.conn, i.cmd))));

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    sheet?.focus();
    return () => before?.focus?.();
  });

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') closeSheet();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" aria-hidden="true" onclick={closeSheet}></div>
<div class="sheet" role="dialog" aria-modal="true" aria-labelledby="create-title" tabindex="-1" bind:this={sheet} onkeydown={onKey}>
  <span class="grab" aria-hidden="true"></span>
  <div class="hd">
    <h2 id="create-title">{t('mobile.create.title')}</h2>
    <button type="button" class="close" onclick={closeSheet}>{t('mobile.create.close')}</button>
  </div>
  <ul class="grp">
    {#each items as item (item.title)}
      <li>
        <button type="button" class="it" onclick={() => openSheet(item.sheet)}>
          <span class="k" aria-hidden="true"><Icon name={item.icon} size={18} /></span>
          <span class="tx">
            <span class="tt">{t(`mobile.create.${item.title}`)}</span>
            <span class="ht">{t(`mobile.create.${item.title}Hint`)}</span>
          </span>
          <span class="go" aria-hidden="true"><Icon name="right" size={16} /></span>
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
    background: var(--scrim);
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 11;
    max-width: 600px;
    margin: 0 auto;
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
    margin: 8px auto 4px;
  }
  .hd {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 680;
    letter-spacing: -0.015em;
  }
  .close {
    min-height: var(--target);
    padding: 0 12px;
    margin-right: -12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--p-ink);
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .grp {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    border-radius: var(--r-l);
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line);
    overflow: hidden;
  }
  li {
    position: relative;
  }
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
  .it:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
    border-radius: var(--r-l);
  }
  .k {
    width: 36px;
    height: 36px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--muted);
  }
  .tx {
    flex: 1;
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .tt {
    font-weight: 620;
  }
  .ht {
    font-size: var(--small);
    line-height: 1.38;
    color: var(--muted);
  }
  .go {
    flex: none;
    display: grid;
    color: var(--muted);
  }
</style>

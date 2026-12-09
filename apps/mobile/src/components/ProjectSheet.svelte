<script lang="ts">
  // The sheet of the projects (MO-7): each space that said its projects, its plate and name, then its projects; the one
  // shown is checked. Touched, a project is shown and the sheet closes. The system's back, the scrim and « Fermer »
  // close it.
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { fInt } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import { choose, kanban } from '../lib/board.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import { phone } from '../lib/phone-spaces.svelte';

  let sheet = $state<HTMLElement>();
  const spaces = $derived(phone.spaces.filter((s) => kanban.lists[s.id]?.length));

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    sheet?.focus();
    return () => before?.focus?.();
  });

  function pick(space: string, project: string) {
    choose({ space, project });
    closeSheet();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" aria-hidden="true" onclick={closeSheet}></div>
<div
  class="sheet"
  role="dialog"
  aria-modal="true"
  aria-labelledby="projects-title"
  tabindex="-1"
  bind:this={sheet}
  onkeydown={(e) => e.key === 'Escape' && closeSheet()}
>
  <span class="grab" aria-hidden="true"></span>
  <div class="hd">
    <h2 id="projects-title">{t('mobile.kanban.projects')}</h2>
    <button type="button" class="close" onclick={closeSheet}>{t('mobile.kanban.close')}</button>
  </div>
  <div class="list">
    {#each spaces as s (s.id)}
      <h3>
        <SpacePlate name={s.name} here={s.here} size={18} /><span class="sn">{s.name}</span><span class="n">
          {fInt(kanban.lists[s.id].length)}
        </span>
      </h3>
      <ul class="mk-rows">
        {#each kanban.lists[s.id] as p (p.id)}
          {@const current = kanban.choice?.space === s.id && kanban.choice?.project === p.id}
          <li>
            <button type="button" class="mk-choice" aria-current={current ? 'true' : undefined} onclick={() => pick(s.id, p.id)}>
              <i class="dot" style:background={p.color} aria-hidden="true"></i>
              <span class="nm">{p.name}</span>
              {#if current}<span class="on" aria-hidden="true"><Icon name="check" size={16} />{t('mobile.kanban.shown')}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  </div>
</div>

<style>
  /* ESC-842, direction B: a sheet raised from the bottom; its title at a tab's size; each space a group in small
     capitals with its plate and its count; its projects as rows the whole width, in fixed columns (the project's colour,
     its name, « affiché » on the one shown, in the teint's ink). */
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
    max-height: 80%;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    background: var(--raise);
    border-radius: var(--r-l) var(--r-l) 0 0;
    box-shadow:
      inset 0 1px 0 var(--line-2),
      var(--rise);
    padding: 0 calc(var(--gut) + var(--safe-right)) calc(12px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    outline: none;
  }
  .grab {
    display: block;
    flex: none;
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--line-3);
    margin: 8px auto 2px;
  }
  .hd {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 4px;
  }
  h2 {
    margin: 0;
    font-size: var(--title);
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .close {
    min-height: var(--target);
    padding: 0 12px;
    margin-right: -6px;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: var(--p-ink);
    font: inherit;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .close:active {
    background: var(--hover);
  }
  .close:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .list {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    margin: 0 calc(-1 * var(--gut));
    padding: 0 var(--gut);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 calc(-1 * var(--gut));
    padding: 16px var(--gut) 7px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .sn {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .n {
    font-variant-numeric: tabular-nums;
  }
  .n::before {
    content: '·';
    margin-right: 6px;
  }
  .mk-choice {
    font-weight: 600;
  }
  .mk-choice[aria-current='true'] {
    background: color-mix(in oklch, var(--p) 7%, transparent);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .nm {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .on {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--meta);
    font-weight: 550;
    color: var(--p-ink);
  }
</style>

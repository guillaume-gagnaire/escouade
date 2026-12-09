<script lang="ts">
  // The frame of a creation from the « + » (MO-10, docs/MOBILE.md § 3.12; ESC-841, direction B of
  // design/mobile-style-2-3/): over the whole screen, its header on the frame lit by Escouade's teal (its title at the
  // tab's scale, what it is made in under it, « Annuler » where the « + » was), its fields on the sheet below a hairline,
  // and its main gesture on the frame at the bottom. The system's back and Escape close it as « Annuler » does.
  import { onMount, type Snippet } from 'svelte';
  import { t } from '$shared/lib/i18n';
  import { giveBack } from '../lib/focus';
  import { closeSheet } from '../lib/nav.svelte';

  let { id, title, sub, children, foot }: { id: string; title: string; sub: string; children: Snippet; foot: Snippet } = $props();
  let screen = $state<HTMLElement>();

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    screen?.focus();
    return () => giveBack(before);
  });
</script>

<div
  class="screen m-lit"
  role="dialog"
  aria-modal="true"
  aria-labelledby="{id}-title"
  tabindex="-1"
  bind:this={screen}
  onkeydown={(e) => e.key === 'Escape' && closeSheet()}
>
  <header>
    <div class="ti">
      <h2 id="{id}-title">{title}</h2>
      <span class="sub">{sub}</span>
    </div>
    <button type="button" class="cancel" onclick={closeSheet}>{t('mobile.newProject.cancel')}</button>
  </header>
  <div class="body">{@render children()}</div>
  <footer>{@render foot()}</footer>
</div>

<style>
  .screen {
    position: fixed;
    inset: 0;
    z-index: 12;
    max-width: 600px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    outline: none;
  }
  /* As the tabs' header: the title at 18 px on the left, its line of meta under it, the gesture where the « + » is. */
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: calc(6px + var(--safe-top)) calc(var(--gut) - 6px + var(--safe-right)) 10px calc(var(--gut) + var(--safe-left));
  }
  .ti {
    flex: 1;
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: var(--title);
    font-weight: 600;
    letter-spacing: -0.015em;
    line-height: 1.2;
  }
  .sub {
    font-size: var(--meta);
    color: var(--soft);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cancel {
    flex: none;
    min-height: var(--target);
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: var(--soft);
    font: inherit;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .cancel:active {
    background: var(--hover);
  }
  .cancel:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--panel);
    box-shadow: inset 0 1px 0 var(--line);
    padding: 0 calc(var(--gut) + var(--safe-right)) 20px calc(var(--gut) + var(--safe-left));
    display: grid;
    align-content: start;
    /* A long path or address never widens the column: it is cut inside its field. */
    grid-template-columns: minmax(0, 1fr);
    overflow-x: hidden;
    gap: 8px;
  }
  /* The gesture on the frame, as the conversation's composer. */
  footer {
    flex: none;
    display: flex;
    gap: 10px;
    padding: 10px calc(var(--gut) + var(--safe-right)) calc(10px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 1px 0 var(--line);
  }
</style>

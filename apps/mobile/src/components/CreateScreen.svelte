<script lang="ts">
  // The frame of a creation from the « + » (MO-10, docs/MOBILE.md § 3.12): a sheet over the whole screen, « Annuler » at
  // the top, its title and what it is made in, its fields, and its main gesture at the bottom. The system's back and
  // Escape close it as « Annuler » does.
  import { onMount, type Snippet } from 'svelte';
  import { t } from '$shared/lib/i18n';
  import { closeSheet } from '../lib/nav.svelte';

  let { id, title, sub, children, foot }: { id: string; title: string; sub: string; children: Snippet; foot: Snippet } = $props();
  let screen = $state<HTMLElement>();

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    screen?.focus();
    return () => before?.focus?.();
  });
</script>

<div
  class="screen"
  role="dialog"
  aria-modal="true"
  aria-labelledby="{id}-title"
  tabindex="-1"
  bind:this={screen}
  onkeydown={(e) => e.key === 'Escape' && closeSheet()}
>
  <header>
    <button type="button" class="cancel" onclick={closeSheet}>{t('mobile.newProject.cancel')}</button>
    <div class="ti">
      <h2 id="{id}-title">{title}</h2>
      <span class="sub">{sub}</span>
    </div>
    <span class="pad" aria-hidden="true"></span>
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
    background: var(--panel);
    outline: none;
  }
  header {
    flex: none;
    display: grid;
    grid-template-columns: minmax(72px, 1fr) auto minmax(72px, 1fr);
    align-items: center;
    gap: 6px;
    padding: calc(6px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 6px calc(var(--gut) + var(--safe-left));
  }
  .cancel {
    justify-self: start;
    min-height: var(--target);
    padding: 0 12px;
    margin-left: -12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--soft);
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .ti {
    display: grid;
    justify-items: center;
    min-width: 0;
    text-align: center;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 680;
    letter-spacing: -0.01em;
  }
  .sub {
    font-size: var(--small);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 4px calc(var(--gut) + var(--safe-right)) 16px calc(var(--gut) + var(--safe-left));
    display: grid;
    align-content: start;
    /* A long path or address never widens the column: it is cut inside its field. */
    grid-template-columns: minmax(0, 1fr);
    overflow-x: hidden;
    gap: 8px;
  }
  footer {
    flex: none;
    display: flex;
    gap: 10px;
    padding: 10px calc(var(--gut) + var(--safe-right)) calc(10px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 1px 0 var(--line);
  }
</style>

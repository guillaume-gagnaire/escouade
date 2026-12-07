<script lang="ts">
  // The floating bar of the review of the turn (LR-5, ESC-57; maquette `#fin`, direction A): at the bottom of the editor
  // that follows an agent, « ‹ 3 sur 6 › · 2 à relire · Tout garder ». ‹ › go to the next file to review (Alt+↓ / Alt+↑
  // in the diff); « Tout garder » keeps every file at the hash shown, and accepts the writes the agent waits on, which
  // its name then says (« Tout accepter (2 demandes) »). No key: a « Tout garder » by mistake would review it all.
  import { follow } from '../../lib/follow.svelte';
  import { t } from '../../lib/i18n';
  import { keyLabel } from '../../lib/platform';
  import { reviewing } from '../../lib/reviewing.svelte';
  import { tip } from '../../lib/tip';
  import { position, summary } from '../../lib/turnreview';
  import type { TurnView } from '../../lib/types';
  import Icon from '../Icon.svelte';

  let { agentId, name, view }: { agentId: string; name: string; view: TurnView | null } = $props();

  const s = $derived(summary(view));
  const at = $derived(follow.shown?.agent === agentId ? position(view, follow.shown.path) : 0);
  const asks = $derived(reviewing.asks(agentId));
  const busy = $derived(!!reviewing.busy[`${agentId}\n*\nall`]);
  const keepLabel = $derived(asks ? t('editor.turnList.acceptAll', { count: asks }) : t('editor.turnList.keepAll'));
</script>

<div class="turn-bar" role="toolbar" aria-label={t('editor.turnList.bar', { name })} data-testid="turn-bar">
  {#if s.total}
    <button
      class="nav"
      data-testid="turn-prev"
      aria-label={t('editor.turnList.prev')}
      use:tip={`${t('editor.turnList.prev')} (${keyLabel('Alt+↑')})`}
      onclick={() => void reviewing.step(agentId, -1)}
    >
      <span class="flip"><Icon name="right" size={14} /></span>
    </button>
    <span class="at" data-testid="turn-at">
      {#if at}{t('editor.turnList.at', { n: at, total: s.total })}{:else}{t('conv.work.files', { count: s.total })}{/if}
    </span>
    <button
      class="nav"
      data-testid="turn-next"
      aria-label={t('editor.turnList.next')}
      use:tip={`${t('editor.turnList.next')} (${keyLabel('Alt+↓')})`}
      onclick={() => void reviewing.step(agentId, 1)}
    >
      <Icon name="right" size={14} />
    </button>
    <span class="left" data-testid="turn-left" class:done={!s.toReview}>
      {s.toReview ? t('editor.turnList.toReview', { count: s.toReview }) : t('editor.turnList.allReviewed')}
    </span>
  {/if}
  {#if s.toReview || asks}
    <button
      class="keep"
      data-testid="turn-keep-all"
      disabled={busy}
      use:tip={asks ? t('editor.turnList.acceptAllTip') : t('editor.turnList.keepAllTip')}
      onclick={() => void reviewing.keepAll(agentId)}
    >
      {keepLabel}
    </button>
  {/if}
</div>

<style>
  /* Above the workbench's layer (z-index 3), at the bottom of the editor: a quiet pill, the eye goes to « Tout garder ». */
  .turn-bar {
    position: absolute;
    right: 16px;
    bottom: 16px;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 32px);
    min-height: 40px;
    padding: 5px 5px 5px 8px;
    border-radius: 10px;
    background: var(--frame);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 8px 24px rgba(0, 0, 0, 0.22);
    color: var(--soft);
    font-size: 13px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .nav {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .nav:hover {
    background: var(--hover);
    color: var(--text);
  }
  .flip {
    display: inline-flex;
    transform: rotate(180deg);
  }
  .at {
    min-width: 0;
    padding: 0 4px;
    color: var(--text);
    font-weight: 620;
  }
  .left {
    padding: 0 10px 0 12px;
    border-left: 1px solid var(--line-2);
    margin-left: 4px;
    color: var(--muted);
  }
  .left.done {
    color: var(--add);
  }
  .keep {
    height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: 7px;
    background: var(--text);
    color: var(--frame);
    font: inherit;
    font-weight: 620;
    cursor: pointer;
  }
  .keep:hover {
    opacity: 0.9;
  }
  .keep:disabled {
    opacity: 0.6;
    cursor: default;
  }
  button:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  @container vscode-view (max-width: 520px) {
    .left {
      display: none;
    }
  }
</style>

<script lang="ts">
  // What « Valider » says of the live review (LR-5, ESC-57; docs/LIVE-REVIEW.md § 4): « 4 fichiers sur 6 relus » of the
  // ticket's agent's turn, and each file not reviewed, which opens in the review (the editor beside its conversation,
  // the follow turned on). Nothing when its turn has no file to say (none written, or all reviewed and its review gone).
  import { t } from '../../lib/i18n';
  import { reviewing } from '../../lib/reviewing.svelte';
  import { tip } from '../../lib/tip';
  import { isReviewed, summary } from '../../lib/turnreview';
  import Icon from '../Icon.svelte';

  let { agentId }: { agentId: string } = $props();

  $effect(() => reviewing.watch(agentId));
  const view = $derived(reviewing.views[agentId] ?? null);
  const s = $derived(summary(view));
  const left = $derived((view?.files ?? []).filter((f) => !isReviewed(f.state)));
  /** The files listed at most; the others counted. */
  const MAX = 4;

  function open(e: Event, path: string) {
    // On a card that opens its agent on a click: the file alone.
    e.stopPropagation();
    reviewing.open(agentId, path);
  }
</script>

{#if s.total}
  <div class="review-count" class:done={!s.toReview} data-testid="review-count" data-reviewed={s.reviewed} data-total={s.total}>
    <span class="line" use:tip={t('board.card.reviewedTip')}>
      <Icon name={s.toReview ? 'circle' : 'check-c'} size={13} />{t('board.card.reviewed', { count: s.reviewed, total: s.total })}
    </span>
    {#if left.length}
      <ul aria-label={t('board.card.notReviewed')}>
        {#each left.slice(0, MAX) as f (f.path)}
          {@const name = f.path.split('/').pop() ?? f.path}
          <li>
            <button
              class="file mono"
              data-testid="review-count-file"
              aria-label={t('editor.turnList.open', { path: f.path })}
              use:tip={t('editor.turnList.open', { path: f.path })}
              onclick={(e) => open(e, f.path)}
            >
              {name}
            </button>
          </li>
        {/each}
        {#if left.length > MAX}<li class="more">+{left.length - MAX}</li>{/if}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .review-count {
    display: grid;
    gap: 6px;
    min-width: 0;
    font-size: 12px;
    color: var(--muted);
  }
  .line {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--soft);
    font-variant-numeric: tabular-nums;
  }
  .line :global(.icon) {
    color: var(--warn-ink);
  }
  .done .line :global(.icon) {
    color: var(--add);
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .file {
    max-width: 180px;
    height: 22px;
    padding: 0 7px;
    overflow: hidden;
    border: 0;
    border-radius: 6px;
    background: rgba(var(--fg-rgb), 0.035);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font-size: 11.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .file:hover {
    background: var(--hover);
    color: var(--p-ink);
  }
  .file:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .more {
    align-self: center;
    color: var(--muted);
  }
</style>

<script lang="ts">
  import { fTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { tip } from '../../lib/tip';
  import type { ReviewMeta } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import type { Snippet } from 'svelte';

  // The note of a refusal of the live review (LR-4, ESC-56) in the conversation: a line of the turn's work, never a
  // bubble. « Tu as refusé un bloc de pain008.ts : « … » · reçu par export-sepa à 14:06 »; the note itself unfolds.
  // `status`: whether its agent read it (`received`), it waits in its harness's queue (`queued`), or the outbox holds it
  // (`held`, `turnEnd`: the actions are `extra`'s).
  let {
    review,
    text,
    name,
    ts = 0,
    status,
    opened = false,
    extra,
    below,
  }: {
    review: ReviewMeta;
    text: string;
    name: string;
    ts?: number;
    status: 'received' | 'queued' | 'held' | 'turnEnd';
    /** The note shown unfolded at first (a held one: what will be said). */
    opened?: boolean;
    extra?: Snippet;
    /** In place of the note unfolded (a held one being modified). */
    below?: Snippet;
  } = $props();

  const file = $derived(review.file.split('/').pop() ?? review.file);
  const what = $derived.by(() => {
    if (review.kind === 'file') return t(review.created ? 'conv.review.created' : 'conv.review.file', { file });
    if (review.kind === 'putBack') return t('conv.review.putBack', { file });
    return t('conv.review.blocks', { count: review.count, file });
  });
  const reasons = $derived(review.reasons.map((reason) => t('conv.review.reason', { reason })).join(' · '));
  const when = $derived.by(() => {
    switch (status) {
      case 'received':
        return t('conv.review.received', { name, time: fTime(ts) });
      case 'queued':
        return t('conv.review.queued', { name });
      case 'held':
        return t('conv.review.held', { name });
      case 'turnEnd':
        return t('conv.review.turnEnd', { name });
    }
  });
  // svelte-ignore state_referenced_locally
  let open = $state(opened);
</script>

<div class="review" data-testid="review-line" data-status={status}>
  <div class="line">
    <span class="ico" aria-hidden="true"><Icon name="undo" size={14} /></span>
    <span class="what" use:tip={{ text: review.file, cut: true }}>{what}</span>
    {#if reasons}<span class="reason" use:tip={{ text: reasons, cut: true }}>{reasons}</span>{/if}
    <span class="when">· {when}</span>
    <button class="act" aria-expanded={open} onclick={() => (open = !open)}>{open ? t('conv.review.hide') : t('conv.review.show')}</button>
    {#if extra}{@render extra()}{/if}
  </div>
  {#if below}
    {@render below()}
  {:else if open}
    <p class="note" data-testid="review-note">{text}</p>
  {/if}
</div>

<style>
  /* As the lines of what the harness passed on (EventMessage's `.line`). */
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 8px;
    min-width: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .ico {
    flex: none;
    display: flex;
    color: var(--del);
  }
  .what {
    color: var(--soft);
    font-weight: 550;
  }
  .reason {
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    color: var(--muted);
    cursor: pointer;
  }
  .act:hover {
    color: var(--p-ink);
    text-decoration: underline;
  }
  .note {
    margin: 6px 0 0 22px;
    padding: 8px 10px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font-size: 12px;
    white-space: pre-wrap;
  }
</style>

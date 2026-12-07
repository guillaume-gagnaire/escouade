<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fDur } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keyLabel } from '../../lib/platform';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import type { Agent } from '../../lib/types';
  import type { WorkBlock } from '../../lib/workgroups';
  import { reviewing } from '../../lib/reviewing.svelte';
  import { toReviewIn } from '../../lib/turnreview';
  import Icon from '../Icon.svelte';

  // The work of the agent between two messages (ESC-12, direction A): a line that sums it up and the files it changed,
  // which open in the editor against their base; unfolded, its thread as it came. `body` draws its items.
  let {
    block,
    agent,
    open,
    onToggle,
    body,
  }: { block: WorkBlock; agent: Agent; open: boolean; onToggle: (open: boolean) => void; body: Snippet } = $props();

  const bodyId = $derived(`work-${block.id}`);
  // Under way, counted to now; done, to what followed it.
  const ms = $derived(block.startTs === null ? null : Math.max(0, (block.endTs ?? (block.live ? app.now : block.startTs)) - block.startTs));
  // The sum up of what it did, the files first: what changed counts more than what was read.
  const parts = $derived.by(() => {
    const p: { text: string; lines?: boolean }[] = [{ text: t('conv.work.steps', { count: block.steps }) }];
    if (block.files.length) p.push({ text: t('conv.work.files', { count: block.files.length }), lines: true });
    if (block.commands) p.push({ text: t('conv.work.commands', { count: block.commands }) });
    if (!block.files.length) {
      if (block.thoughts) p.push({ text: t('conv.work.thoughts', { count: block.thoughts }) });
      if (block.reads) p.push({ text: t('conv.work.reads', { count: block.reads }) });
    }
    return p;
  });
  /** Its files the live review says are to review (LR-5): « · 2 à relire » in its header. */
  const toReview = $derived(toReviewIn(block.files));
  /** The words of a chip's state (LR-5). */
  const REVIEW_WORD = {
    toReview: 'conv.work.review.toReview',
    reviewed: 'conv.work.review.reviewed',
    partlyRefused: 'conv.work.review.partlyRefused',
    refused: 'conv.work.review.refused',
  } as const;
  // Said whole to a screen reader, the lines in words.
  const spoken = $derived(
    [
      block.live ? t('conv.work.live') : t('conv.work.title'),
      ...parts.map((p) => (p.lines ? `${p.text} (${t('conv.work.lines', { add: block.add, del: block.del })})` : p.text)),
      ...(block.failed ? [t('conv.work.failed', { count: block.failed })] : []),
      ...(toReview ? [t('conv.work.toReview', { count: toReview })] : []),
      ...(ms !== null ? [fDur(ms)] : []),
    ].join(', '),
  );
  const editor = $derived(app.feature('editor'));

  /** A file of the turn under review opens in the review, the follow turned on (LR-5); any other against its base. */
  function openDiff(f: WorkBlock['files'][number]) {
    if (f.review) reviewing.open(agent.id, f.path.replaceAll('\\', '/'));
    else app.openEditor({ projectId: agent.projectId, source: agent.worktree ? agent.id : 'project', abs: f.abs, diff: true });
  }
</script>

<section class="work" class:open class:live={block.live} data-testid="work-block" data-work={block.id}>
  <button
    class="hd"
    aria-expanded={open}
    aria-controls={bodyId}
    aria-label={spoken}
    use:tip={t('conv.work.hint', { key: keyLabel('Ctrl+Shift+E') })}
    onclick={() => onToggle(!open)}
  >
    <span class="chev" aria-hidden="true"><Icon name="right" size={14} /></span>
    <b>{block.live ? t('conv.work.live') : t('conv.work.title')}</b>
    <span class="sum" aria-hidden="true">
      {#each parts as p, k (k)}
        {#if k}<i>·</i>{/if}<span>
          {p.text}{#if p.lines}{' '}<span class="add">+{block.add}</span>{' '}<span class="del">−{block.del}</span>{/if}
        </span>
      {/each}
      {#if block.failed}<i>·</i><span class="del" data-testid="work-failed">{t('conv.work.failed', { count: block.failed })}</span>{/if}
      {#if toReview}<i>·</i><span class="due" data-testid="work-to-review">{t('conv.work.toReview', { count: toReview })}</span>{/if}
    </span>
    {#if ms !== null}<span class="dur" aria-hidden="true">{fDur(ms)}</span>{/if}
  </button>
  {#if block.files.length}
    <ul class="files" aria-label={t('conv.turn.editedFiles')}>
      {#each block.files as f (f.path)}
        <li>
          {#if editor}
            {@const label = f.review
              ? t('conv.work.openReview', { path: f.path, state: t(REVIEW_WORD[f.review]) })
              : t('conv.work.openDiff', { path: f.path })}
            <button
              class="file"
              data-testid="work-file"
              data-review={f.review ?? null}
              aria-label={label}
              use:tip={label}
              onclick={() => openDiff(f)}
            >
              {@render chip(f)}
            </button>
          {:else}
            <span class="file" data-testid="work-file" data-review={f.review ?? null}>{@render chip(f)}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if open}
    <div class="body" id={bodyId}>{@render body()}</div>
  {/if}
</section>

{#snippet chip(f: WorkBlock['files'][number])}
  {#if f.review}<span class="rv {f.review}" aria-hidden="true">
      <Icon name={f.review === 'toReview' ? 'circle' : f.review === 'reviewed' ? 'check' : 'undo'} size={12} />
    </span>{:else}<Icon name="edit" size={12} />{/if}<span class="mono name">{f.path.split('/').pop()}</span><span class="add">
    +{f.add}
  </span>{#if f.del}<span class="del">−{f.del}</span>{/if}{#if f.created}<span class="new">
      {t('conv.work.created')}
    </span>{/if}{#if f.review && f.review !== 'reviewed'}<span class="rv-word {f.review}">{t(REVIEW_WORD[f.review])}</span>{/if}
{/snippet}

<style>
  /* A frame of a line around the work: as quiet as the thread it holds. */
  .work {
    min-width: 0;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .work.live {
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .hd {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 10px;
    width: 100%;
    min-width: 0;
    min-height: 38px;
    padding: 6px 12px 6px 8px;
    border: none;
    border-radius: 10px;
    background: transparent;
    color: var(--soft);
    font: inherit;
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  .hd:hover {
    background: var(--hover);
  }
  .hd:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .chev {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    color: var(--muted);
    transition: transform 0.2s var(--ease);
  }
  .open .chev {
    transform: rotate(90deg);
  }
  .hd b {
    flex: none;
    font-weight: 620;
    color: var(--text);
    white-space: nowrap;
  }
  .live .hd b {
    color: var(--run);
  }
  /* Too long for its line (a narrow conversation, « · 2 à relire » of LR-5), it goes on to the next between its parts,
     never cut in one: as the mock-up draws it at 1024. */
  .sum {
    display: inline-flex;
    flex: 1 1 0;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 6px;
    /* Narrower than this, the duration goes under it, on the right. */
    min-width: 8em;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .sum > * {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .sum i {
    font-style: normal;
    color: var(--line-3);
  }
  .dur {
    flex: none;
    margin-left: auto;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .add {
    color: var(--add);
  }
  .del {
    color: var(--del);
  }
  .files {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0 12px 10px 40px;
    list-style: none;
  }
  .file {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    max-width: 100%;
    height: 24px;
    padding: 0 8px;
    border: none;
    border-radius: 6px;
    background: rgba(var(--fg-rgb), 0.035);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .file :global(.icon) {
    flex: none;
  }
  button.file {
    cursor: pointer;
  }
  button.file:hover {
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  button.file:hover .name {
    color: var(--p-ink);
  }
  button.file:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--soft);
  }
  .new {
    color: var(--muted);
    font-size: 11px;
  }
  /* The live review's state on a chip (LR-5): a ring to review, a tick reviewed, the arrow back of a refusal. */
  .due {
    color: var(--warn-ink);
  }
  .rv {
    display: inline-flex;
    flex: none;
  }
  .rv.toReview,
  .rv-word.toReview {
    color: var(--warn-ink);
  }
  .rv.reviewed {
    color: var(--add);
  }
  .rv.partlyRefused,
  .rv.refused,
  .rv-word.partlyRefused,
  .rv-word.refused {
    color: var(--del);
  }
  .rv-word {
    font-size: 11px;
  }
  /* The thread as it came, under a line. */
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    /* The thread's own gap: its calls close it up to tie them (`.item.tool-item + .item.tool-item`). */
    gap: 18px;
    padding: 10px 10px 12px 8px;
    border-top: 1px solid var(--line);
  }
  @media (prefers-reduced-motion: reduce) {
    .chev {
      transition: none;
    }
  }
</style>

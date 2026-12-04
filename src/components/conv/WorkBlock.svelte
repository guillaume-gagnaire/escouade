<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fDur } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keyLabel } from '../../lib/platform';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import type { Agent } from '../../lib/types';
  import type { WorkBlock } from '../../lib/workgroups';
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
  // Said whole to a screen reader, the lines in words.
  const spoken = $derived(
    [
      block.live ? t('conv.work.live') : t('conv.work.title'),
      ...parts.map((p) => (p.lines ? `${p.text} (${t('conv.work.lines', { add: block.add, del: block.del })})` : p.text)),
      ...(block.failed ? [t('conv.work.failed', { count: block.failed })] : []),
      ...(ms !== null ? [fDur(ms)] : []),
    ].join(', '),
  );
  const editor = $derived(app.feature('editor'));

  function openDiff(abs: string) {
    app.openEditor({ projectId: agent.projectId, source: agent.worktree ? agent.id : 'project', abs, diff: true });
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
        {#if k}<i>·</i>{/if}<span
          >{p.text}{#if p.lines}{' '}<span class="add">+{block.add}</span>{' '}<span class="del">−{block.del}</span>{/if}</span
        >
      {/each}
      {#if block.failed}<i>·</i><span class="del" data-testid="work-failed">{t('conv.work.failed', { count: block.failed })}</span>{/if}
    </span>
    {#if ms !== null}<span class="dur" aria-hidden="true">{fDur(ms)}</span>{/if}
  </button>
  {#if block.files.length}
    <ul class="files" aria-label={t('conv.turn.editedFiles')}>
      {#each block.files as f (f.path)}
        <li>
          {#if editor}
            <button
              class="file"
              data-testid="work-file"
              aria-label={t('conv.work.openDiff', { path: f.path })}
              use:tip={t('conv.work.openDiff', { path: f.path })}
              onclick={() => openDiff(f.abs)}>{@render chip(f)}</button
            >
          {:else}
            <span class="file" data-testid="work-file">{@render chip(f)}</span>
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
  <Icon name="edit" size={12} /><span class="mono name">{f.path.split('/').pop()}</span><span class="add">+{f.add}</span>{#if f.del}<span
      class="del">−{f.del}</span
    >{/if}{#if f.created}<span class="new">{t('conv.work.created')}</span>{/if}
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
    align-items: center;
    gap: 10px;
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
  .sum {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    white-space: nowrap;
    text-overflow: ellipsis;
    font-variant-numeric: tabular-nums;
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

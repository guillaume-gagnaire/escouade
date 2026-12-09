<script lang="ts">
  // A line of the thread (MO-1, MO-5; ESC-838, direction B « Qui attend passe devant »): a dot of its state, what it
  // is and since when (its own dot until it was seen); under it, its sort, the space's plate and name, the project's
  // dot and name; a choice shows its renders. An agent that stopped lies on amber, the whole width. Touched, it unfolds
  // on the spot, with what answers it.
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { fSince } from '$shared/lib/format';
  import { imagesOf, isLight } from '$shared/lib/inbox/rules';
  import { t } from '$shared/lib/i18n';
  import type { WindowAsk } from '$shared/lib/types';
  import type { Line } from '../lib/thread';
  import AskFold from './AskFold.svelte';
  import AskImg from './AskImg.svelte';
  import StopFold from './StopFold.svelte';
  import ViewFold from './ViewFold.svelte';

  let {
    line,
    open,
    dot,
    cut,
    now,
    tone = 'wait',
    onToggle,
    onSettled,
    onAnswered,
  }: {
    line: Line;
    open: boolean;
    dot: boolean;
    cut: boolean;
    now: number;
    /** The dot's state: waits for the user, in the lead's hands, put off, settled. */
    tone?: 'wait' | 'run' | 'idle' | 'done';
    onToggle: () => void;
    onSettled: () => void;
    onAnswered: (a: WindowAsk) => void;
  } = $props();

  const kind = $derived.by(() => {
    if (line.kind === 'stopped')
      return line.stop === 'delete'
        ? t('inbox.queue.stoppedWhat.delete')
        : line.stop === 'signIn'
          ? t('mobile.agents.signInKind')
          : t(`inboxViews.kind.${line.stop}`);
    if (line.kind === 'ask') return line.ask ? t(`inbox.kind.${line.ask.kind}`) : t('spaces.kind.ask');
    return t(`inboxViews.kind.${line.view.source}`);
  });

  const waits = $derived(line.kind === 'stopped');
  const thumbs = $derived.by(() => {
    if (line.kind !== 'ask' || !line.ask || line.ask.kind !== 'choice' || open) return [];
    const a = line.ask;
    const light = typeof document !== 'undefined' && document.documentElement.dataset.theme === 'light';
    return a.options
      .map((o) => imagesOf(a, o.id).find((f) => isLight(f) === light) ?? imagesOf(a, o.id)[0])
      .filter((f) => f !== undefined)
      .slice(0, 4);
  });
  const id = $derived(`line-${line.key.replace(/[^\w-]/g, '_')}`);
</script>

<li class="line" class:waits class:open class:quiet={tone === 'done'} data-key={line.key} data-testid="line">
  <button type="button" class="hd" data-testid="line-head" aria-expanded={open} aria-controls={`${id}-fold`} onclick={onToggle}>
    <i class="m-dot {tone === 'idle' ? '' : tone}" aria-hidden="true"></i>
    <span class="tt">{line.title}</span>
    <span class="when">
      {#if dot}<i class="seen" aria-label={t('mobile.thread.unseen')}></i>{/if}
      {fSince(line.since, now)}
    </span>
    <span class="mt">
      <span class="kind">{kind}</span>
      <span class="s" aria-hidden="true">·</span>
      <SpacePlate name={line.space.name} here={line.space.here} size={16} />
      <span>{line.space.name}</span>
      {#if line.project}
        <span class="s" aria-hidden="true">·</span>
        <i class="pdot" style:background={line.project.color} aria-hidden="true"></i>
        <span class="pj">{line.project.name}</span>
      {/if}
    </span>
  </button>
  {#if thumbs.length && line.kind === 'ask' && line.ask}
    <span class="thumbs" aria-label={t('inbox.queue.thumbs')}>
      {#each thumbs as f (f.file)}<span class="th"><AskImg space={line.space.id} ask={line.ask} file={f} /></span>{/each}
    </span>
  {/if}
  {#if open}
    <div class="body" id={`${id}-fold`}>
      {#if line.kind === 'stopped'}
        <StopFold {line} {cut} {onSettled} />
      {:else if line.kind === 'ask' && line.ask}
        <AskFold space={line.space} ask={line.ask} {cut} {onSettled} {onAnswered} />
      {:else if line.kind === 'view'}
        <ViewFold space={line.space} view={line.view} {cut} {onSettled} />
      {:else}
        <p class="note">{t('mobile.answer.offline')}</p>
      {/if}
    </div>
  {/if}
</li>

<style>
  .line {
    position: relative;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .line.waits {
    background: var(--wait-bg);
  }
  .line.open:not(.waits) {
    background: rgba(var(--fg-rgb), 0.03);
  }
  .hd {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto;
    gap: 3px 12px;
    width: 100%;
    min-height: 64px;
    padding: 11px var(--gut);
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    align-items: baseline;
  }
  .hd:active {
    background: var(--hover);
  }
  /* Inside the row: the sheet scrolls, an outline outside would be cut on its sides. */
  .hd:focus-visible {
    outline-offset: -2px;
  }
  .hd > .m-dot {
    align-self: center;
  }
  .tt {
    font-weight: 600;
    font-size: var(--body);
    line-height: 1.32;
    color: var(--text);
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .quiet .tt {
    color: var(--soft);
  }
  .when {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--meta);
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .seen {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--p-ink);
  }
  .mt {
    grid-column: 2 / 4;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--small);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
  }
  .kind {
    color: var(--soft);
    font-weight: 550;
  }
  .waits .kind {
    color: var(--wait-ink);
  }
  .s {
    opacity: 0.6;
  }
  .pdot {
    width: 8px;
    height: 8px;
    border-radius: 3px;
    flex: none;
  }
  .pj {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .thumbs {
    display: flex;
    gap: 6px;
    padding: 0 var(--gut) 12px calc(var(--gut) + 26px);
    margin-top: -4px;
  }
  .th {
    width: 64px;
    height: 42px;
    border-radius: 6px;
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .body {
    padding: 0 var(--gut) 14px calc(var(--gut) + 26px);
  }
  .note {
    margin: 0;
    font-size: var(--small);
    color: var(--muted);
  }
</style>

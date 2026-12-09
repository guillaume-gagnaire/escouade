<script lang="ts">
  // A line of an agent (MO-1; ESC-838, direction B): a dot of its state, its name and since when; what it does now;
  // where (the kind, the space's plate and name, the project's dot and name). An agent that waits lies on amber, the
  // whole width. Touched (MO-5), it opens what it names.
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import type { GlanceProject } from '$shared/lib/spaces.svelte';
  import type { PhoneSpace } from '../lib/phone-spaces.svelte';

  let {
    tone,
    title,
    kind = null,
    since = null,
    act = null,
    space,
    project,
    waits = false,
    note = null,
    onOpen,
  }: {
    /** The dot: waits, at work, at rest. */
    tone: 'wait' | 'run' | 'idle';
    title: string;
    /** The sort of what it waits for, first in the line of where. */
    kind?: string | null;
    since?: string | null;
    /** What it does now, a line of its own. */
    act?: string | null;
    space: Pick<PhoneSpace, 'name' | 'here'>;
    project: GlanceProject | null;
    waits?: boolean;
    /** A line under the others, whole (where to do what it waits for). */
    note?: string | null;
    onOpen?: () => void;
  } = $props();
</script>

<li class="row" class:waits class:rest={tone === 'idle'}>
  {#if onOpen}<button type="button" class="hit" aria-label={title} onclick={onOpen}></button>{/if}
  <i class="m-dot {tone === 'idle' ? '' : tone}" aria-hidden="true"></i>
  <span class="tt">{title}</span>
  <span class="when">{since ?? ''}</span>
  {#if act}<span class="act">{act}</span>{/if}
  <span class="mt">
    {#if kind}
      <span class="kind">{kind}</span>
      <span class="s" aria-hidden="true">·</span>
    {/if}
    {#if project}
      <i class="pdot" style:background={project.color} aria-hidden="true"></i>
      <span class="pj">{project.name}</span>
      <span class="s" aria-hidden="true">·</span>
    {/if}
    <SpacePlate name={space.name} here={space.here} size={16} />
    <span>{space.name}</span>
  </span>
  {#if note}<span class="note">{note}</span>{/if}
</li>

<style>
  .row {
    position: relative;
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto;
    gap: 3px 12px;
    padding: 11px var(--gut);
    align-items: baseline;
    min-height: 64px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .row.waits {
    background: var(--wait-bg);
  }
  .hit {
    position: absolute;
    inset: 0;
    border: 0;
    background: transparent;
  }
  .hit:active {
    background: var(--hover);
  }
  .hit:focus-visible {
    outline-offset: -2px;
  }
  .row > .m-dot {
    align-self: center;
  }
  .tt {
    font-weight: 600;
    font-size: var(--body);
    line-height: 1.32;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rest .tt {
    color: var(--soft);
  }
  .when {
    font-size: var(--meta);
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .act {
    grid-column: 2 / 4;
    font-size: 13.5px;
    line-height: 1.35;
    color: var(--soft);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .note {
    grid-column: 2 / 4;
    font-size: var(--small);
    line-height: 1.4;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
</style>

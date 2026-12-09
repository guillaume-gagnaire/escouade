<script lang="ts">
  // The head of « Kanban » (MO-7, direction B): the project shown with its space (its plate, its dot, its name; touched,
  // the sheet of the projects), and the column chosen in segments, each with its count. ESC-838, direction B: the
  // project's tile and name large, and the columns as a board of departures, a cell each, its dot, its name and its
  // count large; the cell chosen raised, underlined with the project's light.
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import type { Column } from '$shared/lib/types';
  import { kanban, segmentsOf, shownColumn, showColumn } from '../lib/board.svelte';
  import { openSheet } from '../lib/nav.svelte';
  import { phone } from '../lib/phone-spaces.svelte';

  const space = $derived(phone.spaces.find((s) => s.id === kanban.choice?.space) ?? null);
  const project = $derived(kanban.lists[kanban.choice?.space ?? '']?.find((p) => p.id === kanban.choice?.project) ?? null);
  const counts = $derived(kanban.board?.counts ?? null);
  const shown = $derived(counts ? shownColumn(counts, kanban.column) : null);
  const DOT: Record<Column, string> = { todo: 'todo', doing: 'run', review: 'review', pr: 'wait', done: 'done' };

  // The arrows move between the segments, as in a radio group.
  function onKey(e: KeyboardEvent, columns: Column[]) {
    const i = shown ? columns.indexOf(shown) : -1;
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!step || i < 0) return;
    e.preventDefault();
    const next = columns[(i + step + columns.length) % columns.length];
    showColumn(next);
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-column="${next}"]`)?.focus();
  }
</script>

{#if space && project}
  <button
    type="button"
    class="pick"
    aria-haspopup="dialog"
    aria-label={t('mobile.kanban.picker', { project: project.name, space: space.name })}
    onclick={() => openSheet('project')}
  >
    <span class="tile" style:background={project.color} aria-hidden="true">{project.name.slice(0, 1).toUpperCase()}</span>
    <span class="nm">{project.name}</span>
    <Icon name="down" size={16} />
    <span class="sp"><SpacePlate name={space.name} here={space.here} size={16} />{space.name}</span>
  </button>
{/if}
{#if counts}
  {@const columns = segmentsOf(counts)}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="seg" role="radiogroup" aria-label={t('mobile.kanban.columns')} onkeydown={(e) => onKey(e, columns)}>
    {#each columns as c (c)}
      <button
        type="button"
        role="radio"
        data-column={c}
        aria-checked={shown === c}
        tabindex={shown === c ? 0 : -1}
        aria-label={t('mobile.kanban.segment', { column: t(`board.columns.${c}`), count: counts[c] })}
        onclick={() => showColumn(c)}
      >
        <span class="cl"><i class="m-dot {DOT[c]}" aria-hidden="true"></i>{t(`board.columns.${c}`)}</span>
        <span class="n">{counts[c]}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .pick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 10px;
    min-height: var(--target);
    min-width: 0;
    padding: 4px 8px 4px 0;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: var(--text);
    cursor: pointer;
    text-align: left;
  }
  .pick:active {
    background: var(--hover);
  }
  .tile {
    flex: none;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    display: grid;
    place-items: center;
    color: var(--on-tile, #08090a);
    font-size: 13px;
    font-weight: 700;
  }
  .nm {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--title);
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .sp {
    flex-basis: 100%;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding-left: 36px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--soft);
    font-weight: 500;
    font-size: var(--meta);
  }
  .pick > :global(svg) {
    flex: none;
    color: var(--muted);
  }
  .seg {
    display: flex;
    margin: 4px 0 10px;
    border-radius: var(--r-m);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .seg button {
    flex: 1 1 0;
    min-width: 0;
    min-height: 64px;
    border: 0;
    padding: 10px 10px 9px;
    display: grid;
    align-content: space-between;
    justify-items: start;
    gap: 6px;
    background: transparent;
    box-shadow: inset -1px 0 0 var(--line);
    color: var(--soft);
    cursor: pointer;
    text-align: left;
  }
  .seg button:last-child {
    box-shadow: none;
  }
  .seg button[aria-checked='true'] {
    background: var(--raise-2);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      inset 0 -2px 0 var(--p-ink);
    color: var(--text);
  }
  .seg button:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .cl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    font-size: 12px;
    font-weight: 550;
    color: var(--muted);
  }
  [aria-checked='true'] .cl {
    color: var(--text);
  }
  .cl .m-dot {
    flex: none;
  }
  .n {
    font-size: 22px;
    line-height: 1;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }
</style>

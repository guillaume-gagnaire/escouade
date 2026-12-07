<script lang="ts">
  // The chip of « Relire en direct » in the VS Code view's bar (LR-2, ESC-54; maquette design/live-review-2-3, A):
  // « Suit <agent> » with its pause, « En pause · N · Reprendre Ctrl Alt R », « Tour fini ». The segment « En ligne /
  // Côte à côte » of the diff of the turn on screen (kept per project), and what it compares (« Depuis le début du tour »).
  import { follow } from '../../lib/follow.svelte';
  import { fInt } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keyLabel } from '../../lib/platform';
  import { tip } from '../../lib/tip';
  import Icon from '../Icon.svelte';

  let { name, projectId, onsides }: { name: string; projectId: string; onsides: () => void } = $props();

  const chip = $derived(follow.chip);
  const key = keyLabel('Ctrl+Alt+R');
  /** The diff of a turn of this project on screen: the segment of its sides. */
  const turnShown = $derived(follow.shown?.projectId === projectId);
  const side = $derived(!!follow.sideBySide[projectId]);

  function sides(on: boolean) {
    follow.setSideBySide(projectId, on);
    onsides();
  }
</script>

{#if chip}
  {#if chip.kind === 'follows'}
    <span class="follow" role="status" data-testid="follow-chip" data-state="follows">
      <span class="live" aria-hidden="true"></span><span class="ell">{t('editor.follow.follows')} <span class="who">{name}</span></span>
      <button
        class="ic"
        data-testid="follow-pause"
        aria-label={t('editor.follow.pause')}
        use:tip={t('editor.follow.pause')}
        onclick={() => follow.takeOver()}
      >
        <Icon name="pause" size={12} />
      </button>
    </span>
  {:else if chip.kind === 'paused'}
    <span class="follow paused" role="status" data-testid="follow-chip" data-state="paused">
      <Icon name="pause" size={13} /><span class="who ell roomy">{t('editor.follow.paused')}</span>
      {#if chip.since}
        <span class="cnt" data-testid="follow-since" aria-label={t('editor.follow.since', { count: chip.since, n: fInt(chip.since) })}>
          {fInt(chip.since)}
        </span>
      {/if}
      <button class="resume" data-testid="follow-resume" use:tip={t('editor.follow.resumeTip', { key })} onclick={() => follow.resume()}>
        <Icon name="play" size={11} />{t('editor.follow.resume')}<kbd class="wide-only">{key}</kbd>
      </button>
    </span>
  {:else}
    <span class="follow paused" role="status" data-testid="follow-chip" data-state="done">
      <Icon name="check-c" size={13} /><span class="who ell">{t('editor.follow.done')}<span class="wide-only"> · {name}</span></span>
    </span>
  {/if}
{/if}
{#if follow.proposedShown}
  <!-- LR-3: a request to edit on screen, nothing written yet. -->
  <span class="base proposed" data-testid="follow-proposed">{t('editor.follow.proposed')}</span>
{:else if turnShown}
  <span class="base wide-only" data-testid="follow-base">{t('editor.follow.fromStart')}</span>
  <span class="seg" role="group" aria-label={t('editor.follow.sides')}>
    <button aria-pressed={!side} data-testid="follow-inline" onclick={() => sides(false)}>{t('editor.follow.inline')}</button>
    <button aria-pressed={side} data-testid="follow-side" onclick={() => sides(true)}>{t('editor.follow.sideBySide')}</button>
  </span>
{/if}

<style>
  .follow {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    flex: none;
    height: 28px;
    padding: 0 4px 0 9px;
    border-radius: 8px;
    min-width: 0;
    max-width: 260px;
    font-size: 12.5px;
    font-weight: 550;
    white-space: nowrap;
    background: oklch(from var(--p) l c h / 0.1);
    box-shadow: inset 0 0 0 1px oklch(from var(--p) l c h / 0.34);
    color: var(--text);
  }
  .live {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--run);
    box-shadow: 0 0 0 3px oklch(from var(--run) l c h / 0.2);
  }
  .who {
    color: var(--p-ink);
  }
  .ell {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .follow.paused {
    padding-left: 8px;
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
  }
  .follow.paused .who {
    color: var(--soft);
  }
  .cnt {
    display: grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: rgba(var(--fg-rgb), 0.1);
    color: var(--text);
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--control-h-xs);
    padding: 0 7px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--soft);
    font: inherit;
    cursor: pointer;
  }
  button:hover {
    background: var(--hover);
    color: var(--text);
  }
  button:focus-visible {
    outline: 2px solid var(--p);
    outline-offset: 1px;
  }
  .ic {
    width: 22px;
    padding: 0;
    justify-content: center;
  }
  .resume {
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: var(--raise);
  }
  kbd {
    margin-left: 2px;
    padding: 0 4px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--muted);
    font: 500 10.5px/16px var(--sans, inherit);
  }
  .base.proposed {
    color: var(--wait);
    white-space: nowrap;
  }
  .base {
    flex: none;
    color: var(--muted);
    white-space: nowrap;
  }
  .seg {
    display: inline-flex;
    flex: none;
    gap: 2px;
    padding: 2px;
    border-radius: 7px;
    background: rgba(var(--fg-rgb), 0.035);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  /* off-scale: the segment sits inside the chip, two pixels under its own buttons, in its smaller type. */
  .seg button {
    height: 20px;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 550;
  }
  .seg button[aria-pressed='true'] {
    background: var(--raise-2);
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  @container vscode-view (max-width: 700px) {
    .wide-only {
      display: none;
    }
  }
  /* A narrow editor: the pause says itself by its icon, its count and « Reprendre »; under 480 px, the sides give way. */
  @container vscode-view (max-width: 760px) {
    .roomy {
      display: none;
    }
  }
  @container vscode-view (max-width: 480px) {
    .seg {
      display: none;
    }
  }
</style>

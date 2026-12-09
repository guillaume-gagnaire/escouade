<script lang="ts">
  // The review of an agent's turn on the phone (LR-6, ESC-58; `docs/LIVE-REVIEW.md` § 5): read only. The files the
  // agent wrote, each with its +N −M and its state, and its diff unfolded on a touch (the lines of PatchView). No block
  // kept or refused here: « À relire sur le poste ». The requests before a write are answered whole, as every
  // permission, in the conversation's card.
  import Icon from '$shared/components/Icon.svelte';
  import PatchLines from '$shared/components/conv/PatchLines.svelte';
  import { fInt } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import type { TurnView } from '$shared/lib/types';
  import { bodyOf, dirOf, leftToReview, toneOf } from '../lib/turn';

  let { turn }: { turn: TurnView } = $props();

  let open = $state(false);
  let shown = $state<string | null>(null);
  const left = $derived(leftToReview(turn));
  const name = (p: string) => p.split('/').pop() ?? p;
</script>

<section class="turn" data-testid="turn-fold">
  <button class="head" aria-expanded={open} onclick={() => (open = !open)} data-testid="turn-head">
    <span class="ic"><Icon name="read" size={16} /></span>
    <span class="ttl">{t('mobile.turn.title')}</span>
    <span class="cnt" class:wait={left > 0}>
      {t('mobile.turn.count', { count: turn.files.length, n: fInt(turn.files.length), left: fInt(left) })}
    </span>
    <Icon name={open ? 'up' : 'down'} size={14} />
  </button>
  {#if open}
    <p class="note" data-testid="turn-at-computer"><Icon name="monitor" size={13} />{t('mobile.turn.atComputer')}</p>
    <ul>
      {#each turn.files as f (f.root + f.path)}
        {@const body = bodyOf(f)}
        {@const dir = dirOf(f.path)}
        <li data-testid="turn-file" data-path={f.path} data-state={f.state}>
          <button
            class="file"
            aria-expanded={shown === f.path}
            aria-label={t('mobile.turn.open', { file: f.path })}
            onclick={() => (shown = shown === f.path ? null : f.path)}
          >
            <i class="m-dot {toneOf(f.state)}" aria-hidden="true"></i>
            <span class="who">
              <span class="path">{name(f.path)}</span>
              {#if dir}<span class="dir">{dir}</span>{/if}
            </span>
            <span class="side">
              <span class="state {toneOf(f.state)}">{t(`mobile.turn.state.${f.state}`)}</span>
              {#if f.add || f.del}<span class="nums">
                  <span class="add">+{fInt(f.add)}</span> <span class="del">−{fInt(f.del)}</span>
                </span>{/if}
            </span>
          </button>
          {#if shown === f.path}
            <div class="body" data-testid="turn-diff">
              {#if body.kind === 'diff'}
                <PatchLines lines={body.lines} max={200} />
              {:else}
                <p class="note">
                  {body.kind === 'tooLarge'
                    ? t('mobile.turn.tooLarge')
                    : body.kind === 'binary'
                      ? t('mobile.turn.binary')
                      : t('mobile.turn.none')}
                </p>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  /* ESC-842, direction B: a block of the journal between hairlines; its head a row (what it is, how many files and how
     many left to read, in amber while some are); each file a row in fixed columns: the dot of its state, its name over
     its folder, its state in a coloured word over its +N −M in tabular figures. */
  .turn {
    border-radius: var(--r-b);
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: rgba(var(--fg-rgb), 0.025);
    overflow: hidden;
  }
  button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button:active {
    background: var(--hover);
  }
  button:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: var(--target);
    padding: 0 14px;
    color: var(--muted);
  }
  .ic {
    display: grid;
    color: var(--p-ink);
  }
  .ttl {
    flex: none;
    color: var(--text);
    font-weight: 600;
  }
  .cnt {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--meta);
    font-variant-numeric: tabular-nums;
  }
  .cnt.wait {
    color: var(--wait-ink);
    font-weight: 550;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0 14px 10px;
    color: var(--muted);
    font-size: var(--small);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    box-shadow: inset 0 1px 0 var(--line);
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  .file {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: calc(var(--target) + 8px);
    padding: 7px 14px;
  }
  .m-dot.refused {
    background: var(--del);
  }
  .who,
  .side {
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .side {
    justify-items: end;
  }
  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
    font-weight: 550;
  }
  .dir {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--muted);
  }
  .state {
    font-size: var(--meta);
    font-weight: 550;
    color: var(--muted);
    white-space: nowrap;
  }
  .state.wait {
    color: var(--wait-ink);
  }
  .state.run {
    color: var(--run);
  }
  .state.refused {
    color: var(--del);
  }
  .nums {
    font-size: var(--meta);
    font-variant-numeric: tabular-nums;
  }
  .add {
    color: var(--add);
  }
  .del {
    color: var(--del);
  }
  .body {
    padding: 0 0 8px;
  }
  /* The diff's line numbers in the muted ink, AA on the phone (the desktop's gutter is dimmer). */
  .body :global(.no),
  .body :global(.l:not(.add):not(.del) .sign) {
    color: var(--muted);
  }
  .body .note {
    padding-top: 4px;
  }
</style>

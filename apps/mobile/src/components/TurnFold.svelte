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
  import { bodyOf, leftToReview } from '../lib/turn';

  let { turn }: { turn: TurnView } = $props();

  let open = $state(false);
  let shown = $state<string | null>(null);
  const left = $derived(leftToReview(turn));
  const name = (p: string) => p.split('/').pop() ?? p;
</script>

<section class="turn" data-testid="turn-fold">
  <button class="head" aria-expanded={open} onclick={() => (open = !open)} data-testid="turn-head">
    <Icon name="read" size={15} />
    <span class="ttl">{t('mobile.turn.title')}</span>
    <span class="cnt">{t('mobile.turn.count', { count: turn.files.length, n: fInt(turn.files.length), left: fInt(left) })}</span>
    <Icon name={open ? 'up' : 'down'} size={14} />
  </button>
  {#if open}
    <p class="note" data-testid="turn-at-computer"><Icon name="monitor" size={13} />{t('mobile.turn.atComputer')}</p>
    <ul>
      {#each turn.files as f (f.root + f.path)}
        {@const body = bodyOf(f)}
        <li data-testid="turn-file" data-path={f.path} data-state={f.state}>
          <button
            class="file"
            aria-expanded={shown === f.path}
            aria-label={t('mobile.turn.open', { file: f.path })}
            onclick={() => (shown = shown === f.path ? null : f.path)}
          >
            <span class="dot {f.state}" aria-hidden="true"></span>
            <span class="path">{name(f.path)}</span>
            {#if f.add || f.del}<span class="nums">
                <span class="add">+{fInt(f.add)}</span> <span class="del">−{fInt(f.del)}</span>
              </span>{/if}
            <span class="state">{t(`mobile.turn.state.${f.state}`)}</span>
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
  .turn {
    border-radius: 14px;
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: rgba(var(--fg-rgb), 0.03);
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
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 44px;
    padding: 0 14px;
    color: var(--soft);
  }
  .ttl {
    color: var(--text);
    font-weight: 600;
  }
  .cnt {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0 14px 8px;
    color: var(--muted);
    font-size: 13px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0 0 6px;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 44px;
    padding: 0 14px;
  }
  .dot {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--muted);
  }
  .dot.reviewed,
  .dot.generated {
    background: var(--ok, var(--run));
    box-shadow: none;
  }
  .dot.partlyRefused,
  .dot.refused {
    background: var(--del);
    box-shadow: none;
  }
  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
    font-weight: 550;
  }
  .nums {
    flex: none;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .add {
    color: var(--add);
  }
  .del {
    color: var(--del);
  }
  .state {
    margin-left: auto;
    flex: none;
    color: var(--muted);
    font-size: 12.5px;
  }
  .body {
    padding: 0 0 8px;
  }
  .body .note {
    padding-top: 4px;
  }
</style>

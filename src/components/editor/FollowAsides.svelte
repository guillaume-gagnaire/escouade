<script lang="ts">
  // Les limites de la relecture en direct (LR-6, ESC-58; docs/LIVE-REVIEW.md § 5): under the view's bar, the files of
  // the followed agent's turn the follow lists without opening them. Too large (past 1 Mo or 20 000 lines): « Trop gros
  // pour le suivre en direct · Comparer »; generated (a lock file, an output folder, what .gitattributes says): reviewed
  // by itself; an image: « Avant / après » side by side; another binary: its size. Each refused whole only, with its
  // reason (the note goes to the agent as for a block, `reviewing`).
  import { asides, type Aside } from '../../lib/follow';
  import { follow } from '../../lib/follow.svelte';
  import { fSize, fInt } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { reviewing } from '../../lib/reviewing.svelte';
  import { tip } from '../../lib/tip';
  import type { ReviewFile } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import TurnImages from './TurnImages.svelte';

  const agent = $derived(follow.agent);
  const list = $derived(asides(follow.turn));
  /** The file whose reason is open, and what was typed. */
  let refusing = $state<string | null>(null);
  let reason = $state('');
  let images = $state<ReviewFile | null>(null);

  const name = (p: string) => p.split('/').pop() ?? p;

  function label(f: ReviewFile, kind: Aside): string {
    if (f.state === 'refused') return t('editor.aside.refused');
    if (kind === 'tooLarge') return t('editor.aside.tooLarge');
    if (kind === 'generated') return t('editor.aside.generated');
    if (kind === 'image') return t('editor.aside.image');
    return t('editor.aside.binary', { size: fSize(f.size ?? 0) });
  }

  async function send(f: ReviewFile) {
    if (!agent) return;
    const why = reason;
    refusing = null;
    reason = '';
    await reviewing.refuse(agent, f, 'file', why);
  }
</script>

{#if agent && list.length}
  <div
    class="asides"
    data-testid="follow-asides"
    role="region"
    aria-label={t('editor.aside.title', { count: list.length, n: fInt(list.length) })}
  >
    {#each list as { file: f, kind } (f.root + f.path)}
      <div class="row" data-testid="follow-aside" data-path={f.path} data-kind={kind} data-state={f.state}>
        <Icon name={kind === 'image' ? 'image' : 'file'} size={13} />
        <span class="path" use:tip={f.path}>{name(f.path)}</span>
        <span class="what">{label(f, kind)}</span>
        {#if kind !== 'binary' && kind !== 'image' && (f.add || f.del)}
          <span class="cnt"><span class="add">+{fInt(f.add)}</span> <span class="del">−{fInt(f.del)}</span></span>
        {/if}
        <span class="grow"></span>
        {#if kind === 'tooLarge'}
          <button data-testid="follow-aside-compare" onclick={() => follow.compare(agent, f)}>{t('editor.aside.compare')}</button>
        {:else if kind === 'image'}
          <button data-testid="follow-aside-images" onclick={() => (images = f)}>{t('editor.aside.beforeAfter')}</button>
        {/if}
        {#if f.state !== 'refused'}
          <button data-testid="follow-aside-refuse" onclick={() => ((refusing = f.path), (reason = ''))}>{t('editor.aside.refuse')}</button>
        {/if}
      </div>
      {#if refusing === f.path}
        <form
          class="reason"
          data-testid="follow-aside-reason"
          onsubmit={(e) => {
            e.preventDefault();
            void send(f);
          }}
        >
          <!-- svelte-ignore a11y_autofocus -->
          <input autofocus bind:value={reason} placeholder={t('editor.aside.reasonPlaceholder')} />
          <button type="submit" class="go" data-testid="follow-aside-send">{t('editor.aside.send')}</button>
          <button type="button" onclick={() => (refusing = null)}>{t('editor.aside.cancel')}</button>
        </form>
      {/if}
    {/each}
  </div>
{/if}
{#if images && agent}
  <TurnImages {agent} file={images} onclose={() => (images = null)} />
{/if}

<style>
  .asides {
    position: relative;
    z-index: 4;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    font-size: 12.5px;
    max-height: 30%;
    overflow: auto;
  }
  .row,
  .reason {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 26px;
    color: var(--soft);
  }
  .path {
    color: var(--text);
    font-weight: 550;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 40%;
  }
  .what {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .cnt {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .add {
    color: var(--ok, var(--run));
  }
  .del {
    color: var(--err, var(--danger));
  }
  .grow {
    flex: 1;
  }
  button {
    height: var(--control-h-xs);
    padding: 0 8px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--soft);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
  }
  button:hover {
    background: var(--hover);
    color: var(--text);
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--p);
    outline-offset: 1px;
  }
  .reason {
    padding-left: 21px;
  }
  .reason input {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line-2);
    border-radius: 6px;
    background: var(--raise);
    color: var(--text);
    font: inherit;
  }
  .go {
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: var(--raise);
  }
</style>

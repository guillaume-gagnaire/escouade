<script lang="ts">
  import { speakerOf } from '../../lib/engines';
  import { t } from '../../lib/i18n';
  import { cancelHeld, editHeld, endEdit, sendNow, type Held } from '../../lib/outbox.svelte';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import type { EngineId, UserItem } from '../../lib/types';
  import ReviewLine from './ReviewLine.svelte';
  import UserMessage from './UserMessage.svelte';
  import { metaOf } from '../../lib/outbox.svelte';

  // A message the outbox holds, with when it goes and what can be done until then.
  let { held, engine = null }: { held: Held; engine?: EngineId | null } = $props();

  const item = $derived<UserItem>({
    kind: 'user',
    id: held.id,
    text: held.body,
    images: held.files.filter((f) => f.kind === 'image').length,
    files: held.files.filter((f) => f.kind !== 'image').map((f) => f.name),
    ts: 0,
    queued: false,
  });

  let now = $state(Date.now());
  $effect(() => {
    if (held.at === null) return;
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });
  const left = $derived(held.at === null ? 0 : Math.max(0, Math.ceil((held.at - now) / 1000)));

  // A note of the live review (LR-4): a line, not a bubble; modified in place.
  const review = $derived(
    held.review
      ? metaOf(
          held.review.file,
          held.review.refusals.map((r) => r.part),
        )
      : null,
  );
  let draft = $state('');
  $effect(() => {
    if (held.editing) draft = held.body;
  });
</script>

{#snippet actions()}
  {#if held.mode === 'turnEnd'}
    <span class="note" use:tip={t('conv.held.turnEndHint', { engine: speakerOf(engine) })}>{t('conv.held.turnEnd')}</span>
  {:else if held.editing}
    <span class="note">{t('conv.held.reviewEditing')}</span>
  {:else}
    <span class="note">{t('conv.held.delay', { s: left })}</span>
    <button class="note act" onclick={() => sendNow(held.id)}>{t('conv.held.sendNow')}</button>
  {/if}
  {#if !held.editing}
    <button class="note act" onclick={() => editHeld(held.id)}>{t('conv.held.edit')}</button>
  {/if}
  <button class="note act" use:tip={held.review ? t('conv.held.reviewCancelTip') : ''} onclick={() => cancelHeld(held.id)}>
    {t('conv.held.cancel')}
  </button>
{/snippet}

{#if review}
  <ReviewLine
    {review}
    text={held.body}
    name={app.agents[held.agentId]?.name ?? ''}
    status={held.mode === 'turnEnd' ? 'turnEnd' : 'held'}
    opened
    extra={actions}
    below={held.editing ? editor : undefined}
  />
  {#snippet editor()}
    <div class="edit">
      <textarea
        bind:value={draft}
        rows="5"
        aria-label={t('conv.held.edit')}
        onkeydown={(e) => {
          if (e.key === 'Escape') endEdit(held.id, null);
          else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) endEdit(held.id, draft);
        }}></textarea>
      <div class="row">
        <button class="btn" onclick={() => endEdit(held.id, null)}>{t('conv.held.cancel')}</button>
        <button class="btn primary" onclick={() => endEdit(held.id, draft)}>{t('conv.held.reviewSave')}</button>
      </div>
    </div>
  {/snippet}
{:else}
  <UserMessage {item} {engine}>
    {#snippet extra()}
      {@render actions()}
    {/snippet}
  </UserMessage>
{/if}

<style>
  /* As the notes under a message sent (UserMessage's `.note`). */
  .note {
    color: var(--muted);
    font-size: 11.5px;
  }
  .act {
    border: none;
    background: none;
    padding: 0;
    font-family: inherit;
    cursor: pointer;
  }
  .act:hover {
    color: var(--p-ink);
    text-decoration: underline;
  }
  .edit {
    display: grid;
    gap: 6px;
    margin: 6px 0 0 22px;
  }
  .edit textarea {
    font: inherit;
    font-size: 12px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    resize: vertical;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
</style>

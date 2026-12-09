<script lang="ts">
  // A command beyond twelve lines, read in full screen (MO-5, M4): every line, then « Autoriser », armed once the last
  // line was seen, under the system's lock (M3). Read to its end here, the line's fold arms too.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { fInt } from '$shared/lib/format';
  import { answerStop, conversationOf } from '../lib/act';
  import { detailOf, type Detail } from '../lib/detail';
  import { openNext, overlay, currentThread } from '../lib/feed.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import { phone, stateOf } from '../lib/phone-spaces.svelte';
  import CommandBox from './CommandBox.svelte';
  import Screen from './Screen.svelte';
  import { fullRead } from './StopFold.svelte';

  const line = overlay.command!.line;
  let fetched = $state<Detail | null>(null);
  const detail = $derived(fetched ?? detailOf(line.request, null));
  let read = $state(false);
  let busy = $state(false);
  let said = $state<string | null>(null);
  const space = $derived(phone.spaces.find((s) => s.id === line.space.id));
  const cut = $derived(!space || stateOf(space) !== 'open');
  const lines = $derived(detail.text.split('\n').length);

  $effect(() => {
    conversationOf(line.space.id, line.agentId, line.request?.id)
      .then((items) => (fetched = detailOf(line.request, items)))
      .catch(() => {});
  });

  function seen() {
    read = true;
    fullRead.add(line.key);
  }

  async function allow() {
    busy = true;
    said = null;
    const before = currentThread();
    const o = await answerStop(line, 'allow');
    busy = false;
    if (o.ok) {
      closeSheet();
      openNext(before, line.key);
    } else said = 'locked' in o ? t('mobile.lock.cancelled') : o.error;
  }
</script>

<Screen title={line.title} sub={`${line.agentName} · ${line.space.name}`} label={t('mobile.answer.command')} onClose={closeSheet}>
  {#if detail.context}<p class="ctx">{detail.context}</p>{/if}
  <p class="meta" data-testid="command-meta">
    <span class="lines">{t('mobile.answer.lines', { count: lines, n: fInt(lines) })}</span>
    <span class="st" class:read>
      <i class="m-dot {read ? 'run' : 'wait'}" aria-hidden="true"></i>{read ? t('mobile.answer.readWhole') : t('mobile.answer.unread')}
    </span>
  </p>
  <CommandBox text={detail.text} prompt={detail.shell} onEnd={seen} />
  {#snippet foot()}
    {#if cut}<p class="note warn"><i class="m-dot wait" aria-hidden="true"></i>{t('mobile.answer.offline')}</p>{/if}
    {#if said}<p class="note" role="status">{said}</p>{/if}
    <div class="acts">
      <button type="button" class="b" onclick={closeSheet}>{t('mobile.viewer.close')}</button>
      <button type="button" class="b go" disabled={busy || cut || !read || !detail.whole} onclick={allow}>
        <Icon name="lock" size={16} />{t('mobile.answer.allow')}
      </button>
    </div>
    {#if !read}<p class="note">{t('mobile.answer.readToEnd')}</p>{/if}
  {/snippet}
</Screen>

<style>
  /* ESC-842, direction B: what the agent said last, then a line of meta (how many lines, read or not in a coloured word
     with its dot), the command in its well; « Fermer » and « Autoriser » under the thumb, filled as in the
     conversation's card. */
  .ctx {
    margin: 12px 0 0;
    font-size: var(--small);
    line-height: 1.45;
    color: var(--soft);
  }
  .meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 12px 0 8px;
    font-size: var(--meta);
    color: var(--muted);
  }
  .lines {
    font-variant-numeric: tabular-nums;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 550;
    color: var(--wait-ink);
  }
  .st.read {
    color: var(--run);
  }
  .acts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--gap-target);
  }
  .b {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: calc(var(--target) + 6px);
    border: 0;
    border-radius: var(--r-b);
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: inherit;
    font-weight: 600;
    font-size: var(--body);
    cursor: pointer;
  }
  .b.go {
    background: var(--text);
    color: var(--panel);
    box-shadow: none;
  }
  .b:active {
    filter: brightness(0.94);
  }
  .b:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .b:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 2px;
  }
  .note {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0 0 8px;
    font-size: var(--small);
    line-height: 1.42;
    color: var(--muted);
  }
  .acts + .note {
    margin: 8px 0 0;
  }
  .warn {
    color: var(--wait-ink);
  }
  .warn .m-dot {
    flex: none;
    transform: translateY(-1px);
  }
</style>

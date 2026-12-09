<script lang="ts">
  // An agent's conversation on the phone (MO-5, `docs/MOBILE.md` § 3.5): its messages read (Markdown, the tool calls in
  // rows, the last ones), the request it stopped on unfolded at its end, as in the thread; at the bottom, a message to
  // write or dictate (M9, the system's dictation), a photo of the phone joined to it. Read again every few seconds while
  // it is open; held in memory alone (M13). A space that is cut keeps what was read, dated and dimmed; sending waits for
  // the connection, the draft kept. ESC-838, direction B: a log, a gutter of hours on the left (« Toi » for the user's
  // messages, the time of a tool when it changes), the tools in rows with how they ended on the right, the field in a
  // well on the frame with « Envoyer » full.
  import { onMount, tick, untrack } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import { fTime } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import { renderMarkdown } from '$shared/lib/markdown';
  import { toolArg, toolIcon, toolLabel } from '$shared/lib/tools';
  import type { Attachment, ConvItem, ToolItem, TurnView } from '$shared/lib/types';
  import { conversationPage, failText, laid, sendMessage, turnOf } from '../lib/act';
  import { currentThread } from '../lib/feed.svelte';
  import { draftOf, keepDraft } from '../lib/kept';
  import { closeTalk, type Talk } from '../lib/nav.svelte';
  import { phone, refreshSpace, stateOf } from '../lib/phone-spaces.svelte';
  import type { StoppedLine } from '../lib/thread';
  import { photoAttachment } from '../lib/voice';
  import Mic from './Mic.svelte';
  import Screen from './Screen.svelte';
  import StopFold from './StopFold.svelte';
  import TurnFold from './TurnFold.svelte';

  /** The items of a page (ESC-99): the last ones read every few seconds, the earlier ones on demand. */
  const PAGE = 60;
  const EVERY = 2500;

  let { talk }: { talk: Talk } = $props();

  const space = $derived(phone.spaces.find((s) => s.id === talk.space));
  const cut = $derived(!space || stateOf(space) !== 'open');
  const agent = $derived(
    space?.glance?.agents.find((a) => a.id === talk.agent) ?? space?.glance?.resting?.find((a) => a.id === talk.agent) ?? null,
  );
  /** Its name and project, kept once known: an agent at rest for more than an hour leaves the glance. */
  let known = $state<{ name: string; project: string }>({ name: untrack(() => talk.name ?? ''), project: '' });
  $effect(() => {
    const p = space?.glance?.projects.find((x) => x.id === agent?.projectId);
    if (agent) known = { name: agent.name, project: p?.name ?? untrack(() => known.project) };
  });
  const stopped = $derived.by(() => {
    const th = currentThread();
    return th.stopped.find((l): l is StoppedLine => l.kind === 'stopped' && l.space.id === talk.space && l.agentId === talk.agent) ?? null;
  });

  /** The items read, oldest first: the last page, and the earlier ones asked for. */
  let items = $state<ConvItem[] | null>(null);
  /** The index of the first of them among the items of the conversation: those before it are not read. */
  let start = $state(0);
  /** A reading under way: the next one waits for it, never two at once (ESC-99). */
  let reading = false;
  let readingEarlier = $state(false);
  /** The review of its turn (LR-6), read only; null: nothing written, or a core without it. */
  let turn = $state<TurnView | null>(null);
  let readAt = $state(0);
  let error = $state<string | null>(null);
  let text = $state(untrack(() => draftOf(`${talk.space}:talk:${talk.agent}`)));
  let photos = $state<(Attachment & { url: string })[]>([]);
  let sending = $state(false);
  let said = $state<string | null>(null);
  let list = $state<HTMLElement>();
  let picker = $state<HTMLInputElement>();

  const shown = $derived.by(() => {
    const all = (items ?? []).filter((i) => !i.parent && ['user', 'text', 'tool'].includes(i.kind));
    return { earlier: start, items: all };
  });
  /** The gutter of each item: « Toi », the time of a tool when it differs from the one above, or nothing. */
  const gutter = $derived.by(() => {
    const out: string[] = [];
    let last = '';
    for (const i of shown.items) {
      if (i.kind === 'user') {
        out.push(t('mobile.talk.you'));
        last = '';
      } else if (i.kind === 'tool' && i.ts) {
        const h = fTime(i.ts);
        out.push(h === last ? '' : h);
        last = h;
      } else out.push('');
    }
    return out;
  });

  async function read(scroll = false) {
    if (reading) return;
    reading = true;
    try {
      const page = await conversationPage(talk.space, talk.agent, { limit: PAGE });
      const got = laid(items, start, page);
      void turnOf(talk.space, talk.agent).then(
        (v) => (turn = v.files.length ? v : null),
        () => {},
      );
      const grew = !items || got.items.length !== items.length;
      items = got.items;
      start = got.start;
      readAt = Date.now();
      error = null;
      if (scroll || grew) {
        await tick();
        const box = list?.parentElement;
        box?.scrollTo({ top: box.scrollHeight });
      }
    } catch (e) {
      if (!items) error = failText(e);
    } finally {
      reading = false;
    }
  }

  /** The page before the first item read. */
  async function readEarlier() {
    if (readingEarlier || !items || start <= 0) return;
    readingEarlier = true;
    try {
      const page = await conversationPage(talk.space, talk.agent, { before: start, limit: PAGE });
      items = [...page.items, ...items];
      start = page.start;
    } catch (e) {
      said = failText(e);
    } finally {
      readingEarlier = false;
    }
  }

  onMount(() => {
    void read(true);
    const timer = setInterval(() => {
      if (!cut) void read();
    }, EVERY);
    return () => clearInterval(timer);
  });

  function write(v: string) {
    text = v;
    keepDraft(`${talk.space}:talk:${talk.agent}`, v);
  }

  async function pick(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    said = null;
    for (const f of Array.from(input.files ?? [])) {
      const a = await photoAttachment(f);
      if (a) photos = [...photos, a];
      else said = t('mobile.talk.photoTooBig');
    }
    input.value = '';
  }

  async function send() {
    if (cut || sending || (!text.trim() && !photos.length)) return;
    sending = true;
    said = null;
    const o = await sendMessage(
      { id: talk.space, name: space?.name ?? '', here: space?.here ?? false },
      talk.agent,
      text.trim(),
      photos.map(({ name, mediaType, data }) => ({ name, mediaType, data })),
    );
    sending = false;
    if (o.ok) {
      write('');
      photos = [];
      said = t('mobile.talk.sent');
      void read(true);
      void refreshSpace(talk.space);
    } else if ('error' in o) said = o.error;
  }

  const status = $derived(
    agent?.status === 'waiting' ? t('mobile.talk.waits') : agent?.status === 'running' ? t('mobile.talk.working') : t('mobile.talk.idle'),
  );
  const tone = $derived(agent?.status === 'waiting' ? 'wait' : agent?.status === 'running' ? 'run' : 'idle');
  const toolLine = (i: ToolItem) => toolArg(i, '');
</script>

<Screen
  title={known.name || stopped?.agentName || ''}
  sub={[known.project, space?.name].filter(Boolean).join(' · ')}
  mark={{ text: status, tone }}
  label={known.name || stopped?.agentName || ''}
  onClose={closeTalk}
>
  <div class="conv" class:dim={cut} bind:this={list} data-testid="conversation">
    {#if cut && readAt}<p class="note warn" role="status">{t('mobile.talk.dated', { time: fTime(readAt) })}</p>{/if}
    {#if error}
      <p class="note" role="alert">{t('mobile.talk.failed', { error })}</p>
    {:else if !items}
      <p class="note" role="status">{t('mobile.talk.loading')}</p>
    {:else if !shown.items.length}
      <p class="note">{t('mobile.talk.empty')}</p>
    {:else}
      {#if shown.earlier}
        <p class="note">
          {t('mobile.talk.earlier', { count: shown.earlier })}
          <button type="button" class="more" disabled={readingEarlier || cut} onclick={() => void readEarlier()}>
            {t('mobile.talk.more')}
          </button>
        </p>
      {/if}
      {#each shown.items as i, n (i.id)}
        <div class="le" class:tl={i.kind === 'tool'} class:sep={n > 0 && i.kind !== 'tool'}>
          <span class="h" class:me={i.kind === 'user'} aria-hidden={i.kind === 'user' ? undefined : 'true'}>{gutter[n]}</span>
          {#if i.kind === 'user'}
            <div class="me">
              <p>{i.text}</p>
              {#if i.images}<span class="att"><Icon name="image" size={13} />{i.images}</span>{/if}
            </div>
          {:else if i.kind === 'text'}
            <div class="md ai">
              <!-- eslint-disable-next-line svelte/no-at-html-tags -- renderMarkdown sanitizes (DOMPurify) -->
              {@html renderMarkdown(i.text)}
            </div>
          {:else if i.kind === 'tool'}
            <p class="tool" class:err={i.status === 'error'}>
              <Icon name={toolIcon(i.name)} size={14} />
              <b>{toolLabel(i.name)}</b>
              <code>{toolLine(i)}</code>
              {#if i.status === 'ok'}<span class="r ok"><Icon name="check" size={14} /></span>
              {:else if i.status === 'error'}<span class="r"><Icon name="close" size={14} /></span>
              {:else if i.status === 'running'}<span class="r spin" aria-hidden="true"></span>{/if}
            </p>
          {/if}
        </div>
      {/each}
    {/if}
    {#if turn}<TurnFold {turn} />{/if}
    {#if stopped}
      <div class="card">
        <p class="cardh">
          <Icon name="shield" size={15} />{stopped.stop === 'question'
            ? t('inboxViews.kind.question')
            : stopped.stop === 'plan'
              ? t('inboxViews.kind.plan')
              : stopped.stop === 'signIn'
                ? stopped.title
                : t('inboxViews.kind.permission')} · {t('inboxViews.stopped')}
        </p>
        <StopFold line={stopped} {cut} inTalk onSettled={() => void read(true)} />
      </div>
    {/if}
  </div>
  {#snippet foot()}
    {#if cut}<p class="note warn" role="status">{t('mobile.talk.offline')}</p>{/if}
    {#if said}<p class="note" role="status">{said}</p>{/if}
    {#if photos.length}
      <div class="photos">
        {#each photos as p, n (n)}
          <span class="ph">
            <img src={p.url} alt={p.name} />
            <button type="button" aria-label={t('mobile.talk.removePhoto')} onclick={() => (photos = photos.filter((_, k) => k !== n))}>
              <Icon name="close" size={12} />
            </button>
          </span>
        {/each}
      </div>
    {/if}
    <div class="compose">
      <button type="button" class="ic" aria-label={t('mobile.talk.photo')} onclick={() => picker?.click()}>
        <Icon name="image" size={20} />
      </button>
      <input bind:this={picker} type="file" accept="image/*" hidden onchange={pick} data-testid="photo-input" />
      <textarea
        rows="1"
        placeholder={t('mobile.talk.placeholder', { agent: known.name })}
        value={text}
        oninput={(e) => write(e.currentTarget.value)}
        aria-label={t('mobile.talk.placeholder', { agent: known.name })}></textarea>
      <Mic onHeard={(h) => write(text ? `${text.trimEnd()} ${h}` : h)} />
      <button
        type="button"
        class="send"
        aria-label={t('mobile.talk.send')}
        disabled={cut || sending || (!text.trim() && !photos.length)}
        onclick={send}
      >
        {t('mobile.talk.send')}
      </button>
    </div>
  {/snippet}
</Screen>

<style>
  .conv {
    display: grid;
    gap: 0;
    padding: 8px 0 4px;
    align-content: end;
    min-height: 100%;
  }
  .dim {
    opacity: 0.6;
  }
  .le {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr);
    gap: 10px;
    padding: 7px 0;
    margin-left: -6px;
  }
  .le.tl {
    padding: 2px 0;
  }
  .le.sep {
    margin-top: 6px;
    padding-top: 12px;
    box-shadow: inset 0 1px 0 var(--line);
  }
  .h {
    font-size: 12px;
    line-height: 1.7;
    color: var(--muted);
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .h.me {
    color: var(--p-ink);
    font-weight: 600;
  }
  .me p {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
    font-weight: 500;
  }
  .att {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .ai {
    min-width: 0;
    overflow-wrap: anywhere;
    color: var(--text-ai);
  }
  .ai :global(p) {
    margin: 0 0 8px;
  }
  .ai :global(p:last-child) {
    margin-bottom: 0;
  }
  .ai :global(pre) {
    overflow-x: auto;
  }
  .tool {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    margin: 0;
    padding: 0 10px;
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.035);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 13.5px;
    color: var(--muted);
    min-width: 0;
  }
  .tool b {
    color: var(--soft);
    font-weight: 600;
  }
  .tool code {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .r {
    flex: none;
    display: inline-flex;
  }
  .r.ok {
    color: var(--run);
  }
  .tool.err b,
  .tool.err .r {
    color: var(--del);
  }
  .spin {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1.5px solid var(--line-3);
    border-top-color: var(--p-ink);
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .card {
    margin-top: 10px;
    padding: 12px;
    border-radius: var(--r-l);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .cardh {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0 0 8px;
    color: var(--wait-ink);
    font-weight: 600;
  }
  .note {
    margin: 0 0 6px;
    font-size: var(--small);
    color: var(--muted);
  }
  .warn {
    color: var(--wait-ink);
  }
  .more {
    margin-left: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--p-ink);
    font: inherit;
    text-decoration: underline;
  }
  .more:disabled {
    opacity: 0.5;
  }
  .photos {
    display: flex;
    gap: 8px;
    margin-bottom: 8px;
  }
  .ph {
    position: relative;
    width: 56px;
    height: 56px;
    border-radius: 10px;
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .ph img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ph button {
    position: absolute;
    top: 2px;
    right: 2px;
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.6);
    color: #fff;
  }
  .compose {
    display: flex;
    align-items: flex-end;
    gap: 4px;
  }
  textarea {
    flex: 1;
    min-width: 0;
    min-height: calc(var(--target) + 2px);
    max-height: 140px;
    padding: 11px 12px;
    border: 0;
    border-radius: var(--r-b);
    outline: none;
    resize: none;
    field-sizing: content;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: inherit;
    font-size: var(--body);
  }
  /* The prompt on one line, cut: the field grows with what is written, not with it. */
  textarea::placeholder {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  textarea:focus-visible {
    box-shadow:
      inset 0 0 0 1px color-mix(in oklch, var(--p) 60%, transparent),
      0 0 0 3px color-mix(in oklch, var(--p) 14%, transparent);
  }
  .ic {
    flex: none;
    width: var(--target);
    height: calc(var(--target) + 2px);
    border: 0;
    border-radius: var(--r-b);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--soft);
  }
  .send {
    flex: none;
    min-height: calc(var(--target) + 2px);
    padding: 0 14px;
    border: 0;
    border-radius: var(--r-b);
    background: var(--primary);
    color: var(--on-primary);
    font: inherit;
    font-size: 15px;
    font-weight: 600;
  }
  .send:disabled {
    opacity: 0.4;
  }
</style>

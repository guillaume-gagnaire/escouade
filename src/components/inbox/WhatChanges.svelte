<script lang="ts">
  // « Ce qui change » (ESC-846, Docs B2; design/docs-etude-2-3, direction B « Fondu dans le travail »): where the user
  // approves a ticket, why it changed. On the left, the answers of « À toi » that settled it (the question, the option
  // chosen, the day) and what its agent says it did (its report, its criteria); on the right, the pages of the spec its
  // work changes, read in its diff as code: each opens its diff. On a server that does not serve `ticket_spec` (one of
  // before ESC-846, of the same protocol: ESC-855), the left alone: the pages are not asked.
  import { connection, serves } from '../../lib/connection.svelte';
  import { fDateShort } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { inbox } from '../../lib/inbox/inbox.svelte';
  import { api } from '../../lib/ipc';
  import { app } from '../../lib/state.svelte';
  import type { SpecTouch, Ticket, TicketSpec } from '../../lib/types';
  import { choiceOf, pageName, settledBy } from '../../lib/what-changes';
  import Icon from '../Icon.svelte';

  let { ticket }: { ticket: Ticket } = $props();

  const settled = $derived(settledBy(inbox.asks, ticket.id));
  const criteria = $derived(ticket.criteria);
  const progress = $derived(ticket.progress);

  let spec = $state<TicketSpec | null>(null);
  let error = $state<string | null>(null);
  /** The server the window is on serves the pages of a ticket (always, on this computer). */
  const specServed = $derived(serves(connection, 'ticket_spec'));

  // Read again when its agent ends a loop (its work changed) or when another ticket is shown.
  $effect(() => {
    const id = ticket.id;
    void ticket.iteration;
    void ticket.column;
    if (!specServed) return;
    let gone = false;
    error = null;
    api
      .ticketSpec(id)
      .then((s) => {
        if (!gone) spec = s;
      })
      .catch((e) => {
        if (!gone) error = String(e);
      });
    return () => {
      gone = true;
    };
  });

  function open(page: SpecTouch) {
    if (!spec) return;
    app.modal = {
      kind: 'diff',
      projectId: ticket.projectId,
      agentId: null,
      paths: [],
      title: t('inboxViews.changes.diffTitle', { key: ticket.key }),
      text: spec.diff,
      focus: page.path,
    };
  }
</script>

<section class="wc" aria-labelledby="wc-title" data-testid="what-changes">
  <h3 id="wc-title">{t('inboxViews.changes.title')}</h3>
  <div class="cols">
    <div class="col">
      <h4>{t('inboxViews.changes.why')}</h4>
      {#each settled as a (a.id)}
        <div class="card" data-testid="wc-choice" data-ask={a.id}>
          <div class="by">{t('inboxViews.changes.choice', { id: a.id, date: fDateShort(a.answer?.at ?? a.updatedAt, app.now) })}</div>
          <p class="q">{a.title}</p>
          <p class="said chosen">{choiceOf(a)}</p>
          {#if a.answer?.note}<p class="q">{a.answer.note}</p>{/if}
        </div>
      {/each}
      {#if progress.length}
        <div class="card" data-testid="wc-agent">
          <div class="by">{t('inboxViews.changes.agent')}</div>
          <ul class="said steps">
            {#each progress as p, i (i)}<li>{p}</li>{/each}
          </ul>
        </div>
      {:else if !settled.length}
        <p class="quiet">{t('inboxViews.changes.noWhy')}</p>
      {/if}
      {#if criteria.length}
        <h4>{t('inboxViews.changes.criteria')}</h4>
        <ul class="crit" aria-label={t('inboxViews.changes.criteria')}>
          {#each criteria as c, i (i)}
            <li class:ok={c.ok}>
              <span class="mark" role="img" aria-label={t(c.ok ? 'inboxViews.changes.met' : 'inboxViews.changes.unmet')}>
                <Icon name={c.ok ? 'check-c' : 'circle'} size={14} />
              </span>
              <span>
                {c.text}{#if c.note}<span class="cnote">{c.note}</span>{/if}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    {#if specServed}<div class="col" data-testid="wc-spec">
        <h4>{t('inboxViews.changes.spec')}</h4>
        {#if error}
          <p class="quiet" role="status">{t('inboxViews.changes.specError', { error })}</p>
        {:else if !spec}
          <p class="quiet" role="status">{t('inboxViews.changes.specLoading')}</p>
        {:else if !spec.pages.length}
          <p class="quiet" data-testid="wc-no-page">{t('inboxViews.changes.specNone')}</p>
        {:else}
          <ul class="pages" aria-label={t('inboxViews.changes.pages')}>
            {#each spec.pages as p, i (p.path)}
              <li>
                <button
                  class="page"
                  data-testid="wc-page"
                  data-path={p.path}
                  aria-label={t('inboxViews.changes.open', { page: pageName(p.path) })}
                  onclick={() => open(p)}
                >
                  <span class="head">
                    <span class="path">{pageName(p.path)}</span>
                    <span class="cnt">
                      {#if p.added}<span class="add">+{p.added}</span>{/if}
                      {#if p.removed}<span class="del">−{p.removed}</span>{/if}
                    </span>
                  </span>
                  {#if i === 0 && p.excerpt.length}
                    <span class="excerpt" aria-hidden="true">
                      {#each p.excerpt as l, j (j)}<span class="l" class:add={l.startsWith('+')} class:del={l.startsWith('-')}>
                          {l}
                        </span>{/each}
                    </span>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <p class="note">{t('inboxViews.changes.specNote')}</p>
      </div>{/if}
  </div>
</section>

<style>
  .wc {
    container-type: inline-size;
    display: grid;
    gap: 12px;
    min-width: 0;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  h3 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text);
  }
  h4 {
    margin: 4px 0 0;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .cols {
    display: grid;
    gap: 18px;
    min-width: 0;
  }
  @container (min-width: 620px) {
    .cols {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      gap: 22px;
    }
  }
  .col {
    display: grid;
    align-content: start;
    gap: 10px;
    min-width: 0;
  }
  .card {
    display: grid;
    gap: 6px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--r);
    background: var(--well);
  }
  .by {
    font-size: 12px;
    color: var(--muted);
  }
  .q {
    margin: 0;
    font-size: 12.5px;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .said {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.5;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .chosen {
    font-weight: 600;
  }
  .steps {
    display: grid;
    gap: 2px;
    padding-left: 16px;
  }
  .quiet,
  .note {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted);
  }
  .crit {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    color: var(--soft);
  }
  .crit li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr);
    gap: 6px;
    align-items: start;
  }
  .crit .mark {
    display: inline-flex;
    padding-top: 2px;
    color: var(--muted);
  }
  .crit li.ok .mark {
    color: var(--add);
  }
  .cnote {
    display: block;
    font-size: 12px;
    color: var(--muted);
  }
  .pages {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .page {
    display: grid;
    width: 100%;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--r);
    background: var(--well);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .page:hover {
    border-color: var(--line-2);
    background: var(--hover);
  }
  .page:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 12px;
  }
  .path {
    min-width: 0;
    overflow: hidden;
    font-family: var(--mono);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cnt {
    display: inline-flex;
    gap: 6px;
    flex: none;
    font-family: var(--mono);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .add {
    color: var(--add);
  }
  .del {
    color: var(--del);
  }
  .excerpt {
    display: grid;
    padding: 8px 12px 10px;
    border-top: 1px solid var(--line);
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.65;
  }
  .excerpt .l {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }
</style>

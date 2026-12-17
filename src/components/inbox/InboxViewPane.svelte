<script lang="ts">
  import { fSince } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { act, later, putBack, run } from '../../lib/inbox/act';
  import { fLater, laterTimes } from '../../lib/inbox/inbox.svelte';
  import { answerable, blocking, gesturesOf, type Gesture, type InboxItem } from '../../lib/inbox/views';
  import { menu, type MenuItem } from '../../lib/menu.svelte';
  import { rhythmLabel } from '../../lib/scheduled';
  import { app } from '../../lib/state.svelte';
  import { toolLabel } from '../../lib/tools';
  import RejectForm from '../board/RejectForm.svelte';
  import ReviewCount from '../board/ReviewCount.svelte';
  import Icon from '../Icon.svelte';
  import PrivateMark from '../PrivateMark.svelte';
  import EntryFacts from '../settings/manage/EntryFacts.svelte';
  import TeamProjectAsk from './TeamProjectAsk.svelte';
  import WhatChanges from './WhatChanges.svelte';
  import EntryRequest from '../team/EntryRequest.svelte';
  import SixWords from '../team/SixWords.svelte';
  import { gestureLabel, viewTitle } from './view-title';

  // A view of the box « À toi » opened in the panel of its screen (ESC-513, in ESC-510's `InboxScreen`): what its source
  // says of it (the command or the plan asked for, the question and its options, the ticket's block), the gestures of its
  // source with what they need (a word with a refusal, the options of a question, what to change for a ticket sent back),
  // and « Plus tard » at the times the box offers. Everything it does, its source does: what it says under its gestures.
  // Where it comes from is in the screen's bar.
  let { view, ondone }: { view: InboxItem; ondone?: (v: InboxItem) => void } = $props();

  const gestures = $derived(view.teamRequest ? [] : gesturesOf(view));
  let busy = $state(false);
  let denying = $state(false);
  let rejecting = $state(false);
  /** A project a member proposes (TU-3): « Restreindre l’accès… » and « Refuser » ask first. */
  let restricting = $state(false);
  let declining = $state(false);
  let word = $state('');
  /** The option picked for each question, by question. */
  let picked = $state<Record<string, string>>({});
  const questions = $derived(view.request?.questions ?? []);
  const complete = $derived(questions.every((q) => picked[q.question]));

  // Another view in the pane: what was typed for the last one goes.
  $effect(() => {
    void view.key;
    denying = false;
    rejecting = false;
    restricting = false;
    declining = false;
    word = '';
    picked = {};
  });

  async function go(p: Promise<boolean>) {
    if (busy) return;
    busy = true;
    try {
      if (await p) ondone?.(view);
    } finally {
      busy = false;
    }
  }

  /**
   * A gesture of the line. On a line the squad lead took in hand (ESC-557), the user is asked first: the lead is checking
   * it, its note said.
   */
  function gesture(g: Gesture) {
    const m = view.mark;
    if (m?.kind !== 'claimed' || !g.inBox) return doGesture(g);
    app.modal = {
      kind: 'confirm',
      title: t('inboxViews.mark.confirmTitle', { name: m.byName }),
      body: t('inboxViews.mark.confirmBody', { note: m.note }),
      confirm: gestureLabel(view, g),
      onConfirm: () => doGesture(g),
    };
  }

  function doGesture(g: Gesture) {
    if (g.id === 'deny') denying = true;
    else if (g.id === 'restrict') restricting = true;
    else if (g.id === 'decline' && view.source === 'teamProject') declining = true;
    else if (g.id === 'reject') rejecting = true;
    else if (g.id === 'answer') void go(act(view, { act: 'answer', answers: picked }));
    else void go(run(view, g));
  }

  const note = $derived.by(() => {
    switch (view.source) {
      case 'permission':
      case 'question':
      case 'plan':
        return t('inboxViews.note.request', { agent: view.agentName ?? '' });
      case 'ticketReview':
      case 'ticketBlocked':
        return t('inboxViews.note.ticket');
      case 'decision':
        return t('inboxViews.note.decision');
      case 'docs':
        return t('inboxViews.note.docs');
      case 'review':
        return t('inboxViews.note.review');
      case 'handoff':
        return t('inboxViews.note.handoff', { branch: view.branch ?? '' });
      case 'teamAccept':
        return t('inboxViews.note.teamAccept', { name: view.by ?? '' });
      case 'scheduled':
        return t('inboxViews.note.scheduled', { name: view.by ?? '' });
      case 'teamProposal':
        return t(`inboxViews.note.proposal.${view.proposal ?? 'entrust'}`);
      case 'connector':
        return t('inboxViews.note.connector', { count: view.connector?.projects.length ?? 1 });
      case 'teamProject':
        return t('inboxViews.note.teamProject', { team: view.teamProject?.teamName ?? view.projectName });
      case 'teamAdmission':
        return view.teamRequest ? '' : t('inboxViews.note.teamAdmission');
      case 'serverRecovery':
        return t('inboxViews.note.serverRecovery');
      case 'serverEntry':
        return t('inboxViews.note.serverEntry');
    }
  });

  /** « Plus tard »: the times the box offers, as for a request. */
  function putOff(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const items: MenuItem[] = laterTimes(Date.now()).map((x) => ({
      label: t(`inbox.later.${x.key}`),
      hint: fLater(x.at),
      onClick: () => void go(later(view, x.at).then(() => true)),
    }));
    menu.open = { x: r.left, y: r.bottom + 4, items, keyboard: e.detail === 0 };
  }
</script>

<section class="ivw-pane" data-testid="ivw-pane" data-key={view.key} aria-labelledby="ivw-pane-title">
  <header>
    <div class="kind" class:stopped={blocking(view)}>
      {t(`inboxViews.kind.${view.source}`)}{#if blocking(view)}{' · '}{t('inboxViews.stopped')}{/if}
    </div>
    <h2 id="ivw-pane-title">{viewTitle(view)}</h2>
    <div class="meta">
      {#if view.private}<PrivateMark />{/if}
      <span>{view.projectName}</span>
      {#if view.agentName}<span>· {view.agentName}</span>{/if}
      {#if view.ticketKey}<span>· {view.ticketKey}</span>{/if}
      {#if view.since}<span>· {t('inboxViews.since', { since: fSince(view.since, app.now) })}</span>{/if}
      {#if view.snoozedUntil}<span>· {t('inboxViews.until', { when: fLater(view.snoozedUntil) })}</span>{/if}
    </div>
  </header>

  {#if view.mark}
    <!-- What the squad lead said of it (ESC-557): on it, or settled another way, with its note. -->
    <div class="mark" class:settled={view.mark.kind === 'settled'} data-testid="ivw-mark" data-mark={view.mark.kind}>
      <div class="who">
        <Icon name={view.mark.kind === 'settled' ? 'check-c' : 'agents'} size={13} />
        {t(view.mark.kind === 'settled' ? 'inboxViews.mark.settled' : 'inboxViews.mark.claimed', {
          name: view.mark.byName,
          when: fLater(view.mark.at),
        })}
      </div>
      <p class="said">{t('inboxViews.mark.note', { note: view.mark.note })}</p>
      <p class="desc">{t(view.mark.kind === 'settled' ? 'inboxViews.mark.settledNote' : 'inboxViews.mark.claimedNote')}</p>
      <div>
        <button class="btn small" class:primary={view.mark.kind === 'settled'} onclick={() => void putBack(view)} data-gesture="putBack">
          {t('inboxViews.mark.reopen')}
        </button>
      </div>
    </div>
  {/if}

  {#if view.advice}
    <!-- What the Overseer recommends of a request it left to the user (ESC-646): never an answer. -->
    <div class="advice" data-testid="ivw-advice" data-recommend={view.advice.recommend ?? ''}>
      <div class="who">
        <Icon name="shield" size={13} />
        {t(
          view.advice.recommend === 'allow'
            ? 'inboxViews.advice.allow'
            : view.advice.recommend === 'deny'
              ? 'inboxViews.advice.deny'
              : 'inboxViews.advice.none',
        )}
        · {fLater(view.advice.at)}
      </div>
      <p class="said">{t('inboxViews.mark.note', { note: view.advice.why })}</p>
      <p class="desc">{t('inboxViews.advice.note')}</p>
    </div>
  {/if}

  {#if view.request && view.source !== 'question'}
    <div class="what">
      <div class="tool">{toolLabel(view.request.tool)}</div>
      <pre class="arg">{view.request.arg}</pre>
      {#if view.request.description}<p class="desc">{view.request.description}</p>{/if}
      {#if view.request.reason}<p class="desc">{view.request.reason}</p>{/if}
    </div>
  {:else if view.source === 'question' && answerable(view)}
    {#each questions as q (q.question)}
      <fieldset class="question">
        <legend>{q.question}</legend>
        {#each q.options as o (o)}
          <label class="opt">
            <input type="radio" name={`ivw-${view.key}-${q.question}`} value={o} bind:group={picked[q.question]} />
            <span>{o}</span>
          </label>
        {/each}
      </fieldset>
    {/each}
  {:else if view.blocked}
    <p class="blocked">{view.blocked}</p>
  {:else if view.scheduled}
    <!-- A task an agent scheduled (ESC-647): its project, rhythm and prompt, read before the go-ahead. -->
    <dl class="sched" data-testid="ivw-scheduled">
      <dt>{t('inboxViews.scheduled.project')}</dt>
      <dd>{view.projectName}</dd>
      <dt>{t('inboxViews.scheduled.rhythm')}</dt>
      <dd>{rhythmLabel(view.scheduled.rhythm)} <code>{view.scheduled.cron}</code></dd>
      <dt>{t('inboxViews.scheduled.prompt')}</dt>
      <dd><pre class="arg">{view.scheduled.description}</pre></dd>
      {#if view.scheduled.criteria.length}
        <dt>{t('inboxViews.scheduled.criteria')}</dt>
        <dd>
          <ul>
            {#each view.scheduled.criteria as c, i (i)}<li>{c}</li>{/each}
          </ul>
        </dd>
      {/if}
    </dl>
  {/if}

  {#if view.source === 'ticketReview' && view.ticketId && app.tickets[view.ticketId]}
    <!-- Why it changed (ESC-846): the answer of « À toi » that settled it, its agent's report, the pages of the spec. -->
    <WhatChanges ticket={app.tickets[view.ticketId]} />
  {/if}

  {#if view.source === 'ticketReview' && view.ticketId && app.tickets[view.ticketId]?.agentId}
    <!-- What the live review says of its agent's turn (LR-5): « 4 fichiers sur 6 relus », each file not reviewed opens. -->
    <ReviewCount agentId={app.tickets[view.ticketId].agentId!} />
  {/if}

  {#if view.teamAdmission}
    <!-- A request to enter a team (TU-6): its six words, to compare with the invitee's screen before « Faire entrer ». -->
    <div class="admission" data-testid="ivw-admission">
      <SixWords words={view.teamAdmission.admission.words} label={t('team.admit.words')} hint={t('team.admit.differHint')} />
    </div>
  {/if}

  {#if view.serverRecovery}
    <!-- A recovery asked on a server managed here (MT-10): the team's id and the code both screens show. -->
    <dl class="sched" data-testid="ivw-server-recovery">
      <dt>{t('teamServer.recover.team')}</dt>
      <dd><code>{view.serverRecovery.recovery.team}</code></dd>
      <dt>{t('inboxViews.recoveryCode')}</dt>
      <dd><code>{view.serverRecovery.recovery.check}</code></dd>
    </dl>
  {:else if view.serverEntry}
    <EntryFacts entry={view.serverEntry.entry} />
  {:else if view.teamRequest && view.mark?.kind !== 'settled'}
    <!-- A request by the team code (MT-6), with its own gestures: « Faire entrer », « Refuser » and block. -->
    <EntryRequest
      team={view.teamRequest.team}
      teamName={view.teamRequest.teamName}
      server={view.teamRequest.server}
      request={view.teamRequest.request}
      ondone={() => ondone?.(view)}
    />
  {/if}

  {#if view.teamProject}
    <TeamProjectAsk
      ask={view.teamProject}
      mode={restricting ? 'restrict' : declining ? 'decline' : 'none'}
      {busy}
      onsend={(a) => go(act(view, a))}
      oncancel={() => {
        restricting = false;
        declining = false;
      }}
    />
  {/if}

  {#if denying}
    <div class="form">
      <label class="field-label" for="ivw-deny">{t('inboxViews.denyLabel')}</label>
      <textarea id="ivw-deny" class="field" rows="3" bind:value={word}></textarea>
      <div class="acts">
        <button class="btn small" disabled={busy} onclick={() => go(act(view, { act: 'deny', message: word.trim() || null }))}>
          {t('inboxViews.act.deny')}
        </button>
        <button class="btn small ghost" onclick={() => (denying = false)}>{t('common.cancel')}</button>
      </div>
    </div>
  {:else if rejecting}
    <div class="form">
      <RejectForm onsubmit={(comment) => go(act(view, { act: 'reject', comment }))} oncancel={() => (rejecting = false)} />
    </div>
  {:else if restricting || declining}
    <!-- Their form is the proposal's, above. -->
  {:else if view.mark?.kind !== 'settled'}
    <div class="acts">
      {#each gestures as g (g.id)}
        <button
          class="btn"
          class:primary={g.primary}
          disabled={busy || (g.id === 'answer' && !complete)}
          data-gesture={g.id}
          onclick={() => gesture(g)}
        >
          {gestureLabel(view, g)}
        </button>
      {/each}
      {#if !blocking(view)}
        {#if view.snoozedUntil}
          <button class="btn ghost" onclick={() => later(view, null)}>{t('inboxViews.later.back')}</button>
        {:else}
          <button class="btn ghost" aria-haspopup="menu" onclick={putOff} data-gesture="later">
            <Icon name="clock" size={13} />{t('inboxViews.later.button')}
          </button>
        {/if}
      {/if}
    </div>
  {/if}
  {#if note && view.mark?.kind !== 'settled'}<p class="note">{note}</p>{/if}
</section>

<style>
  .ivw-pane {
    display: grid;
    align-content: start;
    gap: 14px;
    padding: 20px 24px;
    min-width: 0;
    color: var(--text);
  }
  header {
    display: grid;
    gap: 6px;
  }
  .kind {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .kind.stopped {
    color: var(--wait);
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--dim);
  }
  .what {
    display: grid;
    gap: 6px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--r);
    background: var(--well);
  }
  .tool {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .sched {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0;
    font-size: 12.5px;
  }
  .sched dt {
    color: var(--muted);
  }
  .sched dd {
    min-width: 0;
    margin: 0;
  }
  .sched ul {
    margin: 0;
    padding-left: 16px;
  }
  .arg {
    margin: 0;
    max-height: 220px;
    overflow: auto;
    font-family: var(--mono);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .desc,
  .blocked,
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }
  .blocked {
    color: var(--warn-ink);
  }
  .mark {
    display: grid;
    gap: 6px;
    padding: 12px;
    border-radius: var(--r);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .advice {
    display: grid;
    gap: 6px;
    padding: 12px;
    border-radius: var(--r);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .advice .who {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--teal-ink);
  }
  .advice .said {
    margin: 0;
    font-size: 13px;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .mark .who {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--teal-ink);
  }
  .mark.settled .who {
    color: var(--run);
  }
  .mark .said {
    margin: 0;
    font-size: 13px;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .question {
    display: grid;
    gap: 4px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--r);
  }
  legend {
    padding: 0 4px;
    font-size: 13px;
    font-weight: 600;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .form {
    display: grid;
    gap: 8px;
  }
  .field-label {
    font-size: 12px;
    color: var(--muted);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .acts .btn :global(.icon) {
    margin-right: 4px;
  }
</style>

<script lang="ts">
  // The screen « Overseer d'équipe » (OE-4, docs/TEAM-OVERSEER.md §6), in the team's space: where it runs and, for an
  // administrator, « Activer » on a machine of the team or « Éteindre »; the thread, each line with its author and their
  // role, the Overseer's actions with « Annuler » (for who asked, or an administrator); the instructions in force with
  // their author, « Retirer » for their author or an administrator. A member asks; only an administrator's words become
  // a durable instruction. A reader reads.
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../lib/i18n';
  import { fDateTime, fTime } from '../../lib/format';
  import { errorText } from '../../lib/teams.svelte';
  import {
    eventText,
    leaseText,
    roleText,
    shownLines,
    splitDirectives,
    switchedText,
    teamOverseerApi,
    undoText,
    type OverseerScreen,
  } from '../../lib/team-overseer';

  let { teamId, onback }: { teamId: string; onback?: () => void } = $props();

  let v = $state<OverseerScreen | null>(null);
  let busy = $state(false);
  let failure = $state('');
  let text = $state('');
  let by = $state('');
  let machine = $state('');
  let timer: ReturnType<typeof setInterval> | undefined;

  async function load() {
    try {
      const got = await teamOverseerApi.get(teamId);
      v = got;
      if (!by) by = got.signerName;
      if (!machine) machine = got.lease.machineMember ?? got.machines[0]?.member ?? '';
    } catch (e) {
      if (!v) failure = errorText(e);
    }
  }

  onMount(() => {
    void load();
    timer = setInterval(() => void load(), 3000);
  });
  onDestroy(() => clearInterval(timer));

  async function act(f: () => Promise<OverseerScreen>): Promise<boolean> {
    busy = true;
    failure = '';
    try {
      v = await f();
      return true;
    } catch (e) {
      failure = errorText(e);
      return false;
    } finally {
      busy = false;
    }
  }

  const signer = () => by.trim() || v?.signerName || '';

  async function send() {
    const words = text.trim();
    if (!words) return;
    if (await act(() => teamOverseerApi.say(teamId, words, signer()))) text = '';
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void send();
    }
  }

  const lines = $derived(v ? shownLines(v.items) : []);
  const ds = $derived(v ? splitDirectives(v.directives) : { live: [], gone: [] });
  const running = $derived(v?.lease.state !== 'off');
</script>

<div class="overseer" data-testid="team-overseer">
  <section class="lease" aria-label={t('teamOverseer.lease.label')} data-testid="team-overseer-lease" data-state={v?.lease.state ?? ''}>
    <div class="state">
      <span class="dot {v?.lease.state ?? 'off'}" aria-hidden="true"></span>
      <div>
        <p class="strong">{v ? leaseText(v.lease) : t('teamOverseer.loading')}</p>
        {#if v && switchedText(v.lease)}<p class="muted small">{switchedText(v.lease)}</p>{/if}
      </div>
    </div>
    {#if v?.admin}
      {#if v.machines.length === 0}
        <p class="muted small">{t('teamOverseer.switch.noMachine')}</p>
      {:else}
        <div class="lease-actions">
          {#if !running}
            <label class="pick">
              <span class="muted small">{t('teamOverseer.switch.machine')}</span>
              <select bind:value={machine} disabled={busy} data-testid="team-overseer-machine">
                {#each v.machines as m (m.member)}
                  <option value={m.member}>{m.name}</option>
                {/each}
              </select>
            </label>
            <button
              class="btn primary"
              disabled={busy || !machine || !signer()}
              onclick={() => act(() => teamOverseerApi.switch(teamId, machine, signer()))}
            >
              {t('teamOverseer.switch.on')}
            </button>
          {:else}
            <button class="btn" disabled={busy} onclick={() => act(() => teamOverseerApi.switch(teamId, null, signer()))}>
              {t('teamOverseer.switch.off')}
            </button>
          {/if}
        </div>
      {/if}
    {:else if v}
      <p class="muted small">{t('teamOverseer.switch.adminOnly')}</p>
    {/if}
  </section>

  {#if v?.alarm}
    <div class="alarm" role="alert">
      <p>{t(`teamBreakers.alarm.${v.alarm}`)}</p>
      <button class="btn" disabled={busy} onclick={() => act(() => teamOverseerApi.retry(teamId))}>{t('teamBreakers.alarm.retry')}</button>
    </div>
  {/if}

  <section aria-label={t('teamOverseer.directives.title')} data-testid="team-overseer-directives">
    <h4>{t('teamOverseer.directives.title')}</h4>
    {#if ds.live.length === 0}
      <p class="muted">{t('teamOverseer.directives.none')}</p>
    {:else}
      <ul class="list">
        {#each ds.live as d (d.id)}
          <li class="directive" class:void={!d.authorAdmin} data-testid="team-overseer-directive">
            <p class="strong">{d.summary}</p>
            <p class="quote">« {d.quote} »</p>
            <div class="row">
              <span class="muted small">
                {t('teamOverseer.directives.by', { author: d.author, at: fDateTime(d.at) })}
                {#if !d.authorAdmin}· <span class="warn">{t('teamOverseer.directives.void')}</span>{/if}
              </span>
              {#if d.canWithdraw}
                <button class="btn ghost small" disabled={busy} onclick={() => act(() => teamOverseerApi.withdraw(teamId, d.id, signer()))}>
                  {t('teamOverseer.directives.withdraw')}
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
    {#if ds.gone.length}
      <details>
        <summary class="muted small">{t('teamOverseer.directives.gone', { count: ds.gone.length })}</summary>
        <ul class="list">
          {#each ds.gone as d (d.id)}
            <li class="gone">
              <p>{d.summary}</p>
              <p class="muted small">{t('teamOverseer.directives.withdrawnBy', { by: d.withdrawn?.by ?? '', author: d.author })}</p>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    <p class="muted small">{t('teamOverseer.directives.rule')}</p>
  </section>

  <section class="thread" aria-label={t('teamOverseer.thread.title')}>
    <h4>{t('teamOverseer.thread.title')}</h4>
    {#if lines.length === 0}
      <p class="muted">{t('teamOverseer.thread.empty')}</p>
    {:else}
      <ol class="lines" data-testid="team-overseer-thread">
        {#each lines as i (i.seq)}
          {#if i.kind === 'switch' || i.kind === 'state'}
            <li class="event" data-kind={i.kind}>
              <span class="muted small">{fTime(i.at)} · {eventText(i, v?.machines ?? [])}</span>
            </li>
          {:else}
            <li class="line {i.kind}" class:mine={i.mine} class:revoked={i.revoked} data-kind={i.kind} data-testid="team-overseer-line">
              <p class="who">
                <span class="author">{i.kind === 'say' ? i.by : t('teamOverseer.role.overseerOn', { machine: i.by })}</span>
                <span class="role {i.role}">{roleText(i.role)}</span>
                <span class="muted small">{i.id} · {fTime(i.at)}</span>
                {#if i.revoked}<span class="warn small">{t('teamOverseer.thread.revoked')}</span>{/if}
              </p>
              <p class="text">{i.text}</p>
              {#if i.action}
                <div class="row act" data-testid="team-overseer-action" data-undo={i.action.undo}>
                  <span class="muted small">
                    {i.action.tool}
                    {#if i.action.outcome !== 'done'}· <span class="warn">{t(`teamOverseer.outcome.${i.action.outcome}`)}</span>{/if}
                    {#if i.action.why}· {i.action.why}{/if}
                    {#if undoText(i.action)}· {undoText(i.action)}{/if}
                  </span>
                  {#if i.action.canUndo}
                    <button
                      class="btn ghost small"
                      disabled={busy}
                      onclick={() => act(() => teamOverseerApi.undo(teamId, i.action!.id, signer()))}
                    >
                      {t('teamOverseer.undo.button')}
                    </button>
                  {/if}
                </div>
              {/if}
            </li>
          {/if}
        {/each}
      </ol>
    {/if}
  </section>

  {#if v?.speaks}
    <div class="composer">
      <textarea
        bind:value={text}
        rows="2"
        placeholder={t('teamOverseer.composer.placeholder')}
        aria-label={t('teamOverseer.composer.label')}
        disabled={busy}
        onkeydown={keydown}
        data-testid="team-overseer-input"></textarea>
      <div class="row">
        <label class="signer">
          <span class="muted small">{t('teamOverseer.composer.by')}</span>
          <input bind:value={by} aria-label={t('teamOverseer.composer.by')} />
        </label>
        <button class="btn primary" disabled={busy || !text.trim() || !signer()} onclick={send}>{t('teamOverseer.composer.send')}</button>
      </div>
      <p class="muted small">{v.admin ? t('teamOverseer.composer.hintAdmin') : t('teamOverseer.composer.hintMember')}</p>
    </div>
  {:else if v}
    <p class="muted small" data-testid="team-overseer-reader">{t('teamOverseer.composer.reader')}</p>
  {/if}

  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
  {#if v && v.refused > 0}<p class="muted small">{t('teamOverseer.thread.refused', { count: v.refused })}</p>{/if}

  {#if onback}
    <div class="foot">
      <button class="btn ghost" onclick={onback}>{t('teamOverseer.back')}</button>
    </div>
  {/if}
</div>

<style>
  .overseer {
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-size: 13px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h4 {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 560;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  p {
    margin: 0;
    line-height: 1.5;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
  .strong {
    color: var(--text);
    font-weight: 600;
  }
  .warn {
    color: var(--del);
  }
  .error {
    color: var(--del);
  }
  .lease {
    flex-direction: row;
    flex-wrap: wrap;
    gap: 10px 16px;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .state {
    display: flex;
    gap: 10px;
    align-items: center;
    min-width: 0;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.running {
    background: var(--add);
  }
  .dot.waiting {
    background: var(--warn, var(--accent));
  }
  .lease-actions {
    display: flex;
    gap: 8px;
    align-items: flex-end;
  }
  .pick,
  .signer {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  select,
  input,
  textarea {
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--line-2);
    border-radius: 6px;
    padding: 5px 8px;
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
  }
  .alarm {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 10px 12px;
    border-radius: 8px;
    color: var(--del);
    background: color-mix(in oklch, var(--del) 10%, transparent);
  }
  .list,
  .lines {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--panel);
    box-shadow:
      inset 3px 0 0 var(--accent),
      inset 0 0 0 1px var(--line-2);
  }
  .list li.void {
    box-shadow:
      inset 3px 0 0 var(--del),
      inset 0 0 0 1px var(--line-2);
  }
  .list li.gone {
    opacity: 0.8;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .quote {
    color: var(--soft);
    font-style: italic;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .thread .lines {
    max-height: 340px;
    overflow-y: auto;
  }
  .line {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .line.mine {
    background: color-mix(in oklch, var(--accent) 7%, var(--panel));
  }
  .line.answer,
  .line.action {
    box-shadow:
      inset 3px 0 0 var(--accent),
      inset 0 0 0 1px var(--line-2);
  }
  .line.revoked {
    opacity: 0.6;
  }
  .line.revoked .text {
    text-decoration: line-through;
  }
  .who {
    display: flex;
    gap: 8px;
    align-items: baseline;
    flex-wrap: wrap;
  }
  .author {
    color: var(--text);
    font-weight: 600;
  }
  .role {
    padding: 0 6px;
    border-radius: 999px;
    font-size: 11px;
    color: var(--soft);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .role.admin {
    color: var(--text);
    font-weight: 600;
  }
  .text {
    color: var(--text);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .event {
    padding: 2px 10px;
  }
  .composer {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .foot {
    display: flex;
    justify-content: flex-start;
  }
</style>

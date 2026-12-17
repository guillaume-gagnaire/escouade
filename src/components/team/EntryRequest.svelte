<script lang="ts">
  // A request to enter a team by its code, as an administrator answers it (MT-6, docs/TEAM-MULTI.md § 6.5, design/
  // team-multi `demande`, `b-demande`), in « À toi » and in Membres › « À traiter »: the word they left, how they come,
  // what this computer checked, what stays to the administrator to know. « Faire entrer » is one click; when the team
  // verifies each arrival, the six words they sent are found first among three suites, and another refuses.
  import { t } from '../../lib/i18n';
  import { menu } from '../../lib/menu.svelte';
  import { app } from '../../lib/state.svelte';
  import { firstName, teamEntryApi, type EntryRequestView } from '../../lib/team-entry';
  import { errorText, teams } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';

  let {
    team,
    teamName,
    server,
    request,
    ondone,
  }: {
    team: string;
    teamName: string;
    server: string;
    request: EntryRequestView;
    ondone?: () => void;
  } = $props();

  const NONE = '';
  let busy = $state(false);
  let failure = $state('');
  /** The suite chosen; empty for « Aucune de ces suites »; none chosen yet. */
  let picked = $state<string | null>(null);

  // Another request in the same place: what was chosen for the last one goes.
  $effect(() => {
    void request.id;
    picked = null;
    failure = '';
  });

  const first = $derived(firstName(request.name));
  const role = $derived(t(request.role === 'admin' ? 'team.card.admin' : 'team.card.member'));

  async function act(f: () => Promise<void>) {
    if (busy) return;
    busy = true;
    failure = '';
    try {
      await f();
      ondone?.();
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  const letIn = () =>
    act(async () => {
      const name = request.name;
      const done = await teamEntryApi.admit(team, request.id, request.verify ? picked : null);
      teams.put(done.team);
      if (done.entered) app.toast(t('teamEntry.ask.entered', { name, team: teamName }), 'ok');
      else app.toast(t('teamEntry.ask.wrongWords'), 'error');
    });

  const refuse = (block: boolean) =>
    act(async () => {
      const name = request.name;
      teams.put(await teamEntryApi.refuse(team, request.id, block));
      app.toast(t(block ? 'teamEntry.ask.blocked' : 'teamEntry.ask.refused', { name }), 'ok');
    });

  function more(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu.open = {
      x: r.left,
      y: r.bottom + 4,
      keyboard: e.detail === 0,
      items: [{ label: t('teamEntry.ask.block'), icon: 'unlink', danger: true, onClick: () => void refuse(true) }],
    };
  }
</script>

<div class="entry" data-testid="entry-request" data-request={request.id}>
  {#if request.message}
    <blockquote data-testid="entry-message">{request.message}</blockquote>
  {:else}
    <p class="none">{t('teamEntry.ask.noMessage')}</p>
  {/if}

  <ul class="chips">
    <li>{t('teamEntry.ask.arrival', { role })}</li>
    {#if request.oldCode}
      <li class="warn" data-testid="entry-old">{t('teamEntry.ask.oldCode')}</li>
    {:else}
      <li>{t('teamEntry.ask.byCode')}</li>
    {/if}
    <li>{t(request.known ? 'teamEntry.ask.knownOn' : 'teamEntry.ask.newOn', { server })}</li>
  </ul>

  <p class="line ok"><Icon name="check-c" size={14} /><span>{t('teamEntry.ask.proven')}</span></p>

  {#if request.verify}
    <fieldset data-testid="entry-suites">
      <legend>
        {request.role === 'admin'
          ? t('teamEntry.ask.questionAdmin', { name: first })
          : t('teamEntry.ask.question', { team: teamName, name: first })}
      </legend>
      {#each request.suites as s, i (s)}
        <label class="suite" class:on={picked === s}>
          <input type="radio" name="entry-{request.id}" value={s} checked={picked === s} onchange={() => (picked = s)} disabled={busy} />
          <span class="mono" data-testid="entry-suite-{i}">{s}</span>
        </label>
      {/each}
      <label class="suite" class:on={picked === NONE}>
        <input
          type="radio"
          name="entry-{request.id}"
          value={NONE}
          checked={picked === NONE}
          onchange={() => (picked = NONE)}
          disabled={busy}
        />
        <span>{t('teamEntry.ask.none')}</span>
      </label>
      <p class="hint">{t('teamEntry.ask.suitesHint')}</p>
    </fieldset>
  {:else}
    <p class="line"><Icon name="info" size={14} /><span>{t('teamEntry.ask.doubt', { name: first })}</span></p>
  {/if}

  {#if failure}<p class="error" role="alert">{failure}</p>{/if}

  <div class="acts">
    <span class="split">
      <button class="btn" disabled={busy} onclick={() => refuse(false)} data-gesture="decline">{t('teamEntry.ask.refuse')}</button>
      <button
        class="btn caret"
        disabled={busy}
        aria-haspopup="menu"
        aria-label={t('teamEntry.ask.refuseMenu')}
        onclick={more}
        data-testid="entry-refuse-menu"
      >
        <Icon name="down" size={12} />
      </button>
    </span>
    <button class="btn primary" disabled={busy || (request.verify && picked === null)} onclick={letIn} data-gesture="accept">
      {request.verify && picked === NONE ? t('teamEntry.ask.refuseNone') : t('teamEntry.ask.letIn', { name: first })}
    </button>
  </div>
</div>

<style>
  .entry {
    display: grid;
    gap: 12px;
    min-width: 0;
  }
  p,
  blockquote {
    margin: 0;
  }
  blockquote {
    padding: 12px 14px;
    border-radius: var(--r);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--text);
    font-size: 13.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .none,
  .hint {
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chips li {
    padding: 2px 8px;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .chips .warn {
    color: var(--wait);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .line {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 8px;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .line :global(svg) {
    margin-top: 2px;
    color: var(--muted);
  }
  .line.ok,
  .line.ok :global(svg) {
    color: var(--run);
  }
  fieldset {
    display: grid;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 8px;
    padding: 0;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.45;
    text-wrap: pretty;
  }
  .suite {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 10px;
    align-items: center;
    padding: 9px 12px;
    border-radius: var(--r);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 13px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  .suite:hover {
    background: rgba(var(--fg-rgb), 0.04);
  }
  .suite.on {
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .split {
    display: inline-flex;
    gap: 1px;
  }
  .split .btn:first-child {
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }
  .caret {
    padding-inline: 8px;
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }
  .error {
    color: var(--del);
    font-size: 12.5px;
    line-height: 1.5;
  }
</style>

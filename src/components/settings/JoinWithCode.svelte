<script lang="ts">
  // « Rejoindre avec un code » (MT-6, MT-7, docs/TEAM-MULTI.md § 6.4 and § 12.2, design/team-multi `reconnu`,
  // `rejoindre`): one field, the team code or the link an administrator gave. An invitation link
  // (`escouade://team/join/…`) goes on to « Rejoindre une équipe » on it. A team code opens the team's card: its name,
  // its administrators, its six words; then the name and the word for them, and « Demander à entrer ». The link says
  // which team it is, and the core refuses another; a code typed does not: its six words are compared first (ESC-910).
  // The server is asked nothing before « Continuer », and it never sees the code, the name nor the word.
  import { onDestroy, untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { openServers } from '../../lib/servers.svelte';
  import { app } from '../../lib/state.svelte';
  import { teamEntryApi, type CodeCardView } from '../../lib/team-entry';
  import { readJoin } from '../../lib/team-servers';
  import { initials } from '../../lib/team-window';
  import { errorText, teams } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';

  let { server = '', code = '', autofocus = false }: { server?: string; code?: string; autofocus?: boolean } = $props();

  /** Closed while the server answers: the settings stay closed. */
  let closed = false;
  onDestroy(() => (closed = true));

  let typed = $state(untrack(() => code));
  let said = $state('');
  let field = $state<HTMLInputElement>();
  let busy = $state(false);
  /** The team the code opened, and what opened it. */
  let card = $state<CodeCardView | null>(null);
  let from = $state({ server: '', code: '' });
  let name = $state(app.settings?.userName?.trim() ?? '');
  let word = $state('');
  let failure = $state('');
  /** The six words compared with an administrator's: asked of a code typed. */
  let compared = $state(false);

  $effect(() => {
    if (untrack(() => autofocus)) field?.focus();
  });

  async function go() {
    const read = readJoin(typed);
    switch (read.kind) {
      case 'empty':
        said = t('servers.join.empty');
        return;
      case 'bad':
        said = t('servers.join.notLink');
        return;
      case 'oldLink':
        said = t('servers.join.oldLink');
        return;
      case 'link':
        said = '';
        app.modal = { kind: 'team', step: 'join', link: read.link };
        return;
      case 'code': {
        const on = read.server ?? server;
        if (!on) {
          said = t('servers.join.needServer');
          return;
        }
        said = '';
        failure = '';
        compared = false;
        busy = true;
        try {
          from = { server: on, code: read.code };
          card = await teamEntryApi.card(on, read.code);
        } catch (e) {
          said = errorText(e);
        } finally {
          busy = false;
        }
      }
    }
  }

  function change() {
    card = null;
    failure = '';
    queueMicrotask(() => field?.focus());
  }

  /** The team entered on this computer, or whose request waits there already. */
  function see() {
    if (!card) return;
    const there = teams.byId(card.team);
    if (there?.joined) app.modal = { kind: 'team', step: 'home', teamId: card.team };
    else openServers('join', card.server, { team: card.team });
  }

  async function ask() {
    if (!card || busy || (card.compare && !compared)) return;
    if (!name.trim()) {
      failure = t('teamEntry.card.needName');
      return;
    }
    busy = true;
    failure = '';
    try {
      const team = await teamEntryApi.ask(from.server, from.code, name.trim(), word.trim(), card.compare ? card.words : null);
      await teams.load();
      if (!closed) openServers('join', team.server, { team: team.id });
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="join" onsubmit={(e) => (e.preventDefault(), card ? ask() : go())} data-testid="join-code">
  <div class="line">
    <input
      bind:this={field}
      class="field mono"
      class:bad={!!said}
      bind:value={typed}
      oninput={() => (said = '')}
      readonly={!!card}
      aria-label={t('servers.join.label')}
      placeholder={t('servers.join.placeholder')}
      spellcheck="false"
      autocomplete="off"
      data-testid="join-code-field"
    />
    {#if card}
      <button type="button" class="btn" disabled={busy} onclick={change} data-testid="join-change">{t('teamEntry.card.change')}</button>
    {/if}
  </div>
  {#if !card}
    <div>
      <button type="submit" class="btn primary" disabled={busy} data-testid="add-server-join">
        {busy ? t('teamEntry.card.reading') : t('servers.join.go')}
      </button>
    </div>
    {#if said}<p class="said" role="alert" data-testid="join-code-said">{said}</p>{/if}
  {:else}
    <section class="card" aria-labelledby="join-card-name" data-testid="join-card">
      <header>
        <span class="plaque" aria-hidden="true">{initials(card.name, 1)}</span>
        <div class="tx">
          <b id="join-card-name">{card.name}</b>
          <span>
            {t('teamEntry.card.on', { server: card.server })}{card.admins.length
              ? ` · ${t('teamEntry.card.admins', { names: card.admins.join(', ') })}`
              : ''}
          </span>
        </div>
      </header>
      {#if !card.compare}<p class="good"><Icon name="check-c" size={15} />{t('teamEntry.card.opened')}</p>{/if}
      <div class="six">
        <span class="lbl" id="join-card-words">{t(card.compare ? 'teamEntry.card.wordsToCompare' : 'teamEntry.card.words')}</span>
        <ol class="mono" aria-labelledby="join-card-words" data-testid="join-card-words">
          {#each card.words as w, i (i)}<li>{w}</li>{/each}
        </ol>
      </div>
      {#if card.compare && !card.here}
        <div class="compare" data-testid="join-compare">
          <p>{t('teamEntry.card.compare')}</p>
          <label>
            <input type="checkbox" bind:checked={compared} data-testid="join-compared" />
            <span>{t('teamEntry.card.compared')}</span>
          </label>
        </div>
      {/if}
    </section>
    {#if card.here}
      <p class="note">{teams.byId(card.team)?.joined ? t('teamEntry.card.inTeam', { team: card.name }) : t('teamEntry.wait.row')}</p>
      <div>
        <button type="button" class="btn primary" onclick={see} data-testid="join-see">
          {teams.byId(card.team)?.joined ? t('teamEntry.card.open') : t('servers.teams.seeRequest')}
        </button>
      </div>
    {:else}
      <label class="ask">
        <span>{t('teamEntry.card.name')}</span>
        <input class="field" bind:value={name} maxlength="80" autocomplete="name" data-testid="join-name" />
      </label>
      <label class="ask">
        <span>{t('teamEntry.card.message')}</span>
        <textarea
          class="field"
          rows="3"
          bind:value={word}
          maxlength="500"
          placeholder={t('teamEntry.card.messagePlaceholder')}
          data-testid="join-message"></textarea>
      </label>
      {#if failure}<p class="error" role="alert" data-testid="join-failure">{failure}</p>{/if}
      <footer>
        <span><Icon name="lock" size={12} />{t('teamEntry.card.readers')}</span>
        <button type="submit" class="btn primary" disabled={busy || (card.compare && !compared)} data-testid="join-ask">
          {busy ? t('teamEntry.card.asking') : t('teamEntry.card.ask')}
        </button>
      </footer>
    {/if}
  {/if}
</form>

<style>
  .join {
    display: grid;
    gap: 12px;
    max-width: 640px;
  }
  .line {
    display: flex;
    gap: 8px;
  }
  .field {
    width: 100%;
    height: var(--control-h);
    padding: 0 12px;
    font-size: 13.5px;
  }
  textarea.field {
    height: auto;
    padding: 9px 12px;
    font: inherit;
    font-size: 13.5px;
    line-height: 1.5;
    resize: vertical;
  }
  .field.bad {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 45%, transparent);
  }
  .field[readonly] {
    color: var(--soft);
  }
  .said,
  .note,
  .error {
    max-width: 62ch;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .error {
    color: var(--del);
  }
  .card {
    display: grid;
    gap: 12px;
    padding: 14px 16px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .card header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 12px;
    align-items: center;
  }
  .plaque {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 9px;
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--text);
    font-size: 14px;
    font-weight: 700;
  }
  .tx {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .tx b {
    font-size: 14.5px;
    font-weight: 640;
    overflow-wrap: anywhere;
  }
  .tx span {
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .good {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    color: var(--run);
    font-size: 13px;
  }
  .good :global(svg) {
    flex: none;
  }
  .six {
    display: grid;
    gap: 6px;
  }
  .lbl {
    color: var(--muted);
    font-size: 12.5px;
  }
  ol {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: 3px 9px;
    border-radius: 6px;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12.5px;
  }
  .compare {
    display: grid;
    gap: 8px;
    font-size: 13px;
    line-height: 1.5;
  }
  .compare p {
    max-width: 62ch;
    margin: 0;
    color: var(--soft);
    text-wrap: pretty;
  }
  .compare label {
    display: flex;
    gap: 8px;
    align-items: center;
    width: fit-content;
    color: var(--text);
  }
  .ask {
    display: grid;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 560;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 16px;
    align-items: center;
    justify-content: space-between;
  }
  footer span {
    display: flex;
    gap: 7px;
    align-items: center;
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.45;
  }
  footer span :global(svg) {
    flex: none;
  }
</style>

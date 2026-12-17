<script lang="ts">
  // « Récupérer une équipe » (TS-3, §3.5, C7-B): when no administrator has a device left, the operator of the server
  // grants the recovery asked here (MT-10, RecoverAsk), then the 24 words and the team's six words, both from the rescue
  // sheet, show the state of the team they open, its date and its members (ESC-908, TeamFound): nothing is written before
  // it is confirmed, without those taken out; giving up keeps the request. The team comes back on this device, an
  // administrator, and gets a new recovery key, shown once. The
  // six words come from the sheet, never from the server (SR2-09); a sheet without them is told as too old. A token
  // given by the console of the host (`escouade-team-server recovery-token`) is still taken.
  import { t } from '../../lib/i18n';
  import { serverManageApi, shortId, type RecoveryPending } from '../../lib/team-server-manage';
  import { SIX, wordCount, wordsTyped } from '../../lib/team-words';
  import { tip } from '../../lib/tip';
  import { errorText, teamsApi, type Created, type FoundTeam, type RecoverChoice } from '../../lib/teams.svelte';
  import RecoverAsk from './RecoverAsk.svelte';
  import TeamFound from './TeamFound.svelte';

  let {
    onmade,
    onback,
    server: given = '',
    team = '',
    name: called = '',
  }: {
    onmade: (c: Created) => void;
    onback: () => void;
    server?: string;
    /** The team to recover and its name here, from its alert. */
    team?: string;
    name?: string;
  } = $props();

  /** The team server it opens under (Réglages › Serveurs, MT-7), else typed here. */
  // svelte-ignore state_referenced_locally
  let server = $state(given);
  /** Asked of the operator, granted and its words to type, or by a token one has already. */
  let way = $state<'ask' | 'words' | 'token'>('ask');
  let granted = $state<RecoveryPending | null>(null);
  let token = $state('');
  let words = $state('');
  let teamWords = $state('');
  let noTeamWords = $state(false);
  // svelte-ignore state_referenced_locally
  let name = $state(called);
  /** The state the words opened, shown before anything is written. */
  let found = $state<FoundTeam | null>(null);
  let givenUp = $state(false);
  let busy = $state(false);
  let failure = $state('');

  const count = $derived(wordCount(words));
  const teamCount = $derived(wordCount(teamWords));

  const look = () =>
    way === 'words' && granted
      ? serverManageApi.recoverLookAsked(granted.id, wordsTyped(words), wordsTyped(teamWords))
      : teamsApi.recoverLook(server, token, wordsTyped(words), wordsTyped(teamWords));
  const recover = (choice: RecoverChoice) =>
    way === 'words' && granted
      ? serverManageApi.recoverAsked(granted.id, wordsTyped(words), wordsTyped(teamWords), name, choice)
      : teamsApi.recover(server, token, wordsTyped(words), wordsTyped(teamWords), name, choice);

  async function see() {
    busy = true;
    failure = '';
    givenUp = false;
    try {
      found = await look();
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function go(state: string, members: string[], devices: string[]) {
    busy = true;
    failure = '';
    try {
      const made = await recover({ state, members, devices });
      words = '';
      teamWords = '';
      onmade(made);
    } catch (e) {
      failure = errorText(e);
      // What the server shows now, under the refusal: the next try is made on it.
      found = await look().catch(() => found);
    } finally {
      busy = false;
    }
  }

  /** Given up before anything was written: the request (or the token) serves again. */
  function cancel() {
    found = null;
    words = '';
    teamWords = '';
    failure = '';
    givenUp = true;
    if (way === 'words') way = 'ask';
  }
</script>

{#if givenUp && !found}<p class="hint" role="status">{t('team.found.givenUp')}</p>{/if}
{#if found}
  {@const shown = found}
  <TeamFound found={shown} {busy} {failure} oncancel={cancel} onrecover={(members, devices) => void go(shown.state, members, devices)} />
{:else if way === 'ask'}
  <RecoverAsk
    bind:server
    {team}
    ongranted={(r) => {
      granted = r;
      way = 'words';
    }}
  />
  <div class="foot">
    <button type="button" class="btn ghost" onclick={onback}>{t('team.common.back')}</button>
    <button type="button" class="btn ghost" onclick={() => (way = 'token')} data-testid="recover-have-token">
      {t('teamServer.recover.haveToken')}
    </button>
  </div>
{:else}
  <p class="lead">{t('team.recover.lead')}</p>
  <form class="form" onsubmit={(e) => (e.preventDefault(), void see())}>
    {#if way === 'words' && granted}
      <p class="hint" use:tip={granted.team}>
        {t('teamServer.recover.granted')} · <span class="mono">{shortId(granted.team)}</span> · {granted.server}
      </p>
    {:else}
      <label class="row">
        <span class="lbl">{t('team.recover.server')}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="field mono"
          bind:value={server}
          autofocus
          autocomplete="off"
          spellcheck="false"
          placeholder={t('team.create.serverPlaceholder')}
        />
      </label>
      <label class="row">
        <span class="lbl">{t('team.recover.token')}</span>
        <input class="field mono" type="password" bind:value={token} autocomplete="off" spellcheck="false" />
        <span class="hint">{t('team.recover.tokenHint')}</span>
      </label>
    {/if}
    <label class="row">
      <span class="lbl">{t('team.recover.words')} · {count}/24</span>
      <textarea
        class="field mono"
        rows="4"
        bind:value={words}
        autocomplete="off"
        spellcheck="false"
        placeholder={t('team.recover.wordsPlaceholder')}></textarea>
    </label>
    <label class="row">
      <span class="lbl">{t('team.recover.team')} · {teamCount}/{SIX}</span>
      <input
        class="field mono"
        bind:value={teamWords}
        disabled={noTeamWords}
        autocomplete="off"
        spellcheck="false"
        placeholder={t('team.recover.teamPlaceholder')}
      />
      <span class="hint">{t('team.recover.teamHint')}</span>
    </label>
    <label class="check"><input type="checkbox" bind:checked={noTeamWords} /><span>{t('team.recover.noTeamWords')}</span></label>
    {#if noTeamWords}<p class="old" role="note">{t('team.recover.oldSheet')}</p>{/if}
    <label class="row">
      <span class="lbl">{t('team.recover.name')}</span>
      <input class="field" bind:value={name} maxlength="80" />
    </label>
    {#if failure}<p class="error" role="alert">{failure}</p>{/if}
    <div class="foot">
      <button type="button" class="btn ghost" onclick={() => (way = 'ask')}>{t('team.common.back')}</button>
      <button
        type="submit"
        class="btn primary"
        disabled={busy || (way === 'token' && (!server.trim() || !token.trim())) || count !== 24 || noTeamWords || teamCount !== SIX}
      >
        {busy ? t('team.found.looking') : t('team.found.look')}
      </button>
    </div>
  </form>
{/if}

<style>
  .lead,
  .hint,
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .hint {
    color: var(--dim);
    font-size: 12px;
  }
  .error {
    color: var(--del);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--soft);
    font-size: 13px;
  }
  .old {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 13px;
    line-height: 1.5;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .lbl {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  textarea {
    resize: vertical;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>

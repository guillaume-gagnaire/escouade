<script lang="ts">
  // The requests to enter by the team code, at « À traiter » of Membres (MT-6): each as « À toi » shows it, and « Refuser
  // toutes celles de l'ancien code » once the code was replaced with requests still waiting.
  import { fSince } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { teamEntryApi } from '../../lib/team-entry';
  import { errorText, teams, type TeamView } from '../../lib/teams.svelte';
  import EntryRequest from './EntryRequest.svelte';

  let { team }: { team: TeamView } = $props();

  const requests = $derived(team.requests ?? []);
  const old = $derived(requests.filter((r) => r.oldCode).length);
  let busy = $state(false);
  let failure = $state('');

  async function refuseOld() {
    busy = true;
    failure = '';
    try {
      teams.put(await teamEntryApi.refuseOld(team.id));
      app.toast(t('teamEntry.ask.oldRefused'), 'ok');
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if requests.length}
  <section class="entries" aria-label={t('teamWindow.members.todo')} data-testid="team-entries">
    <header>
      <h4>{t('teamWindow.members.todo')}</h4>
      {#if old}
        <button class="btn" disabled={busy} onclick={refuseOld} data-testid="entries-refuse-old">{t('teamEntry.ask.refuseOld')}</button>
      {/if}
    </header>
    {#if failure}<p class="error" role="alert">{failure}</p>{/if}
    <ul>
      {#each requests as r (r.id)}
        <li>
          <div class="who">
            <b>{t('teamEntry.ask.titlePlain', { name: r.name })}</b>
            <span>{fSince(r.at * 1000, app.now)}</span>
          </div>
          <EntryRequest team={team.id} teamName={team.name} server={team.server} request={r} />
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .entries header {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  h4 {
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  ul {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    gap: 12px;
    padding: 14px 16px;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    align-items: baseline;
  }
  .who b {
    font-size: 14px;
    font-weight: 620;
    overflow-wrap: anywhere;
  }
  .who span {
    color: var(--muted);
    font-size: 12px;
  }
  .error {
    margin: 0 0 8px;
    color: var(--del);
    font-size: 12.5px;
  }
</style>

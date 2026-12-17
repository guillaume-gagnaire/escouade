<script lang="ts">
  // Réglages › Serveurs › a team server › « Gérer le serveur » (MT-10, docs/TEAM-MULTI.md § 12.1, § 13, design/team-multi
  // `gerer`): everything its owner and its operators did at its console. The server decides who may (403 to any other
  // account); this page reads itself again every few seconds for what is asked meanwhile.
  import { onMount } from 'svelte';
  import { t } from '../../../lib/i18n';
  import { serverManageApi, type ServerManageView } from '../../../lib/team-server-manage';
  import { errorText } from '../../../lib/teams.svelte';
  import ServerAsks from './ServerAsks.svelte';
  import ServerCare from './ServerCare.svelte';
  import ServerPolicy from './ServerPolicy.svelte';
  import ServerRoles from './ServerRoles.svelte';
  import ServerTeams from './ServerTeams.svelte';

  let { server }: { server: string } = $props();

  const EVERY_MS = 5000;
  let view = $state<ServerManageView | null>(null);
  let failure = $state('');
  /** The gestures and the readings so far: a reading asked before a gesture never puts back what it changed. */
  let round = 0;

  function put(v: ServerManageView) {
    round++;
    view = v;
    failure = '';
  }
  async function read() {
    const mine = ++round;
    try {
      const v = await serverManageApi.get(server);
      if (mine === round) put(v);
    } catch (e) {
      if (mine === round) failure = errorText(e);
    }
  }
  onMount(() => {
    void read();
    const timer = setInterval(() => void read(), EVERY_MS);
    return () => clearInterval(timer);
  });
</script>

<div data-testid="server-manage" data-server={server}>
  {#if failure}<p class="failure" role="alert">{failure}</p>{/if}
  {#if view}
    <p class="role" data-testid="server-role" data-role={view.role}>
      {t(view.role === 'owner' ? 'teamServer.owner' : 'teamServer.operator')}
    </p>
    <ServerPolicy {view} onview={put} />
    {#if view.recoveries.length || view.entries.length}
      <ServerAsks server={view.server} recoveries={view.recoveries} entries={view.entries} onsettled={read} />
    {/if}
    <ServerTeams {view} onview={put} />
    <ServerRoles {view} onview={put} />
    <ServerCare {view} onread={read} />
  {:else if !failure}
    <p class="role" role="status">{t('teamServer.loading')}</p>
  {/if}
</div>

<style>
  .failure,
  .role {
    max-width: 64ch;
    margin: 0 0 4px;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .failure {
    color: var(--del);
  }
  .role {
    color: var(--muted);
  }
</style>

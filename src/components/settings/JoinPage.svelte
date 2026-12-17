<script lang="ts">
  // The page « Rejoindre avec un code » of Réglages › Serveurs: the code, then the request this computer sent (MT-6).
  import { onDestroy, onMount } from 'svelte';
  import { joining, openServers } from '../../lib/servers.svelte';
  import { currentId, HERE } from '../../lib/spaces.svelte';
  import { app } from '../../lib/state.svelte';
  import { teamEntryApi } from '../../lib/team-entry';
  import { teams, type TeamView } from '../../lib/teams.svelte';
  import EntryWaiting from '../team/EntryWaiting.svelte';
  import JoinWithCode from './JoinWithCode.svelte';

  /** On a space, the store holds the space's teams: this computer's are read from its own core. */
  const here = currentId() === HERE;
  let mine = $state<TeamView[]>([]);
  const EVERY_MS = 3000;

  async function read() {
    try {
      mine = (await teamEntryApi.mine()) ?? [];
    } catch {
      // Read again at the next turn.
    }
  }

  onMount(() => {
    if (here) return;
    void read();
    const timer = setInterval(() => void read(), EVERY_MS);
    return () => clearInterval(timer);
  });

  const team = $derived(joining.team ? (here ? teams.list : mine).find((x) => x.id === joining.team) : undefined);

  // Closed while the server answers: the settings stay closed.
  let closed = false;
  onDestroy(() => (closed = true));

  async function over() {
    if (here) await teams.load();
    if (!closed) openServers();
  }
</script>

<div class="joinpage" data-testid="join-page">
  {#if team}
    <EntryWaiting {team} onover={over} onopen={() => (app.modal = { kind: 'team', step: 'home', teamId: team.id })} />
  {:else if !joining.team}
    <JoinWithCode server={joining.server} code={joining.code} autofocus />
  {/if}
</div>

<style>
  .joinpage {
    display: grid;
    gap: 14px;
  }
</style>

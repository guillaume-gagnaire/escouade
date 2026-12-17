<script lang="ts">
  // « Créer une équipe » in Réglages › Serveurs, under its server (MT-4, docs/TEAM-MULTI.md § 6.2, design/team-multi
  // `creer`), in three steps: its name (the team is made then, by this account, with no token: the server decides whether
  // it may), its recovery key (the 24 words shown once, three typed back), then the team code to give or a person to
  // invite. The title and the crumb are the head of the settings (`creating`).
  import { app } from '../../lib/state.svelte';
  import { creating, openServers } from '../../lib/servers.svelte';
  import { teams, type Created } from '../../lib/teams.svelte';
  import RecoveryWords from '../team/RecoveryWords.svelte';
  import TeamCreate from '../team/TeamCreate.svelte';
  import TeamCreated from '../team/TeamCreated.svelte';

  let { server }: { server: string } = $props();

  let made = $state<Created | null>(null);
  const team = $derived(made ? (teams.byId(made.team.id) ?? made.team) : null);

  function took(c: Created) {
    teams.put(c.team);
    made = c;
    creating.name = c.team.name;
    creating.step = 'words';
  }
</script>

<div class="page" data-testid="create-team" data-step={creating.step}>
  {#if !made || !team}
    <TeamCreate {server} onmade={took} oncancel={() => openServers()} />
  {:else if creating.step === 'words'}
    <RecoveryWords
      teamId={team.id}
      words={made.words}
      fingerprint={team.fingerprint}
      ondone={() => {
        // Noted: let go.
        if (made) made = { ...made, words: [] };
        creating.step = 'code';
      }}
    />
  {:else}
    <TeamCreated {team} oninvite={() => (app.modal = { kind: 'team', step: 'invite', teamId: team.id })} ondone={() => openServers()} />
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
</style>

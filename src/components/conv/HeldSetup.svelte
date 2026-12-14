<script lang="ts">
  import { t } from '../../lib/i18n';
  import { api } from '../../lib/ipc';
  import { app } from '../../lib/state.svelte';
  import type { Agent } from '../../lib/types';

  // An agent on a fork's PR: the project's setup would run a stranger's code, so it waits for this click.
  let { agent }: { agent: Agent } = $props();

  const stranger = $derived(agent.worktree?.stranger);
  const steps = $derived(app.projects.find((p) => p.id === agent.projectId)?.worktreeSetup ?? []);
  const atWork = $derived(agent.status === 'running' || agent.status === 'waiting');
</script>

{#if stranger && !stranger.setup && steps.length}
  <div class="held">
    <button class="btn small" disabled={atWork} onclick={() => app.run(api.runHeldSetup(agent.id))}>
      {t('conv.setup.held', { author: stranger.author || t('conv.setup.heldFork') })}
    </button>
  </div>
{/if}

<style>
  .held {
    display: flex;
  }
</style>

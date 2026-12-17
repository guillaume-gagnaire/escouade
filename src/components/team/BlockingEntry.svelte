<script lang="ts">
  // « Demander à l'opérateur de la retirer » (MT-10, docs/TEAM-MULTI.md § 13, `drop-entry`): an administrator's device
  // that sees the entry blocking a stream (the alarm of a journal, a null commit not declared) asks whoever runs the
  // server to remove it. The request reaches their « À toi »; here it says it was sent until they answer.
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { serverManageApi } from '../../lib/team-server-manage';
  import { errorText, teams } from '../../lib/teams.svelte';

  let { teamId, project, seq, asked }: { teamId: string; project: string | null; seq: number; asked: boolean } = $props();

  let busy = $state(false);
  const where = $derived(
    project === null ? t('teamServer.drop.team') : (app.projects.find((p) => p.teamProject === project)?.name ?? project.slice(0, 8)),
  );

  async function ask() {
    busy = true;
    try {
      teams.put(await serverManageApi.askDrop(teamId, project, seq));
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }
</script>

<div class="blocking" data-testid="blocking-entry" data-seq={seq}>
  <b>{t('teamServer.drop.item', { project: where, seq })}</b>
  <span>{t('teamServer.drop.lead')}</span>
  {#if asked}
    <span class="asked" role="status" data-testid="drop-asked">{t('teamServer.drop.asked')}</span>
  {:else}
    <button class="btn" disabled={busy} onclick={() => void ask()} data-testid="drop-ask">{t('teamServer.drop.ask')}</button>
  {/if}
</div>

<style>
  .blocking {
    display: grid;
    justify-items: start;
    gap: 4px;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .blocking b {
    color: var(--text);
    font-weight: 600;
  }
  .asked {
    color: var(--muted);
  }
  .btn {
    margin-top: 4px;
  }
</style>

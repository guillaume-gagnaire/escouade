<script lang="ts">
  // « Administration » of the team's window (TU-5), for the administrators alone: the costs of the team (TS-16), its
  // log (the audit, AU-5) and its circuit breaker (TS-15), gathered here instead of living in pages of their own; then a
  // new recovery key.
  import { t } from '../../lib/i18n';
  import type { AdminPart } from '../../lib/team-window';
  import { errorText, teamsApi, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import TeamAudit from './TeamAudit.svelte';
  import TeamBreakers from './TeamBreakers.svelte';
  import TeamCosts from './TeamCosts.svelte';

  let {
    team,
    part = 'costs',
    onpart,
    onwords,
  }: { team: TeamView; part?: AdminPart; onpart: (p: AdminPart) => void; onwords: (words: string[]) => void } = $props();

  const parts: AdminPart[] = ['costs', 'audit', 'breakers'];
  let busy = $state(false);
  let failure = $state('');

  async function newRecovery() {
    busy = true;
    failure = '';
    try {
      onwords(await teamsApi.newRecovery(team.id));
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="page" data-testid="team-admin">
  <header class="head">
    <div class="tx">
      <h3>{t('teamWindow.admin.title')}</h3>
      <p class="lead">{t('teamWindow.admin.lead')}</p>
    </div>
    <div class="segmented" role="group" aria-label={t('teamWindow.admin.parts')}>
      {#each parts as p (p)}
        <button aria-pressed={part === p} onclick={() => onpart(p)}>{t(`teamWindow.admin.${p}`)}</button>
      {/each}
    </div>
  </header>

  {#key part}
    {#if part === 'costs'}
      <TeamCosts teamId={team.id} />
    {:else if part === 'audit'}
      <TeamAudit teamId={team.id} />
    {:else}
      <TeamBreakers teamId={team.id} />
    {/if}
  {/key}

  <section class="recovery" aria-label={t('teamWindow.admin.recovery')}>
    <div class="tx">
      <span class="ti"><Icon name="lock" size={13} />{t('teamWindow.admin.recovery')}</span>
      <span class="de">{t('teamWindow.admin.recoveryHint')}</span>
      <span class="de" data-testid="admin-team-id">{t('teamServer.sheet.id')} : <code class="mono">{team.id}</code></span>
    </div>
    <button class="btn" disabled={busy} onclick={newRecovery}>{t('team.card.newRecovery')}</button>
  </section>
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 12px 16px;
    padding-bottom: 14px;
    border-bottom: 1px solid var(--line);
  }
  .head .tx {
    flex: 1;
    min-width: 0;
  }
  h3 {
    margin: 0 0 4px;
    color: var(--text);
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }
  .lead,
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .error {
    color: var(--del);
  }
  .recovery {
    display: flex;
    align-items: center;
    gap: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .recovery .tx {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
  }
  .ti {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
  }
  .de {
    color: var(--muted);
    font-size: 12.5px;
  }
</style>

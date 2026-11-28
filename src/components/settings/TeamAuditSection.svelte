<script lang="ts">
  import { fDateTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import type catalog from '../../lib/i18n/fr/teamAudit';
  import { partsOf, teamAuditApi, type TeamAuditView } from '../../lib/team-audit';
  import type { Project } from '../../lib/types';
  import Group from './Group.svelte';

  // « Ce que l'audit de l'équipe reçoit de ce poste » (AU-4, docs/TEAM-AUDIT.md §3.3 and §6.2), beside what the costs
  // show: on a project of a team, the sorts of facts this device says to the team's audit and the last that went, exactly
  // as they went (nothing more). Nothing of it while the audit is off. Read again every few seconds while shown.
  let { project }: { project: Project } = $props();

  const EVERY_MS = 3000;
  let view = $state<TeamAuditView | null>(null);
  let error = $state<string | null>(null);

  async function load(team: string) {
    try {
      const got = await teamAuditApi.get(team);
      if (team !== project.team) return;
      view = got;
      error = null;
    } catch (e) {
      if (team !== project.team) return;
      error = String(e);
    }
  }

  $effect(() => {
    const team = project.team;
    if (!team) return;
    view = null;
    void load(team);
    const timer = setInterval(() => void load(team), EVERY_MS);
    return () => clearInterval(timer);
  });

  /** The events the catalogs name: every one a station says. */
  type Kind = keyof (typeof catalog)['event'];
  const label = (event: string) => t(`teamAudit.event.${event as Kind}`);
</script>

<Group title={t('teamAudit.title')} anchor="audit" data-testid="team-audit">
  {#if error}
    <p class="note" role="alert">{t('teamAudit.failed', { error })}</p>
  {:else if !view}
    <p class="note">{t('teamAudit.loading')}</p>
  {:else if !view.on}
    <p class="note" data-testid="team-audit-off">{t('teamAudit.off')}</p>
  {:else}
    <p class="note lead">{t('teamAudit.lead')}</p>
    <h4 class="sub">{t('teamAudit.kinds')}</h4>
    <ul class="kinds" aria-label={t('teamAudit.kinds')}>
      {#each view.kinds as k (k)}
        <li><span class="kind">{label(k)}</span> <code>{k}</code></li>
      {/each}
    </ul>
    <h4 class="sub">{t('teamAudit.last')}</h4>
    {#if view.pending}
      <p class="note" data-testid="team-audit-pending">{t('teamAudit.pending', { n: view.pending })}</p>
    {/if}
    {#if view.sent.length}
      <ol class="sent" aria-label={t('teamAudit.last')}>
        {#each view.sent as f, i (i)}
          <li class="fact">
            <span class="what">{label(f.event)}</span>
            <time class="when" datetime={new Date(f.at).toISOString()}>{fDateTime(f.at)}</time>
            <code class="parts">{f.event}{partsOf(f) ? ` · ${partsOf(f)}` : ''}</code>
          </li>
        {/each}
      </ol>
    {:else}
      <p class="note">{t('teamAudit.none')}</p>
    {/if}
  {/if}
</Group>

<style>
  .note {
    max-width: 72ch;
    margin: 4px 0 8px;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--muted);
  }
  .sub {
    margin: 12px 0 6px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .kinds li {
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: 12px;
    color: var(--text);
  }
  .kinds code {
    font-size: 11px;
    color: var(--muted);
  }
  .sent {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .fact {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px 12px;
    padding: 6px 0;
    border-top: 1px solid var(--line);
    font-size: 12.5px;
  }
  .what {
    color: var(--text);
  }
  .when {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .parts {
    grid-column: 1 / -1;
    overflow-wrap: anywhere;
    font-size: 11.5px;
    color: var(--muted);
  }
</style>

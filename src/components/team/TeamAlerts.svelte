<script lang="ts">
  // What the team says of itself at the head of « Membres » (TS-3, SR2-01, SR2-02, SR2-08, SR2-09): the escrow key
  // (always shown), the snapshots put aside, the null commits and the entries removed (to an administrator), the
  // invitations refused, and the advice (a second administrator, the keys in a file, a recovery key to make again).
  import { t } from '../../lib/i18n';
  import { fDateTime } from '../../lib/format';
  import {
    errorText,
    teams,
    teamsApi,
    type DropAlertView,
    type NullAlertView,
    type RefusalView,
    type SnapshotAlertView,
    type TeamView,
  } from '../../lib/teams.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import BlockingEntry from './BlockingEntry.svelte';
  import RecoveryStale from './RecoveryStale.svelte';

  let {
    team,
    onwords,
    stale = true,
  }: {
    team: TeamView;
    onwords: (words: string[]) => void;
    /** The recovery key to make again is said here, unless the page says it elsewhere. */
    stale?: boolean;
  } = $props();

  let busy = $state(false);
  let failure = $state('');

  async function act(f: () => Promise<TeamView>) {
    busy = true;
    failure = '';
    try {
      teams.put(await f());
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  const removeSnapshot = (a: SnapshotAlertView) => act(() => teamsApi.removeSnapshot(team.id, a.project, a.upto));
  const dismissSnapshot = (a: SnapshotAlertView) => act(() => teamsApi.dismissSnapshot(team.id, a.project, a.upto));

  /** A snapshot's project by its name on this machine (its Kanban of the team), else the start of its id. */
  const projectName = (a: SnapshotAlertView) => app.projects.find((p) => p.teamProject === a.project)?.name ?? a.project.slice(0, 8);

  const roleOf = (r: 'admin' | 'member') => (r === 'admin' ? t('team.card.admin') : t('team.card.member'));

  function postedBy(a: SnapshotAlertView): string {
    const date = fDateTime(a.postedAt * 1000);
    if (a.postedByMe) return t('team.snapshots.postedByMe', { date });
    const device = a.postedBy.slice(0, 8);
    if (!a.postedByRole) return t('team.snapshots.postedBy', { date, device });
    return t('team.snapshots.postedByRole', { date, device, role: roleOf(a.postedByRole) });
  }

  /** A stream an entry was removed from (SR2-02): the team's, a Kanban of the team by its name, a stream of the team
   * by its own name (`escouade/project`…), else the start of its id. */
  function dropWhere(a: DropAlertView): string {
    if (a.project === null) return t('team.drops.team', { seq: a.seq });
    const name = app.projects.find((p) => p.teamProject === a.project)?.name;
    const bytes = a.project.match(/../g)?.map((h) => parseInt(h, 16)) ?? [];
    const own = bytes.every((b) => b >= 0x20 && b < 0x7f) ? String.fromCharCode(...bytes) : null;
    return t('team.drops.item', { project: name ?? own ?? a.project.slice(0, 8), seq: a.seq });
  }

  /** Where a null commit was (SR2-02): the team's group, or a project's own group by its name. */
  function nullWhere(a: NullAlertView): string {
    if (a.project === null) return t('team.nulls.team', { epoch: a.epoch });
    const name = app.projects.find((p) => p.teamProject === a.project)?.name;
    return t('team.nulls.item', { project: name ?? a.project.slice(0, 8), epoch: a.epoch });
  }

  function writtenBy(a: DropAlertView | NullAlertView): string {
    const date = fDateTime(a.writtenAt * 1000);
    if (a.writtenByMe) return t('team.drops.writtenByMe', { date });
    const device = a.writtenBy.slice(0, 8);
    if (!a.writtenByRole) return t('team.drops.writtenBy', { date, device });
    return t('team.drops.writtenByRole', { date, device, role: roleOf(a.writtenByRole) });
  }

  function refusalBy(r: RefusalView): string {
    if (r.byMe) return t('team.admit.byMe');
    return r.byRole === 'admin' ? t('team.admit.byAdmin') : t('team.admit.byMember');
  }

  const refusalWhat = (r: RefusalView) =>
    r.kind === 'member' ? t('team.card.invitationMember', { role: t('team.card.member') }) : t('team.admit.device');

  const admin = $derived(team.role === 'admin');
</script>

{#if team.escrow}
  <p class="escrow" role="note"><Icon name="shield" size={13} />{t('team.card.escrow', { holder: team.escrow })}</p>
{/if}

{#if team.snapshotAlerts?.length}
  <div class="snaps" role="alert" aria-label={t('team.snapshots.title')}>
    <span class="lbl">{t('team.snapshots.title')}</span>
    <p>{t('team.snapshots.lead')}</p>
    <ul>
      {#each team.snapshotAlerts as a (a.project + ':' + a.upto)}
        <li>
          <span class="what">{t('team.snapshots.item', { project: projectName(a), upto: a.upto })}</span>
          <span class="st">{postedBy(a)}</span>
          <span class="st">
            {a.foundHere
              ? t('team.snapshots.foundHere', { date: fDateTime(a.foundAt * 1000) })
              : t('team.snapshots.foundElsewhere', { date: fDateTime(a.foundAt * 1000) })}
          </span>
          {#if admin}
            <span class="st">{t('team.snapshots.adminHint')}</span>
            <button class="btn danger" disabled={busy} onclick={() => removeSnapshot(a)}>{t('team.snapshots.remove')}</button>
          {:else}
            <span class="st">{t('team.snapshots.memberHint')}</span>
            <button class="btn ghost" disabled={busy} onclick={() => dismissSnapshot(a)}>{t('team.snapshots.dismiss')}</button>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if admin && team.nullAlerts?.length}
  <div class="snaps" role="alert" aria-label={t('team.nulls.title')}>
    <span class="lbl">{t('team.nulls.title')}</span>
    <p>{t('team.nulls.lead')}</p>
    <ul>
      {#each team.nullAlerts as a ((a.project ?? 'team') + ':' + a.seq)}
        <li>
          <span class="what">{nullWhere(a)}</span>
          <span class="st">{writtenBy(a)}</span>
          <span class="st">
            {a.voided
              ? t('team.nulls.voided', { date: fDateTime(a.foundAt * 1000) })
              : t('team.nulls.found', { date: fDateTime(a.foundAt * 1000) })}
          </span>
          {#if !a.voided}<BlockingEntry teamId={team.id} project={a.project} seq={a.seq} asked={!!a.asked} />{/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if admin && team.dropAlerts?.length}
  <div class="snaps" role="alert" aria-label={t('team.drops.title')}>
    <span class="lbl">{t('team.drops.title')}</span>
    <p>{t('team.drops.lead')}</p>
    <ul>
      {#each team.dropAlerts as a ((a.project ?? 'team') + ':' + a.seq)}
        <li>
          <span class="what">{dropWhere(a)}</span>
          <span class="st">{a.commit ? t('team.drops.commit', { epoch: a.epoch ?? '?' }) : t('team.drops.message')} · {writtenBy(a)}</span>
          <span class="st">{t('team.drops.dropped', { date: fDateTime(a.droppedAt * 1000) })}</span>
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if team.refusals?.length}
  <div class="snaps" role="alert" aria-label={t('team.admit.refusedTitle')}>
    <span class="lbl">{t('team.admit.refusedTitle')}</span>
    <p>{t('team.admit.refusedLead')}</p>
    <ul>
      {#each team.refusals.slice(0, 5) as r (r.invitation)}
        <li>
          <span class="what">
            {r.asker
              ? t('teamEntry.alert', { name: r.asker, date: fDateTime(r.at * 1000) })
              : t('team.admit.refusedItem', { what: refusalWhat(r), date: fDateTime(r.at * 1000) })}
          </span>
          <span class="st">{refusalBy(r)}</span>
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if admin && team.admins < 2}
  <p class="advice">{t('team.card.secondAdmin')}</p>
{/if}
{#if team.keysInFile}
  <p class="advice">{t('team.card.keysInFile')}</p>
{/if}
{#if admin && !team.recoveryConfirmed}
  <p class="advice">{t('team.card.wordsLost')}</p>
{/if}
{#if admin && team.recoveryOutdated}
  <p class="advice" role="alert">{t('team.card.recoveryOutdated')}</p>
{:else if admin && team.recoveryStale && stale}
  <RecoveryStale {team} {onwords} />
{/if}
{#if failure}<p class="error" role="alert">{failure}</p>{/if}

<style>
  .advice,
  .escrow,
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .advice {
    color: var(--warn-ink);
  }
  .error {
    color: var(--del);
  }
  .escrow {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    padding: 9px 12px;
    border-radius: 8px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--text);
  }
  .escrow :global(.icon) {
    flex: none;
    margin-top: 2px;
    color: var(--wait);
  }
  .snaps {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .snaps p {
    margin: 0;
    color: var(--text);
    font-size: 13px;
    line-height: 1.5;
  }
  .snaps ul {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .snaps li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    font-size: 12.5px;
  }
  .snaps .what {
    color: var(--text);
    font-weight: 600;
  }
  .st {
    color: var(--muted);
  }
  .snaps .btn {
    margin-top: 4px;
  }
  .lbl {
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 560;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
</style>

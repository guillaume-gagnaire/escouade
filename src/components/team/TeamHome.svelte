<script lang="ts">
  // « Toutes les équipes » (TS-3, TU-5): the teams of this device, each opening its window, and the ways in — create a
  // team, join by a link, add this device by a code, recover one. What a team says of itself is in its window.
  import { t } from '../../lib/i18n';
  import { initials, waitingOf } from '../../lib/team-window';
  import { teams, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import type { TeamStep } from './TeamModal.svelte';

  let { onstep }: { onstep: (step: TeamStep, team?: string) => void } = $props();

  const roleLabel = (team: TeamView) =>
    !team.joined
      ? t('team.card.waiting')
      : team.role === 'admin'
        ? t('team.card.admin')
        : team.role === 'recovery'
          ? t('team.card.recovery')
          : team.role === 'service'
            ? t('team.card.service')
            : t('team.card.member');

  const entries: { step: TeamStep; icon: 'plus' | 'link' | 'phone' | 'lock'; title: string; detail: string }[] = $derived([
    { step: 'create', icon: 'plus', title: t('team.home.create'), detail: t('team.home.createDetail') },
    { step: 'join', icon: 'link', title: t('team.home.join'), detail: t('team.home.joinDetail') },
    { step: 'pairJoin', icon: 'phone', title: t('team.home.pairJoin'), detail: t('team.home.pairJoinDetail') },
    { step: 'recover', icon: 'lock', title: t('team.home.recover'), detail: t('team.home.recoverDetail') },
  ]);
</script>

<p class="lead">{t('team.home.lead')}</p>

{#if teams.loaded && teams.list.length === 0}
  <p class="none">{t('team.home.none')}</p>
{/if}

{#if teams.list.length}
  <ul class="teams">
    {#each teams.list as team (team.id)}
      {@const n = waitingOf(team)}
      <li>
        <button class="team" aria-label={team.name} onclick={() => onstep('home', team.id)}>
          <span class="plaque" aria-hidden="true">{initials(team.name, 1)}</span>
          <span class="tx"><span class="ti">{team.name}</span><span class="de mono">{team.server}</span></span>
          {#if n}<span class="pill">{t('teamWindow.tile.waiting', { count: n })}</span>{/if}
          <span class="role" class:waiting={!team.joined}>{roleLabel(team)}</span>
          <Icon name="right" size={12} />
        </button>
      </li>
    {/each}
  </ul>
{/if}

<div class="entries">
  {#each entries as e (e.step)}
    <button class="entry" onclick={() => onstep(e.step)}>
      <Icon name={e.icon} size={15} />
      <span class="tx"><span class="ti">{e.title}</span><span class="de">{e.detail}</span></span>
      <Icon name="right" size={12} />
    </button>
  {/each}
</div>

<style>
  .lead,
  .none {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .none {
    color: var(--muted);
  }
  .teams {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .team,
  .entry {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border: 0;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .team {
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .team:hover,
  .entry:hover {
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .team:focus-visible,
  .entry:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .plaque {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--text);
    font-size: 13px;
    font-weight: 700;
  }
  .tx {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ti {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 580;
  }
  .de {
    color: var(--muted);
    font-size: 12px;
  }
  .pill {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--wait);
    font-size: 11.5px;
    font-weight: 600;
  }
  .role {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--p-soft);
    color: var(--p-ink);
    font-size: 11.5px;
    font-weight: 600;
  }
  .role.waiting {
    background: var(--wait-bg);
    color: var(--wait);
  }
  .entries {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>

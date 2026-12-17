<script lang="ts">
  // « Équipes du serveur » of « Gérer le serveur » (MT-10): each with its name when this computer is in it, else its id
  // (the name is encrypted), its accounts, its devices, when it was made and what it takes; its menu suspends it, bounds
  // it, or erases it (its id typed again).
  import { fDate, fSize } from '../../../lib/format';
  import { t } from '../../../lib/i18n';
  import { menu } from '../../../lib/menu.svelte';
  import { app } from '../../../lib/state.svelte';
  import {
    bytesTyped,
    GIB,
    inUnit,
    serverManageApi,
    shortId,
    type ServerManageView,
    type ServerTeamRow,
    type TeamAct,
  } from '../../../lib/team-server-manage';
  import { initials } from '../../../lib/team-window';
  import { errorText } from '../../../lib/teams.svelte';
  import Icon from '../../Icon.svelte';
  import { tip } from '../../../lib/tip';
  import Group from '../Group.svelte';

  let { view, onview }: { view: ServerManageView; onview: (v: ServerManageView) => void } = $props();

  type Ask = 'suspend' | 'quota' | 'erase';
  let asking = $state<{ id: string; what: Ask } | null>(null);
  let typed = $state('');
  let busy = $state(false);
  const nameOf = (x: ServerTeamRow) => x.name ?? shortId(x.id);
  const quota = $derived(typed.trim() ? bytesTyped(typed, GIB) : null);

  async function act(team: ServerTeamRow, what: TeamAct, bytes: number | null = null, confirm: string | null = null) {
    busy = true;
    try {
      onview(await serverManageApi.team(view.server, team.id, what, bytes, confirm));
      asking = null;
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  function ask(team: ServerTeamRow, what: Ask) {
    typed = what === 'quota' && team.quota ? inUnit(team.quota, GIB) : '';
    asking = { id: team.id, what };
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text).catch(() => {});
    app.toast(t('teamServer.teams.copied'), 'info');
  }

  function more(e: MouseEvent, team: ServerTeamRow) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu.open = {
      x: r.right - 240,
      y: r.bottom + 4,
      keyboard: e.detail === 0,
      items: [
        team.suspendedAt
          ? { label: t('teamServer.teams.resume'), onClick: () => void act(team, 'resume') }
          : { label: t('teamServer.teams.suspend'), onClick: () => ask(team, 'suspend') },
        { label: t('teamServer.teams.quota'), onClick: () => ask(team, 'quota') },
        { label: t('teamServer.teams.copyId'), onClick: () => void copy(team.id) },
        { label: '', separator: true },
        { label: t('teamServer.teams.erase'), danger: true, onClick: () => ask(team, 'erase') },
      ],
    };
  }
</script>

<Group title={t('teamServer.teams.title')} data-testid="server-teams">
  {#if view.teams.length}
    <ul>
      {#each view.teams as team (team.id)}
        <li data-testid="server-team-row" data-team={team.id}>
          <div class="line">
            <span class="plaque" class:dashed={!team.name} aria-hidden="true">{team.name ? initials(team.name, 1) : '?'}</span>
            <div class="main">
              <div class="l1">
                {#if team.name}
                  <b>{team.name}</b><span class="pill">{t('teamServer.teams.mine')}</span>
                {:else}
                  <b class="mono" use:tip={team.id}>{shortId(team.id)}</b><span class="dim">{t('teamServer.teams.hidden')}</span>
                {/if}
                {#if team.suspendedAt}<span class="pill wait">{t('teamServer.teams.suspended')}</span>{/if}
              </div>
              <span class="dim">
                {t('teamServer.teams.accounts', { count: team.accounts })} · {t('teamServer.teams.devices', {
                  count: team.devices,
                })} · {t('teamServer.teams.created', { date: fDate(team.createdAt * 1000) })}
                {#if team.quota}· {t('teamServer.teams.ownQuota', { size: fSize(team.quota) })}{/if}
              </span>
            </div>
            <span class="size">{fSize(team.bytes)}</span>
            <button
              class="icon-btn"
              aria-haspopup="menu"
              aria-label={t('teamServer.teams.menu', { team: nameOf(team) })}
              onclick={(e) => more(e, team)}
              data-testid="server-team-menu"
            >
              <Icon name="more" size={14} />
            </button>
          </div>
          {#if asking?.id === team.id && asking.what === 'suspend'}
            <div class="confirm" role="alertdialog" aria-label={t('teamServer.teams.suspendTitle', { team: nameOf(team) })}>
              <b>{t('teamServer.teams.suspendTitle', { team: nameOf(team) })}</b>
              <p>{t('teamServer.teams.suspendText')}</p>
              <div class="acts">
                <button class="btn" onclick={() => (asking = null)}>{t('common.cancel')}</button>
                <button class="btn primary" disabled={busy} onclick={() => void act(team, 'suspend')} data-testid="team-suspend-go">
                  {t('teamServer.teams.suspend')}
                </button>
              </div>
            </div>
          {:else if asking?.id === team.id && asking.what === 'quota'}
            <form class="confirm" onsubmit={(e) => (e.preventDefault(), void act(team, 'quota', quota))}>
              <b>{t('teamServer.teams.quotaTitle', { team: nameOf(team) })}</b>
              <input class="field" inputmode="decimal" bind:value={typed} aria-label={t('teamServer.teams.quotaField')} />
              <p>{t('teamServer.teams.quotaHint')}</p>
              <div class="acts">
                <button type="button" class="btn" onclick={() => (asking = null)}>{t('common.cancel')}</button>
                <button class="btn primary" disabled={busy || (!!typed.trim() && quota === null)}>{t('common.save')}</button>
              </div>
            </form>
          {:else if asking?.id === team.id}
            <form class="confirm" onsubmit={(e) => (e.preventDefault(), void act(team, 'erase', null, typed.trim()))}>
              <b>{t('teamServer.teams.eraseTitle', { team: nameOf(team) })}</b>
              <p>{t('teamServer.teams.eraseText')}</p>
              <code class="mono">{team.id}</code>
              <input
                class="field mono"
                bind:value={typed}
                autocomplete="off"
                spellcheck="false"
                aria-label={t('teamServer.teams.eraseField')}
              />
              <div class="acts">
                <button type="button" class="btn" onclick={() => (asking = null)}>{t('common.cancel')}</button>
                <button class="btn primary danger-bg" disabled={busy || typed.trim() !== team.id} data-testid="team-erase-go">
                  {t('teamServer.teams.eraseGo')}
                </button>
              </div>
            </form>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="dim empty">{t('teamServer.teams.none')}</p>
  {/if}
</Group>

<style>
  ul {
    display: grid;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .line {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    gap: 12px;
    align-items: center;
    padding: 11px 0;
  }
  .plaque {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px var(--line-3);
    font-size: 12px;
    font-weight: 700;
  }
  .plaque.dashed {
    color: var(--muted);
    box-shadow: none;
    outline: 1px dashed var(--line-3);
    outline-offset: -1px;
  }
  .main {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .l1 {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    align-items: center;
  }
  .l1 b {
    font-weight: 620;
  }
  .dim {
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
  }
  .empty {
    margin: 8px 0 12px;
  }
  .size {
    color: var(--soft);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    color: var(--soft);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: none;
    animation: none;
  }
  .pill.wait {
    color: var(--wait);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin: 0 0 12px 38px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p {
    max-width: 64ch;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .confirm code {
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    gap: 8px;
  }
  .danger-bg {
    background: var(--del);
  }
  @container settings (max-width: 560px) {
    .confirm {
      margin-left: 0;
    }
  }
</style>

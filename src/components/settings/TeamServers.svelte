<script lang="ts">
  // « Serveurs d'équipe » of Réglages › Serveurs (MT-7, docs/TEAM-MULTI.md § 12.1, design/team-multi `serveurs`): a block
  // per server, its address, its state and what this computer holds there; under it, its teams (the plaque, the name,
  // the role, the members, what waits, « Ouvrir » their window), the requests of this account still waiting, then
  // « Créer une équipe » and « Rejoindre avec un code ». Its menu « … »: « Ajouter un appareil à mon compte » and
  // « Appareils du compte » (MT-8, shown under the servers by TeamAccountDevices),
  // « Récupérer une équipe », « Retirer de ce poste ». The window « Équipes » (TeamHome) is gone into it (§ 12.2): the
  // tile of each team and its window stay where one lives in the team.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n';
  import { menu } from '../../lib/menu.svelte';
  import { openServers } from '../../lib/servers.svelte';
  import { app } from '../../lib/state.svelte';
  import { initials, waitingOf } from '../../lib/team-window';
  import { teamServers, type TeamServerGroup } from '../../lib/team-servers';
  import { serverManageApi, toSettle, type ManagedServer } from '../../lib/team-server-manage';
  import { askAccount, errorText, teams, teamsApi, type TeamView } from '../../lib/teams.svelte';
  import { currentId, HERE } from '../../lib/spaces.svelte';
  import { local } from '../../lib/transport';
  import Icon from '../Icon.svelte';

  /** The window on this computer: its teams are the store's, live. On a space, the store holds the space's teams (a
   *  machine of a team): this computer's are read from its own core. */
  const here = currentId() === HERE;
  let mine = $state<TeamView[]>([]);
  let mineManaged = $state<ManagedServer[]>([]);
  let mineRead = $state(false);

  async function readMine() {
    try {
      mine = (await local<TeamView[]>('team_list')) ?? [];
      mineManaged = (await serverManageApi.managed()) ?? [];
    } catch {
      mine = [];
    }
    mineRead = true;
  }

  onMount(() => {
    if (!here) void readMine();
    else if (!teams.loaded) void teams.load();
  });

  const list = $derived(here ? teams.list : mine);
  const loaded = $derived(here ? teams.loaded : mineRead);
  const groups = $derived(teamServers(list, here ? teams.managed : mineManaged));

  let confirm = $state<string | null>(null);
  let busy = $state<string | null>(null);

  const roleOf = (team: TeamView) =>
    team.role === 'admin'
      ? t('team.card.admin')
      : team.role === 'recovery'
        ? t('team.card.recovery')
        : team.role === 'service'
          ? t('team.card.service')
          : t('team.card.member');

  function stateOf(g: TeamServerGroup): { text: string; tone: 'ok' | 'wait' | 'err' } {
    if (g.state === 'before') return { text: t('servers.teams.before'), tone: 'wait' };
    if (g.state === 'unreachable') return { text: t('servers.teams.unreachable'), tone: 'err' };
    return { text: t('servers.teams.connected'), tone: 'ok' };
  }

  const openTeam = (team: TeamView) => (app.modal = { kind: 'team', step: 'home', teamId: team.id });

  function more(e: MouseEvent, host: string) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu.open = {
      x: r.right - 260,
      y: r.bottom + 4,
      keyboard: e.detail === 0,
      items: [
        ...(groups.some((g) => g.host === host && g.managed)
          ? [{ label: t('teamServer.title'), icon: 'sliders' as const, onClick: () => openServers('manage', host) }]
          : []),
        // The account's devices (MT-8): one code for every team of the account, and the devices to take out.
        ...(here
          ? [
              { label: t('servers.teams.addDevice'), icon: 'phone' as const, onClick: () => askAccount(host, 'add') },
              { label: t('servers.teamAccount.devices'), icon: 'server' as const, onClick: () => askAccount(host, 'devices') },
            ]
          : []),
        { label: t('servers.teams.recover'), icon: 'lock', onClick: () => (app.modal = { kind: 'team', step: 'recover', server: host }) },
        { label: '', separator: true },
        { label: t('servers.teams.remove'), danger: true, onClick: () => (confirm = host) },
      ],
    };
  }

  /** The fingerprint pasted of a server installed again (MT-10), by host. */
  let pasted = $state<Record<string, string>>({});
  async function prove(host: string) {
    busy = host;
    try {
      await serverManageApi.reprove(host, pasted[host] ?? '');
      pasted[host] = '';
      app.toast(t('teamServer.certificate.proved'), 'ok');
      if (here) await teams.load();
      else await readMine();
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = null;
    }
  }

  async function remove(host: string) {
    confirm = null;
    busy = host;
    try {
      if (here) {
        await teamsApi.forgetServer(host);
        await teams.load();
      } else {
        await local<void>('team_forget_server', { server: host });
        await readMine();
      }
      app.toast(t('servers.teams.removed', { server: host }), 'ok');
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = null;
    }
  }
</script>

{#if groups.length}
  <div class="servers">
    {#each groups as g (g.host)}
      {@const st = stateOf(g)}
      <section class="srv" data-testid="team-server" data-host={g.host} aria-label={g.host}>
        <header class="head">
          <span class="ic" aria-hidden="true"><Icon name="team" size={15} /></span>
          <div class="main">
            <div class="l1">
              <b class="host">{g.host}</b>
              <span class="pill {st.tone}">{st.text}</span>
              {#if g.managed}
                <span class="pill" data-testid="team-server-role">
                  {t(g.managed.role === 'owner' ? 'teamServer.ownerPill' : 'teamServer.operatorPill')}
                </span>
                {#if toSettle(g.managed)}
                  <span class="pill wait" data-testid="team-server-waiting">
                    {t('servers.teams.waiting', { count: toSettle(g.managed) })}
                  </span>
                {/if}
              {/if}
            </div>
            <span class="l2" class:said={!!g.error}>
              {g.error ?? `${t('servers.teams.kind')} · ${t('servers.teams.count', { count: g.teams.length })}`}
            </span>
          </div>
          <button
            class="icon-btn"
            aria-label={t('servers.teams.menu', { server: g.host })}
            aria-haspopup="menu"
            disabled={busy === g.host}
            onclick={(e) => more(e, g.host)}
            data-testid="team-server-menu"
          >
            <Icon name="more" size={14} />
          </button>
        </header>

        {#if confirm === g.host}
          <div class="confirm" role="alertdialog" aria-label={t('servers.teams.removeTitle', { server: g.host })}>
            <b>{t('servers.teams.removeTitle', { server: g.host })}</b>
            <p>{t('servers.teams.removeText')}</p>
            <div class="acts">
              <button class="btn" onclick={() => (confirm = null)}>{t('common.cancel')}</button>
              <button class="btn primary danger-bg" onclick={() => void remove(g.host)}>{t('servers.teams.remove')}</button>
            </div>
          </div>
        {/if}

        {#if g.accountOwed}
          <p class="owed" role="status" data-testid="account-owed">{t('servers.teams.owed')}</p>
        {/if}

        {#if g.pinsLost}
          <form class="confirm" onsubmit={(e) => (e.preventDefault(), void prove(g.host))} data-testid="pins-lost">
            <b>{t('servers.teams.pinsLost')}</b>
            <p>{t('servers.teams.pinsLostText')}</p>
            <div class="acts">
              <input
                class="field mono"
                bind:value={pasted[g.host]}
                autocomplete="off"
                spellcheck="false"
                placeholder={t('servers.add.problem.pinsLost.paste')}
                aria-label={t('servers.add.problem.pinsLost.paste')}
              />
              <button class="btn" disabled={busy === g.host}>{t('teamServer.certificate.prove')}</button>
            </div>
          </form>
        {:else if g.certificateChanged}
          <form class="confirm" onsubmit={(e) => (e.preventDefault(), void prove(g.host))} data-testid="certificate-changed">
            <b>{t('teamServer.certificate.changed')}</b>
            <p>{t('teamServer.certificate.changedText')}</p>
            <div class="acts">
              <input
                class="field mono"
                bind:value={pasted[g.host]}
                autocomplete="off"
                spellcheck="false"
                placeholder={t('teamServer.certificate.paste')}
                aria-label={t('teamServer.certificate.paste')}
              />
              <button class="btn" disabled={busy === g.host || !pasted[g.host]?.trim()}>{t('teamServer.certificate.prove')}</button>
            </div>
          </form>
        {/if}

        <ul class="teams">
          {#each g.teams as team (team.id)}
            {@const n = waitingOf(team)}
            <li class="team" data-testid="server-team" data-team={team.name}>
              <span class="plaque" aria-hidden="true">{initials(team.name, 1)}</span>
              <div class="main">
                <div class="l1">
                  <b>{team.name}</b>
                  {#if n}<span class="pill wait" data-testid="server-team-waiting">{t('servers.teams.waiting', { count: n })}</span>{/if}
                </div>
                <span class="l2">{t('servers.teams.teamLine', { role: roleOf(team), count: team.members })}</span>
              </div>
              <button class="btn" onclick={() => openTeam(team)}>{t('servers.teams.open')}</button>
            </li>
          {/each}
          {#each g.ended as team (team.id)}
            <li class="team" data-testid="server-ended" data-team={team.name}>
              <span class="plaque dashed" aria-hidden="true">{initials(team.name, 1)}</span>
              <div class="main">
                <div class="l1">
                  <b>{team.name}</b>
                  <span class="pill">
                    {t(team.ended === 'removed' ? 'servers.teams.outPill' : `servers.teams.${team.ended ?? 'left'}`)}
                  </span>
                </div>
                <span class="l2">{t('servers.teams.endedLine')}</span>
              </div>
              <button class="btn ghost" onclick={() => openTeam(team)}>{t('servers.teams.open')}</button>
            </li>
          {/each}
          {#each g.pending as team (team.id)}
            <li class="team" data-testid="server-request" data-team={team.name}>
              <span class="plaque dashed" aria-hidden="true">{initials(team.name, 1)}</span>
              <div class="main">
                <div class="l1">
                  <b>{team.name}</b>
                  <span class="pill wait" class:err={team.asking?.state === 'otherTeam'}>
                    {t(
                      team.asking?.state === 'refused'
                        ? 'servers.teams.refusedPill'
                        : team.asking?.state === 'gone' || team.asking?.state === 'oldCard'
                          ? 'servers.teams.gonePill'
                          : team.asking?.state === 'otherTeam'
                            ? 'servers.teams.otherPill'
                            : 'servers.teams.pending',
                    )}
                  </span>
                </div>
                <span class="l2">
                  {team.asking && team.asking.state !== 'waiting' ? t('servers.teams.overLine') : t('servers.teams.pendingLine')}
                </span>
              </div>
              <!-- By a code (MT-6), its wait is here; by an invitation, in the team's window. -->
              <button
                class="btn ghost"
                onclick={() => (team.asking ? openServers('join', g.host, { team: team.id }) : openTeam(team))}
                data-testid="server-request-see"
              >
                {t('servers.teams.seeRequest')}
              </button>
            </li>
          {/each}
        </ul>

        <div class="ways">
          <button class="btn" onclick={() => openServers('create', g.host)} data-testid="team-server-create">
            <Icon name="plus" size={13} />{t('servers.teams.create')}
          </button>
          <button class="btn" onclick={() => openServers('join', g.host)} data-testid="team-server-join">
            <Icon name="key" size={13} />{t('servers.teams.join')}
          </button>
          {#if g.managed}
            <button class="btn" onclick={() => openServers('manage', g.host)} data-testid="team-server-manage">
              <Icon name="sliders" size={13} />{t('teamServer.title')}
            </button>
          {/if}
        </div>
      </section>
    {/each}
  </div>
{:else if loaded}
  <p class="none" data-testid="team-servers-none">{t('servers.settings.teamNone')}</p>
{/if}

<style>
  .servers {
    display: grid;
    gap: 12px;
    margin-top: 12px;
  }
  .srv {
    overflow: hidden;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .head {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 12px 14px;
    background: var(--raise-2);
    border-bottom: 1px solid var(--line);
  }
  .ic {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: var(--soft);
    box-shadow: inset 0 0 0 1px var(--line-2);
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
    min-width: 0;
  }
  .l1 b {
    font-weight: 620;
  }
  .host {
    overflow-wrap: anywhere;
  }
  .l2 {
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .l2.said {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    color: var(--soft);
    box-shadow: inset 0 0 0 1px var(--line-2);
    background: none;
    animation: none;
  }
  .pill.ok {
    color: var(--run);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--run) 40%, transparent);
  }
  .pill.wait {
    color: var(--wait);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .pill.err {
    color: var(--del);
    background: color-mix(in oklch, var(--del) 10%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 40%, transparent);
  }
  /* The teams under their server, a step in from its block, a hairline between them (the maquette `serveurs`). */
  .teams {
    display: grid;
    margin: 0;
    padding: 0 14px 0 56px;
    list-style: none;
  }
  .team {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 11px 0;
    border-bottom: 1px solid var(--line);
  }
  .plaque {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--text);
    font-size: 12px;
    font-weight: 700;
  }
  .plaque.dashed {
    color: var(--muted);
    box-shadow: none;
    outline: 1px dashed var(--line-3);
    outline-offset: -1px;
  }
  .team .btn {
    white-space: nowrap;
  }
  .ways {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 14px 14px 56px;
  }
  .owed {
    margin: 0;
    padding: 12px 14px 0 56px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin: 12px 14px 0 56px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p {
    max-width: 64ch;
    margin: 0;
    color: var(--soft);
    line-height: 1.5;
  }
  .acts {
    display: flex;
    gap: 8px;
  }
  .acts .field {
    flex: 1 1 200px;
  }
  .danger-bg {
    background: var(--del);
  }
  .none {
    max-width: 64ch;
    margin: 12px 0 0;
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.5;
  }
  @container settings (max-width: 560px) {
    .teams,
    .ways {
      padding-left: 14px;
    }
    .confirm {
      margin-left: 14px;
    }
  }
</style>

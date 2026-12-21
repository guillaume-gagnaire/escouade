<script lang="ts">
  // Réglages › Serveurs (ESC-537, docs/SERVER-UX.md § 2 step 8, design `x-etats`): the servers this computer knows, each
  // with its state and its gesture — open, try again, pair again, add again by its https address one known from before
  // EX-6 (ESC-876), remove (S15: revoked on the server when it answers) — and « Ajouter un serveur ». Nothing here is a
  // server's setting.
  //
  // ESC-730: laid out as the other pages of direction A — a `Group` with its title, the keychain's note under it and
  // « Se connecter à un serveur » on the right of the title (as « Connecter… » of the code hosts); with no server, the
  // empty state says what a server is, its action beside the text. Asking to remove one opens under its row.
  //
  // MT-7 (docs/TEAM-MULTI.md § 12.1, design/team-multi `serveurs`): two blocks, « Serveurs d'équipe » (TeamServers: each
  // server, its teams, the requests waiting, « Créer une équipe », « Rejoindre avec un code ») and « Serveurs
  // d'exécution » (the rows above, by their https address; one that is a machine of a team says so). « Ajouter un
  // serveur » is at the head of the page (SettingsModal); « Rejoindre avec un code » opens in place (`joining`), and so
  // do « Installer un serveur » (EX-4, `installing`) and « Créer une équipe » (MT-4, `creating`).
  import { connection, type ServerInfo } from '../../lib/connection.svelte';
  import { fDate } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import {
    adding,
    creating,
    forgetServer,
    goHome,
    goToServer,
    installing,
    joining,
    loadServers,
    managing,
    openConnect,
    openInstall,
    retryNow,
    servers,
  } from '../../lib/servers.svelte';
  import AddServer from './AddServer.svelte';
  import CreateTeam from './CreateTeam.svelte';
  import InstallServer from './InstallServer.svelte';
  import JoinPage from './JoinPage.svelte';
  import TeamServers from './TeamServers.svelte';
  import { teams, type AccountJoinView, type TeamView } from '../../lib/teams.svelte';
  import { app } from '../../lib/state.svelte';
  import { lockLine } from '../../lib/locks.svelte';
  import { callIn, ownLocks, spacesState } from '../../lib/spaces.svelte';
  import { bornOfMine, type Device } from '../../lib/devices';
  import type { LockedBy } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import SpacePlate from '../servers/SpacePlate.svelte';
  import Group from './Group.svelte';
  import OpenBackup from './OpenBackup.svelte';
  import ServerManage from './manage/ServerManage.svelte';
  import TeamAccountDevices from './TeamAccountDevices.svelte';
  import { served } from '../../lib/transport';

  $effect(() => {
    void loadServers();
  });

  let busy = $state<string | null>(null);
  let confirm = $state<ServerInfo | null>(null);

  const list = $derived(servers.view?.servers ?? []);
  /** The list itself: neither « Ajouter », « Installer », « Rejoindre », « Créer une équipe » nor « Gérer le serveur » in its place. */
  const listed = $derived(!adding.open && !installing.open && !joining.open && !creating.open && !managing.server);
  /** No server of either kind on this computer: the empty state says what each is. */
  const nothing = $derived(!!servers.view && list.length === 0 && teams.loaded && teams.list.length === 0 && teams.managed.length === 0);

  /** The entry of this computer into the account of another: its six words stay while the page gains its first server. */
  let joined = $state<AccountJoinView | null>(null);

  /**
   * The teams each execution server is the machine of (§ 12.1: « Machine de l'équipe Acme »), read from its own core
   * when it answers; by space id.
   */
  let machineOf = $state<Record<string, string[]>>({});
  /** Read again every few seconds while the page is open: a machine may enter a team meanwhile. */
  let round = $state(0);
  $effect(() => {
    const timer = setInterval(() => round++, MACHINE_EVERY_MS);
    return () => clearInterval(timer);
  });
  $effect(() => {
    void round;
    for (const s of list) {
      if (s.problem) continue;
      callIn<TeamView[]>(s.id, 'team_list')
        .then((all) => {
          const names = (all ?? []).filter((x) => x.joined && x.role === 'service').map((x) => x.name);
          if (names.join() !== (machineOf[s.id] ?? []).join()) machineOf = { ...machineOf, [s.id]: names };
        })
        .catch(() => {
          // Not connected: nothing said.
        });
    }
  });

  type Pill = { text: string; tone: 'ok' | 'wait' | 'err' | '' };

  /** How often the teams of each execution server are read again (« Machine de l'équipe … »). */
  const MACHINE_EVERY_MS = 5000;

  function stateOf(s: ServerInfo): Pill {
    if (s.active) {
      if (connection.state === 'open') return { text: t('servers.settings.connected'), tone: 'ok' };
      if (connection.state === 'refused') return pillOf(s) ?? { text: t('servers.settings.refused'), tone: 'err' };
      return { text: t('servers.settings.reconnecting'), tone: 'wait' };
    }
    // Another space (ESC-539): its own connection, kept up for its pile and « Partout ».
    const own = spacesState.watched[s.id]?.conn.state;
    if (own === 'open') return { text: t('servers.settings.connected'), tone: 'ok' };
    if (own === 'lost' || (own === 'connecting' && !s.problem)) return { text: t('servers.settings.reconnecting'), tone: 'wait' };
    return pillOf(s) ?? { text: t('servers.settings.notConnected'), tone: '' };
  }

  /**
   * The policies of this computer on the servers (ESC-539), each greyed with its padlock and who imposes it: what this
   * page cannot change.
   */
  const policies = $derived(
    (
      [
        ['servers.allowed', 'allowed'],
        ['servers.personalSpace', 'personal'],
        ['servers.aggregateView', 'aggregate'],
        ['servers.contentlessNotifications', 'contentless'],
      ] as const
    )
      .map(([key, name]) => {
        const lock = ownLocks().locks[key];
        const by: LockedBy | null | undefined = lock?.by ?? lock?.bounds?.[0]?.by;
        if (!lock || !by) return null;
        const list = [...(Array.isArray(lock.value) ? (lock.value as string[]) : []), ...(lock.bounds ?? []).flatMap((b) => b.allowed)];
        if (name === 'personal' && lock.value !== false) return null;
        if (name === 'aggregate' && lock.value !== false) return null;
        if (name === 'contentless' && lock.value !== true) return null;
        return { key, by, title: t(`spaces.policies.${name}.title`), text: t(`spaces.policies.${name}.text`, { list: list.join(', ') }) };
      })
      .filter((r) => r !== null),
  );

  function pillOf(s: ServerInfo): Pill | null {
    const p = s.problem;
    if (!p) return null;
    switch (p.kind) {
      case 'addAgain':
        return { text: t('servers.settings.addAgain'), tone: 'err' };
      case 'noEscouade':
        return { text: t('servers.settings.noEscouade'), tone: 'err' };
      case 'version':
        return { text: t('servers.settings.version'), tone: 'wait' };
      case 'revoked':
        return { text: t('servers.settings.revoked'), tone: 'err' };
      case 'policy':
        return { text: t('servers.settings.policy'), tone: 'err' };
      default:
        return { text: t('servers.settings.refused'), tone: 'err' };
    }
  }

  /** The line under its name: what its state says, or its version and when it was seen. */
  function lineOf(s: ServerInfo): string {
    const p = s.problem;
    if (p?.kind === 'addAgain') return t('servers.problem.addAgain.text');
    if (p?.kind === 'noEscouade') return p.output.split('\n').at(-1) ?? '';
    if (p?.kind === 'version')
      return p.update === 'client' && !p.beforeProtocols
        ? t('servers.problem.version.updateClient', { server: p.server })
        : t('servers.problem.version.updateServer', { client: p.client });
    if (p?.kind === 'revoked')
      return p.revoked?.by
        ? t('servers.problem.revoked.when', { date: fDate(p.revoked.at), by: p.revoked.by })
        : p.revoked
          ? t('servers.problem.revoked.whenServer', { date: fDate(p.revoked.at) })
          : t('servers.problem.revoked.unknown');
    if (p?.kind === 'policy' || p?.kind === 'refused') return p.message;
    // Its version as it was last read, else the one of the connection when it is open (ESC-978); unknown: not said,
    // never « Escouade ? ».
    const live = s.active && connection.state === 'open' ? connection.server?.version : undefined;
    const version = s.version ?? live;
    const date = s.lastSeen ? fDate(s.lastSeen) : null;
    const when = version
      ? date
        ? t('servers.settings.seen', { version, date })
        : `Escouade ${version}`
      : date
        ? t('servers.settings.seenOnly', { date })
        : '';
    const latency = s.active && connection.latency !== null ? t('servers.status.latency', { ms: connection.latency }) : '';
    return [when, latency, t('servers.settings.deviceName', { device: s.device })].filter(Boolean).join(' · ');
  }

  async function open(s: ServerInfo) {
    busy = s.id;
    try {
      const problem = await goToServer(s.id);
      if (problem) app.toast(lineOf({ ...s, problem }) || t('servers.problem.other.title'), 'error');
    } finally {
      busy = null;
    }
  }

  /**
   * The names of the devices paired from this computer's device on the space being removed (ESC-892): leaving of
   * itself, it goes alone on the server, they stay paired; said in its confirmation. Read from the space when it
   * answers, else nothing said.
   */
  let keeps = $state<{ id: string; names: string[] } | null>(null);

  async function ask(s: ServerInfo) {
    confirm = s;
    keeps = null;
    try {
      const all = await callIn<Device[]>(s.id, 'remote_devices');
      if (confirm?.id === s.id) keeps = { id: s.id, names: bornOfMine(all, s.device).map((d) => d.name) };
    } catch {
      // Not connected, or not allowed: nothing to say.
    }
  }

  async function remove(s: ServerInfo) {
    confirm = null;
    keeps = null;
    busy = s.id;
    try {
      const revoked = await forgetServer(s.id);
      app.toast(
        revoked ? t('servers.settings.removed', { name: s.name }) : t('servers.settings.removedNotRevoked', { name: s.name }),
        'ok',
      );
    } finally {
      busy = null;
    }
  }
</script>

{#snippet connectButton()}
  <button class="btn primary" onclick={() => openConnect()} data-testid="servers-connect">
    <Icon name="plus" size={13} />{t('servers.connect')}
  </button>
{/snippet}

{#if adding.open}
  <AddServer />
{:else if installing.open}
  <InstallServer />
{:else if joining.open}
  {#key joining.team + joining.code}<JoinPage />{/key}
{:else if managing.server}
  {#key managing.server}
    <ServerManage server={managing.server} />
  {/key}
{:else if creating.open}
  <CreateTeam server={creating.server} />
{:else if nothing}
  <div class="empty" data-testid="servers-empty">
    <span class="ic" aria-hidden="true"><Icon name="server" size={16} /></span>
    <div class="what">
      <b>{t('servers.settings.emptyTitle')}</b>
      <p>{t('servers.settings.emptyText')}</p>
    </div>
    <div class="acts">
      <button class="btn" onclick={() => openInstall()} data-testid="servers-empty-install">
        <Icon name="server" size={13} />{t('servers.install.open')}
      </button>
      {@render connectButton()}
    </div>
  </div>
  <!-- A new computer has no server yet: the code of another device of the account is its way in. -->
  <TeamAccountDevices bind:joined />
{:else}
  <Group title={t('servers.settings.teamTitle')} note={t('servers.settings.teamNote')} data-testid="team-servers-group">
    <TeamServers />
    <!-- The account this device has on its team servers (ESC-867, MT-8): add a device to it, take one out. Once
         the teams are read: the page may be the empty one then, and what was opened here would close. -->
    {#if teams.loaded || connection.server}<TeamAccountDevices bind:joined />{/if}
  </Group>
  <Group title={t('servers.settings.runTitle')} note={t('servers.settings.runNote')} data-testid="servers-group">
    {#if list.length}
      <ul class="list" aria-label={t('servers.settings.title')}>
        {#each list as s (s.id)}
          {@const pill = stateOf(s)}
          <li class="srow" data-testid="server-row" data-state={s.problem?.kind ?? (s.active ? connection.state : 'idle')}>
            <SpacePlate name={s.name} size={28} cut={pill.tone === 'wait'} />
            <div class="main">
              <div class="l1">
                <b>{s.name}</b>
                <span class="pill {pill.tone}">
                  {#if pill.tone === 'wait'}<Icon name="refresh" size={11} />{/if}{pill.text}
                </span>
                {#if machineOf[s.id]?.length}
                  <span class="pill" data-testid="server-machine-of">
                    <Icon name="team" size={11} />{t('servers.settings.machineOf', { team: machineOf[s.id].join(', ') })}
                  </span>
                {/if}
                <span class="mono host">{s.address}</span>
              </div>
              <!-- A problem's line says how to get out of it: it wraps, never cut. -->
              <span class="l2" class:said={!!s.problem}>{lineOf(s)}</span>
            </div>
            <div class="acts">
              {#if s.active}
                {#if connection.state === 'open'}
                  <button class="btn" onclick={() => void goHome()}>{t('servers.backHome')}</button>
                {:else}
                  <button class="btn" onclick={() => void retryNow()}>{t('servers.problem.retry')}</button>
                {/if}
              {:else if s.problem?.kind === 'addAgain'}
                <button class="btn" onclick={() => openConnect()} data-testid="server-add-again-open">
                  {t('servers.problem.addAgain.open')}
                </button>
              {:else if s.problem?.kind === 'revoked'}
                <button class="btn" onclick={() => openConnect(s.https?.url ?? '')}>{t('servers.problem.revoked.again')}</button>
              {:else}
                <button class="btn" disabled={busy === s.id} onclick={() => void open(s)}>
                  {s.problem ? t('servers.problem.retry') : t('servers.settings.open')}
                </button>
              {/if}
              <button class="btn ghost danger" disabled={busy === s.id} onclick={() => void ask(s)}>
                {t('servers.settings.remove')}
              </button>
            </div>
            {#if confirm?.id === s.id}
              {@const c = confirm}
              <div class="confirm" role="alertdialog" aria-label={t('servers.settings.removeTitle', { name: c.name })}>
                <b>{t('servers.settings.removeTitle', { name: c.name })}</b>
                <p>{t('servers.settings.removeText')}</p>
                {#if keeps?.id === c.id && keeps.names.length}
                  <p data-testid="server-keeps">{t('servers.settings.removeKeeps', { names: keeps.names.join(', ') })}</p>
                {/if}
                <div class="acts">
                  <button class="btn" onclick={() => (confirm = null)}>{t('common.cancel')}</button>
                  <button class="btn primary danger-bg" onclick={() => void remove(c)}>{t('servers.settings.remove')}</button>
                </div>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if servers.view}
      <p class="none" data-testid="run-servers-none">{t('servers.settings.runNone')}</p>
    {/if}
  </Group>
{/if}

{#if servers.view && listed}
  <!-- The keys of this computer for these servers: in the keychain, or in a file when there is none. -->
  <p class="foot" data-testid="servers-keys">
    <Icon name="lock" size={12} /><span>
      {servers.view.tokensInFile ? t('servers.settings.tokensInFile') : t('servers.settings.tokensInKeychain')}
    </span>
  </p>
{/if}

<!-- A server's backup opened on this computer (ESC-35): here too, for a server that is gone. -->
{#if !served && listed}
  <Group title={t('spaces.backup.openGroup')} data-testid="servers-backups">
    <OpenBackup />
  </Group>
{/if}

{#if policies.length && listed}
  <Group title={t('spaces.policies.title')}>
    <ul class="list">
      {#each policies as r (r.key)}
        <li class="lockrow" data-testid="server-policy" data-key={r.key}>
          <b>{r.title}</b>
          <span class="lk"><Icon name="lock" size={12} />{lockLine(r.by)}</span>
          <span class="d">{r.text}</span>
        </li>
      {/each}
    </ul>
  </Group>
{/if}

<style>
  .list {
    display: grid;
    margin: 12px 0 0;
    padding: 0;
    list-style: none;
  }
  .srow {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 6px 12px;
    align-items: center;
    padding: 12px 0;
    border-top: 1px solid var(--line);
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
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    overflow: visible;
    white-space: normal;
    overflow-wrap: anywhere;
    text-wrap: pretty;
  }
  .pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    color: var(--soft);
    box-shadow: inset 0 0 0 1px var(--line-2);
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
  .acts {
    display: flex;
    flex: none;
    gap: 8px;
    align-items: center;
    justify-content: flex-end;
  }
  .acts .btn {
    white-space: nowrap;
  }
  .danger {
    color: var(--del);
  }
  .danger-bg {
    background: var(--del);
  }
  /* Asked under the row it removes, aligned with its name. */
  .confirm {
    grid-column: 2 / -1;
    display: grid;
    gap: 8px;
    margin-top: 6px;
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
  .confirm .acts {
    justify-content: flex-start;
  }
  .none {
    margin: 12px 0 0;
    color: var(--muted);
    font-size: 12.5px;
  }

  .foot {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 14px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .foot :global(svg) {
    flex: none;
  }
  /* No server yet: what one is, and the gesture right beside it. */
  .empty {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 14px;
    align-items: center;
    margin-top: 14px;
    padding: 16px;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .ic {
    display: grid;
    align-self: start;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    color: var(--soft);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .what {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .what b {
    font-weight: 620;
  }
  .what p {
    max-width: 62ch;
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .lockrow {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    align-items: baseline;
    padding: 10px 0;
    border-top: 1px solid var(--line);
    color: var(--muted);
  }
  .lockrow b {
    color: var(--soft);
    font-weight: 620;
  }
  .lk {
    display: inline-flex;
    gap: 5px;
    align-items: center;
    font-size: 12px;
    font-weight: 600;
  }
  .d {
    font-size: 12px;
  }
  /* A narrow window: the gestures go under the server, the empty state's button under its text. */
  @container settings (max-width: 560px) {
    .srow {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .srow > .acts {
      grid-column: 2;
      justify-content: flex-start;
    }
    .empty {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .empty > .acts {
      grid-column: 2;
      justify-self: start;
    }
  }
</style>

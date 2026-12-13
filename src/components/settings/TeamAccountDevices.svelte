<script lang="ts">
  // Réglages › Serveurs, « Serveurs d’équipe » (ESC-867, MT-8): the account this device has on each team server it is
  // in. « Ajouter un appareil à mon compte » shows one short code for every team of the account; the new device types
  // it, its six words come back to be compared, and « Les mots sont les mêmes » lets it into each team at once (a
  // commit « ses propres appareils » per team). « Appareils du compte » lists the account's devices, each but this one
  // with « Retirer »: out of every team, refused by the server. « Rejoindre mon compte par un code » is the new
  // device's side: the server's address and the code, then the six words to tell the other device.
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import {
    errorText,
    teams,
    teamsApi,
    type AccountJoinView,
    type AccountPairView,
    type ServerAccountView,
  } from '../../lib/teams.svelte';
  import Group from './Group.svelte';

  $effect(() => {
    if (!teams.loaded) void teams.load();
  });

  /** The team servers this device is in, each with its teams here. */
  const hosts = $derived.by(() => {
    const by = new Map<string, string[]>();
    for (const team of teams.list) {
      if (!team.joined || team.legacy) continue;
      by.set(team.server, [...(by.get(team.server) ?? []), team.name]);
    }
    return [...by].map(([host, names]) => ({ host, names }));
  });

  let pairing = $state<AccountPairView | null>(null);
  let devices = $state<ServerAccountView | null>(null);
  let removing = $state<string | null>(null);
  let busy = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  function stop() {
    if (timer) clearInterval(timer);
    timer = null;
  }

  $effect(() => stop);

  async function step() {
    if (!pairing) return;
    try {
      pairing = await teamsApi.accountPairStep(pairing.server);
      if (pairing.state !== 'waiting' && pairing.state !== 'sent') stop();
    } catch (e) {
      stop();
      app.toast(errorText(e), 'error');
    }
  }

  async function start(host: string) {
    devices = null;
    busy = true;
    try {
      pairing = await teamsApi.accountPairStart(host);
      stop();
      timer = setInterval(() => void step(), 1000);
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  async function cancel() {
    stop();
    const p = pairing;
    pairing = null;
    if (p && p.state !== 'admitted' && p.state !== 'refused') await teamsApi.accountPairCancel(p.server).catch(() => {});
  }

  async function admit() {
    if (!pairing) return;
    busy = true;
    try {
      pairing = await teamsApi.accountPairAdmit(pairing.server, pairing.words);
      await teams.load();
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  async function refuse() {
    if (!pairing) return;
    busy = true;
    try {
      pairing = await teamsApi.accountPairRefuse(pairing.server);
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  async function showDevices(host: string) {
    await cancel();
    try {
      devices = await teamsApi.serverAccount(host);
    } catch (e) {
      app.toast(errorText(e), 'error');
    }
  }

  async function remove(device: string) {
    if (!devices) return;
    busy = true;
    try {
      devices = await teamsApi.accountRemoveDevice(devices.server, device);
      removing = null;
      app.toast(t('servers.teamAccount.removed'), 'ok');
      await teams.load();
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  // The new device's side.
  let address = $state('');
  let code = $state('');
  let joined = $state<AccountJoinView | null>(null);

  async function join(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      joined = await teamsApi.accountJoin(address.trim(), code.trim());
      code = '';
      await teams.load();
    } catch (err) {
      app.toast(errorText(err), 'error');
    } finally {
      busy = false;
    }
  }

  const short = (id: string) => id.slice(0, 8);
</script>

<Group title={t('servers.teamAccount.title')} note={t('servers.teamAccount.note')} data-testid="team-account">
  {#if hosts.length}
    <ul class="list">
      {#each hosts as h (h.host)}
        <li class="row" data-testid="team-account-host">
          <div class="main">
            <b class="mono">{h.host}</b>
            <span class="l2">{t('servers.teamAccount.teams', { names: h.names.join(', ') })}</span>
          </div>
          <div class="acts">
            <button class="btn" disabled={busy} onclick={() => void showDevices(h.host)} data-testid="team-account-devices">
              {t('servers.teamAccount.devices')}
            </button>
            <button class="btn primary" disabled={busy} onclick={() => void start(h.host)} data-testid="team-account-add">
              {t('servers.teamAccount.add')}
            </button>
          </div>

          {#if pairing?.server === h.host}
            {@const p = pairing}
            <div class="panel" data-testid="team-account-pairing" data-state={p.state}>
              {#if p.state === 'waiting' || p.state === 'sent'}
                <p>{t('servers.teamAccount.codeText', { host: h.host })}</p>
                <span class="code mono" data-testid="team-account-code">{p.code}</span>
                <p class="muted">
                  {p.state === 'sent' ? t('servers.teamAccount.sent') : t('servers.teamAccount.waiting')}
                </p>
              {:else if p.state === 'words'}
                <p>{t('servers.teamAccount.wordsText', { count: p.teams })}</p>
                <ol class="words" data-testid="team-account-words">
                  {#each p.words as w, i (i)}<li class="mono">{w}</li>{/each}
                </ol>
                <div class="acts">
                  <button class="btn" disabled={busy} onclick={() => void refuse()}>{t('servers.teamAccount.differ')}</button>
                  <button class="btn primary" disabled={busy} onclick={() => void admit()} data-testid="team-account-admit">
                    {t('servers.teamAccount.same')}
                  </button>
                </div>
              {:else if p.state === 'admitted'}
                <p data-testid="team-account-admitted">{t('servers.teamAccount.admitted', { count: p.teams })}</p>
              {:else if p.state === 'refused'}
                <p>{t('servers.teamAccount.refused')}</p>
              {:else}
                <p>{t('servers.teamAccount.wrongCode')}</p>
              {/if}
              <div class="acts">
                <button class="btn ghost" onclick={() => void cancel()}>
                  {p.state === 'waiting' || p.state === 'sent' || p.state === 'words' ? t('common.cancel') : t('common.close')}
                </button>
              </div>
            </div>
          {/if}

          {#if devices?.server === h.host}
            {@const d = devices}
            <div class="panel" data-testid="team-account-device-list">
              <ul class="devs">
                {#each d.devices as id (id)}
                  <li data-testid="team-account-device">
                    <span class="mono">{short(id)}</span>
                    {#if id === d.me}
                      <span class="muted">{t('servers.teamAccount.thisDevice')}</span>
                    {:else if removing === id}
                      <span class="muted">{t('servers.teamAccount.removeText')}</span>
                      <button class="btn" onclick={() => (removing = null)}>{t('common.cancel')}</button>
                      <button class="btn primary danger-bg" disabled={busy} onclick={() => void remove(id)}>
                        {t('servers.teamAccount.remove')}
                      </button>
                    {:else}
                      <button class="btn ghost danger" onclick={() => (removing = id)} data-testid="team-account-remove">
                        {t('servers.teamAccount.remove')}
                      </button>
                    {/if}
                  </li>
                {/each}
              </ul>
              <div class="acts">
                <button class="btn ghost" onclick={() => (devices = null)}>{t('common.close')}</button>
              </div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <form class="join" onsubmit={join} data-testid="team-account-join">
    <b>{t('servers.teamAccount.joinTitle')}</b>
    <p class="muted">{t('servers.teamAccount.joinText')}</p>
    <div class="fields">
      <input
        class="input"
        bind:value={address}
        placeholder={t('servers.teamAccount.addressHint')}
        aria-label={t('servers.teamAccount.address')}
      />
      <input class="input mono" bind:value={code} placeholder={t('servers.teamAccount.codeHint')} aria-label={t('servers.teamAccount.code')} />
      <button class="btn primary" type="submit" disabled={busy || !address.trim() || !code.trim()}>
        {t('servers.teamAccount.join')}
      </button>
    </div>
    {#if joined}
      <div class="panel" data-testid="team-account-joined">
        <p>{t('servers.teamAccount.joinedText', { count: joined.teams.length, pins: joined.pins })}</p>
        <ol class="words">
          {#each joined.words as w, i (i)}<li class="mono">{w}</li>{/each}
        </ol>
      </div>
    {/if}
  </form>
</Group>

<style>
  .list {
    display: grid;
    margin: 12px 0 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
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
  .l2,
  .muted {
    color: var(--muted);
    font-size: 12px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .row > .acts {
    justify-content: flex-end;
  }
  .panel {
    grid-column: 1 / -1;
    display: grid;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .panel p {
    max-width: 64ch;
    margin: 0;
    line-height: 1.5;
  }
  .code {
    font-size: 22px;
    font-weight: 650;
    letter-spacing: 0.08em;
  }
  .words {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, max-content));
    gap: 4px 18px;
    margin: 0;
    padding-left: 20px;
  }
  .devs {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .devs li {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .danger {
    color: var(--del);
  }
  .danger-bg {
    background: var(--del);
  }
  .join {
    display: grid;
    gap: 6px;
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .join p {
    margin: 0;
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .fields .input {
    flex: 1 1 180px;
    min-width: 0;
  }
</style>

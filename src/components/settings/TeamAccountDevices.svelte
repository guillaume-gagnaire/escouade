<script lang="ts">
  // Réglages › Serveurs, under « Serveurs d’équipe » (ESC-867, MT-8): the account this device has on a team server. The
  // menu « … » of a server (TeamServers) asks « Ajouter un appareil à mon compte », which shows one short code for every
  // team of the account; the new device types it, its six words come back to be compared, and « Les mots sont les
  // mêmes » lets it into each team at once (a commit « ses propres appareils » per team). « Appareils du compte » lists
  // the account's devices, each but this one with « Retirer »: out of every team, refused by the server. « Rejoindre
  // mon compte par un code » is the new device's side: the server's address and the code, then the six words to tell
  // the other device. Refused, given up (the window closed, the page left) or out of time, the new device is taken out
  // of the account (ESC-909): the panel says so, or that the server does not answer and it will be done.
  import { onDestroy } from 'svelte';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import {
    accountAsk,
    errorText,
    teams,
    teamsApi,
    type AccountJoinView,
    type AccountPairView,
    type ServerAccountView,
  } from '../../lib/teams.svelte';

  // What the new device's entry gave, kept by the page: the first server of a computer changes the page around this one.
  let { joined = $bindable(null) }: { joined?: AccountJoinView | null } = $props();

  // A gesture asked from a server's menu.
  let seen = 0;
  $effect(() => {
    const n = accountAsk.n;
    if (n === seen || !accountAsk.host) return;
    seen = n;
    if (accountAsk.what === 'add') void start(accountAsk.host);
    else if (accountAsk.what === 'devices') void showDevices(accountAsk.host);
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

  // The page left is the window closed: the code is given up.
  onDestroy(() => void cancel());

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
    if (p && ['waiting', 'sent', 'words'].includes(p.state)) await teamsApi.accountPairCancel(p.server).catch(() => {});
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
  /** The form unfolded: by the person, and while it has the six words to show. */
  let opened = $state(false);
  $effect(() => {
    if (joined) opened = true;
  });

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

<div class="account" data-testid="team-account">
  {#if pairing}
    {@const p = pairing}
    <div class="panel" data-testid="team-account-pairing" data-state={p.state}>
      <b>{t('servers.teamAccount.add')} · <span class="mono">{p.server}</span></b>
      {#if p.state === 'waiting' || p.state === 'sent'}
        <p>{t('servers.teamAccount.codeText', { host: p.server })}</p>
        <span class="code mono" data-testid="team-account-code">{p.code}</span>
        <p class="muted">{p.state === 'sent' ? t('servers.teamAccount.sent') : t('servers.teamAccount.waiting')}</p>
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
      {:else if p.owed}
        <p role="status" data-testid="team-account-owed">{t('servers.teamAccount.owed')}</p>
      {:else if p.state === 'refused'}
        <p role="status" data-testid="team-account-refused">{t('servers.teamAccount.refused')}</p>
      {:else if p.state === 'expired'}
        <p role="status" data-testid="team-account-expired">{t('servers.teamAccount.expired')}</p>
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

  {#if devices}
    {@const d = devices}
    <div class="panel" data-testid="team-account-device-list">
      <b>{t('servers.teamAccount.devices')} · <span class="mono">{d.server}</span></b>
      <!-- What an owner names an operator by (MT-10): this account's own id. -->
      <p data-testid="team-account-id">
        {t('teamServer.account.id')} : <code class="mono">{d.account}</code>
        <span class="muted">{t('teamServer.account.hint')}</span>
      </p>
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
              {#if d.pending?.includes(id)}<span class="muted">{t('servers.teamAccount.pendingDevice')}</span>{/if}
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

  <details class="join" bind:open={opened} data-testid="team-account-join-open">
    <summary>{t('servers.teamAccount.joinTitle')}</summary>
    <form onsubmit={join} data-testid="team-account-join">
      <p class="muted">{t('servers.teamAccount.joinText')}</p>
      <div class="fields">
        <input
          class="input"
          bind:value={address}
          placeholder={t('servers.teamAccount.addressHint')}
          aria-label={t('servers.teamAccount.address')}
        />
        <input
          class="input mono"
          bind:value={code}
          placeholder={t('servers.teamAccount.codeHint')}
          aria-label={t('servers.teamAccount.code')}
        />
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
  </details>
</div>

<style>
  .account {
    display: grid;
    gap: 10px;
    margin-top: 12px;
  }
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
  .panel {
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
  .join summary {
    cursor: pointer;
    color: var(--soft);
    font-size: 12.5px;
  }
  .join form {
    display: grid;
    gap: 6px;
    margin-top: 8px;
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

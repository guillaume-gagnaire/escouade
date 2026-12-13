<script lang="ts">
  // Réglages de l'espace › Appareils (ESC-539, docs/SERVER-UX.md § 2 step 8, S5, design `b-appareils`): the devices
  // paired to the server the window is on — this computer marked, its « Se déconnecter » being « Retirer » of
  // Réglages › Serveurs (S15) —, removing another one (its connections close within two seconds) with the devices
  // paired from it, said before (SR1-02). Each device says its scope (ESC-570): a computer, or a phone. « Créer un code »
  // pairs a computer, « Appairer un téléphone » shows a phone's QR code (MO-4): the server gives them to a computer's
  // connection alone, never to a phone's. Read from the server, through the window's own connection: nothing of it is
  // this computer's. Each gesture asks a confirmation and the server journals it (ESC-1): no terminal after the setup.
  import { connection } from '../../lib/connection.svelte';
  import { fDate } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import Icon from '../Icon.svelte';
  import PairQr from './PairQr.svelte';

  interface Device {
    id: string;
    name: string;
    createdAt: number;
    lastSeen?: number | null;
    pairedBy?: string | null;
    /** What it may call (ESC-570): `computer` when the server does not say (before the scopes). */
    scope?: 'computer' | 'phone';
  }

  const server = $derived(connection.server);
  let devices = $state<Device[] | null>(null);
  let failed = $state('');
  let confirm = $state<Device | null>(null);
  let busy = $state(false);
  let code = $state<{ code: string; expiresAt: number; fingerprint?: string } | null>(null);
  /** « Créer un code » asked: it waits for its confirmation (ESC-1), the server journals it. */
  let confirmCode = $state(false);

  async function makeCode() {
    confirmCode = false;
    try {
      code = await invoke<{ code: string; expiresAt: number; fingerprint?: string }>('remote_pair_code');
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  const isPhone = (d: Device) => d.scope === 'phone';

  async function load() {
    try {
      devices = await invoke<Device[]>('remote_devices');
      failed = '';
    } catch (e) {
      failed = String(e);
    }
  }

  $effect(() => {
    if (server) void load();
  });

  /** This computer, as the server knows it: by the name it was paired under. */
  const mine = (d: Device) => !!server && d.name === server.device;

  /** The devices paired from `d`, and from them: the server revokes them with it. */
  function bornOf(d: Device): Device[] {
    const all = devices ?? [];
    const found: Device[] = [];
    const from = [d.id];
    while (from.length) {
      const parent = from.pop();
      for (const x of all)
        if (x.pairedBy === parent && x.id !== d.id && !found.includes(x)) {
          found.push(x);
          from.push(x.id);
        }
    }
    return found;
  }

  const nameOf = (id: string) => devices?.find((x) => x.id === id)?.name;

  async function revoke(d: Device) {
    confirm = null;
    busy = true;
    try {
      // Who asks is the window's connection, as the server knows it: never said by the window (SR1-02).
      const born = bornOf(d).length;
      await invoke<boolean>('remote_device_revoke', { id: d.id });
      const name = server?.name ?? '';
      app.toast(
        born
          ? t('spaces.devices.revokedWith', { device: d.name, count: born, name })
          : t('spaces.devices.revoked', { device: d.name, name }),
        'ok',
      );
      await load();
    } catch (e) {
      app.toast(String(e), 'error');
    } finally {
      busy = false;
    }
  }
</script>

{#if !server}
  <p class="empty">{t('spaces.devices.unavailable')}</p>
{:else}
  <p class="intro">{t('spaces.devices.intro', { name: server.name, host: server.host })}</p>
  {#if failed}<p class="err" role="alert">{failed}</p>{/if}
  {#if devices}
    <ul class="list" aria-label={t('spaces.devices.title')}>
      {#each devices as d (d.id)}
        <li class="drow" data-testid="device-row">
          <span class="ic" aria-hidden="true"><Icon name={isPhone(d) ? 'phone' : 'monitor'} size={15} /></span>
          <div class="main">
            <div class="l1">
              <b>{d.name}</b>
              {#if mine(d)}<span class="mine">{t('spaces.devices.thisOne')}</span>{/if}
              <span
                class="scope"
                class:phone={isPhone(d)}
                data-testid="device-scope"
                use:tip={isPhone(d) ? t('spaces.devices.scopePhoneDesc') : t('spaces.devices.scopeComputerDesc')}
              >
                {isPhone(d) ? t('spaces.devices.scopePhone') : t('spaces.devices.scopeComputer')}
              </span>
            </div>
            <span class="l2">
              {d.lastSeen ? t('spaces.devices.seen', { date: fDate(d.lastSeen) }) : t('spaces.devices.never')} · {t(
                'spaces.devices.added',
                {
                  date: fDate(d.createdAt),
                },
              )}{#if d.pairedBy && nameOf(d.pairedBy)}{' · '}{t('spaces.devices.pairedFrom', {
                  device: nameOf(d.pairedBy) ?? '',
                })}{/if}
            </span>
          </div>
          {#if mine(d)}
            <button class="btn" onclick={() => (app.modal = { kind: 'settings', page: 'servers' })}>
              {t('spaces.devices.disconnect')}
            </button>
          {:else}
            <button class="btn ghost danger" disabled={busy} onclick={() => (confirm = d)}>{t('spaces.devices.revoke')}</button>
          {/if}
        </li>
      {:else}
        <li class="empty">{t('spaces.devices.none')}</li>
      {/each}
    </ul>
  {/if}
  {#if confirm}
    {@const c = confirm}
    <div class="confirm" role="alertdialog" aria-label={t('spaces.devices.revokeTitle', { device: c.name, name: server.name })}>
      <b>{t('spaces.devices.revokeTitle', { device: c.name, name: server.name })}</b>
      <p>{t('spaces.devices.revokeText')}</p>
      {#if bornOf(c).length}
        {@const born = bornOf(c)}
        <p data-testid="device-born">
          {t('spaces.devices.revokeAlso', { count: born.length, names: born.map((x) => x.name).join(', ') })}
        </p>
      {/if}
      <div class="acts">
        <button class="btn" onclick={() => (confirm = null)}>{t('common.cancel')}</button>
        <button class="btn primary danger-bg" onclick={() => void revoke(c)}>{t('spaces.devices.revoke')}</button>
      </div>
    </div>
  {/if}
  <div class="pair">
    <div>
      <b>{t('spaces.devices.pairTitle')}</b>
      <p>{t('spaces.devices.pairText')}</p>
      <div class="acts">
        <button class="btn" disabled={confirmCode} onclick={() => (confirmCode = true)}>
          <Icon name="key" size={12} />{t('spaces.devices.makeCode')}
        </button>
      </div>
      {#if confirmCode}
        <div class="confirm" role="alertdialog" aria-label={t('spaces.devices.makeCodeTitle')}>
          <b>{t('spaces.devices.makeCodeTitle')}</b>
          <p>{t('spaces.devices.makeCodeText')}</p>
          <div class="acts">
            <button class="btn" onclick={() => (confirmCode = false)}>{t('common.cancel')}</button>
            <button class="btn primary" onclick={() => void makeCode()}>{t('spaces.devices.makeCodeConfirm')}</button>
          </div>
        </div>
      {/if}
      {#if code}
        <p class="mono" data-testid="device-code">
          {t('spaces.devices.code', {
            code: code.code,
            time: new Date(code.expiresAt).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' }),
          })}
        </p>
        {#if code.fingerprint}
          <!-- The short fingerprint of the server's own certificate (ESC-874): the computer that types the code checks it. -->
          <p class="mono" data-testid="device-code-fingerprint">
            {t('spaces.devices.codeFingerprint', { fingerprint: code.fingerprint })}
          </p>
        {/if}
      {/if}
    </div>
  </div>
  <div class="pair">
    <div>
      <b>{t('spaces.devices.phoneTitle')}</b>
      <PairQr onpaired={() => void load()} />
    </div>
  </div>
{/if}

<style>
  .scope {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 6px;
    color: var(--muted);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .scope.phone {
    color: var(--teal-ink);
  }
  .mono {
    font-family: var(--mono);
  }
  .intro,
  .empty {
    margin: 0 0 8px;
    color: var(--soft);
    line-height: 1.5;
  }
  .list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .drow {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .ic {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .main {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .l1 {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .l1 b {
    font-weight: 620;
  }
  .l2 {
    color: var(--muted);
    font-size: 12px;
  }
  .mine {
    padding: 1px 7px;
    border-radius: 6px;
    color: var(--run);
    font-size: 11.5px;
    font-weight: 600;
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--run) 40%, transparent);
  }
  .danger {
    color: var(--del);
  }
  .danger-bg {
    background: var(--del);
  }
  .err {
    color: var(--del);
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p,
  .pair p {
    margin: 0;
    color: var(--soft);
  }
  .acts {
    display: flex;
    gap: 8px;
  }
  .pair {
    display: flex;
    gap: 16px;
    align-items: center;
    justify-content: space-between;
    padding: 14px 0;
    border-top: 1px solid var(--line);
  }
  .pair > div {
    display: grid;
    gap: 4px;
  }
</style>

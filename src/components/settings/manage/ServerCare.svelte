<script lang="ts">
  // The care of a team server in « Gérer le serveur » (MT-10): its version and its update, its backup into a file of this
  // computer (never the certificate's private key) and its restoration on a new server (the owner's), « Renouveler le
  // certificat », then what the deployment sets, shown and never changed here, with the server's audit key.
  import { onDestroy, onMount } from 'svelte';
  import { basename, fDate, fSize, fWhen } from '../../../lib/format';
  import { t } from '../../../lib/i18n';
  import { pickHere, pickSaveHere } from '../../../lib/poste/say';
  import { app } from '../../../lib/state.svelte';
  import {
    BACKUP_EXTENSION,
    backupName,
    serverManageApi,
    type ServerManageView,
    type ServerTransfer,
    type ServerUpdate,
  } from '../../../lib/team-server-manage';
  import { errorText } from '../../../lib/teams.svelte';
  import Icon from '../../Icon.svelte';
  import Group from '../Group.svelte';
  import Row from '../Row.svelte';

  let { view, onread }: { view: ServerManageView; onread: () => Promise<void> } = $props();

  const owner = $derived(view.role === 'owner');
  const s = $derived(view.setup);

  // === The version ===
  let update = $state<ServerUpdate | null>(null);
  let updateFailed = $state('');
  let updating = $state(false);
  onMount(async () => {
    try {
      update = await serverManageApi.update(view.server);
    } catch (e) {
      updateFailed = errorText(e);
    }
  });
  const versionLine = $derived.by(() => {
    const version = s.version;
    if (!update?.latest) return t('teamServer.version.unknown', { version });
    return update.newer && update.latest !== version
      ? t('teamServer.version.newer', { version, latest: update.latest })
      : t('teamServer.version.upToDate', { version });
  });
  const versionHint = $derived.by(() => {
    if (updateFailed) return t('teamServer.version.failed', { why: updateFailed });
    if (!update) return t('teamServer.version.checking');
    if (update.error) return t('teamServer.version.failed', { why: update.error });
    const latest = update.latest ?? '';
    if (updating) return t('teamServer.version.updating', { latest });
    if (!update.newer || latest === s.version) return '';
    if (update.restarts) return t('teamServer.version.restarts', { latest });
    switch (update.way) {
      case 'staged':
        return t('teamServer.version.staged', { latest });
      case 'image':
        return t('teamServer.version.image');
      case 'coolify':
        return t('teamServer.version.coolify');
      case 'none':
        return t('teamServer.version.manual', { latest });
      case 'program':
        return '';
    }
  });
  async function doUpdate() {
    updating = true;
    try {
      update = await serverManageApi.updateTo(view.server, update?.latest ?? null);
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      updating = false;
    }
  }

  // === The backup and the restoration ===
  let transfer = $state<ServerTransfer | null>(null);
  let restoring = $state<string | null>(null);
  let said = $state('');
  let failed = $state('');
  let running = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;
  function stop() {
    if (timer) clearInterval(timer);
    timer = null;
  }
  onDestroy(stop);
  const filters = () => [{ name: t('teamServer.backup.filter'), extensions: [BACKUP_EXTENSION] }];

  async function move(f: () => Promise<ServerTransfer>, done: (x: ServerTransfer) => string) {
    running = true;
    said = '';
    failed = '';
    stop();
    timer = setInterval(() => void serverManageApi.transfer(view.server).then((x) => (transfer = x)), 400);
    try {
      const x = await f();
      await onread();
      said = done(x);
    } catch (e) {
      failed = errorText(e);
    } finally {
      stop();
      transfer = null;
      running = false;
    }
  }
  async function backup() {
    const path = await pickSaveHere({
      title: t('teamServer.backup.pickSave'),
      defaultPath: backupName(view.server),
      filters: filters(),
    });
    if (!path) return;
    await move(
      () => serverManageApi.backup(view.server, path),
      (x) => t('teamServer.backup.done', { path, size: fSize(x.size) }),
    );
  }
  async function pickRestore() {
    restoring = await pickHere({ title: t('teamServer.backup.pick'), filters: filters() });
  }
  async function restore(path: string) {
    restoring = null;
    await move(
      () => serverManageApi.restore(view.server, path),
      (x) => t('teamServer.backup.restored', { count: x.teams }),
    );
  }
  const moving = $derived.by(() => {
    if (!running) return '';
    if (transfer?.step === 'moving') return t('teamServer.backup.moving', { moved: fSize(transfer.moved), size: fSize(transfer.size) });
    return t(transfer?.what === 'restore' ? 'teamServer.backup.applying' : 'teamServer.backup.server');
  });

  // === The certificate ===
  let renewing = $state(false);
  let certBusy = $state(false);
  let renewed = $state(false);
  async function renew() {
    renewing = false;
    certBusy = true;
    renewed = false;
    try {
      await serverManageApi.rotate(view.server);
      renewed = true;
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      certBusy = false;
    }
    await onread();
  }

  /** A word of the server's configuration, said; one this version does not know, as it is. */
  const WORDS = {
    tls: { own: 'teamServer.setup.tlsOwn', public: 'teamServer.setup.tlsPublic', none: 'teamServer.setup.noTls' },
    base: { sqlite: 'teamServer.setup.sqlite', postgres: 'teamServer.setup.postgres' },
    store: { disk: 'teamServer.setup.disk', s3: 'teamServer.setup.s3' },
    ip: { full: 'teamServer.setup.ipFull', truncated: 'teamServer.setup.ipCut', off: 'teamServer.setup.ipOff' },
  } as const;
  function wordOf(of: keyof typeof WORDS, value: string): string {
    const key = (WORDS[of] as Partial<Record<string, Parameters<typeof t>[0]>>)[value];
    return key ? t(key) : value;
  }

  const auditKey = $derived(view.auditKey ? `${view.auditKey.emitter} ${view.auditKey.publicKey}` : '');
  async function copyKey() {
    await navigator.clipboard.writeText(auditKey).catch(() => {});
    app.toast(t('teamServer.setup.keyCopied'), 'info');
  }
</script>

<Group title={t('teamServer.version.title')} data-testid="server-version">
  <Row label={versionLine} desc={versionHint}>
    {#if update?.newer && update.way === 'program' && !update.restarts}
      <button class="btn primary" disabled={updating} onclick={() => void doUpdate()} data-testid="server-update">
        {t('teamServer.version.update')}
      </button>
    {/if}
  </Row>
</Group>

<Group title={t('teamServer.backup.title')} data-testid="server-team-backup">
  <Row
    label={s.backupAt ? t('teamServer.backup.last', { when: fWhen(s.backupAt * 1000, app.now) }) : t('teamServer.backup.never')}
    desc={owner ? t('teamServer.backup.holds') : t('teamServer.backup.ownerOnly')}
  >
    {#snippet extra()}
      {#if moving}<span class="line" role="status" data-testid="transfer-running">{moving}</span>{/if}
      {#if said}<span class="line ok" role="status" data-testid="transfer-done">{said}</span>{/if}
      {#if failed}<span class="line err" role="alert" data-testid="transfer-failed">{failed}</span>{/if}
      {#if restoring}
        {@const path = restoring}
        <div class="confirm" role="alertdialog" aria-label={t('teamServer.backup.restoreTitle', { file: basename(path) })}>
          <b>{t('teamServer.backup.restoreTitle', { file: basename(path) })}</b>
          <span>{t('teamServer.backup.restoreText')}</span>
          <span>{t('teamServer.backup.restoreLoss')}</span>
          <div class="acts">
            <button class="btn" onclick={() => (restoring = null)}>{t('common.cancel')}</button>
            <button class="btn primary" onclick={() => void restore(path)} data-testid="server-restore-go">
              {t('teamServer.backup.restoreGo')}
            </button>
          </div>
        </div>
      {/if}
    {/snippet}
    {#if owner}
      <!-- A backup is restored on a new server, without a team (§ 13). -->
      {#if !view.teams.length}
        <button class="btn" disabled={running} onclick={() => void pickRestore()} data-testid="server-restore">
          {t('teamServer.backup.restore')}
        </button>
      {/if}
      <button class="btn" disabled={running} onclick={() => void backup()} data-testid="server-backup-go">
        <Icon name="download" size={12} />{t('teamServer.backup.go')}
      </button>
    {/if}
  </Row>
</Group>

<Group title={t('teamServer.certificate.title')} data-testid="server-team-certificate">
  {#if s.certificate}
    <Row
      label={t('teamServer.certificate.fingerprint')}
      desc={s.certificateRenewed ? t('teamServer.certificate.renewedOn', { date: fDate(s.certificateRenewed * 1000) }) : ''}
    >
      {#snippet extra()}
        <code class="line mono" data-testid="server-team-fingerprint">{s.certificate}</code>
        {#if renewed}
          <span class="line ok" role="status" data-testid="server-renewed">{t('teamServer.certificate.renewed')}</span>
        {/if}
        {#if renewing}
          <div class="confirm" role="alertdialog" aria-label={t('teamServer.certificate.renewTitle')}>
            <b>{t('teamServer.certificate.renewTitle')}</b>
            <span>{t('teamServer.certificate.renewText')}</span>
            <div class="acts">
              <button class="btn" onclick={() => (renewing = false)}>{t('common.cancel')}</button>
              <button class="btn primary" onclick={() => void renew()} data-testid="server-renew-go">
                {t('teamServer.certificate.renew')}
              </button>
            </div>
          </div>
        {/if}
      {/snippet}
      {#if !renewing}
        <button class="btn" disabled={certBusy} onclick={() => (renewing = true)} data-testid="server-renew">
          <Icon name="refresh" size={12} />{t('teamServer.certificate.renew')}
        </button>
      {/if}
    </Row>
  {:else}
    <p class="plain">{s.tls ? t('teamServer.certificate.public') : t('teamServer.certificate.http')}</p>
  {/if}
</Group>

<Group title={t('teamServer.setup.title')} note={t('teamServer.setup.note')} data-testid="server-setup">
  <dl>
    {#if s.listen}
      <dt>{t('teamServer.setup.listen')}</dt>
      <dd class="mono">{s.listen}</dd>
    {/if}
    <dt>{t('teamServer.setup.tls')}</dt>
    <dd>{wordOf('tls', s.tls ?? 'none')}</dd>
    <dt>{t('teamServer.setup.proxy')}</dt>
    <dd>{s.behindProxy ? t('teamServer.setup.yes') : t('teamServer.setup.no')}</dd>
    <dt>{t('teamServer.setup.database')}</dt>
    <dd>{wordOf('base', s.database)}</dd>
    <dt>{t('teamServer.setup.files')}</dt>
    <dd>{wordOf('store', s.files)}{s.s3 ? ` · ${s.s3}` : ''}</dd>
    <dt>{t('teamServer.setup.audit')}</dt>
    <dd>{s.audit.length ? s.audit.join(', ') : t('teamServer.setup.noAudit')}</dd>
    <dt>{t('teamServer.setup.auditIp')}</dt>
    <dd>{wordOf('ip', s.auditIp)}</dd>
  </dl>
  {#if auditKey}
    <Row label={t('teamServer.setup.auditKey')} desc={t('teamServer.setup.auditKeyHint')}>
      {#snippet extra()}
        <code class="line mono" data-testid="server-audit-key">{auditKey}</code>
      {/snippet}
      <button class="btn" onclick={() => void copyKey()}>{t('teamServer.setup.copyKey')}</button>
    </Row>
  {/if}
</Group>

<style>
  .line {
    display: block;
    margin-top: 4px;
    color: var(--soft);
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .line.ok {
    color: var(--run);
  }
  .line.err {
    color: var(--del);
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin-top: 8px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .confirm b {
    color: var(--text);
    font-weight: 620;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .plain {
    margin: 10px 0 12px;
    color: var(--soft);
    font-size: 12.5px;
  }
  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 6px 20px;
    margin: 12px 0;
    font-size: 12.5px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>

<script lang="ts">
  // « Restaurer une sauvegarde… » (ESC-78, docs/REMOTE.md « Restaurer le serveur »): in Réglages › Général of a server's
  // space, a sealed backup put back on that server, without a terminal, when it is new (no project, no agent). The
  // server says first whether it takes one (`server_restore_check`); the gesture is confirmed by the passphrase and
  // « Choisir la sauvegarde et restaurer », then the file. This computer opens it (the passphrase stays here), the
  // window carries its blocks; the server checks the archive whole, writes it apart, then restarts on it. The window
  // waits for the connection to come back and says what was restored, or why it was undone.
  import { fDateTime, fSize } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { pickHere } from '../../lib/poste/say';
  import {
    EXTENSION,
    restore,
    restored,
    Stopped,
    type BackupCalls,
    type RestoreCheck,
    type RestoreOutcome,
    type RestoreReport,
  } from '../../lib/server-backup';
  import { invoke, local } from '../../lib/transport';
  import Row from './Row.svelte';

  let { name, disabled = false }: { name: string; disabled?: boolean } = $props();

  type Phase = 'idle' | 'form' | 'sending' | 'checking' | 'restarting';
  let phase = $state<Phase>('idle');
  let check = $state<RestoreCheck | null>(null);
  let passphrase = $state('');
  let total = $state(0);
  let sent = $state(0);
  let stopping = $state(false);
  let report = $state<RestoreReport | null>(null);
  let last = $state<RestoreOutcome | null>(null);
  let message = $state('');
  let failed = $state('');

  const calls: BackupCalls = {
    here: (cmd, args, options) => local(cmd, args as Record<string, unknown>, options),
    there: (cmd, args, options) => invoke(cmd, args, options),
  };

  const status = () => invoke<RestoreOutcome | null>('server_restore_status');

  // The last restoration of this server, as it ended.
  $effect(() => {
    status()
      .then((o) => (last = o && o.outcome !== 'switching' ? o : null))
      .catch(() => {});
  });

  const refusal = $derived.by(() => {
    if (!check) return '';
    if (check.pending) return t('spaces.restore.pending');
    if (!check.fresh) {
      const what = [t('spaces.restore.projects', { count: check.projects }), t('spaces.restore.agents', { count: check.agents })].join(
        ', ',
      );
      return t('spaces.restore.inUse', { what });
    }
    return '';
  });

  async function ask() {
    passphrase = '';
    message = '';
    failed = '';
    report = null;
    check = null;
    phase = 'form';
    try {
      check = await invoke<RestoreCheck>('server_restore_check');
    } catch (e) {
      failed = t('spaces.restore.failed', { error: String(e) });
      phase = 'idle';
    }
  }

  async function run() {
    if (!passphrase || refusal) return;
    const from = await pickHere({
      title: t('spaces.restore.pickTitle', { name }),
      filters: [{ name: t('spaces.backup.fileFilter'), extensions: [EXTENSION] }],
    });
    if (!from) return;
    const secret = passphrase;
    passphrase = '';
    sent = 0;
    total = 0;
    stopping = false;
    phase = 'sending';
    const since = Date.now();
    try {
      report = await restore(
        calls,
        from,
        secret,
        (n) => (sent = n),
        () => stopping,
        (r) => (total = r.size),
        () => (phase = 'checking'),
      );
    } catch (e) {
      phase = 'idle';
      if (e instanceof Stopped) message = t('spaces.restore.stopped');
      else failed = t('spaces.restore.failed', { error: String(e) });
      return;
    }
    // The server restarts on it: the connection comes back by itself.
    phase = 'restarting';
    const o = await restored(status, since);
    phase = 'idle';
    report = null;
    if (o) last = o;
    else failed = t('spaces.restore.noNews');
  }

  function outcomeText(o: RestoreOutcome): string {
    if (o.outcome === 'undone') return t('spaces.restore.undone', { when: fDateTime(o.at), error: o.error ?? '' });
    return t('spaces.restore.restored', {
      when: fDateTime(o.at),
      files: t('spaces.restore.files', { count: o.report.files }),
      projects: t('spaces.restore.projects', { count: o.report.projects }),
    });
  }
</script>

<Row label={t('spaces.restore.start')} desc={t('spaces.restore.desc')}>
  <button class="btn" disabled={disabled || phase !== 'idle'} onclick={() => void ask()} data-testid="restore-start"
    >{t('spaces.restore.start')}</button
  >
</Row>

{#if phase === 'form'}
  <div class="confirm" role="alertdialog" aria-label={t('spaces.restore.confirmTitle', { name })} data-testid="restore-form">
    <b>{t('spaces.restore.confirmTitle', { name })}</b>
    {#if !check}
      <p>{t('spaces.restore.checking')}</p>
    {:else if refusal}
      <p class="warn" data-testid="restore-refused">{refusal}</p>
      <div class="acts">
        <button class="btn" onclick={() => (phase = 'idle')}>{t('common.close')}</button>
      </div>
    {:else}
      <p>{t('spaces.restore.what')}</p>
      <p>{t('spaces.restore.switch')}</p>
      {#if !check.supervisor}<p class="warn" data-testid="restore-no-supervisor">{t('spaces.restore.noSupervisor')}</p>{/if}
      <input
        class="field"
        type="password"
        autocomplete="off"
        spellcheck="false"
        aria-label={t('spaces.backup.passphrase')}
        placeholder={t('spaces.backup.passphrase')}
        bind:value={passphrase}
        data-testid="restore-passphrase"
        onkeydown={(e) => e.key === 'Enter' && passphrase && (e.preventDefault(), void run())}
      />
      <div class="acts">
        <button class="btn" onclick={() => ((phase = 'idle'), (passphrase = ''))}>{t('common.cancel')}</button>
        <button class="btn primary" disabled={!passphrase} onclick={() => void run()} data-testid="restore-confirm"
          >{t('spaces.restore.confirm')}</button
        >
      </div>
    {/if}
  </div>
{/if}

{#if phase === 'sending' || phase === 'checking'}
  <div class="run" role="status" data-testid="restore-running">
    <span
      >{phase === 'checking'
        ? t('spaces.restore.checkingArchive')
        : t('spaces.restore.sent', { size: fSize(sent), total: fSize(total) })}</span
    >
    {#if phase === 'sending'}
      <button class="btn ghost" disabled={stopping} onclick={() => (stopping = true)}>{t('spaces.backup.stop')}</button>
    {/if}
  </div>
{/if}

{#if phase === 'restarting' && report}
  <p class="soft" role="status" data-testid="restore-restarting">
    {t('spaces.restore.ready', { files: t('spaces.restore.files', { count: report.files }) })}
  </p>
{/if}

{#if last && phase === 'idle'}
  <div class="result" role="status" data-testid="restore-done">
    <p class:warn={last.outcome === 'undone'}>{outcomeText(last)}</p>
    {#if last.outcome === 'restored'}
      {#if last.report.harnesses.length}<p>{t('spaces.restore.accounts', { names: last.report.harnesses.join(', ') })}</p>{/if}
      <p>{t('spaces.restore.install')}</p>
    {/if}
  </div>
{/if}
{#if message}<p class="soft" role="status">{message}</p>{/if}
{#if failed}<p class="err" role="alert" data-testid="restore-failed">{failed}</p>{/if}

<style>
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
  .result p {
    margin: 0;
    color: var(--soft);
  }
  .confirm .field {
    max-width: 340px;
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .run {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 12px;
    color: var(--soft);
    font-variant-numeric: tabular-nums;
  }
  .result {
    display: grid;
    gap: 4px;
    margin: 12px 0;
    overflow-wrap: anywhere;
  }
  .soft {
    margin: 8px 0;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .confirm .warn,
  .result .warn {
    color: var(--warn-ink);
  }
  .err {
    margin: 8px 0;
    color: var(--del);
  }
</style>

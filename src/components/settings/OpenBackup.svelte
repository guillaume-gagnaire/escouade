<script lang="ts">
  // « Ouvrir une sauvegarde… » (ESC-35): a server's sealed backup opened on this computer into its `tar.gz`, for its
  // restoration (the site's doc, « Restaurer »). In Réglages › Général of a server's space, beside « Sauvegarder… », and
  // in Réglages › Serveurs, for a server that is gone. Its passphrase never leaves this computer.
  import { fSize } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { siteUrl } from '../../lib/links';
  import { openOutside, pickHere, pickSaveHere } from '../../lib/poste/say';
  import { EXTENSION, openBackup, openedName } from '../../lib/server-backup';
  import { local } from '../../lib/transport';
  import Row from './Row.svelte';

  let { disabled = false }: { disabled?: boolean } = $props();

  let asking = $state(false);
  let passphrase = $state('');
  let opened = $state('');
  let failed = $state('');

  function start() {
    passphrase = '';
    opened = '';
    failed = '';
    asking = true;
  }

  async function open() {
    if (!passphrase) return;
    const filters = [{ name: t('spaces.backup.fileFilter'), extensions: [EXTENSION] }];
    const from = await pickHere({ title: t('spaces.backup.openTitle'), filters });
    if (!from) return;
    const to = await pickSaveHere({
      title: t('spaces.backup.openTitle'),
      defaultPath: openedName(from),
      filters: [{ name: t('spaces.backup.archiveFilter'), extensions: ['gz'] }],
    });
    if (!to) return;
    const secret = passphrase;
    passphrase = '';
    try {
      const s = await openBackup({ here: (cmd, args) => local(cmd, args as Record<string, unknown>) }, from, to, secret);
      opened = t('spaces.backup.opened', { path: s.path, size: fSize(s.bytes) });
      asking = false;
    } catch (e) {
      failed = t('spaces.backup.openFailed', { error: String(e) });
    }
  }
</script>

<Row label={t('spaces.backup.open')} desc={t('spaces.backup.openDesc')}>
  <div class="acts">
    <button class="btn ghost" onclick={() => void openOutside(siteUrl() + t('spaces.backup.restoreDoc'))}>
      {t('spaces.backup.howRestore')}
    </button>
    <button class="btn" disabled={disabled || asking} onclick={start} data-testid="backup-open">{t('spaces.backup.open')}</button>
  </div>
</Row>
{#if asking}
  <div class="confirm" role="dialog" aria-label={t('spaces.backup.openTitle')}>
    <b>{t('spaces.backup.openTitle')}</b>
    <input
      class="field"
      type="password"
      autocomplete="off"
      spellcheck="false"
      aria-label={t('spaces.backup.passphrase')}
      placeholder={t('spaces.backup.passphrase')}
      bind:value={passphrase}
      data-testid="backup-open-passphrase"
      onkeydown={(e) => e.key === 'Enter' && passphrase && (e.preventDefault(), void open())}
    />
    {#if failed}<p class="err" role="alert">{failed}</p>{/if}
    <div class="acts">
      <button class="btn" onclick={() => ((asking = false), (passphrase = ''))}>{t('common.cancel')}</button>
      <button class="btn primary" disabled={!passphrase} onclick={() => void open()}>{t('spaces.backup.openConfirm')}</button>
    </div>
  </div>
{/if}
{#if opened}<p class="soft" role="status" data-testid="backup-opened">{opened}</p>{/if}

<style>
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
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
  .confirm .field {
    max-width: 340px;
  }
  .soft {
    margin: 8px 0 0;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .err {
    margin: 0;
    color: var(--del);
  }
</style>

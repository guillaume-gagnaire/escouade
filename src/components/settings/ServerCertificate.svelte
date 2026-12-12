<script lang="ts">
  // Réglages › Général of a space reached by its https address (EX-3, ESC-875, docs/TEAM-MULTI.md § 4.5): the server's
  // own certificate, pinned on this computer, and « Renouveler le certificat » (EX-0's signed rotation, asked by this
  // computer's key, a computer's alone). The new certificate is signed by the old key: this computer follows it without
  // asking, and every other device of the server does as well at its next connection. A public certificate (a domain
  // behind Coolify's proxy) has nothing to renew here: its authority does it.
  import { t } from '../../lib/i18n';
  import { loadServers, rotateCertificate } from '../../lib/servers.svelte';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';
  import Row from './Row.svelte';

  let { id, name, fingerprint }: { id: string; name: string; fingerprint: string } = $props();
  let shown = $state('');
  let confirming = $state(false);
  let busy = $state(false);
  let failed = $state('');
  let renewed = $state(false);
  const current = $derived(shown || fingerprint);

  async function renew() {
    confirming = false;
    busy = true;
    failed = '';
    try {
      shown = await rotateCertificate(id);
      renewed = true;
      void loadServers();
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<Group title={t('spaces.certificate.title', { name })} data-testid="server-certificate">
  <Row label={t('spaces.certificate.pinned')} desc={t('spaces.certificate.pinnedDesc')}>
    {#snippet extra()}
      <code class="fp" data-testid="server-certificate-fingerprint">{current}</code>
      {#if confirming}
        <div class="confirm" role="group" aria-label={t('spaces.certificate.confirmTitle', { name })}>
          <b>{t('spaces.certificate.confirmTitle', { name })}</b>
          <span>{t('spaces.certificate.confirmText')}</span>
          <div class="acts">
            <button class="btn primary" onclick={() => void renew()} data-testid="server-certificate-confirm">
              {t('spaces.certificate.confirm')}
            </button>
            <button class="btn" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
          </div>
        </div>
      {/if}
      {#if renewed}<span class="ok" role="status" data-testid="server-certificate-renewed">{t('spaces.certificate.renewed')}</span>{/if}
      {#if failed}<span class="err" role="alert">{failed}</span>{/if}
    {/snippet}
    {#if !confirming}
      <button class="btn" disabled={busy} onclick={() => (confirming = true)} data-testid="server-certificate-renew">
        <Icon name="refresh" size={12} />{busy ? t('spaces.certificate.renewing') : t('spaces.certificate.renew')}
      </button>
    {/if}
  </Row>
</Group>

<style>
  .fp {
    display: block;
    margin-top: 6px;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--code-fg);
    overflow-wrap: anywhere;
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin-top: 8px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    line-height: 1.5;
  }
  .confirm b {
    color: var(--text);
    font-weight: 620;
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .ok {
    display: block;
    margin-top: 6px;
    color: var(--soft);
  }
  .err {
    display: block;
    margin-top: 6px;
    color: var(--del);
  }
</style>

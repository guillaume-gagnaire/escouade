<script lang="ts">
  // What stays with the app of the stores (ESC-5): the notifications, the WireGuard tunnel, the app's dictation, the
  // Keystore or the Secure Enclave; and why the PWA lives on the server's own domain.
  import { t } from '$shared/lib/i18n';
</script>

<details class="limits" data-testid="pwa-limits">
  <summary>{t('mobile.pwa.limitsTitle')}</summary>
  <ul>
    <li>{t('mobile.pwa.limitPush')}</li>
    <li>{t('mobile.pwa.limitTunnel')}</li>
    <li>{t('mobile.pwa.limitDictation')}</li>
    <li>{t('mobile.pwa.limitKeystore')}</li>
  </ul>
  <p>{t('mobile.pwa.why')}</p>
</details>

<style>
  .limits {
    font-size: var(--small);
    line-height: 1.45;
    color: var(--muted);
  }
  summary {
    min-height: var(--target);
    display: flex;
    align-items: center;
    color: var(--soft);
    font-weight: 600;
    cursor: pointer;
  }
  ul {
    margin: 0 0 8px;
    padding-left: 18px;
    display: grid;
    gap: 4px;
  }
  p {
    margin: 0;
  }
</style>

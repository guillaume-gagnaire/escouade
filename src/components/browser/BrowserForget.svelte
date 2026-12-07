<script lang="ts">
  // Réglages › Serveurs in the page escouade-server serves (BC-2, ESC-711): this browser, paired to the server by a key,
  // and « Oublier ce serveur » (the device revoked on the server, then its key erased here: S15). A browser knows no
  // other server: the desktop's list of servers is not here.
  import { forgetServer } from '../../lib/browser-client.svelte';
  import { connection } from '../../lib/connection.svelte';
  import { t } from '../../lib/i18n';

  let confirming = $state(false);
  let busy = $state(false);

  async function forget() {
    busy = true;
    try {
      await forgetServer();
    } finally {
      busy = false;
      confirming = false;
    }
  }
</script>

<section class="this-browser" data-testid="browser-forget">
  <h3>{t('browser.forget.title')}</h3>
  <p>{t('browser.forget.lead')}</p>
  {#if connection.machine}<p class="machine">{connection.machine.user}@{connection.machine.host}</p>{/if}
  {#if confirming}
    <p class="confirm" role="alert">{t('browser.forget.confirm')}</p>
    <div class="acts">
      <button class="btn danger" disabled={busy} onclick={() => void forget()} data-testid="browser-forget-confirm">
        {t('browser.forget.button')}
      </button>
      <button class="btn ghost" disabled={busy} onclick={() => (confirming = false)}>{t('common.cancel')}</button>
    </div>
  {:else}
    <div class="acts">
      <button class="btn" onclick={() => (confirming = true)} data-testid="browser-forget-button">{t('browser.forget.button')}</button>
    </div>
  {/if}
</section>

<style>
  .this-browser {
    display: grid;
    gap: 10px;
  }
  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 620;
    color: var(--text);
  }
  p {
    margin: 0;
    color: var(--soft);
    line-height: 1.5;
  }
  .machine {
    color: var(--muted);
    font-family: var(--mono, ui-monospace, monospace);
    font-size: 12.5px;
  }
  .confirm {
    color: var(--warn-ink);
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .danger {
    color: var(--del);
  }
</style>

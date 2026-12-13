<script lang="ts">
  // The pairing of the page escouade-server serves (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur, BC-2 »): the
  // code made in a space already paired with the server (« Créer un code ») and a name for this browser; the refusals of the code said in its words; the trace
  // of a revocation that brought it back; the server forgotten. Over the whole page while it is not paired, as the
  // window's own screens of a server are. Another version of the server, once the page was reloaded for it, says so here.
  import { browserClient, pairBrowser } from '../../lib/browser-client.svelte';
  import { fDate } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { browserName } from '../../lib/poste/identity';

  let code = $state('');
  let name = $state(browserName() ? `${browserName()}` : '');
  const ready = $derived(code.trim().length >= 8 && name.trim().length > 0 && !browserClient.busy);
  const revoked = $derived(browserClient.revoked);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    if (await pairBrowser(code, name)) code = '';
  }
</script>

<div class="browser-gate" data-testid="browser-pairing">
  <div class="card">
    <img class="mark" src="/logo.svg" alt="Escouade" draggable="false" />
    {#if browserClient.screen === 'version' && browserClient.versions}
      <p class="notice" role="alert">
        {t('browser.version', { server: browserClient.versions.server, client: browserClient.versions.client })}
      </p>
    {:else}
      <h1>{t('browser.pair.title')}</h1>
      {#if revoked}
        <p class="notice warn" role="alert" data-testid="browser-revoked">
          {revoked.by
            ? t('browser.pair.revokedBy', { device: revoked.device, date: fDate(revoked.at), by: revoked.by })
            : t('browser.pair.revoked', { device: revoked.device, date: fDate(revoked.at) })}
        </p>
      {:else if browserClient.notice}
        <p class="notice" role="status" data-testid="browser-pair-notice">{browserClient.notice}</p>
      {/if}
      <p class="lead">{t('browser.pair.lead')}</p>
      <form onsubmit={submit}>
        <label>
          <span>{t('browser.pair.code')}</span>
          <input
            class="field mono"
            bind:value={code}
            placeholder={t('browser.pair.codePlaceholder')}
            autocomplete="one-time-code"
            spellcheck="false"
            maxlength="16"
            data-testid="browser-pair-code"
          />
        </label>
        <label>
          <span>{t('browser.pair.name')}</span>
          <input
            class="field"
            bind:value={name}
            placeholder={t('browser.pair.namePlaceholder')}
            maxlength="64"
            data-testid="browser-pair-name"
          />
        </label>
        {#if browserClient.error}<p class="err" role="alert" data-testid="browser-pair-error">{browserClient.error}</p>{/if}
        <button class="btn primary" type="submit" disabled={!ready}>
          {browserClient.busy ? t('browser.pair.busy') : t('browser.pair.submit')}
        </button>
      </form>
      <p class="note">{t('browser.pair.keyNote')}</p>
      <p class="note" data-testid="browser-port-note">{t('browser.pair.portNote')}</p>
    {/if}
  </div>
</div>

<style>
  .browser-gate {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: grid;
    place-items: center;
    padding: 24px 16px;
    overflow: auto;
    background: var(--frame);
  }
  .card {
    display: grid;
    gap: 16px;
    width: min(440px, 100%);
  }
  .mark {
    width: 40px;
    height: 40px;
  }
  h1 {
    margin: 0;
    font-size: 19px;
    font-weight: 640;
    color: var(--text);
  }
  p {
    margin: 0;
    line-height: 1.55;
  }
  .lead {
    color: var(--soft);
  }
  .note {
    color: var(--muted);
    font-size: 12.5px;
  }
  .notice {
    padding: 10px 12px;
    border-radius: 8px;
    color: var(--soft);
    background: var(--raise);
  }
  .notice.warn {
    color: var(--warn-ink);
    background: color-mix(in oklch, var(--warn-ink) 12%, transparent);
  }
  form {
    display: grid;
    gap: 12px;
  }
  label {
    display: grid;
    gap: 6px;
  }
  label span {
    color: var(--soft);
    font-size: 12.5px;
  }
  .mono {
    font-family: var(--mono, ui-monospace, monospace);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .err {
    color: var(--del);
  }
  button {
    justify-self: start;
  }
</style>

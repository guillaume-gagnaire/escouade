<script lang="ts">
  // The PWA's pairing (ESC-5): the code of `escouade-server pair` and this phone's name, its browser's key made and kept
  // once paired; the refusals in their words; revoked, or the server forgotten, said above. Below, « Installer l'app »
  // (or iOS's note) and what stays with the app of the stores.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { pairPwa, pwaClient } from '../../lib/pwa/client.svelte';
  import Logo from '../Logo.svelte';
  import InstallOffer from './InstallOffer.svelte';
  import StoreLimits from './StoreLimits.svelte';

  let code = $state('');
  let name = $state(t('mobile.pwa.defaultName'));
  const ready = $derived(code.replace(/[^0-9a-z]/gi, '').length === 8 && name.trim().length > 0);

  function onCode(e: Event) {
    const letters = (e.currentTarget as HTMLInputElement).value
      .replace(/[^0-9a-z]/gi, '')
      .toUpperCase()
      .slice(0, 8);
    code = letters.length > 4 ? `${letters.slice(0, 4)}-${letters.slice(4)}` : letters;
  }
</script>

<section class="pair" aria-labelledby="pwa-pair-title">
  <header class="m-lit">
    <Logo size={32} />
    <h1 id="pwa-pair-title">{t('mobile.pwa.pairTitle')}</h1>
    {#if pwaClient.revoked}
      <span class="st bad" data-testid="pair-state"><i class="m-dot" aria-hidden="true"></i>{t('mobile.revoked.mark')}</span>
    {/if}
    <p class="lead">{t('mobile.pwa.pairLead')}</p>
  </header>
  <div class="body">
    {#if pwaClient.revoked}
      <p class="row bad" role="alert"><span class="ic"><Icon name="unlink" size={18} /></span>{t('mobile.pwa.revoked')}</p>
    {:else if pwaClient.notice}
      <p class="row note" role="status"><span class="ic"><Icon name="warn" size={18} /></span>{pwaClient.notice}</p>
    {/if}
    <form
      class="manual"
      onsubmit={(e) => {
        e.preventDefault();
        if (ready && !pwaClient.busy) void pairPwa(code, name);
      }}
    >
      <label class="fld">
        <span class="mk-label">{t('mobile.pwa.code')}</span>
        <input
          class="mk-input code"
          type="text"
          inputmode="text"
          autocapitalize="characters"
          autocomplete="one-time-code"
          spellcheck="false"
          placeholder="ABCD-EFGH"
          value={code}
          oninput={onCode}
        />
      </label>
      <label class="fld">
        <span class="mk-label">{t('mobile.pwa.name')}</span>
        <input class="mk-input" type="text" maxlength="64" autocomplete="off" bind:value={name} />
      </label>
      {#if pwaClient.error}<p class="mk-err" role="alert">{pwaClient.error}</p>{/if}
      <button type="submit" class="mk-go" disabled={!ready || pwaClient.busy}>
        {pwaClient.busy ? t('mobile.pwa.pairing') : t('mobile.pwa.pair')}
      </button>
    </form>
    <div class="more">
      <InstallOffer />
      <StoreLimits />
    </div>
  </div>
</section>

<style>
  /* ESC-842, direction B: as the app's pairing, the frame lit by Escouade's teal with its logo and its title, a phone
     revoked said in the red of a refusal at a glance; the code and the name in wells under their labels in small
     capitals, « Appairer » the one filled gesture. */
  .pair {
    min-height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  header {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: calc(18px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 18px calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 -1px 0 var(--line);
  }
  h1 {
    margin: 6px 0 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1.2;
  }
  .lead {
    margin: 0;
    font-size: var(--body);
    line-height: 1.45;
    color: var(--soft);
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--meta);
    font-weight: 550;
  }
  .st.bad {
    color: var(--del);
  }
  .st.bad .m-dot {
    background: var(--del);
  }
  .body {
    flex: 1;
    display: grid;
    align-content: start;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
    padding: 0 calc(var(--gut) + var(--safe-right)) calc(20px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 0 calc(-1 * var(--gut));
    padding: 14px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--body);
    font-weight: 600;
    line-height: 1.45;
    color: var(--text);
  }
  .ic {
    flex: none;
    display: grid;
    margin-top: 1px;
    color: var(--run);
  }
  .row.note .ic {
    color: var(--wait-ink);
  }
  .row.bad .ic {
    color: var(--del);
  }
  .manual {
    display: grid;
    gap: 4px;
  }
  .fld {
    display: grid;
    gap: 8px;
  }
  .fld .mk-label {
    padding-top: 14px;
  }
  .code {
    font-family: var(--mono);
    font-size: 19px;
    letter-spacing: 0.16em;
    text-transform: uppercase;
  }
  .manual .mk-go {
    margin-top: 16px;
    min-height: calc(var(--target) + 8px);
  }
  .manual .mk-err {
    margin-top: 10px;
  }
  .manual .mk-go:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 2px;
  }
  .more {
    margin-top: 12px;
    display: grid;
    gap: 10px;
    justify-items: start;
  }
</style>

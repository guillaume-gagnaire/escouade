<script lang="ts">
  // The PWA's pairing (ESC-5): the code of `escouade-server pair` and this phone's name, its browser's key made and kept
  // once paired; the refusals in their words; revoked, or the server forgotten, said above. Below, « Installer l'app »
  // (or iOS's note) and what stays with the app of the stores.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { pairPwa, pwaClient } from '../../lib/pwa/client.svelte';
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
  <span class="mark" class:warn={pwaClient.revoked}><Icon name={pwaClient.revoked ? 'unlink' : 'phone'} size={28} /></span>
  <h1 id="pwa-pair-title">{t('mobile.pwa.pairTitle')}</h1>
  {#if pwaClient.revoked}
    <p class="note warn" role="alert">{t('mobile.pwa.revoked')}</p>
  {:else if pwaClient.notice}
    <p class="note" role="status">{pwaClient.notice}</p>
  {/if}
  <p class="lead">{t('mobile.pwa.pairLead')}</p>
  <form
    class="manual"
    onsubmit={(e) => {
      e.preventDefault();
      if (ready && !pwaClient.busy) void pairPwa(code, name);
    }}
  >
    <label class="fld">
      <span>{t('mobile.pwa.code')}</span>
      <input
        class="code"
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
      <span>{t('mobile.pwa.name')}</span>
      <input type="text" maxlength="64" autocomplete="off" bind:value={name} />
    </label>
    {#if pwaClient.error}<p class="err" role="alert">{pwaClient.error}</p>{/if}
    <button type="submit" class="go" disabled={!ready || pwaClient.busy}>
      {pwaClient.busy ? t('mobile.pwa.pairing') : t('mobile.pwa.pair')}
    </button>
  </form>
  <div class="more">
    <InstallOffer />
    <StoreLimits />
  </div>
</section>

<style>
  .pair {
    min-height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: calc(20px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) calc(20px + var(--safe-bottom))
      calc(var(--gut) + var(--safe-left));
    background: var(--panel);
  }
  .mark {
    width: 56px;
    height: 56px;
    border-radius: var(--r-l);
    display: grid;
    place-items: center;
    color: var(--teal-ink);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .mark.warn {
    color: var(--warn-ink);
  }
  h1 {
    margin: 4px 0 0;
    font-size: 28px;
    font-weight: 700;
    letter-spacing: -0.025em;
    line-height: 1.1;
  }
  .lead,
  .note,
  .err {
    margin: 0;
    font-size: var(--body);
    line-height: 1.5;
    color: var(--soft);
  }
  .note {
    color: var(--text);
    font-weight: 600;
  }
  .note.warn,
  .err {
    color: var(--warn-ink);
  }
  .manual {
    display: grid;
    gap: 12px;
  }
  .fld {
    display: grid;
    gap: 6px;
    font-size: var(--small);
    font-weight: 600;
    color: var(--muted);
  }
  input {
    min-height: var(--target);
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-m);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: inherit;
    font-size: var(--body);
    font-weight: 500;
  }
  input:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .code {
    font-family: var(--mono);
    font-size: 20px;
    letter-spacing: 0.18em;
    text-transform: uppercase;
  }
  .go {
    min-height: calc(var(--target) + 6px);
    border: 0;
    border-radius: var(--r-l);
    font-size: 16px;
    font-weight: 650;
    cursor: pointer;
    background: var(--primary);
    color: var(--on-primary);
  }
  .go:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .more {
    margin-top: auto;
    display: grid;
    gap: 10px;
    justify-items: start;
  }
</style>

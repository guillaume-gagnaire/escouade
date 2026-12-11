<script lang="ts">
  // The pairing of a space (MO-4, docs/MOBILE.md § 3.1, direction B « le fil »): its two steps (on the computer, then
  // scan or type), what the QR code holds once read (« Ce poste · DESKTOP-7QK2 · Escouade 2.3.0 ») and the phone's
  // name on that space, each failure with its words, and the phone without a screen lock that cannot pair (M3). With
  // no space, the app's first screen; else above the shell (« Appairer un espace »).
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import Logo from './Logo.svelte';
  import { closePairing, nameOf, openPairing, pairing, pairNow, scanQr, typeCode } from '../lib/pairing.svelte';
  import { phone } from '../lib/phone-spaces.svelte';

  let code = $state('');
  let address = $state('');
  let busy = $state(false);

  const ready = $derived(code.replace(/[^0-9a-z]/gi, '').length === 8 && address.trim().length > 0);
  const overShell = $derived(phone.spaces.length > 0);

  async function run(f: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await f();
    } finally {
      busy = false;
    }
  }

  function onCode(e: Event) {
    // Two groups of four, the dash put by the screen; letters in capitals.
    const letters = (e.currentTarget as HTMLInputElement).value
      .replace(/[^0-9a-z]/gi, '')
      .toUpperCase()
      .slice(0, 8);
    code = letters.length > 4 ? `${letters.slice(0, 4)}-${letters.slice(4)}` : letters;
  }

  const found = $derived(pairing.found);
</script>

<section class="pair" aria-labelledby="pair-title">
  <header class="m-lit">
    {#if overShell}
      <button type="button" class="back" onclick={closePairing}><Icon name="left" size={20} />{t('mobile.pair.back')}</button>
    {/if}
    {#if pairing.step === 'nolock'}
      <span class="mark bad"><Icon name="lock" size={22} /></span>
      <h1 id="pair-title">{t('mobile.pair.noLock')}</h1>
      <span class="st bad" data-testid="pair-state"><i class="m-dot" aria-hidden="true"></i>{t('mobile.pair.noLockMark')}</span>
    {:else if pairing.step === 'found' || pairing.step === 'pairing'}
      <Logo size={32} />
      <h1 id="pair-title">{t('mobile.pair.title')}</h1>
      <span class="st" class:on={pairing.step === 'pairing'} data-testid="pair-state">
        <i class="m-dot {pairing.step === 'pairing' ? 'run' : 'wait'}" aria-hidden="true"></i>{pairing.step === 'pairing'
          ? t('mobile.pair.pairing')
          : t('mobile.pair.foundMark')}
      </span>
    {:else if pairing.step === 'failed'}
      <span class="mark bad"><Icon name="unlink" size={22} /></span>
      <h1 id="pair-title">{t('mobile.pair.failed')}</h1>
      <span class="st bad" data-testid="pair-state"><i class="m-dot" aria-hidden="true"></i>{t('mobile.pair.failedMark')}</span>
    {:else}
      <Logo size={32} />
      <h1 id="pair-title">{t('mobile.welcome.title')}</h1>
      <p class="lead">{t('mobile.welcome.text')}</p>
    {/if}
  </header>

  <div class="body">
    {#if pairing.step === 'nolock'}
      <p class="say">{t('mobile.pair.noLockText')}</p>
    {:else if pairing.step === 'found' || pairing.step === 'pairing'}
      <h2 class="mk-label">{t('mobile.pair.foundGroup')}</h2>
      <div class="mk-rows">
        <p class="row">
          <span class="ic"><Icon name={found?.here ? 'monitor' : 'remote'} size={18} /></span>
          <span class="found" data-testid="pair-found">
            {#if found?.kind === 'tunnel'}
              {t('mobile.pair.found', { name: nameOf(found), machine: found.name ?? '', version: found.version ?? '' })}
            {:else}
              {t('mobile.pair.foundDirect', { address: found?.endpoint ?? '' })}
            {/if}
          </span>
        </p>
        {#if found?.fingerprint}
          <!-- The short fingerprint of its certificate, as its QR code carries it (ESC-874): the same as its log says. -->
          <p class="row fp" data-testid="pair-fingerprint">{t('mobile.pair.fingerprint', { fingerprint: found.fingerprint })}</p>
        {/if}
      </div>
      <label class="fld">
        <span class="mk-label">{t('mobile.pair.nameLabel')}</span>
        <input
          class="mk-input"
          type="text"
          maxlength="64"
          autocomplete="off"
          bind:value={pairing.name}
          disabled={pairing.step === 'pairing'}
        />
      </label>
    {:else if pairing.step === 'failed'}
      <p class="say" role="alert">{pairing.error}</p>
    {:else}
      <ol class="mk-rows steps">
        <li>
          <span class="m-key" aria-hidden="true">1</span>
          <span><b>{t('mobile.welcome.step1')}</b>{t('mobile.welcome.step1Text')}</span>
        </li>
        <li>
          <span class="m-key" aria-hidden="true">2</span>
          <span><b>{t('mobile.welcome.step2')}</b>{t('mobile.welcome.step2Text')}</span>
        </li>
      </ol>
      <button type="button" class="mk-go scan" disabled={busy} onclick={() => run(scanQr)}>
        <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
          <path
            d="M3 8V4a1 1 0 0 1 1-1h4M16 3h4a1 1 0 0 1 1 1v4M21 16v4a1 1 0 0 1-1 1h-4M8 21H4a1 1 0 0 1-1-1v-4M7 7h4v4H7zM13 13h4v4h-4zM13 7h4M7 13v4h4"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linejoin="round"
          />
        </svg>
        {t('mobile.welcome.scan')}
      </button>
      <form
        class="manual"
        onsubmit={(e) => {
          e.preventDefault();
          if (ready) run(() => typeCode(code, address));
        }}
      >
        <label class="fld">
          <span class="mk-label">{t('mobile.welcome.orCode')}</span>
          <input
            class="mk-input code"
            type="text"
            inputmode="text"
            autocapitalize="characters"
            autocomplete="one-time-code"
            spellcheck="false"
            placeholder="ABCD-EFGH"
            aria-label={t('mobile.welcome.code')}
            value={code}
            oninput={onCode}
          />
        </label>
        <label class="fld">
          <span class="mk-label">{t('mobile.welcome.address')}</span>
          <input
            class="mk-input mono"
            type="text"
            inputmode="url"
            autocapitalize="off"
            spellcheck="false"
            placeholder="100.64.1.2:7878"
            bind:value={address}
          />
          <small class="mk-hint">{t('mobile.welcome.addressHint')}</small>
        </label>
        <button type="submit" class="mk-second" disabled={!ready || busy}>{t('mobile.welcome.pair')}</button>
      </form>
    {/if}
  </div>

  {#if pairing.step !== 'start'}
    {#if pairing.step === 'nolock'}
      <div class="foot"><button type="button" class="mk-go" onclick={openPairing}>{t('mobile.pair.retry')}</button></div>
    {:else if pairing.step === 'found' || pairing.step === 'pairing'}
      <div class="foot">
        <button type="button" class="mk-second" disabled={pairing.step === 'pairing'} onclick={openPairing}>
          {t('mobile.pair.cancel')}
        </button>
        <button type="button" class="mk-go" disabled={pairing.step === 'pairing'} onclick={() => run(pairNow)}>
          {pairing.step === 'pairing' ? t('mobile.pair.pairing') : t('mobile.pair.go')}
        </button>
      </div>
    {:else if pairing.step === 'failed'}
      <div class="foot">
        <button type="button" class="mk-second" onclick={openPairing}>{t('mobile.pair.back')}</button>
        {#if pairing.again === 'scan'}
          <button type="button" class="mk-go" onclick={() => run(scanQr)}>{t('mobile.pair.scanAgain')}</button>
        {:else if pairing.again === 'retry' && found}
          <button type="button" class="mk-go" onclick={() => run(pairNow)}>{t('mobile.pair.retry')}</button>
        {/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  /* ESC-842, direction B: the frame lit by Escouade's teal, its logo, the title at a tab's size and its state in a
     coloured word (found, pairing, refused, no lock) that reads at a glance; below the hairline, the sheet: the two
     steps as numbered rows, « Scanner le QR code » the one filled gesture, the code and the address in wells under
     their labels in small capitals; the gestures of a step under the thumb. */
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
    padding: calc(14px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 18px calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: var(--target);
    margin: -8px 0 0 -10px;
    padding: 0 10px 0 4px;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: var(--p-ink);
    font: inherit;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .back:active {
    background: var(--hover);
  }
  .mark {
    width: 32px;
    height: 32px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    color: var(--teal-ink);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .mark.bad {
    color: var(--del);
  }
  h1 {
    margin: 6px 0 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1.2;
    text-wrap: balance;
  }
  .lead {
    margin: 0;
    max-width: 34em;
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
    color: var(--wait-ink);
  }
  .st.on {
    color: var(--run);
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
    padding: 0 calc(var(--gut) + var(--safe-right)) 20px calc(var(--gut) + var(--safe-left));
  }
  .say {
    margin: 16px 0 0;
    font-size: var(--body);
    line-height: 1.5;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  /* The header's hairline is the first row's. */
  .steps {
    box-shadow: none;
  }
  .steps li {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 14px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--small);
    line-height: 1.45;
    color: var(--muted);
  }
  .steps .m-key {
    margin-top: 1px;
  }
  .steps b {
    display: block;
    margin-bottom: 2px;
    font-size: var(--body);
    font-weight: 600;
    color: var(--text);
  }
  .scan {
    flex: none;
    margin-top: 8px;
    min-height: calc(var(--target) + 12px);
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
  .fld .mk-hint {
    font-size: var(--meta);
  }
  .code {
    font-family: var(--mono);
    font-size: 19px;
    letter-spacing: 0.16em;
    text-transform: uppercase;
  }
  .manual .mk-second {
    margin-top: 14px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0;
    min-height: 56px;
    padding: 8px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .ic {
    flex: none;
    display: grid;
    color: var(--teal-ink);
  }
  .fp {
    min-height: 40px;
    font-family: var(--mono);
    font-size: var(--small);
    color: var(--muted);
  }
  .found {
    min-width: 0;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .foot {
    display: flex;
    gap: var(--gap-target);
    padding: 8px calc(var(--gut) + var(--safe-right)) calc(12px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 1px 0 var(--line);
  }
  .back:focus-visible,
  .pair :global(.mk-go:focus-visible),
  .pair :global(.mk-second:focus-visible) {
    outline: 2px solid var(--p-ink);
    outline-offset: 2px;
  }
  .back:focus-visible {
    outline-offset: -2px;
  }
</style>

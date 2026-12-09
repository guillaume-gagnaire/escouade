<script lang="ts">
  // A space that revoked this phone (MO-4, docs/MOBILE.md § 3.10): « Ce téléphone n'est plus appairé à Travail », when
  // and from which device (the trace of the revoked, `remote-revoked.json`), « Appairer de nouveau » and « Retirer
  // Travail de ce téléphone ». Its keys and token are forgotten either way; the other spaces stay as they are.
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import { openPairing, removeSpace } from '../lib/pairing.svelte';
  import type { PhoneSpace } from '../lib/phone-spaces.svelte';

  let { space }: { space: PhoneSpace } = $props();
  let busy = $state(false);
  let root = $state<HTMLElement>();
  // Above the shell: the focus on it, as on a sheet.
  onMount(() => root?.focus());

  const revoked = $derived(space.conn.refusal?.revoked ?? null);
  const date = $derived(revoked ? new Date(revoked.at).toLocaleString(undefined, { dateStyle: 'long', timeStyle: 'short' }) : '');

  async function forget(again: boolean) {
    if (busy) return;
    busy = true;
    try {
      // Revoked: the core knows it no more, nothing to ask it.
      await removeSpace(space.id, false);
      if (again) openPairing();
    } finally {
      busy = false;
    }
  }
</script>

<div
  class="revoked"
  role="alertdialog"
  aria-modal="true"
  aria-labelledby="revoked-title"
  aria-describedby="revoked-text"
  tabindex="-1"
  bind:this={root}
>
  <header class="m-lit">
    <SpacePlate name={space.name} here={space.here} cut size={36} />
    <h1 id="revoked-title">{t('mobile.revoked.title', { name: space.name })}</h1>
    <span class="st" data-testid="revoked-state"><i class="m-dot" aria-hidden="true"></i>{t('mobile.revoked.mark')}</span>
  </header>
  <div class="body">
    <p id="revoked-text" class="row">
      <span class="ic"><Icon name="unlink" size={18} /></span>
      <span>
        {#if revoked}
          {revoked.by ? t('mobile.revoked.when', { date, by: revoked.by }) : t('mobile.revoked.whenNoBy', { date })}
        {:else}
          {t('mobile.revoked.unknown', { name: space.name })}
        {/if}
      </span>
    </p>
    <p class="others">{t('mobile.revoked.others')}</p>
  </div>
  <div class="foot">
    <button type="button" class="mk-go" disabled={busy} onclick={() => forget(true)}>{t('mobile.revoked.again')}</button>
    <button type="button" class="mk-second" disabled={busy} onclick={() => forget(false)}>
      {t('mobile.revoked.remove', { name: space.name })}
    </button>
  </div>
</div>

<style>
  /* ESC-842, direction B: the space's plate struck on the frame lit by Escouade's teal, the title and « Révoqué » in the
     red of a refusal, read at a glance; when and from which device as a row of the sheet; « Appairer de nouveau » the one
     filled gesture, under the thumb. */
  .revoked {
    position: fixed;
    inset: 0;
    z-index: 20;
    max-width: 600px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    outline: none;
  }
  header {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: calc(24px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 18px calc(var(--gut) + var(--safe-left));
    box-shadow: inset 0 -1px 0 var(--line);
  }
  h1 {
    margin: 6px 0 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1.2;
    text-wrap: balance;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--meta);
    font-weight: 550;
    color: var(--del);
  }
  .st .m-dot {
    background: var(--del);
  }
  .body {
    flex: 1;
    padding: 0 var(--safe-right) 0 var(--safe-left);
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 0;
    padding: 14px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--body);
    line-height: 1.45;
    color: var(--text);
  }
  .ic {
    flex: none;
    display: grid;
    margin-top: 1px;
    color: var(--del);
  }
  .others {
    margin: 0;
    padding: 12px var(--gut);
    font-size: var(--small);
    color: var(--muted);
  }
  .foot {
    display: grid;
    gap: var(--gap-target);
    padding: 8px calc(var(--gut) + var(--safe-right)) calc(12px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
  }
  .foot :global(.mk-go:focus-visible),
  .foot :global(.mk-second:focus-visible) {
    outline: 2px solid var(--p-ink);
    outline-offset: 2px;
  }
</style>

<script lang="ts">
  // The PWA's server in « Réglages » (ESC-5, ESC-835), in place of the app's spaces: its name, « Oublier ce serveur »
  // after a confirmation; its notifications by Web Push (ESC-6); « Installer l'app » (or iOS's note) and what stays with the app of the stores.
  import { t } from '$shared/lib/i18n';
  import { closeSheet } from '../../lib/nav.svelte';
  import { forgetPwa } from '../../lib/pwa/client.svelte';
  import { phone } from '../../lib/phone-spaces.svelte';
  import InstallOffer from './InstallOffer.svelte';
  import PwaNotifications from './PwaNotifications.svelte';
  import StoreLimits from './StoreLimits.svelte';

  let confirming = $state(false);
  let busy = $state(false);

  async function forget() {
    busy = true;
    try {
      closeSheet();
      await forgetPwa();
    } finally {
      busy = false;
    }
  }
</script>

<h2 class="sub">{t('mobile.settings.server')}</h2>
<ul class="spaces">
  {#each phone.spaces as s (s.id)}
    <li class="space">
      <i class="m-dot run" aria-hidden="true"></i>
      {#if confirming}
        <span class="tx"><span class="ht" role="alert">{t('mobile.manage.confirm', { name: s.name })}</span></span>
        <button type="button" class="rm danger" disabled={busy} onclick={forget}>{t('mobile.manage.confirmYes')}</button>
      {:else}
        <span class="tx"><span class="tt">{s.name}</span></span>
        <button type="button" class="rm" onclick={() => (confirming = true)}>{t('mobile.pwa.forget')}</button>
      {/if}
    </li>
  {/each}
</ul>
<PwaNotifications />
<div class="more">
  <InstallOffer />
  <StoreLimits />
</div>

<style>
  /* ESC-841, direction B: the group in small capitals over a hairline, the server as a row the whole width (the dot of
     its state, its name, « Oublier ce serveur »). */
  .sub {
    margin: 0 calc(-1 * var(--gut));
    padding: 16px var(--gut) 7px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--muted);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .spaces {
    list-style: none;
    margin: 0 calc(-1 * var(--gut));
    padding: 0;
  }
  .space {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding: 4px calc(var(--gut) - 12px) 4px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .tx {
    flex: 1;
    min-width: 0;
  }
  .tt {
    font-weight: 600;
  }
  .ht {
    font-size: var(--small);
    color: var(--soft);
  }
  .rm {
    flex: none;
    min-height: var(--target);
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: var(--p-ink);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .rm.danger {
    color: var(--warn-ink);
  }
  .more {
    display: grid;
    gap: 8px;
    justify-items: start;
    margin-top: 8px;
  }
</style>

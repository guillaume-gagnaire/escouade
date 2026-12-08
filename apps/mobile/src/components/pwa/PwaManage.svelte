<script lang="ts">
  // The PWA's server in « Réglages » (ESC-5, ESC-835), in place of the app's spaces: its name, « Oublier ce serveur »
  // after a confirmation; its notifications by Web Push (ESC-6); « Installer l'app » (or iOS's note) and what stays with the app of the stores.
  import Icon from '$shared/components/Icon.svelte';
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
      <span class="k"><Icon name="remote" size={18} /></span>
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
  .sub {
    margin: 6px 4px 4px;
    font-size: var(--small);
    font-weight: 650;
    color: var(--muted);
  }
  .spaces {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .space {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 52px;
  }
  .k {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--raise-2);
    color: var(--soft);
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
    border-radius: 10px;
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

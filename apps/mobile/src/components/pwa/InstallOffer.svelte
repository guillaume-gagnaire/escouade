<script lang="ts">
  // Proposing to install the PWA (ESC-5): « Installer l'app » where the browser offers it (Android), the short note of
  // iOS; nothing once installed.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { install, installOffer, promptInstall } from '../../lib/pwa/install.svelte';

  const offer = $derived(installOffer(install));
</script>

{#if offer === 'button'}
  <button type="button" class="install" onclick={() => void promptInstall()}>
    <Icon name="download" size={18} />{t('mobile.pwa.install')}
  </button>
{:else if offer === 'ios'}
  <p class="ios" data-testid="pwa-ios-note"><Icon name="info" size={16} />{t('mobile.pwa.installIos')}</p>
{/if}

<style>
  .install {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: var(--target);
    padding: 0 16px;
    border: 0;
    border-radius: var(--r-l);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--teal-ink);
    font: inherit;
    font-size: var(--body);
    font-weight: 650;
    cursor: pointer;
  }
  .install:active {
    background: var(--raise-2);
  }
  .ios {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0;
    font-size: var(--small);
    line-height: 1.45;
    color: var(--muted);
  }
  .ios :global(svg) {
    flex: none;
    margin-top: 2px;
  }
</style>

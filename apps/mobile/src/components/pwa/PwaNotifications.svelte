<script lang="ts">
  // The notifications of the PWA (ESC-6): « Activer les notifications » on a gesture (the permission asked then, never
  // before), « Couper » ; iOS's limit (the installed app alone), a browser without push, a permission refused.
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { readPush, turnOffPush, turnOnPush, webPush } from '../../lib/pwa/push.svelte';

  onMount(() => void readPush());
</script>

<section class="push" data-testid="pwa-push" data-status={webPush.status}>
  <h3 class="sub"><Icon name="bell" size={16} />{t('mobile.pwa.push.title')}</h3>
  <p class="lead">{t('mobile.pwa.push.lead')}</p>
  {#if webPush.status === 'ios-install'}
    <p class="note" data-testid="pwa-push-ios"><Icon name="info" size={16} />{t('mobile.pwa.push.ios')}</p>
  {:else if webPush.status === 'unsupported'}
    <p class="note"><Icon name="info" size={16} />{t('mobile.pwa.push.unsupported')}</p>
  {:else if webPush.status === 'denied'}
    <p class="note" role="alert"><Icon name="info" size={16} />{t('mobile.pwa.push.denied')}</p>
  {:else if webPush.status === 'on'}
    <p class="on">{t('mobile.pwa.push.enabled')}</p>
    <button type="button" class="act" disabled={webPush.busy} onclick={() => void turnOffPush()}>
      {webPush.busy ? t('mobile.pwa.push.working') : t('mobile.pwa.push.off')}
    </button>
  {:else}
    <button type="button" class="act main" disabled={webPush.busy} onclick={() => void turnOnPush()}>
      <Icon name="bell" size={18} />{webPush.busy ? t('mobile.pwa.push.working') : t('mobile.pwa.push.on')}
    </button>
  {/if}
  {#if webPush.error}
    <p class="note" role="alert">{webPush.error}</p>
  {/if}
</section>

<style>
  .push {
    display: grid;
    gap: 8px;
    justify-items: start;
    margin-top: 14px;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: var(--small);
    font-weight: 650;
    color: var(--muted);
  }
  .lead,
  .note,
  .on {
    margin: 0;
    font-size: var(--small);
    line-height: 1.45;
    color: var(--muted);
  }
  .on {
    color: var(--soft);
    font-weight: 600;
  }
  .note {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }
  .note :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: var(--target);
    padding: 0 16px;
    border: 0;
    border-radius: var(--r-l);
    background: transparent;
    color: var(--p-ink);
    font: inherit;
    font-size: var(--body);
    font-weight: 650;
    cursor: pointer;
  }
  .act.main {
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--teal-ink);
  }
  .act:disabled {
    opacity: 0.6;
  }
</style>

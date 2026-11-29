<script lang="ts">
  // The bands of the PWA above the tab (ESC-5): « Hors ligne », its last state read only; a phone without a lock here,
  // whose gestures that make an agent act are refused (said once, not hidden).
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { pwaClient } from '../../lib/pwa/client.svelte';
  import { network } from '../../lib/pwa/network.svelte';
</script>

{#if !network.online}
  <div class="band" role="status" data-testid="pwa-offline"><Icon name="unlink" size={16} /><span>{t('mobile.pwa.offline')}</span></div>
{/if}
{#if pwaClient.noLock}
  <div class="band soft" role="note" data-testid="pwa-no-lock"><Icon name="lock" size={16} /><span>{t('mobile.pwa.noLock')}</span></div>
{/if}

<style>
  .band {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin: 4px var(--gut) 6px;
    padding: 8px 12px;
    border-radius: var(--r-m);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--wait);
    font-size: var(--small);
    font-weight: 600;
    line-height: 1.4;
  }
  .band span {
    color: var(--text);
  }
  .band :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .soft {
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--muted);
  }
  .soft span {
    color: var(--soft);
    font-weight: 500;
  }
</style>

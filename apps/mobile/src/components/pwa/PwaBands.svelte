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
  /* ESC-842, direction B: as the spaces' bands, a row of the sheet between hairlines; offline on amber, in the ink of
     what waits; the note of a phone without a lock on the raised ground. */
  .band {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 10px calc(var(--gut) + var(--safe-right)) 10px calc(var(--gut) + var(--safe-left));
    background: var(--wait-bg);
    box-shadow:
      inset 0 1px 0 var(--wait-line),
      inset 0 -1px 0 var(--wait-line);
    color: var(--wait-ink);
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
    box-shadow: inset 0 -1px 0 var(--line);
    color: var(--muted);
  }
  .soft span {
    color: var(--soft);
    font-weight: 500;
  }
</style>

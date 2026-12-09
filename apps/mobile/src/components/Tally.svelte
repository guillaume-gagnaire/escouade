<script lang="ts">
  // The line under a tab's title (ESC-838, direction B), as the desktop's status bar: what waits (a ring of amber), the
  // agents at work (green), and on « Agents » those at rest; for the spaces the chip shows. Each count is a word.
  import { t } from '$shared/lib/i18n';
  import { phone, shownSpaces, tallyOf } from '../lib/phone-spaces.svelte';

  let { resting = false }: { resting?: boolean } = $props();
  const tally = $derived(tallyOf(shownSpaces(phone.spaces, phone.filter)));
  // On « Agents », the agents that wait; elsewhere, all that waits (requests included).
  const waiting = $derived(resting ? tally.agents : tally.waiting);
</script>

<p class="tally" aria-label={t('mobile.tally.label')} data-testid="tally">
  <span class="w" class:on={waiting > 0}><i class="m-dot wait"></i>{t('mobile.tally.waiting', { count: waiting })}</span>
  <span><i class="m-dot run"></i>{t('mobile.tally.running', { count: tally.running })}</span>
  {#if resting}<span><i class="m-dot"></i>{t('mobile.tally.resting', { count: tally.resting })}</span>{/if}
</p>

<style>
  .tally {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 0;
    min-width: 0;
    overflow: hidden;
    font-size: var(--meta);
    font-weight: 500;
    color: var(--soft);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .w.on {
    color: var(--wait-ink);
    font-weight: 600;
  }
</style>

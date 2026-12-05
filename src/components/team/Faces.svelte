<script lang="ts">
  // The faces of a team's members (TU-4): their initials in a disc (no photo is kept), overlapping, then how many more.
  import { t } from '../../lib/i18n';
  import { tip } from '../../lib/tip';
  import type { Face } from '../../lib/team-share.svelte';

  let { faces, more = 0, size = 20, ring = 'var(--frame)' }: { faces: Face[]; more?: number; size?: number; ring?: string } = $props();
</script>

<span class="faces" style:--s="{size}px" style:--ring={ring} aria-hidden="true" data-testid="faces">
  {#each faces as f (f.name)}<span class="face" class:me={f.me} use:tip={f.name}>{f.initials}</span>{/each}
  {#if more > 0}<span class="face more">{t('teamShare.button.more', { count: more })}</span>{/if}
</span>

<style>
  .faces {
    display: inline-flex;
    flex: none;
  }
  .face {
    display: inline-grid;
    place-items: center;
    min-width: var(--s);
    height: var(--s);
    padding: 0 2px;
    border-radius: calc(var(--s) / 2);
    background: var(--raise-2);
    color: var(--soft);
    font-size: calc(var(--s) * 0.4);
    font-weight: 680;
    letter-spacing: 0.01em;
    box-shadow:
      0 0 0 2px var(--ring),
      inset 0 0 0 1px var(--line-2);
  }
  .face + .face {
    margin-left: calc(var(--s) * -0.18);
  }
  .face.me {
    color: var(--text);
  }
  .face.more {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>

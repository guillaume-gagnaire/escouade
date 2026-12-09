<script lang="ts">
  // An empty state of the phone (MO-1; ESC-838, direction B): its icon, what is empty and what will show there, set on
  // the left as the rows are, without a tile.
  import Icon from '$shared/components/Icon.svelte';
  import type { IconName } from '$shared/lib/icons';

  let { icon, title, text }: { icon: IconName; title: string; text: string } = $props();
</script>

<div class="empty">
  <span class="mark"><Icon name={icon} size={22} /></span>
  <h2>{title}</h2>
  {#if text}<p>{text}</p>{/if}
</div>

<style>
  .empty {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: 28px var(--gut) 32px;
  }
  .mark {
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  h2 {
    margin: 4px 0 0;
    font-size: 16.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--text);
  }
  p {
    margin: 0;
    max-width: 36ch;
    font-size: var(--small);
    line-height: 1.5;
    color: var(--muted);
  }
</style>

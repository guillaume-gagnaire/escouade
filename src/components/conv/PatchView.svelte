<script lang="ts">
  import type { DiffLine } from '../../lib/diff';
  import { app } from '../../lib/state.svelte';
  import PatchLines from './PatchLines.svelte';

  let { lines, max = 400 }: { lines: DiffLine[]; max?: number } = $props();
</script>

<PatchLines {lines} {max} split={app.diffSplit} />

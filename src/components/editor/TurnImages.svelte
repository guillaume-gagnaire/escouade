<script lang="ts">
  // An image of an agent's turn before / after, side by side (LR-6, ESC-58; docs/LIVE-REVIEW.md § 5): never a diff. Its
  // bytes at the start of the turn and now come from the core (`review_bytes`, raw frames at a distance), shown as an
  // `<img>` of a `blob:` (an SVG as an image: no script of it runs, nothing it names is loaded).
  import { onDestroy } from 'svelte';
  import { t } from '../../lib/i18n';
  import { follow } from '../../lib/follow.svelte';
  import { api } from '../../lib/ipc';
  import { fSize } from '../../lib/format';
  import type { ReviewFile } from '../../lib/types';
  import { previewOf } from '../../lib/vscode/previews/kinds';
  import Modal from '../modals/Modal.svelte';

  let { agent, file, onclose }: { agent: string; file: ReviewFile; onclose: () => void } = $props();

  const name = $derived(file.path.split('/').pop() ?? file.path);
  let sides = $state<{ url: string | null; size: number }[] | null>(null);
  let failed = $state('');
  const urls: string[] = [];

  async function load() {
    const mime = previewOf(file.path)?.mime ?? 'application/octet-stream';
    try {
      const both = await Promise.all([api.reviewBytes(agent, file.path, false), api.reviewBytes(agent, file.path, true)]);
      urls.splice(0).forEach((u) => URL.revokeObjectURL(u));
      sides = both.map((b) => {
        if (!b.byteLength) return { url: null, size: 0 };
        const url = URL.createObjectURL(new Blob([b], { type: mime }));
        urls.push(url);
        return { url, size: b.byteLength };
      });
    } catch (e) {
      failed = String(e);
    }
  }
  // Read again when its review changes: written again, or its start come since (a binary's start is the branch's base,
  // read just after the write).
  const mark = $derived.by(() => {
    const f = follow.turn?.files.find((x) => x.path === file.path && x.root === file.root);
    return f ? `${f.hash}:${f.created}` : '';
  });
  $effect(() => {
    void mark;
    void load();
  });
  onDestroy(() => urls.forEach((u) => URL.revokeObjectURL(u)));
</script>

<Modal title={t('editor.aside.imagesOf', { file: name })} width={900} {onclose}>
  {#if failed}
    <p role="alert">{failed}</p>
  {:else if sides}
    <div class="pair" data-testid="turn-images">
      {#each sides as s, i (i)}
        <figure data-testid={i === 0 ? 'turn-image-before' : 'turn-image-after'}>
          <figcaption>{t(i === 0 ? 'editor.aside.before' : 'editor.aside.after')}{s.url ? ` · ${fSize(s.size)}` : ''}</figcaption>
          {#if s.url}
            <img src={s.url} alt={`${name} · ${t(i === 0 ? 'editor.aside.before' : 'editor.aside.after')}`} />
          {:else}
            <p class="none">{t('editor.aside.none')}</p>
          {/if}
        </figure>
      {/each}
    </div>
  {/if}
</Modal>

<style>
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  figure {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  figcaption {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 550;
  }
  img {
    max-width: 100%;
    max-height: 60vh;
    object-fit: contain;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--line);
    /* A transparent image on a checker, as VS Code shows it. */
    background: repeating-conic-gradient(rgba(var(--fg-rgb), 0.06) 0 25%, transparent 0 50%) 0 0 / 16px 16px;
  }
  .none {
    color: var(--muted);
    margin: 0;
    padding: 24px 0;
    text-align: center;
  }
</style>

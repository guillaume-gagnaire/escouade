<script lang="ts">
  // A PDF of a request, read page by page (MO-5, `docs/MOBILE.md` § 3.6): pdf.js in the WebView, without the PDF's
  // scripts nor anything from the web (`src/lib/previews/pdf.ts`, the desktop's reader), loaded when the first PDF
  // opens. Each page is drawn at the screen's width when it comes near the view; the bytes stay in memory alone.
  import { onDestroy } from 'svelte';
  import { fInt, fSize } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import type { PdfDoc } from '$shared/lib/previews/pdf';
  import { failText, fileBytes } from '../lib/act';
  import { overlay } from '../lib/feed.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import Screen from './Screen.svelte';

  const p = overlay.pdf!;
  let doc = $state<PdfDoc | null>(null);
  let error = $state<string | null>(null);
  let pages = $state<HTMLElement>();

  $effect(() => {
    let live = true;
    Promise.all([import('$shared/lib/previews/pdf'), fileBytes(p.space, p.ask, p.file)])
      .then(async ([{ openPdf, PdfPasswordError }, bytes]) => {
        try {
          const d = await openPdf(bytes);
          if (live) doc = d;
          else d.dispose();
        } catch (e) {
          if (live) error = e instanceof PdfPasswordError ? t('inbox.files.password') : failText(e);
        }
      })
      .catch((e) => live && (error = failText(e)));
    return () => (live = false);
  });

  // Each page drawn when it nears the view, at the width it has.
  $effect(() => {
    if (!doc || !pages) return;
    const d = doc;
    const near = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          const c = e.target as HTMLCanvasElement;
          near.unobserve(c);
          void d.draw(Number(c.dataset.page), c, c.parentElement?.clientWidth ?? 320).catch(() => {});
        }
      },
      { rootMargin: '600px 0px' },
    );
    for (const c of pages.querySelectorAll('canvas')) near.observe(c);
    return () => near.disconnect();
  });

  onDestroy(() => doc?.dispose());
</script>

<Screen
  title={p.file.name}
  sub={doc ? `${t('mobile.pdf.pages', { count: doc.pages })} · ${fSize(p.file.size)}` : fSize(p.file.size)}
  label={t('inbox.pdf.reader', { name: p.file.name })}
  onClose={closeSheet}
>
  {#if error}
    <p class="mk-err" role="alert">{t('inbox.files.failed', { name: p.file.name, error })}</p>
  {:else if !doc}
    <p class="note" role="status"><i class="m-dot run" aria-hidden="true"></i>{t('mobile.pdf.loading')}</p>
  {:else}
    <ol class="pages" bind:this={pages} data-testid="pdf-pages">
      {#each Array.from({ length: doc.pages }, (_, i) => i + 1) as n (n)}
        <li>
          <span class="no" aria-hidden="true">{t('mobile.pdf.page', { n: fInt(n), total: fInt(doc.pages) })}</span>
          <div class="pg"><canvas data-page={n} aria-label={`${t('inbox.pdf.page')} ${n}`}></canvas></div>
        </li>
      {/each}
    </ol>
  {/if}
</Screen>

<style>
  /* ESC-842, direction B: each page on the paper's white, whatever the theme, under its number in tabular meta. */
  .pages {
    list-style: none;
    margin: 0;
    padding: 4px 0 0;
    display: grid;
    gap: 6px;
  }
  .no {
    display: block;
    padding: 10px 0 6px;
    font-size: var(--meta);
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .pg {
    min-height: 120px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--paper);
    box-shadow: 0 0 0 1px var(--line-2);
  }
  canvas {
    display: block;
    width: 100%;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 16px 0 0;
    font-size: var(--small);
    color: var(--muted);
  }
  .mk-err {
    margin-top: 16px;
  }
</style>

<script lang="ts">
  // A Markdown or a text of a request, read in a sheet (MO-5): Markdown rendered (sanitized, as the desktop renders
  // it), any other text as it is.
  import { fSize } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import { renderMarkdown } from '$shared/lib/markdown';
  import { failText, fileBytes } from '../lib/act';
  import { overlay } from '../lib/feed.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import Screen from './Screen.svelte';

  const f = overlay.file!;
  let text = $state<string | null>(null);
  let error = $state<string | null>(null);
  const md = /\.(md|markdown)$/i.test(f.file.name) || f.file.kind === 'markdown';

  $effect(() => {
    fileBytes(f.space, f.ask, f.file)
      .then((b) => (text = new TextDecoder().decode(b)))
      .catch((e) => (error = failText(e)));
  });
</script>

<Screen
  title={f.file.name}
  sub={`${md ? t('mobile.files.markdown') : t('mobile.files.text')} · ${fSize(f.file.size)}`}
  label={f.file.name}
  onClose={closeSheet}
>
  {#if error}
    <p class="mk-err" role="alert">{t('inbox.files.failed', { name: f.file.name, error })}</p>
  {:else if text === null}
    <p class="note" role="status"><i class="m-dot run" aria-hidden="true"></i>{t('inbox.files.loading', { name: f.file.name })}</p>
  {:else if md}
    <div class="md doc">
      <!-- eslint-disable-next-line svelte/no-at-html-tags -- renderMarkdown sanitizes (DOMPurify) -->
      {@html renderMarkdown(text)}
    </div>
  {:else}
    <pre class="doc">{text}</pre>
  {/if}
</Screen>

<style>
  /* ESC-842, direction B: what it is and its weight in the header's meta; a Markdown read at the body's size, a text in
     its well, in mono as a terminal shows it. */
  .doc {
    margin: 0;
    padding-top: 6px;
    font-size: var(--body);
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  pre.doc {
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: var(--r-b);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    white-space: pre-wrap;
    font-family: var(--mono);
    font-size: 13px;
    line-height: 20px;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    font-size: var(--title);
    font-weight: 600;
    letter-spacing: -0.015em;
    line-height: 1.25;
    margin: 20px 0 8px;
  }
  .md :global(h2),
  .md :global(h3) {
    font-size: 16px;
  }
  .md :global(pre) {
    padding: 10px 12px;
    border-radius: var(--r-b);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    overflow-x: auto;
  }
  .md :global(a) {
    color: var(--p-ink);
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

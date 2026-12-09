<script lang="ts">
  // The viewer of a request's renders (MO-5, `docs/MOBILE.md` § 3.6): one at a time, full width, in a well of the
  // sheet; « Sombre · Clair » shows the same option in the other theme, the arrows and a swipe go from one to the next, a
  // double touch zooms (the system's pinch too). Its option's letter and label in the header (ESC-842, direction B: the
  // theme's tabs underlined and the arrows under the thumb, the count in tabular figures between them).
  import Icon from '$shared/components/Icon.svelte';
  import { isLight, letter } from '$shared/lib/inbox/rules';
  import { t } from '$shared/lib/i18n';
  import type { AskFile } from '$shared/lib/types';
  import { overlay } from '../lib/feed.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import AskImg from './AskImg.svelte';
  import Screen from './Screen.svelte';

  const v = overlay.viewer!;
  let index = $state(v.index);
  let zoomed = $state(false);
  let startX = 0;

  const file = $derived(v.files[index]);
  const option = $derived(v.ask.options.find((o) => o.id === file?.option) ?? null);
  /** The same option's render in the other theme, when there is one. */
  const twin = $derived(v.files.findIndex((f) => f !== file && f.option === file?.option && isLight(f) !== isLight(file)));

  function go(by: number) {
    zoomed = false;
    index = (index + by + v.files.length) % v.files.length;
  }

  function theme(light: boolean) {
    if (isLight(file) !== light && twin >= 0) index = twin;
  }

  const caption = (f: AskFile | undefined) => (option ? `${letter(option.id)} · ${option.label}` : (f?.name ?? ''));
</script>

<Screen
  title={caption(file)}
  sub={t('mobile.viewer.nth', { n: index + 1, total: v.files.length })}
  label={t('mobile.viewer.label')}
  onClose={closeSheet}
>
  <div
    class="stage"
    class:zoomed
    role="img"
    aria-label={caption(file)}
    title={t('mobile.viewer.zoom')}
    ondblclick={() => (zoomed = !zoomed)}
    ontouchstart={(e) => (startX = e.touches[0].clientX)}
    ontouchend={(e) => {
      const dx = e.changedTouches[0].clientX - startX;
      if (!zoomed && Math.abs(dx) > 60) go(dx < 0 ? 1 : -1);
    }}
  >
    {#key file?.file}{#if file}<AskImg space={v.space} ask={v.ask} {file} alt={caption(file)} />{/if}{/key}
  </div>
  {#if option?.description}<p class="desc">{option.description}</p>{/if}
  {#snippet foot()}
    <div class="nav">
      <button type="button" class="arrow" aria-label={t('mobile.viewer.prev')} disabled={v.files.length < 2} onclick={() => go(-1)}>
        <Icon name="left" size={22} />
      </button>
      {#if twin >= 0}
        <span class="seg" role="group" aria-label={t('mobile.viewer.theme')}>
          <button type="button" aria-pressed={!isLight(file)} onclick={() => theme(false)}>{t('mobile.viewer.dark')}</button>
          <button type="button" aria-pressed={isLight(file)} onclick={() => theme(true)}>{t('mobile.viewer.light')}</button>
        </span>
      {:else}
        <span class="count" aria-hidden="true">{index + 1}<span class="of">/{v.files.length}</span></span>
      {/if}
      <button type="button" class="arrow" aria-label={t('mobile.viewer.next')} disabled={v.files.length < 2} onclick={() => go(1)}>
        <Icon name="right" size={22} />
      </button>
    </div>
  {/snippet}
</Screen>

<style>
  /* The render in a well of the sheet, whatever the theme: a hairline around it, the button's corners. */
  .stage {
    margin-top: 12px;
    border-radius: var(--r-b);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    overflow: auto;
    touch-action: pan-y pinch-zoom;
  }
  .stage :global(img) {
    display: block;
    object-fit: contain;
    height: auto;
  }
  .stage.zoomed :global(img) {
    width: 220%;
    max-width: none;
  }
  .desc {
    margin: 12px 0 0;
    font-size: var(--small);
    line-height: 1.45;
    color: var(--soft);
  }
  .nav {
    display: grid;
    grid-template-columns: var(--target) minmax(0, 1fr) var(--target);
    align-items: center;
    gap: var(--gap-target);
  }
  .arrow {
    width: var(--target);
    height: var(--target);
    border: 0;
    border-radius: var(--r-b);
    display: grid;
    place-items: center;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    cursor: pointer;
  }
  .arrow:active {
    background: var(--hover);
  }
  .arrow:disabled {
    opacity: 0.4;
    cursor: default;
  }
  /* The theme as the spaces' tabs: underlined, the one shown in the text's ink. */
  .seg {
    justify-self: center;
    display: inline-flex;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .seg button {
    min-height: var(--target);
    padding: 0 16px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .seg button[aria-pressed='true'] {
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--p-ink);
  }
  .count {
    justify-self: center;
    font-size: var(--body);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .of {
    color: var(--muted);
    font-weight: 500;
  }
  .arrow:focus-visible,
  .seg button:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
</style>

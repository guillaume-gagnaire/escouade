<script lang="ts">
  // The band of a clone that ended while its sheet was closed (MO-10): « portail-v2 est prêt sur Travail · Ouvrir », or
  // that it failed, « Voir » opening « Nouveau projet » on it. The app's state, until MO-6's notification says it too.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { choose } from '../lib/board.svelte';
  import { dismissTold, making, spaceById } from '../lib/create.svelte';
  import { goTab, openSheet } from '../lib/nav.svelte';

  const told = $derived(making.told);
  const name = $derived(told ? (spaceById(told.space)?.name ?? told.space) : '');

  function open() {
    if (!told) return;
    const { space, job } = told;
    dismissTold();
    if (job.state === 'ready' && job.projectId) {
      choose({ space, project: job.projectId });
      goTab('kanban');
    } else {
      openSheet('newProject');
    }
  }
</script>

{#if told}
  {@const failed = told.job.state === 'failed'}
  <div class="band" class:bad={failed} role="status" data-testid="cloned-band">
    <i class="m-dot" aria-hidden="true"></i>
    <span class="tx">
      <span class="l1">
        <b>{told.job.name}</b>
        <span class="st">{failed ? t('mobile.newProject.bandFailedState') : t('mobile.newProject.bandReadyState')}</span>
      </span>
      <span class="l2"><span class="sep">{'· '}</span>{t('mobile.newProject.bandOn', { space: name })}</span>
    </span>
    <button type="button" class="act" onclick={open}>
      {failed ? t('mobile.newProject.bandSee') : t('mobile.newProject.bandOpen')}
    </button>
    <button type="button" class="x" aria-label={t('mobile.newProject.bandDismiss')} onclick={dismissTold}>
      <Icon name="close" size={16} />
    </button>
  </div>
{/if}

<style>
  /* ESC-842, direction B: a row of the sheet as the spaces' bands, in fixed columns: the dot, the project and its state
     in a coloured word (ready in green, failed in red), the space in meta, « Ouvrir » and its cross. */
  .band {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    min-height: calc(var(--target) + 12px);
    padding: 6px calc(var(--gut) - 8px + var(--safe-right)) 6px calc(var(--gut) + var(--safe-left));
    background: color-mix(in oklch, var(--run) 8%, transparent);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, var(--run) 30%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--run) 30%, transparent);
    color: var(--run);
  }
  .band.bad {
    background: color-mix(in oklch, var(--del) 9%, transparent);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, var(--del) 32%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--del) 32%, transparent);
    color: var(--del);
  }
  .m-dot {
    background: currentColor;
  }
  .tx {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .l1 {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--body);
  }
  b {
    font-weight: 600;
    color: var(--text);
  }
  .st {
    font-weight: 600;
  }
  .l2 {
    font-size: var(--meta);
    color: var(--soft);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sep {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: pre;
  }
  button {
    flex: none;
    min-height: var(--target);
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    font: inherit;
    cursor: pointer;
  }
  button:active {
    background: var(--hover);
  }
  button:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: -2px;
  }
  .act {
    padding: 0 10px;
    color: inherit;
    font-size: var(--body);
    font-weight: 600;
  }
  .x {
    width: var(--target);
    display: grid;
    place-items: center;
    color: var(--muted);
  }
</style>

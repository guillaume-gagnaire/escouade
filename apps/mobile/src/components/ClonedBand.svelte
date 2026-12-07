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
  <div class="band" class:bad={told.job.state === 'failed'} role="status">
    <Icon name={told.job.state === 'failed' ? 'warn' : 'check'} size={18} />
    <span class="tx">
      {told.job.state === 'failed'
        ? t('mobile.newProject.bandFailed', { name: told.job.name, space: name })
        : t('mobile.newProject.bandReady', { name: told.job.name, space: name })}
    </span>
    <button type="button" class="act" onclick={open}>
      {told.job.state === 'failed' ? t('mobile.newProject.bandSee') : t('mobile.newProject.bandOpen')}
    </button>
    <button type="button" class="x" aria-label={t('mobile.newProject.bandDismiss')} onclick={dismissTold}>
      <Icon name="close" size={16} />
    </button>
  </div>
{/if}

<style>
  .band {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 4px calc(var(--gut) + var(--safe-right)) 8px calc(var(--gut) + var(--safe-left));
    padding: 4px 4px 4px 12px;
    border-radius: var(--r-m);
    background: color-mix(in oklch, var(--add) 14%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--add) 35%, transparent);
    color: var(--text);
    font-size: var(--small);
  }
  .band.bad {
    background: color-mix(in oklch, var(--del) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 35%, transparent);
  }
  .tx {
    flex: 1;
    min-width: 0;
  }
  .act {
    flex: none;
    min-height: var(--target);
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--text);
    font: inherit;
    font-weight: 650;
    cursor: pointer;
  }
  .x {
    flex: none;
    width: var(--target);
    height: var(--target);
    border: 0;
    border-radius: var(--r-m);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
</style>

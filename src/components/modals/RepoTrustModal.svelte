<script lang="ts">
  // The question of the trust of a repository's agent settings (ESC-945): what would run, harness by harness, before the
  // user gives it. The trust goes with the fingerprint of what is shown: the backend refuses it if the files changed
  // since, and asks again when a pull changes them.
  import { t } from '../../lib/i18n';
  import { api } from '../../lib/ipc';
  import { shortList } from '../../lib/repo-settings';
  import { settingsForm } from '../../lib/settings.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import RepoRunList from '../RepoRunList.svelte';
  import Modal from './Modal.svelte';

  let { projectId }: { projectId: string } = $props();

  const project = $derived(app.projects.find((p) => p.id === projectId) ?? null);
  const seen = $derived(project?.shared?.repoSettings ?? null);
  let busy = $state(false);

  async function trust() {
    if (!project || busy) return;
    busy = true;
    const p = await app.run(api.projectRepoTrust(project.id, true, seen?.fingerprint));
    busy = false;
    if (!p) return;
    app.replaceProject(p);
    settingsForm.refresh(p);
    app.modal = null;
    app.toast(t('settings.repoTrust.trusted'));
  }
</script>

<Modal title={t('settings.repoTrust.askTitle')} width={640} onclose={() => (app.modal = null)}>
  {#snippet lead()}<span class="lead"><Icon name="shield" size={16} /></span>{/snippet}
  <p class="p">{t('settings.repoTrust.askBody', { name: project?.name ?? '' })}</p>
  {#if seen?.changed?.length}
    <p class="changed">
      {t('settings.repoTrust.changed', {
        files: shortList(seen.changed, (n) => t('settings.repoTrust.more', { count: n })),
      })}
    </p>
  {/if}
  <div class="list">
    <RepoRunList harnesses={seen?.harnesses ?? []} />
  </div>
  {#if seen?.apiAddress}
    <p class="address">{t('settings.repoTrust.address', { setting: seen.apiAddress })}</p>
  {/if}
  <p class="again">{t('settings.repoTrust.askAgain')}</p>
  {#snippet footer()}
    <button class="btn" disabled={busy} style="margin-right: auto" onclick={() => (app.modal = null)}>
      {t('common.cancel')}
    </button>
    <button class="btn primary" disabled={busy || !project} onclick={trust}>{t('settings.repoTrust.trust')}</button>
  {/snippet}
</Modal>

<style>
  .lead {
    display: inline-flex;
    color: var(--muted);
  }
  .p,
  .again,
  .changed,
  .address {
    margin: 0;
    line-height: 1.55;
  }
  .p {
    color: var(--soft);
  }
  .changed,
  .address {
    color: var(--warn-ink);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .again {
    color: var(--muted);
    font-size: 12px;
  }
  .list {
    max-height: 46vh;
    overflow: auto;
  }
</style>

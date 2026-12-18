<script lang="ts">
  // The band of a repository with its own agent settings (ESC-933): its agents start without them until the user
  // trusts them. Said once, in a sentence; « Plus tard » leaves the choice in Réglages › Projets › Équipe.
  import { t } from '../lib/i18n';
  import { api } from '../lib/ipc';
  import { repoBand, shortList } from '../lib/repo-settings';
  import { app } from '../lib/state.svelte';
  import type { Project } from '../lib/types';
  import Icon from './Icon.svelte';

  const waiting = $derived(repoBand(app.project));
  let busy = $state(false);

  async function act(call: (id: string) => Promise<Project>) {
    if (!app.project || busy) return;
    busy = true;
    try {
      const p = await app.run(call(app.project.id));
      if (p) app.replaceProject(p);
    } finally {
      busy = false;
    }
  }
</script>

{#if waiting && app.project}
  <div class="repo-band" role="status" data-testid="repo-trust-band">
    <Icon name="shield" size={14} />
    <span class="msg">
      {t('settings.repoTrust.band', {
        name: app.project.name,
        files: shortList(waiting, (n) => t('settings.repoTrust.more', { count: n })),
      })}
    </span>
    <button class="btn small" disabled={busy} onclick={() => act((id) => api.projectRepoTrust(id, true))}>
      {t('settings.repoTrust.trust')}
    </button>
    <button class="btn ghost small" disabled={busy} onclick={() => act((id) => api.projectRepoBandDismiss(id))}>
      {t('settings.repoTrust.later')}
    </button>
  </div>
{/if}

<style>
  .repo-band {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 6px;
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12.5px;
    color: var(--p-ink);
    background: var(--p-soft);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--p-ink) 25%, transparent);
  }
  .msg {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>

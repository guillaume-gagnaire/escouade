<script lang="ts">
  // « Réglages d’agent du dépôt » (ESC-933): whether the project's agents take the settings its repository gives their
  // harness (hooks, MCP servers, variables, permissions), and the mode and harness of its .escouade.yml. Acts at once, and
  // can be taken back; the address of an API set by the repository is never taken, trusted or not. What would run is
  // shown harness by harness, and the trust goes with the fingerprint of what is shown (ESC-945).
  import { t } from '../../lib/i18n';
  import { api } from '../../lib/ipc';
  import { repoTrusted, shortList } from '../../lib/repo-settings';
  import { settingsForm } from '../../lib/settings.svelte';
  import { app } from '../../lib/state.svelte';
  import type { Project } from '../../lib/types';
  import RepoRunList from '../RepoRunList.svelte';
  import Group from './Group.svelte';
  import Row from './Row.svelte';
  import Switch from './Switch.svelte';

  let { project }: { project: Project } = $props();

  const trusted = $derived(repoTrusted(project));
  const seen = $derived(project.shared?.repoSettings ?? null);
  let busy = $state(false);

  async function set(on: boolean) {
    if (busy) return;
    busy = true;
    const p = await app.run(api.projectRepoTrust(project.id, on, on ? seen?.fingerprint : undefined));
    if (p) {
      app.replaceProject(p);
      settingsForm.refresh(p);
      app.toast(on ? t('settings.repoTrust.trusted') : t('settings.repoTrust.untrusted'));
    }
    busy = false;
  }
</script>

<Group title={t('settings.repoTrust.title')} anchor="repo-settings">
  <Row
    row="repoTrust"
    label={t('settings.repoTrust.label')}
    desc={trusted ? t('settings.repoTrust.descOn') : t('settings.repoTrust.descOff')}
  >
    <Switch label={t('settings.repoTrust.label')} on={trusted} disabled={busy} onchange={set} />
    {#snippet extra()}
      <p class="found" data-testid="repo-settings-found">
        {seen?.files.length ? t('settings.repoTrust.found', { files: seen.files.join(', ') }) : t('settings.repoTrust.none')}
      </p>
      {#if seen?.changed?.length}
        <p class="address">
          {t('settings.repoTrust.changed', {
            files: shortList(seen.changed, (n) => t('settings.repoTrust.more', { count: n })),
          })}
        </p>
      {/if}
      {#if seen?.apiAddress}
        <p class="address">{t('settings.repoTrust.address', { setting: seen.apiAddress })}</p>
      {/if}
      {#if seen?.harnesses?.length}
        <div class="runs"><RepoRunList harnesses={seen.harnesses} /></div>
      {/if}
    {/snippet}
  </Row>
</Group>

<style>
  .found,
  .address {
    margin: 4px 0 0;
    max-width: 64ch;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .address {
    color: var(--warn-ink);
  }
  .runs {
    max-width: 72ch;
    margin-top: 10px;
  }
</style>

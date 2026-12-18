<script lang="ts">
  // What a repository's agent settings would run, harness by harness (ESC-945): the commands of the hooks, the servers,
  // the variables (their names: a value may be a secret of the machine), the other commands, plugins and programs. Read
  // by the backend from the folder; the same list in the question and in Réglages › Projets › Équipe.
  import { t } from '../lib/i18n';
  import type { HarnessRun } from '../lib/types';

  let { harnesses }: { harnesses: HarnessRun[] } = $props();
</script>

<div class="runs" data-testid="repo-run-list">
  {#each harnesses as h (h.engine)}
    <section class="harness" aria-label={h.name}>
      <header>
        <span class="name">{h.name}</span>
        <span class="files mono">{h.files.join(', ')}</span>
      </header>
      {#if h.items.length}
        <ul>
          {#each h.items as i, n (n)}
            <li>
              <span class="kind">{t(`settings.repoTrust.kinds.${i.kind}`)}</span>
              <span class="what">
                <span class="key mono">{i.name}</span>
                {#if i.detail}<span class="detail mono">{i.detail}</span>{/if}
              </span>
            </li>
          {/each}
        </ul>
        {#if h.more}<p class="more">{t('settings.repoTrust.more', { count: h.more })}</p>{/if}
      {:else}
        <p class="more">{t('settings.repoTrust.nothing')}</p>
      {/if}
    </section>
  {/each}
</div>

<style>
  .runs {
    display: grid;
    gap: 12px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line);
  }
  .name {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 550;
  }
  .files {
    min-width: 0;
    color: var(--muted);
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    gap: 10px;
    padding: 5px 0;
    border-top: 1px solid color-mix(in oklch, var(--line) 60%, transparent);
    font-size: 12.5px;
    line-height: 1.45;
  }
  li:first-child {
    border-top: none;
  }
  .kind {
    color: var(--muted);
    font-size: 12px;
    font-weight: 550;
  }
  .what {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    min-width: 0;
  }
  .key {
    color: var(--text);
  }
  .detail {
    min-width: 0;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .more {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
</style>

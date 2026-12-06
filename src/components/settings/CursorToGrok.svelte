<script lang="ts">
  import { t } from '../../lib/i18n';
  import { HARNESS_PLUGINS, harnessInstalled } from '../../lib/installed';
  import { plugins } from '../../lib/plugins-view.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';

  // Cursor CLI became Grok Build (GB-6, docs/GROK-BUILD.md §4): the band of Cursor's card in
  // Réglages › Comptes et harness. Nothing moves by itself: « Passer à Grok Build » installs the plugin dev.escouade.grok by Escouade's own
  // gesture (read from the store, then its window of consent in the view Plugins, the settings closed); once it is
  // installed, the band says what comes next: each account connected anew (« Connecter dans Grok Build » on its row),
  // each agent moved by « Continuer sur Grok Build », one at a time.

  const installed = $derived(harnessInstalled('grok'));

  /** The plugin read from the store and shown in its window of consent; nothing installed before « Installer ». */
  function switchToGrok() {
    app.modal = null;
    app.openPlugins();
    void plugins.fromStore(HARNESS_PLUGINS.grok);
  }
</script>

<div class="to-grok" role="note" data-testid="cursor-to-grok">
  <Icon name="info" size={14} />
  {#if installed}
    <p>{t('accounts.tab.toGrok.installed')}</p>
  {:else}
    <p><b>{t('accounts.tab.toGrok.became')}</b> {t('accounts.tab.toGrok.stay')}</p>
    <button class="btn primary" type="button" onclick={switchToGrok}>{t('accounts.tab.toGrok.switch')}</button>
  {/if}
</div>

<style>
  .to-grok {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 10px 0 4px;
    padding: 10px 12px;
    border-radius: 9px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .to-grok :global(svg) {
    flex: none;
    color: var(--p-ink);
  }
  p {
    flex: 1;
    margin: 0;
    text-wrap: pretty;
  }
  b {
    color: var(--text);
    font-weight: 600;
  }
  .btn {
    flex: none;
  }
</style>

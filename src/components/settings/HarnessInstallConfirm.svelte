<script lang="ts">
  import { onMount } from 'svelte';
  import { installCommand, machineName } from '../../lib/harness-install.svelte';
  import { t } from '../../lib/i18n';
  import { api } from '../../lib/ipc';
  import type { EngineDecl } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import Modal from '../modals/Modal.svelte';

  // « Installer » asked first (ESC-733): the exact command that runs, for the system of the machine of the space, where it
  // runs, and where it comes from — the plugin that words it, with the warning of SEC-30 for one of anyone's.
  let { decl, onConfirm, onclose }: { decl: EngineDecl; onConfirm: () => void; onclose: () => void } = $props();

  const machine = $derived(machineName());
  const command = $derived(installCommand(decl));
  /** The plugin of the app's own that brings it, named once read. */
  let plugin = $state<string | null>(null);
  onMount(async () => {
    if (!decl.installFrom) plugin = await api.harnessPluginOf(decl.id).catch(() => null);
  });

  function go() {
    onConfirm();
    onclose();
  }
</script>

<Modal title={t('settings.claude.installRun.title', { harness: decl.name, machine })} width={560} {onclose}>
  {#snippet lead()}<span class="lead"><Icon name="download" size={16} /></span>{/snippet}
  <p class="p">{t('settings.claude.installRun.runs', { machine })}</p>
  <code class="mono cmd" data-testid="install-confirm-command">{command}</code>
  {#if decl.installFrom}
    <!-- Worded by a plugin of anyone's, not by Escouade (SEC-30). -->
    <p class="p warn" data-command-from={decl.installFrom}>{t('plugins.harness.commandFrom', { plugin: decl.installFrom })}</p>
  {:else}
    <p class="p soft" data-command-from={plugin ?? ''}>
      {plugin ? t('settings.claude.installRun.fromEscouade', { plugin }) : t('settings.claude.installRun.fromEscouadeNoId')}
    </p>
  {/if}
  <p class="p soft">{t('settings.claude.installRun.journal', { machine })}</p>
  {#snippet footer()}
    <button class="btn" onclick={onclose}>{t('common.cancel')}</button>
    <button class="btn primary" onclick={go}>{t('settings.claude.installRun.confirm')}</button>
  {/snippet}
</Modal>

<style>
  .p {
    margin: 0;
    color: var(--soft);
    line-height: 1.55;
  }
  .soft {
    color: var(--muted);
    font-size: 12.5px;
  }
  .warn {
    color: var(--warn-ink);
    font-size: 12.5px;
  }
  .cmd {
    display: block;
    padding: 8px 10px;
    border-radius: 7px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12.5px;
    user-select: all;
    overflow-wrap: anywhere;
  }
  .lead {
    display: inline-flex;
    color: var(--p-ink);
  }
</style>

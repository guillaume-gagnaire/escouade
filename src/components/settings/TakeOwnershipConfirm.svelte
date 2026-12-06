<script lang="ts">
  import { t } from '../../lib/i18n';
  import Icon from '../Icon.svelte';
  import Modal from '../modals/Modal.svelte';

  // ESC-82: « Prendre la propriété » does nothing without the user's consent, asked here over « Ses fichiers », which keeps
  // its draft: what changes (the owner of the folder's top, from the Administrators group to their account) and what stays.
  let {
    path,
    onConfirm,
    onclose,
  }: {
    /** The refused folder whose owner is the Administrators group. */
    path: string;
    onConfirm: () => void | Promise<void>;
    onclose: () => void;
  } = $props();
  let busy = $state(false);

  async function go() {
    busy = true;
    await onConfirm();
    busy = false;
    onclose();
  }
</script>

<Modal title={t('settings.project.takeOwnershipTitle')} width={520} {onclose}>
  {#snippet lead()}<span class="lead"><Icon name="lock" size={16} /></span>{/snippet}
  <p class="p" data-testid="take-ownership-confirm">{t('settings.project.takeOwnershipBody', { path })}</p>
  {#snippet footer()}
    <button class="btn" onclick={onclose}>{t('common.cancel')}</button>
    <button class="btn primary" disabled={busy} onclick={go}>{t('settings.project.takeOwnership')}</button>
  {/snippet}
</Modal>

<style>
  .p {
    margin: 0;
    color: var(--soft);
    line-height: 1.55;
  }
  .lead {
    display: inline-flex;
    color: var(--wait);
  }
</style>

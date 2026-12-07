<script lang="ts">
  // A port of the server asked in the browser's page (BC-3, ESC-714): « Ouvre un tunnel vers le port 5173 du serveur »,
  // the line `ssh -L` to copy, then « Ouvrir » at the user's gesture (the address as it is: there is no relay in the
  // page). Its notice is `poste/tunnel.svelte.ts`'s.
  import { t } from '../../lib/i18n';
  import { poste } from '../../lib/poste';
  import { tunnel } from '../../lib/poste/tunnel.svelte';
  import Icon from '../Icon.svelte';

  let copied = $state(false);

  async function copy(line: string) {
    await navigator.clipboard.writeText(line).catch(() => {});
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

{#if tunnel.notice}
  {@const n = tunnel.notice}
  <div class="tunnel" role="status" data-testid="browser-tunnel">
    <p>{t('browser.tunnel.lead', { port: n.port })}</p>
    <code class="mono" data-testid="browser-tunnel-line">{n.line}</code>
    <div class="acts">
      <button class="btn" onclick={() => copy(n.line)}>
        <Icon name="copy" size={13} />{copied ? t('browser.tunnel.copied') : t('browser.tunnel.copy')}
      </button>
      <button
        class="btn primary"
        onclick={() =>
          void poste()
            .openUrl(n.address)
            .catch(() => {})}
      >
        <Icon name="ext" size={13} />{t('browser.tunnel.open', { port: n.port })}
      </button>
      <button class="btn ghost" aria-label={t('common.close')} onclick={() => (tunnel.notice = null)}>
        <Icon name="close" size={13} />
      </button>
    </div>
  </div>
{/if}

<style>
  .tunnel {
    position: fixed;
    right: 16px;
    bottom: 40px;
    z-index: 60;
    display: grid;
    gap: 8px;
    width: min(440px, calc(100vw - 32px));
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--panel);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 12px 32px rgb(0 0 0 / 0.22);
    font-size: 12.5px;
  }
  p {
    margin: 0;
    color: var(--text);
    line-height: 1.45;
  }
  code {
    padding: 4px 8px;
    border-radius: 6px;
    background: var(--well);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>

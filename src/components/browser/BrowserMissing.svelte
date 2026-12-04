<script lang="ts">
  // What the page escouade-server serves does not do (BC-3, ESC-714, docs/REMOTE.md « Le client navigateur, BC-3 »),
  // said in Réglages › Serveurs of the page (and its voice in Réglages › Voix, `only`): the voice, the ports of the
  // server relayed (a tunnel to open, its line `ssh -L` to copy), the return of an account's sign-in on `localhost`, the
  // update built in, « Afficher dans l'Explorateur ». A gesture that asks one of them is refused, and says it too.
  import { t } from '../../lib/i18n';
  import { tunnelLine } from '../../lib/server-moves.svelte';
  import Icon from '../Icon.svelte';

  let { only }: { only?: 'voice' } = $props();

  /** The port of the example: Vite's, the usual test server of an agent. */
  const PORT = 5173;
  const line = $derived(tunnelLine(PORT));
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(line).catch(() => {});
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<section class="missing" data-testid="browser-missing">
  {#if !only}<h3>{t('browser.missing.title')}</h3>{/if}
  <ul>
    <li data-missing="voice"><Icon name="mic" size={13} /><span>{t('browser.missing.voice')}</span></li>
    {#if !only}
      <li data-missing="ports">
        <Icon name="server" size={13} />
        <span>
          {t('browser.missing.ports', { port: PORT })}
          <span class="line">
            <code class="mono" data-testid="browser-missing-line">{line}</code>
            <button class="btn ghost" onclick={copy}
              ><Icon name="copy" size={12} />{copied ? t('browser.tunnel.copied') : t('browser.tunnel.copy')}</button
            >
          </span>
        </span>
      </li>
      <li data-missing="signin"><Icon name="key" size={13} /><span>{t('browser.missing.signIn')}</span></li>
      <li data-missing="update"><Icon name="download" size={13} /><span>{t('browser.missing.update')}</span></li>
      <li data-missing="reveal"><Icon name="folder" size={13} /><span>{t('browser.missing.reveal')}</span></li>
    {/if}
  </ul>
</section>

<style>
  .missing {
    display: grid;
    gap: 8px;
    margin-top: 18px;
  }
  h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.45;
  }
  li > :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
  }
  code {
    padding: 3px 7px;
    border-radius: 6px;
    background: var(--well);
    color: var(--text);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
</style>

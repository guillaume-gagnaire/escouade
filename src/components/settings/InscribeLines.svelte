<script lang="ts">
  // The two lines that inscribe this computer in a new server's configuration (docs/TEAM-MULTI.md § 4.5, § 5, P4):
  // ESCOUADE_OWNER, public, and ESCOUADE_CLAIM_KEY, a secret of one use: masked, copied whole, never shown. Given by
  // « Ajouter un serveur » (ClaimServer) and by « Installer un serveur » for who has no Coolify (InstallServer).
  // Beside them, a setup key ready to pose (ESC-977): a UUID v4 drawn here, its line ESCOUADE_SETUP_KEY=… masked and
  // copied whole, kept nowhere: the user pastes it back in « Ajouter un serveur » once the server says it waits.
  import { t } from '../../lib/i18n';
  import { claimLines, drawSetupKey, type ClaimLines } from '../../lib/servers.svelte';
  import Icon from '../Icon.svelte';

  let { team, after }: { team: boolean; after: string } = $props();

  let lines = $state<ClaimLines | null>(null);
  let copied = $state('');

  const program = $derived(team ? 'escouade-team-server' : 'escouade-server');
  const IMAGE = $derived(`ghcr.io/guillaume-gagnaire/escouade/${program}`);
  const ownLine = $derived(lines ? `ESCOUADE_OWNER=${lines.owner}` : '');
  const keyLine = $derived(lines ? `ESCOUADE_CLAIM_KEY=${lines.claimKey}` : '');
  const keyShown = 'ESCOUADE_CLAIM_KEY=••••••••••••••••';
  // Drawn once for this screen, kept nowhere else.
  const setupLine = `ESCOUADE_SETUP_KEY=${drawSetupKey()}`;
  const setupShown = 'ESCOUADE_SETUP_KEY=••••••••-••••-••••-••••-••••••••••••';

  $effect(() => {
    void claimLines()
      .then((l) => (lines = l))
      .catch(() => {});
  });

  async function copy(text: string, which: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = which;
      setTimeout(() => (copied = copied === which ? '' : copied), 1500);
    } catch {
      /* the clipboard refused: the line stays to select */
    }
  }

  const examples = $derived(
    lines
      ? [
          { label: 'Coolify', text: `${ownLine}\n${keyShown}` },
          {
            label: 'Docker',
            text: `docker run -d --name ${program} -e ESCOUADE_OWNER=${lines.owner} -e ESCOUADE_CLAIM_KEY=… -v escouade:/data ${IMAGE}`,
          },
          {
            label: 'Compose',
            text: `services:\n  ${program}:\n    image: ${IMAGE}\n    environment:\n      ESCOUADE_OWNER: ${lines.owner}\n      ESCOUADE_CLAIM_KEY: …`,
          },
          {
            label: 'systemd',
            text: `[Service]\nEnvironment=ESCOUADE_OWNER=${lines.owner}\nEnvironment=ESCOUADE_CLAIM_KEY=…\nExecStart=/usr/local/bin/${team ? `${program} serve --data /var/lib/${program}` : `${program} --listen 0.0.0.0`}`,
          },
        ]
      : [],
  );
</script>

{#if lines}
  <div class="line mono">
    <span data-testid="claim-owner-line">{ownLine}</span>
    <button class="btn sm" onclick={() => void copy(ownLine, 'owner')}>
      <Icon name="copy" size={12} />{copied === 'owner' ? t('servers.add.claim.copied') : t('servers.add.claim.copy')}
    </button>
  </div>
  <div class="line mono">
    <span data-testid="claim-key-line">{keyShown}</span>
    <button class="btn sm" onclick={() => void copy(keyLine, 'key')}>
      <Icon name="copy" size={12} />{copied === 'key' ? t('servers.add.claim.copied') : t('servers.add.claim.copy')}
    </button>
  </div>
  <p>{after}</p>
  <div class="setup" data-testid="setup-key-offer">
    <b>{t('servers.add.claim.setupOfferTitle')}</b>
    <p>{t('servers.add.claim.setupOfferText')}</p>
    <div class="line mono">
      <span data-testid="setup-key-line">{setupShown}</span>
      <button class="btn sm" onclick={() => void copy(setupLine, 'setup')} data-testid="setup-key-copy">
        <Icon name="copy" size={12} />{copied === 'setup' ? t('servers.add.claim.copied') : t('servers.add.claim.copy')}
      </button>
    </div>
  </div>
  <details class="examples">
    <summary>{t('servers.add.claim.examples')}</summary>
    {#each examples as e (e.label)}
      <div class="ex">
        <b>{e.label}</b>
        <pre class="mono">{e.text}</pre>
      </div>
    {/each}
  </details>
{/if}

<style>
  p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .line {
    display: flex;
    gap: 8px;
    align-items: center;
    min-width: 0;
    padding: 6px 6px 6px 10px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12px;
  }
  .line span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .setup {
    display: grid;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .setup b {
    font-size: 12.5px;
    font-weight: 620;
  }
  .examples summary {
    color: var(--soft);
    font-size: 12px;
    cursor: pointer;
  }
  .ex {
    display: grid;
    gap: 4px;
    margin-top: 8px;
    font-size: 12px;
  }
  .ex pre {
    margin: 0;
    padding: 8px 10px;
    overflow-x: auto;
    border-radius: 8px;
    background: var(--well);
    font-size: 11.5px;
    white-space: pre;
  }
</style>

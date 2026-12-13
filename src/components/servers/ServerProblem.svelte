<script lang="ts">
  // A state of a connection to a server (ESC-537, docs/SERVER-UX.md § 3): what happened, what did not change, and the
  // next gesture. What the server said is shown as text, never run. A server known from before EX-6 (ESC-876) says to
  // add it again by its https address, with « Ajouter un serveur ».
  import type { Snippet } from 'svelte';
  import type { ServerProblem } from '../../lib/connection.svelte';
  import { fDate, fTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { openConnect } from '../../lib/servers.svelte';
  import Icon from '../Icon.svelte';

  let {
    problem,
    host,
    name,
    actions,
  }: {
    problem: ServerProblem;
    /** Its address as the user knows it. */
    host: string;
    /** The space's name (« Travail »), when it is one already. */
    name?: string;
    actions?: Snippet;
  } = $props();

  const space = $derived(name || host);

  /** The title of the state. */
  const title = $derived.by(() => {
    switch (problem.kind) {
      case 'addAgain':
        return t('servers.problem.addAgain.title', { name: space });
      case 'noEscouade':
        return t('servers.problem.noEscouade.title');
      case 'version':
        return t('servers.problem.version.title', { name: space });
      case 'revoked':
        return t('servers.problem.revoked.title', { name: space });
      case 'policy':
        return t('servers.problem.policy.title');
      case 'code':
        return t('servers.problem.code.title');
      default:
        return t('servers.problem.other.title');
    }
  });

  const revokedLine = $derived.by(() => {
    if (problem.kind !== 'revoked') return '';
    const r = problem.revoked;
    if (!r) return t('servers.problem.revoked.unknown');
    const date = t('format.dateTime', { date: fDate(r.at), time: fTime(r.at) });
    return r.by ? t('servers.problem.revoked.when', { date, by: r.by }) : t('servers.problem.revoked.whenServer', { date });
  });
</script>

<div class="problem" role="alertdialog" aria-label={title} data-testid="server-problem" data-kind={problem.kind}>
  <h3 class="t" class:bad={problem.kind !== 'version' && problem.kind !== 'revoked' && problem.kind !== 'addAgain'}>
    <Icon name={problem.kind === 'revoked' || problem.kind === 'addAgain' ? 'unlink' : 'warn'} size={17} />
    <span>{title}</span>
  </h3>

  {#if problem.kind === 'addAgain'}
    <p data-testid="server-add-again">{t('servers.problem.addAgain.text')} {t('servers.problem.agentsGoOn')}</p>
  {:else if problem.kind === 'noEscouade'}
    <p>{t('servers.problem.noEscouade.text')} {t('servers.problem.unchanged')}</p>
    {#if problem.output}<div class="code" aria-label={t('servers.problem.output')}><span class="e">{problem.output}</span></div>{/if}
  {:else if problem.kind === 'version' && problem.beforeProtocols}
    <!-- A server of before the protocols (ESC-855): the server to update, once; never this computer. -->
    <p data-testid="server-before-protocols">
      {t('servers.problem.version.beforeProtocols', { client: problem.client, server: problem.server })}
    </p>
    <p>{t('servers.problem.version.updateServer', { client: problem.client })} {t('servers.problem.agentsGoOn')}</p>
  {:else if problem.kind === 'version'}
    <p>{t('servers.problem.version.text', { client: problem.client, server: problem.server })}</p>
    <p>
      {problem.update === 'client'
        ? t('servers.problem.version.updateClient', { server: problem.server })
        : t('servers.problem.version.updateServer', { client: problem.client })}
      {t('servers.problem.agentsGoOn')}
    </p>
  {:else if problem.kind === 'revoked'}
    <p>{revokedLine} {t('servers.problem.revoked.text', { name: space })}</p>
    <p class="hint"><Icon name="info" size={12} />{t('servers.problem.revoked.hint')}</p>
  {:else if problem.kind === 'policy'}
    <p>{problem.message} {t('servers.problem.unchanged')}</p>
  {:else if problem.kind === 'refused' || problem.kind === 'code'}
    <p>{problem.message}</p>
  {/if}

  {#if problem.kind === 'addAgain' || actions}
    <div class="acts">
      {#if problem.kind === 'addAgain'}
        <button class="btn primary" onclick={() => openConnect()} data-testid="server-add-again-open">
          <Icon name="plus" size={13} />{t('servers.problem.addAgain.open')}
        </button>
      {/if}
      {#if actions}{@render actions()}{/if}
    </div>
  {/if}
</div>

<style>
  .problem {
    display: grid;
    gap: 14px;
    align-content: start;
    min-width: 0;
  }
  .t {
    display: flex;
    gap: 10px;
    align-items: center;
    margin: 0;
    font-size: 16px;
    font-weight: 640;
    letter-spacing: -0.01em;
    color: var(--text);
  }
  .t.bad {
    color: var(--del);
  }
  p {
    margin: 0;
    color: var(--soft);
    line-height: 1.55;
    max-width: 62ch;
  }
  .hint {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--dim);
    font-size: 11.5px;
  }
  .code {
    display: grid;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--code-fg);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    border-radius: 8px;
    padding: 9px 12px;
    line-height: 1.6;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 160px;
    overflow: auto;
  }
  .code .e {
    color: var(--del);
  }
  .acts {
    display: flex;
    gap: 8px;
    align-items: center;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
</style>

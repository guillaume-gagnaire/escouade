<script lang="ts">
  import { t } from '../lib/i18n';
  import { fDate, fTime } from '../lib/format';
  import { app } from '../lib/state.svelte';
  import { overseer } from '../lib/overseer.svelte';
  import type { CrashAgent } from '../lib/types';
  import Icon from './Icon.svelte';

  // ESC-81: Escouade stopped brutally (a crash, a process killed, a power cut). The band says when, why when the journal
  // knows, and each agent the stop cut: resumed (a link to it), waiting for its quota, or not, with its reason; « Reprendre »
  // where the user is to do it (a crash loop, the setting off, a resume that failed). It stays until closed.
  const notice = $derived(app.crash);
  const byHand = $derived(notice?.agents.filter((a) => a.state === 'manual' || a.state === 'failed') ?? []);

  function stateText(a: CrashAgent): string {
    if (a.state === 'waiting' && a.at) return t('shell.crash.state.waiting', { time: fTime(a.at) });
    return t(`shell.crash.state.${a.state}`);
  }

  function why(a: CrashAgent): string {
    if (!a.why) return '';
    if (a.why.kind === 'harnessOff') return a.why.reason;
    return t(`shell.crash.why.${a.why.kind}`);
  }

  /** Where the agent is: its project, its ticket. */
  function where(a: CrashAgent): string {
    return [a.overseer ? '' : a.projectName, a.ticket ?? '', a.terminal ? t('shell.crash.terminal') : ''].filter(Boolean).join(' · ');
  }

  function open(a: CrashAgent) {
    if (a.overseer) overseer.open = true;
    else app.selectAgent(a.id);
  }

  const cause = $derived.by(() => {
    const c = notice?.cause;
    if (!c) return '';
    return c.kind === 'memory' ? t('shell.crash.cause.memory') : t('shell.crash.cause.panic', { message: c.message });
  });
</script>

{#if notice}
  <div class="crash-band" role="alert" data-testid="crash-band">
    <Icon name="warn" size={14} />
    <div class="msg">
      <strong>{t('shell.crash.title', { date: fDate(notice.at), time: fTime(notice.at) })}</strong>
      {#if cause}<span class="cause">{cause}</span>{/if}
      {#if notice.looped}
        <p>{t('shell.crash.looped')}</p>
      {:else if !notice.auto && byHand.length}
        <p>{t('shell.crash.off')}</p>
      {/if}
      {#if notice.agents.length}
        <ul>
          {#each notice.agents as a (a.id)}
            <li data-testid="crash-agent" data-state={a.state}>
              {#if a.state === 'skipped' && (a.why?.kind === 'gone' || a.why?.kind === 'projectClosed')}
                <span class="name">{a.name}</span>
              {:else}
                <button class="link name" onclick={() => open(a)}>{a.name}</button>
              {/if}
              {#if where(a)}<span class="where">{where(a)}</span>{/if}
              <span class="state" class:ok={a.state === 'resumed'}
                >{stateText(a)}{#if why(a)}&nbsp;: {why(a)}{/if}</span
              >
              {#if a.note}<span class="note">{a.note}</span>{/if}
              {#if a.state === 'manual' || a.state === 'failed'}
                <button class="small" data-testid="crash-resume" onclick={() => app.crashResume(a.id)}>
                  {t('shell.crash.resume')}
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p>{t('shell.crash.none')}</p>
      {/if}
    </div>
    <div class="actions">
      {#if byHand.length > 1}
        <button class="small" data-testid="crash-resume-all" onclick={() => app.crashResume(null)}>
          {t('shell.crash.resumeAll')}
        </button>
      {/if}
      <button class="small" data-testid="crash-close" onclick={() => app.dismissCrash()}>{t('shell.crash.close')}</button>
    </div>
  </div>
{/if}

<style>
  .crash-band {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 6px;
    padding: 8px 12px;
    border-radius: 8px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--warn-ink);
    background: color-mix(in oklch, var(--warn-ink) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--warn-ink) 35%, transparent);
  }
  .crash-band > :global(svg) {
    margin-top: 2px;
    flex: none;
  }
  .msg {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .cause {
    margin-left: 6px;
  }
  .msg p {
    margin: 4px 0 0;
  }
  ul {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    padding: 2px 0;
  }
  .name {
    font-weight: 600;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .where,
  .note {
    opacity: 0.8;
  }
  .state.ok {
    font-weight: 600;
  }
  li .small {
    margin-left: auto;
  }
  .actions {
    display: flex;
    gap: 6px;
    flex: none;
  }
</style>

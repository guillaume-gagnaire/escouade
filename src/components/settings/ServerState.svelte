<script lang="ts">
  // Réglages › Général of a server's space (ESC-1): the server's state and the end of its log, without a terminal on
  // the server. Read through the window's connection (`server_overview`, `server_logs`), which the server serves to a
  // computer alone, never to a phone. The state is read again every few seconds while shown; the log on « Rafraîchir ».
  import { onDestroy, onMount } from 'svelte';
  import { fDateTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { invoke } from '../../lib/transport';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';
  import Row from './Row.svelte';

  interface Overview {
    version: string;
    startedAt: number;
    api: string;
    supervisor?: 'docker' | 'systemd';
    platform?: 'coolify';
    turns: number;
    busy?: string;
    devices: number;
    data: string;
  }
  interface Logs {
    lines: string[];
    more: boolean;
  }

  let { name }: { name: string } = $props();
  let overview = $state<Overview | null>(null);
  let stateFailed = $state('');
  let logs = $state<Logs | null>(null);
  let logsFailed = $state('');
  let count = $state(200);
  let reading = $state(false);
  let copied = $state(false);
  let box = $state<HTMLPreElement>();
  let timer: ReturnType<typeof setInterval> | undefined;

  async function loadState() {
    try {
      overview = await invoke<Overview | null>('server_overview');
      stateFailed = '';
    } catch (e) {
      stateFailed = String(e);
    }
  }

  async function loadLogs() {
    reading = true;
    try {
      logs = await invoke<Logs>('server_logs', { lines: count });
      logsFailed = '';
      // The newest at the bottom, in view.
      requestAnimationFrame(() => box?.scrollTo({ top: box.scrollHeight }));
    } catch (e) {
      logsFailed = String(e);
    } finally {
      reading = false;
    }
  }

  function more() {
    count = 1000;
    void loadLogs();
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText((logs?.lines ?? []).join('\n'));
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // The lines stay shown, to select.
    }
  }

  onMount(() => {
    void loadState();
    void loadLogs();
    timer = setInterval(() => void loadState(), 5000);
  });
  onDestroy(() => clearInterval(timer));

  const by = $derived(
    overview?.platform === 'coolify'
      ? t('spaces.state.byCoolify')
      : overview?.supervisor === 'docker'
        ? t('spaces.state.byDocker')
        : overview?.supervisor === 'systemd'
          ? t('spaces.state.bySystemd')
          : t('spaces.state.byHand'),
  );
</script>

{#if overview || stateFailed}
  <Group title={t('spaces.state.title', { name })} data-testid="server-state">
    {#if stateFailed}
      <p class="err" role="alert">{t('spaces.state.failed', { error: stateFailed })}</p>
    {/if}
    {#if overview}
      <Row label={t('spaces.state.since', { date: fDateTime(overview.startedAt) })} desc={t('spaces.state.api', { api: overview.api })} />
      <Row label={t('spaces.state.by')} desc={t('spaces.state.data', { data: overview.data })}>
        <span class="val" data-testid="server-by">{by}</span>
      </Row>
      <Row label={overview.turns ? t('spaces.state.turns', { count: overview.turns }) : t('spaces.state.rest')} />
      <Row label={t('spaces.state.devices', { count: overview.devices })}>
        <button class="btn" onclick={() => (app.modal = { kind: 'settings', page: 'devices' })}>{t('spaces.state.seeDevices')}</button>
      </Row>
    {/if}
  </Group>
{/if}

<Group title={t('spaces.logs.title', { name })} note={t('spaces.logs.note', { count })} data-testid="server-logs">
  {#snippet action()}
    <div class="acts">
      <button class="btn ghost" disabled={reading} onclick={() => void loadLogs()}>
        <Icon name="refresh" size={12} />{t('spaces.logs.refresh')}
      </button>
      <button class="btn ghost" disabled={!logs?.lines.length} onclick={() => void copy()}>
        <Icon name={copied ? 'check' : 'copy'} size={12} />{copied ? t('spaces.logs.copied') : t('spaces.logs.copy')}
      </button>
    </div>
  {/snippet}
  {#if logsFailed}
    <p class="err" role="alert">{t('spaces.logs.failed', { error: logsFailed })}</p>
  {/if}
  {#if logs}
    {#if logs.lines.length}
      <!-- Focusable: a long log scrolls with the keyboard too. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre class="log" bind:this={box} tabindex="0" aria-label={t('spaces.logs.title', { name })} data-testid="server-log">{logs.lines.join(
          '\n',
        )}</pre>
      {#if logs.more && count < 1000}
        <div class="acts foot">
          <button class="btn ghost" disabled={reading} onclick={more}>{t('spaces.logs.more')}</button>
        </div>
      {/if}
    {:else}
      <p class="empty">{t('spaces.logs.empty')}</p>
    {/if}
  {/if}
</Group>

<style>
  .val {
    color: var(--soft);
  }
  .acts {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .foot {
    margin-top: 8px;
  }
  .log {
    max-height: 320px;
    margin: 0;
    padding: 10px 12px;
    overflow: auto;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--code-fg);
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .empty {
    margin: 0;
    color: var(--muted);
  }
  .err {
    margin: 0 0 8px;
    color: var(--del);
  }
</style>

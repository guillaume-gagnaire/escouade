<script lang="ts">
  // Réglages › Overseer of a server's space (ESC-34): the team's Overseer of this server, a machine of the team —
  // `escouade-server team overseer on|off|stop|status` without a terminal. Its harness and its model, « Allumer… »,
  // « Éteindre… », « Arrêter… » (without the server), each confirmed, then what it does as the server last said it
  // (`teamoverseer::status_text`), read again every few seconds while shown. The server reads the setting again within
  // its pass and judges it by the team's policies, as from the terminal. A computer's alone, journaled by the server.
  import { onDestroy, onMount } from 'svelte';
  import { engineOf, engineOptions } from '../../lib/engines';
  import { t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import Group from './Group.svelte';
  import Row from './Row.svelte';

  interface State {
    enabled: boolean;
    stopped: boolean;
    engine: string;
    model: string;
    text: string;
  }
  type Gesture = 'on' | 'off' | 'stop';

  let { name, every = 5000 }: { name: string; every?: number } = $props();
  let view = $state<State | null>(null);
  let failed = $state('');
  let engine = $state('');
  let model = $state('');
  let confirm = $state<Gesture | null>(null);
  let busy = $state(false);
  let timer: ReturnType<typeof setInterval> | undefined;

  const harnesses = $derived(engineOptions(engine));
  const models = $derived(engineOf(engine)?.models ?? []);
  const label = $derived<'on' | 'off' | 'stopped'>(!view || !view.enabled ? 'off' : view.stopped ? 'stopped' : 'on');
  const LABELS = {
    on: 'spaces.teamOverseer.on',
    off: 'spaces.teamOverseer.off',
    stopped: 'spaces.teamOverseer.stopped',
  } as const;
  const CONFIRMS = {
    on: 'spaces.teamOverseer.onConfirm',
    off: 'spaces.teamOverseer.offConfirm',
    stop: 'spaces.teamOverseer.stopConfirm',
  } as const;
  /** The harness or the model chosen differs from the one it runs with. */
  const changed = $derived(!!view && (engine !== view.engine || model !== view.model));

  function take(s: State | null, choices: boolean) {
    view = s;
    if (s && choices) {
      engine = s.engine;
      model = s.model;
    }
  }

  async function load(choices = false) {
    try {
      take(await invoke<State | null>('server_team_overseer'), choices);
      failed = '';
    } catch (e) {
      failed = String(e);
    }
  }

  async function act(what: Gesture) {
    confirm = null;
    busy = true;
    try {
      const s = await invoke<State>('server_team_overseer_set', what === 'on' ? { what, engine, model } : { what });
      take(s, true);
      failed = '';
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
    }
  }

  function chooseEngine(id: string) {
    engine = id;
    const first = engineOf(id)?.models[0]?.id ?? '';
    model = id === 'claude' ? 'haiku' : first;
  }

  onMount(() => {
    void load(true);
    timer = setInterval(() => void load(), every);
  });
  onDestroy(() => clearInterval(timer));

  const confirmTitle = $derived(
    confirm === 'on'
      ? t('spaces.teamOverseer.onTitle', { name })
      : confirm === 'off'
        ? t('spaces.teamOverseer.offTitle')
        : t('spaces.teamOverseer.stopTitle'),
  );
</script>

{#if view || failed}
  <Group title={t('spaces.teamOverseer.title', { name })} note={t('spaces.teamOverseer.note')} data-testid="server-team-overseer">
    {#if view}
      <Row label={t('spaces.teamOverseer.state')}>
        <span class="val {label}" data-testid="team-overseer-state">{t(LABELS[label])}</span>
      </Row>
      {#if harnesses.length > 1}
        <Row label={t('spaces.teamOverseer.harness')}>
          <select
            class="field select"
            aria-label={t('spaces.teamOverseer.harness')}
            value={engine}
            onchange={(e) => chooseEngine(e.currentTarget.value)}
          >
            {#each harnesses as h (h.value)}
              <option value={h.value}>{h.label}</option>
            {/each}
          </select>
        </Row>
      {/if}
      <Row label={t('spaces.teamOverseer.model')}>
        <select class="field select" aria-label={t('spaces.teamOverseer.model')} bind:value={model}>
          {#if !models.some((m) => m.id === model)}
            <option value={model}>{model || '—'}</option>
          {/if}
          {#each models as m (m.id)}
            <option value={m.id}>{m.label}</option>
          {/each}
        </select>
      </Row>
      <div class="acts">
        {#if !view.enabled || view.stopped}
          <button class="btn primary" disabled={busy} onclick={() => (confirm = 'on')}>{t('spaces.teamOverseer.turnOn')}</button>
        {:else if changed}
          <button class="btn primary" disabled={busy} onclick={() => (confirm = 'on')}>{t('spaces.teamOverseer.apply')}</button>
        {/if}
        {#if view.enabled}
          <button class="btn" disabled={busy} onclick={() => (confirm = 'off')}>{t('spaces.teamOverseer.turnOff')}</button>
        {/if}
        {#if view.enabled && !view.stopped}
          <button class="btn" disabled={busy} onclick={() => (confirm = 'stop')}>{t('spaces.teamOverseer.stop')}</button>
        {/if}
      </div>
      {#if confirm}
        <div class="confirm" role="alertdialog" aria-label={confirmTitle}>
          <b>{confirmTitle}</b>
          <p>
            {confirm === 'on'
              ? t('spaces.teamOverseer.onText', { engine: engineOf(engine)?.name ?? engine, model: model || 'haiku' })
              : confirm === 'off'
                ? t('spaces.teamOverseer.offText')
                : t('spaces.teamOverseer.stopText')}
          </p>
          <div class="acts">
            <button class="btn" onclick={() => (confirm = null)}>{t('common.cancel')}</button>
            <button class="btn primary" onclick={() => void act(confirm!)}>{t(CONFIRMS[confirm])}</button>
          </div>
        </div>
      {/if}
      <span class="lbl">{t('spaces.teamOverseer.doing')}</span>
      <pre class="said" data-testid="team-overseer-text">{view.text}</pre>
    {/if}
    {#if failed}
      <p class="err" role="alert">{t('spaces.teamOverseer.failed', { error: failed })}</p>
    {/if}
  </Group>
{/if}

<style>
  .val {
    color: var(--soft);
  }
  .val.on {
    color: var(--text);
  }
  .val.stopped {
    color: var(--warn-ink);
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin: 8px 0;
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin: 4px 0 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p {
    margin: 0;
    color: var(--soft);
  }
  .lbl {
    display: block;
    margin-top: 8px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .said {
    margin: 6px 0 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-family: inherit;
    font-size: 12.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .err {
    margin: 8px 0 0;
    color: var(--del);
  }
</style>

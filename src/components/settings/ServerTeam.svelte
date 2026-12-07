<script lang="ts">
  // Réglages › Général of a server's space (ESC-34): « Entrer dans l'équipe comme machine », `escouade-server team pair`
  // without a terminal. The code an administrator shows (« Inscrire une machine de l'équipe ») and the team's name on
  // the server (`--name`, optional: the team server's address otherwise) go to the server (`server_team_pair`), which
  // plays them as the command does; the window asks for its answer every second (`server_team_pair_answer`), then shows
  // the six words of the machine's request, for the administrator to compare. A computer's alone, confirmed, journaled
  // by the server (never the code nor the words).
  import { onDestroy } from 'svelte';
  import { t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';
  import Row from './Row.svelte';

  interface Answer {
    id: string;
    team: string | null;
    words: string[];
    error: string | null;
  }

  /** How long the window waits: the server's own wait (150 s), and a little more. */
  const WAIT_MS = 160_000;

  let { name, every = 1000 }: { name: string; every?: number } = $props();
  let server = $state('');
  let code = $state('');
  let teamName = $state('');
  let confirming = $state(false);
  let asked = $state<string | null>(null);
  let answer = $state<Answer | null>(null);
  let failed = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let until = 0;

  const ready = $derived(!!server.trim() && !!code.trim() && !asked);

  async function enter() {
    confirming = false;
    failed = '';
    answer = null;
    try {
      asked = await invoke<string>('server_team_pair', { server: server.trim(), code: code.trim(), name: teamName.trim() });
      until = Date.now() + WAIT_MS;
      timer = setTimeout(() => void look(), every);
    } catch (e) {
      failed = String(e);
    }
  }

  async function look() {
    const id = asked;
    if (!id) return;
    try {
      const a = await invoke<Answer | null>('server_team_pair_answer', { id });
      if (a) {
        asked = null;
        code = '';
        if (a.error) failed = a.error;
        else answer = a;
        return;
      }
    } catch (e) {
      asked = null;
      failed = String(e);
      return;
    }
    if (Date.now() >= until) {
      await cancel();
      failed = t('spaces.teamMachine.timeout');
      return;
    }
    timer = setTimeout(() => void look(), every);
  }

  async function cancel() {
    clearTimeout(timer);
    const id = asked;
    asked = null;
    if (id) await invoke('server_team_pair_cancel', { id }).catch(() => {});
  }

  onDestroy(() => {
    clearTimeout(timer);
    // Left while it waits: the server's answer stays unread, the next request drops it.
  });
</script>

<Group title={t('spaces.teamMachine.title', { name })} note={t('spaces.teamMachine.note')} data-testid="server-team">
  <Row label={t('spaces.teamMachine.server')} desc={t('spaces.teamMachine.howTo')}>
    <input
      class="field"
      aria-label={t('spaces.teamMachine.server')}
      placeholder={t('spaces.teamMachine.serverPlaceholder')}
      autocomplete="off"
      spellcheck="false"
      disabled={!!asked}
      bind:value={server}
    />
  </Row>
  <Row label={t('spaces.teamMachine.code')}>
    <input
      class="field mono"
      aria-label={t('spaces.teamMachine.code')}
      placeholder={t('spaces.teamMachine.codePlaceholder')}
      autocomplete="off"
      spellcheck="false"
      disabled={!!asked}
      bind:value={code}
    />
  </Row>
  <Row label={t('spaces.teamMachine.name')} desc={t('spaces.teamMachine.nameDesc')}>
    <input class="field" aria-label={t('spaces.teamMachine.name')} disabled={!!asked} bind:value={teamName} />
  </Row>
  <div class="acts">
    <button class="btn" disabled={!ready || confirming} onclick={() => (confirming = true)}>
      <Icon name="key" size={12} />{t('spaces.teamMachine.enter')}
    </button>
  </div>
  {#if confirming}
    <div class="confirm" role="alertdialog" aria-label={t('spaces.teamMachine.confirmTitle', { name })}>
      <b>{t('spaces.teamMachine.confirmTitle', { name })}</b>
      <p>{t('spaces.teamMachine.confirmText', { server: server.trim() })}</p>
      <div class="acts">
        <button class="btn" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
        <button class="btn primary" onclick={() => void enter()}>{t('spaces.teamMachine.confirm')}</button>
      </div>
    </div>
  {/if}
  {#if asked}
    <div class="wait" role="status" data-testid="server-team-waiting">
      <span>{t('spaces.teamMachine.waiting')}</span>
      <button class="btn ghost" onclick={() => void cancel()}>{t('common.cancel')}</button>
    </div>
  {/if}
  {#if failed}
    <p class="err" role="alert">{t('spaces.teamMachine.failed', { error: failed })}</p>
  {/if}
  {#if answer}
    <div class="words" data-testid="server-team-words">
      <b>{t('spaces.teamMachine.asked', { team: answer.team ?? '' })}</b>
      <span class="lbl">{t('spaces.teamMachine.words')}</span>
      <p class="mono six">{answer.words.join(' ')}</p>
      <p>{t('spaces.teamMachine.wordsText')}</p>
    </div>
  {/if}
</Group>

<style>
  .field {
    min-width: 220px;
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 8px;
  }
  .confirm,
  .words {
    display: grid;
    gap: 8px;
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p,
  .words p {
    margin: 0;
    color: var(--soft);
  }
  .wait {
    display: flex;
    gap: 12px;
    align-items: center;
    margin-top: 12px;
    color: var(--soft);
  }
  .lbl {
    color: var(--muted);
    font-size: 12.5px;
  }
  .six {
    color: var(--text);
    font-size: 15px;
    letter-spacing: 0.02em;
  }
  .err {
    margin: 12px 0 0;
    color: var(--del);
  }
</style>

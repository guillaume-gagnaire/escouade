<script lang="ts">
  // This device's request to a team, until an administrator answers (MT-6, docs/TEAM-MULTI.md § 6.4, design/team-multi
  // `attente`, `b-attente`): what they know of it, the six words to send when the team verifies each arrival (none
  // else), since when it waits and until when, « Annuler la demande »; then what came of it.
  import { fDateShort, fTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { teamEntryApi } from '../../lib/team-entry';
  import { errorText, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';

  let { team, onover, onopen }: { team: TeamView; onover: () => void | Promise<void>; onopen: () => void } = $props();

  let busy = $state(false);
  let failure = $state('');
  let copied = $state('');

  const a = $derived(team.asking ?? null);

  /** When it was sent: the hour today, the day before. */
  function sent(at: number): string {
    const ms = at * 1000;
    return new Date(ms).toDateString() === new Date(app.now).toDateString()
      ? t('teamEntry.when.at', { time: fTime(ms) })
      : t('teamEntry.when.on', { date: fDateShort(ms, app.now) });
  }

  async function copyWords() {
    failure = '';
    try {
      await navigator.clipboard.writeText((a?.words ?? []).join(' '));
      copied = t('teamEntry.wait.copied');
    } catch (e) {
      failure = errorText(e);
    }
  }

  async function cancel(said: string) {
    if (busy) return;
    busy = true;
    failure = '';
    try {
      await teamEntryApi.cancel(team.id);
      if (said) app.toast(said, 'ok');
      await onover();
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="wait" data-testid="entry-wait" data-state={a?.state ?? 'in'}>
  {#if !a}
    <p class="good" role="status"><Icon name="check-c" size={15} /><b>{t('teamEntry.wait.entered', { team: team.name })}</b></p>
    <div><button class="btn primary" onclick={onopen} data-testid="entry-open">{t('teamEntry.card.open')}</button></div>
  {:else if a.state === 'waiting'}
    {#if a.words.length}
      <section class="panel" aria-labelledby="entry-words">
        <b id="entry-words">{t('teamEntry.wait.sendWords')}</b>
        <p>{t('teamEntry.wait.sendWordsText')}</p>
        <ol class="words mono" aria-label={t('teamEntry.wait.words')} data-testid="entry-words">
          {#each a.words as w, i (i)}<li>{w}</li>{/each}
        </ol>
        <div class="acts">
          <button class="btn" onclick={copyWords}><Icon name="copy" size={13} />{t('teamEntry.wait.copy')}</button>
          {#if copied}<span class="told" role="status">{copied}</span>{/if}
        </div>
      </section>
    {:else}
      <section class="panel">
        <p class="good"><Icon name="check-c" size={15} /><b>{t('teamEntry.wait.bound')}</b></p>
        <p>{t('teamEntry.wait.boundText')}</p>
      </section>
    {/if}
    <div class="row">
      <span class="ic" aria-hidden="true"><Icon name="clock" size={14} /></span>
      <div class="tx">
        <b>{t('teamEntry.wait.row')}</b>
        <span>{t('teamEntry.wait.sent', { when: sent(a.at), date: fDateShort(a.expires * 1000, app.now) })}</span>
      </div>
      <button class="btn" disabled={busy} onclick={() => cancel(t('teamEntry.wait.cancelled'))} data-testid="entry-cancel">
        {t('teamEntry.wait.cancel')}
      </button>
    </div>
    <p class="after">{t('teamEntry.wait.after', { team: team.name })}</p>
  {:else}
    <section class="panel" role="status">
      <b class:err={a.state === 'otherTeam'}>{t(`teamEntry.wait.${a.state}`)}</b>
      <p>{a.state === 'otherTeam' ? t('teamEntry.wait.otherTeamText') : t(`teamEntry.wait.${a.state}Text`)}</p>
    </section>
    <div>
      <button class="btn" disabled={busy} onclick={() => cancel('')} data-testid="entry-remove">{t('teamEntry.wait.remove')}</button>
    </div>
  {/if}
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
</div>

<style>
  .wait {
    display: grid;
    gap: 14px;
    max-width: 640px;
  }
  p {
    margin: 0;
    color: var(--soft);
    line-height: 1.5;
    text-wrap: pretty;
  }
  b {
    font-weight: 620;
  }
  .panel {
    display: grid;
    gap: 8px;
    padding: 14px 16px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .good {
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--text);
  }
  .good :global(svg) {
    flex: none;
    color: var(--run);
  }
  .words {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 4px 0;
    padding: 0;
    list-style: none;
  }
  .words li {
    padding: 6px 12px;
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font-size: 15px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
  .told {
    color: var(--run);
    font-size: 12.5px;
  }
  .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 12px 0;
    border-block: 1px solid var(--line);
  }
  .ic {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: var(--wait);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .tx {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .tx span {
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .after {
    color: var(--muted);
    font-size: 12.5px;
  }
  .err,
  .error {
    color: var(--del);
  }
</style>

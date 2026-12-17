<script lang="ts">
  // « À traiter » of « Gérer le serveur » (MT-10): the recoveries asked (« Accorder », « Refuser ») and the entries the
  // administrators of a team ask to remove (« Retirer l'entrée », confirmed on what the console showed; « Laisser »).
  // No token is ever shown.
  import { fAgo } from '../../../lib/format';
  import { t } from '../../../lib/i18n';
  import { app } from '../../../lib/state.svelte';
  import { serverManageApi, shortId, type EntryAsked, type RecoveryAsked } from '../../../lib/team-server-manage';
  import { errorText } from '../../../lib/teams.svelte';
  import Icon from '../../Icon.svelte';
  import { tip } from '../../../lib/tip';
  import Group from '../Group.svelte';
  import EntryFacts from './EntryFacts.svelte';

  let {
    server,
    recoveries,
    entries,
    onsettled,
  }: { server: string; recoveries: RecoveryAsked[]; entries: EntryAsked[]; onsettled: () => Promise<void> } = $props();

  let busy = $state(false);
  let removing = $state<string | null>(null);

  async function settle(id: string, grant: boolean, said: string) {
    busy = true;
    try {
      await serverManageApi.settle(server, id, grant);
      app.toast(said, 'ok');
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      removing = null;
      await onsettled();
      busy = false;
    }
  }
</script>

<Group title={t('teamServer.asks.title')} data-testid="server-asks">
  <ul>
    {#each recoveries as r (r.id)}
      <li class="ask" data-testid="server-recovery">
        <span class="ic" aria-hidden="true"><Icon name="lock" size={15} /></span>
        <div class="what">
          <b>{t('teamServer.asks.recovery')}</b>
          <span use:tip={r.team}>
            {t('teamServer.asks.team')}
            {#if r.teamName}{r.teamName}{:else}<span class="mono">{shortId(r.team)}</span>{/if} ·
            {t('teamServer.asks.recoveryWho')} · {fAgo(r.at, app.now)}
          </span>
          <span class="check">{t('teamServer.asks.check', { code: r.check })}</span>
          <span class="dim">{t('teamServer.asks.recoveryHint')}</span>
        </div>
        <div class="acts">
          <button
            class="btn"
            disabled={busy}
            onclick={() => void settle(r.id, false, t('teamServer.asks.refused'))}
            data-testid="recovery-refuse"
          >
            {t('teamServer.asks.refuse')}
          </button>
          <button
            class="btn primary"
            disabled={busy}
            onclick={() => void settle(r.id, true, t('teamServer.asks.granted'))}
            data-testid="recovery-grant"
          >
            {t('teamServer.asks.grant')}
          </button>
        </div>
      </li>
    {/each}
    {#each entries as e (e.id)}
      <li class="ask" data-testid="server-entry">
        <span class="ic" aria-hidden="true"><Icon name="shield" size={15} /></span>
        <div class="what">
          <b>{t('teamServer.asks.entry')}</b>
          <EntryFacts entry={e} />
          {#if removing === e.id}
            <div class="confirm" role="alertdialog" aria-label={t('teamServer.asks.confirmTitle', { seq: e.seq })}>
              <b>{t('teamServer.asks.confirmTitle', { seq: e.seq })}</b>
              <span>{t('teamServer.asks.confirmText')}</span>
              <div class="acts">
                <button class="btn" onclick={() => (removing = null)}>{t('common.cancel')}</button>
                <button
                  class="btn primary danger-bg"
                  disabled={busy}
                  onclick={() => void settle(e.id, true, t('teamServer.asks.removed'))}
                  data-testid="entry-remove-go"
                >
                  {t('teamServer.asks.remove')}
                </button>
              </div>
            </div>
          {/if}
        </div>
        {#if removing !== e.id}
          <div class="acts">
            <button
              class="btn"
              disabled={busy}
              onclick={() => void settle(e.id, false, t('teamServer.asks.left'))}
              data-testid="entry-leave"
            >
              {t('teamServer.asks.leave')}
            </button>
            <button class="btn primary" disabled={busy} onclick={() => (removing = e.id)} data-testid="entry-remove">
              {t('teamServer.asks.remove')}
            </button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
</Group>

<style>
  ul {
    display: grid;
    gap: 10px;
    margin: 12px 0 16px;
    padding: 0;
    list-style: none;
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 12px;
    align-items: flex-start;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
  }
  .ic {
    flex: none;
    margin-top: 2px;
    color: var(--wait);
  }
  .what {
    display: grid;
    flex: 1 1 260px;
    gap: 4px;
    min-width: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .what > b {
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
  }
  .check {
    color: var(--text);
  }
  .dim {
    color: var(--muted);
    font-size: 12px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }
  .confirm {
    display: grid;
    gap: 6px;
    margin-top: 8px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm b {
    color: var(--text);
  }
  .confirm .acts {
    margin-left: 0;
  }
  .danger-bg {
    background: var(--del);
  }
</style>

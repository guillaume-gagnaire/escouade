<script lang="ts">
  // At the bottom of Membres (MT-4, docs/TEAM-MULTI.md § 6.7): « Quitter Acme » takes every device of this account out of
  // the team (the last administrator is refused, with why), « Effacer l'équipe », an administrator's, asks its name typed
  // back. Either way the copies stay on this device until « Retirer de cet appareil », which the window then offers.
  import { t } from '../../lib/i18n';
  import { errorText, teams, teamsApi, type TeamView } from '../../lib/teams.svelte';

  let { team }: { team: TeamView } = $props();

  const admin = $derived(team.role === 'admin');
  let asking = $state<'leave' | 'erase' | null>(null);
  let typed = $state('');
  let busy = $state(false);
  let failure = $state('');

  function ask(what: 'leave' | 'erase' | null) {
    asking = what;
    typed = '';
    failure = '';
  }

  async function act(f: () => Promise<TeamView>) {
    busy = true;
    failure = '';
    try {
      // The window follows the team: left or erased, it says so.
      teams.put(await f());
      asking = null;
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="leave" aria-label={t(admin ? 'team.leave.title' : 'team.leave.titleMember')} data-testid="team-leave">
  <h4>{t(admin ? 'team.leave.title' : 'team.leave.titleMember')}</h4>
  <div class="acts">
    <button class="btn" onclick={() => ask('leave')}>{t('team.leave.leave', { name: team.name })}</button>
    {#if admin}<button class="btn ghost danger" onclick={() => ask('erase')}>{t('team.leave.erase')}</button>{/if}
  </div>
  {#if asking === 'leave'}
    <div class="confirm" role="alertdialog" aria-label={t('team.leave.leave', { name: team.name })}>
      <p>{t('team.leave.leaveText', { name: team.name })}</p>
      {#if failure}<p class="error" role="alert">{failure}</p>{/if}
      <div class="acts">
        <button class="btn ghost" onclick={() => ask(null)}>{t('common.cancel')}</button>
        <button class="btn danger" disabled={busy} onclick={() => act(() => teamsApi.leave(team.id))}>
          {busy ? t('team.leave.leaving') : t('team.leave.leave', { name: team.name })}
        </button>
      </div>
    </div>
  {:else if asking === 'erase'}
    <form
      onsubmit={(e) => (e.preventDefault(), typed.trim() === team.name.trim() && !busy && void act(() => teamsApi.erase(team.id, typed)))}
    >
      <div class="confirm" role="alertdialog" aria-label={t('team.leave.eraseGo')}>
        <p>{t('team.leave.eraseText', { name: team.name })}</p>
        <label>
          <span>{t('team.leave.eraseType', { name: team.name })}</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="field" bind:value={typed} autofocus autocomplete="off" spellcheck="false" data-testid="team-erase-name" />
        </label>
        {#if failure}<p class="error" role="alert">{failure}</p>{/if}
        <div class="acts">
          <button type="button" class="btn ghost" onclick={() => ask(null)}>{t('common.cancel')}</button>
          <button type="submit" class="btn danger" disabled={busy || typed.trim() !== team.name.trim()}>
            {busy ? t('team.leave.erasing') : t('team.leave.eraseGo')}
          </button>
        </div>
      </div>
    </form>
  {/if}
</section>

<style>
  .leave {
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  h4 {
    margin: 0 0 8px;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 10px;
    padding: 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 13px;
    line-height: 1.5;
  }
  .confirm p {
    max-width: 70ch;
    margin: 0;
  }
  .confirm label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-width: 360px;
  }
  .confirm .error {
    color: var(--del);
  }
</style>

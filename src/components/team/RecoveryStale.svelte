<script lang="ts">
  // An administrator is gone: they may have kept the recovery key (SR2-09). One sentence, and « Refaire la clé de
  // secours », which shows its 24 words (ESC-914): at the head of « Membres », or beside the removal just made.
  import { t } from '../../lib/i18n';
  import { errorText, teamsApi, type TeamView } from '../../lib/teams.svelte';

  let { team, onwords }: { team: TeamView; onwords: (words: string[]) => void } = $props();

  let busy = $state(false);
  let failure = $state('');

  async function renew() {
    busy = true;
    failure = '';
    try {
      onwords(await teamsApi.newRecovery(team.id));
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="stale" data-testid="recovery-stale">
  <p>{t('team.card.recoveryStale')}</p>
  <button class="btn" disabled={busy} onclick={renew}>{t('team.card.renewRecovery')}</button>
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
</div>

<style>
  .stale {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    font-size: 13px;
    line-height: 1.5;
  }
  p {
    flex: 1 1 260px;
    margin: 0;
    color: var(--warn-ink);
  }
  .error {
    flex-basis: 100%;
    color: var(--del);
  }
</style>

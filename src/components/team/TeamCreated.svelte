<script lang="ts">
  // The last step of « Créer une équipe » (MT-4): the team made, its six words, the advice of a second administrator, the
  // id a recovery asks for; then who comes in: « Donner le code d'équipe » (its code, in place, MT-5) or « Inviter une
  // personne ».
  import { t } from '../../lib/i18n';
  import type { TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import SixWords from './SixWords.svelte';
  import TeamCode from './TeamCode.svelte';

  let { team, oninvite, ondone }: { team: TeamView; oninvite: () => void; ondone: () => void } = $props();

  let code = $state(false);
</script>

<p class="lead">{t('team.created.lead', { name: team.name, server: team.server })}</p>
<SixWords words={team.fingerprint} label={t('team.card.fingerprint')} hint={t('team.created.fingerprint')} />
{#if team.escrow}
  <p class="escrow" role="note">{t('team.card.escrow', { holder: team.escrow })}</p>
{/if}
<p class="advice">{t('team.created.secondAdmin')}</p>
<div class="id">
  <span class="lbl">{t('team.card.id')}</span>
  <code class="mono">{team.id}</code>
  <span class="hint">{t('team.created.idHint')}</span>
</div>
{#if code}<TeamCode {team} />{/if}
<div class="foot">
  <button class="btn ghost" onclick={ondone}>{t('team.created.done')}</button>
  <span class="sp"></span>
  <button class="btn" onclick={oninvite}><Icon name="plus" size={13} />{t('team.created.invite')}</button>
  {#if !code}
    <button class="btn primary" onclick={() => (code = true)} data-testid="team-created-code">
      <Icon name="key" size={13} />{t('team.created.code')}
    </button>
  {/if}
</div>

<style>
  .lead,
  .advice,
  .escrow {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .advice {
    color: var(--warn-ink);
  }
  .escrow {
    padding: 9px 12px;
    border-radius: 8px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--text);
  }
  .id {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lbl {
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 560;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  code {
    color: var(--text);
    font-size: 12.5px;
    word-break: break-all;
  }
  .hint {
    color: var(--dim);
    font-size: 12px;
    line-height: 1.45;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .sp {
    flex: 1;
  }
</style>

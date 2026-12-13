<script lang="ts">
  // « Réglages » of the team's window (TU-5, docs/TEAM-UX.md § 2): the version in force and who wrote it, then a line
  // per setting in words — its value, its reason, who wrote it —, what is imposed apart from what is recommended, and
  // what waits for this device's consent (a proxy, a command), marked. « Historique » and « Modifier… » open the full
  // screen of the settings (TS-13), where the consents are given; then what concerns this device.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n';
  import { teamCodeApi } from '../../lib/team-code';
  import { settingLines, versionLine, type SettingLine, type Sub } from '../../lib/team-window';
  import { errorText, teams } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import Switch from '../settings/Switch.svelte';
  import TeamAuditSection from '../settings/TeamAuditSection.svelte';

  let { teamId, admin, onsub }: { teamId: string; admin: boolean; onsub: (sub: Sub) => void } = $props();

  const s = $derived(teams.settings[teamId] ?? null);
  const lines = $derived(s ? settingLines(s) : null);
  const version = $derived(s ? versionLine(s) : null);
  const name = $derived(teams.byId(teamId)?.name ?? '');

  /** « Vérifier chaque arrivée » (MT-5), as the team's encrypted stream says it: off until an administrator turns it on. */
  let verify = $state<boolean | null>(null);
  let verifyBusy = $state(false);
  let verifyError = $state('');
  onMount(() => {
    teamCodeApi
      .get(teamId)
      .then((v) => (verify = v?.view.verifyArrivals ?? null))
      .catch((e) => (verifyError = errorText(e)));
  });
  async function setVerify(on: boolean) {
    verifyBusy = true;
    verifyError = '';
    try {
      verify = (await teamCodeApi.verify(teamId, on)).view.verifyArrivals;
    } catch (e) {
      verify = !on;
      verifyError = errorText(e);
    } finally {
      verifyBusy = false;
    }
  }

  /** « La raison » · who wrote it. */
  const whyOf = (l: SettingLine) =>
    [l.reason ? t('teamWindow.settings.reason', { reason: l.reason }) : null, l.by].filter(Boolean).join(' · ');

  type Link = { sub: Sub; title: string; hint: string; icon: 'puzzle' | 'stats' | 'shield' };
  const links = $derived<Link[]>([
    { sub: 'plugins', title: t('teamWindow.settings.plugins'), hint: t('teamWindow.settings.pluginsHint'), icon: 'puzzle' },
    ...(admin
      ? []
      : ([
          { sub: 'costs', title: t('teamWindow.settings.costs'), hint: t('teamWindow.settings.costsHint'), icon: 'stats' },
          { sub: 'breakers', title: t('teamWindow.settings.breakers'), hint: t('teamWindow.settings.breakersHint'), icon: 'shield' },
        ] satisfies Link[])),
  ]);
</script>

{#snippet rows(list: SettingLine[])}
  <ul class="rows">
    {#each list as l (l.part + l.key)}
      <li class="line" data-testid="team-setting">
        <div class="tx">
          <span class="label" class:mono={l.raw}>{l.label}</span>
          {#if l.reason || l.by}
            <span class="why">{whyOf(l)}</span>
          {:else if l.part === 'defaults'}
            <span class="why">{t('teamWindow.settings.defaultsHint')}</span>
          {/if}
        </div>
        <span class="value">{l.value}</span>
        {#if l.consent === 'pending'}
          <span class="mark wait">{t('teamWindow.settings.pending')}</span>
          <button class="btn" onclick={() => onsub('history')}>{t('teamWindow.settings.review')}</button>
        {:else if l.consent === 'accepted'}
          <span class="mark ok"><Icon name="check" size={11} />{t('teamWindow.settings.accepted')}</span>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<div class="page" data-testid="team-settings-read">
  <header class="head">
    <div class="tx">
      <h3>{t('teamWindow.settings.title')}</h3>
      <p class="lead">{t('teamWindow.settings.lead', { team: name })}</p>
    </div>
    <button class="btn" onclick={() => onsub('history')}>{admin ? t('teamWindow.settings.edit') : t('teamWindow.settings.history')}</button>
  </header>

  {#if version}
    <p class="version" data-testid="team-settings-version"><Icon name="shield" size={13} />{version}</p>
  {:else}
    <p class="muted">{t('teamWindow.settings.noVersion')}</p>
  {/if}

  {#if lines}
    {#if lines.asked.length}
      <section aria-label={t('teamWindow.settings.asked')}>
        <h4>{t('teamWindow.settings.asked')}</h4>
        <p class="muted small">{t('teamWindow.settings.askedHint')}</p>
        {@render rows(lines.asked)}
      </section>
    {/if}
    {#if lines.enforced.length}
      <section aria-label={t('teamWindow.settings.enforced')}>
        <h4><Icon name="lock" size={12} />{t('teamWindow.settings.enforced')}</h4>
        {@render rows(lines.enforced)}
      </section>
    {/if}
    {#if lines.defaults.length}
      <section aria-label={t('teamWindow.settings.defaults')}>
        <h4>{t('teamWindow.settings.defaults')}</h4>
        {@render rows(lines.defaults)}
      </section>
    {/if}
  {/if}

  {#if verify !== null || verifyError}
    <section aria-label={t('teamWindow.verify.title')} data-testid="team-verify">
      <h4>{t('teamWindow.verify.title')}</h4>
      {#if verify !== null}
        <div class="line">
          <div class="tx">
            <span class="label">{t('teamWindow.verify.label')}</span>
            <span class="why" id="team-verify-hint">{t('teamWindow.verify.hint')}</span>
          </div>
          {#if admin}
            <Switch
              on={verify}
              label={t('teamWindow.verify.label')}
              describedby="team-verify-hint"
              disabled={verifyBusy}
              onchange={setVerify}
            />
          {:else}
            <span class="value">{verify ? t('teamWindow.verify.on') : t('teamWindow.verify.off')}</span>
          {/if}
        </div>
      {/if}
      {#if verifyError}<p class="error" role="alert">{verifyError}</p>{/if}
    </section>
  {/if}

  <section aria-label={t('teamWindow.settings.device')}>
    <h4>{t('teamWindow.settings.device')}</h4>
    <div class="links">
      {#each links as l (l.sub)}
        <button class="entry" onclick={() => onsub(l.sub)}>
          <Icon name={l.icon} size={15} />
          <span class="etx"><span class="ti">{l.title}</span><span class="de">{l.hint}</span></span>
          <Icon name="right" size={12} />
        </button>
      {/each}
    </div>
  </section>

  <TeamAuditSection team={teamId} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 16px;
    padding-bottom: 14px;
    border-bottom: 1px solid var(--line);
  }
  .head .tx {
    flex: 1;
    min-width: 0;
  }
  h3 {
    margin: 0 0 4px;
    color: var(--text);
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  .lead,
  .muted {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .muted {
    color: var(--muted);
  }
  .error {
    margin: 8px 0 0;
    color: var(--del);
    font-size: 12.5px;
  }
  .small {
    padding-top: 8px;
    font-size: 12.5px;
  }
  .version {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 11px 14px;
    border-radius: 10px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font-size: 13px;
  }
  .version :global(.icon) {
    color: var(--muted);
  }
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px 0;
    border-bottom: 1px solid var(--line);
  }
  .line .tx {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .label {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
  }
  .label.mono {
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .why {
    color: var(--muted);
    font-size: 12.5px;
  }
  .value {
    max-width: 40%;
    overflow-wrap: anywhere;
    color: var(--text);
    font-size: 13px;
    text-align: right;
  }
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
  }
  .mark.wait {
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--wait);
  }
  .mark.ok {
    background: var(--p-soft);
    color: var(--p-ink);
  }
  .links {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 6px;
    padding-top: 10px;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border: 0;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .entry:hover {
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .entry:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .etx {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }
  .ti {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 580;
  }
  .de {
    color: var(--muted);
    font-size: 12px;
  }
</style>

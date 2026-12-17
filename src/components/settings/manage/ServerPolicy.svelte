<script lang="ts">
  // The policy and the quotas of « Gérer le serveur » (MT-10, the grid of design/team-multi `gerer`): each saved as it
  // changes, a size or a count when its field is left.
  import { fSize } from '../../../lib/format';
  import { t } from '../../../lib/i18n';
  import { app } from '../../../lib/state.svelte';
  import { bytesTyped, GIB, inUnit, MIB, serverManageApi, type PolicyAsk, type ServerManageView } from '../../../lib/team-server-manage';
  import { errorText } from '../../../lib/teams.svelte';
  import Group from '../Group.svelte';

  let { view, onview }: { view: ServerManageView; onview: (v: ServerManageView) => void } = $props();

  type Size = 'teamBytes' | 'serverBytes' | 'maxFile';
  type Count = 'maxTeams' | 'teamsPerAccount';
  let busy = $state(false);
  let bad = $state<Size | Count | null>(null);
  const p = $derived(view.policy);

  async function save(change: Partial<PolicyAsk>) {
    const { creators, teamBytes, serverBytes, maxTeams, teamsPerAccount, maxFile } = p;
    busy = true;
    try {
      onview(
        await serverManageApi.policy(view.server, {
          creators,
          teamBytes,
          serverBytes,
          maxTeams,
          teamsPerAccount,
          maxFile,
          ...change,
        }),
      );
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }

  /** The caps that may be left out: 0 on the server, an empty field here. */
  const mayBeNone = (key: Size | Count) => key === 'serverBytes' || key === 'maxTeams';

  function size(key: Size, text: string, unit: number) {
    const n = mayBeNone(key) && !text.trim() ? 0 : bytesTyped(text, unit);
    bad = n === null ? key : null;
    if (n !== null && inUnit(n, unit) !== inUnit(p[key] ?? 0, unit)) void save({ [key]: n });
  }

  function count(key: Count, text: string) {
    const typed = text.trim();
    const none = mayBeNone(key) && !typed;
    const n = /^\d{1,7}$/.test(typed) ? Number(typed) : 0;
    bad = none || n > 0 ? null : key;
    if (!bad && n !== p[key]) void save({ [key]: n });
  }
</script>

{#snippet sized(key: Size, label: string, unit: number, unitName: string, hint: string)}
  <label class="cell">
    <span class="lbl">
      {label}{#if hint}<span class="hint">{hint}</span>{/if}
    </span>
    <span class="num">
      <input
        class="field"
        inputmode="decimal"
        disabled={busy}
        value={p[key] ? inUnit(p[key], unit) : ''}
        placeholder={mayBeNone(key) ? t('teamServer.policy.noCap') : undefined}
        aria-invalid={bad === key}
        onchange={(e) => size(key, e.currentTarget.value, unit)}
        data-testid="policy-{key}"
      />{unitName}
    </span>
    {#if bad === key}<span class="bad" role="alert">{t('teamServer.policy.bad')}</span>{/if}
  </label>
{/snippet}
{#snippet counted(key: Count, label: string)}
  <label class="cell">
    <span class="lbl">{label}</span>
    <input
      class="field"
      inputmode="numeric"
      disabled={busy}
      value={p[key] || ''}
      placeholder={mayBeNone(key) ? t('teamServer.policy.noCap') : undefined}
      aria-invalid={bad === key}
      onchange={(e) => count(key, e.currentTarget.value)}
      data-testid="policy-{key}"
    />
    {#if bad === key}<span class="bad" role="alert">{t('teamServer.policy.bad')}</span>{/if}
  </label>
{/snippet}

<Group title={t('teamServer.policy.title')} data-testid="server-policy-group">
  <div class="grid">
    <label class="cell">
      <span class="lbl">{t('teamServer.policy.creators')}</span>
      <select
        class="field"
        disabled={busy}
        value={p.creators}
        onchange={(e) => void save({ creators: e.currentTarget.value as PolicyAsk['creators'] })}
        data-testid="policy-creators"
      >
        <option value="allowed">{t('teamServer.policy.allowed')}</option>
        <option value="anyone">{t('teamServer.policy.anyone')}</option>
      </select>
    </label>
    <div class="cell">
      <span class="lbl">{t('teamServer.policy.signup')}</span>
      <span class="fixed">{t('teamServer.policy.gesture')}</span>
    </div>
    {@render sized('teamBytes', t('teamServer.policy.teamQuota'), GIB, t('teamServer.policy.gib'), '')}
    {@render sized(
      'serverBytes',
      t('teamServer.policy.serverCap'),
      GIB,
      t('teamServer.policy.gib'),
      t('teamServer.policy.used', { size: fSize(p.usedBytes) }),
    )}
    {@render counted('teamsPerAccount', t('teamServer.policy.perAccount'))}
    {@render counted('maxTeams', t('teamServer.policy.maxTeams'))}
    {#if p.maxFile !== null}
      {@render sized('maxFile', t('teamServer.policy.maxFile'), MIB, t('teamServer.policy.mib'), '')}
    {/if}
  </div>
</Group>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px 20px;
    margin: 12px 0 16px;
  }
  .cell {
    display: grid;
    align-content: start;
    gap: 5px;
    min-width: 0;
  }
  .lbl {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 2px 8px;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
  }
  .cell > .field,
  .num .field {
    width: 100%;
  }
  .num {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .field {
    font-variant-numeric: tabular-nums;
  }
  .fixed {
    display: flex;
    align-items: center;
    min-height: var(--control-h);
  }
  .bad {
    color: var(--del);
    font-size: 12px;
  }
  @container settings (max-width: 560px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

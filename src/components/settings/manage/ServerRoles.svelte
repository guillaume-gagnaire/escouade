<script lang="ts">
  // « Opérateurs » and « Comptes autorisés » of « Gérer le serveur » (MT-10, § 5.4): the owner alone names an operator; the
  // accounts allowed to make teams, by the owner and the operators, when the policy asks for them. A person of one's
  // teams by name, anyone else by the id of their account.
  import { t } from '../../../lib/i18n';
  import { app } from '../../../lib/state.svelte';
  import { serverManageApi, shortId, type ServerManageView } from '../../../lib/team-server-manage';
  import { errorText } from '../../../lib/teams.svelte';
  import Icon from '../../Icon.svelte';
  import { tip } from '../../../lib/tip';
  import Group from '../Group.svelte';

  let { view, onview }: { view: ServerManageView; onview: (v: ServerManageView) => void } = $props();

  type Named = 'operator' | 'creator';
  const kinds = $derived<Named[]>(view.policy.creators === 'allowed' ? ['operator', 'creator'] : ['operator']);
  const nameOf = (account: string) => view.people.find((x) => x.account === account)?.name ?? null;
  const held = (role: Named) => view.roles.filter((r) => r.role === role);
  const free = (role: Named) =>
    view.people.filter((x) => !view.roles.some((r) => r.account === x.account && (r.role === role || r.role === 'owner')));
  const mayName = (role: Named) => role === 'creator' || view.role === 'owner';
  let busy = $state(false);
  let picked = $state<Record<Named, string>>({ operator: '', creator: '' });
  let typed = $state<Record<Named, string>>({ operator: '', creator: '' });

  async function set(account: string, role: Named, on: boolean) {
    busy = true;
    try {
      onview(await serverManageApi.role(view.server, account, role, on));
      picked[role] = '';
      typed[role] = '';
    } catch (e) {
      app.toast(errorText(e), 'error');
    } finally {
      busy = false;
    }
  }
</script>

<Group title={t('teamServer.roles.title')} note={t('teamServer.roles.note')} data-testid="server-roles">
  {#each kinds as role (role)}
    {@const people = free(role)}
    {@const title = t(role === 'operator' ? 'teamServer.roles.operators' : 'teamServer.roles.creators')}
    <section data-testid="roles-{role}" aria-label={title}>
      <span class="lbl">{title}</span>
      <ul>
        {#each held(role) as r (r.account)}
          {@const name = nameOf(r.account)}
          <li use:tip={r.account}>
            <span class:mono={!name}>{name ?? shortId(r.account)}</span>
            {#if r.me}<span class="dim">{t('teamServer.roles.you')}</span>{/if}
            {#if mayName(role) && !r.me}
              <button
                class="icon-btn"
                disabled={busy}
                aria-label={t('teamServer.roles.remove', { name: name ?? shortId(r.account) })}
                onclick={() => void set(r.account, role, false)}
              >
                <Icon name="close" size={11} />
              </button>
            {/if}
          </li>
        {:else}
          <li class="none dim">{t('teamServer.roles.none')}</li>
        {/each}
      </ul>
      {#if mayName(role)}
        <form onsubmit={(e) => (e.preventDefault(), void set(typed[role].trim() || picked[role], role, true))}>
          {#if people.length}
            <select class="field" bind:value={picked[role]} aria-label={t('teamServer.roles.someone')}>
              <option value="">{t('teamServer.roles.someone')}</option>
              {#each people as x (x.account)}<option value={x.account}>{x.name}</option>{/each}
            </select>
          {/if}
          <input
            class="field"
            bind:value={typed[role]}
            autocomplete="off"
            spellcheck="false"
            use:tip={t('teamServer.roles.idHint')}
            placeholder={t('teamServer.roles.byId')}
            aria-label={t('teamServer.roles.byId')}
          />
          <button class="btn" disabled={busy || !(typed[role].trim() || picked[role])} data-testid="role-add-{role}">
            {t('teamServer.roles.add')}
          </button>
        </form>
      {/if}
    </section>
  {/each}
</Group>

<style>
  section {
    display: grid;
    gap: 8px;
    margin: 14px 0;
  }
  .lbl {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  .dim {
    color: var(--muted);
    font-size: 12px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li:not(.none) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 26px;
    padding: 0 9px;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 12.5px;
  }
  li .icon-btn {
    width: 20px;
    margin-right: -5px;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  form .field {
    flex: 1 1 180px;
  }
</style>

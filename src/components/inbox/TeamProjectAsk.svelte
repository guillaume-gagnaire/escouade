<script lang="ts">
  import { t } from '../../lib/i18n';
  import type { TeamProjectAsk, ViewAct } from '../../lib/inbox/views';

  // A project a member proposes to the team (TU-3), in the pane of « À toi », for an administrator: the preview of the
  // proposal (the name, the address, what will go, as counts: never the tickets themselves), and what « Restreindre
  // l'accès… » and « Refuser » ask before they go (who has access, the member who proposed always among them; the
  // reason, for the member). « Accepter » needs nothing: it is the pane's gesture. The administrator who answers keeps
  // access too: who makes a project kept to some has access to it.
  let {
    ask,
    mode = 'none',
    busy = false,
    onsend,
    oncancel,
  }: {
    ask: TeamProjectAsk;
    mode?: 'none' | 'restrict' | 'decline';
    busy?: boolean;
    onsend: (a: ViewAct) => void;
    oncancel: () => void;
  } = $props();

  /** The people of the team, the one who proposed first; the machines are not in it. */
  const people = $derived([...ask.members].sort((a, b) => Number(b.id === ask.by) - Number(a.id === ask.by)));
  let chosen = $state<Record<string, boolean>>({});
  let reason = $state('');

  // Another proposal, or the form opened again: what was chosen goes.
  $effect(() => {
    void ask.id;
    void mode;
    chosen = {};
    reason = '';
  });

  const goes = $derived.by(() => {
    const o = ask.offer;
    const out: string[] = [];
    if (o.tickets) out.push(t('inboxViews.teamProject.tickets', { count: o.tickets }));
    if (o.pages) out.push(t('inboxViews.teamProject.pages', { count: o.pages }));
    if (o.decisions) out.push(t('inboxViews.teamProject.decisions', { count: o.decisions }));
    if (o.documents) out.push(t('inboxViews.teamProject.documents', { count: o.documents }));
    if (o.memories) out.push(t('inboxViews.teamProject.memories', { count: o.memories }));
    return out.length ? out.join(', ') : t('inboxViews.teamProject.nothing');
  });

  /** Always in: the member who proposed, and this administrator. */
  const fixed = (m: { id: string; me: boolean }) => m.id === ask.by || m.me;

  function restrict() {
    const members = people.filter((m) => fixed(m) || chosen[m.id]).map((m) => m.id);
    onsend({ act: 'restrict', members });
  }
</script>

<dl class="tpa" data-testid="ivw-team-project">
  <dt>{t('inboxViews.teamProject.name')}</dt>
  <dd>{ask.name}</dd>
  <dt>{t('inboxViews.teamProject.address')}</dt>
  <dd>
    {#each ask.repos as r (r.url)}<code>{r.url}</code>{/each}
  </dd>
  <dt>{t('inboxViews.teamProject.goes')}</dt>
  <dd data-testid="ivw-team-project-goes">{goes}</dd>
</dl>

{#if mode === 'restrict'}
  <fieldset class="form" data-testid="ivw-team-project-access">
    <legend class="field-label">{t('inboxViews.teamProject.access')}</legend>
    {#each people as m (m.id)}
      <label class="opt">
        <input
          type="checkbox"
          checked={fixed(m) || !!chosen[m.id]}
          disabled={fixed(m)}
          onchange={(e) => (chosen[m.id] = (e.currentTarget as HTMLInputElement).checked)}
          data-member={m.id}
        />
        <span>
          {m.id === ask.by ? ask.author || t('inboxViews.teamProject.someone') : m.me ? t('inboxViews.teamProject.you') : m.id.slice(0, 8)}
          {#if m.id === ask.by}· {t('inboxViews.teamProject.proposer')}{:else if m.admin}· {t('inboxViews.teamProject.admin')}{/if}
        </span>
      </label>
    {/each}
    <div class="acts">
      <button class="btn small primary" disabled={busy} onclick={restrict} data-gesture="restrictSend">
        {t('inboxViews.teamProject.restrictSend')}
      </button>
      <button class="btn small ghost" onclick={oncancel}>{t('common.cancel')}</button>
    </div>
  </fieldset>
{:else if mode === 'decline'}
  <div class="form">
    <label class="field-label" for="ivw-tp-reason">{t('inboxViews.teamProject.declineLabel')}</label>
    <textarea id="ivw-tp-reason" class="field" rows="3" bind:value={reason}></textarea>
    <div class="acts">
      <button
        class="btn small"
        disabled={busy}
        onclick={() => onsend({ act: 'decline', reason: reason.trim() || null })}
        data-gesture="declineSend"
      >
        {t('inboxViews.act.decline')}
      </button>
      <button class="btn small ghost" onclick={oncancel}>{t('common.cancel')}</button>
    </div>
  </div>
{/if}

<style>
  .tpa {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 6px 14px;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--r);
    background: var(--well);
    font-size: 13px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    display: grid;
    gap: 2px;
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  code {
    font-size: 12px;
  }
  .form {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>

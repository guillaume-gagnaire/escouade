<script lang="ts">
  // Membres › « Code d'équipe » (MT-5, docs/TEAM-MULTI.md §6.3): an administrator's. The code drawn by this device and
  // kept in the team's encrypted stream, its invitation and its link copied, « Nouveau code », « Désactiver », when it
  // expires and as what a newcomer arrives. The code lets no one in: each request made with it waits for an
  // administrator (MT-6). One that makes administrators always expires; the team's six words are there for whoever typed
  // the code by hand and compares them (ESC-910).
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { fDateTime } from '../../lib/format';
  import {
    expiriesOf,
    expiryLine,
    invitationText,
    presetOf,
    teamCodeApi,
    type Arrival,
    type Expiry,
    type TeamCodeView,
  } from '../../lib/team-code';
  import { errorText, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';

  let { team }: { team: TeamView } = $props();

  let v = $state<TeamCodeView | null>(null);
  let failure = $state('');
  let told = $state('');
  let busy = $state(false);
  /** The choices of a first code, before it is drawn. */
  let role = $state<Arrival>('member');
  let expiry = $state<Expiry>('never');
  /** A code for administrators always stops: a week, unless another term is chosen. */
  const arriveAs = (r: Arrival) => {
    role = r;
    if (!expiriesOf(r).includes(expiry)) expiry = 'week';
  };
  let disabling = $state(false);

  async function load(id: string) {
    try {
      const got = await teamCodeApi.get(id);
      if (id === team.id) v = got;
    } catch (e) {
      failure = errorText(e);
    }
  }

  // Read again when the team was read (its epoch, its administrators).
  $effect(() => {
    const id = team.id;
    void team.epoch;
    void team.admins;
    untrack(() => void load(id));
  });

  async function act(f: () => Promise<TeamCodeView>, said = '') {
    busy = true;
    failure = '';
    told = '';
    try {
      v = await f();
      told = said;
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function copy(text: string, said: string) {
    failure = '';
    try {
      await navigator.clipboard.writeText(text);
      told = said;
    } catch (e) {
      failure = errorText(e);
    }
  }

  const code = $derived(v?.view.code ?? null);
  const roleOf = (r: Arrival) => (r === 'admin' ? t('teamWindow.roles.admin') : t('teamWindow.roles.member'));
  const expiryText = (e: Expiry) => t(`teamWindow.code.expiry.${e}`);

  const renew = () =>
    act(() => teamCodeApi.renew(team.id, code?.role ?? role, code ? presetOf(code) : expiry), t('teamWindow.code.renewed'));
  const disable = () =>
    act(async () => {
      const got = await teamCodeApi.disable(team.id);
      disabling = false;
      return got;
    }, t('teamWindow.code.disabled'));
  const setRole = (r: Arrival) => code && act(() => teamCodeApi.settings(team.id, r, null), t('teamWindow.code.saved'));
  const setExpiry = (e: Expiry) => code && act(() => teamCodeApi.settings(team.id, code.role, e), t('teamWindow.code.saved'));
</script>

<section class="code" aria-label={t('teamWindow.code.title')} data-testid="team-code">
  <h4><Icon name="key" size={12} />{t('teamWindow.code.title')}</h4>

  {#if !v}
    {#if !failure}<p class="muted">{t('teamWindow.code.loading')}</p>{/if}
  {:else if !v.view.holds || v.view.unreadable}
    <p class="muted" data-testid="team-code-waiting">{t('teamWindow.code.waiting')}</p>
  {:else if code}
    <div class="box">
      <div class="top">
        <span class="value mono" data-testid="team-code-value">{code.code}</span>
        <span class="gen">{t('teamWindow.code.generation', { n: code.generation })}</span>
      </div>
      <p class="sub" class:alert={code.expired}>
        {expiryLine(code)} · {t('teamWindow.code.arrivesAs', { role: roleOf(code.role) })}
      </p>
      <div class="acts">
        <button
          class="btn primary"
          disabled={code.expired}
          onclick={() => v && copy(invitationText(v), t('teamWindow.code.invitationCopied'))}
        >
          <Icon name="copy" size={13} />{t('teamWindow.code.copyInvitation')}
        </button>
        <button class="btn" disabled={code.expired || !v.link} onclick={() => v?.link && copy(v.link, t('teamWindow.code.linkCopied'))}>
          <Icon name="link" size={13} />{t('teamWindow.code.copyLink')}
        </button>
      </div>
    </div>
    <p class="note">{t('teamWindow.code.note')}</p>
    <div class="settings">
      <label>
        <span class="lbl">{t('teamWindow.code.expires')}</span>
        <select
          aria-label={t('teamWindow.code.expires')}
          disabled={busy}
          value=""
          onchange={(e) => {
            const el = e.currentTarget;
            const chosen = el.value as Expiry;
            el.value = '';
            void setExpiry(chosen);
          }}
        >
          <option value="" disabled>{expiryLine(code)}</option>
          {#each expiriesOf(code.role) as e (e)}<option value={e}>{expiryText(e)}</option>{/each}
        </select>
      </label>
      <label>
        <span class="lbl">{t('teamWindow.code.arrival')}</span>
        <select
          aria-label={t('teamWindow.code.arrival')}
          disabled={busy}
          value={code.role}
          onchange={(e) => {
            const el = e.currentTarget;
            const chosen = el.value as Arrival;
            el.value = code.role;
            void setRole(chosen);
          }}
        >
          <option value="member">{t('teamWindow.roles.member')}</option>
          <option value="admin">{t('teamWindow.roles.admin')}</option>
        </select>
      </label>
      <span class="sp"></span>
      <button class="btn" disabled={busy} onclick={renew}><Icon name="refresh" size={13} />{t('teamWindow.code.renew')}</button>
      <button class="btn ghost" disabled={busy} onclick={() => (disabling = true)}>{t('teamWindow.code.disable')}</button>
    </div>
    {#if code.role === 'admin'}<p class="note">{t('teamWindow.code.adminExpires')}</p>{/if}
    {#if team.fingerprint?.length}
      <div class="six">
        <span class="lbl" id="team-code-words">{t('teamWindow.code.words')}</span>
        <ol class="mono" aria-labelledby="team-code-words" data-testid="team-code-words">
          {#each team.fingerprint as w, i (i)}<li>{w}</li>{/each}
        </ol>
        <p class="note">{t('teamWindow.code.wordsHint')}</p>
      </div>
    {/if}
    {#if disabling}
      <div class="confirm" role="alertdialog" aria-label={t('teamWindow.code.disable')}>
        <p>{t('teamWindow.code.disableConfirm')}</p>
        <div class="acts">
          <button class="btn ghost" onclick={() => (disabling = false)}>{t('common.cancel')}</button>
          <button class="btn danger" disabled={busy} onclick={disable}>{t('teamWindow.code.disable')}</button>
        </div>
      </div>
    {/if}
  {:else}
    <p class="muted">{t('teamWindow.code.none')}</p>
    <div class="settings">
      <label>
        <span class="lbl">{t('teamWindow.code.expires')}</span>
        <select aria-label={t('teamWindow.code.expires')} bind:value={expiry} disabled={busy}>
          {#each expiriesOf(role) as e (e)}<option value={e}>{expiryText(e)}</option>{/each}
        </select>
      </label>
      <label>
        <span class="lbl">{t('teamWindow.code.arrival')}</span>
        <select
          aria-label={t('teamWindow.code.arrival')}
          value={role}
          onchange={(e) => arriveAs(e.currentTarget.value as Arrival)}
          disabled={busy}
        >
          <option value="member">{t('teamWindow.roles.member')}</option>
          <option value="admin">{t('teamWindow.roles.admin')}</option>
        </select>
      </label>
      <span class="sp"></span>
      <button class="btn primary" disabled={busy} onclick={renew}><Icon name="plus" size={13} />{t('teamWindow.code.create')}</button>
    </div>
    {#if role === 'admin'}<p class="note">{t('teamWindow.code.adminExpires')}</p>{/if}
    <p class="note">{t('teamWindow.code.note')}</p>
  {/if}

  {#if v && v.view.ended.length}
    <ul class="ended">
      {#each v.view.ended as e (e.generation)}
        <li>{t('teamWindow.code.ended', { n: e.generation, date: fDateTime(e.until * 1000) })}</li>
      {/each}
    </ul>
  {/if}
  {#if told}<p class="told" role="status">{told}</p>{/if}
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
</section>

<style>
  .code {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  .value {
    color: var(--text);
    font-size: 19px;
    font-weight: 650;
    letter-spacing: 0.06em;
    user-select: all;
  }
  .gen {
    color: var(--muted);
    font-size: 12px;
  }
  .sub,
  .note,
  .muted,
  .told,
  .error,
  .ended {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .sub {
    color: var(--soft);
  }
  .sub.alert,
  .error {
    color: var(--del);
  }
  .note,
  .muted,
  .ended {
    color: var(--muted);
  }
  .told {
    color: var(--soft);
  }
  .acts,
  .settings {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
  }
  .settings label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lbl {
    color: var(--muted);
    font-size: 11.5px;
  }
  select {
    height: 28px;
    padding: 0 6px;
    font-size: 12.5px;
  }
  .sp {
    flex: 1;
  }
  .six {
    display: grid;
    gap: 6px;
  }
  .six ol {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .six li {
    padding: 3px 9px;
    border-radius: 6px;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12.5px;
  }
  .ended {
    padding: 0;
    list-style: none;
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 13px;
    color: var(--soft);
  }
  .confirm p {
    margin: 0;
  }
</style>

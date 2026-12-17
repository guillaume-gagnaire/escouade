<script lang="ts">
  // « Membres » of the team's window (TU-5, docs/TEAM-UX.md § 1): what the team says of itself, the requests to enter
  // and the invitation links (to handle), then each person in a card — their devices (« vu il y a… »), their role, which
  // an administrator changes (`team_set_role`, TU-2; the last administrator keeps theirs, and the refusal is said) —,
  // the machines of the team, this device (add one of yours, read the team again, take it off this device), then
  // leaving the team or erasing it (TeamLeave, MT-4). An administrator also takes a person out, with the team code they may
  // know replaced in the same gesture unless they say otherwise (ESC-910); after an administrator, the recovery key to
  // make again (ESC-914).
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { fDateTime } from '../../lib/format';
  import { teamCodeApi, type TeamCodeView } from '../../lib/team-code';
  import { isOpen } from '../../lib/team-words';
  import {
    initials,
    kindText,
    memberName,
    membersLine,
    roleText,
    seenText,
    sortMembers,
    teamWindowApi,
    type TeamMemberView,
  } from '../../lib/team-window';
  import { errorText, teams, teamsApi, type InvitationView, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import RecoveryStale from './RecoveryStale.svelte';
  import TeamAdmissions from './TeamAdmissions.svelte';
  import TeamAlerts from './TeamAlerts.svelte';
  import TeamCode from './TeamCode.svelte';
  import TeamEntries from './TeamEntries.svelte';
  import TeamLeave from './TeamLeave.svelte';
  import TeamMachines from './TeamMachines.svelte';

  let {
    team,
    oninvite,
    ondevice,
    onenroll,
    onforgotten,
    onwords,
    now = Date.now(),
  }: {
    team: TeamView;
    oninvite: () => void;
    ondevice: () => void;
    onenroll: () => void;
    onforgotten: () => void;
    /** A new recovery key: its 24 words, to show once. */
    onwords: (words: string[]) => void;
    now?: number;
  } = $props();

  let list = $state<TeamMemberView[] | null>(null);
  let loadError = $state('');
  /** A member whose role is being changed, and what each card has to say (a refusal). */
  let changing = $state<string | null>(null);
  let failure = $state<Record<string, string>>({});
  let told = $state('');
  let busy = $state(false);
  let deviceError = $state('');
  let forgetting = $state(false);

  async function load(id: string) {
    try {
      const got = await teamWindowApi.members(id);
      if (id !== team.id) return;
      list = got ?? [];
      loadError = '';
    } catch (e) {
      loadError = errorText(e);
    }
  }

  // Read again when the team changed: someone entered, left, or a role moved.
  $effect(() => {
    const id = team.id;
    void team.members;
    void team.admins;
    void team.epoch;
    untrack(() => void load(id));
  });

  const admin = $derived(team.role === 'admin');
  /** This device's role in the team, as the card of before said it. */
  const myRole = $derived(
    team.role === 'admin'
      ? t('team.card.admin')
      : team.role === 'recovery'
        ? t('team.card.recovery')
        : team.role === 'service'
          ? t('team.card.service')
          : t('team.card.member'),
  );
  const sorted = $derived(sortMembers(list ?? []));

  async function setRole(m: TeamMemberView, role: 'admin' | 'member') {
    if (role === m.role) return;
    changing = m.id;
    failure = { ...failure, [m.id]: '' };
    told = '';
    try {
      const view = await teamWindowApi.setRole(team.id, m.id, role);
      teams.put(view);
      if (view.lastError) failure = { ...failure, [m.id]: view.lastError };
      else told = t('teamWindow.members.roleSaved', { name: memberName(m), role: roleText(role) });
      await load(team.id);
    } catch (e) {
      failure = { ...failure, [m.id]: errorText(e) };
    } finally {
      changing = null;
    }
  }

  /** « Retirer »: the member asked about, and the code the team has, read when it opens. */
  let removing = $state<string | null>(null);
  let code = $state<TeamCodeView | null>(null);
  let newCode = $state(true);
  let removeError = $state('');
  /** The person is out, the code not replaced yet. */
  let codeKept = $state('');
  /** The person is out of the group, the server not seen without their devices yet. */
  let onServer = $state('');
  /** An administrator was just taken out: the recovery key is spoken of beside it. */
  let adminOut = $state(false);
  const keyHere = $derived(adminOut && team.recoveryStale);
  let taking = $state(false);
  /** A code that still opens the team, as this device reads it. */
  const live = $derived(!!code?.view.code && !code.view.code.expired);
  /** « Nouveau code » is offered for a live code, and when the reading failed: the core looks again, and says what it could not do. */
  const offerCode = $derived(live || (!code && !!removeError));
  const unread = $derived(!!code && (!code.view.holds || code.view.unreadable));

  async function askRemove(m: TeamMemberView) {
    removing = m.id;
    removeError = '';
    codeKept = '';
    onServer = '';
    adminOut = false;
    told = '';
    newCode = true;
    code = null;
    try {
      const got = await teamCodeApi.get(team.id);
      if (removing === m.id) code = got;
    } catch (e) {
      if (removing === m.id) removeError = errorText(e);
    }
  }

  async function remove(m: TeamMemberView) {
    const name = memberName(m);
    const asked = offerCode && newCode;
    taking = true;
    removeError = '';
    try {
      const done = await teamWindowApi.remove(team.id, m.id, asked);
      removing = null;
      adminOut = m.role === 'admin';
      teams.put(done.team);
      if (done.serverError) onServer = t('teamWindow.members.removedOnServer', { name, error: done.serverError });
      if (done.codeError) codeKept = t('teamWindow.members.removedNoCode', { name, error: done.codeError });
      if (!done.serverError && !done.codeError) told = t(asked ? 'teamWindow.members.removedCode' : 'teamWindow.members.removed', { name });
      await load(team.id);
    } catch (e) {
      removeError = errorText(e);
    } finally {
      taking = false;
    }
  }

  function invitationState(i: InvitationView): string {
    if (i.refused) return t('team.card.refused');
    if (i.used) return t('team.card.used');
    if (!isOpen(i.expiresAt)) return t('team.card.expired');
    if (!i.ready) return t('team.card.notReady');
    return t('team.card.open', { left: fDateTime(i.expiresAt * 1000) });
  }

  const invitationWhat = (i: InvitationView) =>
    i.kind === 'member'
      ? t('team.card.invitationMember', {
          role: i.role === 'admin' ? t('team.card.admin') : i.role === 'service' ? t('team.card.service') : t('team.card.member'),
        })
      : t('team.card.invitationDevice');

  async function device(f: () => Promise<void>) {
    busy = true;
    deviceError = '';
    try {
      await f();
    } catch (e) {
      deviceError = errorText(e);
    } finally {
      busy = false;
    }
  }
  const sync = () => device(async () => teams.put(await teamsApi.sync(team.id)));
  const forget = () =>
    device(async () => {
      await teamsApi.forget(team.id);
      forgetting = false;
      await teams.load();
      onforgotten();
    });
</script>

<section class="page" aria-label={team.name} data-testid="team-members">
  <TeamAlerts {team} {onwords} stale={!keyHere} />

  <header class="head">
    <div class="tx">
      <h3>{t('teamWindow.members.title')}</h3>
      <p class="lead">
        {#if list}{membersLine(sorted.people)}{/if}
        {admin ? t('teamWindow.members.leadAdmin') : t('teamWindow.members.leadMember')}
      </p>
    </div>
    {#if team.role === 'admin' || team.role === 'recovery'}
      <button class="btn primary" onclick={oninvite}><Icon name="plus" size={13} />{t('teamWindow.members.invite')}</button>
    {/if}
  </header>

  <!-- The requests by the team code (MT-6). -->
  {#if admin}<TeamEntries {team} />{/if}

  <!-- Always there: once a request is let in, it says what opened to the newcomer (TU-6). -->
  <TeamAdmissions {team} label={t('teamWindow.members.todo')} />

  {#if team.invitations.length}
    <section class="invs" aria-label={t('teamWindow.members.links')}>
      <h4>{t('teamWindow.members.links')}</h4>
      <ul>
        {#each team.invitations.slice(0, 5) as i (i.id)}
          <li class:open={!i.used && !i.refused && isOpen(i.expiresAt)}>
            <Icon name="link" size={13} />
            <span class="what">{invitationWhat(i)}</span>
            <span class="st">{invitationState(i)}</span>
            {#if i.reusedAt}<span class="reused" role="alert">{t('team.card.reused', { date: fDateTime(i.reusedAt * 1000) })}</span>{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <!-- The team code (MT-5): an administrator's alone draws, sees and copies it. -->
  {#if admin}<TeamCode {team} />{/if}

  <section aria-label={t('teamWindow.members.inTeam')}>
    {#if loadError && !list}
      <p class="error" role="alert">{loadError}</p>
    {:else if !list}
      <p class="muted">{t('teamWindow.members.loading')}</p>
    {:else}
      <ul class="cards">
        {#each sorted.people as m (m.id)}
          <li class="card" class:me={m.me} data-testid="team-member" aria-label={memberName(m)}>
            <div class="who">
              <span class="av" aria-hidden="true">{initials(memberName(m))}</span>
              <div class="id">
                <span class="name">
                  {memberName(m)}{#if m.me}<span class="you">{` · ${t('teamWindow.members.you')}`}</span>{/if}
                </span>
                {#if admin}
                  <select
                    class="role"
                    aria-label={t('teamWindow.members.role', { name: memberName(m) })}
                    value={m.role}
                    disabled={changing !== null}
                    onchange={(e) => {
                      const el = e.currentTarget;
                      const role = el.value as 'admin' | 'member';
                      el.value = m.role;
                      void setRole(m, role);
                    }}
                  >
                    <option value="admin">{t('teamWindow.roles.admin')}</option>
                    <option value="member">{t('teamWindow.roles.member')}</option>
                  </select>
                {:else}
                  <span class="rl">{roleText(m.role)}</span>
                {/if}
              </div>
            </div>
            <ul class="devs">
              {#each m.devices as d (d.id)}
                <li>
                  <Icon name={d.kind === 'phone' ? 'phone' : d.kind === 'server' ? 'server' : 'monitor'} size={13} />
                  <span class="k">{kindText(d.kind)}</span>
                  <span class="seen">{`· ${d.me ? t('teamWindow.devices.here') : seenText(d.lastSeen, now)}`}</span>
                </li>
              {:else}
                <li class="muted">{t('teamWindow.members.noDevice')}</li>
              {/each}
            </ul>
            {#if failure[m.id]}<p class="error" role="alert">{failure[m.id]}</p>{/if}
            {#if admin && !m.me}
              <div class="acts">
                <button
                  class="btn ghost"
                  disabled={taking}
                  aria-label={t('teamWindow.members.removeTitle', { name: memberName(m) })}
                  onclick={() => askRemove(m)}
                >
                  {t('teamWindow.members.remove')}
                </button>
              </div>
            {/if}
          </li>
          {#if removing === m.id}
            <li class="wide">
              <div class="confirm" role="alertdialog" aria-label={t('teamWindow.members.removeTitle', { name: memberName(m) })}>
                <p>{t('teamWindow.members.removeConfirm', { name: memberName(m) })}</p>
                {#if offerCode}
                  <label class="check">
                    <input type="checkbox" bind:checked={newCode} disabled={taking} data-testid="remove-new-code" />
                    <span>
                      <b>{t('teamWindow.members.removeCode')}</b>
                      <span class="hint">{t('teamWindow.members.removeCodeHint', { name: memberName(m) })}</span>
                    </span>
                  </label>
                {:else if unread}
                  <p>{t('teamWindow.members.removeCodeUnread')}</p>
                {/if}
                {#if removeError}<p class="error" role="alert">{removeError}</p>{/if}
                <div class="acts">
                  <button class="btn ghost" disabled={taking} onclick={() => (removing = null)}>{t('common.cancel')}</button>
                  <button class="btn danger" disabled={taking || (!code && !removeError)} onclick={() => remove(m)}>
                    {t('teamWindow.members.remove')}
                  </button>
                </div>
              </div>
            </li>
          {/if}
        {/each}
      </ul>
      {#if told}<p class="told" role="status">{told}</p>{/if}
      {#if onServer}<p class="error" role="alert" data-testid="removed-on-server">{onServer}</p>{/if}
      {#if codeKept}<p class="error" role="alert">{codeKept}</p>{/if}
      {#if keyHere}<div class="key"><RecoveryStale {team} {onwords} /></div>{/if}
    {/if}
  </section>

  <TeamMachines {team} {onenroll} />

  <section class="device" aria-label={t('teamWindow.members.thisDevice')}>
    <h4>{t('teamWindow.members.thisDevice')} <span class="mine">{myRole}</span></h4>
    <div class="acts">
      <button class="btn" onclick={ondevice}><Icon name="phone" size={13} />{t('team.card.device')}</button>
      <span class="sp"></span>
      <button class="btn ghost" disabled={busy} onclick={sync}>{t('team.card.sync')}</button>
      <button class="btn ghost" onclick={() => (forgetting = true)}>{t('team.card.forget')}</button>
    </div>
    {#if forgetting}
      <div class="confirm" role="alertdialog" aria-label={t('team.card.forget')}>
        <p>{t('team.card.forgetConfirm', { name: team.name })}</p>
        <div class="acts">
          <button class="btn ghost" onclick={() => (forgetting = false)}>{t('common.cancel')}</button>
          <button class="btn danger" disabled={busy} onclick={forget}>{t('team.card.forget')}</button>
        </div>
      </div>
    {/if}
    {#if deviceError}<p class="error" role="alert">{deviceError}</p>{/if}
    {#if team.lastError}<p class="muted">{t('team.card.error', { error: team.lastError })}</p>{/if}
  </section>

  <!-- « Quitter Acme », and « Effacer l'équipe » for an administrator (MT-4); a machine is taken out by one. -->
  {#if team.role === 'admin' || team.role === 'member'}<TeamLeave {team} />{/if}
</section>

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
    margin: 0 0 8px;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  .lead,
  .muted,
  .error,
  .told {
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
    color: var(--del);
  }
  .told {
    margin-top: 8px;
    color: var(--soft);
  }
  .key {
    margin-top: 8px;
  }
  .invs ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .invs li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    padding: 9px 12px;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--muted);
    font-size: 12.5px;
  }
  .invs li.open {
    outline: 1px dashed var(--line-3);
    outline-offset: -1px;
    box-shadow: none;
  }
  .invs .what {
    color: var(--text);
    font-weight: 580;
  }
  .reused {
    flex-basis: 100%;
    color: var(--del);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    grid-auto-flow: dense;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .card.me {
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .av {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: rgba(var(--fg-rgb), 0.08);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 11px;
    font-weight: 650;
  }
  .id {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 620;
  }
  .you {
    color: var(--muted);
    font-weight: 500;
  }
  .rl {
    color: var(--muted);
    font-size: 12.5px;
  }
  .role {
    height: 24px;
    padding: 0 6px;
    font-size: 12.5px;
  }
  .devs {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 10px 0 0;
    border-top: 1px solid var(--line);
    list-style: none;
    font-size: 12.5px;
  }
  .devs li {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--soft);
  }
  .devs :global(.icon) {
    flex: none;
    color: var(--muted);
  }
  .seen {
    color: var(--muted);
  }
  .mine {
    margin-left: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--p-soft);
    color: var(--p-ink);
    font-size: 11.5px;
    font-weight: 600;
  }
  .device {
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sp {
    flex: 1;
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
    font-size: 13px;
    color: var(--soft);
  }
  .confirm p {
    margin: 0;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .wide .confirm {
    margin-top: 0;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    color: var(--text);
  }
  .check span {
    display: grid;
    gap: 2px;
    max-width: 68ch;
    line-height: 1.5;
  }
  .check b {
    font-weight: 600;
  }
  .check .hint {
    color: var(--soft);
    font-size: 12.5px;
  }
</style>

<script lang="ts">
  // « Inviter dans <équipe> » (TU-6, docs/TEAM-UX.md § 1 « Inviter »), from the bubble « Partager » and from « Membres »:
  // the role (Membre or Administrateur), the projects (« Tous » or « Choisir… »: those kept to some members open to the
  // newcomer once let in; the others are the whole team's), the life (72 h by default). Then « Copier le lien », and
  // the team's six words, large, to say aloud and never in the same message. The requests come back below, in
  // « Membres » and in « À toi ». `team_invite` as it is: the projects are kept on this device (`lib/team-invite`).
  import { t } from '../../lib/i18n';
  import { fDateTime } from '../../lib/format';
  import { teamProjectsApi, type TeamProjectView } from '../../lib/team-projects';
  import { chosen, DEFAULT_LIFE, invitationOf, LIVES, remember, restricted } from '../../lib/team-invite';
  import { errorText, teams, teamsApi, type InviteView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import TeamAdmissions from './TeamAdmissions.svelte';

  let { teamId, onback, ondone = onback }: { teamId: string; onback: () => void; ondone?: () => void } = $props();

  let role = $state<'member' | 'admin'>('member');
  let hours = $state<number>(DEFAULT_LIFE);
  let all = $state(true);
  let picked = $state<string[]>([]);
  let projects = $state<TeamProjectView[] | null>(null);
  let invite = $state<InviteView | null>(null);
  let busy = $state(false);
  let failure = $state('');
  let copied = $state(false);
  /** The team as the backend last said it: the requests of its invitations come in it (SR2-08). */
  const current = $derived(teams.byId(teamId));
  const kept = $derived(restricted(projects ?? []));

  $effect(() => {
    const id = teamId;
    teamProjectsApi
      .get(id)
      .then((v) => {
        if (id === teamId) projects = v?.projects ?? [];
      })
      .catch(() => {
        if (id === teamId) projects = [];
      });
  });

  async function make() {
    busy = true;
    failure = '';
    try {
      const made = await teamsApi.invite(teamId, role, hours);
      const id = invitationOf(made.url);
      if (id) remember(id, teamId, chosen(projects ?? [], all, picked));
      invite = made;
      copied = false;
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function copy() {
    if (!invite) return;
    try {
      await navigator.clipboard.writeText(invite.url);
      copied = true;
    } catch {
      copied = false;
    }
  }

  function toggle(id: string, on: boolean) {
    picked = on ? [...picked, id] : picked.filter((x) => x !== id);
  }

  /** Arrows, Home and End move the choice of a group of radios, as the platform's do. */
  function arrows<T>(e: KeyboardEvent, values: readonly T[], value: T, set: (v: T) => void) {
    const i = values.indexOf(value);
    const next =
      e.key === 'ArrowRight' || e.key === 'ArrowDown'
        ? values[(i + 1) % values.length]
        : e.key === 'ArrowLeft' || e.key === 'ArrowUp'
          ? values[(i - 1 + values.length) % values.length]
          : e.key === 'Home'
            ? values[0]
            : e.key === 'End'
              ? values[values.length - 1]
              : undefined;
    if (next === undefined) return;
    e.preventDefault();
    set(next);
    const group = e.currentTarget as HTMLElement;
    queueMicrotask(() => group.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  }

  const lifeText = (h: number) => (h === 24 ? t('team.invite.hours24') : h === 72 ? t('team.invite.hours72') : t('team.invite.days7'));
  const roleText = (r: 'member' | 'admin') => (r === 'admin' ? t('team.invite.admin') : t('team.invite.member'));
</script>

{#if !invite}
  <div class="form" data-testid="team-invite-form">
    <div class="row">
      <span class="lbl" id="team-role">{t('team.invite.role')}</span>
      <div
        class="segmented"
        role="radiogroup"
        aria-labelledby="team-role"
        tabindex="-1"
        onkeydown={(e) => arrows(e, ['member', 'admin'] as const, role, (v) => (role = v))}
      >
        {#each ['member', 'admin'] as const as r (r)}
          <button role="radio" aria-checked={role === r} tabindex={role === r ? 0 : -1} class:on={role === r} onclick={() => (role = r)}>
            {roleText(r)}
          </button>
        {/each}
      </div>
    </div>

    <div class="row">
      <span class="lbl" id="team-projects">{t('team.invite.projects')}</span>
      {#if !projects}
        <p class="hint">{t('team.invite.projectsRead')}</p>
      {:else if !projects.length}
        <p class="hint">{t('team.invite.projectsNone')}</p>
      {:else}
        <div
          class="segmented"
          role="radiogroup"
          aria-labelledby="team-projects"
          tabindex="-1"
          onkeydown={(e) => arrows(e, [true, false] as const, all, (v) => (all = v))}
        >
          <button role="radio" aria-checked={all} tabindex={all ? 0 : -1} class:on={all} onclick={() => (all = true)}>
            {t('team.invite.allProjects')}
          </button>
          <button role="radio" aria-checked={!all} tabindex={all ? -1 : 0} class:on={!all} onclick={() => (all = false)}>
            {t('team.invite.pickProjects')}
          </button>
        </div>
        {#if all}
          <p class="hint">{t('team.invite.projectsAll', { count: projects.length })}</p>
        {:else}
          <ul class="projects" aria-labelledby="team-projects">
            {#each projects as p (p.id)}
              {@const open = p.access.kind === 'team'}
              <li>
                <label class:locked={open}>
                  <input
                    type="checkbox"
                    checked={open || picked.includes(p.id)}
                    disabled={open}
                    onchange={(e) => toggle(p.id, e.currentTarget.checked)}
                  />
                  <span class="name">{p.name}</span>
                  <span class="who">
                    {open
                      ? t('team.invite.openToTeam')
                      : t('team.invite.keptTo', { count: p.access.kind === 'members' ? p.access.members.length : 0 })}
                  </span>
                </label>
              </li>
            {/each}
          </ul>
          {#if kept.length < projects.length}
            <p class="hint">{t('team.invite.projectsOpen', { count: projects.length - kept.length })}</p>
          {/if}
        {/if}
      {/if}
    </div>

    <div class="row">
      <span class="lbl" id="team-life">{t('team.invite.expires')}</span>
      <div
        class="segmented"
        role="radiogroup"
        aria-labelledby="team-life"
        tabindex="-1"
        onkeydown={(e) => arrows(e, LIVES, hours, (v) => (hours = v))}
      >
        {#each LIVES as h (h)}
          <button
            role="radio"
            aria-checked={hours === h}
            tabindex={hours === h ? 0 : -1}
            class:on={hours === h}
            onclick={() => (hours = h)}
          >
            {lifeText(h)}
          </button>
        {/each}
      </div>
    </div>

    <p class="hint">{t('team.invite.once')}</p>
    {#if failure}<p class="error" role="alert">{failure}</p>{/if}
    <div class="foot">
      <button class="btn ghost" onclick={onback}>{t('team.common.back')}</button>
      <button class="btn primary" disabled={busy || !projects} onclick={make}>
        {busy ? t('team.invite.making') : t('team.invite.make')}
      </button>
    </div>
  </div>
{:else}
  <div class="made" data-testid="team-invite-made">
    <p class="summary">{t('team.invite.summary', { role: roleText(role), date: fDateTime(invite.expiresAt * 1000) })}</p>
    <div class="link">
      <input class="field mono" readonly value={invite.url} aria-label={t('team.invite.link')} onfocus={(e) => e.currentTarget.select()} />
      <button class="btn primary" onclick={copy} data-testid="team-invite-copy">
        <Icon name={copied ? 'check' : 'copy'} size={13} />{copied ? t('team.invite.copied') : t('team.invite.copy')}
      </button>
    </div>
    <span class="paste">{t('team.invite.paste')}</span>

    {#if current?.fingerprint.length}
      <div class="say" role="group" aria-label={t('team.invite.words')}>
        <span class="lbl">{t('team.invite.words')}</span>
        <ol class="words mono" data-testid="team-invite-words">
          {#each current.fingerprint as w, i (i)}<li><span class="n">{i + 1}</span>{w}</li>{/each}
        </ol>
        <p class="rule"><Icon name="info" size={13} /><span>{t('team.invite.wordsRule')}</span></p>
      </div>
    {/if}

    <p class="state" class:ready={invite.ready}>{invite.ready ? t('team.invite.ready') : t('team.invite.notReady')}</p>
    {#if invite.qr}
      <details class="qr">
        <summary>{t('team.invite.showQr')}</summary>
        <figure>
          <!-- The backend's SVG of the link: no script, no reference outside. -->
          <div class="code" role="img" aria-label={t('team.invite.qr')}>{@html invite.qr}</div>
          <figcaption>{t('team.invite.qr')}</figcaption>
        </figure>
      </details>
    {/if}
    {#if current}<TeamAdmissions team={current} />{/if}
    <div class="foot">
      <button class="btn ghost" onclick={() => (invite = null)}>{t('team.invite.another')}</button>
      <button class="btn" onclick={ondone}>{t('team.common.close')}</button>
    </div>
  </div>
{/if}

<style>
  .form,
  .made {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lbl {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  .segmented {
    align-self: flex-start;
  }
  .projects {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 196px;
    margin: 0;
    padding: 4px;
    overflow-y: auto;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line);
    list-style: none;
  }
  .projects label {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-radius: 6px;
    color: var(--text);
    font-size: 13px;
    cursor: pointer;
  }
  .projects label:hover {
    background: rgba(var(--fg-rgb), 0.04);
  }
  .projects label.locked {
    cursor: default;
  }
  .projects .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .projects .who {
    color: var(--dim);
    font-size: 12px;
  }
  .hint,
  .error,
  .state,
  .summary {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .hint,
  .summary {
    color: var(--dim);
  }
  .error {
    color: var(--del);
  }
  .state {
    color: var(--wait);
  }
  .state.ready {
    color: var(--add);
  }
  .link {
    display: flex;
    gap: 8px;
  }
  .link input {
    flex: 1;
    min-width: 0;
    font-size: 12px;
  }
  .link .btn {
    flex: none;
  }
  .paste {
    margin-top: -10px;
    color: var(--dim);
    font-size: 12px;
  }
  .say {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border-radius: 10px;
    background: rgba(var(--fg-rgb), 0.03);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .words {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .words li {
    display: flex;
    align-items: baseline;
    gap: 8px;
    color: var(--text);
    font-size: 20px;
    font-weight: 560;
    letter-spacing: 0.01em;
  }
  .words .n {
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 500;
  }
  .rule {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .rule :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .qr summary {
    color: var(--soft);
    font-size: 12.5px;
    cursor: pointer;
  }
  .qr figure {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    margin: 10px 0 0;
  }
  .code {
    width: 200px;
    height: 200px;
    padding: 8px;
    border-radius: 10px;
    background: #fff;
  }
  .code :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  figcaption {
    color: var(--dim);
    font-size: 12px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>

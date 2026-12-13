<script lang="ts" module>
  /** Where the window of the teams is (TS-3): a team's window at one of its tabs (TU-5), or a screen of its own. The list
   *  of the teams (`teams`, and `home` with no team) is in Réglages › Serveurs since MT-7 (docs/TEAM-MULTI.md § 12.2). */
  export type TeamStep =
    | 'home'
    | 'teams'
    | 'create'
    | 'words'
    | 'created'
    | 'invite'
    | 'join'
    | 'device'
    | 'pairJoin'
    | 'recover'
    | 'settings'
    | 'projects'
    | 'costs'
    | 'plugins'
    | 'told'
    | 'breakers'
    | 'audit'
    | 'overseer'
    | 'machine';
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { openServers } from '../../lib/servers.svelte';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { initials } from '../../lib/team-window';
  import { tip } from '../../lib/tip';
  import { teams, type Created, type TeamView } from '../../lib/teams.svelte';
  import Modal from '../modals/Modal.svelte';
  import RecoveryWords from './RecoveryWords.svelte';
  import TeamCreate from './TeamCreate.svelte';
  import TeamCreated from './TeamCreated.svelte';
  import TeamDevice from './TeamDevice.svelte';
  import TeamMachine from './TeamMachine.svelte';
  import TeamInvite from './TeamInvite.svelte';
  import TeamJoin from './TeamJoin.svelte';
  import TeamPairJoin from './TeamPairJoin.svelte';
  import TeamRecover from './TeamRecover.svelte';
  import TeamCostsTold from './TeamCostsTold.svelte';
  import TeamWindow from './TeamWindow.svelte';

  let {
    step: first = 'home',
    link = '',
    teamId: firstTeam = null,
    expected = '',
    server = '',
  }: { step?: TeamStep; link?: string; teamId?: string | null; expected?: string; server?: string } = $props();

  let step = $state<TeamStep>(untrack(() => first));
  let teamId = $state<string | null>(untrack(() => firstTeam));
  /** The 24 words of a team just created, recovered or given a new key: shown once, then let go. */
  let words = $state<string[]>([]);
  /** The team just created: its summary follows its words. */
  let made = $state<TeamView | null>(null);
  let fromCreate = $state(false);

  onMount(() => void teams.load());

  function go(next: TeamStep, id: string | null = teamId) {
    // The list of the teams and their ways in: Réglages › Serveurs (MT-7).
    if (next === 'teams') return openServers();
    teamId = id;
    step = next;
  }

  /** A team made (created, recovered): its words to note, then its summary. */
  function took(c: Created, created: boolean) {
    teams.put(c.team);
    made = c.team;
    fromCreate = created;
    words = c.words;
    go('words', c.team.id);
  }

  function close() {
    words = [];
    app.modal = null;
  }

  const team = $derived(teams.byId(teamId));

  /** The steps the team's window shows, at one of its tabs (TU-5). */
  const WINDOW: TeamStep[] = ['home', 'projects', 'settings', 'costs', 'plugins', 'breakers', 'audit', 'overseer'];
  /** The team the window shows: the one asked, else the first of this device; none, the list and the ways in. */
  const shown = $derived(WINDOW.includes(step) ? (teamId ? teams.byId(teamId) : teams.list[0]) : undefined);

  // Opened on the list (`teams`), or on a team's window with no team on this computer: Réglages › Serveurs, where the
  // teams and their ways in are (MT-7, § 12.2). A team asked but not read yet waits for the list.
  $effect(() => {
    if (step === 'teams' || (WINDOW.includes(step) && !shown && teams.loaded && (!teamId || !teams.byId(teamId)))) openServers();
  });

  type Titled = 'create' | 'words' | 'created' | 'invite' | 'join' | 'device' | 'pairJoin' | 'recover' | 'machine';
  function titleOf(s: TeamStep): string {
    if (s === 'teams') return t('team.title.home');
    if (s === 'told') return t('teamCosts.told.title');
    if (WINDOW.includes(s)) return t('team.title.home');
    // « Inviter dans Acme » (TU-6), from the bubble « Partager » and from « Membres ».
    if (s === 'invite' && teamId && teams.byId(teamId)) return t('team.title.inviteIn', { team: teams.byId(teamId)!.name });
    return t(`team.title.${s as Titled}`);
  }
  const wide = $derived(step === 'words' || step === 'device' || step === 'invite' || step === 'machine');
</script>

{#if shown}
  <Modal title={shown.name} width={1080} tall flush onclose={close}>
    {#snippet lead()}<span class="plaque" aria-hidden="true">{initials(shown.name, 1)}</span>{/snippet}
    {#snippet badge()}
      <span class="meta">
        <span class="mono">{shown.server}</span>{shown.fingerprint.length
          ? ` · ${t('teamWindow.head.fingerprint', { words: shown.fingerprint.join(' · ') })}`
          : ''}
      </span>
      <button class="btn ghost all" use:tip={{ title: t('teamWindow.head.allHint') }} onclick={() => openServers()}>
        {t('teamWindow.head.all')}
      </button>
    {/snippet}
    {#key shown.id + step}
      <TeamWindow
        team={shown}
        {step}
        onstep={(s, id) => go(s, id ?? shown.id)}
        onwords={(w) => {
          words = w;
          fromCreate = false;
          go('words', shown.id);
        }}
      />
    {/key}
  </Modal>
{:else}
  <Modal title={titleOf(step)} width={wide ? 640 : 520} onclose={close}>
    {#if step === 'create'}
      <TeamCreate {server} onmade={(c) => took(c, true)} onback={() => go('teams')} />
    {:else if step === 'recover'}
      <TeamRecover {server} onmade={(c) => took(c, false)} onback={() => go('teams')} />
    {:else if step === 'words' && teamId}
      <RecoveryWords
        {teamId}
        {words}
        fingerprint={(team ?? made)?.fingerprint ?? []}
        ondone={() => {
          words = [];
          go(fromCreate ? 'created' : 'home');
          fromCreate = false;
        }}
      />
    {:else if step === 'created' && (team ?? made)}
      <TeamCreated team={(team ?? made)!} oninvite={() => go('invite')} ondone={close} />
    {:else if step === 'invite' && teamId}
      <TeamInvite {teamId} onback={() => go('home')} ondone={close} />
    {:else if step === 'told' && teamId}
      <TeamCostsTold {teamId} name={team?.name ?? ''} ondone={close} onsee={() => go('costs')} />
    {:else if step === 'machine' && teamId}
      <TeamMachine {teamId} />
    {:else if step === 'device' && teamId}
      <TeamDevice {teamId} onback={() => go('home')} />
    {:else if step === 'join'}
      <TeamJoin {link} {expected} onback={() => go('teams')} ondone={close} />
    {:else if step === 'pairJoin'}
      <TeamPairJoin {server} onback={() => go('teams')} ondone={close} />
    {/if}
  </Modal>
{/if}

<style>
  .plaque {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--text);
    font-size: 14px;
    font-weight: 700;
  }
  .meta {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: 12.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .all {
    flex: none;
  }
</style>

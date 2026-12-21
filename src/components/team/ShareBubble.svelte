<script lang="ts">
  // The bubble of « Partager » (TU-4, direction C of docs/TEAM-UX.md, maquettes c-entree, c-apercu, c-fait), under its
  // button of the title bar. Before the share: « Rien que toi », the team (a choice when there are several), « Partager
  // avec <équipe> » and the line of what goes and what stays; « Voir le détail » gives the whole preview of TU-1 (the four
  // steps, the address read from the remotes and the choice between them, what is poured, checked, and who has access).
  // What stops the gesture is said with its reason. A member gets « Proposer à <équipe> » instead (TU-3): nothing goes
  // before an administrator answers in « À toi », and the bubble says where the proposal is. While it
  // runs, the four steps tick one by one; a stop shows « Reprendre le partage ». Shared: who has access, what is left to
  // the user (commit `.escouade.yml` with its diff before the eyes, take `.escouade/tickets/` out of the repository),
  // « Inviter dans <équipe> » (today's invitation) and « Ouvrir <équipe> ». `Échap` closes it, the focus back on the button.
  import { onMount, untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import Rich from '../../lib/i18n/Rich.svelte';
  import { app } from '../../lib/state.svelte';
  import {
    addresses,
    canPropose,
    choiceOf,
    defaultTeam,
    memoryToPour,
    facesOf,
    runDone,
    SHARE_STEPS,
    shareButton,
    shareTeams,
    stopper,
    teamShareApi,
    teamShareRuns,
    ticketsToPour,
    type FollowUps,
    type HomePreview,
    type SharePreview,
    type ShareStep,
  } from '../../lib/team-share.svelte';
  import { errorText, teams } from '../../lib/teams.svelte';
  import type { Project } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import SpacePlate from '../servers/SpacePlate.svelte';
  import Faces from './Faces.svelte';

  let { project, anchor, onclose }: { project: Project; anchor: HTMLElement; onclose: (back: boolean) => void } = $props();

  type View = 'entry' | 'detail' | 'progress' | 'shared' | 'home';

  const list = $derived(shareTeams(teams.list));
  const button = $derived(shareButton(project, teams.list, Object.values(app.tickets), app.settings.userName));
  let teamId = $state(untrack(() => defaultTeam(project, shareTeams(teams.list))?.id ?? ''));
  const team = $derived(list.find((x) => x.id === teamId) ?? null);
  const run = $derived(teamShareRuns.runs[project.id]);

  let view = $state<View>(
    untrack(() => {
      const r = teamShareRuns.runs[project.id];
      if (r && (r.running || r.failed)) return 'progress';
      return button?.kind === 'shared' ? 'shared' : 'entry';
    }),
  );
  let preview = $state<SharePreview | null>(null);
  let failure = $state('');
  let follow = $state<FollowUps | null>(null);
  let diffOpen = $state(false);
  let takeTickets = $state(true);
  let takeMemory = $state(true);
  let address = $state<string | null>(null);

  let box = $state<HTMLElement>();
  let place = $state({ right: 12, top: 42 });

  onMount(() => {
    const r = anchor.getBoundingClientRect();
    place = { right: Math.max(12, window.innerWidth - r.right), top: r.bottom + 6 };
    box?.focus();
    const outside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target || box?.contains(target) || anchor.contains(target)) return;
      onclose(false);
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  // Another view: the button that led there is gone, the focus comes back to the bubble (`Échap` still reaches it).
  let seen = untrack(() => view);
  $effect(() => {
    if (view === seen) return;
    seen = view;
    box?.focus();
  });

  // The preview of the team chosen (TU-1), or what is left once shared.
  $effect(() => {
    const id = teamId;
    const v = untrack(() => view);
    if (v === 'shared') void loadFollowUps();
    else if (id) void loadPreview(id);
  });

  async function loadPreview(id: string) {
    failure = '';
    try {
      const p = await teamShareApi.preview(project.id, id);
      if (id !== teamId) return;
      preview = p;
      address = p.resume?.choice.address ?? p.address;
      if (p.shared && view !== 'progress') {
        view = 'shared';
        void loadFollowUps();
      }
    } catch (e) {
      failure = errorText(e);
    }
  }

  async function loadFollowUps() {
    try {
      follow = await teamShareApi.followUps(project.id);
    } catch {
      follow = null;
    }
  }

  const stops = $derived(preview ? stopper(preview) : null);
  /** A member proposes (TU-3): the button, or where their proposal is. */
  const proposable = $derived(!!preview && canPropose(preview));
  const proposal = $derived(preview?.proposal && preview.proposal.team === preview.team ? preview.proposal : null);
  const proposing = $derived(proposable || (!!proposal && proposal.state !== 'refused'));
  let sending = $state(false);
  /** What stops the gesture; the rule « an administrator shares » is said by the proposal instead. */
  const blocks = $derived((preview?.blocks ?? []).filter((b) => !(proposing && b.kind === 'member')));
  const tickets = $derived(preview ? ticketsToPour(preview.pour) : { files: 0, locals: 0, total: 0 });
  const memories = $derived(preview ? memoryToPour(preview.pour) : 0);
  const memoryAny = $derived(memories > 0);
  const remotes = $derived(preview ? addresses(preview) : []);
  const members = $derived(preview?.members ?? team?.members ?? 0);
  const faces = $derived(facesOf(project.id, Object.values(app.tickets), app.settings.userName));
  const me = $derived(faces.find((f) => f.me) ?? null);
  /** The gesture can go: a preview read, nothing that stops it, an administrator. */
  const canShare = $derived(!!preview && !stops && preview.admin);
  const resumable = $derived(!!preview?.resume && !stops);
  const teamName = $derived(preview?.teamName || team?.name || '');

  const stepTitle = (s: ShareStep) =>
    s === 'list'
      ? t('teamShare.detail.list', { team: teamName })
      : s === 'attach'
        ? t('teamShare.detail.attach')
        : s === 'board'
          ? t('teamShare.detail.board')
          : t('teamShare.detail.pour');

  // « Ramener en local » (MT-0): its confirmation (what is written, what is lost), then the gesture. The team server is
  // neither read nor written; the project leaves its team, the bubble closes.
  let home = $state<HomePreview | null>(null);
  let homing = $state(false);
  async function openHome() {
    view = 'home';
    home = null;
    failure = '';
    try {
      home = await teamShareApi.homePreview(project.id);
    } catch (e) {
      failure = errorText(e);
    }
  }
  async function bringHome() {
    if (!home || homing) return;
    homing = true;
    failure = '';
    try {
      const done = await teamShareApi.home(project.id);
      app.replaceProject(done.project);
      app.toast(t('teamShare.home.done', { project: project.name, count: done.tickets + done.ticketsSame }), 'info');
      onclose(false);
    } catch (e) {
      failure = errorText(e);
    } finally {
      homing = false;
    }
  }

  async function share() {
    if (!preview || !canShare) return;
    const choice = choiceOf(preview, { tickets: takeTickets, docs: takeMemory, address });
    await go(() => teamShareApi.share(project.id, preview!.team, choice), []);
  }

  async function propose() {
    if (!preview || !proposable || sending) return;
    sending = true;
    failure = '';
    try {
      const mine = await teamShareApi.propose(
        project.id,
        preview.team,
        choiceOf(preview, { tickets: takeTickets, docs: takeMemory, address }),
      );
      preview = { ...preview, proposal: mine };
      view = 'entry';
    } catch (e) {
      failure = errorText(e);
    } finally {
      sending = false;
    }
  }

  async function resume() {
    if (!preview) return;
    const before = preview.resume?.done ?? SHARE_STEPS.filter((s) => run?.steps[s] === 'done' || run?.steps[s] === 'already');
    await go(() => teamShareApi.resume(project.id), before);
  }

  async function go(gesture: () => Promise<import('../../lib/team-share.svelte').ShareDone>, before: ShareStep[]) {
    const id = preview!.team;
    teamShareRuns.start(project.id, id, before);
    view = 'progress';
    try {
      const done = await gesture();
      app.replaceProject(done.project);
      follow = done.followUps;
      teamShareRuns.end(project.id, null);
      view = 'shared';
    } catch (e) {
      const error = errorText(e);
      teamShareRuns.end(project.id, error);
      try {
        preview = await teamShareApi.preview(project.id, id);
      } catch {
        // The stop is said already.
      }
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      // The detail goes back to the bubble; the bubble closes.
      if (view === 'detail') view = 'entry';
      else if (view === 'home' && !homing) view = 'shared';
      else onclose(true);
    }
  }

  function openTeam() {
    onclose(false);
    app.modal = { kind: 'team', step: 'home', teamId: teamId || undefined };
  }

  function invite() {
    onclose(false);
    app.modal = { kind: 'team', step: 'invite', teamId };
  }

  function commit() {
    onclose(false);
    app.modal = { kind: 'commit', projectId: project.id, agentId: null };
  }

  async function copy(command: string) {
    try {
      await navigator.clipboard.writeText(command);
      app.toast(t('teamShare.shared.copied', { command }), 'info');
    } catch {
      // The command stays written on the button.
    }
  }

  const label = $derived(
    view === 'detail'
      ? t('teamShare.detail.label', { project: project.name })
      : view === 'progress'
        ? t('teamShare.progress.label', { project: project.name })
        : view === 'shared'
          ? t('teamShare.shared.label', { project: project.name, team: teamName })
          : view === 'home'
            ? t('teamShare.home.label', { project: project.name })
            : t('teamShare.bubble.title', { project: project.name }),
  );
  /** Those named in the bubble once shared: four at most, this device's user first. */
  const named = $derived(faces.slice(0, 4));
  const others = $derived(Math.max(0, members - named.length));
  const diffLines = $derived(
    (follow?.commit?.diff ?? '').split('\n').filter((l) => l && !l.startsWith('diff --git') && !l.startsWith('index ')),
  );
</script>

{#snippet n(i: number, s: ShareStep)}
  {@const st = run?.steps[s]}
  <span class="n" class:ok={st === 'done' || st === 'already'} class:run={st === 'running'} class:ko={st === 'failed'} aria-hidden="true">
    {#if st === 'done' || st === 'already'}<Icon name="check" size={12} />{:else if st === 'failed'}<Icon
        name="warn"
        size={12}
      />{:else}{i + 1}{/if}
  </span>
{/snippet}

{#snippet blockList()}
  {#if blocks.length}
    <ul class="blocks" aria-label={t('teamShare.bubble.blocked')} data-testid="share-blocks">
      {#each blocks as b (b.kind)}
        <li class:stops={b.stops} data-kind={b.kind}><Icon name={b.stops ? 'lock' : 'info'} size={12} /><span>{b.reason}</span></li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet proposalLine()}
  {#if proposal}
    <p class="said" class:ko={proposal.state === 'refused'} role="status" data-testid="share-proposal" data-state={proposal.state}>
      <Icon name={proposal.state === 'refused' ? 'warn' : proposal.state === 'accepted' ? 'check' : 'clock'} size={13} />
      <span>
        {proposal.state === 'pending'
          ? t('teamShare.propose.pending', { team: teamName })
          : proposal.state === 'accepted'
            ? t('teamShare.propose.accepted', { team: teamName })
            : proposal.reason
              ? t('teamShare.propose.refusedWhy', { team: teamName, reason: proposal.reason })
              : t('teamShare.propose.refused', { team: teamName })}
      </span>
    </p>
  {/if}
{/snippet}

{#snippet proposeButton(testid: string)}
  <button class="btn primary" onclick={propose} disabled={sending} data-testid={testid}>
    {t('teamShare.propose.button', { team: teamName })}
  </button>
{/snippet}

{#snippet resumeBand()}
  {#if preview?.resume?.stopped}
    <p class="band" role="status" data-testid="share-resume-band">
      <Icon name="warn" size={13} />
      <span>
        {t('teamShare.progress.resumeBand', {
          team: teamName,
          step: stepTitle(preview.resume.stopped.step),
          error: preview.resume.stopped.error,
        })}
      </span>
    </p>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="pop"
  role="dialog"
  aria-label={label}
  tabindex="-1"
  bind:this={box}
  style:right="{place.right}px"
  style:top="{place.top}px"
  onkeydown={onKey}
  data-testid="share-bubble"
  data-view={view}
>
  {#if view === 'entry'}
    <h3>{t('teamShare.bubble.title', { project: project.name })}</h3>
    <div class="rowx">
      <span class="av">{me?.initials ?? '?'}</span>
      <span><b>{t('teamShare.bubble.onlyYou')}</b> <span class="muted">· {t('teamShare.bubble.forNow')}</span></span>
    </div>
    <div class="rowx spread">
      {#if list.length > 1}
        <label class="sel">
          <SpacePlate name={team?.name ?? ''} size={20} />
          <select bind:value={teamId} aria-label={t('teamShare.bubble.team')} data-testid="share-team">
            {#each list as x (x.id)}<option value={x.id}>
                {t('teamShare.bubble.teamOption', { team: x.name, server: x.server })}
              </option>{/each}
          </select>
        </label>
      {:else if team}
        <span class="sel still">
          <SpacePlate name={team.name} size={20} /><span class="ell">
            {t('teamShare.bubble.teamOption', { team: team.name, server: team.server })}
          </span>
        </span>
      {/if}
      {#if resumable}
        <button class="btn primary" onclick={resume} data-testid="share-resume">{t('teamShare.progress.resume')}</button>
      {:else if canShare}
        <button class="btn primary" onclick={share} data-testid="share-go">{t('teamShare.bubble.shareWith', { team: teamName })}</button>
      {:else if proposable}
        {@render proposeButton('share-propose')}
      {/if}
    </div>
    {@render resumeBand()}
    {@render proposalLine()}
    <div class="oneline">
      <b><Icon name="up" size={12} />{t('teamShare.bubble.goes', { team: teamName })}</b><span>{t('teamShare.bubble.goesWhat')}</span>
      <b><Icon name="lock" size={12} />{t('teamShare.bubble.stays')}</b><span>{t('teamShare.bubble.staysWhat')}</span>
    </div>
    {#if !preview && !failure}<p class="muted small">{t('teamShare.bubble.loading')}</p>{/if}
    {#if failure}<p class="err" role="alert">{failure}</p>{/if}
    {@render blockList()}
    <div class="acts">
      <button class="btn ghost sm" onclick={() => (view = 'detail')} disabled={!preview} data-testid="share-detail">
        <Icon name="read" size={12} />{t('teamShare.bubble.detail')}
      </button>
      <span class="sp"></span>
      {#if team}<button class="btn ghost sm" onclick={openTeam}>
          <Icon name="team" size={12} />{t('teamShare.bubble.openTeam', { team: team.name })}
        </button>{/if}
    </div>
  {:else if view === 'detail' && preview}
    <h3>
      <button class="back" aria-label={t('teamShare.bubble.back')} onclick={() => (view = 'entry')}><Icon name="left" size={13} /></button>
      {t('teamShare.detail.title', { team: teamName })}
    </h3>
    <ol class="plan" data-testid="share-plan">
      <li class="prow">
        {@render n(0, 'list')}<b>{stepTitle('list')}</b>
        {#if preview.listed}
          <span class="s">{t('teamShare.detail.listAlready', { team: teamName })}</span>
        {:else if remotes.length > 1}
          <span class="s">
            <select class="mono addr xs" bind:value={address} aria-label={t('teamShare.detail.address')} data-testid="share-address">
              {#each remotes as r (r.name)}<option value={r.url}>{r.name} · {r.url}</option>{/each}
            </select>
          </span>
        {:else}
          <span class="s ell">
            <span class="mono" data-testid="share-address">{preview.address ?? ''}</span> · {t('teamShare.detail.listRead')}
          </span>
        {/if}
      </li>
      <li class="prow">
        {@render n(1, 'attach')}<b>{stepTitle('attach')}</b>
        <span class="s">
          <Rich k="teamShare.detail.attachWhat">
            {#snippet key()}<span class="mono">team</span>{/snippet}{#snippet file()}<span class="mono">.escouade.yml</span>{/snippet}
          </Rich>
        </span>
      </li>
      <li class="prow">
        {@render n(2, 'board')}<b>{stepTitle('board')}</b>
        <span class="s">{members > 1 ? t('teamShare.detail.boardWhat', { count: members - 1 }) : t('teamShare.detail.boardAlone')}</span>
      </li>
      <li class="prow">
        {@render n(3, 'pour')}<b>{stepTitle('pour')}</b>
        {#if tickets.total || memoryAny}
          <span class="s">
            <Rich k="teamShare.detail.pourWhat">{#snippet folder()}<span class="mono">{preview!.pour.folder}</span>{/snippet}</Rich>
          </span>
          <span class="chips">
            {#if tickets.total}
              <label class="chip">
                <input type="checkbox" bind:checked={takeTickets} data-testid="share-take-tickets" />{t('teamShare.detail.tickets', {
                  count: tickets.total,
                })}
              </label>
            {/if}
            {#if memoryAny}
              <label class="chip">
                <input type="checkbox" bind:checked={takeMemory} data-testid="share-take-docs" />{t('teamShare.detail.memories', {
                  count: memories,
                })}
              </label>
            {/if}
          </span>
        {:else}
          <span class="s">{t('teamShare.detail.nothing')}</span>
        {/if}
      </li>
    </ol>
    <div class="who" data-testid="share-access">
      <span class="muted">{t('teamShare.detail.access')}</span>
      <b>{t('teamShare.detail.accessAll', { count: members })}</b>
      <Faces faces={faces.slice(0, 5)} more={Math.max(0, members - Math.min(5, faces.length))} size={20} ring="var(--panel)" />
    </div>
    {@render resumeBand()}
    {@render proposalLine()}
    {@render blockList()}
    <div class="acts">
      <span class="hint">
        <Icon name="info" size={12} />{proposing ? t('teamShare.propose.what') : t('teamShare.detail.nothingLeaves')}
      </span>
      <span class="sp"></span>
      {#if resumable}
        <button class="btn primary" onclick={resume} data-testid="share-resume">{t('teamShare.progress.resume')}</button>
      {:else if canShare}
        <button class="btn primary" onclick={share} data-testid="share-submit">{t('teamShare.detail.share')}</button>
      {:else if proposable}
        {@render proposeButton('share-propose-submit')}
      {/if}
    </div>
  {:else if view === 'progress'}
    <h3>{t('teamShare.progress.title', { team: teamName })}</h3>
    <ol class="plan" data-testid="share-progress" aria-live="polite">
      {#each SHARE_STEPS as s, i (s)}
        {@const st = run?.steps[s]}
        <li class="prow" data-step={s} data-status={st ?? 'waiting'}>
          {@render n(i, s)}<b>{stepTitle(s)}</b>
          <span class="s">
            {#if st === 'running'}{t('teamShare.progress.running')}{:else if st === 'done'}{t(
                'teamShare.progress.done',
              )}{:else if st === 'already'}{t('teamShare.progress.already')}{:else if st === 'failed'}{t('teamShare.progress.failed')}{/if}
          </span>
        </li>
      {/each}
    </ol>
    {#if run?.failed && !run.running}
      <p class="err" role="alert" data-testid="share-stopped">
        {t('teamShare.progress.stopped', { step: stepTitle(run.failed.step), error: run.failed.error })}
      </p>
      <div class="acts">
        <span class="sp"></span>
        <button class="btn primary" onclick={resume} data-testid="share-resume">{t('teamShare.progress.resume')}</button>
      </div>
    {:else if runDone(run) && !run?.running}
      <div class="acts">
        <span class="sp"></span>
        <button class="btn" onclick={() => (view = 'shared')}>{t('teamShare.progress.done')}</button>
      </div>
    {/if}
  {:else if view === 'shared'}
    <h3><SpacePlate name={teamName} size={22} />{t('teamShare.shared.title', { team: teamName })}</h3>
    <div class="people" data-testid="share-people">
      {#each named as f (f.name)}
        <div>
          <span class="av">{f.initials}</span><span class="ell">{f.me ? t('teamShare.shared.you', { name: f.name }) : f.name}</span>
        </div>
      {/each}
      {#if others > 0}<span class="muted small">{t('teamShare.shared.others', { count: others })}</span>{/if}
      <span class="muted small">{t('teamShare.shared.whole', { count: members })}</span>
    </div>
    {#if follow?.commit || follow?.remove}
      <div class="next-list" aria-label={t('teamShare.shared.left')}>
        {#if follow.commit}
          <div class="next" data-testid="share-commit">
            <span class="ic"><Icon name="edit" size={14} /></span>
            <b>
              <Rich k={follow.commit.new ? 'teamShare.shared.commitNew' : 'teamShare.shared.commitTitle'}>
                {#snippet file()}<span class="mono">{follow!.commit!.path}</span>{/snippet}
              </Rich>
            </b>
            <span class="s">
              <Rich k="teamShare.shared.commitWhat" team={teamName}>{#snippet key()}<span class="mono">team</span>{/snippet}</Rich>
            </span>
            <span class="r">
              <button class="btn sm" aria-expanded={diffOpen} onclick={() => (diffOpen = !diffOpen)} data-testid="share-diff">
                {diffOpen ? t('teamShare.shared.hideDiff') : t('teamShare.shared.diff')}
              </button>
              <button class="btn sm" onclick={commit} data-testid="share-commit-open">{t('teamShare.shared.commit')}</button>
            </span>
          </div>
          {#if diffOpen}
            <pre class="diff mono" data-testid="share-diff-text">{#each diffLines as l, i (i)}<span
                  class:a={l.startsWith('+') && !l.startsWith('+++')}
                  class:d={l.startsWith('-') && !l.startsWith('---')}
                  class:h={l.startsWith('@@') || l.startsWith('+++') || l.startsWith('---')}>{l}</span
                >{'\n'}{/each}</pre>
          {/if}
        {/if}
        {#if follow.remove}
          {@const rm = follow.remove}
          <div class="next" data-testid="share-remove">
            <span class="ic"><Icon name="archive" size={14} /></span>
            <b><Rich k="teamShare.shared.removeTitle">{#snippet folder()}<span class="mono">{rm.folder}/</span>{/snippet}</Rich></b>
            <span class="s">
              {rm.tracked.length ? t('teamShare.shared.removeWhat', { count: rm.tracked.length }) : t('teamShare.shared.removeDisk')}
            </span>
            {#if rm.command}
              <span class="r">
                <button
                  class="btn sm"
                  aria-label={t('teamShare.shared.copy', { command: rm.command })}
                  onclick={() => copy(rm.command)}
                  data-testid="share-rm"
                >
                  <Icon name="copy" size={12} /><span class="mono">git rm -r</span>
                </button>
              </span>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    <div class="acts">
      {#if team?.role === 'admin'}
        <button class="btn ghost sm" onclick={invite} data-testid="share-invite">
          <Icon name="plus" size={12} />{t('teamShare.shared.invite', { team: teamName })}
        </button>
      {/if}
      <button class="btn ghost sm" onclick={openHome} data-testid="share-home">
        <Icon name="download" size={12} />{t('teamShare.home.button')}
      </button>
      <span class="sp"></span>
      {#if team}<button class="btn ghost sm" onclick={openTeam}>
          <Icon name="team" size={12} />{t('teamShare.bubble.openTeam', { team: team.name })}
        </button>{/if}
    </div>
  {:else if view === 'home'}
    <h3>
      <button class="back" aria-label={t('teamShare.home.cancel')} onclick={() => (view = 'shared')} disabled={homing}>
        <Icon name="left" size={13} />
      </button>{t('teamShare.home.title', { project: project.name })}
    </h3>
    <p class="small">{t('teamShare.home.lead', { team: home?.teamName || teamName })}</p>
    {#if failure}<p class="said ko" role="alert"><Icon name="warn" size={13} /><span>{failure}</span></p>{/if}
    {#if !home && !failure}<p class="muted small">{t('teamShare.bubble.loading')}</p>{/if}
    {#if home}
      <div class="home" data-testid="share-home-confirm">
        <b>{t('teamShare.home.written')}</b>
        {#if home.nothing}<p class="muted small">{t('teamShare.home.nothing')}</p>{/if}
        <ul data-testid="share-home-written">
          <li data-what="tickets">{t('teamShare.home.tickets', { count: home.tickets.length, folder: home.folder })}</li>
          {#if home.docs.length || home.docsSame}<li data-what="docs">
              {t('teamShare.home.docs', { count: home.docs.length + home.docsSame })}
            </li>{/if}
          <li data-what="memories">{t('teamShare.home.memories', { count: home.memories.length })}</li>
          {#if home.locals}<li data-what="locals">{t('teamShare.home.locals', { count: home.locals })}</li>{/if}
          {#if home.teamKey}<li data-what="teamKey">{t('teamShare.home.teamKey')}</li>{/if}
          {#if home.docsLeft.length}<li class="muted" data-what="left">{t('teamShare.home.left', { count: home.docsLeft.length })}</li>{/if}
        </ul>
        <b>{t('teamShare.home.lost')}</b>
        <ul class="muted" data-testid="share-home-lost">
          {#each home.lost as l (l)}<li>{l}</li>{/each}
        </ul>
      </div>
    {/if}
    <div class="acts">
      <button class="btn ghost sm" onclick={() => (view = 'shared')} disabled={homing}>{t('teamShare.home.cancel')}</button>
      <span class="sp"></span>
      <button class="btn primary" onclick={bringHome} disabled={!home || homing} data-testid="share-home-go">
        {homing ? t('teamShare.home.going') : t('teamShare.home.go')}
      </button>
    </div>
  {:else}
    <p class="muted small">{t('teamShare.bubble.loading')}</p>
  {/if}
</div>

<style>
  .home {
    display: grid;
    gap: 6px;
  }
  .home ul {
    margin: 0 0 4px;
    padding-left: 18px;
    display: grid;
    gap: 3px;
    font-size: 12.5px;
  }
  .pop {
    position: fixed;
    z-index: 80;
    width: min(468px, calc(100vw - 24px));
    max-height: calc(100vh - 54px);
    overflow-y: auto;
    overscroll-behavior: contain;
    display: grid;
    gap: 12px;
    align-content: start;
    padding: 16px 16px 14px;
    border-radius: 14px;
    background: var(--panel);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 18px 48px -10px rgba(0, 0, 0, calc(0.8 * var(--shade)));
    color: var(--text);
    font-size: 13px;
    animation: ccFadeIn 0.16s var(--ease);
    outline: none;
    user-select: text;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }
  .back {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin-left: -4px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .back:hover {
    background: var(--hover);
    color: var(--text);
  }
  .rowx {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .rowx b {
    font-weight: 600;
  }
  .spread {
    justify-content: space-between;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    margin: 0;
    font-size: 12px;
  }
  .ell {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .av {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: rgba(var(--fg-rgb), 0.08);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font-size: 10.5px;
    font-weight: 680;
  }
  .sel {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 30px;
    padding: 0 8px 0 5px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-weight: 600;
    font-size: 12.5px;
  }
  /* The plate and the select make one field: the select inside without its own well nor ring, the field's focus on the
     whole (the chevron of the common select kept). */
  .sel select {
    height: 100%;
    padding-left: 0;
    background-color: transparent;
    box-shadow: none;
    font: inherit;
  }
  .sel:focus-within {
    box-shadow:
      inset 0 0 0 1px color-mix(in oklch, var(--p) 60%, transparent),
      0 0 0 3px color-mix(in oklch, var(--p) 14%, transparent);
  }
  .oneline {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 5px 10px;
    align-items: baseline;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font-size: 12px;
  }
  .oneline b {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    font-weight: 620;
    white-space: nowrap;
  }
  .blocks {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    color: var(--soft);
  }
  .blocks li {
    display: flex;
    align-items: baseline;
    gap: 7px;
  }
  .blocks li.stops {
    color: var(--warn-ink);
  }
  .blocks :global(.icon) {
    flex: none;
    transform: translateY(2px);
  }
  .band,
  .said,
  .err {
    display: flex;
    align-items: baseline;
    gap: 7px;
    min-width: 0;
    overflow-wrap: anywhere;
    margin: 0;
    padding: 8px 10px;
    border-radius: 8px;
    background: oklch(from var(--wait) l c h / 0.1);
    color: var(--warn-ink);
    font-size: 12px;
  }
  .said {
    background: oklch(from var(--brand) l c h / 0.1);
    color: var(--teal-ink);
  }
  .said.ko,
  .err {
    background: oklch(from var(--del) l c h / 0.1);
    color: var(--del);
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .sp {
    flex: 1;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 12px;
  }
  .plan {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .prow {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr);
    gap: 2px 10px;
    align-items: center;
    padding: 7px 0;
    border-top: 1px solid var(--line);
  }
  .prow:first-child {
    border-top: 0;
  }
  .prow b {
    font-weight: 620;
    font-size: 12.5px;
  }
  .prow .s,
  .prow .chips {
    grid-column: 2;
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .n {
    display: grid;
    grid-row: span 2;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--muted);
    font-size: 11px;
    font-weight: 700;
  }
  .n.ok {
    background: oklch(from var(--run) l c h / 0.14);
    box-shadow: none;
    color: var(--run);
  }
  .n.run {
    box-shadow: inset 0 0 0 1.5px var(--brand);
    color: var(--teal-ink);
    animation: share-pulse 1s ease-in-out infinite alternate;
  }
  .n.ko {
    background: oklch(from var(--del) l c h / 0.12);
    box-shadow: none;
    color: var(--del);
  }
  @keyframes share-pulse {
    from {
      box-shadow: inset 0 0 0 1.5px color-mix(in oklch, var(--brand) 35%, transparent);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .n.run {
      animation: none;
    }
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 24px;
    padding: 2px 8px 2px 6px;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 12px;
    cursor: pointer;
  }
  .chip input {
    margin: 0;
    accent-color: var(--primary);
  }
  .addr {
    max-width: 100%;
    font-size: 11.5px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12.5px;
  }
  .who b {
    font-weight: 600;
  }
  .people {
    display: grid;
    gap: 2px;
  }
  .people div {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 34px;
    font-size: 12.5px;
  }
  .next-list {
    display: grid;
    gap: 10px;
  }
  .next {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr) auto;
    gap: 3px 10px;
    align-items: center;
    padding: 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .next .ic {
    display: grid;
    grid-row: span 2;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.05);
    color: var(--soft);
  }
  .next b {
    font-size: 12.5px;
    font-weight: 620;
  }
  .next .s {
    grid-column: 2;
    color: var(--muted);
    font-size: 12px;
  }
  .next .r {
    display: flex;
    grid-column: 3;
    grid-row: 1 / span 2;
    gap: 6px;
  }
  .diff {
    max-height: 180px;
    margin: -4px 0 0;
    padding: 8px 10px;
    overflow: auto;
    border-radius: 8px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font-size: 11.5px;
    line-height: 1.5;
    white-space: pre;
  }
  .diff .a {
    color: var(--add, var(--run));
  }
  .diff .d {
    color: var(--del);
  }
  .diff .h {
    color: var(--muted);
  }
</style>

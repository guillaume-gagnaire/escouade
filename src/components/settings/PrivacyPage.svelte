<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Icon from '../Icon.svelte';
  import { t } from '../../lib/i18n';
  import { engineName } from '../../lib/engines';
  import { installedEngines } from '../../lib/installed';
  import { accountName, accountsFor, dedicated, defaultEngine, isPrincipal, sharedBy, strandedBy, unreserve } from '../../lib/accounts';
  import { api } from '../../lib/ipc';
  import { fList } from '../../lib/format';
  import { activeIn, markOf } from '../../lib/plugins';
  import { wholeApp } from '../../lib/plugins-settings';
  import { plugins } from '../../lib/plugins-view.svelte';
  import { settingsForm } from '../../lib/settings.svelte';
  import { lockLine, locksFor, reservationLock } from '../../lib/locks.svelte';
  import { IS_WINDOWS } from '../../lib/platform';
  import { app } from '../../lib/state.svelte';
  import { tip } from '../../lib/tip';
  import type { Key } from '../../lib/i18n/types';
  import type { Account, BarrierStatus, Project } from '../../lib/types';
  import Group from './Group.svelte';
  import Row from './Row.svelte';
  import ReserveConfirm from './ReserveConfirm.svelte';
  import TakeOwnershipConfirm from './TakeOwnershipConfirm.svelte';
  import Switch from './Switch.svelte';

  // Projets › <projet> › Confidentialité: what the project keeps to itself. Private or not (what the other projects'
  // agents see of it), its files harness by harness and its accounts when private, the remote control of its agents,
  // and the plugins on in it (the other side of the « Projets » tab of a plugin's page).
  let { project }: { project: Project } = $props();

  onMount(() => void plugins.load());

  const draft = $derived(settingsForm.project!);
  /** The project as the backend last found it: what a plugin's default reads (a private project is off by default). */
  const live = $derived(app.projects.find((p) => p.id === project.id) ?? project);

  /**
   * A private project's accounts (ESC-141), as drafted: those of its default harness reserved to it alone, and those its
   * agents may still go to that it shares with other projects (sessions, memory and history common there).
   */
  const privateEngine = $derived(draft.engine ?? defaultEngine());
  const asDrafted = $derived({ id: project.id, account: draft.account, private: draft.private, sharedOnLimit: draft.sharedOnLimit });
  const ownAccounts = $derived(accountsFor(asDrafted, privateEngine).filter((a) => dedicated(a, project.id)));
  const sharedAccounts = $derived(sharedBy(asDrafted, privateEngine));
  /** What `accounts.reservation` imposes on it (ESC-564): no reservation, or its own accounts alone. */
  const reservation = $derived(reservationLock(locksFor(live)));
  const denied = $derived(reservation?.value === 'denied');
  const required = $derived(reservation?.value === 'required');
  /** Its last account of its own, kept while the policy requires one. */
  const lastKept = $derived(required && ownAccounts.length === 1);
  const quotedNames = (list: Account[]) => fList(list.map((a) => t('accounts.tab.quoted', { name: accountName(a) })));

  /**
   * What stays common on a shared account (ESC-556), harness by harness: the fence keeps the private project's sessions from the
   * other projects' agents; a harness with a folder per agent shares only its sign-in and its quota.
   */
  const COMMON: Partial<Record<string, 'claude' | 'codex' | 'copilot' | 'opencode' | 'perAgent'>> = {
    claude: 'claude',
    codex: 'codex',
    copilot: 'copilot',
    opencode: 'opencode',
    cursor: 'perAgent',
    vibe: 'perAgent',
    agy: 'perAgent',
    gemini: 'perAgent',
  };
  const common = $derived(t(`accounts.private.common.${COMMON[privateEngine] ?? 'other'}`, { harness: engineName(privateEngine) }));

  /** A reservation asked first (ESC-556): the account, and the projects it would leave without an account of its harness. */
  let asking = $state<{ account: Account; stranded: Project[] } | null>(null);

  /**
   * « Réserver <compte> à ce projet »: saved at once, as Réglages › Comptes et harness saves its accounts; asked first when it
   * would leave other projects without an active account of its harness.
   */
  function reserveHere(a: Account) {
    const stranded = strandedBy(a, [project.id]);
    if (stranded.length) asking = { account: a, stranded };
    else void reserve(a);
  }
  async function reserve(a: Account) {
    const list = await app.run(api.accountUpdate({ ...$state.snapshot(a), projects: [project.id] }));
    if (list) app.settings.accounts = list;
  }
  const addReserved = () => (app.modal = { kind: 'account', engine: privateEngine, reserveFor: project.id });

  /** The setting for all agents, as drafted in this window (not as saved), is on: it covers this project's agents already. */
  const coveredByAll = $derived(!!settingsForm.settings.remoteControlAll);

  /** What keeps a private project's files from the other projects' agents, harness by harness (ESC-140). */
  const FENCE = [
    { id: 'claude', name: 'Claude Code', kind: 'guard' },
    { id: 'codex', name: 'Codex', kind: 'barrier' },
    { id: 'opencode', name: 'OpenCode', kind: 'guard' },
    { id: 'copilot', name: 'Copilot CLI', kind: 'guard' },
    { id: 'cursor', name: 'Cursor CLI', kind: 'guard' },
    { id: 'vibe', name: 'Mistral Vibe', kind: 'guard' },
    { id: 'agy', name: 'Antigravity CLI', kind: 'guard' },
    { id: 'gemini', name: 'Gemini CLI', kind: 'guard' },
  ] as const;

  /**
   * Under Windows, where the Claude Code of the accounts runs (ESC-710): one of WSL is fenced by its sandbox, which Escouade
   * turns on (« Barrière »), one of Windows by its rules alone (« Garde-fou »). Asked once the project is private.
   */
  let claudeSides = $state<{ wsl: boolean; native: boolean }>({ wsl: false, native: true });
  $effect(() => {
    if (!IS_WINDOWS || !draft.private) return;
    let stale = false;
    void api
      .claudeSides()
      .then((s) => {
        if (!stale && s) claudeSides = s;
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  });

  /**
   * Under Windows, the barrier of « Projet privé » for this project as the core says it (WB-6): whether it applies (native
   * Windows), whether it holds, harness by harness. Never inferred here: « Barrière » only when it says so. Asked again
   * once a pose ends.
   */
  let barrier = $state<BarrierStatus | null>(null);
  const pose = $derived(app.barrierPose[project.id]);
  /** Asked again after « Prendre la propriété ». */
  let barrierAsked = $state(0);
  $effect(() => {
    void pose?.finished;
    void barrierAsked;
    if (!IS_WINDOWS) return;
    let stale = false;
    void api
      .barrierStatus(project.id)
      .then((s) => {
        if (!stale && s) barrier = s;
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  });
  const holds = $derived(!!barrier?.applies && barrier.holds);

  /** W8: « Projet privé » switched on here, under Windows: its line said once, with the pose's progress. */
  let switchedOn = $state(false);
  let wasOn = untrack(() => draft.private);
  $effect(() => {
    const on = draft.private;
    if (on && !wasOn) switchedOn = true;
    if (!on) switchedOn = false;
    wasOn = on;
  });

  /** What stays a guard behind the barrier, harness by harness (`fenceLeft`). */
  const LEFT: Record<string, 'claude' | 'codex' | 'opencode' | 'perAgent'> = { claude: 'claude', codex: 'codex', opencode: 'opencode' };

  type Kind = 'guard' | 'barrier' | 'refused';
  type FenceRow = { id: string; name: string; kind: Kind; text: string };
  /**
   * The harnesses of FENCE an installed plugin declares (ESC-407); Claude Code of WSL on a row of its own. Under native
   * Windows, the barrier holding, an Escouade harness behind it says so, with what stays a guard; Copilot CLI is not started.
   */
  const fence = $derived(
    FENCE.filter((f) => installedEngines().some((e) => e.id === f.id)).flatMap((f): FenceRow[] => {
      const under = holds ? barrier!.harnesses.find((h) => h.id === f.id)?.kind : undefined;
      let row: FenceRow = { id: f.id, name: f.name, kind: f.kind, text: t(`settings.project.fenceHow.${f.id}` as Key) };
      if (under === 'barrier')
        row = {
          ...row,
          kind: 'barrier',
          text: `${t('settings.project.fenceBarrier')} ${t(`settings.project.fenceLeft.${LEFT[f.id] ?? 'perAgent'}`)}`,
        };
      else if (under === 'refused') row = { ...row, kind: 'refused', text: t('settings.project.fenceCopilotWindows') };
      if (f.id !== 'claude' || !claudeSides.wsl) return [row];
      const wsl: FenceRow = {
        id: 'claude-wsl',
        name: t('settings.project.fenceClaudeWsl'),
        kind: 'barrier',
        text: t('settings.project.fenceHow.claudeWsl'),
      };
      if (!claudeSides.native) return [wsl];
      return [under ? row : { ...row, text: t('settings.project.fenceHow.claudeWindows') }, wsl];
    }),
  );
  const KIND_ICON: Record<Kind, 'lock' | 'shield' | 'stop'> = { barrier: 'lock', guard: 'shield', refused: 'stop' };

  /**
   * « Réparer la barrière » (WB-5): the Windows barrier's inheritance posed again on every refused folder, whole, its
   * progress said by the core (`app.barrierRepair`); what it did, once done.
   */
  let repairing = $state(false);
  let repaired = $state<{ paths: number; objects: number; failed: string[] } | null>(null);
  async function repairBarrier() {
    repairing = true;
    repaired = null;
    app.barrierRepair = null;
    try {
      const r = await app.run(api.barrierRepair());
      if (r) repaired = r;
    } finally {
      repairing = false;
      app.barrierRepair = null;
    }
  }

  /**
   * « Prendre la propriété » (ESC-82): a refused folder whose owner is the Administrators group becomes the user's, its top
   * only, after their consent; the barrier is asked again.
   */
  let took = $state<string | null>(null);
  /** The folder whose ownership is being asked for (`TakeOwnershipConfirm`). */
  let owning = $state<string | null>(null);
  async function takeOwnership(path: string) {
    const done = await app.run(api.barrierTakeOwnership(project.id, path).then(() => true));
    if (!done) return;
    took = path;
    barrierAsked++;
  }

  /** The plugins that reach a project one by one (a theme reaches the whole app: it has no switch here). */
  const perProject = $derived(plugins.list.filter((p) => !wholeApp(p)));
</script>

<!-- « Projet privé »: what the agents of the other projects see of it through the MCP server; for a private one only
     (choice 28 of the 2.0 design), what keeps its files from them harness by harness, then its accounts. -->
<Group anchor="private">
  <Row
    label={t('settings.project.private')}
    desc={IS_WINDOWS
      ? `${t('settings.project.privateDesc')} ${t(barrier?.applies ? 'settings.project.privateWindows' : 'settings.project.privateWindowsGuard')}`
      : t('settings.project.privateDesc')}
    shared="private"
    row="private"
  >
    <Switch label={t('settings.project.private')} bind:on={draft.private} />
  </Row>
  {#if barrier?.applies}
    <Row label={t('settings.project.codexCommands')} desc={t('settings.project.codexCommandsDesc')} descId="codex-commands-desc" wide>
      <textarea
        class="field mono commands"
        rows="6"
        aria-label={t('settings.project.codexCommands')}
        aria-describedby="codex-commands-desc"
        value={draft.codexCommands.join('\n')}
        onchange={(e) =>
          (draft.codexCommands = e.currentTarget.value
            .split('\n')
            .map((l) => l.trim())
            .filter(Boolean))}></textarea>
    </Row>
  {/if}
  {#if draft.private}
    {@const harness = engineName(privateEngine)}
    {#if switchedOn && barrier?.applies}
      <!-- W8 (WB-6): said once, at the switching on, without a consent of its own; the pose's progress under it. -->
      <div class="pose" data-testid="barrier-on" role="status">
        <p><Icon name="lock" size={13} /><span>{t('settings.project.barrierOn')}</span></p>
        {#if pose && !pose.finished}
          {#if pose.total > 0}
            <progress max={pose.total} value={pose.done}></progress>
            <span class="pose-at">{t('settings.project.barrierPosing', { done: pose.done, total: pose.total })}</span>
          {:else}
            <span class="pose-at">{t('settings.project.barrierPosingStart')}</span>
          {/if}
        {:else if pose?.finished && !pose.refusal}
          <span class="pose-at">{t('settings.project.barrierPosed')}</span>
        {/if}
      </div>
    {/if}
    <p class="note" data-testid="private-third-party">{t('settings.project.privateThirdParty')}</p>
    <div class="sub-h"><b>{t('settings.project.fenceTitle')}</b><span>{t('settings.project.fenceDesc')}</span></div>
    <ul class="fence" aria-label={t('settings.project.fenceTitle')}>
      {#each fence as f (f.id)}
        <li>
          <span class="engine">{f.name}</span>
          <span class="kind smark" class:barrier={f.kind === 'barrier'} class:refused={f.kind === 'refused'}>
            <Icon name={KIND_ICON[f.kind]} size={12} /><span>{t(`settings.project.fenceKind.${f.kind}`)}</span>
          </span>
          <span class="how">{f.text}</span>
        </li>
      {/each}
    </ul>
    {#if barrier?.applies && barrier.refusal}
      <!-- W3: the core's words, with the gesture; its agents are not started. -->
      <p class="refusal" role="alert" data-testid="barrier-refused">
        <Icon name="warn" size={13} /><span>{t('settings.project.barrierRefused', { why: barrier.refusal })}</span>
      </p>
      {#if barrier.takeOwnership}
        {@const path = barrier.takeOwnership}
        <!-- ESC-82: the folder of the Administrators group, given back to the user after their consent. -->
        <div class="owner-fix">
          <button class="btn" data-testid="take-ownership" onclick={() => (owning = path)}>{t('settings.project.takeOwnership')}</button>
        </div>
      {/if}
    {:else if took}
      <p class="note" role="status" data-testid="ownership-taken">{t('settings.project.takeOwnershipDone', { path: took })}</p>
    {/if}
    {#if owning}
      {@const path = owning}
      <TakeOwnershipConfirm {path} onConfirm={() => takeOwnership(path)} onclose={() => (owning = null)} />
    {/if}
    <p class="note">{t(holds ? 'settings.project.fenceBarrierNote' : 'settings.project.fenceNote')}</p>
    {#if IS_WINDOWS && live.private}
      <Row label={t('settings.project.repairBarrier')} desc={t('settings.project.repairBarrierDesc')}>
        <button class="btn" data-testid="repair-barrier" disabled={repairing} onclick={repairBarrier}>
          {t('settings.project.repairBarrier')}
        </button>
      </Row>
      {#if repairing && app.barrierRepair}
        {@const p = app.barrierRepair}
        <div class="repair" role="status" data-testid="repair-progress">
          <progress max={p.total} value={p.done}></progress>
          <span class="path">{t('settings.project.repairBarrierRunning', { done: p.done, total: p.total, path: p.path })}</span>
        </div>
      {:else if repaired}
        <p class="note" role="status" data-testid="repair-done">
          {t('settings.project.repairBarrierDone', { paths: repaired.paths, objects: repaired.objects })}
          {#if repaired.failed.length}{t('settings.project.repairBarrierFailed', { list: repaired.failed.join(' ; ') })}{/if}
        </p>
      {/if}
    {/if}
    <!-- Its accounts (ESC-141): reserved to it alone, or shared, said as a fact (ESC-556): what its sessions keep there, what
         stays common, and the reservation as one more layer of isolation, optional. -->
    <div class="sub-h" data-anchor="private-accounts"><b>{t('accounts.tab.list')}</b></div>
    <div class="private-accounts">
      {#if reservation}
        <p class="lock" data-testid="reservation-lock">
          <Icon name="lock" size={13} /><span>
            {lockLine(reservation.by)} · {t(denied ? 'accounts.private.reservationDenied' : 'accounts.private.reservationRequired')}
          </span>
        </p>
      {/if}
      {#if ownAccounts.length}
        <div class="acct-note" data-testid="private-own">
          <Icon name="check-c" size={14} /><span class="grow" role="status">
            {t('accounts.private.own', { count: ownAccounts.length, names: quotedNames(ownAccounts), harness })}
            {#if ownAccounts.some(isPrincipal)}{t('accounts.private.machineToo', { harness })}{/if}
          </span>
          {#each ownAccounts as a (a.id)}
            <button
              class="btn"
              disabled={lastKept}
              use:tip={lastKept ? t('accounts.private.reservationLast') : t('accounts.private.unreserveTitle')}
              onclick={() => unreserve($state.snapshot(a), project.id)}
            >
              {ownAccounts.length > 1 ? `${t('accounts.private.unreserve')} · ${accountName(a)}` : t('accounts.private.unreserve')}
            </button>
          {/each}
        </div>
      {/if}
      {#if sharedAccounts.length || !ownAccounts.length}
        <div class="acct-note" data-testid="private-shared">
          <Icon name="info" size={14} />
          <span class="grow" role="status">
            {#if sharedAccounts.length}{t('accounts.private.shared', {
                count: sharedAccounts.length,
                names: quotedNames(sharedAccounts),
              })}
              {t('accounts.private.kept', { common })}
              {t('accounts.private.optional')}{/if}
          </span>
          {#each sharedAccounts as a (a.id)}
            <button
              class="btn"
              disabled={denied}
              use:tip={denied ? t('accounts.private.reservationDenied') : t('accounts.private.reserveTitle')}
              onclick={() => reserveHere(a)}
            >
              {t('accounts.private.reserve', { name: accountName(a) })}
            </button>
          {/each}
          <button class="btn" disabled={denied} use:tip={denied ? t('accounts.private.reservationDenied') : ''} onclick={addReserved}>
            {t('accounts.private.add')}
          </button>
        </div>
      {/if}
    </div>
    {#if asking}
      <ReserveConfirm
        account={asking.account}
        stranded={asking.stranded}
        target={live.name}
        onConfirm={() => reserve(asking!.account)}
        onAdd={addReserved}
        onclose={() => (asking = null)}
      />
    {/if}
    <Row
      label={t('accounts.private.sharedOnLimit')}
      desc={t('accounts.private.sharedOnLimitDesc')}
      lockedBy={required ? reservation!.by : null}
    >
      <Switch label={t('accounts.private.sharedOnLimit')} bind:on={draft.sharedOnLimit} />
    </Row>
  {/if}
</Group>

<!-- Only while a harness has Remote Control. -->
{#if installedEngines().some((e) => e.caps.remoteControl)}
  <Group title={t('settings.project.remoteTitle')}>
    <Row label={t('settings.project.remote')} desc={t('settings.project.remoteDesc')} row="projectRemote">
      {#snippet extra()}
        {#if coveredByAll}<span class="more" id="remote-covered">{t('settings.project.remoteGlobal')}</span>{/if}
      {/snippet}
      <!-- The setting for all agents covers every project: the switch shows it, the project's own value stays as it is. -->
      <Switch
        label={t('settings.project.remote')}
        disabled={coveredByAll}
        describedby={coveredByAll ? 'remote-covered' : undefined}
        bind:on={() => coveredByAll || draft.remoteControl, (v) => (draft.remoteControl = v)}
      />
    </Row>
  </Group>
{/if}

<!-- Its plugins (PROPOSITION.md §2): a switch per installed plugin, set at once as on the plugin's page. -->
<Group title={t('plugins.projects.title')} note={t('plugins.projects.intro')} anchor="plugins" aria-label={t('plugins.projects.title')}>
  {#if plugins.loaded && !perProject.length}
    <p class="note">{t('plugins.projects.noneInstalled')}</p>
  {/if}
  {#each perProject as p (p.id)}
    {@const on = activeIn(p, live)}
    <div class="plugin" class:off={!p.choices.enabled}>
      <span class="mark" aria-hidden="true">{markOf(p.name)}</span>
      <span class="nm">
        <b>{p.name}</b>{#if !p.choices.enabled}<span class="why">
            · {t('plugins.projects.appOffShort')}
          </span>{:else if live.private && !p.choices.projects[project.id]}<span class="why"> · {t('plugins.projects.private')}</span>{/if}
      </span>
      <button
        class="switch"
        class:on
        role="switch"
        aria-checked={on}
        aria-label={t('plugins.projects.pluginLabel', { name: p.name })}
        disabled={!p.choices.enabled}
        onclick={() => plugins.setProject(p.id, project.id, !on)}
      ></button>
    </div>
  {/each}
</Group>

<style>
  .commands {
    width: 320px;
    max-width: 100%;
    resize: vertical;
    font-size: 12px;
  }
  /* What `accounts.reservation` imposes (ESC-564): a padlock and who imposes it, as a locked row says it. */
  .lock {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 3px 0 0;
    color: var(--muted);
    font-size: 12px;
    font-weight: 550;
  }
  /* « Réparer la barrière » under way: a bar and the folder, cut on one line. */
  .repair {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  .repair progress {
    flex: none;
    width: 160px;
  }
  .repair .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* A title inside a group, its explanation beside it. */
  .sub-h {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    margin-top: 18px;
  }
  .sub-h b {
    font-weight: 600;
  }
  .sub-h span {
    color: var(--muted);
    font-size: 12px;
  }
  .note {
    max-width: 64ch;
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  /* « Ses fichiers », harness by harness (choice 28): « Garde-fou » neutral, « Barrière » green. */
  .fence {
    display: grid;
    margin: 10px 0 12px;
    padding: 0;
    list-style: none;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .fence li {
    display: grid;
    grid-template-columns: 110px 92px minmax(0, 1fr);
    align-items: baseline;
    gap: 10px;
    padding: 9px 12px;
    font-size: 12.5px;
  }
  .fence li + li {
    border-top: 1px solid var(--line);
  }
  .engine {
    font-weight: 560;
  }
  .smark {
    display: inline-flex;
    align-items: center;
    justify-self: start;
    gap: 5px;
    width: fit-content;
    height: 19px;
    padding: 0 6px;
    border-radius: 5px;
    background: rgba(var(--fg-rgb), 0.05);
    color: var(--soft);
    font-size: 11px;
    font-weight: 550;
    white-space: nowrap;
  }
  .smark > :global(.icon) {
    color: var(--muted);
  }
  .smark.barrier {
    background: oklch(from var(--run) l c h / 0.1);
    color: var(--run);
  }
  .smark.barrier > :global(.icon) {
    color: currentColor;
  }
  /* Not started under the barrier (Copilot CLI): said, in the warning's ink. */
  .smark.refused {
    background: oklch(from var(--warn-ink) l c h / 0.1);
    color: var(--warn-ink);
  }
  .smark.refused > :global(.icon) {
    color: currentColor;
  }
  /* W8: the line said at the switching on, and the pose's progress under it. */
  .pose {
    display: grid;
    gap: 6px;
    max-width: 64ch;
    margin: 10px 0 0;
    padding: 9px 11px;
    border-radius: 9px;
    background: rgba(var(--fg-rgb), 0.03);
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .pose p {
    display: flex;
    gap: 8px;
    margin: 0;
  }
  .pose p > :global(.icon) {
    flex: none;
    margin-top: 2px;
    color: var(--run);
  }
  .pose progress {
    width: 100%;
    height: 4px;
    accent-color: var(--run);
  }
  .pose-at {
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  /* W3: why the barrier can't hold, the core's words. */
  .owner-fix {
    margin: -2px 0 10px 21px;
  }
  .refusal {
    display: flex;
    gap: 8px;
    max-width: 64ch;
    margin: 0 0 8px;
    color: var(--warn-ink);
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .refusal > :global(.icon) {
    flex: none;
    margin-top: 2px;
  }
  .how {
    color: var(--muted);
    line-height: 1.45;
    text-wrap: pretty;
  }
  .private-accounts {
    display: grid;
    gap: 8px;
    margin-top: 10px;
  }
  .acct-note {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    padding: 9px 11px;
    border-radius: 9px;
    background: rgba(var(--fg-rgb), 0.03);
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .acct-note > :global(.icon) {
    flex: none;
    margin-top: 2px;
    color: var(--muted);
  }
  .acct-note .btn {
    flex: none;
    --control-h: var(--control-h-sm);
    --control-pad: var(--control-pad-sm);
  }
  .grow {
    flex: 1;
    min-width: 200px;
  }
  /* Its buttons under the text. */
  .acct-note .grow {
    flex-basis: calc(100% - 30px);
  }
  /* A plugin per line, its mark, its name and why it is off, its switch (as on Réglages › Plugins). */
  .plugin {
    display: grid;
    grid-template-columns: 26px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
    font-size: 13px;
  }
  .plugin:last-child {
    border-bottom: none;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: rgba(var(--fg-rgb), 0.06);
    color: var(--soft);
    font: 650 11px/1 var(--font);
  }
  .plugin.off .mark,
  .plugin.off b {
    opacity: 0.55;
  }
  .nm b {
    font-weight: 560;
  }
  .why {
    color: var(--muted);
    font-size: 12px;
  }
  .switch:disabled {
    opacity: 0.4;
  }
  @container settings (max-width: 600px) {
    .fence li {
      grid-template-columns: 90px minmax(0, 1fr);
    }
    .fence .how {
      grid-column: 1 / -1;
    }
  }
</style>

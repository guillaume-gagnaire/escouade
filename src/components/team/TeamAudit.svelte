<script lang="ts">
  // Réglages › Équipe › Audit (AU-5, docs/TEAM-AUDIT.md §3.2, §5 and §6.2). Every member sees whether the team's audit is
  // on, who switched it, and what goes out (the closed list, never a text). The device that emits it (the team's machine,
  // else an administrator's when it has none) sets its outputs here, switches it on or off, sees what it did and the
  // projects it does not follow, and copies what `escouade-audit verify` takes; an administrator inscribes the server's
  // audit key. Read again every few seconds while shown.
  import { onMount } from 'svelte';
  import { fDateTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import {
    byFamily,
    given,
    noOutputs,
    outputsProblem,
    serverKeyOf,
    teamAuditMachineApi,
    type MachineView,
    type OutputConfig,
  } from '../../lib/team-audit';
  import { serverManageApi } from '../../lib/team-server-manage';
  import { errorText } from '../../lib/teams.svelte';

  let { teamId, onback }: { teamId: string; onback?: () => void } = $props();

  const EVERY_MS = 3000;
  let v = $state<MachineView | null>(null);
  let failure = $state('');
  let busy = $state(false);
  let copied = $state<'' | 'keys' | 'checkpoints'>('');
  let outputs = $state<OutputConfig>(noOutputs());
  /** The outputs were edited since they were read: a reading does not overwrite them. */
  let edited = $state(false);
  let serverKey = $state('');

  async function load() {
    try {
      const got = await teamAuditMachineApi.get(teamId);
      v = got;
      if (!edited) outputs = { ...noOutputs(), ...got.config.outputs };
      failure = '';
    } catch (e) {
      failure = errorText(e);
    }
  }
  onMount(() => {
    void load();
    const timer = setInterval(() => void load(), EVERY_MS);
    return () => clearInterval(timer);
  });

  const typed = $derived<OutputConfig>({
    file: given(outputs.file),
    stdout: outputs.stdout,
    syslog: given(outputs.syslog),
    syslogCa: given(outputs.syslogCa),
    cef: outputs.cef,
  });
  const problem = $derived(outputsProblem(typed));
  const families = $derived(v ? byFamily(v.kinds) : []);
  const parsedKey = $derived(serverKeyOf(serverKey));

  async function act(f: () => Promise<MachineView>) {
    busy = true;
    failure = '';
    try {
      v = await f();
      edited = false;
      outputs = { ...noOutputs(), ...v.config.outputs };
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
  const setOn = (on: boolean) => act(() => teamAuditMachineApi.set(teamId, { on, outputs: typed, serverKeys: v?.config.serverKeys ?? {} }));
  const inscribe = () =>
    act(async () => {
      const k = parsedKey!;
      const got = await teamAuditMachineApi.serverKey(teamId, k.emitter, k.key);
      serverKey = '';
      return got;
    });
  async function copy(what: 'keys' | 'checkpoints') {
    try {
      const e = await teamAuditMachineApi.exports(teamId);
      await navigator.clipboard.writeText(what === 'keys' ? e.keys : e.checkpoints);
      copied = what;
      setTimeout(() => (copied = ''), 2000);
    } catch (e) {
      failure = errorText(e);
    }
  }
  const edit = () => (edited = true);
  /** The server's key read from the server itself (MT-10): nothing to paste. */
  const inscribeServer = () => act(() => serverManageApi.inscribeServer(teamId));
  let pasting = $state(false);
</script>

<div class="audit" data-testid="team-audit-machine">
  {#if !v && !failure}
    <p class="muted">{t('teamAudit.machine.loading')}</p>
  {:else if v}
    <section aria-label={t('teamAudit.machine.title')}>
      <p class="state" class:on={v.screen.on} data-testid="audit-state">
        {v.screen.on
          ? v.screen.switchedByMachine
            ? t('teamAudit.machine.onMachine')
            : v.screen.switchedBy
              ? t('teamAudit.machine.on', { by: v.screen.switchedBy })
              : t('teamAudit.machine.onAnonymous')
          : t('teamAudit.machine.off')}
      </p>
      <p class="muted small">
        {v.screen.emitter
          ? t('teamAudit.machine.heldHere')
          : v.screen.machine
            ? t('teamAudit.machine.heldByMachine')
            : t('teamAudit.machine.heldByAdmin')}
      </p>
    </section>

    <section aria-label={t('teamAudit.machine.goes')}>
      <h4>{t('teamAudit.machine.goes')}</h4>
      <p class="muted small">{t('teamAudit.machine.goesLead')}</p>
      <dl class="families" data-testid="audit-kinds">
        {#each families as [family, kinds] (family)}
          <dt>{t(`teamAudit.machine.family.${family}`)}</dt>
          <dd>
            {#each kinds as k (k)}<code>{k}</code>{/each}
          </dd>
        {/each}
      </dl>
      <p class="muted small">{t('teamAudit.machine.stations')}</p>
    </section>

    {#if v.screen.emitter}
      <section class="form" aria-label={t('teamAudit.machine.outputs')}>
        <h4>{t('teamAudit.machine.outputs')}</h4>
        <p class="muted small">{t('teamAudit.machine.outputsLead')}</p>
        <label>
          {t('teamAudit.machine.file')}
          <input
            class="field input mono"
            spellcheck="false"
            placeholder={t('teamAudit.machine.filePlaceholder')}
            bind:value={outputs.file}
            oninput={edit}
          />
        </label>
        <label>
          {t('teamAudit.machine.syslog')}
          <input
            class="field input mono"
            spellcheck="false"
            placeholder={t('teamAudit.machine.syslogPlaceholder')}
            bind:value={outputs.syslog}
            oninput={edit}
          />
        </label>
        <label>
          {t('teamAudit.machine.ca')}
          <input
            class="field input mono"
            spellcheck="false"
            placeholder={t('teamAudit.machine.caPlaceholder')}
            bind:value={outputs.syslogCa}
            oninput={edit}
          />
        </label>
        <div class="checks">
          <label class="radio"><input type="checkbox" bind:checked={outputs.cef} onchange={edit} />{t('teamAudit.machine.cef')}</label>
          <label class="radio">
            <input type="checkbox" bind:checked={outputs.stdout} onchange={edit} />{t('teamAudit.machine.stdout')}
          </label>
        </div>
        {#if problem && (edited || v.screen.on)}
          <p class="error small" role="alert" data-testid="audit-problem">{t(`teamAudit.machine.problem.${problem}`)}</p>
        {/if}
        <div class="acts">
          {#if v.screen.on}
            <button class="btn ghost" disabled={busy} onclick={() => setOn(false)}>{t('teamAudit.machine.switchOff')}</button>
            <button class="btn primary" disabled={busy || !!problem || !edited} onclick={() => setOn(true)}>
              {t('teamAudit.machine.save')}
            </button>
          {:else}
            <span class="muted small hint">{t('teamAudit.machine.switchOnHint')}</span>
            <button class="btn primary" disabled={busy || !!problem} onclick={() => setOn(true)}>{t('teamAudit.machine.switchOn')}</button>
          {/if}
        </div>
      </section>

      {#if v.status.emitting}
        <section aria-label={t('teamAudit.machine.state')} data-testid="audit-status">
          <h4>{t('teamAudit.machine.state')}</h4>
          <p>{t('teamAudit.machine.emitting', { events: v.status.events, waiting: v.status.waiting, seq: v.status.seq })}</p>
          {#if v.status.lastPass}<p class="muted small">{t('teamAudit.machine.lastPass', { at: fDateTime(v.status.lastPass) })}</p>{/if}
          {#if v.status.checkpointAt}
            <p class="muted small">{t('teamAudit.machine.checkpoint', { at: fDateTime(v.status.checkpointAt) })}</p>
          {/if}
          {#each v.status.failing as why (why)}
            <p class="error small" role="alert">{t('teamAudit.machine.failing', { why })}</p>
          {/each}
          {#if v.status.error}<p class="error small" role="alert">{v.status.error}</p>{/if}
          {#if v.status.unfollowed.length}
            <p class="warn" data-testid="audit-unfollowed">
              {v.status.unfollowed.length === 1
                ? t('teamAudit.machine.unfollowedOne', { of: v.status.projects })
                : t('teamAudit.machine.unfollowed', { n: v.status.unfollowed.length, of: v.status.projects })}
            </p>
            <p class="muted small">{t('teamAudit.machine.unfollowedNames', { names: v.status.unfollowed.join(', ') })}</p>
          {:else if v.status.projects}
            <p class="muted small">{t('teamAudit.machine.followedAll', { n: v.status.projects })}</p>
          {/if}
        </section>
      {/if}

      <section aria-label={t('teamAudit.machine.verify')}>
        <h4>{t('teamAudit.machine.verify')}</h4>
        <p class="muted small">{t('teamAudit.machine.verifyLead')}</p>
        <code class="cmd">{t('teamAudit.machine.command')}</code>
        <div class="acts left">
          <button class="btn" onclick={() => copy('keys')}>{t('teamAudit.machine.exportKeys')}</button>
          <button class="btn" disabled={!v.screen.heads} onclick={() => copy('checkpoints')}>
            {t('teamAudit.machine.exportCheckpoints')}
          </button>
          {#if copied}<span class="muted small" role="status">{t('teamAudit.machine.copied')}</span>{/if}
        </div>
      </section>
    {/if}

    {#if v.screen.admin || v.screen.emitter}
      <section class="form" aria-label={t('teamAudit.machine.serverKey')}>
        <h4>{t('teamAudit.machine.serverKey')}</h4>
        <p class="muted small">{t('teamAudit.machine.serverKeyLead')}</p>
        <p class="muted small" data-testid="audit-server-keys">
          {v.screen.serverKeys.length
            ? t('teamAudit.machine.serverKeys', { keys: v.screen.serverKeys.join(', ') })
            : t('teamAudit.machine.noServerKey')}
        </p>
        {#if pasting || !v.screen.admin}
          <label>
            {t('teamAudit.machine.serverKeyField')}
            <textarea
              class="field mono"
              rows="2"
              spellcheck="false"
              placeholder={t('teamAudit.machine.serverKeyPlaceholder')}
              bind:value={serverKey}></textarea>
          </label>
          {#if serverKey.trim() && !parsedKey}
            <p class="error small">{t('teamAudit.machine.serverKeyBad')}</p>
          {/if}
          <div class="acts">
            <button class="btn" disabled={busy || !parsedKey} onclick={inscribe}>{t('teamAudit.machine.serverKeyAdd')}</button>
          </div>
        {:else}
          <div class="acts">
            <button class="btn ghost" onclick={() => (pasting = true)}>{t('teamAudit.machine.serverKeyPaste')}</button>
            <button class="btn" disabled={busy} onclick={inscribeServer} data-testid="audit-inscribe-server">
              {t('teamAudit.machine.serverKeyAdd')}
            </button>
          </div>
        {/if}
      </section>
    {/if}
  {/if}
  {#if failure}
    <p class="error small" role="alert">{t('teamAudit.machine.failed', { error: failure })}</p>
  {/if}
  {#if onback}
    <div class="acts left">
      <button class="btn ghost" onclick={onback}>{t('team.common.back')}</button>
    </div>
  {/if}
</div>

<style>
  .audit {
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-size: 13px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h4 {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 560;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  p {
    margin: 0;
    line-height: 1.5;
  }
  .state {
    padding: 8px 10px;
    border-radius: 8px;
    color: var(--soft);
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .state.on {
    color: var(--text);
    font-weight: 560;
    box-shadow:
      inset 3px 0 0 var(--run),
      inset 0 0 0 1px var(--line-2);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
  .error {
    color: var(--del);
  }
  .warn {
    color: var(--text);
    font-weight: 560;
  }
  .families {
    display: grid;
    grid-template-columns: minmax(0, 13em) minmax(0, 1fr);
    gap: 6px 12px;
    margin: 0;
  }
  .families dt {
    color: var(--soft);
    font-size: 12px;
  }
  .families dd {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
  }
  .families code,
  .cmd {
    padding: 1px 6px;
    border-radius: 5px;
    font-size: 11px;
    color: var(--muted);
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .cmd {
    padding: 6px 8px;
    overflow-wrap: anywhere;
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--soft);
    font-size: 12px;
  }
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
  }
  .radio {
    display: inline-flex !important;
    flex-direction: row !important;
    gap: 6px;
    align-items: center;
  }
  .mono {
    font-family: var(--mono);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: flex-end;
  }
  .acts.left {
    justify-content: flex-start;
  }
  .hint {
    margin-right: auto;
  }
  @media (max-width: 560px) {
    .families {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

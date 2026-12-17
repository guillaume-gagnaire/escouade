<script lang="ts">
  // « Installer un serveur » (EX-4, ESC-878, docs/TEAM-MULTI.md § 5 and § 13, design/team-multi `installer`): the kind,
  // Coolify's address, its API token, the project and the domain; Escouade deploys the server there, inscribes this
  // computer in it, follows the deployment and takes the server. The core does it and goes on when this page closes:
  // the page reads its steps (`servers_install_state`), never a secret. Each failure says what happened and the gesture
  // after, with the end of the server's log when there is one. Without Coolify: the two lines of this computer, or the
  // claim code of the server's log, never SSH.
  import { onDestroy } from 'svelte';
  import { t } from '../../lib/i18n';
  import {
    closeInstall,
    forgetCoolifyToken,
    goToServer,
    installServer,
    installState,
    installing,
    loadServers,
    openConnect,
    openServers,
    type InstallAsk,
    type InstallProblem,
    type InstallState,
    type InstallStep,
    type ServerKind,
  } from '../../lib/servers.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import InscribeLines from './InscribeLines.svelte';

  /** How often the steps are read while it goes. */
  const EVERY_MS = 1000;
  const PORTS: Record<ServerKind, number> = { team: 8443, run: 46480 };

  let state_ = $state<InstallState | null>(null);
  let kind = $state<ServerKind>('team');
  let coolify = $state('');
  let token = $state('');
  let project = $state('');
  let domain = $state('');
  let port = $state('');
  let machine = $state('');
  let forget = $state(true);
  let busy = $state(false);
  let error = $state('');
  let opening = $state(false);

  const install = $derived(state_?.install ?? null);
  const running = $derived(!!install?.running);
  const problem = $derived(install?.problem ?? null);
  const done = $derived(install?.server ?? '');
  const machines = $derived(problem?.kind === 'machines' ? problem.machines : []);
  const trimmed = (a: string) => a.trim().replace(/\/+$/, '');
  /** The token kept is for the address typed: none to type again. */
  const kept = $derived(!!state_?.tokenKept && trimmed(coolify) === state_.coolify);

  let gone = false;
  onDestroy(() => {
    gone = true;
    installing.open = false;
  });

  // The form as used last, and the installation that goes when there is one.
  void installState()
    .then((s) => {
      if (gone) return;
      state_ = s;
      coolify = s.coolify;
      project = s.project;
      if (s.install) {
        kind = s.install.kind;
        domain = s.install.domain;
        port = s.install.port ? String(s.install.port) : '';
      }
    })
    .catch((e) => (error = String(e)));

  $effect(() => {
    if (!running) return;
    const timer = setInterval(() => {
      void installState()
        .then((s) => {
          if (gone) return;
          state_ = s;
          if (s.install?.server) void loadServers();
        })
        .catch(() => {});
    }, EVERY_MS);
    return () => clearInterval(timer);
  });

  async function submit() {
    if (busy || running) return;
    busy = true;
    error = '';
    const ask: InstallAsk = {
      kind,
      coolify,
      token: token.trim() || undefined,
      project,
      domain,
      port: !domain.trim() && Number(port) ? Number(port) : undefined,
      machine: machine || undefined,
      forgetToken: forget,
    };
    try {
      state_ = await installServer(ask);
      // In the keychain from now on: never kept by the window.
      token = '';
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function forgetToken() {
    error = '';
    try {
      state_ = await forgetCoolifyToken();
    } catch (e) {
      error = String(e);
    }
  }

  /** The form again: the outcome closed, or the installation no longer followed. */
  async function close() {
    try {
      state_ = await closeInstall();
    } catch (e) {
      error = String(e);
    }
  }

  async function open() {
    if (opening) return;
    opening = true;
    error = '';
    const p = await goToServer(done).catch((e) => ({ kind: 'refused', code: '', message: String(e) }));
    opening = false;
    if (p) error = 'message' in p ? String(p.message) : p.kind;
  }

  const host = (address: string) => address.replace(/^https?:\/\//, '');

  function titleOf(p: InstallProblem): string {
    switch (p.kind) {
      case 'address':
        return t(p.http ? 'servers.install.problem.http.title' : 'servers.install.problem.address.title');
      case 'domain':
        return t('servers.install.problem.domain.title', { domain: p.domain });
      case 'unreachable':
      case 'notCoolify':
        return t(`servers.install.problem.${p.kind}.title`, { host: p.host });
      case 'unreached':
        return t('servers.install.problem.unreached.title', { host: host(p.address) });
      case 'elsewhere':
        return t(p.changed ? 'servers.install.problem.changed.title' : 'servers.install.problem.elsewhere.title', {
          host: host(p.address),
        });
      default:
        return t(`servers.install.problem.${p.kind}.title`);
    }
  }

  function nextOf(p: InstallProblem): string {
    switch (p.kind) {
      case 'address':
        return t(p.http ? 'servers.install.problem.http.next' : 'servers.install.problem.address.next');
      case 'domain':
        return p.resource ? t('servers.install.problem.domain.named', { resource: p.resource }) : t('servers.install.problem.domain.next');
      case 'failed':
        if (p.log) return t('servers.install.problem.failed.next');
        return t(p.logRefused ? 'servers.install.problem.failed.refused' : 'servers.install.problem.failed.noLog');
      case 'unreached':
        return install?.domain ? t('servers.install.problem.unreached.domain') : t('servers.install.problem.unreached.next');
      case 'elsewhere':
        return t(p.changed ? 'servers.install.problem.changed.next' : 'servers.install.problem.elsewhere.next');
      default:
        return t(`servers.install.problem.${p.kind}.next`);
    }
  }

  /** What Coolify, the network or the policy said, beside the words of the screen. */
  function detailOf(p: InstallProblem): string {
    if (p.kind === 'coolify') return p.message ? `${p.status} · ${p.message}` : String(p.status);
    if (p.kind === 'claim') return 'message' in p.problem ? String(p.problem.message) : p.problem.kind;
    if ('message' in p) return p.message;
    if ('detail' in p) return p.detail;
    return '';
  }

  const ICONS = { done: 'check', failed: 'close', waiting: 'clock' } as const;
  const stepText = (s: InstallStep) => t(`servers.install.steps.${s}`);
  const tokenBad = $derived(problem?.kind === 'token' || problem?.kind === 'noToken' || problem?.kind === 'permission');
  const addressBad = $derived(problem?.kind === 'address' || problem?.kind === 'unreachable' || problem?.kind === 'notCoolify');
  const domainBad = $derived(problem?.kind === 'domain' || problem?.kind === 'badDomain');
</script>

{#snippet stepList()}
  {#if install}
    <ol class="steps" data-testid="install-steps" aria-label={t('servers.install.stepsLabel')}>
      {#each install.steps as s (s.step)}
        <li data-step={s.step} data-state={s.state} aria-current={s.state === 'current' ? 'step' : undefined}>
          {#if s.state === 'current'}
            <span class="spin" aria-hidden="true"></span>
          {:else}
            <span class="mark" aria-hidden="true"><Icon name={ICONS[s.state]} size={13} /></span>
          {/if}
          <span>{stepText(s.step)}</span>
          <span class="sr">{t(`servers.install.states.${s.state}`)}</span>
        </li>
      {/each}
    </ol>
  {/if}
{/snippet}

<div class="install" data-testid="install-server">
  {#if done && install}
    <div class="box good" data-testid="install-done" role="status">
      <h3><Icon name="check" size={14} />{t('servers.install.doneTitle')}</h3>
      <p>
        {t(install.kind === 'team' ? 'servers.install.doneTeam' : 'servers.install.doneRun', { host: host(install.address ?? '') })}
      </p>
      <div class="acts">
        {#if install.kind === 'team'}
          <button
            class="btn primary"
            onclick={() => (app.modal = { kind: 'team', step: 'create', server: done })}
            data-testid="install-team-create"
          >
            <Icon name="plus" size={12} />{t('servers.teams.create')}
          </button>
          <button class="btn" onclick={() => openServers('join', done)}>
            <Icon name="key" size={12} />{t('servers.teams.join')}
          </button>
        {:else}
          <button class="btn primary" disabled={opening} onclick={() => void open()} data-testid="install-open">
            {opening ? t('servers.add.claim.opening') : t('servers.add.claim.open')}
          </button>
        {/if}
        <button class="btn ghost" onclick={() => void close().then(() => openServers())} data-testid="install-list">
          {t('servers.install.toList')}
        </button>
      </div>
    </div>
    {@render stepList()}
  {:else if running && install}
    <div class="box" data-testid="install-running" role="status" aria-live="polite">
      <h3>{t(install.kind === 'team' ? 'servers.install.goingTeam' : 'servers.install.goingRun')}</h3>
      {#if install.address}<p class="mono">{host(install.address)}</p>{/if}
      {@render stepList()}
      <p>{t('servers.install.goingNote')}</p>
      <div class="acts">
        <button class="btn" onclick={() => void close()} data-testid="install-leave">{t('servers.install.leave')}</button>
        <span class="hint">{t('servers.install.leaveNote')}</span>
      </div>
    </div>
  {:else}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      {#if problem}
        <div class="errbox" role="alert" data-testid="install-problem" data-kind={problem.kind}>
          <span class="i" aria-hidden="true"><Icon name="warn" size={16} /></span>
          <b>{titleOf(problem)}</b>
          <p>{nextOf(problem)}</p>
          {#if detailOf(problem)}<p class="said">{detailOf(problem)}</p>{/if}
          {#if problem.kind === 'failed' && problem.log}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <pre class="mono" tabindex="0" aria-label={t('servers.install.logLabel')} data-testid="install-log">{problem.log}</pre>
          {/if}
        </div>
        {#if install?.address}{@render stepList()}{/if}
      {/if}

      <div class="row">
        <span class="lb" id="install-kind">{t('servers.install.kind')}</span>
        <div class="segmented" role="group" aria-labelledby="install-kind">
          <button type="button" class:on={kind === 'team'} aria-pressed={kind === 'team'} onclick={() => (kind = 'team')}>
            <Icon name="team" size={13} />{t('servers.add.team')}
          </button>
          <button type="button" class:on={kind === 'run'} aria-pressed={kind === 'run'} onclick={() => (kind = 'run')}>
            <Icon name="remote" size={13} />{t('servers.add.run')}
          </button>
        </div>
      </div>
      <label class="row">
        <span class="lb">{t('servers.install.coolify')}</span>
        <input
          class="field"
          class:bad={addressBad}
          bind:value={coolify}
          placeholder={t('servers.install.coolifyPlaceholder')}
          spellcheck="false"
          autocomplete="off"
          data-testid="install-coolify"
        />
      </label>
      <div class="row">
        <label class="lb" for="install-token">{t('servers.install.token')}</label>
        <div class="with">
          <input
            id="install-token"
            class="field"
            class:bad={tokenBad}
            type="password"
            bind:value={token}
            placeholder={kept ? t('servers.install.tokenKept') : t('servers.install.tokenPlaceholder')}
            spellcheck="false"
            autocomplete="off"
            aria-describedby="install-token-hint"
            data-testid="install-token"
          />
          {#if state_?.tokenKept}
            <button type="button" class="btn" onclick={() => void forgetToken()} data-testid="install-forget-token">
              {t('servers.install.forgetNow')}
            </button>
          {/if}
        </div>
        <p class="sub" id="install-token-hint">{t('servers.install.tokenHint')}</p>
      </div>
      <label class="row">
        <span class="lb">{t('servers.install.project')}</span>
        <input
          class="field"
          bind:value={project}
          placeholder="Escouade"
          spellcheck="false"
          autocomplete="off"
          data-testid="install-project"
        />
      </label>
      {#if machines.length}
        <label class="row">
          <span class="lb">{t('servers.install.machine')}</span>
          <select class="field" bind:value={machine} data-testid="install-machine">
            <option value="">{t('servers.install.machineChoose')}</option>
            {#each machines as m (m.uuid)}
              <option value={m.uuid}>{m.name} · {m.host}</option>
            {/each}
          </select>
        </label>
      {/if}
      <div class="row">
        <label class="lb" for="install-domain">{t('servers.install.domain')}</label>
        <div class="with">
          <input
            id="install-domain"
            class="field"
            class:bad={domainBad}
            bind:value={domain}
            placeholder={t('servers.install.domainPlaceholder', { example: kind === 'team' ? 'team.acme.fr' : 'escouade.acme.fr' })}
            spellcheck="false"
            autocomplete="off"
            aria-describedby="install-domain-hint"
            data-testid="install-domain"
          />
          {#if !domain.trim()}
            <label class="port">
              <span>{t('servers.install.port')}</span>
              <input
                class="field"
                inputmode="numeric"
                maxlength="5"
                bind:value={port}
                placeholder={String(PORTS[kind])}
                autocomplete="off"
                data-testid="install-port"
              />
            </label>
          {/if}
        </div>
        <p class="sub" id="install-domain-hint">
          {t(domain.trim() ? 'servers.install.domainHint' : 'servers.install.noDomainHint')}
        </p>
      </div>

      <div class="lbl">{t('servers.install.planTitle')}</div>
      <ol class="plan">
        {#each ['create', 'inscribe', 'deploy'] as const as p, i (p)}
          <li>
            <span class="n" aria-hidden="true">{i + 1}</span>
            <b>{t(`servers.install.plan.${p}.title`)}</b>
            <span class="s">{t(`servers.install.plan.${p}.text`, { project: project.trim() || 'Escouade' })}</span>
          </li>
        {/each}
      </ol>

      <label class="check">
        <input type="checkbox" bind:checked={forget} data-testid="install-forget" />
        <span>{t('servers.install.forgetAfter')}</span>
      </label>
      <div class="acts end">
        <button type="button" class="btn ghost" onclick={() => (installing.open = false)}>{t('common.cancel')}</button>
        <button type="submit" class="btn primary" disabled={busy} data-testid="install-go">
          {problem ? t('servers.install.retry') : t('servers.install.go')}
        </button>
      </div>
    </form>

    <details class="manual" data-testid="install-manual">
      <summary>{t('servers.install.manualTitle')}</summary>
      <div class="box">
        <p>{t('servers.install.manualText')}</p>
        {#key kind}
          <InscribeLines team={kind === 'team'} after={t('servers.install.manualAfter')} />
        {/key}
        <p>{t('servers.install.manualCode')}</p>
        <div>
          <button class="btn" onclick={() => openConnect()} data-testid="install-manual-add">
            <Icon name="plus" size={12} />{t('servers.connect')}
          </button>
        </div>
      </div>
    </details>
  {/if}

  {#if error}
    <div class="errbox" role="alert" data-testid="install-error">
      <span class="i" aria-hidden="true"><Icon name="warn" size={16} /></span>
      <b>{t('servers.install.failed')}</b>
      <p class="said">{error}</p>
    </div>
  {/if}
</div>

<style>
  .install,
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }
  .row {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 4px 12px;
    align-items: center;
  }
  .lb {
    color: var(--soft);
    font-size: 12.5px;
  }
  .segmented {
    justify-self: start;
  }
  .segmented button {
    display: inline-flex;
    gap: 6px;
    align-items: center;
  }
  .field {
    width: 100%;
    min-width: 0;
    height: var(--control-h);
    padding: 0 10px;
    font-size: 13px;
  }
  .field.bad {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 45%, transparent);
  }
  .with {
    display: flex;
    gap: 8px;
    align-items: center;
    min-width: 0;
  }
  .with > .field {
    flex: 1;
  }
  .with .btn {
    flex: none;
  }
  .port {
    display: flex;
    flex: none;
    gap: 8px;
    align-items: center;
    color: var(--muted);
    font-size: 12px;
  }
  .port .field {
    width: 72px;
  }
  .sub {
    grid-column: 2;
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .lbl {
    margin-top: 6px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }
  .plan,
  .steps {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .plan {
    gap: 10px;
  }
  .plan li {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr);
    gap: 2px 10px;
    align-items: center;
    font-size: 12.5px;
  }
  .plan .n {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--soft);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 11px;
    font-weight: 600;
  }
  .plan b {
    font-weight: 600;
  }
  .plan .s {
    grid-column: 2;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .steps li {
    display: flex;
    gap: 10px;
    align-items: center;
    min-height: 30px;
    color: var(--muted);
    font-size: 13px;
  }
  .steps .mark {
    display: inline-flex;
    flex: none;
    justify-content: center;
    width: 14px;
    color: var(--dim);
  }
  .steps [data-state='done'] {
    color: var(--soft);
  }
  .steps [data-state='done'] .mark {
    color: var(--run);
  }
  .steps [data-state='current'] {
    color: var(--text);
    font-weight: 600;
  }
  .steps [data-state='failed'],
  .steps [data-state='failed'] .mark {
    color: var(--del);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .spin {
    flex: none;
    width: 14px;
    height: 14px;
    border: 1.6px solid var(--line-3);
    border-top-color: var(--brand);
    border-radius: 50%;
    animation: turn 0.8s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .check {
    display: flex;
    gap: 9px;
    align-items: center;
    color: var(--soft);
    font-size: 12.5px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
  .acts.end {
    justify-content: flex-end;
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
  }
  .box {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .box.good {
    background: color-mix(in oklch, var(--run) 6%, var(--raise));
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--run) 40%, transparent);
  }
  .box h3 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 13.5px;
    font-weight: 640;
  }
  .box p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .manual summary {
    color: var(--soft);
    font-size: 12.5px;
    cursor: pointer;
  }
  .manual .box {
    margin-top: 10px;
  }
  .errbox {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr);
    gap: 4px 10px;
    padding: 13px 15px;
    border-radius: 12px;
    background: color-mix(in oklch, var(--del) 9%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 40%, transparent);
  }
  .errbox .i {
    margin-top: 2px;
    color: var(--del);
  }
  .errbox b {
    font-size: 13.5px;
    font-weight: 630;
    overflow-wrap: anywhere;
  }
  .errbox p {
    grid-column: 2;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .errbox p.said {
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .errbox pre {
    grid-column: 2;
    max-height: 180px;
    margin: 6px 0 0;
    padding: 8px 10px;
    overflow: auto;
    border-radius: 8px;
    background: var(--well);
    font-size: 11.5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  @media (max-width: 760px) {
    .row {
      grid-template-columns: minmax(0, 1fr);
    }
    .sub {
      grid-column: 1;
    }
  }
</style>

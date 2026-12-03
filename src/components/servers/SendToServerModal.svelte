<script lang="ts">
  // « Envoyer sur un serveur… » (ESC-8, docs/REMOTE.md, « Envoyer un projet sur un serveur »): a project of this
  // computer and its Kanban sent to a server in one gesture. The server clones the repository with its own keys (or
  // gets a bundle), the Kanban goes by the server's API (`send-to-server.ts`); a refusal of access is settled here,
  // without a terminal (a key generated, its public half to paste, the host accepted, « Réessayer »).
  import { onMount } from 'svelte';
  import { trapFocus } from '../../lib/focus';
  import { t } from '../../lib/i18n';
  import { openUrl } from '../../lib/opener';
  import {
    DEFAULT_PARTS,
    keyPage,
    send,
    ticketsFor,
    type Arrived,
    type Calls,
    type Part,
    type Plan,
    type Probe,
    type Sent,
    type Step,
  } from '../../lib/send-to-server';
  import { callIn, goToSpace, spaceList, spacesState, syncSpaces } from '../../lib/spaces.svelte';
  import type { Scan, SshKey, SshState } from '../../lib/ssh-keys';
  import { app } from '../../lib/state.svelte';
  import { local } from '../../lib/transport';
  import Icon from '../Icon.svelte';

  let { projectId }: { projectId: string } = $props();

  const others = $derived(spaceList().filter((s) => !s.here));
  let serverId = $state('');
  const server = $derived(others.find((s) => s.id === serverId) ?? null);
  const serverName = $derived(server?.name ?? '');
  const cut = (id: string) => {
    const st = spacesState.watched[id]?.conn.state;
    return st !== undefined && st !== 'open';
  };

  let plan = $state<Plan | null>(null);
  let probe = $state<Probe | null>(null);
  let error = $state('');
  let parts = $state<Part[]>([...DEFAULT_PARTS]);
  let move = $state(true);
  let phase = $state<'form' | 'sending' | 'access' | 'done'>('form');
  let step = $state<Step>('clone');
  let sent = $state<Extract<Sent, { kind: 'done' }> | null>(null);
  let access = $state<Extract<Arrived, { outcome: 'noAccess' }> | null>(null);
  let pushing = $state(false);
  let pushed = $state('');
  let boardOnly = $state(false);

  // The access settled here: the server's keys and the host's.
  let keys = $state<SshKey[]>([]);
  let generating = $state(false);
  let copied = $state(false);
  let scan = $state<Scan | null>(null);
  let accepted = $state(false);

  const calls = (): Calls => ({
    here: (cmd, args) => local(cmd, args),
    there: (cmd, args, options) => callIn(serverId, cmd, args, options),
  });

  onMount(async () => {
    await syncSpaces().catch(() => {});
    serverId = others.find((s) => !cut(s.id))?.id ?? others[0]?.id ?? '';
    try {
      plan = await local<Plan>('send_plan', { projectId });
    } catch (e) {
      error = String(e);
    }
  });

  // The server chosen: is the project there already, where would it go.
  $effect(() => {
    const id = serverId;
    const p = plan;
    if (!id || !p) return;
    probe = null;
    boardOnly = false;
    callIn<Probe>(id, 'receive_probe', { origin: p.origin, source: p.projectId, name: p.name })
      .then((r) => {
        if (id === serverId) probe = r;
      })
      .catch((e) => {
        if (id === serverId) error = String(e);
      });
  });

  const count = $derived(plan ? ticketsFor(plan, parts) : 0);
  const ready = $derived(!!plan && !!probe && !!server && !plan.multi && phase === 'form' && (!probe.existing || boardOnly));

  function counted(key: string, n: number, more: Record<string, unknown> = {}): string {
    return t((n > 1 ? `${key}Many` : key) as Parameters<typeof t>[0], { count: n, ...more });
  }

  function toggle(p: Part) {
    parts = parts.includes(p) ? parts.filter((x) => x !== p) : [...parts, p];
  }

  async function pushFirst() {
    if (!plan || pushing) return;
    pushing = true;
    error = '';
    try {
      pushed = await local<string>('send_push', { projectId });
      plan = await local<Plan>('send_plan', { projectId });
    } catch (e) {
      error = String(e);
    } finally {
      pushing = false;
    }
  }

  async function go() {
    if (!plan || !probe || !server) return;
    phase = 'sending';
    error = '';
    try {
      const r = await send(calls(), plan, probe, { parts, move }, { id: server.id, name: server.name }, (s) => (step = s));
      if (r.kind === 'noAccess') {
        access = r.access;
        accepted = false;
        scan = null;
        phase = 'access';
        await readKeys();
        return;
      }
      sent = r;
      phase = 'done';
    } catch (e) {
      error = String(e);
      phase = 'form';
    }
  }

  async function readKeys() {
    try {
      const st = await callIn<SshState>(serverId, 'ssh_state');
      keys = st.keys.filter((k) => k.public);
    } catch (e) {
      error = String(e);
    }
  }

  async function generate() {
    if (generating) return;
    generating = true;
    error = '';
    try {
      const k = await callIn<SshKey>(serverId, 'ssh_key_generate', { name: 'id_ed25519', comment: `escouade@${serverName}` });
      keys = [k, ...keys.filter((x) => x.name !== k.name)];
    } catch (e) {
      error = String(e);
    } finally {
      generating = false;
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // The clipboard refused: the key stays on screen.
    }
  }

  async function readHost() {
    if (!access) return;
    error = '';
    try {
      scan = await callIn<Scan>(serverId, 'ssh_host_scan', { host: access.host, port: access.port });
    } catch (e) {
      error = String(e);
    }
  }

  async function acceptHost() {
    if (!scan) return;
    try {
      await callIn(serverId, 'ssh_host_accept', { id: scan.id });
      accepted = true;
    } catch (e) {
      error = String(e);
    }
  }

  async function open(id?: string) {
    const to = id ?? sent?.project.id ?? probe?.existing?.id;
    app.modal = null;
    const problem = await goToSpace(serverId, to ? { projectId: to } : undefined);
    if (problem) app.toast(problem, 'error');
  }

  const close = () => (app.modal = null);

  // Escape closes it, as the other dialogs; never while it sends, not to cut it halfway.
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && phase !== 'sending') {
      e.stopPropagation();
      close();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="overlay">
  <div
    class="dialog"
    use:trapFocus
    role="dialog"
    aria-modal="true"
    aria-label={t('sendServer.title', { name: plan?.name ?? '' })}
    tabindex="-1"
    data-testid="send-server"
  >
    <header>
      <h2><Icon name="server" size={15} />{t('sendServer.title', { name: plan?.name ?? '' })}</h2>
      <button class="icon-btn" aria-label={t('common.close')} onclick={close}><Icon name="close" size={14} /></button>
    </header>

    {#if !others.length}
      <p class="note">{t('sendServer.noServer')}</p>
    {:else if !plan}
      <p class="note">{error || t('sendServer.loading')}</p>
    {:else if phase === 'done' && sent}
      <section class="done" role="status">
        <h3><Icon name="check" size={14} />{t('sendServer.done.title', { server: serverName })}</h3>
        <p>
          {counted('sendServer.done.made', sent.made)}{#if sent.already}
            · {t('sendServer.done.already', { count: sent.already })}{/if}{#if sent.files}
            · {t('sendServer.done.files', { count: sent.files })}{/if}{#if sent.kept}
            · {t('sendServer.done.kept', { count: sent.kept })}{/if}
        </p>
        {#if sent.failed}<p class="warn">{t('sendServer.done.failed', { count: sent.failed })}</p>{/if}
        {#if sent.moved}<p class="note">{t('sendServer.done.moved', { server: serverName })}</p>{/if}
        <div class="acts">
          <span class="sp"></span>
          <button class="btn" onclick={close}>{t('sendServer.done.stay')}</button>
          <button class="btn primary" onclick={() => void open()}>{t('sendServer.done.open', { server: serverName })}</button>
        </div>
      </section>
    {:else if phase === 'access' && access}
      <section class="access" data-testid="send-access">
        <h3 class="bad"><Icon name="warn" size={14} />{t('sendServer.access.title', { server: serverName })}</h3>
        <p class="err">{access.error}</p>
        {#if access.ssh}
          <p>{t('sendServer.access.ssh', { host: access.host })}</p>
          {#if !keys.length}
            <button class="btn" disabled={generating} onclick={() => void generate()}
              ><Icon name="key" size={13} />{generating ? t('sendServer.access.generating') : t('sendServer.access.generate')}</button
            >
          {:else}
            <div class="key">
              <span class="lab">{t('sendServer.access.publicKey', { server: serverName })}</span>
              <code class="mono" data-testid="send-public-key">{keys[0].public}</code>
              <div class="row">
                <button class="btn small" onclick={() => void copy(keys[0].public)}
                  ><Icon name="copy" size={12} />{copied ? t('sendServer.access.copied') : t('sendServer.access.copy')}</button
                >
                {#if keyPage(access.host)}
                  <button class="btn small ghost" onclick={() => void openUrl(keyPage(access!.host)!)}
                    ><Icon name="link" size={12} />{t('sendServer.access.openPage')}</button
                  >
                {/if}
              </div>
              <p class="note">{t('sendServer.access.where', { host: access.host })}</p>
            </div>
          {/if}
          {#if access.unknownHost}
            <div class="host">
              <p>{t('sendServer.access.unknownHost', { server: serverName, host: access.host })}</p>
              {#if !scan}
                <button class="btn small" onclick={() => void readHost()}>{t('sendServer.access.scan', { host: access.host })}</button>
              {:else}
                <ul>
                  {#each scan.keys as k (k.fingerprint)}
                    <li class="mono">
                      {t('sendServer.access.fingerprint', { fp: `${k.kind} ${k.fingerprint}` })}{#if k.published && scan.publishedBy}
                        · {t('sendServer.access.published', { by: scan.publishedBy })}{/if}
                    </li>
                  {/each}
                </ul>
                {#if accepted}
                  <p class="ok">{t('sendServer.access.accepted')}</p>
                {:else}
                  <button class="btn small" onclick={() => void acceptHost()}>{t('sendServer.access.accept')}</button>
                {/if}
              {/if}
            </div>
          {/if}
        {:else}
          <p>{t('sendServer.access.https', { host: access.host })}</p>
        {/if}
        {#if error}<p class="err" role="alert">{error}</p>{/if}
        <div class="acts">
          <span class="sp"></span>
          <button class="btn" onclick={close}>{t('common.cancel')}</button>
          <button class="btn primary" onclick={() => void go()}><Icon name="refresh" size={12} />{t('sendServer.access.retry')}</button>
        </div>
      </section>
    {:else}
      <div class="body">
        <label class="w-fld">
          <span class="lab">{t('sendServer.server')}</span>
          <select class="field" bind:value={serverId} disabled={phase !== 'form'}>
            {#each others as s (s.id)}
              <option value={s.id}>{cut(s.id) ? t('sendServer.serverCut', { name: s.name }) : `${s.name} · ${s.host}`}</option>
            {/each}
          </select>
        </label>

        {#if probe?.existing}
          <section class="already" data-testid="send-already">
            <h3>{t('sendServer.already.title', { server: serverName })}</h3>
            <p>{t('sendServer.already.lead', { server: serverName, path: probe.existing.path })}</p>
            <div class="row">
              <button class="btn small" onclick={() => void open(probe?.existing?.id)}>{t('sendServer.already.open')}</button>
              <button class="btn small" class:on={boardOnly} aria-pressed={boardOnly} onclick={() => (boardOnly = !boardOnly)}
                >{t('sendServer.already.boardOnly')}</button
              >
            </div>
          </section>
        {/if}

        {#if !probe?.existing}
          <section>
            <h3>{t('sendServer.repo.title')}</h3>
            {#if plan.multi}
              <p class="warn">{t('sendServer.repo.multi')}</p>
            {:else if plan.origin}
              <p>{t('sendServer.repo.clone', { name: serverName, origin: plan.origin, branch: plan.branch })}</p>
            {:else}
              <p>{t('sendServer.repo.bundle', { max: Math.round(plan.bundleMax / 1048576) })}</p>
            {/if}
            {#if plan.origin && (plan.ahead || plan.unpublished)}
              <div class="warn row" data-testid="send-unpushed">
                <span
                  >{plan.unpublished
                    ? t('sendServer.repo.unpublished', { branch: plan.branch })
                    : counted('sendServer.repo.ahead', plan.ahead)}</span
                >
                <button class="btn small" disabled={pushing} onclick={() => void pushFirst()}
                  >{pushing ? t('sendServer.repo.pushing') : t('sendServer.repo.push')}</button
                >
              </div>
            {:else if pushed}
              <p class="ok">{t('sendServer.repo.pushed')}</p>
            {/if}
            {#if plan.dirty}<p class="note">{counted('sendServer.repo.dirty', plan.dirty)}</p>{/if}
          </section>
        {/if}

        {#if !probe?.existing || boardOnly}
          <section>
            <h3>{t('sendServer.board.title')}</h3>
            <p class="note">{t('sendServer.board.lead')}</p>
            <div class="parts" role="group" aria-label={t('sendServer.board.title')}>
              {#each ['todo', 'doing', 'review', 'done'] as const as p (p)}
                <label class="chk">
                  <input type="checkbox" checked={parts.includes(p)} onchange={() => toggle(p)} />
                  {t(`sendServer.board.${p}`)} <span class="n">{plan.counts[p]}</span>
                </label>
              {/each}
            </div>
            {#if parts.includes('doing') && plan.counts.running}<p class="note">
                {counted('sendServer.board.running', plan.counts.running)}
              </p>{/if}
            {#if plan.kept}<p class="note">
                {counted('sendServer.board.files', plan.kept, { max: Math.round(plan.fileMax / 1048576) })}
              </p>{/if}
            {#if plan.shared}<p class="note">{counted('sendServer.board.shared', plan.shared)}</p>{/if}
            {#if plan.team}<p class="note">{counted('sendServer.board.team', plan.team)}</p>{/if}
            {#if plan.sent}<p class="note">{counted('sendServer.board.sent', plan.sent)}</p>{/if}
            <div class="mode" role="radiogroup" aria-label={t('sendServer.board.title')}>
              <label class="chk"
                ><input type="radio" name="send-mode" checked={move} onchange={() => (move = true)} />{t('sendServer.board.move')}</label
              >
              <label class="chk"
                ><input type="radio" name="send-mode" checked={!move} onchange={() => (move = false)} />{t('sendServer.board.copy')}</label
              >
            </div>
            <p class="note">{move ? t('sendServer.board.moveHint', { server: serverName }) : t('sendServer.board.copyHint')}</p>
          </section>
        {/if}

        {#if !probe?.existing}<p class="note">{t('sendServer.follows')}</p>{/if}
        <p class="note" data-testid="send-not-following">{t('sendServer.notFollowing')}</p>

        {#if error}<p class="err" role="alert">{error}</p>{/if}
        <div class="acts">
          {#if phase === 'sending'}
            <span class="wait" role="status"
              ><span class="spin" aria-hidden="true"><Icon name="refresh" size={13} /></span>{t(`sendServer.steps.${step}`, {
                server: serverName,
              })}</span
            >
          {:else if !probe && !error}
            <span class="wait">{t('sendServer.checking')}</span>
          {/if}
          <span class="sp"></span>
          <button class="btn" onclick={close}>{t('common.cancel')}</button>
          <button class="btn primary" disabled={!ready || (probe?.existing && !count)} onclick={() => void go()} data-testid="send-go"
            >{probe?.existing ? t('sendServer.goBoard', { server: serverName }) : t('sendServer.go', { server: serverName })}</button
          >
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
  }
  .dialog {
    width: min(580px, 100%);
    max-height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    overflow: hidden;
    border-radius: 14px;
    background: var(--panel);
    box-shadow:
      inset 0 0 0 1px var(--line-2),
      0 24px 64px -12px rgba(0, 0, 0, calc(0.75 * var(--shade)));
  }
  .dialog:focus {
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 15px;
    font-weight: 640;
    color: var(--text);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 620;
    color: var(--text);
  }
  .body,
  .done,
  .access {
    display: grid;
    gap: 14px;
    align-content: start;
    min-width: 0;
    max-height: calc(100vh - 120px);
    padding: 16px 20px 18px;
    overflow: auto;
  }
  .dialog > .note {
    padding: 18px 20px;
  }
  section {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  p {
    margin: 0;
    font-size: 12.5px;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .note {
    font-size: 12px;
    color: var(--muted);
  }
  .warn {
    color: var(--warn, var(--amber));
    font-size: 12.5px;
  }
  .err,
  .bad {
    color: var(--del);
  }
  .ok {
    color: var(--run);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .row > span {
    flex: 1;
    min-width: 0;
  }
  .already {
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .btn.on {
    box-shadow: inset 0 0 0 1px var(--primary);
    color: var(--text);
  }
  .parts,
  .mode {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
  }
  .chk {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--soft);
  }
  .chk .n {
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .key {
    display: grid;
    gap: 6px;
  }
  .key code {
    display: block;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--raise);
    font-size: 11.5px;
    overflow-wrap: anywhere;
    user-select: all;
  }
  .lab {
    font-size: 11.5px;
    color: var(--muted);
  }
  .host ul {
    margin: 4px 0;
    padding-left: 16px;
    font-size: 11.5px;
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .sp {
    flex: 1;
  }
  .wait {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .spin {
    display: inline-grid;
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
</style>

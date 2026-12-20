<script lang="ts">
  // « Ajouter un serveur » (EX-1, ESC-873, docs/TEAM-MULTI.md § 4, design/team-multi `ajouter`, `reconnu`, `erreur`):
  // one field, the address; the kind recognized by the core in the order of § 4.2, never asked. A team link opens
  // « Rejoindre » on it; a new team server is claimed (MT-2, ClaimServer), one taken goes on to its two ways (MT-7):
  // « Rejoindre avec un code » in place, and « Créer une équipe », with no token; a new execution server is claimed
  // without a console (EX-2, ClaimServer), one taken already paired by its
  // owner's code, then opened over https (EX-3). Each failure says what happened and the gesture after (§ 4.4),
  // with « Ce qu'Escouade a essayé ».
  import { onDestroy, tick } from 'svelte';
  import { t } from '../../lib/i18n';
  import {
    adding,
    openServers,
    proveAgain,
    recognize,
    type AddProblem,
    type Recognition,
    type Recognized,
    type Tried,
  } from '../../lib/servers.svelte';
  import { readJoin } from '../../lib/team-servers';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import ClaimServer from './ClaimServer.svelte';
  import JoinWithCode from './JoinWithCode.svelte';

  // The address it opens on (a server to pair again), else empty.
  let typed = $state(adding.address);
  let busy = $state(false);
  let result = $state<Recognition | null>(null);
  let field = $state<HTMLInputElement>();

  onDestroy(() => {
    adding.open = false;
    adding.address = '';
  });

  $effect(() => {
    void tick().then(() => field?.focus());
  });

  const found = $derived(result?.outcome === 'recognized' ? (result as Recognized) : null);
  const failed = $derived(result?.outcome === 'problem' ? result : null);

  async function submit() {
    if (busy) return;
    if (!typed.trim()) {
      result = { outcome: 'problem', problem: { kind: 'empty' }, tried: [] };
      return;
    }
    busy = true;
    result = null;
    try {
      const r = await recognize(typed);
      if (r.outcome === 'link') {
        // « Rejoindre », prefilled: nothing was sent, the user's gesture is next. A team code's link (MT-6) has its own page.
        if (['code', 'oldLink'].includes(readJoin(r.link).kind)) {
          openServers('join', '', { code: r.link });
          return;
        }
        app.modal = { kind: 'team', step: 'join', link: r.link };
        return;
      }
      result = r;
    } catch (e) {
      result = { outcome: 'problem', problem: { kind: 'unreachable', host: typed.trim(), detail: String(e) }, tried: [] };
    } finally {
      busy = false;
    }
  }

  // The file of the fingerprints was lost (ESC-909): this server proved again, then recognized as any other.
  let pasted = $state('');
  async function prove(host: string) {
    if (busy) return;
    busy = true;
    try {
      await proveAgain(`https://${host}`, pasted.trim() || undefined);
      pasted = '';
    } catch (e) {
      app.toast(String(e), 'error');
      return;
    } finally {
      busy = false;
    }
    await submit();
  }

  async function edit() {
    result = null;
    await tick();
    field?.focus();
    field?.select();
  }

  /** The line under the kind's name: its host, its certificate, its protocol, whether it waits for an owner. */
  function lineOf(r: Recognized): string {
    const parts = [r.host, t(`servers.add.certificate.${r.certificate}`)];
    if (r.protocol !== undefined)
      parts.push(r.kind === 'team' ? t('servers.add.protocolTeam', { n: r.protocol }) : t('servers.add.protocolRun', { n: r.protocol }));
    if (r.by !== 'wellKnown') parts.push(t('servers.add.teamBefore'));
    if (r.claimable) parts.push(t(r.setup ? 'servers.add.waitsSetup' : 'servers.add.unclaimed'));
    return parts.join(' · ');
  }

  function titleOf(p: AddProblem): string {
    const host = 'host' in p ? p.host : '';
    switch (p.kind) {
      case 'version':
        return t(p.update === 'client' ? 'servers.add.problem.versionClient.title' : 'servers.add.problem.versionServer.title', { host });
      case 'teamBefore':
        return t('servers.add.problem.teamBefore.title', { protocol: p.protocol });
      case 'kindChanged':
        return p.message;
      default:
        return t(`servers.add.problem.${p.kind}.title`, { host });
    }
  }

  function nextOf(p: AddProblem): string {
    if (p.kind === 'version')
      return t(p.update === 'client' ? 'servers.add.problem.versionClient.next' : 'servers.add.problem.versionServer.next');
    return t(`servers.add.problem.${p.kind}.next`);
  }

  /** What the policy or the proxy said, beside the words of § 4.4. */
  function detailOf(p: AddProblem): string {
    if (p.kind === 'policy') return p.message;
    if (p.kind === 'proxy') return p.reason;
    if (p.kind === 'redirect' && p.to) return t('servers.add.problem.redirect.to', { to: p.to });
    return '';
  }

  /** Whether trying again may change something: the network, not the address. */
  const retriable = (p: AddProblem) => ['unreachable', 'proxy', 'noName'].includes(p.kind);
  /** Whether the request left at all: what is refused before says nothing of what was sent. */
  const reached = (tried: Tried[]) => tried.length > 0;

  function stepText(s: Tried): string {
    switch (s.step) {
      case 'reach':
        return t(s.ok ? 'servers.add.steps.reachOk' : 'servers.add.steps.reachNo');
      case 'certificate':
        if (!s.ok) return t('servers.add.steps.certificateNo');
        return t(
          s.detail === 'own'
            ? 'servers.add.steps.certificateOwn'
            : s.detail === 'pinned'
              ? 'servers.add.steps.certificatePinned'
              : 'servers.add.steps.certificateOk',
        );
      case 'wellKnown':
        return t(s.ok ? 'servers.add.steps.wellKnownOk' : 'servers.add.steps.wellKnownNo');
      case 'teamBefore':
        return t('servers.add.steps.teamBefore');
      case 'page':
        return t('servers.add.steps.page');
      case 'hello':
        return t(s.ok ? 'servers.add.steps.hello' : 'servers.add.steps.none');
    }
  }

  /** The detail on the right: the time, the status, the kind said; never the kind of certificate (in the text). */
  const stepDetail = (s: Tried) => (s.step === 'certificate' || s.step === 'teamBefore' ? '' : (s.detail ?? ''));

  function create() {
    openServers('create', found?.host);
  }
</script>

<div class="add" data-testid="add-server">
  <div class="addr">
    <input
      bind:this={field}
      class="field mono"
      class:bad={!!failed}
      bind:value={typed}
      readonly={!!found}
      aria-label={t('servers.add.label')}
      placeholder={t('servers.add.placeholder')}
      spellcheck="false"
      autocomplete="off"
      data-testid="add-server-address"
      onkeydown={(e) => e.key === 'Enter' && !found && void submit()}
    />
    {#if found}
      <button class="btn" onclick={() => void edit()}>{t('servers.add.edit')}</button>
    {:else}
      <button class="btn primary" disabled={busy} onclick={() => void submit()} data-testid="add-server-submit">
        {t('servers.add.submit')}
      </button>
    {/if}
  </div>

  {#if !found && !failed}
    <p class="forms">{t('servers.add.forms')}</p>
  {/if}

  {#if busy}
    <div class="probe" role="status" aria-live="polite">
      <div><span class="spin" aria-hidden="true"></span><span class="wait">{t('servers.add.probing')}</span></div>
    </div>
  {/if}

  {#if found}
    <div class="kind" data-testid="add-server-kind" data-kind={found.kind}>
      <span class="ic" aria-hidden="true"><Icon name={found.kind === 'team' ? 'team' : 'remote'} size={18} /></span>
      <b>{found.kind === 'team' ? t('servers.add.team') : t('servers.add.run')}</b>
      <span class="s">{lineOf(found)}</span>
      <span class="r"><span class="pill ok"><Icon name="check" size={11} />{t('servers.add.recognized')}</span></span>
    </div>
    {#if found.needsProof}
      <p class="note"><Icon name="lock" size={12} /><span>{found.needsProof}</span></p>
    {/if}
    {#if found.kind === 'team' && !found.claimable}
      <div class="ways">
        <div class="way">
          <h3>{t('servers.add.joinTitle')}</h3>
          <p>{t('servers.add.joinText')}</p>
          <JoinWithCode server={found.host} />
        </div>
        <div class="way">
          <h3>{t('servers.add.createTitle')}</h3>
          <p>{t('servers.add.createText')}</p>
          <div><button class="btn" onclick={create} data-testid="add-server-create">{t('servers.add.createGo')}</button></div>
        </div>
      </div>
      <p class="note">
        <Icon name="info" size={12} /><button
          class="lnk"
          onclick={() => (app.modal = { kind: 'team', step: 'recover', server: found?.host })}
        >
          {t('servers.add.recover')}
        </button>
      </p>
    {:else}
      {#key found.url}
        <ClaimServer {found} />
      {/key}
    {/if}
  {:else if failed}
    <div class="errbox" role="alert" data-testid="add-server-problem" data-kind={failed.problem.kind}>
      <span class="i" aria-hidden="true"><Icon name="warn" size={16} /></span>
      <b>{titleOf(failed.problem)}</b>
      <p>
        {nextOf(failed.problem)}
        {#if reached(failed.tried)}{t('servers.add.nothingSent')}{/if}
      </p>
      {#if detailOf(failed.problem)}<p class="said">{detailOf(failed.problem)}</p>{/if}
      {#if failed.problem.kind === 'pinsLost'}
        {@const p = failed.problem}
        <form class="again" onsubmit={(e) => (e.preventDefault(), void prove(p.host))} data-testid="add-server-prove">
          <p class="said">{t(p.own ? 'servers.add.problem.pinsLost.own' : 'servers.add.problem.pinsLost.public')}</p>
          {#if p.own}
            <input
              class="field mono"
              bind:value={pasted}
              autocomplete="off"
              spellcheck="false"
              aria-label={t('servers.add.problem.pinsLost.paste')}
              placeholder={t('servers.add.problem.pinsLost.paste')}
            />
          {/if}
          <button class="btn sm" disabled={busy || (p.own && !pasted.trim())}>
            {t(p.own ? 'servers.add.problem.pinsLost.prove' : 'servers.add.problem.pinsLost.confirm')}
          </button>
        </form>
      {/if}
      <div class="acts">
        <button class="btn sm" onclick={() => void edit()}>{t('servers.add.editAddress')}</button>
        {#if retriable(failed.problem)}
          <button class="btn sm ghost" onclick={() => void submit()}><Icon name="refresh" size={12} />{t('servers.add.retry')}</button>
        {/if}
      </div>
    </div>
    {#if failed.tried.length}
      <div class="lbl">{t('servers.add.tried')}</div>
      <div class="probe" data-testid="add-server-tried">
        {#each failed.tried as s, i (i)}
          <div>
            <span class={s.ok ? 'ok' : 'no'} aria-hidden="true"><Icon name={s.ok ? 'check' : 'close'} size={13} /></span>
            <span>{stepText(s)}</span>
            {#if stepDetail(s)}<span class="d">{stepDetail(s)}</span>{/if}
          </div>
        {/each}
      </div>
    {/if}
  {:else if !busy}
    <div class="lbl">{t('servers.add.knows')}</div>
    <div class="kinds">
      <div><Icon name="team" size={13} /><span>{t('servers.add.team')}</span><span class="t">{t('servers.add.teamWhat')}</span></div>
      <div><Icon name="remote" size={13} /><span>{t('servers.add.run')}</span><span class="t">{t('servers.add.runWhat')}</span></div>
    </div>
    <p class="note"><Icon name="info" size={12} /><span>{t('servers.add.nothingSecret')}</span></p>
  {/if}
</div>

<style>
  .add {
    display: grid;
    gap: 0;
  }
  .addr {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .addr .field {
    flex: 1;
    min-width: 0;
    /* the field on the buttons' scale, beside them */
    height: var(--control-h);
    padding: 0 12px;
    font-size: 14px;
  }
  .addr .field.bad {
    box-shadow: inset 0 0 0 1px var(--del-line, color-mix(in oklch, var(--del) 45%, transparent));
  }
  .forms {
    margin: 6px 0 0;
    color: var(--dim);
    font-size: 12px;
  }
  .probe {
    display: grid;
    gap: 6px;
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12.5px;
  }
  .probe div {
    display: flex;
    gap: 9px;
    align-items: center;
    min-width: 0;
    color: var(--soft);
  }
  .probe .ok {
    display: inline-flex;
    color: var(--run);
  }
  .probe .no {
    display: inline-flex;
    color: var(--del);
  }
  .probe .wait {
    color: var(--muted);
  }
  .probe .d {
    margin-left: auto;
    color: var(--dim);
    font-size: 11.5px;
    white-space: nowrap;
  }
  .spin {
    flex: none;
    width: 13px;
    height: 13px;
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
  .lbl {
    margin-top: 16px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }
  .errbox .again {
    grid-column: 2;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .errbox .again .said {
    flex-basis: 100%;
  }
  .errbox .again .field {
    flex: 1;
    min-width: 220px;
  }
  .kinds {
    display: grid;
    margin-top: 2px;
  }
  .kinds div {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    height: 34px;
    border-top: 1px solid var(--line);
    color: var(--soft);
    font-size: 12.5px;
  }
  .kinds div:first-child {
    border-top: 0;
  }
  .kinds .t {
    color: var(--muted);
    font-size: 12px;
  }
  .note {
    display: flex;
    gap: 7px;
    align-items: baseline;
    margin: 12px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  .lnk {
    padding: 0;
    border: 0;
    background: none;
    color: var(--soft);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .lnk:hover {
    color: var(--text);
    text-decoration: underline;
  }
  .kind {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto;
    gap: 2px 14px;
    align-items: center;
    margin-top: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .kind .ic {
    display: grid;
    grid-row: span 2;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 11px;
    color: var(--brand);
    background: color-mix(in oklch, var(--brand) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--brand) 30%, transparent);
  }
  .kind b {
    font-size: 15px;
    font-weight: 650;
  }
  .kind .s {
    grid-column: 2;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: 12.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind .r {
    grid-row: 1 / span 2;
    grid-column: 3;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }
  .pill.ok {
    color: var(--run);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--run) 40%, transparent);
  }
  .ways {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 10px;
    margin-top: 10px;
  }
  .way {
    display: grid;
    gap: 9px;
    align-content: start;
    min-width: 0;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .way h3 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 13.5px;
    font-weight: 640;
  }
  .way p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .errbox {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr);
    gap: 4px 10px;
    margin-top: 10px;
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
  }
  .errbox p.said {
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .errbox .acts {
    display: flex;
    grid-column: 2;
    gap: 8px;
    margin-top: 6px;
  }
  @media (max-width: 760px) {
    .ways {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

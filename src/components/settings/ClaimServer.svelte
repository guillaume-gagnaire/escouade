<script lang="ts">
  // The claim of a new execution server from « Ajouter un serveur » (EX-2, ESC-874, docs/TEAM-MULTI.md § 5,
  // design/team-multi `execution` and `code-prise`): no console. A server installed with this computer's key
  // (ESCOUADE_OWNER) waits for it: « Prendre le serveur ». One without an owner is taken by the line of its log (its
  // claim code and its certificate's short fingerprint, compared by the core before the code leaves), or this computer
  // is inscribed in its configuration by two lines (ESCOUADE_OWNER, ESCOUADE_CLAIM_KEY). The secrets never show: the
  // claim key is masked, copied whole. A server taken already is paired by the code its owner made (EX-3). Either way
  // this computer's device there is one of its key, proven at each connection over https: « Ouvrir l'espace ».
  // A new team server (MT-2, ESC-861) is taken the same ways (`claimTeamServer`), this computer then its owner, in no
  // team yet: no space to open; then its two ways (MT-7), « Créer une équipe » and « Rejoindre avec un code ».
  import { t } from '../../lib/i18n';
  import {
    claimLines,
    claimServer,
    claimTeamServer,
    goToServer,
    loadServers,
    openServers,
    pairServer,
    servers,
    type ClaimLines,
    type Outcome,
    type Recognized,
  } from '../../lib/servers.svelte';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';

  let { found }: { found: Recognized } = $props();

  // A team server (MT-2, ESC-861) is taken the same ways, this computer then its owner: no space to open.
  const team = $derived(found.kind === 'team');
  const program = $derived(team ? 'escouade-team-server' : 'escouade-server');
  const IMAGE = $derived(`ghcr.io/guillaume-gagnaire/escouade/${program}`);

  let name = $state('');
  let device = $state(servers.view?.thisDevice ?? '');
  let line = $state('');
  let pasted = $state('');
  let askPaste = $state(false);
  let busy = $state(false);
  let error = $state('');
  let done = $state<{ id: string; fingerprint?: string; paired?: boolean; team?: boolean } | null>(null);
  let pairCode = $state('');
  let opening = $state(false);
  let lines = $state<ClaimLines | null>(null);
  let copied = $state('');

  const mine = $derived(found.claimable === true && !!found.owner && found.ownerMine === true);
  const other = $derived(found.claimable === true && !!found.owner && found.ownerMine !== true);
  const unowned = $derived(found.claimable === true && !found.owner);
  const ownLine = $derived(lines ? `ESCOUADE_OWNER=${lines.owner}` : '');
  const keyLine = $derived(lines ? `ESCOUADE_CLAIM_KEY=${lines.claimKey}` : '');
  const keyShown = 'ESCOUADE_CLAIM_KEY=••••••••••••••••';

  $effect(() => {
    if ((other || unowned) && !lines)
      void claimLines()
        .then((l) => (lines = l))
        .catch(() => {});
  });

  async function settle(r: Outcome<string>, paired: boolean) {
    if (r.outcome === 'ok') {
      const id = r.value;
      done = { id, paired };
      void loadServers().then(() => {
        const s = servers.view?.servers.find((k) => k.id === id);
        if (done && s?.https?.fingerprint) done = { ...done, fingerprint: s.https.fingerprint };
      });
    } else {
      const p = r.problem as { kind: string; code?: string; message?: string };
      error = p.message ?? p.kind;
      // Its own certificate, nothing to prove it: its fingerprint pasted (the log's, or the one shown with the code).
      if (['claim-proof', 'claim-mac', 'pair-proof', 'pair-fingerprint'].includes(p.code ?? '')) askPaste = true;
    }
  }

  async function take(code?: string) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      if (team) {
        const r = await claimTeamServer({ url: found.url, code, pasted: askPaste ? pasted : undefined });
        if (r.outcome === 'ok') done = { id: r.value.server, fingerprint: r.value.fingerprint ?? undefined, team: true };
        else await settle({ outcome: 'problem', problem: r.problem }, false);
        return;
      }
      const r = await claimServer({
        url: found.url,
        name: name.trim() || found.host,
        device: device.trim(),
        code,
        pasted: askPaste ? pasted : undefined,
      });
      await settle(r, false);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function pair() {
    if (busy || !pairCode.trim()) return;
    busy = true;
    error = '';
    try {
      const r = await pairServer({
        url: found.url,
        code: pairCode.trim(),
        name: name.trim() || found.host,
        device: device.trim(),
        pasted: pasted.trim() || undefined,
      });
      await settle(r, true);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function open() {
    if (!done || opening) return;
    opening = true;
    error = '';
    const p = await goToServer(done.id).catch((e) => ({ kind: 'refused', code: '', message: String(e) }));
    opening = false;
    if (p) error = 'message' in p ? String(p.message) : p.kind;
  }

  async function copy(text: string, which: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = which;
      setTimeout(() => (copied = copied === which ? '' : copied), 1500);
    } catch {
      /* the clipboard refused: the line stays to select */
    }
  }

  const examples = $derived(
    lines
      ? [
          { label: 'Coolify', text: `${ownLine}\n${keyShown}` },
          {
            label: 'Docker',
            text: `docker run -d --name ${program} -e ESCOUADE_OWNER=${lines.owner} -e ESCOUADE_CLAIM_KEY=… -v escouade:/data ${IMAGE}`,
          },
          {
            label: 'Compose',
            text: `services:\n  ${program}:\n    image: ${IMAGE}\n    environment:\n      ESCOUADE_OWNER: ${lines.owner}\n      ESCOUADE_CLAIM_KEY: …`,
          },
          {
            label: 'systemd',
            text: `[Service]\nEnvironment=ESCOUADE_OWNER=${lines.owner}\nEnvironment=ESCOUADE_CLAIM_KEY=…\nExecStart=/usr/local/bin/${team ? `${program} serve --data /var/lib/${program}` : `${program} --listen 0.0.0.0`}`,
          },
        ]
      : [],
  );
</script>

{#snippet inscribe(title: string, text: string)}
  <div class="way" data-testid="claim-inscribe">
    <h3>{title}</h3>
    <p>{text}</p>
    {#if lines}
      <div class="line mono">
        <span data-testid="claim-owner-line">{ownLine}</span>
        <button class="btn sm" onclick={() => void copy(ownLine, 'owner')}>
          <Icon name="copy" size={12} />{copied === 'owner' ? t('servers.add.claim.copied') : t('servers.add.claim.copy')}
        </button>
      </div>
      <div class="line mono">
        <span data-testid="claim-key-line">{keyShown}</span>
        <button class="btn sm" onclick={() => void copy(keyLine, 'key')}>
          <Icon name="copy" size={12} />{copied === 'key' ? t('servers.add.claim.copied') : t('servers.add.claim.copy')}
        </button>
      </div>
      <p>{t('servers.add.claim.inscribeAfter')}</p>
      <details class="examples">
        <summary>{t('servers.add.claim.examples')}</summary>
        {#each examples as e (e.label)}
          <div class="ex">
            <b>{e.label}</b>
            <pre class="mono">{e.text}</pre>
          </div>
        {/each}
      </details>
    {/if}
  </div>
{/snippet}

{#if done}
  <div class="way done" data-testid="claim-done" data-kind={done.team ? 'team' : 'run'} role="status">
    <h3><Icon name="check" size={14} />{t(done.paired ? 'servers.add.claim.pairedTitle' : 'servers.add.claim.doneTitle')}</h3>
    <p>
      {t(done.paired ? 'servers.add.claim.pairedText' : done.team ? 'servers.add.claim.teamDoneText' : 'servers.add.claim.doneText', {
        pinned: done.fingerprint ? t('servers.add.claim.donePinned', { fingerprint: done.fingerprint }) : '',
      })}
    </p>
    {#if done.team}
      <!-- Then its two ways (MT-7): a first team, or a team's code. -->
      <div class="acts">
        <button
          class="btn primary"
          onclick={() => (app.modal = { kind: 'team', step: 'create', server: found.host })}
          data-testid="claim-team-create"
        >
          <Icon name="plus" size={12} />{t('servers.teams.create')}
        </button>
        <button class="btn" onclick={() => openServers('join', found.host)} data-testid="claim-team-join">
          <Icon name="key" size={12} />{t('servers.teams.join')}
        </button>
      </div>
    {:else}
      <div class="acts">
        <button class="btn primary" disabled={opening} onclick={() => void open()} data-testid="claim-open">
          {opening ? t('servers.add.claim.opening') : t('servers.add.claim.open')}
        </button>
      </div>
    {/if}
  </div>
{:else if mine}
  <div class="way waits" data-testid="claim-waits">
    <h3><Icon name="key" size={14} />{t('servers.add.claim.waitsTitle')}</h3>
    <p>{t(team ? 'servers.add.claim.teamWaitsText' : 'servers.add.claim.waitsText')}</p>
    {#if !team}
      <label class="row">
        <span>{t('servers.add.claim.spaceName')}</span><input class="field" bind:value={name} placeholder={found.host} />
      </label>
      <label class="row"><span>{t('servers.add.claim.device')}</span><input class="field" bind:value={device} /></label>
    {/if}
    {#if askPaste}
      <p class="sub">{t('servers.add.claim.pasteText')}</p>
      <label class="row"><span>{t('servers.add.claim.pasteLabel')}</span><input class="field mono" bind:value={pasted} /></label>
    {/if}
    <div class="acts">
      <button class="btn primary" disabled={busy} onclick={() => void take()} data-testid="claim-go">
        {busy ? t('servers.add.claim.going') : t('servers.add.claim.go')}
      </button>
      <span class="hint">{t('servers.add.claim.noCode')}</span>
    </div>
  </div>
{:else if other}
  {@render inscribe(t('servers.add.claim.otherTitle'), t('servers.add.claim.otherText'))}
{:else if unowned}
  <div class="ways">
    <div class="way" data-testid="claim-code">
      <h3>{t('servers.add.claim.codeTitle')}</h3>
      <p>{t('servers.add.claim.codeText')}</p>
      <input
        class="field mono"
        aria-label={t('servers.add.claim.codeLabel')}
        placeholder={t('servers.add.claim.codePlaceholder')}
        bind:value={line}
      />
      {#if found.certificate === 'own'}
        <p class="sub"><Icon name="lock" size={11} /> {t('servers.add.claim.codeChecked', { host: found.host })}</p>
      {/if}
      <div>
        <button class="btn primary" disabled={busy || !line.trim()} onclick={() => void take(line)} data-testid="claim-code-go">
          {busy ? t('servers.add.claim.going') : t('servers.add.claim.go')}
        </button>
      </div>
    </div>
    {@render inscribe(t('servers.add.claim.inscribeTitle'), t('servers.add.claim.inscribeText'))}
  </div>
{:else}
  <div class="way next" data-testid="add-server-run-next">
    <h3><Icon name="key" size={14} />{t('servers.add.claim.takenTitle')}</h3>
    <p>{t('servers.add.claim.takenText')}</p>
    <label class="row">
      <span>{t('servers.add.claim.pairLabel')}</span>
      <input class="field mono" bind:value={pairCode} placeholder={t('servers.add.claim.pairPlaceholder')} data-testid="pair-code" />
    </label>
    <label class="row">
      <span>{t('servers.add.claim.spaceName')}</span><input class="field" bind:value={name} placeholder={found.host} />
    </label>
    <label class="row"><span>{t('servers.add.claim.device')}</span><input class="field" bind:value={device} /></label>
    {#if found.certificate === 'own'}
      <label class="row">
        <span>{t('servers.add.claim.pairFingerprint')}</span>
        <input
          class="field mono"
          bind:value={pasted}
          placeholder={t('servers.add.claim.pairFingerprintPlaceholder')}
          data-testid="pair-fingerprint"
        />
      </label>
      <p class="sub"><Icon name="lock" size={11} /> {t('servers.add.claim.pairPasteText', { host: found.host })}</p>
    {/if}
    <div class="acts">
      <button class="btn primary" disabled={busy || !pairCode.trim()} onclick={() => void pair()} data-testid="pair-go">
        {busy ? t('servers.add.claim.pairing') : t('servers.add.claim.pair')}
      </button>
    </div>
  </div>
{/if}

{#if error}
  <div class="errbox" role="alert" data-testid="claim-problem">
    <span class="i" aria-hidden="true"><Icon name="warn" size={16} /></span>
    <b>{t('servers.add.claim.failed')}</b>
    <p>{error}</p>
  </div>
{/if}

<style>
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
    margin-top: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .ways .way {
    margin-top: 0;
  }
  .way.waits,
  .way.done {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--run) 40%, transparent);
    background: color-mix(in oklch, var(--run) 6%, var(--raise));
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
  .way p.sub {
    color: var(--soft);
  }
  .row {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 10px;
    align-items: center;
    color: var(--soft);
    font-size: 12.5px;
  }
  .field {
    min-width: 0;
    height: var(--control-h);
    padding: 0 10px;
    font-size: 13px;
  }
  .acts {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
  }
  .line {
    display: flex;
    gap: 8px;
    align-items: center;
    min-width: 0;
    padding: 6px 6px 6px 10px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12px;
  }
  .line span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .examples summary {
    color: var(--soft);
    font-size: 12px;
    cursor: pointer;
  }
  .ex {
    display: grid;
    gap: 4px;
    margin-top: 8px;
    font-size: 12px;
  }
  .ex pre {
    margin: 0;
    padding: 8px 10px;
    overflow-x: auto;
    border-radius: 8px;
    background: var(--well);
    font-size: 11.5px;
    white-space: pre;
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
  }
  .errbox p {
    grid-column: 2;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  @media (max-width: 760px) {
    .ways {
      grid-template-columns: minmax(0, 1fr);
    }
    .row {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

<script lang="ts">
  // Réglages de l'espace › Réseau privé (RP-5, ESC-601, docs/PRIVATE-NETWORK.md § 4.5, § 4.7, § 4.8, R8, R11, R12): the
  // connectors of the server the window is on — their channel, last connection, version (« à mettre à jour », « trop
  // ancien ») and ceiling —, « Ajouter un connecteur » (a name, then the code of 8 letters, the entry's address, the command
  // to copy and the 10 minutes counted down), « Retirer » with its confirmation, the trace of those removed, and the gate's
  // journal (its 1 000 last connections, allowed or refused, filtered), with the limit said plainly: a rule, not a wall,
  // and nothing bounds the way out to the Internet. Read from the server, through the window's own connection; the code is
  // shown on screen alone, never kept nor written anywhere. A policy `servers.privateNetwork` at false: it says why, and
  // nothing else.
  import { connection } from '../../lib/connection.svelte';
  import { fDateTime } from '../../lib/format';
  import { locale, t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import { tip } from '../../lib/tip';
  import { app } from '../../lib/state.svelte';
  import {
    channelLine,
    countdown,
    extraHostsYaml,
    fBytes,
    filterJournal,
    hostPort,
    pairCommand,
    pairedSince,
    readCeiling,
    versionNote,
    type ConnectorView,
    type JournalEntry,
    type JournalFilter,
    type NetworkStatus,
    type PairCode,
  } from '../../lib/private-network';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';

  const server = $derived(connection.server);
  let status = $state<NetworkStatus | null>(null);
  let journal = $state<JournalEntry[]>([]);
  let failed = $state('');
  let confirm = $state<ConnectorView | null>(null);
  let busy = $state(false);
  let name = $state('');
  /** The code made, on screen only: dropped once used, expired or the page left. */
  let code = $state<(PairCode & { name: string; madeAt: number }) | null>(null);
  let now = $state(Date.now());
  let filter = $state<JournalFilter>({ show: 'all', text: '', connector: '' });

  async function load() {
    try {
      const [s, j] = await Promise.all([
        invoke<NetworkStatus>('private_network_status'),
        invoke<JournalEntry[]>('private_network_journal').catch(() => [] as JournalEntry[]),
      ]);
      status = s;
      journal = j;
      failed = '';
      if (code && pairedSince(s, code.name, code.madeAt)) {
        app.toast(t('privateNetwork.pair.paired', { name: code.name }), 'ok');
        code = null;
      }
    } catch (e) {
      failed = String(e);
    }
  }

  // Read at once, then every 5 s while the page is open (a connector paired, cut, back); the clock of the code each second.
  $effect(() => {
    if (!server) return;
    void load();
    const every = setInterval(() => void load(), 5000);
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => {
      clearInterval(every);
      clearInterval(tick);
      code = null;
    };
  });

  const left = $derived(code ? countdown(code.expiresAt, now) : null);
  const command = $derived(code?.entry ? pairCommand(code.entry, code.code) : '');

  async function makeCode() {
    const n = name.trim();
    if (!n) return;
    busy = true;
    try {
      const c = await invoke<PairCode>('private_network_pair', { name: n });
      now = Date.now();
      code = { ...c, name: n, madeAt: now };
      name = '';
      void load();
    } catch (e) {
      app.toast(String(e), 'error');
    } finally {
      busy = false;
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(command);
      app.toast(t('privateNetwork.pair.copied'), 'ok');
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  // The Compose's extra_hosts, read only (EX-5, `escouade-server gate-hosts`): what the server's lists give.
  const hostsYaml = $derived(status?.extraHosts?.length ? extraHostsYaml(status.extraHosts) : '');

  async function copyHosts() {
    try {
      await navigator.clipboard.writeText(hostsYaml);
      app.toast(t('privateNetwork.gateHosts.copied'), 'ok');
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  async function remove(c: ConnectorView) {
    confirm = null;
    busy = true;
    try {
      await invoke<boolean>('private_network_remove', { id: c.id });
      app.toast(t('privateNetwork.connectors.removed', { name: c.name }), 'ok');
      await load();
    } catch (e) {
      app.toast(String(e), 'error');
    } finally {
      busy = false;
    }
  }

  const projectName = (id: string) => app.projects.find((p) => p.id === id)?.name ?? id;
  const connectorName = (id?: string) => status?.connectors.find((c) => c.id === id)?.name ?? id ?? '';
  const shown = $derived(filterJournal(journal, filter, projectName));
  /** Who asked, as the journal says it: an agent by its name, else what holds the token (a terminal, a launch, git). */
  function who(e: JournalEntry): string {
    if (e.agent === 'terminal' || e.agent === 'launch' || e.agent === 'git') return t(`privateNetwork.journal.by.${e.agent}`);
    return app.agents[e.agent]?.name ?? e.agent;
  }
  function route(e: JournalEntry): string {
    if (e.route === 'connector') return t('privateNetwork.journal.route.connector', { name: connectorName(e.connector) });
    return t(`privateNetwork.journal.route.${e.route}`);
  }
</script>

{#if !server}
  <p class="empty">{t('privateNetwork.unavailable')}</p>
{:else if !status}
  {#if failed}<p class="err" role="alert">{failed}</p>{:else}<p class="empty">{t('privateNetwork.loading')}</p>{/if}
{:else if status.denied}
  <p class="denied" role="note" data-testid="network-denied">
    <Icon name="lock" size={13} />{t('privateNetwork.denied', { why: status.denied })}
  </p>
{:else}
  <p class="intro">{t('privateNetwork.intro', { name: server.name })}</p>
  <div class="limit" role="note" data-testid="network-limit">
    <b><Icon name="shield" size={13} />{t('privateNetwork.limit.title')}</b>
    <p>{t('privateNetwork.limit.text')}</p>
    <p>{t('privateNetwork.limit.internet')}</p>
  </div>
  {#if !status.served}
    <p class="warn" data-testid="network-not-served">{t('privateNetwork.notServed')}</p>
  {:else if status.entry}
    <p class="facts mono" data-testid="network-entry">{t('privateNetwork.entry', { url: status.entry })}</p>
    {#if !status.gate}<p class="warn">{t('privateNetwork.noGate')}</p>{/if}
  {/if}
  {#if failed}<p class="err" role="alert">{failed}</p>{/if}

  <Group title={t('privateNetwork.connectors.title')} anchor="connectors">
    <ul class="list" aria-label={t('privateNetwork.connectors.title')}>
      {#each status.connectors as c (c.id)}
        {@const line = channelLine(c)}
        {@const note = versionNote(c)}
        {@const ceiling = readCeiling(c.ceiling)}
        <li class="crow" data-testid="connector-row" data-state={c.state}>
          <span class="dot {c.state}" aria-hidden="true"></span>
          <div class="main">
            <div class="l1">
              <b>{c.name}</b>
              <span class="state" data-testid="connector-state">
                {line.at ? t(`privateNetwork.connectors.${line.key}`, { when: fDateTime(line.at) }) : t('privateNetwork.connectors.never')}
              </span>
              <span class="ver" data-testid="connector-version">
                {c.version ? t('privateNetwork.connectors.version', { version: c.version }) : t('privateNetwork.connectors.noVersion')}
              </span>
              {#if note}<span class="badge {note}" data-testid="connector-version-note">{t(`privateNetwork.connectors.${note}`)}</span>{/if}
            </div>
            <span class="l2">
              {t('privateNetwork.connectors.paired', { when: fDateTime(c.pairedAt) })}{#if c.lastSeen}{' · '}{t(
                  'privateNetwork.connectors.lastSeen',
                  { when: fDateTime(c.lastSeen) },
                )}{/if}
            </span>
            {#if note && c.advice}<span class="l2 mono">{c.advice}</span>{/if}
            <div class="ceiling" data-testid="connector-ceiling">
              <span class="cap" use:tip={t('privateNetwork.connectors.ceilingDesc')}>{t('privateNetwork.connectors.ceiling')}</span>
              {#if c.ceiling.length === 0}
                <span class="l2">{t('privateNetwork.connectors.ceilingNone')}</span>
              {:else}
                {#each [...ceiling.exact.map(hostPort), ...ceiling.patterns.map((p) => `*.${p.suffix}:${p.port}`)] as rule (rule)}
                  <code class="chip">{rule}</code>
                {/each}
                {#if ceiling.ranges.length}
                  <span class="l2">{t('privateNetwork.connectors.ranges', { ranges: ceiling.ranges.join(', ') })}</span>
                {/if}
              {/if}
            </div>
          </div>
          <button class="btn ghost danger" disabled={busy} onclick={() => (confirm = c)}>{t('privateNetwork.connectors.remove')}</button>
        </li>
      {:else}
        <li class="empty">{t('privateNetwork.connectors.none')}</li>
      {/each}
    </ul>
    {#if confirm}
      {@const c = confirm}
      <div class="confirm" role="alertdialog" aria-label={t('privateNetwork.connectors.removeTitle', { name: c.name })}>
        <b>{t('privateNetwork.connectors.removeTitle', { name: c.name })}</b>
        <p>{t('privateNetwork.connectors.removeText')}</p>
        <div class="acts">
          <button class="btn" onclick={() => (confirm = null)}>{t('common.cancel')}</button>
          <button class="btn primary danger-bg" onclick={() => void remove(c)}>{t('privateNetwork.connectors.remove')}</button>
        </div>
      </div>
    {/if}
    {#if status.removed.length}
      <details class="removed">
        <summary>{t('privateNetwork.connectors.removedTitle')} ({status.removed.length})</summary>
        <ul>
          {#each status.removed as r (r.id + r.at)}
            <li>{t('privateNetwork.connectors.removedLine', { name: r.name, when: fDateTime(r.at), by: r.by })}</li>
          {/each}
        </ul>
      </details>
    {/if}
  </Group>

  <Group title={t('privateNetwork.pair.title')} note={t('privateNetwork.pair.text')} anchor="pair">
    {#if status.served}
      <form
        class="pairform"
        onsubmit={(e) => {
          e.preventDefault();
          void makeCode();
        }}
      >
        <label>
          <span>{t('privateNetwork.pair.name')}</span>
          <input class="input" bind:value={name} maxlength="64" placeholder={t('privateNetwork.pair.namePlaceholder')} />
        </label>
        <button class="btn" type="submit" disabled={busy || !name.trim()}>
          <Icon name="key" size={12} />{t('privateNetwork.pair.make')}
        </button>
      </form>
      {#if code}
        <div class="code" data-testid="network-code">
          {#if left}
            <span class="cap">{t('privateNetwork.pair.code')}</span>
            <b class="big mono" data-testid="network-code-text">{code.code}</b>
            <span class="l2" data-testid="network-code-left">{t('privateNetwork.pair.left', { time: left })}</span>
            {#if command}
              <span class="cap">{t('privateNetwork.pair.command')}</span>
              <div class="cmd">
                <code class="mono" data-testid="network-command">{command}</code>
                <button class="btn small" onclick={() => void copy()}><Icon name="copy" size={12} />{t('privateNetwork.pair.copy')}</button>
              </div>
            {:else}
              <span class="warn">{t('privateNetwork.pair.noEntry')}</span>
            {/if}
            <span class="l2">{t('privateNetwork.pair.once')}</span>
          {:else}
            <span class="warn" data-testid="network-code-expired">{t('privateNetwork.pair.expired')}</span>
          {/if}
        </div>
      {/if}
      {#each status.pending.filter((p) => p.name !== code?.name) as p (p.name)}
        <p class="l2">
          {t('privateNetwork.pair.waiting', {
            name: p.name,
            time: new Date(p.expiresAt).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' }),
          })}
        </p>
      {/each}
    {:else}
      <p class="l2">{t('privateNetwork.notServed')}</p>
    {/if}
  </Group>

  <!-- A server of before EX-5 sends no extraHosts: nothing said rather than « éteints ». -->
  {#if status.gate && status.extraHosts}
    <Group title={t('privateNetwork.gateHosts.title')} note={t('privateNetwork.gateHosts.text')} anchor="gate-hosts">
      <p class="l2" data-testid="gate-loopback">
        {status.loopback ? t('privateNetwork.gateHosts.on') : t('privateNetwork.gateHosts.off')}
      </p>
      {#if hostsYaml}
        <div class="cmd hosts">
          <pre class="mono" data-testid="gate-hosts">{hostsYaml}</pre>
          <button class="btn small" onclick={() => void copyHosts()}>
            <Icon name="copy" size={12} />{t('privateNetwork.gateHosts.copy')}
          </button>
        </div>
      {:else}
        <p class="l2" data-testid="gate-hosts-none">{t('privateNetwork.gateHosts.none')}</p>
      {/if}
    </Group>
  {/if}

  <Group title={t('privateNetwork.journal.title')} note={t('privateNetwork.journal.desc')} anchor="journal">
    <div class="filters">
      <div class="seg" role="group" aria-label={t('privateNetwork.journal.title')}>
        {#each ['all', 'allowed', 'refused'] as const as s (s)}
          <button class="btn small" class:on={filter.show === s} aria-pressed={filter.show === s} onclick={() => (filter.show = s)}>
            {t(`privateNetwork.journal.${s}`)}
          </button>
        {/each}
      </div>
      <input
        class="input"
        bind:value={filter.text}
        placeholder={t('privateNetwork.journal.search')}
        aria-label={t('privateNetwork.journal.search')}
      />
      {#if status.connectors.length > 1}
        <select class="input" bind:value={filter.connector} aria-label={t('privateNetwork.journal.connector')}>
          <option value="">{t('privateNetwork.journal.anyConnector')}</option>
          {#each status.connectors as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
        </select>
      {/if}
      <button class="btn small ghost" onclick={() => void load()}>{t('privateNetwork.journal.refresh')}</button>
    </div>
    {#if journal.length === 0}
      <p class="l2">{t('privateNetwork.journal.empty')}</p>
    {:else if shown.length === 0}
      <p class="l2">{t('privateNetwork.journal.nothing')}</p>
    {:else}
      <p class="l2">{t('privateNetwork.journal.shown', { count: shown.length })}</p>
      <ul class="journal" data-testid="network-journal">
        {#each shown.slice(0, 200) as e, i (e.at + ':' + i)}
          <li class:refused={!e.allowed} data-testid="journal-row">
            <span class="when">{fDateTime(e.at)}</span>
            <span class="mono">{hostPort(e)}</span>
            <span>{projectName(e.project)} · {who(e)}</span>
            <span class="route">{route(e)}</span>
            {#if e.allowed}
              <span class="l2">{t('privateNetwork.journal.bytes', { up: fBytes(e.up, locale.ui), down: fBytes(e.down, locale.ui) })}</span>
            {:else if e.reason}
              <span class="reason" data-testid="journal-reason">{e.reason}</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </Group>
{/if}

<style>
  .intro,
  .empty {
    margin: 0 0 10px;
    color: var(--soft);
    line-height: 1.5;
  }
  .denied,
  .warn {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    margin: 0 0 10px;
    color: var(--warn, var(--soft));
    line-height: 1.5;
  }
  .limit {
    display: grid;
    gap: 4px;
    margin: 0 0 14px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .limit b {
    display: flex;
    gap: 6px;
    align-items: center;
    font-weight: 620;
  }
  .limit p {
    margin: 0;
    color: var(--soft);
    line-height: 1.5;
  }
  .facts {
    margin: 0 0 10px;
    color: var(--muted);
    font-size: 12px;
  }
  .mono {
    font-family: var(--mono);
  }
  .list,
  .journal,
  .removed ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .crow {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: start;
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .dot {
    width: 8px;
    height: 8px;
    margin-top: 6px;
    border-radius: 50%;
    background: var(--idle);
  }
  .dot.connected {
    background: var(--run);
  }
  .dot.down {
    background: var(--del);
  }
  .main {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .l1 {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .l1 b {
    font-weight: 620;
  }
  .state,
  .ver {
    color: var(--soft);
    font-size: 12.5px;
  }
  .l2 {
    color: var(--muted);
    font-size: 12px;
  }
  .badge {
    padding: 1px 7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--warn, var(--soft));
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .badge.tooOld,
  .badge.tooNew {
    color: var(--del);
  }
  .ceiling {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .cap {
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 600;
  }
  .chip {
    padding: 1px 6px;
    border-radius: 6px;
    font-family: var(--mono);
    font-size: 11.5px;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .danger {
    color: var(--del);
  }
  .danger-bg {
    background: var(--del);
  }
  .err {
    color: var(--del);
  }
  .confirm,
  .code {
    display: grid;
    gap: 8px;
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p {
    margin: 0;
    color: var(--soft);
  }
  .acts,
  .cmd,
  .filters,
  .seg {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .cmd code {
    overflow-wrap: anywhere;
  }
  .hosts {
    align-items: flex-start;
  }
  .hosts pre {
    flex: 1 1 280px;
    margin: 0;
    padding: 10px 12px;
    overflow-x: auto;
    border-radius: 8px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 12px;
    user-select: text;
  }
  .big {
    font-size: 20px;
    letter-spacing: 0.08em;
  }
  .pairform {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: flex-end;
  }
  .pairform label {
    display: grid;
    gap: 4px;
    color: var(--soft);
    font-size: 12.5px;
  }
  .seg .on {
    box-shadow: inset 0 0 0 1px var(--accent, var(--line-2));
  }
  .filters {
    margin-bottom: 8px;
  }
  .journal li {
    display: grid;
    grid-template-columns: 140px minmax(0, 1.4fr) minmax(0, 1fr) auto;
    gap: 4px 10px;
    padding: 6px 0;
    border-top: 1px solid var(--line);
    font-size: 12.5px;
  }
  .journal .reason {
    grid-column: 2 / -1;
    color: var(--del);
  }
  .journal li.refused .route {
    color: var(--del);
  }
  .when {
    color: var(--muted);
  }
  .removed {
    margin-top: 10px;
    color: var(--muted);
    font-size: 12px;
  }
</style>

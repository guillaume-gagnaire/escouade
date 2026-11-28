<script lang="ts">
  // Réglages du projet › Réseau privé (RP-5, ESC-601, docs/PRIVATE-NETWORK.md § 4.4, R4, R5, R11, R12): the hosts of a
  // company's network the project reaches, chosen within each connector's ceiling (empty by default) — an exact rule
  // ticked, a name typed under a pattern (`*.npm.acme.internal:443`), the ranges shown —; the list its `.escouade.yml`
  // proposes, accepted by its fingerprint and asked for again when it changes; the list its team imposes, read-only; and
  // the limit said plainly. Each change is saved at once, by the server (`private_network_set_project`), which refuses a
  // host out of its connector's ceiling. Never an MCP tool's (R5): the commands are a computer's window's alone.
  import { connection } from '../../lib/connection.svelte';
  import { t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import { app } from '../../lib/state.svelte';
  import {
    has,
    hostPort,
    hostsOf,
    isUnder,
    outside,
    proposalState,
    readCeiling,
    shapeHost,
    shortHash,
    toggled,
    type Allowed,
    type NetworkStatus,
    type ProjectNetwork,
    type Proposed,
  } from '../../lib/private-network';
  import type { Project } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';

  let { project }: { project: Project } = $props();

  const server = $derived(connection.server);
  let status = $state<NetworkStatus | null>(null);
  let view = $state<ProjectNetwork | null>(null);
  let failed = $state('');
  let busy = $state(false);
  /** The name typed under each pattern, by `connector|suffix|port`. */
  let typed = $state<Record<string, string>>({});
  let typedError = $state<Record<string, string>>({});

  async function load() {
    try {
      const [s, v] = await Promise.all([
        invoke<NetworkStatus>('private_network_status'),
        invoke<ProjectNetwork>('private_network_project', { project: project.id }),
      ]);
      status = s;
      view = v;
      failed = '';
    } catch (e) {
      failed = String(e);
    }
  }

  $effect(() => {
    void project.id;
    if (server) void load();
  });

  const hosts = $derived(view?.hosts ?? []);
  const fixed = $derived(!!view?.fixedBy);
  const standing = $derived(proposalState(view));
  const astray = $derived(status ? outside(hosts, status.connectors) : []);
  const nameOf = (id?: string) => status?.connectors.find((c) => c.id === id)?.name;

  async function save(next: Allowed[]) {
    busy = true;
    try {
      const list = await invoke<{ hosts: Allowed[] }>('private_network_set_project', { project: project.id, hosts: next });
      if (view) view = { ...view, hosts: list.hosts };
      app.toast(t('privateNetwork.project.saved'), 'ok');
    } catch (e) {
      app.toast(String(e), 'error');
    } finally {
      busy = false;
      void load();
    }
  }

  function tick(connector: string, h: { host: string; port: number }, on: boolean) {
    void save(toggled(hosts, connector, h, on));
  }

  function addUnder(connector: string, suffix: string, port: number) {
    const k = `${connector}|${suffix}|${port}`;
    const host = shapeHost(typed[k] ?? '');
    if (!isUnder(host, suffix)) {
      typedError[k] = t('privateNetwork.project.notUnder', { host: typed[k] ?? '', suffix });
      return;
    }
    typedError[k] = '';
    typed[k] = '';
    void save(toggled(hosts, connector, { host, port }, true));
  }

  async function accept() {
    const p = view?.proposal;
    if (!p) return;
    busy = true;
    try {
      view = await invoke<ProjectNetwork>('private_network_accept', { project: project.id, hash: p.hash });
      app.toast(t('privateNetwork.project.proposal.done'), 'ok');
    } catch (e) {
      app.toast(String(e), 'error');
      void load();
    } finally {
      busy = false;
    }
  }

  const proposedLine = (h: Proposed, outsideKey: 'privateNetwork.project.proposal.outside' | 'privateNetwork.project.fixed.outside') =>
    h.connector ? t('privateNetwork.project.proposal.via', { name: nameOf(h.connector) ?? h.connector }) : t(outsideKey);
</script>

{#if !server}
  <p class="empty">{t('privateNetwork.unavailable')}</p>
{:else if !status || !view}
  {#if failed}<p class="err" role="alert">{failed}</p>{:else}<p class="empty">{t('privateNetwork.loading')}</p>{/if}
{:else if status.denied}
  <p class="denied" role="note" data-testid="network-denied">
    <Icon name="lock" size={13} />{t('privateNetwork.denied', { why: status.denied })}
  </p>
{:else}
  <p class="intro">{t('privateNetwork.project.intro', { name: project.name })}</p>
  <div class="limit" role="note" data-testid="network-limit">
    <b><Icon name="shield" size={13} />{t('privateNetwork.limit.title')}</b>
    <p>{t('privateNetwork.limit.text')}</p>
    <p>{t('privateNetwork.limit.internet')}</p>
  </div>
  {#if failed}<p class="err" role="alert">{failed}</p>{/if}

  {#if standing === 'fixed' && view.fixed}
    <div class="box" data-testid="network-fixed">
      <b><Icon name="lock" size={13} />{t('privateNetwork.project.fixed.title', { team: view.fixedBy ?? '' })}</b>
      <p>{t('privateNetwork.project.fixed.text')}</p>
      <ul>
        {#each view.fixed as h (hostPort(h))}
          <li><code class="mono">{hostPort(h)}</code> <span class="l2">{proposedLine(h, 'privateNetwork.project.fixed.outside')}</span></li>
        {/each}
      </ul>
    </div>
  {:else if view.proposal && standing === 'pending'}
    {@const p = view.proposal}
    <div class="box proposal" data-testid="network-proposal">
      <b
        ><Icon name="file" size={13} />{p.by === 'team'
          ? t('privateNetwork.project.proposal.titleTeam', { team: p.team ?? '' })
          : t('privateNetwork.project.proposal.title')}</b
      >
      <p>{p.by === 'team' ? t('privateNetwork.project.proposal.textTeam') : t('privateNetwork.project.proposal.text')}</p>
      <ul>
        {#each p.hosts as h (hostPort(h))}
          <li class:out={!h.connector}>
            <code class="mono">{hostPort(h)}</code> <span class="l2">{proposedLine(h, 'privateNetwork.project.proposal.outside')}</span>
          </li>
        {/each}
      </ul>
      <div>
        <button class="btn primary" disabled={busy} onclick={() => void accept()}>{t('privateNetwork.project.proposal.accept')}</button>
      </div>
    </div>
  {:else if view.proposal && standing === 'accepted'}
    <p class="l2" data-testid="network-proposal-accepted">
      {t('privateNetwork.project.proposal.accepted', { hash: shortHash(view.proposal.hash) })}
    </p>
  {/if}

  {#if status.connectors.length === 0}
    <p class="empty">{t('privateNetwork.project.noConnector')}</p>
    <button class="btn" onclick={() => (app.modal = { kind: 'settings', page: 'network' })}>{t('privateNetwork.project.openSpace')}</button>
  {:else}
    <p class="l2" data-testid="network-count">
      {hosts.length ? t('privateNetwork.project.count', { count: hosts.length }) : t('privateNetwork.project.none')}
    </p>
    {#each status.connectors as c (c.id)}
      {@const ceiling = readCeiling(c.ceiling)}
      {@const mine = hostsOf(hosts, c.id)}
      <Group title={t('privateNetwork.project.hosts', { name: c.name })} note={t('privateNetwork.connectors.ceilingDesc')}>
        {#if c.ceiling.length === 0}
          <p class="l2">{t('privateNetwork.connectors.ceilingNone')}</p>
        {/if}
        <ul class="hosts" data-testid="network-hosts" data-connector={c.name}>
          {#each ceiling.exact as h (hostPort(h))}
            <li>
              <label class="check">
                <input
                  type="checkbox"
                  checked={has(hosts, c.id, h)}
                  disabled={busy || fixed}
                  onchange={(e) => tick(c.id, h, (e.currentTarget as HTMLInputElement).checked)}
                />
                <code class="mono">{hostPort(h)}</code>
              </label>
            </li>
          {/each}
          {#each mine.filter((h) => !ceiling.exact.some((e) => e.host === h.host && e.port === h.port)) as h (hostPort(h))}
            <li>
              <label class="check">
                <input type="checkbox" checked disabled={busy || fixed} onchange={() => tick(c.id, h, false)} />
                <code class="mono">{hostPort(h)}</code>
              </label>
              {#if astray.includes(h)}<span class="warn">{t('privateNetwork.project.outside')}</span>{/if}
            </li>
          {/each}
        </ul>
        {#if !fixed}
          {#each ceiling.patterns as pat (pat.suffix + pat.port)}
            {@const k = `${c.id}|${pat.suffix}|${pat.port}`}
            <form
              class="under"
              onsubmit={(e) => {
                e.preventDefault();
                addUnder(c.id, pat.suffix, pat.port);
              }}
            >
              <label>
                <span class="l2">{t('privateNetwork.project.pattern', { suffix: `*.${pat.suffix}`, port: pat.port })}</span>
                <input
                  class="input mono"
                  bind:value={typed[k]}
                  placeholder={t('privateNetwork.project.patternPlaceholder', { suffix: `.${pat.suffix}` })}
                  aria-invalid={!!typedError[k]}
                />
              </label>
              <button class="btn small" type="submit" disabled={busy || !typed[k]?.trim()}>{t('privateNetwork.project.add')}</button>
              {#if typedError[k]}<span class="err">{typedError[k]}</span>{/if}
            </form>
          {/each}
        {/if}
        {#if ceiling.ranges.length}
          <p class="l2">{t('privateNetwork.connectors.ranges', { ranges: ceiling.ranges.join(', ') })}</p>
        {/if}
      </Group>
    {/each}
    {#if astray.some((h) => !nameOf(h.connector))}
      <Group title={t('privateNetwork.project.noLonger')}>
        <ul class="hosts">
          {#each astray.filter((h) => !nameOf(h.connector)) as h (hostPort(h))}
            <li>
              <label class="check">
                <input type="checkbox" checked disabled={busy || fixed} onchange={() => tick(h.connector, h, false)} />
                <code class="mono">{hostPort(h)}</code>
              </label>
              <span class="l2">{t('privateNetwork.project.unknownConnector')}</span>
            </li>
          {/each}
        </ul>
      </Group>
    {/if}
  {/if}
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
    display: inline-flex;
    gap: 6px;
    align-items: flex-start;
    color: var(--warn, var(--soft));
    line-height: 1.5;
  }
  .limit,
  .box {
    display: grid;
    gap: 4px;
    margin: 0 0 14px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .limit b,
  .box b {
    display: flex;
    gap: 6px;
    align-items: center;
    font-weight: 620;
  }
  .limit p,
  .box p {
    margin: 0;
    color: var(--soft);
    line-height: 1.5;
  }
  .box ul,
  .hosts {
    display: grid;
    gap: 4px;
    margin: 4px 0;
    padding: 0;
    list-style: none;
  }
  .box li.out code {
    text-decoration: line-through;
  }
  .hosts li {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .check {
    display: inline-flex;
    gap: 8px;
    align-items: center;
  }
  .mono {
    font-family: var(--mono);
  }
  .l2 {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .err {
    color: var(--del);
  }
  .under {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: flex-end;
    margin-top: 8px;
  }
  .under label {
    display: grid;
    gap: 4px;
  }
</style>

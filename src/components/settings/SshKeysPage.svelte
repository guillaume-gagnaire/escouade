<script lang="ts">
  // Réglages de l'espace › Clés SSH (ESC-4): the SSH keys of the machine of the space (a server's `/data/.ssh`, this
  // computer's `~/.ssh`), its known hosts and Escouade's block of its `~/.ssh/config`, without a terminal. Read from the
  // core of the space through the window's own connection; the core returns a key's public half alone. A computer's
  // page: the core refuses its commands to a phone.
  import { connection } from '../../lib/connection.svelte';
  import { fDate } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { invoke } from '../../lib/transport';
  import { app } from '../../lib/state.svelte';
  import { onMount } from 'svelte';
  import {
    DEFAULT_NAMES,
    blankHost,
    linkHosts,
    takeTest,
    gitUrl,
    outcomeText,
    privateHostOf,
    testTarget,
    type HostEntry,
    type LinkHost,
    type KnownHost,
    type Scan,
    type SshKey,
    type SshState,
    type Tested,
  } from '../../lib/ssh-keys';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';

  let ssh = $state<SshState | null>(null);
  let failed = $state('');
  let busy = $state(false);

  const machine = $derived(connection.server?.name ?? t('sshKeys.thisComputer'));

  async function load() {
    try {
      ssh = await invoke<SshState>('ssh_state');
      failed = '';
    } catch (e) {
      failed = String(e);
    }
  }

  $effect(() => {
    void connection.server;
    void load();
  });

  /** A gesture of the page: its command, a toast, the state read again. */
  async function act<T>(cmd: string, args: Record<string, unknown>, ok?: (r: T) => string): Promise<T | null> {
    busy = true;
    try {
      const r = await invoke<T>(cmd, args);
      if (ok) app.toast(ok(r), 'ok');
      await load();
      return r;
    } catch (e) {
      app.toast(String(e), 'error');
      return null;
    } finally {
      busy = false;
    }
  }

  // ── The keys ──
  let adding = $state<'generate' | 'import' | null>(null);
  let keyName = $state('');
  let keyComment = $state('');
  let keyText = $state('');
  let shown = $state<string | null>(null);
  let confirmDelete = $state<SshKey | null>(null);

  function openAdd(kind: 'generate' | 'import') {
    adding = adding === kind ? null : kind;
    // The first key takes the name ssh offers by itself (ESC-10); a key of another name is offered to a host that names it.
    keyName = kind === 'generate' ? (ssh?.suggestedName ?? 'id_ed25519') : '';
    keyComment = '';
    keyText = '';
  }

  async function generate() {
    const k = await act<SshKey>('ssh_key_generate', { name: keyName.trim(), comment: keyComment.trim() }, (k) =>
      t('sshKeys.keys.generated', { name: k.name }),
    );
    if (k) {
      adding = null;
      shown = k.name;
    }
  }

  async function importKey() {
    const k = await act<SshKey>('ssh_key_import', { name: keyName.trim(), key: keyText }, (k) =>
      t('sshKeys.keys.imported', { name: k.name }),
    );
    // The pasted key is dropped from the page whatever came of it.
    keyText = '';
    if (k) adding = null;
  }

  async function copy(k: SshKey) {
    try {
      await navigator.clipboard.writeText(k.public);
      app.toast(t('sshKeys.keys.copied'), 'ok');
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  // « Utiliser pour… » (ESC-10): a key of another name linked to a host, its block of the config written in a gesture.
  let picking = $state<string | null>(null);
  let otherHost = $state('');

  async function useFor(name: string, to: LinkHost): Promise<boolean> {
    const r = await act('ssh_key_use_for', { name, host: to.host, port: to.port ?? null }, () =>
      t('sshKeys.keys.linked', { name, host: to.host }),
    );
    if (r) {
      picking = null;
      otherHost = '';
    }
    return !!r;
  }

  async function deleteKey(k: SshKey) {
    confirmDelete = null;
    await act('ssh_key_delete', { name: k.name }, () => t('sshKeys.keys.deleted', { name: k.name }));
  }

  // ── The known hosts ──
  let hostName = $state('');
  let hostPort = $state(22);
  let scan = $state<Scan | null>(null);
  let scanning = $state(false);

  async function read() {
    scanning = true;
    try {
      scan = await invoke<Scan>('ssh_host_scan', { host: hostName.trim(), port: hostPort || 22 });
    } catch (e) {
      app.toast(String(e), 'error');
    } finally {
      scanning = false;
    }
  }

  async function accept(s: Scan) {
    const r = await act('ssh_host_accept', { id: s.id }, () => t('sshKeys.known.accepted', { host: s.host }));
    if (r) {
      scan = null;
      hostName = '';
      hostPort = 22;
    }
  }

  const removeKnown = (k: KnownHost) =>
    act('ssh_host_remove', { line: k.line, fingerprint: k.fingerprint }, () => t('sshKeys.known.removed'));

  // ── The config by host ──
  let editing = $state<{ entry: HostEntry; previous: string | null } | null>(null);
  let tests = $state<Record<string, Tested | 'running'>>({});
  let target = $state('');
  let freeTest = $state<Tested | 'running' | null>(null);

  const privateOf = $derived(editing && ssh ? privateHostOf(ssh, editing.entry.hostName, editing.entry.port) : null);

  async function saveHost() {
    if (!editing) return;
    const e = editing.entry;
    if (!privateOf) e.privateNetwork = false;
    const entry = { ...e, port: e.port || undefined };
    const r = await act('ssh_config_save', { entry, previous: editing.previous }, () => t('sshKeys.config.saved', { alias: e.alias }));
    if (r) editing = null;
  }

  const removeHost = (h: HostEntry) => act('ssh_config_remove', { alias: h.alias }, () => t('sshKeys.config.removed', { alias: h.alias }));

  async function test(on: string): Promise<Tested | null> {
    try {
      return await invoke<Tested>('ssh_test', { target: on });
    } catch (e) {
      app.toast(String(e), 'error');
      return null;
    }
  }

  async function testHost(h: HostEntry) {
    tests[h.alias] = 'running';
    const r = await test(testTarget(h));
    if (r) tests[h.alias] = r;
    else delete tests[h.alias];
  }

  async function testFree() {
    freeTest = 'running';
    freeTest = await test(target.trim());
  }

  // A test asked by another page (a clone refused for want of a key): run as the page opens, its diagnosis shown.
  onMount(() => {
    const asked = takeTest();
    if (asked) {
      target = asked;
      void testFree();
    }
  });

  /** A key linked from a test's diagnosis, then the test run again. */
  async function linkAndRetest(name: string, host: string, again: () => Promise<void>) {
    if (await useFor(name, { host })) await again();
  }
</script>

{#snippet result(r: Tested | 'running' | null | undefined, again: () => Promise<void>)}
  {#if r === 'running'}
    <p class="tested" data-testid="ssh-test-result">{t('sshKeys.config.testing')}</p>
  {:else if r}
    {@const o = r.outcome}
    <div class="tested" class:good={o.kind === 'connected'} data-testid="ssh-test-result" role="status">
      <p class="said">
        <Icon name={o.kind === 'connected' ? 'check' : 'warn'} size={12} />
        {outcomeText(o, r.host)}
        {#if o.kind === 'other' && r.detail}<span class="mono muted">{r.detail}</span>{/if}
      </p>
      {#if o.kind === 'keyRefused' && o.offered.length}
        <ul class="why" data-testid="ssh-test-offered">
          {#each o.offered as k (k.name)}<li><b class="mono">{k.name}</b> <code class="mono">{k.fingerprint}</code></li>{/each}
        </ul>
      {:else if o.kind === 'noKeyOffered' && o.unlinked.length}
        <p class="hint">{t('sshKeys.test.toLink', { host: r.host })}</p>
        <ul class="why" data-testid="ssh-test-unlinked">
          {#each o.unlinked as name (name)}
            <li>
              <b class="mono">{name}</b>
              <button class="btn" disabled={busy} onclick={() => void linkAndRetest(name, r.host, again)}>
                {t('sshKeys.keys.useForHost', { host: r.host })}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
{/snippet}

{#if failed}
  <p class="err" role="alert">{failed}</p>
{:else if !ssh}
  <p class="empty">{t('sshKeys.loading')}</p>
{:else}
  {@const s = ssh}
  <p class="intro">{t('sshKeys.intro', { machine, dir: s.dir })}</p>
  <p class="limit" data-testid="ssh-limit"><Icon name="warn" size={12} />{t('sshKeys.limit', { dir: s.dir })}</p>

  <Group title={t('sshKeys.keys.title')} anchor="keys">
    {#snippet action()}
      <div class="acts">
        <button class="btn" onclick={() => openAdd('generate')} aria-expanded={adding === 'generate'}>
          <Icon name="plus" size={12} />{t('sshKeys.keys.generate')}
        </button>
        <button class="btn ghost" onclick={() => openAdd('import')} aria-expanded={adding === 'import'}>{t('sshKeys.keys.import')}</button>
      </div>
    {/snippet}
    {#if adding}
      <form
        class="box"
        data-testid="ssh-key-form"
        onsubmit={(e) => {
          e.preventDefault();
          void (adding === 'generate' ? generate() : importKey());
        }}
      >
        <label>
          <span>{t('sshKeys.keys.name')}</span>
          <input class="field input mono" spellcheck="false" bind:value={keyName} aria-label={t('sshKeys.keys.name')} />
        </label>
        {#if adding === 'generate'}
          <label>
            <span>{t('sshKeys.keys.comment')}</span>
            <input
              class="field input"
              placeholder={t('sshKeys.keys.commentHint')}
              bind:value={keyComment}
              aria-label={t('sshKeys.keys.comment')}
            />
          </label>
          <p class="hint">{t('sshKeys.keys.generateHint')}</p>
          <p class="hint" data-testid="ssh-key-name-hint">
            {DEFAULT_NAMES.includes(keyName.trim()) ? t('sshKeys.keys.defaultHint') : t('sshKeys.keys.namedHint')}
          </p>
        {:else}
          <label class="wide">
            <span>{t('sshKeys.keys.privateKey')}</span>
            <textarea
              class="field mono"
              rows="5"
              spellcheck="false"
              autocomplete="off"
              placeholder={t('sshKeys.keys.privatePlaceholder')}
              bind:value={keyText}
              aria-label={t('sshKeys.keys.privateKey')}></textarea>
          </label>
          <p class="hint">{t('sshKeys.keys.importHint')}</p>
        {/if}
        <div class="acts">
          <button type="button" class="btn ghost" onclick={() => (adding = null)}>{t('common.cancel')}</button>
          <button class="btn primary" disabled={busy || !keyName.trim() || (adding === 'import' && !keyText.trim())}>
            {adding === 'generate' ? t('sshKeys.keys.create') : t('sshKeys.keys.importAction')}
          </button>
        </div>
      </form>
    {/if}
    <ul class="list" aria-label={t('sshKeys.keys.title')}>
      {#each s.keys as k (k.name)}
        <li class="krow" data-testid="ssh-key">
          <span class="ic" aria-hidden="true"><Icon name="key" size={14} /></span>
          <div class="main">
            <div class="l1">
              <b class="mono">{k.name}</b>
              <span class="tag">{k.kind}</span>
              {#if !k.private}<span class="tag">{t('sshKeys.keys.publicOnly')}</span>{/if}
              {#if k.private && !k.offeredByDefault && !k.usedBy.length}<span class="tag warn">{t('sshKeys.keys.notLinked')}</span>{/if}
            </div>
            <span class="l2 mono" data-testid="ssh-key-fingerprint">{k.fingerprint}</span>
            <span class="l2">
              {t('sshKeys.keys.created', {
                date: fDate(k.createdAt),
              })}{#if k.comment}{' · '}{k.comment}{/if}{#if k.usedBy.length}{' · '}{t('sshKeys.keys.usedBy', {
                  hosts: k.usedBy.join(', '),
                })}{/if}
            </span>
            {#if shown === k.name}
              <div class="pub" data-testid="ssh-key-public">
                <code class="mono">{k.public}</code>
                <p class="hint">{t('sshKeys.keys.where')}</p>
                <ul class="where">
                  <li>{t('sshKeys.keys.whereGithubDeploy')}</li>
                  <li>{t('sshKeys.keys.whereGitlabDeploy')}</li>
                  <li>{t('sshKeys.keys.whereAccount')}</li>
                </ul>
                <p class="hint">{t('sshKeys.keys.writeHint')}</p>
              </div>
            {/if}
            {#if picking === k.name}
              <div class="pub" data-testid="ssh-use-for" role="group" aria-label={t('sshKeys.keys.useForPick', { name: k.name })}>
                <p class="hint">{t('sshKeys.keys.useForPick', { name: k.name })}</p>
                <div class="line">
                  {#each linkHosts(s, k) as h (h.host)}
                    <button class="btn" disabled={busy} onclick={() => void useFor(k.name, h)}>
                      {h.port ? `${h.host}:${h.port}` : h.host}
                    </button>
                  {/each}
                </div>
                <form
                  class="line"
                  onsubmit={(e) => {
                    e.preventDefault();
                    void useFor(k.name, { host: otherHost.trim() });
                  }}
                >
                  <input
                    class="field input mono grow"
                    spellcheck="false"
                    placeholder={t('sshKeys.known.hostPlaceholder')}
                    bind:value={otherHost}
                    aria-label={t('sshKeys.keys.useForOther')}
                  />
                  <button class="btn" disabled={busy || !otherHost.trim()}>
                    {t('sshKeys.keys.useForHost', { host: otherHost.trim() || '…' })}
                  </button>
                </form>
              </div>
            {/if}
          </div>
          <div class="acts">
            <button class="btn" onclick={() => void copy(k)}><Icon name="copy" size={12} />{t('sshKeys.keys.copy')}</button>
            {#if k.private && !k.offeredByDefault}
              <button
                class="btn ghost"
                aria-expanded={picking === k.name}
                onclick={() => {
                  picking = picking === k.name ? null : k.name;
                  otherHost = '';
                }}
              >
                {t('sshKeys.keys.useFor')}
              </button>
            {/if}
            <button class="btn ghost" aria-expanded={shown === k.name} onclick={() => (shown = shown === k.name ? null : k.name)}>
              {t('sshKeys.keys.show')}
            </button>
            <button class="btn ghost danger" disabled={busy} onclick={() => (confirmDelete = k)}>{t('sshKeys.keys.delete')}</button>
          </div>
        </li>
      {:else}
        <li class="empty">{t('sshKeys.keys.none')}</li>
      {/each}
    </ul>
    {#if confirmDelete}
      {@const c = confirmDelete}
      <div class="confirm" role="alertdialog" aria-label={t('sshKeys.keys.deleteTitle', { name: c.name })}>
        <b>{t('sshKeys.keys.deleteTitle', { name: c.name })}</b>
        <p>{t('sshKeys.keys.deleteText')}</p>
        <div class="acts">
          <button class="btn" onclick={() => (confirmDelete = null)}>{t('common.cancel')}</button>
          <button class="btn primary danger-bg" onclick={() => void deleteKey(c)}>{t('sshKeys.keys.delete')}</button>
        </div>
      </div>
    {/if}
  </Group>

  <Group title={t('sshKeys.known.title')} anchor="known">
    <form
      class="line"
      onsubmit={(e) => {
        e.preventDefault();
        void read();
      }}
    >
      <input
        class="field input mono grow"
        spellcheck="false"
        placeholder={t('sshKeys.known.hostPlaceholder')}
        bind:value={hostName}
        aria-label={t('sshKeys.known.host')}
      />
      <input class="field input mono port" type="number" min="1" max="65535" bind:value={hostPort} aria-label={t('sshKeys.known.port')} />
      <button class="btn" disabled={scanning || !hostName.trim()}>{scanning ? t('sshKeys.known.reading') : t('sshKeys.known.read')}</button>
    </form>
    {#if scan}
      {@const sc = scan}
      <div class="box" data-testid="ssh-scan" role="group" aria-label={sc.host}>
        <p class="hint">
          {sc.publishedBy ? t('sshKeys.known.checkPublished', { name: sc.publishedBy }) : t('sshKeys.known.check')}
          {#if sc.publishedPage}<a href={sc.publishedPage} target="_blank" rel="noreferrer">{sc.publishedPage}</a>{/if}
        </p>
        {#if sc.privateNetwork}<p class="hint">{t('sshKeys.known.throughGate')}</p>{/if}
        <ul class="list">
          {#each sc.keys as k (k.fingerprint)}
            <li class="fp" data-testid="ssh-scan-key">
              <span class="tag">{k.kind}</span>
              <code class="mono">{k.fingerprint}</code>
              {#if k.published === true}<span class="ok">{t('sshKeys.known.published', { name: sc.publishedBy ?? '' })}</span>{/if}
              {#if k.published === false}<span class="bad">{t('sshKeys.known.notPublished', { name: sc.publishedBy ?? '' })}</span>{/if}
              {#if k.state === 'known'}<span class="tag">{t('sshKeys.known.stateKnown')}</span>{/if}
              {#if k.state === 'changed'}<span class="bad">{t('sshKeys.known.stateChanged')}</span>{/if}
            </li>
          {/each}
        </ul>
        {#if sc.keys.some((k) => k.state === 'changed')}<p class="bad">{t('sshKeys.known.changedWarn')}</p>{/if}
        <div class="acts">
          <button class="btn ghost" onclick={() => (scan = null)}>{t('sshKeys.known.cancel')}</button>
          <button class="btn primary" disabled={busy} onclick={() => void accept(sc)}>{t('sshKeys.known.accept')}</button>
        </div>
      </div>
    {/if}
    <ul class="list" aria-label={t('sshKeys.known.title')}>
      {#each s.known as k (k.line)}
        <li class="krow" data-testid="ssh-known">
          <span class="ic" aria-hidden="true"><Icon name="server" size={14} /></span>
          <div class="main">
            <div class="l1">
              <b class="mono">{k.hashed ? t('sshKeys.known.hashed') : k.hosts}</b>
              <span class="tag">{k.kind}</span>
              {#if k.marker}<span class="tag">{k.marker}</span>{/if}
            </div>
            <span class="l2 mono">{k.fingerprint}</span>
          </div>
          <button class="btn ghost danger" disabled={busy} onclick={() => void removeKnown(k)}>{t('sshKeys.known.remove')}</button>
        </li>
      {:else}
        <li class="empty">{t('sshKeys.known.none')}</li>
      {/each}
    </ul>
  </Group>

  <Group title={t('sshKeys.config.title')} note={t('sshKeys.config.intro', { file: `${s.dir}/config` })} anchor="config">
    {#snippet action()}
      <button class="btn" onclick={() => (editing = { entry: blankHost(), previous: null })}>
        <Icon name="plus" size={12} />{t('sshKeys.config.add')}
      </button>
    {/snippet}
    {#if editing}
      {@const e = editing.entry}
      <form
        class="box grid"
        data-testid="ssh-host-form"
        onsubmit={(ev) => {
          ev.preventDefault();
          void saveHost();
        }}
      >
        <label><span>{t('sshKeys.config.alias')}</span><input class="field input mono" spellcheck="false" bind:value={e.alias} /></label>
        <label>
          <span>{t('sshKeys.config.hostName')}</span><input
            class="field input mono"
            spellcheck="false"
            placeholder={t('sshKeys.known.hostPlaceholder')}
            bind:value={e.hostName}
          />
        </label>
        <label>
          <span>{t('sshKeys.config.port')}</span><input
            class="field input mono"
            type="number"
            min="1"
            max="65535"
            placeholder="22"
            bind:value={e.port}
          />
        </label>
        <label><span>{t('sshKeys.config.user')}</span><input class="field input mono" spellcheck="false" bind:value={e.user} /></label>
        <label>
          <span>{t('sshKeys.config.key')}</span>
          <select class="field input" bind:value={e.key}>
            <option value={undefined}>{t('sshKeys.config.noKey')}</option>
            {#each s.keys.filter((k) => k.private) as k (k.name)}<option value={k.name}>{k.name}</option>{/each}
          </select>
        </label>
        <label>
          <span>{t('sshKeys.config.jump')}</span><input
            class="field input mono"
            spellcheck="false"
            placeholder={t('sshKeys.config.jumpHint')}
            disabled={e.privateNetwork}
            bind:value={e.proxyJump}
          />
        </label>
        {#if privateOf}
          <div class="wide private" data-testid="ssh-private">
            <label class="check">
              <input type="checkbox" bind:checked={e.privateNetwork} disabled={!s.gate} />
              {t('sshKeys.config.privateNetwork')}
            </label>
            <p class="hint">{t('sshKeys.config.privateHint', { host: privateOf.host, project: privateOf.projectName })}</p>
            {#if s.gate && s.proxyCommand}
              <p class="hint">
                {t('sshKeys.config.privateLine')} <code class="mono">{t('sshKeys.config.proxyCommand', { line: s.proxyCommand })}</code>
              </p>
            {:else}
              <p class="hint">{t('sshKeys.config.noGate')}</p>
            {/if}
          </div>
        {/if}
        <div class="acts wide">
          <button type="button" class="btn ghost" onclick={() => (editing = null)}>{t('sshKeys.config.cancel')}</button>
          <button class="btn primary" disabled={busy || !e.alias.trim() || !e.hostName.trim()}>{t('sshKeys.config.save')}</button>
        </div>
      </form>
    {/if}
    <ul class="list" aria-label={t('sshKeys.config.title')}>
      {#each s.hosts as h (h.alias)}
        <li class="krow" data-testid="ssh-host">
          <span class="ic" aria-hidden="true"><Icon name="branch" size={14} /></span>
          <div class="main">
            <div class="l1">
              <b class="mono">{h.alias}</b>
              <span class="l2 mono">{h.user ? `${h.user}@` : ''}{h.hostName}{h.port ? `:${h.port}` : ''}</span>
              {#if h.privateNetwork}<span class="tag">{t('sshKeys.config.privateNetwork')}</span>{/if}
            </div>
            <span class="l2">
              {#if h.key}{h.key}{' · '}{/if}{#if h.proxyJump}{t('sshKeys.config.proxyJump', { host: h.proxyJump })}{' · '}{/if}{t(
                'sshKeys.config.use',
                {
                  url: gitUrl(h),
                },
              )}
            </span>
            {@render result(tests[h.alias], () => testHost(h))}
          </div>
          <div class="acts">
            <button class="btn" disabled={tests[h.alias] === 'running'} onclick={() => void testHost(h)}>{t('sshKeys.config.test')}</button>
            <button class="btn ghost" onclick={() => (editing = { entry: { ...h }, previous: h.alias })}>{t('sshKeys.config.edit')}</button>
            <button class="btn ghost danger" disabled={busy} onclick={() => void removeHost(h)}>{t('sshKeys.config.remove')}</button>
          </div>
        </li>
      {:else}
        <li class="empty">{t('sshKeys.config.none')}</li>
      {/each}
    </ul>
  </Group>

  <Group title={t('sshKeys.test.title')} anchor="test">
    <form
      class="line"
      onsubmit={(e) => {
        e.preventDefault();
        void testFree();
      }}
    >
      <input
        class="field input mono grow"
        spellcheck="false"
        placeholder={t('sshKeys.test.target')}
        bind:value={target}
        aria-label={t('sshKeys.test.title')}
      />
      <button class="btn" disabled={freeTest === 'running' || !target.trim()}>{t('sshKeys.test.run')}</button>
    </form>
    {@render result(freeTest, testFree)}
  </Group>
{/if}

<style>
  .intro,
  .empty {
    margin: 0 0 10px;
    color: var(--soft);
    line-height: 1.5;
  }
  .limit {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    margin: 0 0 14px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    line-height: 1.5;
  }
  .err,
  .bad {
    color: var(--danger, var(--warn));
  }
  .ok,
  .good {
    color: var(--teal-ink, var(--ok));
  }
  .mono {
    font-family: var(--mono);
  }
  .muted {
    color: var(--muted);
  }
  .list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .krow {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 12px;
    align-items: start;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  .ic {
    padding-top: 2px;
    color: var(--muted);
  }
  .main {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .l1 {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: baseline;
  }
  .l2 {
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .tag {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 6px;
    color: var(--muted);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    justify-content: flex-end;
  }
  .box {
    display: grid;
    gap: 8px;
    margin: 0 0 12px;
    padding: 12px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .box.grid {
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  }
  .box label {
    display: grid;
    gap: 4px;
    font-size: 12px;
    color: var(--soft);
  }
  .box label.check {
    display: flex;
    gap: 6px;
    align-items: center;
    color: var(--text);
  }
  .wide {
    grid-column: 1 / -1;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0 0 10px;
  }
  .grow {
    flex: 1 1 200px;
    min-width: 0;
  }
  .port {
    width: 90px;
  }
  .fp {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: baseline;
    padding: 4px 0;
  }
  .fp code,
  .pub code {
    overflow-wrap: anywhere;
    font-size: 12px;
  }
  .pub {
    display: grid;
    gap: 6px;
    margin-top: 6px;
    padding: 10px;
    border-radius: 8px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .where {
    margin: 0;
    padding-left: 18px;
    color: var(--soft);
    font-size: 12px;
  }
  .why {
    margin: 2px 0 0;
    padding-left: 18px;
    display: grid;
    gap: 4px;
    font-size: 12px;
  }
  .why li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .why code {
    overflow-wrap: anywhere;
  }
  .said {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    margin: 0;
  }
  .tag.warn {
    color: var(--warn);
  }
  .tested {
    display: grid;
    gap: 4px;
    margin: 4px 0 0;
    font-size: 12px;
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin: 10px 0;
    padding: 12px;
    border-radius: 10px;
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p {
    margin: 0;
    color: var(--soft);
  }
  @media (max-width: 640px) {
    .krow {
      grid-template-columns: minmax(0, 1fr);
    }
    .ic {
      display: none;
    }
    .acts {
      justify-content: flex-start;
    }
  }
</style>

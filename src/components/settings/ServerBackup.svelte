<script lang="ts">
  // Réglages › Général of a server's space (ESC-35): « Sauvegarder… » backs the server up without a terminal. The
  // gesture is confirmed (the passphrase typed twice, then « Choisir le fichier et sauvegarder »); the server archives
  // itself while it runs and journals who asked; its chunks go through the window to this computer's core, which seals
  // them into the file chosen here (`lib/server-backup.ts`). « Ouvrir une sauvegarde… » (`OpenBackup`) opens one into
  // its `tar.gz`, for its restoration. The server serves its side to a computer alone, never to a phone; the browser's
  // page has no file of this computer to write: it says so.
  import { fSize } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { pickSaveHere } from '../../lib/poste/say';
  import { backUp, defaultName, EXTENSION, passphraseProblem, Stopped, type BackupCalls, type Done } from '../../lib/server-backup';
  import { invoke, local, served } from '../../lib/transport';
  import Icon from '../Icon.svelte';
  import Group from './Group.svelte';
  import OpenBackup from './OpenBackup.svelte';
  import Row from './Row.svelte';
  import ServerRestore from './ServerRestore.svelte';

  let { name }: { name: string } = $props();

  type Phase = 'idle' | 'form' | 'running';
  let phase = $state<Phase>('idle');
  let projects = $state(true);
  let passphrase = $state('');
  let again = $state('');
  let turns = $state(0);
  let version = $state('');
  let received = $state(0);
  let stopping = $state(false);
  let done = $state<Done | null>(null);
  let message = $state('');
  let failed = $state('');

  const problem = $derived(passphraseProblem(passphrase, again));

  const calls: BackupCalls = {
    here: (cmd, args, options) => local(cmd, args as Record<string, unknown>, options),
    there: (cmd, args) => invoke(cmd, args),
  };

  function reset() {
    passphrase = '';
    again = '';
    stopping = false;
    received = 0;
  }

  async function ask() {
    reset();
    done = null;
    message = '';
    failed = '';
    phase = 'form';
    // Its version for the file's head, and whether agents are in a turn: said before the gesture.
    try {
      const o = await invoke<{ version: string; turns: number } | null>('server_overview');
      version = o?.version ?? '';
      turns = o?.turns ?? 0;
    } catch {
      turns = 0;
    }
  }

  async function run() {
    if (problem) return;
    const path = await pickSaveHere({
      title: t('spaces.backup.confirmTitle', { name }),
      defaultPath: defaultName(name),
      filters: [{ name: t('spaces.backup.fileFilter'), extensions: [EXTENSION] }],
    });
    if (!path) return;
    const secret = passphrase;
    reset();
    phase = 'running';
    try {
      done = await backUp(
        calls,
        { path, passphrase: secret, server: name, version, projects },
        (n) => (received = n),
        () => stopping,
      );
    } catch (e) {
      if (e instanceof Stopped) message = t('spaces.backup.stopped');
      else failed = t('spaces.backup.failed', { error: String(e) });
    } finally {
      phase = 'idle';
      stopping = false;
    }
  }
</script>

<Group title={t('spaces.backup.title', { name })} data-testid="server-backup">
  {#if served}
    <p class="intro">{t('spaces.backup.desktopOnly')}</p>
  {:else}
    <Row label={t('spaces.backup.intro')}>
      <button class="btn" disabled={phase !== 'idle'} onclick={() => void ask()} data-testid="backup-start"
        ><Icon name="download" size={12} />{t('spaces.backup.start')}</button
      >
    </Row>

    {#if phase === 'form'}
      <div class="confirm" role="alertdialog" aria-label={t('spaces.backup.confirmTitle', { name })}>
        <b>{t('spaces.backup.confirmTitle', { name })}</b>
        <label class="check"
          ><input type="checkbox" bind:checked={projects} data-testid="backup-projects" />{t('spaces.backup.projects')}</label
        >
        {#if !projects}<p>{t('spaces.backup.projectsDesc')}</p>{/if}
        <input
          class="field"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          aria-label={t('spaces.backup.passphrase')}
          placeholder={t('spaces.backup.passphrase')}
          bind:value={passphrase}
          data-testid="backup-passphrase"
        />
        <input
          class="field"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          aria-label={t('spaces.backup.again')}
          placeholder={t('spaces.backup.again')}
          bind:value={again}
          data-testid="backup-again"
          onkeydown={(e) => e.key === 'Enter' && !problem && (e.preventDefault(), void run())}
        />
        <p>
          {#if passphrase && problem === 'short'}{t('spaces.backup.short')}{:else if again && problem === 'differ'}{t(
              'spaces.backup.differ',
            )}{:else}{t('spaces.backup.passphraseNote')}{/if}
        </p>
        {#if turns}<p class="warn" data-testid="backup-busy">{t('spaces.backup.busy', { count: turns })}</p>{/if}
        <p>{t('spaces.backup.holds')}</p>
        <div class="acts">
          <button class="btn" onclick={() => ((phase = 'idle'), reset())}>{t('common.cancel')}</button>
          <button class="btn primary" disabled={!!problem} onclick={() => void run()} data-testid="backup-confirm"
            >{t('spaces.backup.confirm')}</button
          >
        </div>
      </div>
    {/if}

    {#if phase === 'running'}
      <div class="run" role="status" data-testid="backup-running">
        <span>{t('spaces.backup.received', { size: fSize(received) })}</span>
        <button class="btn ghost" disabled={stopping} onclick={() => (stopping = true)}>{t('spaces.backup.stop')}</button>
      </div>
    {/if}

    {#if done}
      <div class="result" role="status" data-testid="backup-done">
        <p>{t('spaces.backup.done', { path: done.saved.path, size: fSize(done.saved.bytes) })}</p>
        {#if done.summary}
          <p>{t('spaces.backup.files', { count: done.summary.files })}</p>
          {#if done.summary.changedCount}
            <p class="warn">
              {t('spaces.backup.changed', { count: done.summary.changedCount, names: done.summary.changed.join(', ') })}
            </p>
          {/if}
        {/if}
      </div>
    {/if}
    {#if message}<p class="soft" role="status">{message}</p>{/if}
    {#if failed}<p class="err" role="alert" data-testid="backup-failed">{failed}</p>{/if}

    <OpenBackup disabled={phase !== 'idle'} />
    <!-- Put back on this server when it is new (ESC-78): no terminal for it either. -->
    <ServerRestore {name} disabled={phase !== 'idle'} />
  {/if}
</Group>

<style>
  .intro {
    margin: 0;
    color: var(--soft);
  }
  .confirm {
    display: grid;
    gap: 8px;
    margin-top: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .confirm p,
  .result p {
    margin: 0;
    color: var(--soft);
  }
  .confirm .field {
    max-width: 340px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .run {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 12px;
    color: var(--soft);
    font-variant-numeric: tabular-nums;
  }
  .result {
    display: grid;
    gap: 4px;
    margin: 12px 0;
    overflow-wrap: anywhere;
  }
  .soft {
    margin: 8px 0;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  .confirm .warn,
  .result .warn {
    color: var(--warn-ink);
  }
  .err {
    margin: 8px 0;
    color: var(--del);
  }
</style>

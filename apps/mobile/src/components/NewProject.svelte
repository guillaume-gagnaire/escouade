<script lang="ts">
  // « Nouveau projet », on a server space (MO-10, docs/MOBILE.md § 3.12): which space (« Ce poste » greyed, and why), then
  // from where: « Cloner un dépôt » (the address, the folder under `~/projets` of the server; the clone followed, the
  // sheet may close, the project made once ready) or « Un dossier du serveur » (its folders browsed, one that is a
  // project already greyed). Nothing passes through the phone: the server's git and keys clone.
  import { onMount } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import {
    browse,
    cloneable,
    failureOf,
    folderOf,
    freeColor,
    latestClone,
    making,
    projectFromFolder,
    readProjects,
    reachable,
    sizeOf,
    startClone,
    type Listing,
  } from '../lib/create.svelte';
  import { choose } from '../lib/board.svelte';
  import { closeSheet, goTab } from '../lib/nav.svelte';
  import { phone, pollAll, stateOf } from '../lib/phone-spaces.svelte';
  import CreateScreen from './CreateScreen.svelte';

  let space = $state<string | null>(phone.spaces.find(reachable)?.id ?? null);
  // No server chosen yet (none answered when the screen opened), or the one chosen cut before its clone: the first
  // that answers now.
  $effect(() => {
    const at = phone.spaces.find((s) => s.id === space);
    if (at && reachable(at)) return;
    if (started) return;
    const first = phone.spaces.find(reachable);
    if (first) space = first.id;
  });
  let from = $state<'clone' | 'folder'>('clone');
  let url = $state('');
  let folder = $state('');
  let folderTouched = $state(false);
  let listing = $state<Listing | null>(null);
  let browseError = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  /** The clone started from this sheet (its id), followed in `making`. */
  let started = $state<string | null>(null);

  const chosen = $derived(phone.spaces.find((s) => s.id === space) ?? null);
  const job = $derived(started && space ? (making.clones.find((c) => c.space === space && c.job.id === started)?.job ?? null) : null);
  const named = $derived(folderTouched ? folder : folderOf(url));
  const color = $derived(freeColor(space ? (making.projects[space] ?? []) : []));

  // The space's browser opens where its projects usually go (`~/projets`), for the clone's folder and the folders.
  $effect(() => {
    const s = space;
    listing = null;
    browseError = null;
    if (!s) return;
    browse(s)
      .then((l) => {
        if (space === s) listing = l;
      })
      .catch((e) => {
        if (space === s) browseError = String(e);
      });
  });

  onMount(() => {
    void readProjects();
    // A clone of this phone that still runs on the space: followed here again.
    const last = space ? latestClone(space) : null;
    if (last?.state === 'running') started = last.id;
  });

  async function open(path: string) {
    if (!space) return;
    browseError = null;
    try {
      listing = await browse(space, path);
    } catch (e) {
      browseError = String(e);
    }
  }

  async function clone() {
    if (!space || !listing || busy) return;
    busy = true;
    error = null;
    try {
      const j = await startClone(space, url, listing.path, named, named, color);
      started = j.id;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function fromFolder() {
    if (!space || !listing || busy) return;
    busy = true;
    error = null;
    try {
      const p = await projectFromFolder(space, listing.path, '', color);
      openProject(space, p.id);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function openProject(s: string, project: string) {
    void pollAll();
    choose({ space: s, project });
    goTab('kanban');
  }

  function again() {
    started = null;
    error = null;
  }

  const canClone = $derived(!!chosen && reachable(chosen) && !!listing && cloneable(url) && !!named.trim() && !busy);
  const canFolder = $derived(!!chosen && reachable(chosen) && !!listing && !listing.project && !busy);
  const running = $derived(job?.state === 'running');
</script>

<CreateScreen id="new-project" title={t('mobile.newProject.title')} sub={t('mobile.newProject.sub')}>
  <p class="mk-label" id="np-space">{t('mobile.newProject.where')}</p>
  <div class="mk-rows" role="radiogroup" aria-labelledby="np-space">
    {#each phone.spaces as s (s.id)}
      {@const ok = reachable(s)}
      <button
        type="button"
        role="radio"
        class="mk-choice"
        aria-checked={space === s.id}
        aria-disabled={!ok}
        disabled={running}
        onclick={() => ok && (space = s.id)}
      >
        <SpacePlate name={s.name} here={s.here} size={24} />
        <span class="sn">{s.name}</span>
        {#if s.here}
          <span class="why">{t('mobile.newProject.hereShort')}</span>
        {:else if stateOf(s) !== 'open'}
          <span class="why">{t('mobile.newProject.cut')}</span>
        {/if}
      </button>
    {/each}
  </div>
  {#if phone.spaces.some((s) => s.here)}
    <p class="mk-hint">{t('mobile.newProject.here')}</p>
  {/if}
  {#if !phone.spaces.some(reachable)}
    <p class="mk-err" role="status">{t('mobile.newProject.noServer')}</p>
  {/if}

  {#if chosen && reachable(chosen)}
    <p class="mk-label" id="np-from">{t('mobile.newProject.from')}</p>
    <div class="mk-seg" role="radiogroup" aria-labelledby="np-from">
      <button type="button" role="radio" aria-checked={from === 'clone'} disabled={running} onclick={() => (from = 'clone')}>
        {t('mobile.newProject.clone')}
      </button>
      <button type="button" role="radio" aria-checked={from === 'folder'} disabled={running} onclick={() => (from = 'folder')}>
        {t('mobile.newProject.folder')}
      </button>
    </div>

    {#if from === 'clone'}
      <label class="mk-label" for="np-url">{t('mobile.newProject.url')}</label>
      <input
        id="np-url"
        class="mk-input mono"
        type="url"
        inputmode="url"
        autocapitalize="off"
        autocomplete="off"
        spellcheck="false"
        placeholder="https://github.com/acme/api.git"
        disabled={!!job}
        bind:value={url}
      />
      <p class="mk-hint">{t('mobile.newProject.cloneHint', { space: chosen.name })}</p>
      <label class="mk-label" for="np-folder">{t('mobile.newProject.into')}</label>
      <div class="into">
        <span class="parent"><bdi>{listing ? listing.path.replace(/[/\\]?$/, '/') : '…'}</bdi></span>
        <input
          id="np-folder"
          class="leaf"
          autocapitalize="off"
          autocomplete="off"
          spellcheck="false"
          disabled={!!job}
          value={named}
          oninput={(e) => {
            folderTouched = true;
            folder = e.currentTarget.value;
          }}
        />
      </div>
      {#if job}
        <section class="card" aria-live="polite" aria-labelledby="np-progress">
          <div class="cr">
            <Icon name={job.state === 'failed' ? 'warn' : job.state === 'ready' ? 'check' : 'download'} size={18} />
            <span class="ct" id="np-progress">
              {#if job.state === 'ready'}
                {t('mobile.newProject.ready', { name: job.name, space: chosen.name })}
              {:else if job.state === 'failed'}
                {t('mobile.newProject.failedTitle')}
              {:else}
                {t('mobile.newProject.cloning', { space: chosen.name })}
              {/if}
            </span>
            {#if job.state === 'running'}
              <span class="cn">
                {job.percent} %{#if job.received}&nbsp;· {sizeOf(job.received)}{/if}
              </span>
            {/if}
          </div>
          {#if job.state !== 'failed'}
            <div
              class="bar"
              role="progressbar"
              aria-label={t('mobile.newProject.cloning', { space: chosen.name })}
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={job.percent}
            >
              <span style:transform="scaleX({job.percent / 100})"></span>
            </div>
          {/if}
          {#if job.state === 'running' && job.line}<p class="line">{job.line}</p>{/if}
          {#if job.state === 'running'}
            <p class="mk-hint">{t('mobile.newProject.closeHint')}</p>
          {:else if job.state === 'failed'}
            <p class="mk-err" role="alert">{failureOf(chosen.name, job)}</p>
            {#if job.noAccess && job.error}<p class="line">{job.error}</p>{/if}
          {/if}
        </section>
      {/if}
    {:else}
      <p class="mk-label">{t('mobile.newProject.browse')}</p>
      {#if listing}
        <div class="here-folder">
          <Icon name="folder" size={18} />
          <span class="path"><bdi>{listing.path}</bdi></span>
          {#if listing.branch}<span class="br">{listing.branch}</span>{/if}
        </div>
        {#if listing.project}
          <p class="mk-hint">{t('mobile.newProject.isProject', { name: listing.project })}</p>
        {/if}
        <ul class="mk-rows">
          {#if listing.parent}
            <li>
              <button type="button" class="mk-choice" onclick={() => open(listing!.parent!)}>
                <Icon name="up" size={18} /><span class="sn">{t('mobile.newProject.up')}</span>
              </button>
            </li>
          {/if}
          {#each listing.entries as e (e.path)}
            <li>
              <button type="button" class="mk-choice" onclick={() => open(e.path)} aria-disabled={!!e.project}>
                <Icon name={e.repo ? 'branch' : 'folder'} size={18} />
                <span class="sn">{e.name}</span>
                {#if e.project}<span class="why">{t('mobile.newProject.projectAlready')}</span>
                {:else if e.branch}<span class="why mono">{e.branch}</span>{/if}
              </button>
            </li>
          {/each}
          {#if !listing.entries.length}<li class="mk-hint empty">{t('mobile.newProject.empty')}</li>{/if}
        </ul>
      {:else if browseError}
        <p class="mk-err" role="alert">{browseError}</p>
      {:else}
        <p class="mk-hint">…</p>
      {/if}
    {/if}
  {/if}
  {#if error}<p class="mk-err" role="alert">{error}</p>{/if}

  {#snippet foot()}
    {#if from === 'folder'}
      <button type="button" class="mk-go" disabled={!canFolder} onclick={fromFolder}>{t('mobile.newProject.makeHere')}</button>
    {:else if !job}
      <button type="button" class="mk-go" disabled={!canClone} onclick={clone}>{t('mobile.newProject.cloneGo')}</button>
    {:else if job.state === 'failed'}
      <button type="button" class="mk-second" onclick={closeSheet}>{t('mobile.newProject.close')}</button>
      <button type="button" class="mk-go" onclick={again}>{t('mobile.newProject.retry')}</button>
    {:else}
      <button type="button" class="mk-second" onclick={closeSheet}>{t('mobile.newProject.close')}</button>
      <button
        type="button"
        class="mk-go"
        disabled={job.state !== 'ready' || !job.projectId}
        onclick={() => space && job.projectId && openProject(space, job.projectId)}
      >
        {t('mobile.newProject.open')}
      </button>
    {/if}
  {/snippet}
</CreateScreen>

<style>
  .empty {
    padding: 12px var(--gut);
  }
  .sn {
    font-weight: 620;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .why {
    margin-left: auto;
    font-size: var(--small);
    color: var(--muted);
    font-weight: 500;
    flex: none;
  }
  .mono,
  .line,
  .parent,
  .leaf,
  .path,
  .br {
    font-family: var(--mono);
  }
  .into {
    display: flex;
    align-items: center;
    min-height: calc(var(--target) + 8px);
    padding: 0 0 0 14px;
    border-radius: var(--r-b);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 14px;
  }
  .parent {
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
    max-width: 60%;
    flex: none;
  }
  .leaf {
    flex: 1;
    min-width: 0;
    align-self: stretch;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: 14px;
    padding: 0 14px 0 4px;
  }
  .leaf:focus-visible {
    outline: none;
  }
  .into:focus-within {
    box-shadow: inset 0 0 0 1px var(--teal-ink);
  }
  .card {
    margin-top: 8px;
    padding: 12px 14px;
    border-radius: var(--r-b);
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line-2);
    display: grid;
    gap: 8px;
  }
  .cr {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .ct {
    flex: 1;
    min-width: 0;
    font-weight: 650;
  }
  .cn {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    flex: none;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: rgba(var(--fg-rgb), 0.08);
    overflow: hidden;
  }
  /* Grown by a transform, never by its width: no layout at each share received. */
  .bar span {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 3px;
    background: var(--add);
    transform-origin: left;
    transition: transform 0.3s var(--ease);
  }
  .line {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .here-folder {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--soft);
    font-size: 13px;
    min-width: 0;
  }
  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .br {
    color: var(--muted);
    flex: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span {
      transition: none;
    }
  }
</style>

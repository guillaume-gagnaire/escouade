<script lang="ts">
  // « Nouvel agent » (MO-10, docs/MOBILE.md § 3.12): its project, with its space; its first message, typed or dictated
  // (the system's dictation, M9), a file joined; « Comment » folded on what the project does by habit (the harness, the
  // model and effort, its worktree, its permission mode), never Bypass (chosen at the computer); « Lancer l'agent » under
  // the system's lock (M3). Its permissions come back to the phone as the others'.
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import type { Attachment } from '$shared/lib/types';
  import { onMount } from 'svelte';
  import {
    agentProjects,
    fileAttachment,
    habitsOf,
    launchAgent,
    making,
    MAX_FIRST,
    readProjects,
    type AgentHabits,
  } from '../lib/create.svelte';
  import { goTab, openTalk } from '../lib/nav.svelte';
  import { phone, pollAll } from '../lib/phone-spaces.svelte';
  import { photoAttachment } from '../lib/voice';
  import CreateScreen from './CreateScreen.svelte';
  import Mic from './Mic.svelte';

  const options = $derived(agentProjects(phone.spaces, making.projects));

  // The spaces' projects, read now and every few seconds while the screen is open (a space may answer later).
  onMount(() => {
    void readProjects();
    const timer = setInterval(() => void readProjects(), 3000);
    return () => clearInterval(timer);
  });
  /** The project chosen: `<space>/<project>`. */
  let picked = $state<string | null>(null);
  const current = $derived(options.find((o) => `${o.space.id}/${o.project.id}` === picked) ?? options[0] ?? null);
  let choosing = $state(false);
  let text = $state('');
  let file = $state<Attachment | null>(null);
  let fileError = $state<string | null>(null);
  let habits = $state<AgentHabits | null>(null);
  let habitsError = $state<string | null>(null);
  let how = $state(false);
  let isolated = $state(true);
  let mode = $state('default');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let input = $state<HTMLInputElement>();

  // The habits of the project chosen, read again at each choice.
  $effect(() => {
    const c = current;
    habits = null;
    habitsError = null;
    if (!c) return;
    const key = `${c.space.id}/${c.project.id}`;
    habitsOf(c.space.id, c.project.id)
      .then((h) => {
        if (current && `${current.space.id}/${current.project.id}` !== key) return;
        habits = h;
        isolated = h.isolated;
        mode = h.mode;
      })
      .catch((e) => {
        habitsError = String(e);
      });
  });

  function pick(key: string) {
    picked = key;
    choosing = false;
  }

  async function join(e: Event & { currentTarget: HTMLInputElement }) {
    const f = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!f) return;
    fileError = null;
    const a = await fileAttachment(f, photoAttachment);
    if (typeof a === 'string') fileError = a;
    else file = a;
  }

  const MODES = ['plan', 'default', 'acceptEdits', 'auto'] as const;
  const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'] as const;
  const isOf = <T extends string>(list: readonly T[], v: string): v is T => (list as readonly string[]).includes(v);
  const modeLabel = (m: string) => (isOf(MODES, m) ? t(`composer.mode.${m}.label`) : m);
  const effortLabel = (e: string) =>
    isOf(EFFORTS, e) ? t('mobile.newAgent.effort', { effort: t(`composer.effort.${e}.label`).toLowerCase() }) : '';
  const howLine = $derived(
    habits
      ? [habits.harness, habits.model, effortLabel(habits.effort), isolated ? t('mobile.newAgent.worktree') : null, modeLabel(mode)]
          .filter(Boolean)
          .join(' · ')
      : '',
  );
  const count = $derived([...text].length);
  const canLaunch = $derived(!!current && !!habits && !habits.refused && !!text.trim() && count <= MAX_FIRST && !busy);

  async function launch() {
    if (!current || !canLaunch) return;
    busy = true;
    error = null;
    try {
      const r = await launchAgent(current.space, current.project, text, file ? [file] : [], isolated, mode);
      if (r !== 'cancelled') {
        void pollAll();
        // Its conversation opened at once, over the tab « Agents » (ESC-7): it stays open even if the agent stops.
        goTab('agents');
        openTalk(current.space.id, r.id, r.name);
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<CreateScreen
  id="new-agent"
  title={t('mobile.newAgent.title')}
  sub={current ? `${current.space.name} · ${current.project.name}` : t('mobile.newAgent.sub')}
>
  <p class="mk-label" id="na-project">{t('mobile.newAgent.project')}</p>
  {#if current}
    <div class="mk-rows">
      <button
        type="button"
        class="mk-choice"
        aria-expanded={choosing}
        aria-labelledby="na-project na-current"
        onclick={() => (choosing = !choosing)}
      >
        <SpacePlate name={current.space.name} here={current.space.here} size={24} />
        <i class="dot" style:background={current.project.color} aria-hidden="true"></i>
        <span class="sn" id="na-current">{current.project.name}</span>
        <span class="sp">{current.space.name}</span>
        <Icon name={choosing ? 'up' : 'down'} size={16} />
      </button>
    </div>
    {#if choosing}
      <ul class="mk-rows pick">
        {#each options as o (`${o.space.id}/${o.project.id}`)}
          {@const key = `${o.space.id}/${o.project.id}`}
          <li>
            <button
              type="button"
              class="mk-choice"
              aria-pressed={key === `${current.space.id}/${current.project.id}`}
              onclick={() => pick(key)}
            >
              <SpacePlate name={o.space.name} here={o.space.here} size={22} />
              <i class="dot" style:background={o.project.color} aria-hidden="true"></i>
              <span class="sn">{o.project.name}</span>
              <span class="sp">{o.space.name}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <p class="mk-err" role="status">{t('mobile.newAgent.noProject')}</p>
  {/if}

  <label class="mk-label" for="na-text">{t('mobile.newAgent.first')}</label>
  <div class="msg">
    <textarea id="na-text" rows="5" maxlength={MAX_FIRST} placeholder={t('mobile.newAgent.placeholder')} bind:value={text}></textarea>
    {#if file}
      <div class="chip">
        <Icon name={file.mediaType.startsWith('image/') ? 'image' : 'file'} size={16} />
        <span class="fn">{file.name}</span>
        <button type="button" class="x" aria-label={t('mobile.newAgent.unjoin', { name: file.name })} onclick={() => (file = null)}>
          <Icon name="close" size={14} />
        </button>
      </div>
    {/if}
    <div class="tools">
      <button type="button" class="tool" onclick={() => input?.click()}><Icon name="clip" size={18} />{t('mobile.newAgent.join')}</button>
      <input
        bind:this={input}
        class="hidden"
        type="file"
        accept="image/*,application/pdf,text/*,.md,.txt,.csv,.json,.log,.yml,.yaml,.toml"
        onchange={join}
      />
      <span class="dict"><Mic onHeard={(heard) => (text = text.trim() ? `${text.trimEnd()} ${heard}` : heard)} /></span>
      <span class="count" class:over={count > MAX_FIRST}>{count} / {MAX_FIRST}</span>
    </div>
  </div>
  {#if fileError}<p class="mk-err" role="alert">{fileError}</p>{/if}

  <button type="button" class="how" aria-expanded={how} aria-controls="na-how" onclick={() => (how = !how)}>
    <span class="ht">{t('mobile.newAgent.how')}</span>
    <span class="hl">{howLine}</span>
    <Icon name={how ? 'up' : 'down'} size={16} />
  </button>
  {#if how && habits}
    <div id="na-how" class="howbox">
      <div class="row">
        <Icon name="sparkle" size={18} />
        <span class="rl">{t('mobile.newAgent.model')}</span>
        <span class="rv">{habits.harness} · {habits.model} · {effortLabel(habits.effort)}</span>
      </div>
      <label class="row">
        <Icon name="branch" size={18} />
        <span class="rl">{t('mobile.newAgent.inWorktree')}</span>
        <input type="checkbox" role="switch" class="sw" bind:checked={isolated} />
      </label>
      <label class="row">
        <Icon name="shield" size={18} />
        <span class="rl">{t('mobile.newAgent.permissions')}</span>
        <select class="sel" bind:value={mode}>
          {#each habits.modes as m (m)}
            <option value={m}>{modeLabel(m)}</option>
          {/each}
        </select>
      </label>
      <p class="mk-hint">{t('mobile.newAgent.howHint', { space: current?.space.name ?? '' })}</p>
    </div>
  {/if}
  {#if habits?.refused}<p class="mk-err" role="alert">{habits.refused}</p>{/if}
  {#if habitsError}<p class="mk-err" role="alert">{habitsError}</p>{/if}
  {#if error}<p class="mk-err" role="alert">{error}</p>{/if}

  {#snippet foot()}
    <button type="button" class="mk-go" disabled={!canLaunch} onclick={launch}>
      <Icon name="play" size={18} />{t('mobile.newAgent.launch')}
    </button>
  {/snippet}
</CreateScreen>

<style>
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .sn {
    font-weight: 650;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sp {
    margin-left: auto;
    color: var(--muted);
    flex: none;
  }
  /* The projects, under the one chosen: a step in, as a list under its row. */
  .pick {
    box-shadow: none;
  }
  .pick :global(.mk-choice) {
    padding-left: calc(var(--gut) + 14px);
  }
  .pick :global(.mk-choice:not([aria-pressed='true'])) {
    background: rgba(var(--fg-rgb), 0.02);
  }
  .msg {
    border-radius: var(--r-b);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    padding: 10px 12px 6px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
  }
  .msg:focus-within {
    box-shadow:
      inset 0 0 0 1px color-mix(in oklch, var(--p) 60%, transparent),
      0 0 0 3px color-mix(in oklch, var(--p) 14%, transparent);
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    min-height: 110px;
    border: 0;
    resize: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 16px;
    line-height: 1.45;
  }
  textarea:focus-visible {
    outline: none;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--target);
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--soft);
    font: inherit;
    font-weight: 620;
    cursor: pointer;
  }
  .hidden {
    display: none;
  }
  .count {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--small);
    font-variant-numeric: tabular-nums;
  }
  .count.over {
    color: var(--del);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    justify-self: start;
    max-width: 100%;
    padding: 4px 4px 4px 10px;
    border-radius: 999px;
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: var(--small);
  }
  .fn {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .x {
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  /* « Comment »: a group label in small capitals, what the project does by habit beside it, folded. */
  .how {
    margin: 10px calc(-1 * var(--gut)) 0;
    padding: 0 var(--gut);
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--target);
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .how:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: -2px;
  }
  .ht {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--muted);
    flex: none;
  }
  .hl {
    flex: 1;
    min-width: 0;
    color: var(--soft);
    font-size: var(--small);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Its rows the whole width, in fixed columns: the icon, the setting, its value or its switch. */
  .howbox {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    margin: 0 calc(-1 * var(--gut));
    box-shadow: inset 0 1px 0 var(--line);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: calc(var(--target) + 8px);
    padding: 4px var(--gut);
    box-shadow: inset 0 -1px 0 var(--line);
    color: var(--text);
  }
  .row > :global(svg) {
    flex: none;
    color: var(--muted);
  }
  .howbox .mk-hint {
    padding: 10px var(--gut) 0;
  }
  .rl {
    flex: none;
  }
  .rv {
    margin-left: auto;
    color: var(--muted);
    text-align: right;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sel {
    margin-left: auto;
    min-height: var(--target);
    max-width: 60%;
    border: 0;
    background: transparent;
    color: var(--soft);
    font: inherit;
    text-align: right;
  }
  .sw {
    margin-left: auto;
    appearance: none;
    width: 50px;
    height: 30px;
    border-radius: 15px;
    background: rgba(var(--fg-rgb), 0.14);
    position: relative;
    cursor: pointer;
    flex: none;
  }
  .sw::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--knob);
    box-shadow: 0 1px 2px var(--scrim);
    transition: transform 0.18s var(--ease);
  }
  .sw:checked {
    background: var(--switch-on);
  }
  .sw:checked::after {
    transform: translateX(20px);
  }
  .sw:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .sw::after {
      transition: none;
    }
  }
</style>

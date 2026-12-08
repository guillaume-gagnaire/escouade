<script lang="ts">
  // « Nouveau ticket » (MO-11, docs/MOBILE.md § 3.12, capture b-ticket-dicte): a full screen, « Annuler » at the top, the
  // project, its space and its column under the title (touched: the projects); the system's dictation live (its
  // microphone, what it hears, the phrase under way paler), the title and the criteria drawn from it, to read again and
  // correct; « Créer dans À faire » and « Créer et lancer » (under the lock) at the bottom. The system's back closes it.
  import { onDestroy, onMount, tick } from 'svelte';
  import Icon from '$shared/components/Icon.svelte';
  import SpacePlate from '$shared/components/servers/SpacePlate.svelte';
  import { t } from '$shared/lib/i18n';
  import { kanban, readProjects } from '../lib/board.svelte';
  import { closeSheet } from '../lib/nav.svelte';
  import {
    addCriterion,
    begin,
    create,
    current,
    defaultChoice,
    heardNow,
    leave,
    listen,
    ready,
    removeCriterion,
    setCriterion,
    setTitle,
    stopListening,
    ticket,
  } from '../lib/newticket.svelte';
  import { phone } from '../lib/phone-spaces.svelte';
  import { serves } from '$shared/lib/connection.svelte';

  let screen = $state<HTMLElement>();
  let picking = $state(false);
  let now = $state(Date.now());
  const shown = $derived.by(() => {
    void ticket.said;
    void ticket.partial;
    void ticket.title;
    void ticket.criteria;
    return current();
  });
  const can = $derived.by(() => {
    void shown;
    void ticket.choice;
    void ticket.busy;
    return ready();
  });
  const space = $derived(phone.spaces.find((s) => s.id === ticket.choice?.space) ?? null);
  const project = $derived(
    ticket.choice ? (kanban.lists[ticket.choice.space]?.find((p) => p.id === ticket.choice?.project) ?? null) : null,
  );
  // The spaces a ticket is made in: those with projects that serve its creation (ESC-834).
  const spaces = $derived(phone.spaces.filter((s) => kanban.lists[s.id]?.length && serves(s.conn, 'ticket_create')));
  const column = $derived(t('board.columns.todo'));
  const elapsed = $derived(ticket.listening ? Math.max(0, Math.floor((now - ticket.since) / 1000)) : 0);
  const clock = $derived(`${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, '0')}`);
  // The criteria as the screen lists them: corrected by hand, else drawn from what is said.
  const criteria = $derived(ticket.criteria ?? shown.criteria);

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    begin();
    screen?.focus();
    // The projects, when the Kanban has not read them yet: asked again while none is chosen (the spaces still
    // connecting).
    const find = () => {
      if (!ticket.choice)
        void readProjects().then(() => {
          if (!ticket.choice) ticket.choice = defaultChoice();
        });
    };
    find();
    const projectsTimer = setInterval(find, 1500);
    const clockTimer = setInterval(() => (now = Date.now()), 500);
    return () => {
      clearInterval(projectsTimer);
      clearInterval(clockTimer);
      before?.focus?.();
    };
  });
  onDestroy(leave);

  /** A name kept on one line: the subtitle breaks between its parts, never inside « À faire ». */
  const whole = (s: string): string => s.replace(/ /g, String.fromCharCode(160));

  /** A criterion's field as tall as its text: a long criterion is read whole. */
  function grow(el: HTMLTextAreaElement, _value: string) {
    const fit = () => {
      el.style.height = 'auto';
      el.style.height = `${el.scrollHeight}px`;
    };
    fit();
    return { update: fit };
  }

  function pick(spaceId: string, projectId: string) {
    ticket.choice = { space: spaceId, project: projectId };
    picking = false;
  }

  async function add() {
    addCriterion();
    await tick();
    const inputs = screen?.querySelectorAll<HTMLTextAreaElement>('.crit textarea');
    inputs?.[inputs.length - 1]?.focus();
  }

  function cancel() {
    leave();
    closeSheet();
  }
</script>

<div
  class="screen"
  role="dialog"
  aria-modal="true"
  aria-labelledby="ticket-title"
  tabindex="-1"
  bind:this={screen}
  onkeydown={(e) => e.key === 'Escape' && (picking ? (picking = false) : cancel())}
>
  <div class="nav">
    <button type="button" class="link" onclick={cancel}>{t('mobile.ticket.cancel')}</button>
    <div class="ttl">
      <h2 id="ticket-title">{t('mobile.ticket.title')}</h2>
      {#if ticket.choice && space && project}
        <button
          type="button"
          class="where"
          aria-expanded={picking}
          aria-label={t('mobile.ticket.whereLabel', { space: space.name, project: project.name, column })}
          onclick={() => (picking = !picking)}
        >
          {t('mobile.ticket.where', { space: whole(space.name), project: whole(project.name), column: whole(column) })}<Icon
            name="down"
            size={14}
          />
        </button>
      {:else}
        <span class="where">{t('mobile.ticket.noProject')}</span>
      {/if}
    </div>
    <span class="pad" aria-hidden="true"></span>
  </div>

  {#if picking}
    <div class="body picker">
      <h3 class="lab">{t('mobile.ticket.projects')}</h3>
      {#each spaces as s (s.id)}
        <h4><SpacePlate name={s.name} here={s.here} size={20} />{s.name}</h4>
        <ul>
          {#each kanban.lists[s.id] as p (p.id)}
            {@const chosen = ticket.choice?.space === s.id && ticket.choice?.project === p.id}
            <li>
              <button type="button" aria-current={chosen ? 'true' : undefined} onclick={() => pick(s.id, p.id)}>
                <i class="dot" style:background={p.color} aria-hidden="true"></i>
                <span class="nm">{p.name}</span>
                {#if chosen}<Icon name="check" size={18} />{/if}
              </button>
            </li>
          {/each}
        </ul>
      {/each}
    </div>
  {:else}
    <div class="body">
      <section class="dict" class:on={ticket.listening} aria-label={t('mobile.ticket.dictation')}>
        <div class="live">
          {#if ticket.listening}
            <button type="button" class="mic on" aria-label={t('mobile.ticket.stop')} onclick={() => void stopListening()}>
              <Icon name="stop" size={20} />
            </button>
            <span class="wave" aria-hidden="true">
              {#each Array.from({ length: 24 }, (_, i) => i) as i (i)}<i style:--d="{(i * 137) % 900}ms"></i>{/each}
            </span>
            <span class="time" aria-label={t('mobile.ticket.listening')}>{clock}</span>
          {:else}
            <button type="button" class="mic" aria-label={t('mobile.ticket.dictate')} onclick={() => void listen()}>
              <Icon name="mic" size={22} />
            </button>
            <span class="go">{ticket.said ? t('mobile.ticket.dictateMore') : t('mobile.ticket.dictate')}</span>
          {/if}
        </div>
        {#if ticket.listening}
          <p class="said" aria-live="polite">
            {ticket.said}{#if ticket.partial}{ticket.said ? ' ' : ''}<span class="tail">{ticket.partial}…</span>{/if}
            {#if !heardNow()}<span class="tail">{t('mobile.ticket.speak')}</span>{/if}
          </p>
        {:else}
          <label class="sr" for="ticket-said">{t('mobile.ticket.saidLabel')}</label>
          <textarea
            id="ticket-said"
            rows="4"
            placeholder={t('mobile.ticket.saidPlaceholder')}
            value={ticket.said}
            oninput={(e) => (ticket.said = e.currentTarget.value)}></textarea>
        {/if}
        <span class="fine">{ticket.noDictation ? t('mobile.ticket.noDictation') : t('mobile.ticket.hint')}</span>
      </section>

      <div class="grp">
        <label class="lab" for="ticket-name">{t('mobile.ticket.titleLabel')}</label>
        <input
          id="ticket-name"
          class="box"
          type="text"
          autocomplete="off"
          value={ticket.title ?? shown.title}
          oninput={(e) => setTitle(e.currentTarget.value)}
        />
      </div>

      <div class="grp">
        <h3 class="lab" id="crit-label">{t('mobile.ticket.criteriaLabel')}</h3>
        {#if criteria.length}
          <ul class="crit" aria-labelledby="crit-label">
            {#each criteria as c, i (i)}
              <li>
                <Icon name="circle" size={16} />
                <textarea
                  class="ct"
                  rows="1"
                  autocomplete="off"
                  aria-label={t('mobile.ticket.criterionLabel', { n: i + 1 })}
                  value={c}
                  use:grow={c}
                  onkeydown={(e) => e.key === 'Enter' && e.preventDefault()}
                  oninput={(e) => setCriterion(i, e.currentTarget.value.replace(/\n/g, ' '))}></textarea>
                <button
                  type="button"
                  class="rm"
                  aria-label={t('mobile.ticket.removeCriterion', { n: i + 1 })}
                  onclick={() => removeCriterion(i)}
                >
                  <Icon name="close" size={16} />
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="fine">{t('mobile.ticket.noCriteria')}</p>
        {/if}
        <button type="button" class="more" onclick={add}><Icon name="plus" size={16} />{t('mobile.ticket.addCriterion')}</button>
        <span class="fine">{t('mobile.ticket.review')}</span>
      </div>
      {#if ticket.error}<p class="err" role="alert">{ticket.error}</p>{/if}
    </div>
    <div class="foot">
      <button type="button" class="act" disabled={!can} onclick={() => void create(false)}>
        {ticket.busy === 'create' ? t('mobile.ticket.creating') : t('mobile.ticket.create', { column })}
      </button>
      <button type="button" class="act pri" disabled={!can} onclick={() => void create(true)}>
        <Icon name="play" size={18} />{ticket.busy === 'launch' ? t('mobile.ticket.creating') : t('mobile.ticket.launch')}
      </button>
    </div>
  {/if}
</div>

<style>
  .screen {
    position: fixed;
    inset: 0;
    z-index: 11;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    outline: none;
  }
  .nav {
    flex: none;
    display: grid;
    grid-template-columns: minmax(72px, auto) minmax(0, 1fr) minmax(72px, auto);
    align-items: center;
    gap: 6px;
    padding: calc(6px + var(--safe-top)) calc(var(--gut) + var(--safe-right)) 8px calc(var(--gut) + var(--safe-left));
  }
  .link {
    justify-self: start;
    min-height: var(--target);
    padding: 0 12px;
    margin-left: -12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--soft);
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .ttl {
    display: grid;
    justify-items: center;
    min-width: 0;
    text-align: center;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 680;
    letter-spacing: -0.01em;
  }
  .where {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    min-height: 28px;
    padding: 0 6px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font-size: var(--small);
    text-align: center;
    cursor: pointer;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 4px calc(var(--gut) + var(--safe-right)) 16px calc(var(--gut) + var(--safe-left));
  }
  .dict {
    display: grid;
    gap: 10px;
    padding: 14px;
    border-radius: var(--r-l);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .live {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: var(--target);
  }
  .mic {
    flex: none;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(var(--fg-rgb), 0.08);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    cursor: pointer;
  }
  .mic.on {
    background: var(--del);
    box-shadow: 0 0 0 6px color-mix(in oklch, var(--del) 22%, transparent);
    color: #fff;
  }
  .go {
    color: var(--soft);
    font-weight: 600;
  }
  .wave {
    flex: 1;
    min-width: 0;
    height: 28px;
    display: flex;
    align-items: center;
    gap: 3px;
    overflow: hidden;
  }
  .wave i {
    flex: none;
    width: 3px;
    height: 6px;
    border-radius: 2px;
    background: var(--soft);
    opacity: 0.8;
    animation: hear 900ms ease-in-out var(--d) infinite alternate;
  }
  @keyframes hear {
    to {
      height: 24px;
    }
  }
  .time {
    flex: none;
    font-size: var(--small);
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .said {
    margin: 0;
    min-height: 3em;
    font-size: 16px;
    line-height: 1.5;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .tail {
    color: var(--muted);
  }
  textarea,
  .box,
  .crit .ct {
    width: 100%;
    box-sizing: border-box;
    border: 0;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: inherit;
    font-size: 16px;
  }
  textarea {
    min-height: calc(3 * 1.5em + 20px);
    padding: 10px 12px;
    line-height: 1.5;
    resize: none;
  }
  .box {
    min-height: var(--target);
    padding: 0 12px;
  }
  textarea:focus-visible,
  .box:focus-visible,
  .crit .ct:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .grp {
    display: grid;
    gap: 8px;
    min-width: 0;
  }
  .lab {
    margin: 0;
    font-size: var(--small);
    font-weight: 650;
    color: var(--muted);
  }
  .crit {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .crit li {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) var(--target);
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }
  .crit .ct {
    display: block;
    min-height: var(--target);
    padding: 11px 10px;
    font-size: 15px;
    line-height: 1.4;
    overflow: hidden;
  }
  .rm {
    width: var(--target);
    height: var(--target);
    border: 0;
    border-radius: var(--r-m);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .more {
    justify-self: start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--target);
    padding: 0 12px;
    margin-left: -12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--p-ink);
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  .fine {
    margin: 0;
    font-size: var(--small);
    line-height: 1.45;
    color: var(--muted);
  }
  .err {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--r-m);
    background: color-mix(in oklch, var(--del) 12%, transparent);
    color: var(--text);
    font-size: var(--small);
  }
  .foot {
    flex: none;
    display: flex;
    gap: 8px;
    padding: 10px calc(var(--gut) + var(--safe-right)) calc(10px + var(--safe-bottom)) calc(var(--gut) + var(--safe-left));
    background: var(--panel);
    box-shadow: inset 0 1px 0 var(--line);
  }
  .act {
    flex: 1;
    min-width: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: calc(var(--target) + 4px);
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-m);
    background: rgba(var(--fg-rgb), 0.06);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font-size: var(--body);
    font-weight: 620;
    cursor: pointer;
  }
  .act.pri {
    background: var(--primary);
    box-shadow: inset 0 -1px 0 rgba(0, 0, 0, 0.18);
    color: var(--on-primary);
  }
  .act:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .picker h4 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 4px 0 0;
    font-size: var(--small);
    font-weight: 650;
    color: var(--soft);
  }
  .picker ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }
  .picker li button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--target);
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-m);
    background: transparent;
    color: var(--text);
    font-size: var(--body);
    text-align: left;
    cursor: pointer;
  }
  .picker li button[aria-current='true'] {
    background: rgba(var(--fg-rgb), 0.05);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex: none;
  }
  .nm {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  @media (prefers-reduced-motion: reduce) {
    .wave i {
      animation: none;
      height: 14px;
    }
  }
</style>

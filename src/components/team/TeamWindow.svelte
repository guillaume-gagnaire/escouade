<script lang="ts">
  // The window of the team (TU-5, docs/TEAM-UX.md § 1 and § 3 C): four tabs — Membres, Projets, Réglages and, for the
  // administrators alone, Administration. A tab can show one of the full screens of before in its place (the history of
  // the settings, the plugins, the Overseer, the costs…), with « Retour » to the tab. A team whose server showed an
  // alarm shows only the alarm; a team not entered yet, the six words of its request; a team of protocol 1 left on this
  // device (MT-3), or one left, erased (MT-4) or this device is no longer
  // in (ESC-914), only that it is to remove.
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { placeOf, tabsOf, waitingOf, type AdminPart, type Sub, type Tab } from '../../lib/team-window';
  import { isAsking } from '../../lib/team-entry';
  import { errorText, teams, teamsApi, type TeamView } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';
  import ForkAlarm from './ForkAlarm.svelte';
  import EntryWaiting from './EntryWaiting.svelte';
  import SixWords from './SixWords.svelte';
  import TeamAdmin from './TeamAdmin.svelte';
  import TeamAudit from './TeamAudit.svelte';
  import TeamBreakers from './TeamBreakers.svelte';
  import TeamCosts from './TeamCosts.svelte';
  import TeamMembers from './TeamMembers.svelte';
  import TeamOverseer from './TeamOverseer.svelte';
  import TeamPlugins from './TeamPlugins.svelte';
  import TeamProjects from './TeamProjects.svelte';
  import TeamSettings from './TeamSettings.svelte';
  import TeamSettingsRead from './TeamSettingsRead.svelte';
  import type { TeamStep } from './TeamModal.svelte';

  let {
    team,
    step = 'home',
    onstep,
    onwords,
  }: {
    team: TeamView;
    /** The step the window was opened at: its tab and its screen. */
    step?: string;
    onstep: (step: TeamStep, team?: string) => void;
    onwords: (words: string[]) => void;
  } = $props();

  const first = untrack(() => placeOf(step, team.role === 'admin'));
  let tab = $state<Tab>(first.tab);
  let sub = $state<Sub | null>(first.sub);
  let part = $state<AdminPart>(first.part ?? 'costs');

  const tabs = $derived(tabsOf(team));
  // A member who was an administrator: « Administration » goes, and with it the tab.
  $effect(() => {
    if (!tabs.includes(tab)) untrack(() => ((tab = 'members'), (sub = null)));
  });

  const waiting = $derived(waitingOf(team));
  const tabEls: Record<string, HTMLButtonElement | undefined> = $state({});

  function choose(next: Tab) {
    tab = next;
    sub = null;
  }

  function onTabKey(e: KeyboardEvent, i: number) {
    const to =
      e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? tabs.length - 1 : null;
    if (to === null) return;
    e.preventDefault();
    const next = tabs[(to + tabs.length) % tabs.length];
    choose(next);
    tabEls[next]?.focus();
  }

  const subTitle = (s: Sub) =>
    s === 'history'
      ? t('team.title.settings')
      : s === 'plugins'
        ? t('teamPlugins.title')
        : s === 'overseer'
          ? t('teamOverseer.title')
          : s === 'costs'
            ? t('teamCosts.title')
            : s === 'audit'
              ? t('teamAudit.machine.title')
              : t('team.title.breakers');

  let busy = $state(false);
  let failure = $state('');
  let forgetting = $state(false);
  async function act(f: () => Promise<void>) {
    busy = true;
    failure = '';
    try {
      await f();
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
  const sync = () => act(async () => teams.put(await teamsApi.sync(team.id)));
  const forget = () =>
    act(async () => {
      await teamsApi.forget(team.id);
      forgetting = false;
      await teams.load();
      onstep('home');
    });
</script>

{#snippet forgetConfirm()}
  {#if forgetting}
    <div class="confirm" role="alertdialog" aria-label={t('team.card.forget')}>
      <p>{t('team.card.forgetConfirm', { name: team.name })}</p>
      <div class="acts">
        <button class="btn ghost" onclick={() => (forgetting = false)}>{t('common.cancel')}</button>
        <button class="btn danger" disabled={busy} onclick={forget}>{t('team.card.forget')}</button>
      </div>
    </div>
  {/if}
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
{/snippet}

{#if team.legacy}
  <section class="pane" aria-label={team.name} data-testid="team-window">
    <p class="note" data-testid="team-legacy">{t('team.card.legacy')}</p>
    <div class="acts">
      <button class="btn ghost" onclick={() => (forgetting = true)}>{t('team.card.forget')}</button>
    </div>
    {@render forgetConfirm()}
  </section>
{:else if team.ended}
  <section class="pane" aria-label={team.name} data-testid="team-window">
    <p class="note" data-testid="team-ended">
      {t(`team.card.${team.ended}`, { name: team.name, server: team.server })}
    </p>
    <div class="acts">
      <button class="btn ghost" onclick={() => (forgetting = true)}>{t('team.card.forget')}</button>
    </div>
    {@render forgetConfirm()}
  </section>
{:else if team.alarm}
  <section class="pane" aria-label={team.name} data-testid="team-window">
    <ForkAlarm {team} {busy} onretry={sync} onforget={() => (forgetting = true)} onrecover={() => onstep('recover', team.id)} />
    {@render forgetConfirm()}
  </section>
{:else if isAsking(team)}
  <!-- Asked by the team code (MT-6): the same wait as under its server in Réglages › Serveurs. -->
  <section class="pane" aria-label={team.name} data-testid="team-window">
    <EntryWaiting {team} onover={() => teams.load()} onopen={() => {}} />
  </section>
{:else if !team.joined}
  <section class="pane" aria-label={team.name} data-testid="team-window">
    <p class="note">{t('team.card.waitingLead')}</p>
    {#if team.joinWords?.length}
      <SixWords words={team.joinWords} label={t('team.admit.joinWords')} hint={t('team.admit.joinWordsHint')} />
    {/if}
    <SixWords words={team.fingerprint} label={t('team.card.fingerprint')} />
    <div class="acts">
      <button class="btn ghost" disabled={busy} onclick={sync}>{t('team.card.sync')}</button>
      <button class="btn ghost" onclick={() => (forgetting = true)}>{t('team.card.forget')}</button>
    </div>
    {@render forgetConfirm()}
  </section>
{:else}
  <div class="window" data-testid="team-window">
    <div class="tabs" role="tablist" aria-label={t('teamWindow.tabs.label')}>
      {#each tabs as x, i (x)}
        <button
          bind:this={tabEls[x]}
          role="tab"
          id="team-tab-{x}"
          aria-selected={tab === x}
          aria-controls="team-panel"
          tabindex={tab === x ? 0 : -1}
          onclick={() => choose(x)}
          onkeydown={(e) => onTabKey(e, i)}
        >
          {t(`teamWindow.tabs.${x}`)}{#if x === 'members' && waiting}<span
              class="pill"
              aria-label={t('teamWindow.tile.waiting', { count: waiting })}
            >
              {waiting}
            </span>{/if}
        </button>
      {/each}
    </div>
    <div class="panel" id="team-panel" role="tabpanel" aria-labelledby="team-tab-{tab}" tabindex="-1">
      {#if sub}
        <div class="sub">
          <button class="btn ghost back" onclick={() => (sub = null)}><Icon name="left" size={13} />{t('teamWindow.back')}</button>
          <h3>{subTitle(sub)}</h3>
        </div>
        {#if sub === 'history'}
          <TeamSettings teamId={team.id} />
        {:else if sub === 'plugins'}
          <TeamPlugins teamId={team.id} />
        {:else if sub === 'overseer'}
          <TeamOverseer teamId={team.id} />
        {:else if sub === 'costs'}
          <TeamCosts teamId={team.id} />
        {:else if sub === 'audit'}
          <TeamAudit teamId={team.id} />
        {:else}
          <TeamBreakers teamId={team.id} />
        {/if}
      {:else if tab === 'members'}
        <TeamMembers
          {team}
          oninvite={() => onstep('invite', team.id)}
          ondevice={() => onstep('device', team.id)}
          onenroll={() => onstep('machine', team.id)}
          onforgotten={() => onstep('home')}
          {onwords}
        />
      {:else if tab === 'projects'}
        <TeamProjects teamId={team.id} />
        <button class="entry" onclick={() => (sub = 'overseer')}>
          <Icon name="team" size={15} />
          <span class="etx">
            <span class="ti">{t('teamWindow.projects.overseer')}</span><span class="de">{t('teamWindow.projects.overseerHint')}</span>
          </span>
          <Icon name="right" size={12} />
        </button>
        <p class="hint"><Icon name="info" size={12} />{t('teamWindow.projects.shareHint')}</p>
      {:else if tab === 'settings'}
        <TeamSettingsRead teamId={team.id} admin={team.role === 'admin'} onsub={(s) => (sub = s)} />
      {:else}
        <TeamAdmin {team} {part} onpart={(p) => (part = p)} {onwords} />
      {/if}
    </div>
  </div>
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px 20px 20px;
    overflow: auto;
  }
  .window {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
  }
  .tabs {
    flex: none;
    display: flex;
    gap: 4px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
  }
  /* off-scale: an underlined tab, as tall as its strip, its line on the strip's own. */
  .tabs button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    font-weight: 580;
    cursor: pointer;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected='true'] {
    color: var(--text);
  }
  /* off-scale: the line under the chosen tab, not a button. */
  .tabs button[aria-selected='true']::after {
    content: '';
    position: absolute;
    right: 8px;
    bottom: -1px;
    left: 8px;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: var(--text);
  }
  .tabs button:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: -4px;
    border-radius: 8px;
  }
  .pill {
    display: inline-grid;
    place-items: center;
    min-width: 17px;
    height: 17px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--wait);
    color: var(--on-wait);
    font-size: 10.5px;
    font-weight: 700;
  }
  .panel {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    padding: 18px 20px 22px;
    overflow: auto;
  }
  .panel:focus {
    outline: none;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .sub h3 {
    margin: 0;
    color: var(--text);
    font-size: 15px;
    font-weight: 620;
  }
  .back {
    padding-left: 6px;
  }
  .note,
  .error,
  .hint {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .note {
    color: var(--soft);
  }
  .error {
    color: var(--del);
  }
  .hint {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: 13px;
    color: var(--soft);
  }
  .confirm p {
    margin: 0;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border: 0;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--soft);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .entry:hover {
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .entry:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .etx {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }
  .ti {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 580;
  }
  .de {
    color: var(--muted);
    font-size: 12px;
  }
</style>

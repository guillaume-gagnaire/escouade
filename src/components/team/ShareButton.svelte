<script lang="ts">
  // « Partager » in the title bar (TU-4, direction C of docs/TEAM-UX.md § 3): for the project open, once this device is
  // in a team. It says the project's state, read from this device alone (its teams, the project's key `team` and Kanban,
  // the names its tickets carry), with no call to the server: « Partager », or the team's plate, its name and the faces
  // of its members. A click opens its bubble (ShareBubble); `Échap` closes it and brings the focus back here.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { shareButton } from '../../lib/team-share.svelte';
  import { teams } from '../../lib/teams.svelte';
  import type { Project } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import SpacePlate from '../servers/SpacePlate.svelte';
  import Faces from './Faces.svelte';
  import ShareBubble from './ShareBubble.svelte';

  let { project }: { project: Project } = $props();

  let button = $state<HTMLButtonElement>();
  let open = $state(false);

  onMount(() => {
    if (!teams.loaded) void teams.load();
  });

  const look = $derived(shareButton(project, teams.list, Object.values(app.tickets), app.settings.userName));
  const label = $derived(
    look?.kind === 'shared'
      ? t('teamShare.button.sharedLabel', { project: project.name, team: look.team.name })
      : t('teamShare.button.shareLabel', { project: project.name }),
  );

  // Another project open: its own bubble, closed.
  let shown = $state('');
  $effect(() => {
    if (project.id !== shown) {
      shown = project.id;
      open = false;
    }
  });

  function close(back: boolean) {
    open = false;
    if (back) button?.focus();
  }
</script>

{#if look}
  <button
    class="share"
    class:on={look.kind === 'shared'}
    class:open
    bind:this={button}
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label={label}
    onclick={() => (open = !open)}
    data-testid="share-button"
    data-state={look.kind}
  >
    {#if look.kind === 'shared'}
      <SpacePlate name={look.team.name} size={20} />
      <b class="name">{look.team.name}</b>
      <Faces faces={look.faces} more={look.more} size={18} ring={open ? 'var(--raise-2)' : 'var(--frame)'} />
    {:else}
      <Icon name="team" size={14} />
      <span>{t('teamShare.button.share')}</span>
    {/if}
  </button>
  {#if open && button}<ShareBubble {project} anchor={button} onclose={close} />{/if}
{/if}

<style>
  .share {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    height: 28px;
    margin-right: 2px;
    padding: 0 10px;
    border: none;
    border-radius: 8px;
    background: rgba(var(--fg-rgb), 0.04);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
    font: 580 12.5px/1 var(--font);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 0.15s,
      box-shadow 0.15s;
  }
  .share:hover,
  .share.open {
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-3);
  }
  .share:focus-visible {
    outline: 2px solid var(--p-ink);
    outline-offset: 1px;
  }
  .share :global(.icon) {
    color: var(--soft);
  }
  .share.on {
    padding-left: 4px;
  }
  .name {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 620;
  }
</style>

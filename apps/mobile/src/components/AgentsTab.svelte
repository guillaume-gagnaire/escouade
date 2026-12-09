<script lang="ts">
  // « Agents » (MO-1; ESC-838, direction B « Qui attend passe devant »): the agents of the spaces the chip shows, in three
  // groups: those that wait (for an answer, or for their account to sign in again at the computer), the longest first;
  // those at work, with what they do; those at rest (stopped or created within the hour, ESC-7). Touched, its
  // conversation (MO-5).
  import { fSince } from '$shared/lib/format';
  import { t } from '$shared/lib/i18n';
  import type { GlanceAgent } from '$shared/lib/spaces.svelte';
  import { clock } from '../lib/feed.svelte';
  import { ALL, agentState, allAgents, phone, shownSpaces } from '../lib/phone-spaces.svelte';
  import { openTalk } from '../lib/nav.svelte';
  import Empty from './Empty.svelte';
  import Row from './Row.svelte';

  type Group = 'waiting' | 'running' | 'resting';

  const shown = $derived(shownSpaces(phone.spaces, phone.filter));
  const agents = $derived(allAgents(shown));
  const one = $derived(phone.filter === ALL ? null : shown[0]);
  const groups = $derived.by(() => {
    const by: Record<Group, typeof agents> = { waiting: [], running: [], resting: [] };
    for (const x of agents) {
      const s = agentState(x.item);
      by[s === 'signIn' || s === 'waiting' ? 'waiting' : s].push(x);
    }
    return (['waiting', 'running', 'resting'] as const).filter((g) => by[g].length).map((g) => ({ g, list: by[g] }));
  });

  function kindOf(a: GlanceAgent): string | null {
    switch (agentState(a)) {
      case 'signIn':
        return t('spaces.kind.signIn', { account: a.signIn ?? '' });
      case 'waiting':
        return t('spaces.kind.waits');
      default:
        return null;
    }
  }
</script>

{#if agents.length}
  {#each groups as { g, list } (g)}
    <section data-group={g}>
      <h2 class="gh" class:waits={g === 'waiting'}>
        {t(`mobile.agents.group.${g}`)} <span aria-hidden="true">·</span> <span class="c">{list.length}</span>
      </h2>
      <ul>
        {#each list as x (`${x.space.id}:${x.item.id}`)}
          {@const state = agentState(x.item)}
          <Row
            tone={g === 'waiting' ? 'wait' : g === 'running' ? 'run' : 'idle'}
            title={x.item.name}
            kind={kindOf(x.item)}
            since={x.item.lastActivity ? fSince(x.item.lastActivity, clock.now) : null}
            act={state === 'running' ? x.item.activity || t('spaces.kind.working') : null}
            space={x.space}
            project={x.project}
            waits={g === 'waiting'}
            note={state === 'signIn' ? t('mobile.agents.signInWhere') : null}
            onOpen={() => openTalk(x.space.id, x.item.id, x.item.name)}
          />
        {/each}
      </ul>
    </section>
  {/each}
{:else}
  <Empty
    icon="agents"
    title={one ? t('mobile.agents.emptyIn', { name: one.name }) : t('mobile.agents.empty')}
    text={t('mobile.agents.emptyText')}
  />
{/if}

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .gh {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 16px var(--gut) 7px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--muted);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .gh.waits {
    color: var(--wait-ink);
  }
  .c {
    font-variant-numeric: tabular-nums;
  }
</style>

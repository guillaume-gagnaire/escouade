<script lang="ts">
  // « Agents » (MO-1, direction B): the agents of the spaces the chip shows, those that wait first (for an answer, or for
  // their account to sign in again at the computer), then those at work with what they do, then those at rest (stopped
  // or created within the hour, ESC-7); touched, its conversation (MO-5).
  import { t } from '$shared/lib/i18n';
  import type { GlanceAgent } from '$shared/lib/spaces.svelte';
  import { ALL, agentState, allAgents, phone, shownSpaces } from '../lib/phone-spaces.svelte';
  import { openTalk } from '../lib/nav.svelte';
  import Empty from './Empty.svelte';
  import Row from './Row.svelte';

  const shown = $derived(shownSpaces(phone.spaces, phone.filter));
  const agents = $derived(allAgents(shown));
  const one = $derived(phone.filter === ALL ? null : shown[0]);

  function kindOf(a: GlanceAgent): string {
    switch (agentState(a)) {
      case 'signIn':
        return t('spaces.kind.signIn', { account: a.signIn ?? '' });
      case 'waiting':
        return t('spaces.kind.waits');
      case 'running':
        return a.activity || t('spaces.kind.working');
      default:
        return t('mobile.agents.resting');
    }
  }
</script>

{#if agents.length}
  <ul>
    {#each agents as x (`${x.space.id}:${x.item.id}`)}
      {@const state = agentState(x.item)}
      <Row
        icon={state === 'signIn' ? 'key' : state === 'waiting' ? 'shield' : 'agents'}
        title={x.item.name}
        kind={kindOf(x.item)}
        space={x.space}
        project={x.project}
        waits={state === 'waiting' || state === 'signIn'}
        note={state === 'signIn' ? t('mobile.agents.signInWhere') : null}
        onOpen={() => openTalk(x.space.id, x.item.id, x.item.name)}
      />
    {/each}
  </ul>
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
    padding: 4px 0 0;
  }
</style>

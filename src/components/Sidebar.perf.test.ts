// The sidebar of a long use (ESC-829): ~200 agents kept, many tickets. A change of one agent or one ticket is drawn without
// working out every card again from all the agents or all the tickets.
import { render } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { showsMark } from '../lib/engines';
import { app } from '../lib/state.svelte';
import { agent, fakeBackend, project, resetApp, ticket } from '../test/ipc';
import type { Agent } from '../lib/types';
import Sidebar from './Sidebar.svelte';

vi.mock('../lib/engines', async (original) => {
  const m = await original<typeof import('../lib/engines')>();
  return { ...m, showsMark: vi.fn(m.showsMark) };
});

const N = 200;

/** `N` agents at rest, half on Claude Code and half on Codex (their marks show), each with a ticket done. */
function bigApp() {
  const agents: Agent[] = Array.from({ length: N }, (_, i) =>
    agent({ id: `a${i}`, name: `agent-${i}`, status: 'done', engine: i % 2 ? 'codex' : 'claude', createdAt: i }),
  );
  const tickets = agents.map((a, i) => ticket({ id: `t${i}`, key: `ESC-${i}`, agentId: a.id, column: 'done' }));
  resetApp({ projects: [project()], agents, tickets });
}

/** The cards whose DOM changed while `act` ran. */
function cardsChangedBy(container: HTMLElement, act: () => void): Set<string> {
  const changed = new Set<string>();
  const seen = new MutationObserver((list) => {
    for (const m of list) {
      const card = (m.target instanceof Element ? m.target : m.target.parentElement)?.closest<HTMLElement>('[data-row]');
      if (card?.dataset.row) changed.add(card.dataset.row);
    }
  });
  seen.observe(container, { subtree: true, childList: true, attributes: true, characterData: true });
  act();
  flushSync();
  for (const m of seen.takeRecords()) {
    const card = (m.target instanceof Element ? m.target : m.target.parentElement)?.closest<HTMLElement>('[data-row]');
    if (card?.dataset.row) changed.add(card.dataset.row);
  }
  seen.disconnect();
  return changed;
}

describe('The sidebar with 200 agents (ESC-829)', () => {
  beforeEach(() => {
    bigApp();
    fakeBackend();
  });

  it('draws every card once', () => {
    const { container } = render(Sidebar, { project: project() });
    flushSync();
    expect(container.querySelectorAll('[data-row]')).toHaveLength(N);
    expect(container.querySelectorAll('.card .mark')).toHaveLength(N);
  });

  it('works out again and draws again the card of the agent that changed, not the others', () => {
    const { container } = render(Sidebar, { project: project() });
    flushSync();
    vi.mocked(showsMark).mockClear();
    const ticketOf = vi.spyOn(app, 'ticketOf');
    const changed = cardsChangedBy(container, () => {
      app.agents.a7 = { ...app.agents.a7, status: 'running', tokens: 12_345 };
    });
    expect([...changed]).toEqual(['a7']);
    // Each mark was worked out from all the agents, at each change of any of them: 200 × 200.
    expect(vi.mocked(showsMark).mock.calls.length).toBeLessThanOrEqual(2);
    // Each card's ticket was looked for among all the tickets: only the card that changed asks for its own again.
    expect(ticketOf.mock.calls.length).toBeLessThanOrEqual(2);
    ticketOf.mockRestore();
  });

  it('draws again the card of the ticket that changed only', () => {
    const { container } = render(Sidebar, { project: project() });
    flushSync();
    const changed = cardsChangedBy(container, () => {
      app.tickets.t9 = { ...app.tickets.t9, column: 'doing' };
    });
    expect([...changed].filter((id) => id !== 'a9')).toEqual([]);
  });
});

describe('An agent’s ticket (ESC-829)', () => {
  it('is the first one « En cours » or « En revue », else the last one', () => {
    resetApp({
      projects: [project()],
      agents: [agent({ id: 'a1' })],
      tickets: [
        ticket({ id: 't1', key: 'ESC-1', agentId: 'a1', column: 'done' }),
        ticket({ id: 't2', key: 'ESC-2', agentId: 'a1', column: 'review' }),
        ticket({ id: 't3', key: 'ESC-3', agentId: 'a1', column: 'doing' }),
        ticket({ id: 't4', key: 'ESC-4', agentId: 'a2', column: 'done' }),
        ticket({ id: 't5', key: 'ESC-5', agentId: 'a2', column: 'todo' }),
      ],
    });
    expect(app.ticketOf('a1')?.id).toBe('t2');
    expect(app.ticketOf('a2')?.id).toBe('t5');
    expect(app.ticketOf('a3')).toBeUndefined();
    app.tickets.t2 = { ...app.tickets.t2, column: 'done' };
    expect(app.ticketOf('a1')?.id).toBe('t3');
  });
});

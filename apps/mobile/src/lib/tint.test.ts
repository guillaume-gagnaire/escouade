import { describe, expect, it } from 'vitest';
import { tintOf } from './tint';

const project = { id: 'p1', name: 'facturation', color: '#ec7b4b' };
const spaces = [
  {
    id: 'travail',
    glance: {
      waiting: 0,
      running: 1,
      projects: [project],
      agents: [{ id: 'g1', projectId: 'p1', name: 'export', status: 'running', activity: null, lastActivity: 1, request: null }],
      resting: [{ id: 'g2', projectId: 'p1', name: 'doc', status: 'idle', activity: null, lastActivity: 1, request: null }],
    },
  },
] as unknown as Parameters<typeof tintOf>[2];

describe('tintOf (ESC-838)', () => {
  it('gives a conversation its project’s colour, an agent at rest too', () => {
    expect(tintOf({ space: 'travail', agent: 'g1' }, 'inbox', spaces, null, {})).toBe('#ec7b4b');
    expect(tintOf({ space: 'travail', agent: 'g2' }, 'agents', spaces, null, {})).toBe('#ec7b4b');
  });

  it('gives the Kanban the colour of the project it shows', () => {
    expect(tintOf(null, 'kanban', spaces, { space: 'travail', project: 'p1' }, { travail: [project] })).toBe('#ec7b4b');
    expect(tintOf(null, 'kanban', spaces, null, {})).toBeNull();
  });

  it('keeps Escouade’s own on the views of all the spaces, and for an agent it does not know', () => {
    expect(tintOf(null, 'inbox', spaces, { space: 'travail', project: 'p1' }, { travail: [project] })).toBeNull();
    expect(tintOf({ space: 'travail', agent: 'gone' }, 'inbox', spaces, null, {})).toBeNull();
    expect(tintOf({ space: 'ailleurs', agent: 'g1' }, 'inbox', spaces, null, {})).toBeNull();
  });
});

import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// The palette of Ctrl+K holds a command on macOS alone (ESC-984): the system is the tests' to choose.
const system = vi.hoisted(() => ({ mac: true }));
vi.mock('../lib/platform', async (original) => ({
  ...(await original<typeof import('../lib/platform')>()),
  get IS_MAC() {
    return system.mac;
  },
}));

import { setLang } from '../lib/i18n';
import { setPoste } from '../lib/poste';
import { browserPoste } from '../lib/poste/browser';
import { windowPoste } from '../lib/poste/window';
import { app } from '../lib/state.svelte';
import { agent, fakeBackend, project, resetApp } from '../test/ipc';
import ConvSearch from './ConvSearch.svelte';

const HIT = {
  agentId: 'a1',
  projectId: 'p1',
  agentName: 'x',
  archived: false,
  eventIndex: 0,
  itemId: 'u1',
  snippet: 'Redessiner',
  mark: [0, 5],
  at: 0,
};

function setup() {
  resetApp({ projects: [project()], agents: [agent()] });
  app.modal = { kind: 'convSearch' };
  const backend = fakeBackend({
    search_conversations: () => ({ hits: [HIT], capped: false, timedOut: false }),
    search_spec_docs: () => ({ hits: [], capped: false }),
    get_conversation: () => [],
    redraw_window: () => null,
  });
  render(ConvSearch);
  return { backend, field: screen.getByRole('combobox') };
}

const command = () => screen.queryByRole('option', { name: /^(Redessiner la fenêtre|Redraw Window)$/ });

describe('« Redessiner la fenêtre » in the palette', () => {
  beforeEach(() => {
    system.mac = true;
    setPoste(windowPoste);
    setLang('fr');
  });

  it('comes first once its first letters are typed, and Enter runs it', async () => {
    const { backend, field } = setup();
    expect(command()).toBeNull();
    await userEvent.type(field, 'redess');
    expect(within(screen.getByRole('group', { name: 'Commandes' })).getAllByRole('option')).toHaveLength(1);
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    expect(screen.getAllByRole('option')[0]).toBe(command());
    expect(command()).toHaveAttribute('aria-selected', 'true');
    await userEvent.keyboard('{Enter}');
    expect(backend.called('redraw_window')).toHaveLength(1);
    expect(app.modal).toBeNull();
  });

  it('runs by a click, and leaves the results after it theirs', async () => {
    const { backend, field } = setup();
    await userEvent.type(field, 'Redessiner la fenetre');
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    await userEvent.click(command()!);
    expect(backend.called('redraw_window')).toHaveLength(1);
  });

  it('opens the conversation under it, one ↓ further', async () => {
    const { backend, field } = setup();
    await userEvent.type(field, 'redess');
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    await userEvent.keyboard('{ArrowDown}{Enter}');
    expect(backend.called('redraw_window')).toHaveLength(0);
    expect(app.agent?.id).toBe('a1');
  });

  it('is « Redraw Window » in English', async () => {
    setLang('en');
    const { field } = setup();
    await userEvent.type(field, 'redraw');
    expect(command()).toHaveTextContent('Redraw Window');
    expect(screen.getByRole('group', { name: 'Commands' })).toBeInTheDocument();
  });

  it('stays out of a search that is not for it', async () => {
    const { field } = setup();
    for (const text of ['re', 'fenêtre', 'redessiner la porte']) {
      await userEvent.clear(field);
      await userEvent.type(field, text);
      expect(command()).toBeNull();
    }
  });

  it('is absent under Windows and Linux, and in a browser even on a Mac', async () => {
    system.mac = false;
    const { field } = setup();
    await userEvent.type(field, 'redessiner');
    expect(command()).toBeNull();
    system.mac = true;
    setPoste(browserPoste);
    await userEvent.clear(field);
    await userEvent.type(field, 'redessiner');
    expect(command()).toBeNull();
  });
});

import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { TurnItem, UncheckedActions } from '../../lib/types';
import { agent, fakeBackend, resetApp } from '../../test/ipc';
import TurnCard from './TurnCard.svelte';

// ESC-898: a finished turn some of whose actions did not run for want of a check.
const turn = (unchecked: UncheckedActions): TurnItem => ({
  kind: 'turn',
  id: 'r1',
  ts: 1,
  durationMs: 100,
  cost: 0,
  tokens: 0,
  isError: false,
  interrupted: false,
  error: null,
  unchecked,
});
const AUTO: UncheckedActions = { count: 2, why: 'autoMode', tools: ['Bash', 'Write'] };
const resume = () => screen.queryByRole('button', { name: 'Reprendre' });

describe('TurnCard of a turn whose actions were not checked', () => {
  beforeEach(() => resetApp());

  it('warns in amber how many did not run and why, the turn finished all the same', () => {
    render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done' }), last: true });
    const card = screen.getByTestId('turn-unchecked');
    expect(card).toHaveClass('limit');
    expect(card).not.toHaveClass('error');
    expect(card).toHaveTextContent('Le mode Auto n’a pas pu vérifier 2 actions : elles n’ont pas tourné.');
    expect(card).toHaveTextContent('Bash, Write');
    expect(screen.queryByText("Le tour s'est terminé en erreur")).toBeNull();
    expect(screen.getByText('Tâche terminée')).toBeInTheDocument();
  });

  it.each<[UncheckedActions, string]>([
    [{ count: 1, why: 'autoMode', tools: [] }, 'Le mode Auto n’a pas pu vérifier 1 action : elle n’a pas tourné.'],
    [{ count: 1, why: 'nobody', tools: [] }, '1 action demandait un accord que personne ne pouvait donner : elle n’a pas tourné.'],
    [{ count: 3, why: 'nobody', tools: [] }, '3 actions demandaient un accord que personne ne pouvait donner : elles n’ont pas tourné.'],
    // The frame does not say why: auto mode is not named.
    [{ count: 1, why: null, tools: [] }, '1 action n’a pas pu être vérifiée : elle n’a pas tourné.'],
    [{ count: 2, why: null, tools: [] }, '2 actions n’ont pas pu être vérifiées : elles n’ont pas tourné.'],
  ])('says %o', (unchecked, said) => {
    render(TurnCard, { item: turn(unchecked), agent: agent({ status: 'done' }), last: true });
    expect(screen.getByText(said)).toBeInTheDocument();
  });

  it('« Reprendre » asks the agent to run them, once, in the language of the texts for Claude, and goes once it works', async () => {
    const backend = fakeBackend();
    app.lang = { ui: 'fr', system: 'fr', claude: 'en' };
    const { rerender } = render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done' }), last: true });
    await userEvent.dblClick(resume()!);
    await waitFor(() => expect(backend.called('send_message')).toHaveLength(1));
    expect(backend.called('send_message')[0].args).toMatchObject({
      id: 'a1',
      text: 'Some actions of your last turn could not be checked and did not run. Run them again now if they are still needed.',
    });
    await rerender({ item: turn(AUTO), agent: agent({ status: 'running' }), last: false, latest: true });
    expect(resume()).toBeNull();
    // Still said of that turn.
    expect(screen.getByTestId('turn-unchecked')).toBeInTheDocument();
  });

  it('offers « Reprendre » again when its message could not go', async () => {
    fakeBackend({
      send_message: () => {
        throw new Error('refusé');
      },
    });
    render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done' }), last: true });
    await userEvent.click(resume()!);
    await waitFor(() => expect(app.toasts.at(-1)).toMatchObject({ kind: 'error' }));
    expect(resume()).toBeEnabled();
  });

  it('offers it on the latest turn alone, and not for an archived agent', () => {
    const { unmount } = render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done' }), last: false, latest: false });
    expect(screen.getByTestId('turn-unchecked')).toBeInTheDocument();
    expect(resume()).toBeNull();
    unmount();
    render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done', archived: true }), last: true });
    expect(resume()).toBeNull();
  });

  it('says it in English', () => {
    setLang('en');
    render(TurnCard, { item: turn(AUTO), agent: agent({ status: 'done' }), last: true });
    expect(screen.getByText('Auto mode couldn’t check 2 actions: they didn’t run.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Resume' })).toBeInTheDocument();
  });
});

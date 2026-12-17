// A request to enter a team on the phone (MT-6, M7-C): the name and the word read there, « Refuser » its only answer;
// letting in is the computer's.

import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import type { InboxItem } from '$shared/lib/inbox/views';
import { setLang } from '$shared/lib/i18n';
import type { SpaceRef } from '../lib/thread';
import ViewFold from './ViewFold.svelte';

const callIn = vi.hoisted(() => vi.fn(async () => undefined));
vi.mock('../lib/phone-spaces.svelte', async (real) => ({ ...(await real<object>()), callIn, refreshSpace: vi.fn(async () => {}) }));

it('reads the request and offers « Refuser » alone', async () => {
  setLang('fr');
  const key = `teamadmission:${'a'.repeat(32)}:${'b'.repeat(32)}`;
  const view = {
    key,
    source: 'teamAdmission',
    group: 'today',
    title: 'Malik Benali',
    since: 1,
    teamRequest: {
      team: 'a'.repeat(32),
      teamName: 'Acme',
      server: 'team.acme.fr',
      // What the core gives a phone: no suite, whatever the option.
      request: {
        id: 'b'.repeat(32),
        at: 1,
        name: 'Malik Benali',
        message: 'Je rejoins Hugo',
        role: 'member',
        oldCode: false,
        known: false,
        verify: true,
        suites: [],
      },
    },
  } as unknown as InboxItem;
  const onSettled = vi.fn();
  render(ViewFold, { space: { id: 's1', name: 'Travail', here: false } as SpaceRef, view, cut: false, onSettled });
  expect(screen.getByTestId('entry-message')).toHaveTextContent('Je rejoins Hugo');
  expect(screen.getByText('On fait entrer quelqu’un depuis l’ordinateur. Ici, tu peux refuser.')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /Faire entrer/ })).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Refuser' }));
  expect(callIn.mock.calls).toEqual([['s1', 'inbox_view_act', { key, act: { act: 'decline' } }]]);
  expect(onSettled).toHaveBeenCalled();
});

// « Prendre le serveur » of a new team server (MT-2, ESC-861, docs/TEAM-MULTI.md § 5) from « Ajouter un serveur »: a
// team server recognized `claimable` leads to the claim, the same screen as an execution server's (ClaimServer), by
// `servers_claim_team`: this computer's key (P4), the line of its log (P5), the two lines to inscribe; a wrong claim
// key said and nothing taken. One taken already keeps today's ways. Fictitious keys only.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { adding, creating, joining, type Recognition, type Recognized } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import AddServer from './AddServer.svelte';

const OWNER = 'escouade-owner:ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';
let answer: Recognition;
let claimAnswer: (ask: any) => any;
let backend: ReturnType<typeof fakeBackend>;

const team = (over: Partial<Recognized>): Recognition => ({
  outcome: 'recognized',
  kind: 'team',
  url: 'https://team.acme.fr',
  host: 'team.acme.fr',
  by: 'wellKnown',
  protocol: 2,
  minProtocol: 2,
  certificate: 'own',
  tried: [],
  ...over,
});

async function typeAndGo(text: string) {
  render(AddServer);
  await userEvent.type(screen.getByRole('textbox', { name: 'Adresse du serveur' }), text);
  await userEvent.keyboard('{Enter}');
}

describe('« Prendre le serveur » of a team server', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    adding.open = true;
    claimAnswer = () => ({ outcome: 'ok', value: { server: 'team.acme.fr', fingerprint: 'AB3D EF5G HJ6K MN7P' } });
    backend = fakeBackend({
      servers_recognize: () => answer,
      servers_claim_lines: () => ({ owner: OWNER, claimKey: '0f'.repeat(32) }),
      servers_claim_team: (a: any) => claimAnswer(a.ask),
      servers_claim: () => {
        throw new Error('an execution server’s claim for a team server');
      },
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' }),
    });
  });
  afterEach(cleanup);

  it('P4: installed with this computer’s key, it waits for it: taken, this computer its owner, no space to open', async () => {
    answer = team({ claimable: true, owner: OWNER, ownerMine: true });
    await typeAndGo('team.acme.fr');
    const waits = await screen.findByTestId('claim-waits');
    expect(waits).toHaveTextContent('Ce serveur t’attend');
    expect(waits).toHaveTextContent('Tu en seras le propriétaire');
    // No space's name, no device's name: a team server is no space.
    expect(within(waits).queryByRole('textbox')).toBeNull();
    expect(screen.queryByTestId('add-server-create')).toBeNull();
    await userEvent.click(screen.getByTestId('claim-go'));
    const ask = backend.called('servers_claim_team')[0].args.ask;
    expect(ask).toMatchObject({ url: 'https://team.acme.fr' });
    expect(ask.code).toBeUndefined();
    const done = await screen.findByTestId('claim-done');
    expect(done).toHaveAttribute('data-kind', 'team');
    expect(done).toHaveTextContent('Le serveur est à toi');
    expect(done).toHaveTextContent('Ce poste en est le propriétaire');
    expect(done).toHaveTextContent('AB3D EF5G HJ6K MN7P');
    expect(screen.queryByTestId('claim-open')).toBeNull();
    // Then its two ways (MT-7): a first team under it, or a team's code.
    await userEvent.click(within(done).getByTestId('claim-team-create'));
    expect(creating).toMatchObject({ open: true, server: 'team.acme.fr', step: 'name' });
    await userEvent.click(within(done).getByTestId('claim-team-join'));
    expect(joining).toMatchObject({ open: true, server: 'team.acme.fr' });
  });

  it('P5: without an owner’s key, the line of its log goes whole to the core, which compares its fingerprint first', async () => {
    answer = team({ claimable: true });
    await typeAndGo('team.acme.fr');
    expect(await screen.findByTestId('claim-code')).toHaveTextContent(
      'L’empreinte est vérifiée sur le certificat que présente team.acme.fr avant que le code parte.',
    );
    // The two lines to inscribe this computer: the claim key masked, copied whole, never shown.
    expect(await screen.findByTestId('claim-owner-line')).toHaveTextContent(`ESCOUADE_OWNER=${OWNER}`);
    expect(screen.getByTestId('claim-key-line')).toHaveTextContent('ESCOUADE_CLAIM_KEY=••••');
    expect(screen.getByTestId('claim-inscribe')).not.toHaveTextContent('0f0f0f0f');
    expect(screen.getByTestId('claim-inscribe')).toHaveTextContent('escouade-team-server');
    const line = 'Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P';
    await userEvent.type(screen.getByRole('textbox', { name: 'Ligne du code de prise' }), line);
    await userEvent.click(screen.getByTestId('claim-code-go'));
    expect(backend.called('servers_claim_team')[0].args.ask).toMatchObject({ url: 'https://team.acme.fr', code: line });
    expect(await screen.findByTestId('claim-done')).toHaveTextContent('Ce poste en est le propriétaire');
  });

  it('a wrong claim key: said, nothing taken, and the fingerprint of its log asked instead', async () => {
    answer = team({ claimable: true, owner: OWNER, ownerMine: true });
    claimAnswer = () => ({
      outcome: 'problem',
      problem: {
        kind: 'refused',
        code: 'claim-mac',
        message:
          'La preuve du certificat ne tient pas : ce n’est pas la clé de prise de ce poste, ou pas le serveur attendu. Rien n’a été signé.',
      },
    });
    await typeAndGo('team.acme.fr');
    await userEvent.click(await screen.findByTestId('claim-go'));
    expect(await screen.findByTestId('claim-problem')).toHaveTextContent('Rien n’a été signé.');
    expect(screen.queryByTestId('claim-done')).toBeNull();
    await userEvent.type(screen.getByRole('textbox', { name: 'Empreinte du journal' }), 'AB3D-EF5G-HJ6K-MN7P');
    claimAnswer = () => ({ outcome: 'ok', value: { server: 'team.acme.fr', fingerprint: null } });
    await userEvent.click(screen.getByTestId('claim-go'));
    expect(backend.called('servers_claim_team')[1].args.ask.pasted).toBe('AB3D-EF5G-HJ6K-MN7P');
    expect(await screen.findByTestId('claim-done')).toBeInTheDocument();
  });

  it('a team server taken already keeps today’s ways', async () => {
    answer = team({ claimable: false });
    await typeAndGo('team.acme.fr');
    expect(await screen.findByTestId('add-server-create')).toBeInTheDocument();
    expect(screen.queryByTestId('claim-waits')).toBeNull();
    expect(screen.queryByTestId('claim-code')).toBeNull();
  });
});

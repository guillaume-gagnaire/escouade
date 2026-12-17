// « Ajouter un serveur » (EX-1, ESC-873, docs/TEAM-MULTI.md § 4): one field; what the core recognized shown, and where
// it leads (a team link to « Rejoindre », a team server to today's ways, an execution server recognized); each failure
// of § 4.4 with what happened, the gesture after and « Ce qu'Escouade a essayé ». In French and in English.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { adding, creating, joining, type Recognition, type Recognized } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import AddServer from './AddServer.svelte';

let answer: (input: string) => Recognition;
let backend: ReturnType<typeof fakeBackend>;

async function typeAndGo(text: string) {
  render(AddServer);
  const field = screen.getByRole('textbox', { name: 'Adresse du serveur' });
  await userEvent.type(field, text);
  await userEvent.keyboard('{Enter}');
}

const OWNER = 'escouade-owner:ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';
let claimAnswer: (ask: any) => any;

describe('« Ajouter un serveur »', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    adding.open = true;
    claimAnswer = () => ({ outcome: 'ok', value: 'srv-1' });
    backend = fakeBackend({
      servers_recognize: (a: any) => answer(a.input),
      // Fictitious lines of the tests: never a real key.
      servers_claim_lines: () => ({ owner: OWNER, claimKey: '0f'.repeat(32) }),
      servers_claim: (a: any) => claimAnswer(a.ask),
      servers_pair: (a: any) => claimAnswer(a.ask),
      // Stopped before the window loads again: what it opens is the core's.
      server_open: () => ({ outcome: 'problem', problem: { kind: 'refused', code: 'x', message: 'stop here' } }),
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' }),
      team_code_card: () => {
        throw 'Ce code ne correspond à aucune équipe de ce serveur.';
      },
    });
  });

  const run = (over: Partial<Recognized>): Recognition => ({
    outcome: 'recognized',
    kind: 'run',
    url: 'https://escouade.acme.fr',
    host: 'escouade.acme.fr',
    by: 'wellKnown',
    protocol: 2,
    minProtocol: 1,
    certificate: 'public',
    tried: [],
    ...over,
  });

  it('a server installed with this computer’s key waits for it: « Prendre le serveur », no code', async () => {
    answer = () => run({ claimable: true, owner: OWNER, ownerMine: true });
    await typeAndGo('escouade.acme.fr');
    const waits = await screen.findByTestId('claim-waits');
    expect(waits).toHaveTextContent('Ce serveur t’attend');
    expect(waits).toHaveTextContent('Sans code d’appairage : la clé de ce poste suffit.');
    await userEvent.type(within(waits).getByRole('textbox', { name: 'Nom de l’espace' }), 'Travail');
    await userEvent.click(screen.getByTestId('claim-go'));
    expect(backend.called('servers_claim')[0].args).toMatchObject({
      ask: { url: 'https://escouade.acme.fr', name: 'Travail' },
    });
    expect(backend.called('servers_claim')[0].args.ask.code).toBeUndefined();
    const done = await screen.findByTestId('claim-done');
    expect(done).toHaveTextContent('Ce poste en est le premier appareil');
    expect(done).toHaveTextContent('aucun jeton ne passe sur le réseau');
    // « Ouvrir l'espace »: the window goes on it (EX-3).
    await userEvent.click(screen.getByTestId('claim-open'));
    expect(backend.called('server_open')[0].args).toEqual({ id: 'srv-1' });
  });

  it('its own certificate without a claim key: the fingerprint of its log is asked, then given', async () => {
    answer = () => run({ claimable: true, owner: OWNER, ownerMine: true, certificate: 'own' });
    claimAnswer = () => ({
      outcome: 'problem',
      problem: { kind: 'refused', code: 'claim-proof', message: 'escouade.acme.fr a son propre certificat.' },
    });
    await typeAndGo('escouade.acme.fr');
    await userEvent.click(await screen.findByTestId('claim-go'));
    expect(await screen.findByTestId('claim-problem')).toHaveTextContent('escouade.acme.fr a son propre certificat.');
    const pasted = screen.getByRole('textbox', { name: 'Empreinte du journal' });
    await userEvent.type(pasted, 'AB3D-EF5G-HJ6K-MN7P');
    claimAnswer = () => ({ outcome: 'ok', value: 'srv-1' });
    await userEvent.click(screen.getByTestId('claim-go'));
    expect(backend.called('servers_claim')[1].args.ask.pasted).toBe('AB3D-EF5G-HJ6K-MN7P');
    expect(await screen.findByTestId('claim-done')).toBeInTheDocument();
  });

  it('a server that waits for another computer’s key: the lines to inscribe this one', async () => {
    answer = () => run({ claimable: true, owner: 'escouade-owner:ed25519:other', ownerMine: false });
    await typeAndGo('escouade.acme.fr');
    const inscribe = await screen.findByTestId('claim-inscribe');
    expect(inscribe).toHaveTextContent('Ce serveur attend la clé d’un autre poste');
    expect(await screen.findByTestId('claim-owner-line')).toHaveTextContent(OWNER);
    expect(screen.queryByTestId('claim-go')).toBeNull();
  });

  it('a server taken already is paired by its owner’s code and the certificate shown with it, no claim offered', async () => {
    answer = () => run({ claimable: false, certificate: 'own' });
    await typeAndGo('escouade.acme.fr');
    const taken = await screen.findByTestId('add-server-run-next');
    expect(taken).toHaveTextContent('Ce serveur a déjà un propriétaire');
    expect(taken).toHaveTextContent('« Créer un code »');
    expect(screen.queryByTestId('claim-go')).toBeNull();
    expect(screen.queryByTestId('claim-code-go')).toBeNull();
    expect(screen.getByTestId('pair-go')).toBeDisabled();
    await userEvent.type(screen.getByTestId('pair-code'), 'ABCD-EFGH');
    await userEvent.type(screen.getByTestId('pair-fingerprint'), 'AB3D-EF5G-HJ6K-MN7P');
    await userEvent.click(screen.getByTestId('pair-go'));
    expect(backend.called('servers_pair')[0].args).toMatchObject({
      ask: { url: 'https://escouade.acme.fr', code: 'ABCD-EFGH', pasted: 'AB3D-EF5G-HJ6K-MN7P' },
    });
    expect(await screen.findByTestId('claim-done')).toHaveTextContent('Ce poste est appairé');
  });

  it('on a public certificate, the pairing asks no fingerprint', async () => {
    answer = () => run({ claimable: false });
    await typeAndGo('escouade.acme.fr');
    await screen.findByTestId('add-server-run-next');
    expect(screen.queryByTestId('pair-fingerprint')).toBeNull();
  });
  afterEach(cleanup);

  it('has one field, sends what is typed to the core, and never asks the kind', async () => {
    answer = () => ({ outcome: 'problem', problem: { kind: 'notEscouade', host: 'x' }, tried: [] });
    render(AddServer);
    const add = screen.getByTestId('add-server');
    expect(within(add).getAllByRole('textbox')).toHaveLength(1);
    expect(add).toHaveTextContent('Ce qu’Escouade reconnaît');
    expect(add).toHaveTextContent('Serveur d’équipe');
    expect(add).toHaveTextContent('Serveur d’exécution');
    expect(within(add).queryAllByRole('radio')).toEqual([]);
    await vi.waitFor(() => expect(within(add).getByRole('textbox')).toHaveFocus());
    await userEvent.type(within(add).getByRole('textbox'), 'team.acme.fr');
    await userEvent.click(within(add).getByRole('button', { name: 'Continuer' }));
    expect(backend.called('servers_recognize')[0].args).toEqual({ input: 'team.acme.fr' });
  });

  it('a team link opens « Rejoindre » on it, prefilled', async () => {
    const link = 'escouade://team/join/team.acme.fr/0a1b#s=x&t=y';
    answer = () => ({ outcome: 'link', link });
    await typeAndGo(link);
    await screen.findByTestId('add-server');
    await new Promise((r) => setTimeout(r, 0));
    expect(app.modal).toEqual({ kind: 'team', step: 'join', link });
  });

  it('a team server, recognized: « Rejoindre avec un code » in place, « Créer une équipe » on its address (MT-7)', async () => {
    answer = () => ({
      outcome: 'recognized',
      kind: 'team',
      url: 'https://team.acme.fr',
      host: 'team.acme.fr',
      by: 'wellKnown',
      protocol: 1,
      minProtocol: 1,
      certificate: 'public',
      tried: [],
    });
    await typeAndGo('team.acme.fr');
    const kind = await screen.findByTestId('add-server-kind');
    expect(kind).toHaveAttribute('data-kind', 'team');
    expect(kind).toHaveTextContent('Serveur d’équipe');
    expect(kind).toHaveTextContent('team.acme.fr · certificat valable · protocole d’équipe 1');
    expect(kind).toHaveTextContent('Reconnu');
    // The field kept, read-only, with « Modifier ».
    expect(screen.getByRole('textbox', { name: 'Adresse du serveur' })).toHaveAttribute('readonly');
    // No text asks for a creation token any more.
    expect(document.body.textContent).not.toMatch(/[Jj]eton/);
    // « Rejoindre avec un code »: its field in place; an invitation link goes on to « Rejoindre » on it.
    const join = screen.getByTestId('join-code');
    expect(within(join).getByRole('textbox', { name: 'Le code d’équipe, ou le lien' })).toHaveAttribute(
      'placeholder',
      'XXXX-XXXX-XXXX-XXXX',
    );
    // A team code: the core opens its card on that server (MT-6); none of its teams has this one.
    await userEvent.type(within(join).getByRole('textbox'), 'k7q4-m2xz-8prt-w9hb');
    await userEvent.click(within(join).getByRole('button', { name: 'Continuer' }));
    expect(await screen.findByTestId('join-code-said')).toHaveTextContent('Ce code ne correspond à aucune équipe de ce serveur.');
    await userEvent.click(screen.getByTestId('add-server-create'));
    expect(creating).toMatchObject({ open: true, server: 'team.acme.fr', step: 'name' });
    // « Récupérer une équipe » under the two ways, on its server.
    await userEvent.click(screen.getByRole('button', { name: /Récupérer une équipe avec ta clé de secours/ }));
    expect(app.modal).toEqual({ kind: 'team', step: 'recover', server: 'team.acme.fr' });
  });

  it('a team code’s link: « Rejoindre avec un code » on it, nothing asked of its server (MT-6)', async () => {
    // One of before too: the page says what to do.
    for (const link of [
      'escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF',
      'escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB',
    ]) {
      answer = () => ({ outcome: 'link', link });
      await typeAndGo(link);
      await vi.waitFor(() => expect(joining).toEqual({ open: true, server: '', code: link, team: '' }));
      expect(adding.open).toBe(false);
      expect(backend.called('team_code_card')).toEqual([]);
      cleanup();
    }
  });

  it('a new execution server without an owner: the claim code of its log, or this computer inscribed', async () => {
    answer = () => ({
      outcome: 'recognized',
      kind: 'run',
      url: 'https://escouade.acme.fr',
      host: 'escouade.acme.fr',
      by: 'wellKnown',
      protocol: 2,
      minProtocol: 1,
      claimable: true,
      certificate: 'own',
      needsProof:
        'escouade.acme.fr a son propre certificat. Pour s’y fier, Escouade a besoin du code de prise de son journal, ou de son empreinte.',
      tried: [],
    });
    await typeAndGo('escouade.acme.fr');
    const kind = await screen.findByTestId('add-server-kind');
    expect(kind).toHaveTextContent('Serveur d’exécution');
    expect(kind).toHaveTextContent('son propre certificat · protocole 2 · neuf, sans propriétaire');
    expect(screen.getByTestId('add-server')).toHaveTextContent('code de prise de son journal');
    expect(await screen.findByTestId('claim-code')).toHaveTextContent('Le code de prise');
    expect(screen.getByTestId('claim-code')).toHaveTextContent(
      'L’empreinte est vérifiée sur le certificat que présente escouade.acme.fr avant que le code parte.',
    );
    // The two lines: the owner's key shown, the claim key masked.
    expect(await screen.findByTestId('claim-owner-line')).toHaveTextContent('ESCOUADE_OWNER=escouade-owner:ed25519:');
    expect(screen.getByTestId('claim-key-line')).toHaveTextContent('ESCOUADE_CLAIM_KEY=••••');
    expect(screen.getByTestId('claim-inscribe')).not.toHaveTextContent('0f0f0f0f');
    // The line of the log given to the core, whole.
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Ligne du code de prise' }),
      'Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P',
    );
    await userEvent.click(screen.getByTestId('claim-code-go'));
    expect(backend.called('servers_claim')[0].args).toMatchObject({
      ask: { url: 'https://escouade.acme.fr', code: 'Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P' },
    });
    expect(await screen.findByTestId('claim-done')).toHaveTextContent('Le serveur est à toi');
    // « Modifier » gives the field back.
    await userEvent.click(screen.getByRole('button', { name: 'Modifier' }));
    expect(screen.getByRole('textbox', { name: 'Adresse du serveur' })).not.toHaveAttribute('readonly');
    expect(screen.queryByTestId('add-server-kind')).toBeNull();
  });

  it('proves a server again once the file of the fingerprints was lost: pasted for its own certificate, confirmed for a public one', async () => {
    let own = true;
    let proved = false;
    const prove = vi.fn((_: unknown) => {
      proved = true;
    });
    backend = fakeBackend({
      servers_recognize: () =>
        proved ? run({}) : { outcome: 'problem', problem: { kind: 'pinsLost', host: 'escouade.acme.fr', own }, tried: [] },
      servers_claim_lines: () => ({ owner: OWNER, claimKey: '0f'.repeat(32) }),
      servers_prove_again: (a: any) => prove(a),
    });
    await typeAndGo('escouade.acme.fr');
    const box = await screen.findByTestId('add-server-problem');
    expect(box).toHaveTextContent('Prouve de nouveau escouade.acme.fr.');
    const go = within(box).getByRole('button', { name: 'Prouver' });
    expect(go).toBeDisabled();
    await userEvent.type(within(box).getByLabelText('Empreinte du serveur'), 'AB3D-EF5G');
    await userEvent.click(go);
    expect(prove).toHaveBeenLastCalledWith(expect.objectContaining({ url: 'https://escouade.acme.fr', pasted: 'AB3D-EF5G' }));
    expect(await screen.findByTestId('add-server-kind')).toBeInTheDocument();

    cleanup();
    own = false;
    proved = false;
    await typeAndGo('escouade.acme.fr');
    const again = await screen.findByTestId('add-server-prove');
    expect(within(again).queryByRole('textbox')).toBeNull();
    await userEvent.click(within(again).getByRole('button', { name: 'Continuer avec ce certificat' }));
    expect(prove).toHaveBeenCalledTimes(2);
    expect(await screen.findByTestId('add-server-kind')).toBeInTheDocument();
  });

  const failures: [string, Recognition & { outcome: 'problem' }, string[], boolean][] = [
    [
      'not Escouade, with what was tried',
      {
        outcome: 'problem',
        problem: { kind: 'notEscouade', host: 'intranet.acme.fr' },
        tried: [
          { step: 'reach', ok: true, detail: '41 ms' },
          { step: 'certificate', ok: true, detail: 'public' },
          { step: 'wellKnown', ok: false, detail: '404' },
          { step: 'hello', ok: false },
        ],
      },
      [
        'intranet.acme.fr répond, mais ce n’est pas un serveur Escouade.',
        'Vérifie l’adresse avec qui a installé le serveur.',
        'Rien n’a été envoyé : ni code, ni clé.',
      ],
      false,
    ],
    [
      'a form of SSH',
      { outcome: 'problem', problem: { kind: 'ssh' }, tried: [] },
      ['Escouade se connecte aux serveurs par leur adresse https.', 'Donne l’adresse web du serveur.'],
      false,
    ],
    [
      'http elsewhere than the loopback',
      { outcome: 'problem', problem: { kind: 'http' }, tried: [] },
      ['Escouade ne se connecte qu’en https.', 'Donne l’adresse en https:// du serveur.'],
      false,
    ],
    [
      'a name that does not resolve',
      { outcome: 'problem', problem: { kind: 'noName', host: 'tem.acme.fr' }, tried: [{ step: 'reach', ok: false }] },
      ['Aucune machine ne porte ce nom.', 'Vérifie l’adresse.'],
      true,
    ],
    [
      'no answer',
      { outcome: 'problem', problem: { kind: 'unreachable', host: 'team.acme.fr', detail: 'x' }, tried: [{ step: 'reach', ok: false }] },
      ['team.acme.fr ne répond pas.', 'Le serveur est peut-être arrêté, ou derrière un VPN.'],
      true,
    ],
    [
      'the proxy',
      {
        outcome: 'problem',
        problem: { kind: 'proxy', host: 'team.acme.fr', reason: 'unsuccessful tunnel (403)' },
        tried: [{ step: 'reach', ok: false }],
      },
      ['Le proxy refuse la connexion à team.acme.fr.', 'Réglages › Avancé › Réseau', 'unsuccessful tunnel (403)'],
      true,
    ],
    [
      'a certificate not valid',
      { outcome: 'problem', problem: { kind: 'certificate', host: 'team.acme.fr' }, tried: [{ step: 'reach', ok: true }] },
      ['Le certificat de team.acme.fr n’est pas valable : Escouade ne s’y connecte pas.'],
      false,
    ],
    [
      'a pinned certificate changed without a signature',
      { outcome: 'problem', problem: { kind: 'certificateChanged', host: 'team.acme.fr' }, tried: [{ step: 'reach', ok: true }] },
      ['a changé sans être signé par l’ancien', 'retire-le et ajoute-le de nouveau'],
      false,
    ],
    [
      'an address that sends elsewhere, said and not followed',
      {
        outcome: 'problem',
        problem: { kind: 'redirect', host: 'team.acme.fr', to: 'https://autre.example.net/accueil' },
        tried: [{ step: 'wellKnown', ok: false }],
      },
      [
        'team.acme.fr renvoie vers une autre adresse.',
        'Donne l’adresse du serveur lui-même.',
        'Il renvoie vers https://autre.example.net/accueil',
        'Rien n’a été envoyé : ni code, ni clé.',
      ],
      false,
    ],
    [
      'a team server of before',
      { outcome: 'problem', problem: { kind: 'teamBefore', host: 'team.acme.fr', protocol: 1 }, tried: [] },
      ['Ce serveur d’équipe est d’une version d’avant (protocole 1).', 'Son administrateur doit le réinstaller.'],
      false,
    ],
    [
      'a server too new',
      { outcome: 'problem', problem: { kind: 'version', host: 'team.acme.fr', serverKind: 'run', update: 'client' }, tried: [] },
      ['Mets Escouade à jour.'],
      false,
    ],
    [
      'a server too old',
      { outcome: 'problem', problem: { kind: 'version', host: 'team.acme.fr', serverKind: 'run', update: 'server' }, tried: [] },
      ['Son administrateur doit le mettre à jour.'],
      false,
    ],
    [
      'a change of kind',
      {
        outcome: 'problem',
        problem: {
          kind: 'kindChanged',
          host: 'team.acme.fr',
          was: 'team',
          now: 'run',
          message: 'Ce serveur répond maintenant comme un serveur d’exécution : retire-le et ajoute-le de nouveau si c’est voulu.',
        },
        tried: [],
      },
      ['répond maintenant comme un serveur d’exécution', 'Rien n’a été changé sur ce poste.'],
      false,
    ],
    [
      'the policy',
      { outcome: 'problem', problem: { kind: 'policy', message: 'Le serveur x est refusé : la stratégie…' }, tried: [] },
      ['La stratégie de ce poste refuse ce serveur.', 'Le serveur x est refusé'],
      false,
    ],
  ];

  for (const [name, r, says, retry] of failures) {
    it(`says what happened and the gesture after: ${name}`, async () => {
      answer = () => r;
      await typeAndGo('team.acme.fr');
      const box = await screen.findByRole('alert');
      expect(box).toHaveAttribute('data-kind', r.problem.kind);
      for (const s of says) expect(box).toHaveTextContent(s);
      expect(within(box).getByRole('button', { name: 'Modifier l’adresse' })).toBeVisible();
      expect(!!within(box).queryByRole('button', { name: 'Réessayer' })).toBe(retry);
    });
  }

  it('shows « Ce qu’Escouade a essayé » as the board says it', async () => {
    answer = () => failures[0][1];
    await typeAndGo('intranet.acme.fr');
    const tried = await screen.findByTestId('add-server-tried');
    const lines = [...tried.children].map((l) => l.textContent?.replace(/\s+/g, ' ').trim());
    expect(lines).toEqual([
      'Le nom se résout, la machine répond 41 ms',
      'Le certificat est valable',
      'Aucune réponse /.well-known/escouade 404',
      'Ni un serveur d’équipe d’avant, ni un escouade-server',
    ]);
  });

  it('in English', async () => {
    setLang('en');
    answer = () => ({ outcome: 'problem', problem: { kind: 'ssh' }, tried: [] });
    render(AddServer);
    await userEvent.type(screen.getByRole('textbox', { name: 'Server address' }), 'me@machine');
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Escouade connects to servers by their https address. Give the server’s web address.',
    );
  });
});

// « Ajouter un serveur » (EX-1, ESC-873, docs/TEAM-MULTI.md § 4): one field; what the core recognized shown, and where
// it leads (a team link to « Rejoindre », a team server to today's ways, an execution server recognized); each failure
// of § 4.4 with what happened, the gesture after and « Ce qu'Escouade a essayé ». In French and in English.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { adding, type Recognition } from '../../lib/servers.svelte';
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

describe('« Ajouter un serveur »', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    adding.open = true;
    backend = fakeBackend({ servers_recognize: (a: any) => answer(a.input) });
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

  it('a team server, recognized: today’s ways, « Créer une équipe » on its address', async () => {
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
    await userEvent.click(screen.getByTestId('add-server-create'));
    expect(app.modal).toEqual({ kind: 'team', step: 'create', server: 'team.acme.fr' });
  });

  it('an execution server, recognized: its own certificate said, the next step to come', async () => {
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
    expect(screen.getByTestId('add-server-run-next')).toHaveTextContent('La suite vient avec la connexion https');
    // « Modifier » gives the field back.
    await userEvent.click(screen.getByRole('button', { name: 'Modifier' }));
    expect(screen.getByRole('textbox', { name: 'Adresse du serveur' })).not.toHaveAttribute('readonly');
    expect(screen.queryByTestId('add-server-kind')).toBeNull();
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

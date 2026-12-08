// « Nouveau ticket » on the phone (MO-11): the dictation heard live (simulated), the title and the criteria drawn from
// it and corrected by hand, « Créer dans À faire » (ticket_create) and « Créer et lancer » (the lock first, then
// ticket_create and ticket_start), through the space's connection.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Heard, ListenEnded } from '@escouade/capacitor-mobile';
import { setLang } from '$shared/lib/i18n';
import { FakeSocket, tick } from '../test/fake-socket';
import { kanban } from './board.svelte';
import { useLock } from './lock';
import { nav } from './nav.svelte';
import {
  addCriterion,
  begin,
  defaultChoice,
  create,
  current,
  leave,
  listen,
  ready,
  removeCriterion,
  setCriterion,
  setTitle,
  stopListening,
  ticket,
  useDictation,
} from './newticket.svelte';
import { ALL, phone, startSpaces, stopSpaces } from './phone-spaces.svelte';

let sockets: FakeSocket[];
let asked: string[];
let answer: 'ok' | 'cancel';
let mic: boolean;
let listeners: { heard?: (e: Heard) => void; listenEnded?: (e: ListenEnded) => void };
let removed: number;

/** The system's dictation, as the test speaks. */
const say = (text: string, final = false) => listeners.heard?.({ text, final });

beforeEach(async () => {
  setLang('fr');
  localStorage.clear();
  sockets = [];
  asked = [];
  answer = 'ok';
  mic = true;
  listeners = {};
  removed = 0;
  phone.spaces = [];
  phone.filter = ALL;
  nav.tab = 'inbox';
  nav.sheet = 'ticket';
  Object.assign(kanban, {
    choice: { space: 'travail', project: 'p1' },
    lists: { travail: [{ id: 'p1', name: 'facturation', color: 'oklch(0.72 0.12 250)' }] },
    board: null,
    column: null,
    open: null,
    rejecting: null,
    busy: [],
    error: null,
  });
  useLock({
    unlock: async ({ reason }: { reason: string }) => {
      asked.push(reason);
      if (answer === 'cancel') throw new Error('cancelled');
    },
    lockState: async () => ({ screenLock: true, biometry: 'face' }),
  } as never);
  useDictation({
    listen: async () => {
      if (!mic) throw Object.assign(new Error('no dictation'), { code: 'NoDictation' });
    },
    stopListening: async () => {
      listeners.listenEnded?.({ reason: 'stopped' });
    },
    addListener: (async (name: 'heard' | 'listenEnded', fn: never) => {
      listeners[name] = fn;
      return {
        remove: async () => {
          removed++;
          delete listeners[name];
        },
      };
    }) as never,
  });
  startSpaces([{ id: 'travail', name: 'Travail', here: false, url: 'ws://127.0.0.1:2/remote', token: 'b' }], {
    open: (url) => {
      const s = new FakeSocket(url);
      sockets.push(s);
      return s;
    },
    delays: [10_000],
    every: 60_000,
  });
  sockets[0].welcome();
  await tick();
  begin();
});

afterEach(() => {
  leave();
  stopSpaces();
  useLock(null);
  useDictation(null);
});

describe('the dictation, live', () => {
  it('shows each phrase as it is heard and draws the title and the criteria from it', async () => {
    expect(ticket.choice).toEqual({ space: 'travail', project: 'p1' });
    expect(await listen()).toBe(true);
    expect(ticket.listening).toBe(true);
    say('Reste dû sur le PDF');
    expect(ticket.partial).toBe('Reste dû sur le PDF');
    expect(current().title).toBe('Reste dû sur le PDF');
    say('Reste dû sur le PDF après un avoir partiel.', true);
    expect(ticket.said).toBe('Reste dû sur le PDF après un avoir partiel.');
    expect(ticket.partial).toBe('');
    say('critère le PDF de FAC-38 montre le reste dû');
    expect(current()).toEqual({
      title: 'Reste dû sur le PDF après un avoir partiel',
      description: 'Reste dû sur le PDF après un avoir partiel.',
      criteria: ['Le PDF de FAC-38 montre le reste dû'],
    });
    // Stopped: the phrase under way is kept, the listeners removed.
    await stopListening();
    expect(ticket.listening).toBe(false);
    expect(ticket.said).toBe('Reste dû sur le PDF après un avoir partiel. critère le PDF de FAC-38 montre le reste dû');
    expect(removed).toBe(2);
    // What is heard after its end goes nowhere.
    say('encore', true);
    expect(ticket.said).not.toContain('encore');
  });

  it('says when the phone has no dictation, the keyboard’s remaining', async () => {
    mic = false;
    expect(await listen()).toBe(false);
    expect(ticket.listening).toBe(false);
    expect(ticket.noDictation).toBe(true);
    expect(removed).toBe(2);
    // The keyboard writes in the field.
    ticket.said = 'Export FEC. Critère : il passe le contrôle';
    expect(current().criteria).toEqual(['Il passe le contrôle']);
  });

  it('keeps what the user corrected while the dictation goes on', async () => {
    await listen();
    say('Relances à J+15. Critère : un mail part', true);
    setTitle('Relances automatiques à J+15');
    setCriterion(0, 'Un mail part quinze jours après l’échéance');
    say('critère : le client peut se désinscrire', true);
    expect(current().title).toBe('Relances automatiques à J+15');
    // The criteria corrected no longer follow what is said; one added by hand, one removed.
    expect(current().criteria).toEqual(['Un mail part quinze jours après l’échéance']);
    addCriterion();
    setCriterion(1, 'Le client peut se désinscrire');
    removeCriterion(0);
    expect(current().criteria).toEqual(['Le client peut se désinscrire']);
    // An empty criterion is not sent.
    addCriterion();
    expect(current().criteria).toEqual(['Le client peut se désinscrire']);
  });

  it('leaving stops the dictation', async () => {
    await listen();
    say('Un ticket');
    leave();
    expect(ticket.listening).toBe(false);
    expect(listeners.heard).toBeUndefined();
  });
});

describe('creating', () => {
  it('« Créer dans À faire »: ticket_create in the project, no lock, then the Kanban shows « À faire »', async () => {
    ticket.said = 'Reste dû sur le PDF après un avoir partiel. Critère : le PDF montre le reste dû';
    expect(ready()).toBe(true);
    const made = create(false);
    await tick();
    expect(ticket.busy).toBe('create');
    const call = sockets[0].calls().find((c) => c.cmd === 'ticket_create');
    expect(call?.args).toEqual({
      projectId: 'p1',
      draft: {
        title: 'Reste dû sur le PDF après un avoir partiel',
        description: 'Reste dû sur le PDF après un avoir partiel.',
        criteria: ['Le PDF montre le reste dû'],
        maxLoops: 5,
        after: [],
        branch: '',
      },
    });
    sockets[0].answer('ticket_create', { id: 't9', key: 'FAC-41' });
    expect(await made).toBe('FAC-41');
    expect(asked).toEqual([]);
    expect(sockets[0].calls().some((c) => c.cmd === 'ticket_start')).toBe(false);
    expect(nav).toMatchObject({ tab: 'kanban', sheet: null });
    expect(kanban.choice).toEqual({ space: 'travail', project: 'p1' });
    expect(kanban.column).toBe('todo');
    // The form is new again.
    expect(ticket.said).toBe('');
  });

  it('« Créer et lancer »: the lock first, naming the ticket and the space, then ticket_create and ticket_start', async () => {
    ticket.said = 'Export comptable au format FEC';
    const made = create(true);
    await tick();
    expect(asked).toEqual(['Créer et lancer « Export comptable au format FEC » ? · Escouade · Travail']);
    expect(ticket.busy).toBe('launch');
    sockets[0].answer('ticket_create', { id: 't9', key: 'FAC-42' });
    await tick();
    expect(sockets[0].calls().find((c) => c.cmd === 'ticket_start')?.args).toEqual({ id: 't9' });
    sockets[0].answer('ticket_start', null);
    expect(await made).toBe('FAC-42');
    expect(kanban.column).toBe('doing');
    expect(nav.tab).toBe('kanban');
  });

  it('a lock cancelled creates nothing, and the form stays as it was', async () => {
    answer = 'cancel';
    ticket.said = 'Export comptable au format FEC';
    expect(await create(true)).toBe(null);
    expect(sockets[0].calls().some((c) => c.cmd === 'ticket_create')).toBe(false);
    expect(ticket.said).toBe('Export comptable au format FEC');
    expect(nav.sheet).toBe('ticket');
  });

  it('nothing to create without a title or a project', async () => {
    ticket.said = '   critère : seul';
    expect(ready()).toBe(false);
    expect(await create(false)).toBe(null);
    ticket.said = 'Un titre';
    ticket.choice = null;
    expect(ready()).toBe(false);
    expect(sockets[0].calls().some((c) => c.cmd === 'ticket_create')).toBe(false);
  });

  it('says what the creation failed on, and that a ticket created did not start', async () => {
    ticket.said = 'Un ticket';
    const failed = create(false);
    await tick();
    sockets[0].answer('ticket_create', null, 'Projet introuvable');
    expect(await failed).toBe(null);
    expect(ticket.error).toBe('Le ticket n’a pas été créé : Projet introuvable');
    expect(nav.sheet).toBe('ticket');

    const half = create(true);
    await tick();
    sockets[0].answer('ticket_create', { id: 't9', key: 'FAC-43' });
    await tick();
    sockets[0].answer('ticket_start', null, 'Le Kanban est éteint');
    expect(await half).toBe('FAC-43');
    expect(kanban.column).toBe('todo');
    expect(kanban.error).toBe('FAC-43 est créé dans À faire, mais n’a pas démarré : Le Kanban est éteint');
  });
});

describe('what a space does not serve (ESC-834)', () => {
  it('never chooses for a ticket a space that does not serve its creation', () => {
    const at = (id: string, served: string[] | null) =>
      ({ id, name: id, here: false, conn: { state: 'open', served }, glance: null, box: null, at: 0 }) as never;
    kanban.lists = { travail: [{ id: 'p1', name: 'facturation', color: 'c' }], maison: [{ id: 'p2', name: 'site', color: 'c' }] };
    // The Kanban's space serves it: its project.
    phone.spaces = [at('travail', ['ticket_create']), at('maison', ['ticket_create'])];
    expect(defaultChoice()).toEqual({ space: 'travail', project: 'p1' });
    // It does not (a core of before): the first space that does.
    phone.spaces = [at('travail', ['board_glance']), at('maison', null)];
    expect(defaultChoice()).toEqual({ space: 'maison', project: 'p2' });
    phone.spaces = [at('travail', []), at('maison', [])];
    expect(defaultChoice()).toBeNull();
  });
});

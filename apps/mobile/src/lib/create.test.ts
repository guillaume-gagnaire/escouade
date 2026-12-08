// What the « + » makes from the phone (MO-10): the clone's address and folder read, its progress pushed then read again,
// its end told; a project from a folder of the server; an agent launched under the lock, never in Bypass.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '$shared/lib/i18n';
import { PROJECT_COLORS } from '$shared/lib/theme';
import { FakeSocket, tick } from '../test/fake-socket';
import {
  agentProjects,
  cloneable,
  failureOf,
  fileAttachment,
  folderOf,
  freeColor,
  launchAgent,
  making,
  projectFromFolder,
  readProjects,
  readClones,
  reachable,
  sizeOf,
  startClone,
  type CloneJob,
} from './create.svelte';
import { useLock } from './lock';
import { closeSheet, nav, openSheet } from './nav.svelte';
import { ALL, phone, startSpaces, stopSpaces } from './phone-spaces.svelte';

const job = (over: Partial<CloneJob> = {}): CloneJob => ({
  id: 'c1',
  url: 'https://github.com/acme/portail-v2.git',
  path: '/home/escouade/projets/portail-v2',
  name: 'portail-v2',
  state: 'running',
  percent: 0,
  line: '',
  noAccess: false,
  startedAt: 1,
  ...over,
});

describe('what the screens read', () => {
  beforeEach(() => setLang('fr'));

  it('names the folder as git does, and takes https or ssh addresses alone', () => {
    expect(folderOf('https://github.com/acme/portail-v2.git')).toBe('portail-v2');
    expect(folderOf('git@github.com:acme/api.git/')).toBe('api');
    expect(folderOf('ssh://git@host/acme/web')).toBe('web');
    for (const ok of ['https://github.com/acme/api.git', 'git@github.com:acme/api.git', 'ssh://git@host:22/acme/api']) {
      expect(cloneable(ok), ok).toBe(true);
    }
    for (const no of ['', 'http://github.com/acme/api', '/srv/git/api.git', 'file:///srv/api', 'https://', 'acme/api']) {
      expect(cloneable(no), no).toBe(false);
    }
  });

  it('greys « Ce poste » and a space that does not answer; offers a colour no project has', () => {
    const open = { state: 'open' } as never;
    const lost = { state: 'lost', lostAt: 1, tries: 1 } as never;
    expect(reachable({ id: 'here', name: 'Ce poste', here: true, conn: open, glance: null, box: null, at: 0 })).toBe(false);
    expect(reachable({ id: 't', name: 'Travail', here: false, conn: open, glance: null, box: null, at: 0 })).toBe(true);
    expect(reachable({ id: 't', name: 'Travail', here: false, conn: lost, glance: null, box: null, at: 0 })).toBe(false);
    expect(freeColor([{ color: PROJECT_COLORS[0] }])).toBe(PROJECT_COLORS[1]);
    expect(freeColor(PROJECT_COLORS.map((color) => ({ color })))).toBe(PROJECT_COLORS[0]);
  });

  it('hides what a space does not serve (ESC-834): no project made, no agent launched there', () => {
    const older = { state: 'open', served: ['space_glance', 'board_glance'] } as never;
    const all = { state: 'open', served: ['clone_start', 'fs_browse', 'agent_launch'] } as never;
    const at = (id: string, conn: never) => ({ id, name: id, here: false, conn, glance: null, box: null, at: 0 });
    expect(reachable(at('vieux', older))).toBe(false);
    expect(reachable(at('neuf', all))).toBe(true);
    const project = { id: 'p', name: 'api', color: 'c' };
    const list = agentProjects([at('vieux', older), at('neuf', all)], { vieux: [project], neuf: [project] });
    expect(list.map((o) => o.space.id)).toEqual(['neuf']);
  });

  it('says the bytes, and a clone without access as what to do on the space', () => {
    expect(sizeOf(38.2 * 1024 * 1024)).toBe('38 Mo');
    expect(sizeOf(512)).toBe('1 Ko');
    expect(sizeOf(3 * 1024 ** 3)).toBe('3.0 Go');
    expect(failureOf('Travail', job({ state: 'failed', noAccess: true, error: 'x' }))).toBe(
      'Travail n’a pas accès à ce dépôt : ajoute sa clé SSH au dépôt, ou une adresse https publique.',
    );
    expect(failureOf('Travail', job({ state: 'failed', error: 'Le disque du serveur est plein : …' }))).toBe(
      'Le disque du serveur est plein : …',
    );
  });

  it('joins a picture made smaller, a PDF in base64, a text as it is; refuses the rest and what is too heavy', async () => {
    const photo = async (f: File) => ({ name: f.name.replace(/\..*$/, '.jpg'), mediaType: 'image/jpeg', data: 'AAAA', url: 'x' });
    expect(await fileAttachment(new File(['x'], 'tableau.png', { type: 'image/png' }), photo)).toEqual({
      name: 'tableau.jpg',
      mediaType: 'image/jpeg',
      data: 'AAAA',
    });
    expect(await fileAttachment(new File(['%PDF'], 'devis.pdf', { type: 'application/pdf' }), photo)).toEqual({
      name: 'devis.pdf',
      mediaType: 'application/pdf',
      data: btoa('%PDF'),
    });
    expect(await fileAttachment(new File(['# notes'], 'notes.md', { type: '' }), photo)).toEqual({
      name: 'notes.md',
      mediaType: 'text/plain',
      data: '# notes',
    });
    expect(await fileAttachment(new File(['x'], 'app.exe', { type: 'application/octet-stream' }), photo)).toBe(
      'Joins une image, un PDF ou un texte.',
    );
    const heavy = new File([new Uint8Array(8 * 1024 * 1024 + 1)], 'gros.pdf', { type: 'application/pdf' });
    expect(await fileAttachment(heavy, photo)).toMatch(/trop lourd/);
  });
});

describe('through the space’s connection', () => {
  let sockets: FakeSocket[];
  let asked: string[];
  let answer: 'ok' | 'cancel';
  const facturation = { id: 'p1', name: 'facturation', color: 'oklch(0.72 0.12 250)' };

  beforeEach(async () => {
    setLang('fr');
    localStorage.clear();
    sockets = [];
    asked = [];
    answer = 'ok';
    phone.spaces = [];
    phone.filter = ALL;
    making.clones = [];
    making.told = null;
    making.projects = {};
    closeSheet();
    useLock({
      unlock: async ({ reason }: { reason: string }) => {
        asked.push(reason);
        if (answer === 'cancel') throw new Error('cancelled');
      },
      lockState: async () => ({ screenLock: true, biometry: 'face' }),
    } as never);
    startSpaces(
      [
        { id: 'here', name: 'Ce poste', here: true, url: 'ws://127.0.0.1:1/remote', token: 'a' },
        { id: 'travail', name: 'Travail', here: false, url: 'ws://127.0.0.1:2/remote', token: 'b' },
      ],
      {
        open: (url) => {
          const s = new FakeSocket(url);
          sockets.push(s);
          return s;
        },
        delays: [10_000],
        every: 60_000,
      },
    );
    for (const s of sockets) s.welcome();
    await tick();
  });
  afterEach(() => {
    stopSpaces();
    useLock(null);
  });

  const travail = () => sockets[1];

  it('starts a clone on the server, follows the progress it pushes, and never goes back', async () => {
    const started = startClone('travail', ' https://github.com/acme/portail-v2.git ', '/home/escouade/projets', '', 'portail-v2', 'c');
    await tick();
    const call = travail()
      .calls()
      .find((c) => c.cmd === 'clone_start')!;
    expect(call.args).toMatchObject({
      url: 'https://github.com/acme/portail-v2.git',
      parent: '/home/escouade/projets',
      folder: '',
      project: { name: 'portail-v2', color: 'c' },
    });
    const channel = Number(String(call.args.progress).replace('__CHANNEL__:', ''));
    travail().answer('clone_start', job());
    expect((await started).id).toBe('c1');
    travail().json({ t: 'channel', channel, data: job({ percent: 54, received: 40_000_000, line: 'Receiving objects:  64%' }) });
    expect(making.clones[0].job.percent).toBe(54);
    // A late message of a smaller share is left.
    travail().json({ t: 'channel', channel, data: job({ percent: 20 }) });
    expect(making.clones[0].job.percent).toBe(54);
    // Ready while its sheet is open: the sheet says it, no band.
    openSheet('newProject');
    travail().json({ t: 'channel', channel, data: job({ state: 'ready', percent: 100, projectId: 'p9' }) });
    expect(making.clones[0].job).toMatchObject({ state: 'ready', projectId: 'p9' });
    expect(making.told).toBeNull();
    // An end stays an end.
    travail().json({ t: 'channel', channel, data: job({ percent: 60 }) });
    expect(making.clones[0].job.state).toBe('ready');
    expect(nav.sheet).toBe('newProject');
  });

  it('reads again a clone that ran when the phone came back, and tells its end in a band', async () => {
    making.clones = [{ space: 'travail', job: job({ percent: 30 }) }];
    const read = readClones();
    await tick();
    travail().answer('clone_jobs', [
      job({ state: 'failed', noAccess: true, error: 'Permission denied (publickey)' }),
      job({ id: 'other', state: 'ready' }),
    ]);
    await read;
    expect(making.clones).toHaveLength(1);
    expect(making.clones[0].job.state).toBe('failed');
    expect(making.told).toEqual({ space: 'travail', job: making.clones[0].job });
  });

  it('makes a project of a folder of the server, its name the folder’s', async () => {
    const made = projectFromFolder('travail', '/home/escouade/projets/api', '', 'c');
    await tick();
    expect(
      travail()
        .calls()
        .find((c) => c.cmd === 'folder_project')?.args,
    ).toEqual({
      path: '/home/escouade/projets/api',
      name: 'api',
      color: 'c',
    });
    travail().answer('folder_project', { id: 'p3', name: 'api' });
    expect(await made).toEqual({ id: 'p3', name: 'api' });
  });

  it('lists the projects of the spaces that answer, and launches an agent under the lock, never in Bypass', async () => {
    const read = readProjects();
    await tick();
    travail().answer('board_glance', { projects: [facturation], projectId: null, counts: {}, tickets: [] });
    sockets[0].answer('board_glance', { projects: [{ id: 'h1', name: 'perso', color: 'c' }], projectId: null, counts: {}, tickets: [] });
    await read;
    expect(
      travail()
        .calls()
        .find((c) => c.cmd === 'board_glance')?.args,
    ).toEqual({});
    const list = agentProjects(phone.spaces, making.projects);
    expect(list.map((o) => `${o.space.name}/${o.project.name}`)).toEqual(['Ce poste/perso', 'Travail/facturation']);
    const space = phone.spaces[1];
    await expect(launchAgent(space, facturation, 'Salut', [], true, 'bypassPermissions')).rejects.toMatch(/au poste/);
    expect(
      travail()
        .calls()
        .some((c) => c.cmd === 'agent_launch'),
    ).toBe(false);
    answer = 'cancel';
    expect(await launchAgent(space, facturation, 'Ajoute l’export', [], true, 'default')).toBe('cancelled');
    expect(
      travail()
        .calls()
        .some((c) => c.cmd === 'agent_launch'),
    ).toBe(false);
    answer = 'ok';
    const a = { name: 'devis.pdf', mediaType: 'application/pdf', data: 'JVBE' };
    const launched = launchAgent(space, facturation, '  Ajoute l’export  ', [a], false, 'acceptEdits');
    await tick();
    expect(asked.at(-1)).toBe('Lancer un agent dans facturation · Escouade · Travail');
    expect(
      travail()
        .calls()
        .find((c) => c.cmd === 'agent_launch')?.args,
    ).toEqual({
      projectId: 'p1',
      text: 'Ajoute l’export',
      attachments: [a],
      isolated: false,
      mode: 'acceptEdits',
    });
    travail().answer('agent_launch', { id: 'a1', name: 'export' });
    expect(await launched).toEqual({ id: 'a1', name: 'export' });
  });
});

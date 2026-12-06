// The preview of « Partager » (TU-1) as the tests of TU-4 give it: « facturation » for Acme.
import type { SharePreview } from '../lib/team-share.svelte';

export const ACME = 'ac'.repeat(16);

export const sharePreview = (over: Partial<SharePreview> = {}): SharePreview => ({
  project: 'p1',
  name: 'facturation',
  team: ACME,
  teamName: 'Acme',
  repos: [
    {
      folder: '',
      address: 'git@github.com:acme/facturation.git',
      remotes: [
        {
          name: 'origin',
          url: 'git@github.com:acme/facturation.git',
          folder: '',
          host: 'github.com',
          path: 'acme/facturation',
          forge: 'GitHub',
          scheme: 'ssh',
          usable: true,
        },
      ],
    },
  ],
  address: 'git@github.com:acme/facturation.git',
  pour: {
    files: [
      { id: 'f1', key: 'FAC-1', title: 'Un', column: 'todo', external: false, poured: false, problem: null },
      { id: 'f2', key: 'FAC-2', title: 'Deux', column: 'todo', external: false, poured: true, problem: null },
    ],
    locals: [
      { id: 'l1', key: 'FAC-3', title: 'Trois', column: 'todo', external: false, poured: false, problem: null },
      { id: 'l2', key: 'FAC-4', title: 'Quatre', column: 'todo', external: false, poured: false, problem: 'illisible' },
    ],
    folder: '.escouade/tickets',
    docs: {
      state: 'pending',
      pages: ['spec/a.md'],
      decisions: ['decisions/x.md', 'decisions/y.md'],
      documents: [],
      memory: 'pending',
      memories: ['m'],
    },
  },
  members: 5,
  admin: true,
  listed: null,
  shared: false,
  blocks: [],
  resume: null,
  proposal: null,
  ...over,
});

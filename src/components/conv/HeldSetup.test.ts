import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import { agent, fakeBackend, project, resetApp } from '../../test/ipc';
import HeldSetup from './HeldSetup.svelte';

beforeEach(() => {
  cleanup();
  setLang('fr');
  resetApp();
});

const on = (setup: boolean) =>
  agent({ worktree: { path: '/w', branch: 'pr-12', baseBranch: 'main', stranger: { author: 'mallory', setup } } });

it('runs the setup on a stranger’s code on a click alone', async () => {
  const backend = fakeBackend();
  app.projects = [project({ worktreeSetup: [{ id: 's', command: 'npm install', shell: '', cwd: '' }] })];
  const a = on(false);
  render(HeldSetup, { agent: a });
  await userEvent.click(screen.getByRole('button', { name: 'Lancer le setup (code de mallory)' }));
  expect(backend.called('run_held_setup')).toEqual([{ cmd: 'run_held_setup', args: { id: a.id } }]);
  cleanup();
  render(HeldSetup, { agent: on(true) });
  expect(screen.queryByRole('button')).toBeNull();
});

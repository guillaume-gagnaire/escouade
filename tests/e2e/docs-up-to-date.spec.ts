// The spec always up to date (ESC-263), with the fake claude: a ticket that changes how the product behaves keeps the
// spec as the one line on .escouade/spec/ asks (a page written by Escouade's docs tools), and no decision (ESC-844);
// validated, the page goes with the code and the register of decisions is left as it was. The Docs tab that showed the
// page compared to the code left the window (ESC-847).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { addProject, expect, test } from './fixture';

test.use({ preStart: { run: () => ({ mcpEnabled: true }) } });

test('a ticket that changes the product keeps the spec, merged with its code, without a decision', async ({ app }) => {
  test.setTimeout(240_000);
  const { page } = app;
  await page.setViewportSize({ width: 1440, height: 900 });
  const git = (...args: string[]) => execFileSync('git', args, { cwd: app.repo, encoding: 'utf8' });
  // The spec the project has: a page of its subject Paiement.
  const spec = path.join(app.repo, '.escouade', 'spec', 'paiement');
  fs.mkdirSync(spec, { recursive: true });
  fs.writeFileSync(
    path.join(spec, 'echeances.md'),
    '---\ntitle: "Échéances"\nsubject: "Paiement"\nsources: []\ntickets: []\ndecisions: []\ncompared: null\n---\n\n# Échéances\n\nTrois échéances au plus.\n',
  );
  fs.writeFileSync(path.join(app.repo, 'paiement.ts'), 'export const MAX_INSTALMENTS = 3;\n');
  // The register of decisions it already has (ESC-844: an archive, never touched by a validation).
  const register = path.join(app.repo, '.escouade', 'decisions');
  fs.mkdirSync(register, { recursive: true });
  const first = path.join(register, '0001-trois-echeances.md');
  fs.writeFileSync(
    first,
    '---\nnumber: 1\nid: "trois-echeances"\ntitle: "Trois échéances"\ndate: "2026-10-30"\nstate: "accepted"\n---\n\n## Décision\n\nTrois échéances au plus.\n',
  );
  const before = fs.readFileSync(first, 'utf8');
  git('add', '.');
  git('commit', '-qm', 'spec et code');
  await addProject(page, app.repo, { firstAgent: false, name: 'Portail' });

  // The ticket: its agent keeps the spec ([spec:Portail]) before handing it in.
  const tabs = page.getByRole('group', { name: 'Vue du projet' });
  await tabs.getByRole('button', { name: 'Kanban' }).click();
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  await page.getByRole('textbox', { name: 'Titre du ticket' }).fill('Quatre échéances [ok] [spec:Portail]');
  await page.getByRole('button', { name: 'Ajouter', exact: true }).click();
  const review = page.getByRole('region', { name: 'À tester' });
  await expect(review.getByText('POR-1', { exact: true })).toBeVisible({ timeout: 60_000 });
  // In its own worktree until it is validated: the project's folder still says three.
  const own = path.join(app.repo, '.escouade', 'spec', 'paiement', 'echeances.md');
  expect(fs.readFileSync(own, 'utf8')).toContain('Trois échéances au plus.');
  await review.getByRole('button', { name: 'Valider et merger' }).click();
  const done = page.getByRole('region', { name: 'Terminé' });
  await expect(done.getByText('Mergé dans main · squash')).toBeVisible({ timeout: 60_000 });
  // Merged with the code: the page, naming its ticket. No decision asked nor numbered by the validation (ESC-844): the
  // register is as it was, byte for byte.
  const merged = fs.readFileSync(own, 'utf8');
  expect(merged).toContain('Quatre échéances au plus (POR-1).');
  expect(merged).toContain('tickets: ["POR-1"]');
  expect(fs.readdirSync(register)).toEqual(['0001-trois-echeances.md']);
  expect(fs.readFileSync(first, 'utf8')).toBe(before);

  // Nothing committed by Escouade since the ticket's merge.
  expect(git('log', '-1', '--format=%s').trim()).toBe('feat: travail du faux claude [POR-1]');
});

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { testKey } from './minisign.mjs';

// The ports and the App's test values, shared by playwright.config.ts and the specs. None is a secret: the fake
// GitHub knows them, and the real App's live in Coolify only.
export const STORE_PORT = Number(process.env.STORE_PORT ?? 3000);
export const FAKE_GITHUB_PORT = Number(process.env.FAKE_GITHUB_PORT ?? 3010);
export const FAKE_SMTP_PORT = Number(process.env.FAKE_SMTP_PORT ?? 3025);
export const SITE = `http://localhost:${STORE_PORT}`;
export const FAKE_GITHUB = `http://127.0.0.1:${FAKE_GITHUB_PORT}`;

export const E2E_APP = {
  GITHUB_APP_ID: '1',
  GITHUB_APP_CLIENT_ID: 'Iv23liFakeStore',
  GITHUB_APP_CLIENT_SECRET: 'e2e-client-secret',
  GITHUB_WEBHOOK_SECRET: 'e2e-webhook-secret',
};

// The administrator of the review queue in the end-to-end tests (STORE-8): a login of the fake GitHub, whose id is
// drawn from it as the fake draws it, set in the store's STORE_ADMINS.
export const E2E_ADMIN_LOGIN = 'store-review-admin';
export const E2E_ADMIN_ID = 100_000 + (parseInt(createHash('sha256').update(E2E_ADMIN_LOGIN).digest('hex').slice(0, 8), 16) % 900_000_000);

/** The chief of the squad on the fake GitHub, and the app's repository there (STORE_FIRST_PARTY_REPO; ESC-317). */
export const E2E_CHEF_LOGIN = 'escouade-chef';
export const E2E_FIRST_PARTY_REPO = `${E2E_CHEF_LOGIN}/escouade-app`;

/**
 * The signing key of the end-to-end tests: made once in the system's temporary folder (never in the repository),
 * the same for the runner and its workers; its public half is the store's STORE_KEYS_DIR during the run, as the backup
 * (`backup.pub`: every role, ESC-592), since the runs seal plugins of the first hand and third parties' alike.
 */
/** The id of the end-to-end tests' key, as the store names it (its `backup.pub`): seeded seals are in its name. */
export function e2eKeyId(): string {
  const line = readFileSync(join(e2eKey().keys, 'backup.pub'), 'utf8').trim().split(/\r?\n/).at(-1)!;
  return Buffer.from(line, 'base64').subarray(2, 10).reverse().toString('hex').toUpperCase();
}

export function e2eKey(): { dir: string; keys: string; secret: string } {
  const dir = join(tmpdir(), 'escouade-store-e2e-key-2');
  const keys = join(dir, 'keys');
  const secret = join(dir, 'store.key');
  if (!existsSync(secret)) {
    mkdirSync(keys, { recursive: true });
    const k = testKey();
    writeFileSync(join(keys, 'backup.pub'), k.pub);
    writeFileSync(secret, k.secret);
  }
  return { dir, keys, secret };
}

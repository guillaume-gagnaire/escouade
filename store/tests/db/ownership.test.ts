import { createHash, randomBytes } from 'node:crypto';
import pg from 'pg';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { accountView, applyWebhook, signIn, type Account } from '../../server/utils/accounts';
import { recheckAccess } from '../../server/utils/access';
import { claimPlugin, repoClaims } from '../../server/utils/author';
import { migrateDb, openDb, type Db } from '../../server/utils/db';
import { GithubError, type GithubInstallation, type GithubRepo } from '../../server/utils/github';
import { answerRequest, mcpResource, registerClient, startAuthorization, tokenRequest } from '../../server/utils/oauth';
import type { Source } from '../../server/utils/source';
import { publishVersion, repoChoices, startSubmission, type Deps } from '../../server/utils/submissions';

// Who may submit, publish and take over a plugin (docs/STORE.md §2.1 and §2.2): the account that administers its
// repository on GitHub, asked of GitHub at each of these steps, never inferred from an installation it can see. What
// each account sees of an installation is kept apart, and asked again when a token is refreshed. Against a real
// PostgreSQL (TEST_DATABASE_URL alone, emptied first; skipped without it), with a GitHub in memory.
const url = process.env.TEST_DATABASE_URL;
const SECRET = 's'.repeat(64);
const SITE = 'https://store.example';
const T0 = new Date('2026-12-18T10:00:00Z');
const HOUR = 3600_000;
const DAY = 24 * HOUR;
const later = (ms: number) => new Date(T0.getTime() + ms);

const ACME = { id: 5001, login: 'acme' };
const INTERN = { id: 5002, login: 'intern' };
const OFFICIAL = { id: 901, full_name: 'acme/official', private: false };
const SECOND = { id: 902, full_name: 'acme/second', private: false };
const INSTALLATION: GithubInstallation = {
  id: 77,
  account: { id: ACME.id, login: ACME.login, type: 'Organization' },
  repository_selection: 'all',
};

type Role = 'admin' | 'write' | 'read' | 'none';

/** GitHub in memory: each login's role on each repository, and the logins' ids. */
function fakeGithub() {
  const roles = new Map<string, Role>();
  const ids = new Map<string, number>([
    [ACME.login, ACME.id],
    [INTERN.login, INTERN.id],
  ]);
  const asked: string[] = [];
  let down = false;
  const role = (repo: string, login: string, r: Role) => roles.set(`${repo} ${login}`, r);
  const source = {
    async repo(name: string) {
      return { id: name === SECOND.full_name ? SECOND.id : OFFICIAL.id, fullName: name, private: false };
    },
    async resolve() {
      return { commit: 'c'.repeat(40), date: null };
    },
    async permission(name: string, login: string) {
      asked.push(`${name} ${login}`);
      if (down) throw new GithubError('GitHub answered 502', 502);
      const id = ids.get(login);
      if (id === undefined) return null;
      const r = roles.get(`${name} ${login}`) ?? 'none';
      return { id, access: r !== 'none', admin: r === 'admin' };
    },
  } as unknown as Source;
  return { source, role, ids, asked, down: (on: boolean) => (down = on) };
}

const perms = (r: Role) => ({
  admin: r === 'admin',
  maintain: r === 'admin',
  push: r === 'admin' || r === 'write',
  triage: r !== 'none',
  pull: r !== 'none',
});
const listed = (repo: GithubRepo, r?: Role) => (r ? { ...repo, permissions: perms(r) } : repo);

describe.skipIf(!url)('who owns a plugin: the repository’s administrators, asked of GitHub', () => {
  let pool: pg.Pool;
  let db: Db;
  let gh: ReturnType<typeof fakeGithub>;
  let deps: Pick<Deps, 'source'>;
  const q = async (sql: string, params: unknown[] = []) => (await pool.query(sql, params)).rows;

  const signInAs = async (who: { id: number; login: string }, repos: GithubRepo[], at = T0): Promise<Account> =>
    (
      await signIn(
        db,
        {
          user: { id: who.id, login: who.login, name: null, avatar_url: null },
          token: { token: `ghu_${who.login}`, expiresAt: null },
          installations: [{ installation: INSTALLATION, repos }],
        },
        SECRET,
        at,
      )
    ).account;
  const names = async (a: Account) => (await repoChoices(db, a.id)).map((r) => r.fullName);

  /** A version of acme/official that passed its checks, by `who`, waiting for its click. */
  const ready = async (who: Account, plugin = 'io.github.acme.official') =>
    (
      await q(
        `insert into versions (plugin_id, account_id, origin, installation_id, repo_id, repo_full_name, tag, commit, version, state, checks, manifest, version_json, version_sha256)
         values ($1, $2, 'author', $3, $4, $5, 'v0.3.0', $6, '0.3.0', 'ready', '[]', '{}', '{}', 'f') returning id`,
        [plugin, who.id, INSTALLATION.id, OFFICIAL.id, OFFICIAL.full_name, 'c'.repeat(40)],
      )
    )[0].id as number;

  beforeAll(async () => {
    const admin = new pg.Client({ connectionString: url });
    await admin.connect();
    await admin.query(
      'drop schema if exists drizzle cascade; drop schema if exists pgboss cascade; drop schema public cascade; create schema public;',
    );
    await admin.end();
    ({ pool, db } = openDb(url!));
    await migrateDb(db, './server/db/migrations');
  });
  beforeEach(async () => {
    await pool.query(
      'truncate accounts, sessions, installations, installation_repos, account_installations, audit, plugins, versions, oauth_clients, oauth_grants, oauth_tokens, oauth_requests cascade',
    );
    gh = fakeGithub();
    deps = { source: () => gh.source };
    gh.role(OFFICIAL.full_name, ACME.login, 'admin');
    gh.role(SECOND.full_name, ACME.login, 'admin');
    gh.role(OFFICIAL.full_name, INTERN.login, 'read');
  });
  afterAll(async () => {
    await pool?.end();
  });

  it('keeps what each account sees of an installation apart: the last to sign in rewrites no one else’s', async () => {
    const acme = await signInAs(ACME, [listed(OFFICIAL, 'admin'), listed(SECOND, 'admin')]);
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'read')]);
    expect(await names(acme)).toEqual([OFFICIAL.full_name, SECOND.full_name]);
    expect(await names(intern)).toEqual([OFFICIAL.full_name]);
    expect((await accountView(db, intern)).installations.map((i) => i.repos)).toEqual([[OFFICIAL.full_name]]);
    // The installation's administrator comes back: the member still reaches what GitHub showed them, nothing more.
    await signInAs(ACME, [listed(OFFICIAL, 'admin'), listed(SECOND, 'admin')], later(HOUR));
    expect(await names(intern)).toEqual([OFFICIAL.full_name]);
    expect((await repoChoices(db, intern.id))[0]).toMatchObject({ admin: false });
    expect((await repoChoices(db, acme.id)).map((r) => r.admin)).toEqual([true, true]);
  });

  it('refuses a submission from an account that does not administer the repository, as GitHub says at that moment', async () => {
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'read')]);
    expect(await startSubmission(db, deps, intern, { repo: OFFICIAL.full_name, tag: 'v0.3.0' }, T0)).toEqual({ error: 'not-admin' });
    expect(await names(intern)).toEqual([OFFICIAL.full_name]);
    // A listing without permissions (an account of before, or GitHub's silence) is asked at the submission.
    const acme = await signInAs(ACME, [OFFICIAL, SECOND]);
    expect((await repoChoices(db, acme.id)).map((r) => r.admin)).toEqual([null, null]);
    gh.role(SECOND.full_name, ACME.login, 'write');
    expect(await startSubmission(db, deps, acme, { repo: SECOND.full_name, tag: 'v0.3.0' }, T0)).toEqual({ error: 'not-admin' });
    expect(await startSubmission(db, deps, acme, { repo: OFFICIAL.full_name, tag: 'v0.3.0' }, T0)).toMatchObject({ again: false });
    expect(gh.asked).toContain(`${OFFICIAL.full_name} acme`);
    expect(await q('select account_id, repo_full_name from versions')).toEqual([
      { account_id: acme.id, repo_full_name: OFFICIAL.full_name },
    ]);
  });

  it('asks GitHub again at publication: an administrator who lost the right publishes nothing', async () => {
    gh.role(OFFICIAL.full_name, INTERN.login, 'admin');
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'admin')]);
    const id = await ready(intern);
    gh.role(OFFICIAL.full_name, INTERN.login, 'read');
    expect(await publishVersion(db, deps, intern, id, { categories: 'tools' }, T0)).toEqual({ error: 'not-admin' });
    expect(await q('select id from plugins')).toEqual([]);
    gh.role(OFFICIAL.full_name, INTERN.login, 'admin');
    expect(await publishVersion(db, deps, intern, id, { categories: 'tools' }, T0)).toEqual({ ok: true });
    expect(await q('select account_id from plugins')).toEqual([{ account_id: intern.id }]);
  });

  it('refuses when the login now names another GitHub user, and when GitHub does not answer', async () => {
    const acme = await signInAs(ACME, [listed(OFFICIAL, 'admin')]);
    gh.ids.set(ACME.login, 9999);
    expect(await startSubmission(db, deps, acme, { repo: OFFICIAL.full_name, tag: 'v0.3.0' }, T0)).toEqual({ error: 'not-admin' });
    expect((await repoChoices(db, acme.id))[0]).toMatchObject({ admin: false });
    gh.ids.set(ACME.login, ACME.id);
    gh.down(true);
    expect(await startSubmission(db, deps, acme, { repo: OFFICIAL.full_name, tag: 'v0.3.0' }, T0)).toEqual({ error: 'github' });
    expect(await q('select id from versions')).toEqual([]);
  });

  it('asks again what an account reaches once its view is older than the GitHub token’s 8 hours (a session)', async () => {
    gh.role(OFFICIAL.full_name, INTERN.login, 'admin');
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'admin')]);
    gh.role(OFFICIAL.full_name, INTERN.login, 'none');
    await recheckAccess(db, deps, intern, 8 * HOUR, later(HOUR));
    expect(gh.asked).toEqual([]);
    expect(await names(intern)).toEqual([OFFICIAL.full_name]);
    await recheckAccess(db, deps, intern, 8 * HOUR, later(9 * HOUR));
    expect(gh.asked).toEqual([`${OFFICIAL.full_name} intern`]);
    expect(await names(intern)).toEqual([]);
  });

  it('asks GitHub again when an MCP token is refreshed', async () => {
    gh.role(OFFICIAL.full_name, INTERN.login, 'admin');
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'admin')]);
    const client = await registerClient(db, { client_name: 'Claude Code', redirect_uris: ['http://127.0.0.1:33418/callback'] }, T0);
    if ('error' in client) throw new Error(client.error);
    const v = randomBytes(32).toString('base64url');
    const started = await startAuthorization(
      db,
      {
        client_id: client.client_id,
        redirect_uri: 'http://127.0.0.1:33418/callback',
        response_type: 'code',
        code_challenge: createHash('sha256').update(v).digest('base64url'),
        code_challenge_method: 'S256',
        scope: 'author',
        resource: mcpResource(SITE),
        state: 'x',
      },
      SITE,
      T0,
    );
    if (!('request' in started)) throw new Error('no request');
    const answered = await answerRequest(db, {}, SITE, intern, started.request, true, T0);
    const code = new URL(answered!.redirect).searchParams.get('code')!;
    const first = await tokenRequest(
      db,
      {},
      SITE,
      { grant_type: 'authorization_code', client_id: client.client_id, code, code_verifier: v },
      T0,
      deps,
    );
    if ('error' in first) throw new Error(first.error);
    gh.role(OFFICIAL.full_name, INTERN.login, 'read');
    const again = await tokenRequest(
      db,
      {},
      SITE,
      { grant_type: 'refresh_token', client_id: client.client_id, refresh_token: first.refresh_token },
      later(2 * HOUR),
      deps,
    );
    expect(again).toHaveProperty('access_token');
    expect(gh.asked).toEqual([`${OFFICIAL.full_name} intern`]);
    expect((await repoChoices(db, intern.id))[0]).toMatchObject({ admin: false });
  });

  it('opens « Reprendre » 30 days after a transfer, to an administrator of the repository alone', async () => {
    const lea = await signInAs({ id: 5003, login: 'lea' }, []);
    await q(
      `insert into plugins (id, account_id, repo_id, repo_full_name, installation_id, categories) values ('io.github.lea.official', $1, $2, 'lea/official', 1, '["tools"]')`,
      [lea.id, OFFICIAL.id],
    );
    await applyWebhook(db, 'repository', 'moved-1', { action: 'transferred', repository: OFFICIAL }, T0);
    // A member who only reads the repository where it landed is offered no claim, and cannot take it.
    const intern = await signInAs(INTERN, [listed(OFFICIAL, 'read')]);
    expect(await repoClaims(db, intern, T0)).toEqual([]);
    expect(await claimPlugin(db, deps, intern, 'io.github.lea.official', null, T0)).toEqual({ error: 'not-admin' });
    // Its administrator is offered it 30 days; past them, the claim is closed.
    const acme = await signInAs(ACME, [listed(OFFICIAL, 'admin')]);
    expect(await repoClaims(db, acme, later(29 * DAY))).toMatchObject([{ id: 'io.github.lea.official' }]);
    expect(await repoClaims(db, acme, later(31 * DAY))).toEqual([]);
    expect(await claimPlugin(db, deps, acme, 'io.github.lea.official', null, later(31 * DAY))).toEqual({ error: 'not-found' });
    // GitHub's listing said admin, GitHub says otherwise at the click: refused; then said again, taken.
    gh.role(OFFICIAL.full_name, ACME.login, 'write');
    expect(await claimPlugin(db, deps, acme, 'io.github.lea.official', null, T0)).toEqual({ error: 'not-admin' });
    gh.role(OFFICIAL.full_name, ACME.login, 'admin');
    expect(await claimPlugin(db, deps, acme, 'io.github.lea.official', null, later(29 * DAY))).toEqual({ ok: true });
    expect(await q('select account_id from plugins')).toEqual([{ account_id: acme.id }]);
  });
});

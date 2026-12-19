import { and, asc, eq, isNull, lt, or } from 'drizzle-orm';
import { accountRepos, installationRepos } from '../db/schema';
import type { Account } from './accounts';
import type { Db } from './db';
import { GithubError } from './github';
import type { Source } from './source';

// Who may act for a repository on the store (ESC-952, docs/STORE.md §2.1): the account that administers it on GitHub.
// GitHub lists an installation of the App to anyone with an explicit access to one of its repositories, reading
// included, so what an account sees gives no right by itself. The store asks GitHub, through the App's installation,
// what the account's GitHub user may do on the repository, at each step that makes or moves a plugin (a submission,
// a publication, a take-over), and asks again what has grown old in an account's view when one of its tokens is
// refreshed (a session past the 8 hours of its GitHub token, an MCP token at each refresh).

/** How old an account's view may grow before a session asks GitHub again: the life of the GitHub token it held. */
export const SESSION_RECHECK_MS = 8 * 3600_000;
/** How old it may grow before an MCP token's refresh asks again: the access token's hour. */
export const MCP_RECHECK_MS = 3600_000;
/** Repositories asked again at once, at most: a view past it is asked over the next refreshes. */
export const RECHECK_MAX = 25;

export type GithubAsk = { source: (installationId: number) => Source };
export type Administers = 'admin' | 'not-admin' | 'github';

/**
 * Whether `account` administers `repo` on GitHub now, as GitHub says it through the installation: the user GitHub
 * names must be the account's own (a login renamed and taken by someone else administers nothing of theirs). What it
 * says is kept in the account's view; GitHub not answering is `github`, never a yes.
 */
export async function administers(
  db: Db,
  ask: GithubAsk,
  account: Pick<Account, 'id' | 'githubId' | 'login'>,
  repo: { installationId: number; repoId: number; fullName: string },
  now = new Date(),
): Promise<Administers> {
  let said: { id: number; access: boolean; admin: boolean } | null;
  try {
    said = await ask.source(repo.installationId).permission(repo.fullName, account.login);
  } catch (e) {
    console.error('[store] access:', e instanceof GithubError ? e.message : e);
    return 'github';
  }
  const admin = !!said && said.id === account.githubId && said.admin;
  await db
    .update(accountRepos)
    .set({ admin, checkedAt: now })
    .where(
      and(
        eq(accountRepos.accountId, account.id),
        eq(accountRepos.installationId, repo.installationId),
        eq(accountRepos.repoId, repo.repoId),
      ),
    );
  return admin ? 'admin' : 'not-admin';
}

/**
 * Asks GitHub again what `account` may do on the repositories of its view not asked for `maxAge` (or never), the
 * oldest first, `RECHECK_MAX` at most: a repository it no longer reaches leaves its view, one it no longer
 * administers stays, marked. GitHub not answering leaves the view as it was (each step that grants asks anyway).
 */
export async function recheckAccess(
  db: Db,
  ask: GithubAsk,
  account: Pick<Account, 'id' | 'githubId' | 'login'>,
  maxAge: number,
  now = new Date(),
): Promise<void> {
  const stale = await db
    .select({ installationId: accountRepos.installationId, repoId: accountRepos.repoId, fullName: installationRepos.fullName })
    .from(accountRepos)
    .innerJoin(
      installationRepos,
      and(eq(installationRepos.installationId, accountRepos.installationId), eq(installationRepos.repoId, accountRepos.repoId)),
    )
    .where(
      and(
        eq(accountRepos.accountId, account.id),
        or(isNull(accountRepos.checkedAt), lt(accountRepos.checkedAt, new Date(now.getTime() - maxAge))),
      ),
    )
    .orderBy(asc(accountRepos.checkedAt))
    .limit(RECHECK_MAX);
  for (const repo of stale) {
    let said: { id: number; access: boolean; admin: boolean } | null;
    try {
      said = await ask.source(repo.installationId).permission(repo.fullName, account.login);
    } catch (e) {
      console.error('[store] access:', e instanceof GithubError ? e.message : e);
      return;
    }
    const where = and(
      eq(accountRepos.accountId, account.id),
      eq(accountRepos.installationId, repo.installationId),
      eq(accountRepos.repoId, repo.repoId),
    );
    if (!said || said.id !== account.githubId || !said.access) await db.delete(accountRepos).where(where);
    else await db.update(accountRepos).set({ admin: said.admin, checkedAt: now }).where(where);
  }
}

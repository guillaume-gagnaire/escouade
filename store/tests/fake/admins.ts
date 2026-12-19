import { eq } from 'drizzle-orm';
import { accounts } from '../../server/db/schema';
import type { GithubAsk } from '../../server/utils/access';
import type { Db } from '../../server/utils/db';
import type { Source } from '../../server/utils/source';

/**
 * A GitHub that answers who administers a repository (ESC-952) for the tests that are about something else: every
 * account of the base administers what it is asked of, unless `admin` says otherwise.
 */
export function askAdmins(db: Db, admin = (_repo: string, _login: string) => true): GithubAsk {
  const source = {
    async permission(repo: string, login: string) {
      const [a] = await db.select({ id: accounts.githubId }).from(accounts).where(eq(accounts.login, login));
      return a ? { id: a.id, access: true, admin: admin(repo, login) } : null;
    },
  } as unknown as Source;
  return { source: () => source };
}

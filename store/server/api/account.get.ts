import { getQuery, setResponseHeader } from 'h3';
import { recheckAccess, SESSION_RECHECK_MS } from '../utils/access';
import { accountView } from '../utils/accounts';
import { authorPlugins, pendingVersions, pluginDetail, repoClaims, transferOffers } from '../utils/author';
import { mailOn } from '../utils/mail';
import { connectedApps } from '../utils/oauth';
import { service } from '../utils/service';
import { requireAccount } from '../utils/session';

// What the account's page shows: the author, their address, the App's installations they manage, whether the store
// can send an e-mail at all; their plugins and their states, the versions waiting for a click, the plugins offered to
// them or whose repository moved to them; and the plugin named by `?plugin=`, whose modal the page opens: its versions
// and stats (none when it names no plugin of theirs, or one still being submitted). What the account sees past the 8
// hours of a session's GitHub token is asked of GitHub again first (ESC-952).
export default defineEventHandler(async (event) => {
  setResponseHeader(event, 'cache-control', 'no-store');
  const { db, account } = await requireAccount(event);
  const now = new Date();
  if (service.deps) await recheckAccess(db, service.deps, account, SESSION_RECHECK_MS, now);
  const plugins = await authorPlugins(db, account, now);
  const asked = getQuery(event).plugin;
  const chosen = plugins.find((p) => p.id === asked && p.submission === null);
  return {
    ...(await accountView(db, account, now)),
    mail: mailOn(process.env),
    plugins,
    pending: await pendingVersions(db, account, now),
    offers: await transferOffers(db, account),
    claims: await repoClaims(db, account, now),
    apps: await connectedApps(db, process.env, account, now),
    selected: chosen ? await pluginDetail(db, account, chosen.id, now) : null,
    // The page's clock, for « il y a 12 min » written the same on the server and in the browser.
    now: now.toISOString(),
  };
});

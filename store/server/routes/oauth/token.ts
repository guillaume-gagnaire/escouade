import { readBody, setResponseHeader } from 'h3';
import { tokenRequest } from '../../utils/oauth';
import { isForm, oauthDb, oauthError, openTo } from '../../utils/oauth-route';
import { service } from '../../utils/service';
import { siteUrl } from '../../utils/session';

// POST /oauth/token: a code for the first tokens (PKCE S256 checked), or a refresh token for new ones, swapped; a refresh
// asks GitHub again what the account may do on the repositories it sees (ESC-952).
export default defineEventHandler(async (event) => {
  if (openTo(event, 'POST')) return '';
  setResponseHeader(event, 'pragma', 'no-cache');
  if (event.method !== 'POST' || !isForm(event)) return oauthError(event, { error: 'invalid_request', error_description: 'POST a form' });
  const body = ((await readBody(event).catch(() => null)) ?? {}) as Record<string, unknown>;
  const done = await tokenRequest(oauthDb(), process.env, siteUrl(), body, new Date(), service.deps);
  return 'error' in done ? oauthError(event, done) : done;
});

import { defineZone } from '../types';

// The browser's client (BC-2, ESC-711): see the French catalog.
export default defineZone('browser', {
  pair: {
    title: 'Pair this browser',
    lead: 'On the server, run escouade-server pair: it shows a code valid for 10 minutes. Type it here with a name for this browser.',
    keyNote: 'This browser keeps a key that never leaves this page and cannot be read: no token is stored.',
    portNote: 'Keep this address to Escouade alone: another page served later on the same port could use the key while it is open.',
    code: 'Pairing code',
    codePlaceholder: 'ABCD-EFGH',
    name: 'Name of this device',
    namePlaceholder: 'The office laptop',
    submit: 'Pair',
    busy: 'Pairing…',
    revoked: 'This browser is no longer paired: “{device}” was revoked on {date}.',
    revokedBy: 'This browser is no longer paired: “{device}” was revoked on {date}, from “{by}”.',
    forgotten: 'This server is forgotten: this browser’s key is erased.',
    noCrypto:
      'This browser cannot keep a key (no WebCrypto or IndexedDB): open the page in a recent browser, on http://127.0.0.1 or in https.',
    unreachable: 'The server does not answer: check the tunnel, then try again.',
    reason: {
      none: 'No code waits on the server: run escouade-server pair.',
      expired: 'This code expired: ask for a new one (escouade-server pair).',
      wrong: 'This is not the right code: check it and try again.',
      wait: 'Too many wrong tries from this address: wait a minute.',
      key: 'This browser’s key was not accepted: reload the page and try again.',
      other: 'Pairing refused: {error}',
    },
  },
  version:
    'The server moved to {server}: the page was reloaded once and stays at {client}. Reload it once the server has finished its update.',
  forget: {
    title: 'This browser',
    lead: 'Paired to this server by a key the page can neither read nor carry away.',
    button: 'Forget this server',
    confirm: 'Forget this server? Its key is erased from this browser and the device is revoked on the server.',
    notRevoked: 'The key is erased, but the server could not revoke this device: revoke it with escouade-server devices revoke.',
  },
  refused: {
    dialog: 'Picking a file or a folder of this computer is not done in the browser yet.',
    opener: 'This link does not open in the browser: only http and https links open, in a new tab ({url}).',
    window: 'Escouade’s window does not exist in the browser: it keeps its own.',
    events: 'The events of the desktop’s windows do not exist in the browser.',
    desk: '“{command}” is done on a desktop computer, not in the browser.',
  },
});

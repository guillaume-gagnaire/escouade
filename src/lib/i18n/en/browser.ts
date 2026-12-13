import { defineZone } from '../types';

// The browser's client (BC-2, ESC-711): see the French catalog.
export default defineZone('browser', {
  pair: {
    title: 'Pair this browser',
    lead: 'Create a code in a space already paired with this server: Settings › Devices › “Create a code”. It holds for 10 minutes. Type it here with a name for this browser.',
    keyNote: 'This browser keeps a key that never leaves this page and cannot be read: no token is stored.',
    portNote:
      'Keep this local port to Escouade alone, an uncommon one: another program served on this port, before or after, acts as this browser as long as one of its pages stays open or cached. After lending it, use “Forget this server” (Settings › Servers), then pair again.',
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
      none: 'No code waits on the server. Create a code in a space already paired with this server: Settings › Devices › “Create a code”.',
      expired: 'This code expired. Create a code in a space already paired with this server: Settings › Devices › “Create a code”.',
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
    notRevoked:
      'The key is erased, but the server could not revoke this device. Remove it in a space already paired with this server: Settings › Devices › “Remove”.',
  },
  refused: {
    dialog:
      'A path of this computer means nothing to the server: in the browser, the folders are the server’s (type the path), a file is attached or sent.',
    opener: 'This link does not open in the browser: only http and https links open, in a new tab ({url}).',
    openerTab: 'This link doesn’t open from here: the browser only opens http, https, mailto and tel ({url}).',
    window: 'Escouade’s window does not exist in the browser: it keeps its own.',
    events: 'The events of the desktop’s windows do not exist in the browser.',
    desk: '“{command}” is done on a desktop computer, not in the browser.',
  },
  files: {
    view: 'View',
    download: 'Download',
    downloadName: 'Download {name}',
    runnable: 'program, script or page: only downloaded, never opened from here; check it before you run it',
    saved: '“{name}” downloaded by the browser.',
    runnableSaved:
      '“{name}” is a program, a script or a page: downloaded by the browser, never opened from here. Check it before you run it.',
  },
  logo: {
    tooBig: '“{name}” weighs more than 1 MB: a logo weighs 1 MB at most.',
  },
  notify: {
    label: 'Browser notifications',
    default: 'The browser asks for permission at your first click in the page, if they are on.',
    granted: 'Allowed: one per alert, none while the tab is looked at; a click brings the tab back.',
    denied: 'Blocked by the browser: allow them in the site’s settings to receive them.',
    unsupported: 'This browser has no notifications: what waits is still counted in the tab’s title.',
  },
  login: {
    tunnel:
      'The sign-in comes back on localhost:{port} of {name}, which the browser doesn’t relay: open this tunnel from this machine before you sign in, or paste the page’s code in the terminal below.',
  },
  tunnel: {
    lead: 'Port {port} is the server’s: the browser doesn’t relay it. Open a tunnel to port {port} of the server from this machine, then open the page.',
    copy: 'Copy the line',
    copied: 'Line copied',
    open: 'Open localhost:{port}',
  },
  missing: {
    title: 'What the browser doesn’t do',
    voice: 'Voice: the microphone, the transcription and the spoken voices are Escouade’s on a desktop computer.',
    voiceShort: 'Voice isn’t available in the browser: it is Escouade’s on a desktop computer.',
    ports: 'The server’s ports (an agent’s test server) are not relayed: open a tunnel to port {port} of the server from this machine.',
    signIn:
      'Signing in an account that comes back through localhost (Codex, Gemini) needs the same tunnel, on its port; otherwise, paste the page’s code in the terminal.',
    update: 'Updates: the page is the server’s, it updates with it (escouade-server update), then reloads.',
    reveal: '“Show in Explorer”: the folders are the server’s, they open in the Files panel.',
  },
});

import { defineZone } from '../types';

// The window on the remote API of the core (ESC-495): see the French catalog.
export default defineZone('remote', {
  band: {
    lost: 'Connection to the core lost · retrying…',
    stopped: 'Connection to the core refused: {reason}',
  },
  error: {
    deskOnly: '“{command}” only works on the computer itself.',
    notServedYet: '“{command}” is not available remotely yet.',
    policy: 'This computer’s policy forbids remote access.',
    token: 'This device is no longer recognized. Pair it again.',
    version: 'The core and this window run different versions. Update both.',
    notServed: '“{command}” is not served remotely by this server.',
    serverTooOld: 'The server runs {server}, this client {client}: update the server.',
    serverBeforeProtocols: 'The server runs {server}, from before compatibility by protocol: update the server once, to {client} or later.',
    tooMany: 'Too many connections open. Close a window, then try again.',
    busy: 'The core is busy. Try again in a moment.',
    tooLarge: 'Too large a sending for the core.',
    challenge: 'Connection too slow. Trying again…',
    lost: 'Connection lost: “{command}” may not have gone through. Check before trying again.',
    offline: 'Connection lost: “{command}” was not sent. Try again once reconnected.',
  },
  term: {
    lost: '[{size} lost during the cut]',
  },
});

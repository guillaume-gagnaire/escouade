// The notifications of the PWA (ESC-6): subscribed after the gesture and the permission alone, with the server's key,
// the subscription given to the server; refused or failed, nothing left half-done; iOS's tab said; cut and forgotten.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { lineOf, nav, wanted } from '../nav.svelte';
import { phone } from '../phone-spaces.svelte';
import {
  dropLocalPush,
  entryAnswer,
  followNotices,
  fromB64url,
  localStatus,
  openNotice,
  readPush,
  turnOffPush,
  turnOnPush,
  webPush,
  type PushDeps,
} from './push.svelte';

const callIn = vi.hoisted(() => vi.fn());
vi.mock('../phone-spaces.svelte', async (real) => ({ ...(await real<object>()), callIn, refreshSpace: vi.fn(async () => {}) }));

const KEY = 'BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8';

function fakeSub(endpoint: string, key: Uint8Array) {
  return {
    endpoint,
    options: { applicationServerKey: key.buffer.slice(0) as ArrayBuffer, userVisibleOnly: true },
    toJSON: () => ({ endpoint, keys: { p256dh: 'P256', auth: 'AUTH' } }),
    unsubscribe: vi.fn(async () => true),
  };
}

function deps(over: Partial<PushDeps> = {}) {
  let current: ReturnType<typeof fakeSub> | null = null;
  const pushManager = {
    getSubscription: vi.fn(async () => current),
    subscribe: vi.fn(async (o: PushSubscriptionOptionsInit) => {
      current = fakeSub('https://fcm.googleapis.com/fcm/send/abc', new Uint8Array(o.applicationServerKey as Uint8Array));
      return current;
    }),
  };
  const server = { subscribed: false, endpoint: null as string | null };
  const calls: [string, unknown][] = [];
  let permission: NotificationPermission = 'default';
  const d: PushDeps = {
    supported: true,
    ios: false,
    standalone: false,
    permission: () => permission,
    requestPermission: vi.fn(async (): Promise<NotificationPermission> => (permission = 'granted')),
    registration: async () => ({ pushManager }) as never,
    call: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
      calls.push([cmd, args]);
      if (cmd === 'push_web_state') return { key: KEY, ...server } as never;
      if (cmd === 'push_web_subscribe') {
        const s = (args as { subscription: { endpoint: string } }).subscription;
        Object.assign(server, { subscribed: true, endpoint: s.endpoint });
      }
      if (cmd === 'push_web_unsubscribe') Object.assign(server, { subscribed: false, endpoint: null });
      return undefined as never;
    }) as PushDeps['call'],
    ...over,
  };
  return {
    d,
    pushManager,
    calls,
    server,
    setPermission: (p: NotificationPermission) => (permission = p),
    current: () => current,
    setCurrent: (s: ReturnType<typeof fakeSub> | null) => (current = s),
  };
}

beforeEach(() => Object.assign(webPush, { status: 'off', busy: false, error: '' }));

describe('the subscription', () => {
  it('asks nothing before the gesture: reading the state asks no permission and subscribes nothing', async () => {
    const f = deps();
    expect(await readPush(f.d)).toBe('off');
    expect(f.d.requestPermission).not.toHaveBeenCalled();
    expect(f.pushManager.subscribe).not.toHaveBeenCalled();
  });

  it('on the gesture: the permission, then the browser subscribed with the server’s key, then the server told', async () => {
    const f = deps();
    expect(await turnOnPush(f.d)).toBe(true);
    expect(f.d.requestPermission).toHaveBeenCalled();
    const options = f.pushManager.subscribe.mock.calls[0][0];
    expect(options.userVisibleOnly).toBe(true);
    expect([...(options.applicationServerKey as Uint8Array)]).toEqual([...fromB64url(KEY)]);
    expect((options.applicationServerKey as Uint8Array).length).toBe(65);
    expect(f.calls.at(-1)).toEqual([
      'push_web_subscribe',
      { subscription: { endpoint: 'https://fcm.googleapis.com/fcm/send/abc', p256dh: 'P256', auth: 'AUTH' } },
    ]);
    expect(webPush.status).toBe('on');
    expect(await readPush(f.d)).toBe('on');
  });

  it('the permission refused: nothing subscribed, said', async () => {
    const f = deps();
    f.d.requestPermission = vi.fn(async () => {
      f.setPermission('denied');
      return 'denied' as NotificationPermission;
    });
    expect(await turnOnPush(f.d)).toBe(false);
    expect(f.pushManager.subscribe).not.toHaveBeenCalled();
    expect(webPush.status).toBe('denied');
    expect(f.calls.map((c) => c[0])).not.toContain('push_web_subscribe');
  });

  it('refused by the server (an unknown service): the browser’s subscription dropped, the error said', async () => {
    const f = deps();
    const base = f.d.call;
    f.d.call = vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'push_web_subscribe') throw new Error('Ce service de push n’est pas l’un de ceux que le serveur connaît');
      return base(cmd, args);
    }) as PushDeps['call'];
    expect(await turnOnPush(f.d)).toBe(false);
    expect(f.current()!.unsubscribe).toHaveBeenCalled();
    expect(webPush.status).toBe('off');
    expect(webPush.error).toContain('connaît');
  });

  it('a subscription of another key (the server’s made again) is made again', async () => {
    const f = deps();
    const old = fakeSub('https://fcm.googleapis.com/fcm/send/old', new Uint8Array(65).fill(7));
    f.setCurrent(old);
    await turnOnPush(f.d);
    expect(old.unsubscribe).toHaveBeenCalled();
    expect(f.pushManager.subscribe).toHaveBeenCalled();
    expect(f.server.endpoint).toBe('https://fcm.googleapis.com/fcm/send/abc');
  });

  it('cut: the server forgets it, then the browser', async () => {
    const f = deps();
    await turnOnPush(f.d);
    const sub = f.current()!;
    await turnOffPush(f.d);
    expect(f.calls.at(-1)![0]).toBe('push_web_unsubscribe');
    expect(sub.unsubscribe).toHaveBeenCalled();
    expect(webPush.status).toBe('off');
  });

  it('forgotten with the server: the browser’s dropped', async () => {
    const f = deps();
    await turnOnPush(f.d);
    const sub = f.current()!;
    await dropLocalPush(f.d);
    expect(sub.unsubscribe).toHaveBeenCalled();
  });

  it('kept by the server for another browser’s endpoint: off here', async () => {
    const f = deps();
    Object.assign(f.server, { subscribed: true, endpoint: 'https://fcm.googleapis.com/fcm/send/elsewhere' });
    f.setPermission('granted');
    f.setCurrent(fakeSub('https://fcm.googleapis.com/fcm/send/abc', fromB64url(KEY)));
    expect(await readPush(f.d)).toBe('off');
  });
});

describe('the limits said', () => {
  it('an iPhone’s tab: install the app first (iOS 16.4+); installed, it subscribes', async () => {
    const f = deps({ ios: true, standalone: false });
    expect(localStatus(f.d)).toBe('ios-install');
    expect(await turnOnPush(f.d)).toBe(false);
    expect(f.d.requestPermission).not.toHaveBeenCalled();
    expect(webPush.status).toBe('ios-install');
    const installed = deps({ ios: true, standalone: true });
    expect(await turnOnPush(installed.d)).toBe(true);
  });

  it('a browser without push, a permission refused before', () => {
    expect(localStatus(deps({ supported: false }).d)).toBe('unsupported');
    const f = deps();
    f.setPermission('denied');
    expect(localStatus(f.d)).toBe('denied');
  });
});

describe('a notification touched, the app open', () => {
  beforeEach(() => Object.assign(nav, { tab: 'inbox', sheet: null, talk: null, open: null }));

  it('opens the agent’s conversation, or the Kanban; ignores anything else', () => {
    expect(openNotice({ open: 'agent', projectId: 'p1', agentId: 'a1' })).toBe(true);
    expect(nav.talk).toEqual({ space: 'server', agent: 'a1' });
    expect(openNotice({ open: 'board', projectId: 'p1' })).toBe(true);
    expect(nav.tab).toBe('kanban');
    expect(nav.talk).toBeNull();
    for (const bad of [null, 'x', { open: 'agent', projectId: 'p1', agentId: '../a' }, { open: 'url', projectId: 'p' }]) {
      expect(openNotice(bad)).toBe(false);
    }
  });

  it('opens « À toi » on a request to enter a team, or on the tab when it names none (MT-6)', () => {
    const key = `teamadmission:${'a'.repeat(32)}:${'b'.repeat(32)}`;
    nav.tab = 'kanban';
    expect(openNotice({ open: 'inbox', key })).toBe(true);
    expect(nav.tab).toBe('inbox');
    expect(wanted.line).toBe(`server:view:${key}`);
    wanted.line = null;
    nav.tab = 'kanban';
    expect(openNotice({ open: 'inbox', key: 'review:x' })).toBe(true);
    expect(nav.tab).toBe('inbox');
    expect(wanted.line).toBeNull();
    // The address names it too, and nothing else of it is taken.
    expect(lineOf(`#inbox/${key}`)).toBe(key);
    expect(lineOf('#inbox/review:x')).toBeNull();
    expect(lineOf('#agent/p1/a1')).toBeNull();
  });

  it('« Refuser » of the notification refuses that request, through the box, and says it', async () => {
    const key = `teamadmission:${'a'.repeat(32)}:${'b'.repeat(32)}`;
    let heard: (e: unknown) => void = () => {};
    followNotices({ addEventListener: (_: string, f: unknown) => (heard = f as typeof heard) } as never);
    phone.spaces = [{ id: 'server', conn: { state: 'open' } }] as never;
    callIn.mockReset().mockResolvedValue(undefined);
    heard({ data: { escouade: 'open', target: { open: 'inbox', key }, act: 'refuse' } });
    await vi.waitFor(() => expect(entryAnswer.said).toBe('Demande refusée.'));
    expect(callIn.mock.calls).toEqual([['server', 'inbox_view_act', { key, act: { act: 'decline' } }]]);
    // Any other act, or a key that is not a request's, answers nothing.
    heard({ data: { escouade: 'open', target: { open: 'inbox', key }, act: 'accept' } });
    heard({ data: { escouade: 'open', target: { open: 'inbox', key: 'review:x' }, act: 'refuse' } });
    await new Promise((r) => setTimeout(r, 20));
    expect(callIn).toHaveBeenCalledTimes(1);
  });
});

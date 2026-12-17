/**
 * The notifications of the PWA by Web Push (ESC-6, docs/REMOTE.md « Les notifications de la PWA »): the browser
 * subscribed to its push service with the server's VAPID key, after a gesture of the user (« Activer les
 * notifications ») and the system's permission, never before; the subscription (endpoint, `p256dh`, `auth`) given to
 * the server by `push_web_subscribe`, a phone's command: the server keeps it with this device (the browser's key) and
 * forgets it at its revocation. The server sends itself, encrypted for this browser alone; the service worker
 * (`pwa/sw.js`) shows the notice and, touched, opens /m/ on it.
 *
 * - **iOS**: Web Push only for the app installed on the Home Screen (iOS 16.4 and later); in Safari's tab, said.
 * - **Couper**: the server forgets it, then the browser.
 * - **« Oublier ce serveur »**: the server forgets it with the device; here, the browser's subscription is dropped.
 */

import { t } from '$shared/lib/i18n';
import { failText } from '../act';
import { goLine, goTab, isEntryKey, openTalk } from '../nav.svelte';
import { callIn, phone, refreshSpace, stateOf } from '../phone-spaces.svelte';
import { isIos } from './mode';

export type PushStatus = 'unsupported' | 'ios-install' | 'denied' | 'off' | 'on';

export const webPush = $state<{ status: PushStatus; busy: boolean; error: string }>({
  status: 'off',
  busy: false,
  error: '',
});

/** What the server says (`push_web_state`). */
export interface PushState {
  key: string;
  subscribed: boolean;
  endpoint: string | null;
}

type Registration = { pushManager: Pick<PushManager, 'getSubscription' | 'subscribe'> };

export interface PushDeps {
  /** The browser has a service worker, a push manager and notifications. */
  supported: boolean;
  ios: boolean;
  /** Opened as the installed app (`display-mode: standalone`, or iOS's `navigator.standalone`). */
  standalone: boolean;
  permission: () => NotificationPermission;
  requestPermission: () => Promise<NotificationPermission>;
  registration: () => Promise<Registration>;
  call: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

function pageDeps(): PushDeps {
  const w = typeof window === 'undefined' ? null : window;
  const supported = !!w && 'serviceWorker' in navigator && 'PushManager' in w && 'Notification' in w && typeof Notification !== 'undefined';
  const standalone =
    !!w &&
    ((typeof w.matchMedia === 'function' && w.matchMedia('(display-mode: standalone)').matches) ||
      (navigator as Navigator & { standalone?: boolean }).standalone === true);
  return {
    supported,
    ios: isIos(),
    standalone,
    permission: () => (supported ? Notification.permission : 'denied'),
    requestPermission: () => Notification.requestPermission(),
    // Escouade's own (`/m/sw.js`, the only one of the origin), or the one being installed.
    registration: async () => (await navigator.serviceWorker.getRegistration('/m/')) ?? navigator.serviceWorker.ready,
    call: (cmd, args) => callIn('server', cmd, args),
  };
}

let deps: PushDeps | null = null;
const D = (): PushDeps => (deps ??= pageDeps());

/** The tests' own. */
export function setPushDeps(next: PushDeps | null): void {
  deps = next;
}

/** base64url (the server's key) to bytes, as `applicationServerKey` takes them. */
export function fromB64url(text: string): Uint8Array<ArrayBuffer> {
  const b64 = text.replace(/-/g, '+').replace(/_/g, '/');
  const raw = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4));
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

function sameBytes(a: ArrayBuffer | null | undefined, b: Uint8Array): boolean {
  if (!a) return false;
  const x = new Uint8Array(a);
  return x.length === b.length && x.every((v, i) => v === b[i]);
}

/** What can be done here before asking the server: the iPhone's tab, a browser without push, a permission refused. */
export function localStatus(d: PushDeps = D()): PushStatus | null {
  if (d.ios && !d.standalone) return 'ios-install';
  if (!d.supported) return 'unsupported';
  if (d.permission() === 'denied') return 'denied';
  return null;
}

/** Where the notifications stand: on when the server keeps this browser's subscription and the browser still has it. */
export async function readPush(d: PushDeps = D()): Promise<PushStatus> {
  const local = localStatus(d);
  if (local) return (webPush.status = local);
  try {
    const state = await d.call<PushState>('push_web_state');
    const sub = d.permission() === 'granted' ? await (await d.registration()).pushManager.getSubscription() : null;
    webPush.status = state.subscribed && !!sub && sub.endpoint === state.endpoint ? 'on' : 'off';
  } catch {
    webPush.status = 'off';
  }
  return webPush.status;
}

/** « Activer les notifications », on the user's gesture: the permission asked, the browser subscribed, the server told. */
export async function turnOnPush(d: PushDeps = D()): Promise<boolean> {
  const local = localStatus(d);
  if (local) {
    webPush.status = local;
    return false;
  }
  webPush.busy = true;
  webPush.error = '';
  let sub: PushSubscription | null = null;
  try {
    // Asked first, within the gesture (Safari refuses a request that is not one's).
    const permission = await d.requestPermission();
    if (permission !== 'granted') {
      webPush.status = permission === 'denied' ? 'denied' : 'off';
      return false;
    }
    const state = await d.call<PushState>('push_web_state');
    const key = fromB64url(state.key);
    const { pushManager } = await d.registration();
    sub = await pushManager.getSubscription();
    // One made with another key (a server's key made again) cannot be pushed to: made again.
    if (sub && !sameBytes(sub.options?.applicationServerKey, key)) {
      await sub.unsubscribe().catch(() => false);
      sub = null;
    }
    sub ??= await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
    const json = sub.toJSON();
    await d.call('push_web_subscribe', {
      subscription: { endpoint: sub.endpoint, p256dh: json.keys?.p256dh ?? '', auth: json.keys?.auth ?? '' },
    });
    webPush.status = 'on';
    return true;
  } catch (e) {
    // The server refused it (an unknown push service): the browser's dropped too, nothing left half-done.
    await sub?.unsubscribe().catch(() => false);
    webPush.status = 'off';
    webPush.error = t('mobile.pwa.push.failed', { error: e instanceof Error ? e.message : String(e) });
    return false;
  } finally {
    webPush.busy = false;
  }
}

/** « Couper les notifications »: the server forgets this device's subscription, then the browser drops it. */
export async function turnOffPush(d: PushDeps = D()): Promise<void> {
  webPush.busy = true;
  webPush.error = '';
  try {
    await d.call('push_web_unsubscribe');
    await dropLocalPush(d);
    webPush.status = 'off';
  } catch (e) {
    webPush.error = String(e instanceof Error ? e.message : e);
  } finally {
    webPush.busy = false;
  }
}

/** The browser's subscription dropped (« Oublier ce serveur »: the server forgot it with the device). */
export async function dropLocalPush(d: PushDeps = D()): Promise<void> {
  if (!d.supported) return;
  try {
    const sub = await (await d.registration()).pushManager.getSubscription();
    await sub?.unsubscribe();
  } catch {
    // No worker, no subscription: nothing to drop.
  }
  webPush.status = 'off';
}

/** What a touched notification opens (`pwa/sw.js`): its target, checked as the worker checks it. */
export interface NoticeTarget {
  open: 'agent' | 'board' | 'inbox';
  projectId?: string;
  agentId?: string;
  /** The line of « À toi » (a request to enter a team). */
  key?: string;
}

const ID = /^[A-Za-z0-9_-]{1,80}$/;

/** A touched notification's target opened in the app: the agent's conversation, the Kanban, or « À toi » (on its line);
 * anything else ignored. */
export function openNotice(target: unknown, space = 'server'): boolean {
  const tg = target as Partial<NoticeTarget> | null;
  if (!tg || typeof tg !== 'object') return false;
  if (tg.open === 'inbox') {
    if (isEntryKey(tg.key)) goLine(space, tg.key);
    else goTab('inbox');
    return true;
  }
  if (!ID.test(String(tg.projectId ?? ''))) return false;
  if (tg.open === 'agent' && ID.test(String(tg.agentId ?? ''))) {
    openTalk(space, tg.agentId!);
    return true;
  }
  if (tg.open === 'board') {
    goTab('kanban');
    return true;
  }
  return false;
}

/** The worker's word when a notification is touched and the app is open already (it focuses it, then says what). */
export function followNotices(workers: Pick<ServiceWorkerContainer, 'addEventListener'> | null = navigator.serviceWorker ?? null): void {
  workers?.addEventListener('message', (e: MessageEvent) => {
    if (!e.data || e.data.escouade !== 'open' || !openNotice(e.data.target)) return;
    if (e.data.act === 'refuse' && isEntryKey(e.data.target.key)) void refuseEntry(e.data.target.key);
  });
}

/** What « Refuser » of a notification came to, said above the thread. */
export const entryAnswer = $state<{ said: string | null }>({ said: null });

/** « Refuser » touched in a notification (MT-6, M7-C): the request to enter refused, as the line's button does; its
 * account is not barred. Nothing lets anyone in from here. */
export async function refuseEntry(key: string, space = 'server'): Promise<void> {
  entryAnswer.said = null;
  // The app the notification just opened connects first; past this, the call says what is wrong.
  const open = () => phone.spaces.some((s) => s.id === space && stateOf(s) === 'open');
  for (let i = 0; i < 100 && !open(); i++) await new Promise((r) => setTimeout(r, 200));
  try {
    await callIn(space, 'inbox_view_act', { key, act: { act: 'decline' } });
    entryAnswer.said = t('mobile.entry.refused');
  } catch (e) {
    entryAnswer.said = failText(e);
  } finally {
    void refreshSpace(space);
  }
}

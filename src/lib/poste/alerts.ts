// What the server's host publishes, shown by the browser (BC-3, ESC-714, docs/REMOTE.md « Le client navigateur, BC-3 »):
// the events of `HostEvent` (`chime`, `flash`, `notify`, `waiting`, `open`) that the desktop shows by `server_alert`.
//
// - **The permission is asked at the user's first gesture** in the page (a click, a key), and only when the
//   notifications are on in the settings (`osNotifications`): never at the load of the page, never when they are off.
//   Turned on later, the next gesture asks.
// - **Nothing while the tab is looked at** (visible and focused): the interface shows it already.
// - **One notification per alert**: its `tag` is the alert's id, so the same alert is never shown twice.
// - **A click** brings the tab back and asks the server what it does (`host_notification_click`), as the desktop does.
// - **The chime** by an `<audio>` of our own (the desktop's chime, made here), played only after a gesture.
// - **What waits** is counted in the tab's title: « (3) Escouade ».
// - **What the server would open** (`open`: a link, a file of its own) is never opened: nothing the server sends opens
//   without a gesture.

import type { HostEvent } from '../server-moves.svelte';

/** What the alerts of the browser stand on: the page's, or a test's. */
export interface AlertDeps {
  /** The browser's notifications (`window.Notification`), none where there are none. */
  Notification: (typeof Notification & { permission: NotificationPermission }) | undefined;
  doc: Pick<Document, 'visibilityState' | 'hasFocus' | 'title' | 'addEventListener' | 'removeEventListener'>;
  focus: () => void;
  /** The settings that say what is on. */
  wanted: () => { notifications: boolean; sound: boolean };
  /** The server told of a click on its notification `id`. */
  clicked: (id: number) => Promise<unknown>;
  /** A sound to play the chime with, made at the first gesture. */
  audio: () => Pick<HTMLAudioElement, 'play'> | null;
}

/** The chime of the desktop (`notify::chime_wav`): two notes that fade, as a WAV of 16-bit mono at 22 050 Hz. */
export function chimeWav(): Uint8Array<ArrayBuffer> {
  const rate = 22_050;
  const total = Math.floor(rate * 0.8);
  const samples = new Float64Array(total);
  [880, 1318.5].forEach((freq, i) => {
    const offset = Math.floor(i * 0.13 * rate);
    const len = Math.floor(0.65 * rate);
    for (let k = 0; k < len && offset + k < total; k++) {
      const t = k / rate;
      const env = t < 0.02 ? (t / 0.02) * 0.28 : 0.28 * Math.pow(0.0004 / 0.28, (t - 0.02) / 0.58);
      samples[offset + k] += env * Math.sin(2 * Math.PI * freq * t);
    }
  });
  const out = new Uint8Array(44 + total * 2);
  const v = new DataView(out.buffer);
  const ascii = (at: number, s: string) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  ascii(0, 'RIFF');
  v.setUint32(4, 36 + total * 2, true);
  ascii(8, 'WAVEfmt ');
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, rate, true);
  v.setUint32(28, rate * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  ascii(36, 'data');
  v.setUint32(40, total * 2, true);
  for (let i = 0; i < total; i++) v.setInt16(44 + i * 2, Math.round(Math.max(-1, Math.min(1, samples[i])) * 0x7fff), true);
  return out;
}

const COUNTED = /^\(\d+\) /;

/** The alerts of the browser: armed at the first gesture, then what the host publishes, shown. */
export class BrowserAlerts {
  private gestured = false;
  private asked = false;
  private sound: Pick<HTMLAudioElement, 'play'> | null = null;
  private stop: (() => void) | null = null;

  constructor(private readonly deps: AlertDeps) {}

  /** Listens for the user's gestures: the first one asks the permission (when wanted) and readies the sound. */
  arm(): () => void {
    const { doc } = this.deps;
    const gesture = () => this.gesture();
    doc.addEventListener('pointerdown', gesture, true);
    doc.addEventListener('keydown', gesture, true);
    this.stop = () => {
      doc.removeEventListener('pointerdown', gesture, true);
      doc.removeEventListener('keydown', gesture, true);
    };
    return () => this.stop?.();
  }

  /** A gesture of the user: the permission asked once, when the notifications are on and nothing was answered yet. */
  gesture(): void {
    this.gestured = true;
    const N = this.deps.Notification;
    if (!this.asked && N && N.permission === 'default' && this.deps.wanted().notifications) {
      this.asked = true;
      void Promise.resolve(N.requestPermission()).catch(() => {});
    }
    if (!this.sound && this.deps.wanted().sound) this.sound = this.deps.audio();
  }

  /** The tab is looked at: visible, and its window has the focus. */
  watched(): boolean {
    return this.deps.doc.visibilityState === 'visible' && this.deps.doc.hasFocus();
  }

  /** An event of the server's host, shown here. */
  show(e: HostEvent): void {
    switch (e.type) {
      case 'chime':
        // The core chimes only when the sound is on; the browser plays only after a gesture.
        if (this.gestured && this.deps.wanted().sound) void this.sound?.play().catch(() => {});
        return;
      case 'waiting':
        this.count(e.count);
        return;
      case 'notify':
        this.notify(e.id, e.title, e.body);
        return;
      default:
        // `flash` (the tab's title counts already), `open` (never opened without a gesture).
        return;
    }
  }

  private count(n: number): void {
    const base = this.deps.doc.title.replace(COUNTED, '');
    this.deps.doc.title = n > 0 ? `(${n}) ${base}` : base;
  }

  private notify(id: number, title: string, body: string): void {
    const N = this.deps.Notification;
    if (!N || N.permission !== 'granted' || !this.deps.wanted().notifications || this.watched()) return;
    let n: Notification;
    try {
      n = new N(title, { body, tag: `escouade-alert-${id}` });
    } catch {
      return;
    }
    n.onclick = () => {
      this.deps.focus();
      n.close();
      void this.deps.clicked(id).catch(() => {});
    };
  }
}

/** The alerts of the page, on its own `Notification`, its document and the server's `host_notification_click`. */
export function pageAlerts(wanted: AlertDeps['wanted'], clicked: AlertDeps['clicked']): BrowserAlerts {
  return new BrowserAlerts({
    Notification: typeof window !== 'undefined' && 'Notification' in window ? window.Notification : undefined,
    doc: document,
    focus: () => window.focus(),
    wanted,
    clicked,
    audio: () => {
      try {
        return new Audio(URL.createObjectURL(new Blob([chimeWav()], { type: 'audio/wav' })));
      } catch {
        return null;
      }
    },
  });
}

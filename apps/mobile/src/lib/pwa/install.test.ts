// Proposing to install the PWA (ESC-5): the button where the browser offers it (Android), the note of iOS, nothing once
// installed; and the shell's service worker registered at its path and scope alone, the others gone first.

import { describe, expect, it, vi } from 'vitest';
import { install, installOffer, promptInstall, watchInstall } from './install.svelte';
import { isIos } from './mode';
import { registerShell } from './shell';

function fakeWindow(ua: string, standalone = false) {
  const handlers: Record<string, (e: Event) => void> = {};
  return {
    win: {
      addEventListener: (type: string, f: (e: Event) => void) => (handlers[type] = f),
      matchMedia: () => ({ matches: standalone }),
      navigator: { userAgent: ua, maxTouchPoints: 5 },
    } as unknown as Parameters<typeof watchInstall>[0],
    fire: (type: string, e: Event) => handlers[type](e),
  };
}

const ANDROID = 'Mozilla/5.0 (Linux; Android 14; Pixel 7) Chrome/131.0 Mobile Safari/537.36';
const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Mobile/15E148 Safari/604.1';

describe('proposing to install', () => {
  it('shows « Installer l’app » once the browser offers it, its sheet asked once', async () => {
    const w = fakeWindow(ANDROID);
    watchInstall(w.win);
    expect(installOffer()).toBeNull();
    const prompt = vi.fn(async () => {});
    const offer = Object.assign(new Event('beforeinstallprompt', { cancelable: true }), {
      prompt,
      userChoice: Promise.resolve({ outcome: 'accepted' as const }),
    });
    w.fire('beforeinstallprompt', offer);
    expect(offer.defaultPrevented).toBe(true);
    expect(installOffer()).toBe('button');
    await expect(promptInstall()).resolves.toBe('accepted');
    expect(prompt).toHaveBeenCalledTimes(1);
    expect(installOffer()).toBeNull();
    await expect(promptInstall()).resolves.toBe('none');
  });

  it('gives iOS its note, and nothing once the app runs installed', () => {
    watchInstall(fakeWindow(IPHONE).win);
    expect(installOffer()).toBe('ios');
    watchInstall(fakeWindow(IPHONE, true).win);
    expect(install.installed).toBe(true);
    expect(installOffer()).toBeNull();
    expect(isIos('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15', 5)).toBe(true);
    expect(isIos('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15', 0)).toBe(false);
    expect(isIos(ANDROID)).toBe(false);
  });
});

describe('the shell’s service worker', () => {
  const ORIGIN = 'https://escouade.example.org';
  const worker = (url: string) => ({ scriptURL: url }) as ServiceWorker;

  it('is registered at /m/sw.js of scope /m/ alone, after every other of the origin went', async () => {
    const foreign = {
      scope: `${ORIGIN}/`,
      active: worker(`${ORIGIN}/sw.js`),
      waiting: null,
      installing: null,
      unregister: vi.fn(async () => true),
    };
    const ours = {
      scope: `${ORIGIN}/m/`,
      active: worker(`${ORIGIN}/m/sw.js`),
      waiting: null,
      installing: null,
      unregister: vi.fn(async () => true),
    };
    const order: string[] = [];
    const workers = {
      getRegistrations: vi.fn(async () => {
        order.push('list');
        return [foreign, ours] as unknown as ServiceWorkerRegistration[];
      }),
      register: vi.fn(async (url: string | URL) => {
        order.push(`register ${url}`);
        return {} as ServiceWorkerRegistration;
      }),
    };
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    await expect(registerShell(workers, ORIGIN)).resolves.toBe(true);
    expect(foreign.unregister).toHaveBeenCalledTimes(1);
    expect(ours.unregister).not.toHaveBeenCalled();
    expect(order).toEqual(['list', 'register /m/sw.js']);
    expect(workers.register).toHaveBeenCalledWith('/m/sw.js', { scope: '/m/', type: 'classic', updateViaCache: 'none' });
  });

  it('says false when the browser has none, or refuses it', async () => {
    await expect(registerShell(null, ORIGIN)).resolves.toBe(false);
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const refusing = { getRegistrations: async () => [], register: async () => Promise.reject(new Error('SecurityError')) };
    await expect(registerShell(refusing, ORIGIN)).resolves.toBe(false);
  });
});

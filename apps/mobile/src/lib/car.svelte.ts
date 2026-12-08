/**
 * The car mode of a space (ESC-80, docs/CAR.md § 7.4 and § 4.4): off by default, turned on space by space from the
 * phone. The native side keeps it (`setCarMode` of the plugin: the iPhone's `UserDefaults`, Android's
 * `SharedPreferences`), and the CarPlay scene and Android Auto (CAR-5) show only the spaces whose car mode is on.
 *
 * - **Turning it on** asks first: what it implies is said in plain words (the names and the answers said aloud, heard
 *   by the passengers; the voice from the phone to the core, then to the voice service set if it is online; nothing
 *   kept; no green light from the car). Only « Allumer » turns it on.
 * - **Turning it off** goes at once.
 * - **The space's policy** (`servers.carMode` to `false`, or its notifications without content: the glance's
 *   `carDenied`, `Core::car_refusal`) greys the switch and says why; a car mode already on can still be turned off.
 * - **A phone's alone**: a browser (the PWA, `npm run dev`) has no car; there, nothing of it is shown.
 * - Forgetting a space turns its car mode off (the native's `forgetSpace`).
 */

import { Capacitor } from '@capacitor/core';
import { EscouadeMobile, type CarModeOptions, type EscouadeMobilePlugin } from '@escouade/capacitor-mobile';
import type { PhoneSpace } from './phone-spaces.svelte';

declare const __ESCOUADE_VERSION__: string;

export interface CarDeps {
  plugin: Pick<EscouadeMobilePlugin, 'setCarMode' | 'carMode'>;
  /** Whether the app runs on a phone (Capacitor's), where a car can be. */
  native: () => boolean;
  /** The app's version, given with the space to the native side. */
  version: string;
}

/** The e2e's stand-in for the native side (`window.__ESCOUADE_CAR__`): what is on, and each call, to check. */
export interface PageCar {
  on: Record<string, boolean>;
  calls: CarModeOptions[];
}

// `npm run dev:server` (a build of development's alone): `?voiture` in the page's address makes it a phone's, its native
// side in memory, to try the car mode in a browser.
if (import.meta.env.DEV && typeof window !== 'undefined' && !window.__ESCOUADE_CAR__ && new URLSearchParams(location.search).has('voiture'))
  window.__ESCOUADE_CAR__ = { on: {}, calls: [] };

const pageCar = (): PageCar | null => (typeof window !== 'undefined' && window.__ESCOUADE_CAR__) || null;

/** The plugin's, or the e2e's stand-in when the page is given one. */
const plugin: CarDeps['plugin'] = {
  setCarMode: async (o) => {
    const fake = pageCar();
    if (!fake) return EscouadeMobile.setCarMode(o);
    fake.calls.push({ ...o });
    fake.on[o.space] = o.on;
  },
  carMode: async (o) => {
    const fake = pageCar();
    return fake ? { on: fake.on[o.space] === true } : EscouadeMobile.carMode(o);
  },
};

const defaults: CarDeps = {
  plugin,
  native: () => Capacitor.isNativePlatform() || pageCar() !== null,
  version: typeof __ESCOUADE_VERSION__ === 'string' ? __ESCOUADE_VERSION__ : '0.0.0',
};

let deps = defaults;

/** A test's in place of the app's (none: the app's again). */
export function useCarDeps(over: Partial<CarDeps> | null): void {
  deps = over ? { ...defaults, ...over } : defaults;
}

declare global {
  interface Window {
    /** The e2e's: the page acts as a phone's, where the car mode is shown, its native side this object. */
    __ESCOUADE_CAR__?: PageCar;
  }
}

export const car = $state<{
  /** Whether each space's car mode is on, as the native side said it. */
  on: Record<string, boolean>;
  /** The space whose turning on is asked: what it implies is shown, « Allumer » or « Pas maintenant ». */
  asking: string | null;
  /** The space whose car mode is being written. */
  busy: string | null;
  /** The space whose last change failed. */
  failed: string | null;
}>({ on: {}, asking: null, busy: null, failed: null });

/** Whether the car mode is shown at all: a phone's, never a browser's. */
export function carShown(): boolean {
  return deps.native();
}

/** The space's policy denies the car (its glance says it). */
export function carDenied(s: Pick<PhoneSpace, 'glance'>): boolean {
  return s.glance?.carDenied === true;
}

/** Whether the switch can be touched: off under a policy that denies the car, unless it is on (turning off stays). */
export function carLocked(s: Pick<PhoneSpace, 'id' | 'glance'>): boolean {
  return carDenied(s) && !car.on[s.id];
}

/** Reads the space's car mode from the native side (when its screen opens). */
export async function readCarMode(space: string): Promise<boolean> {
  if (!carShown()) return false;
  try {
    const { on } = await deps.plugin.carMode({ space });
    car.on[space] = on;
    return on;
  } catch {
    car.on[space] = false;
    return false;
  }
}

/** The switch touched: off goes at once; on asks first, with what it implies. */
export async function toggleCar(s: Pick<PhoneSpace, 'id' | 'name' | 'glance'>): Promise<void> {
  if (car.busy) return;
  car.failed = null;
  if (car.on[s.id]) {
    await write(s, false);
    return;
  }
  if (carLocked(s)) return;
  car.asking = s.id;
}

/** « Allumer »: the car mode of the space asked turns on. */
export async function confirmCar(s: Pick<PhoneSpace, 'id' | 'name' | 'glance'>): Promise<void> {
  if (car.asking !== s.id) return;
  car.asking = null;
  if (carLocked(s)) return;
  await write(s, true);
}

/** « Pas maintenant », the back, the scrim: it stays off. */
export function cancelCar(): void {
  car.asking = null;
}

async function write(s: Pick<PhoneSpace, 'id' | 'name'>, on: boolean): Promise<void> {
  car.busy = s.id;
  try {
    await deps.plugin.setCarMode({ space: s.id, on, name: s.name, version: deps.version });
    car.on[s.id] = on;
  } catch {
    car.failed = s.id;
    await readCarMode(s.id);
  } finally {
    car.busy = null;
  }
}

/** A space forgotten: the native side turned its car mode off with it. */
export function forgetCar(space: string): void {
  delete car.on[space];
  if (car.asking === space) car.asking = null;
  if (car.failed === space) car.failed = null;
}

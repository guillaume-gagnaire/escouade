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
 * - **The microphone** (ESC-985): neither Android Auto nor CarPlay asks for it, and no call goes without it. It is asked
 *   once the car mode is on (then the notifications, under Android 13, whose refusal prevents nothing). A car mode already
 *   on without it is told when the app opens (`CarBand`), until « Plus tard », and on the space's screen as long as it
 *   lasts; the phone's settings give it once the phone asks no more.
 * - Forgetting a space turns its car mode off (the native's `forgetSpace`).
 */

import { Capacitor } from '@capacitor/core';
import { EscouadeMobile, type CarAccess, type CarModeOptions, type EscouadeMobilePlugin } from '@escouade/capacitor-mobile';
import type { PhoneSpace } from './phone-spaces.svelte';

declare const __ESCOUADE_VERSION__: string;

export interface CarDeps {
  plugin: Pick<EscouadeMobilePlugin, 'setCarMode' | 'carMode' | 'carAccess' | 'askCarAccess' | 'openAppSettings'>;
  /** Whether the app runs on a phone (Capacitor's), where a car can be. */
  native: () => boolean;
  /** The app's version, given with the space to the native side. */
  version: string;
}

/** The e2e's stand-in for the native side (`window.__ESCOUADE_CAR__`): what is on, and each call, to check. */
export interface PageCar {
  on: Record<string, boolean>;
  calls: CarModeOptions[];
  /** What the phone lets (none: everything), and what it answers once asked (none: everything given). */
  access?: CarAccess;
  answer?: CarAccess;
  /** How many times the rights were asked, and the settings opened. */
  asked?: number;
  settings?: number;
}
const ALLOWED: CarAccess = { microphone: 'granted', notifications: true };

// `npm run dev:server` (a build of development's alone): `?voiture` in the page's address makes it a phone's, its native
// side in memory, to try the car mode in a browser; `?voiture=sans-micro`, a phone whose user refuses the microphone.
if (import.meta.env.DEV && typeof window !== 'undefined' && !window.__ESCOUADE_CAR__ && new URLSearchParams(location.search).has('voiture'))
  window.__ESCOUADE_CAR__ = {
    on: {},
    calls: [],
    access: { microphone: 'prompt', notifications: false },
    ...(new URLSearchParams(location.search).get('voiture') === 'sans-micro'
      ? { answer: { microphone: 'denied', notifications: false } }
      : {}),
  };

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
  carAccess: async () => {
    const fake = pageCar();
    return fake ? (fake.access ?? ALLOWED) : EscouadeMobile.carAccess();
  },
  askCarAccess: async () => {
    const fake = pageCar();
    if (!fake) return EscouadeMobile.askCarAccess();
    fake.asked = (fake.asked ?? 0) + 1;
    return (fake.access = fake.answer ?? ALLOWED);
  },
  openAppSettings: async () => {
    const fake = pageCar();
    if (!fake) return EscouadeMobile.openAppSettings();
    fake.settings = (fake.settings ?? 0) + 1;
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
  /** What the phone lets the car mode do; null when it was not read (no car mode on, a browser). */
  access: CarAccess | null;
  /** « Plus tard »: the band of the missing microphone is put away. */
  later: boolean;
}>({ on: {}, asking: null, busy: null, failed: null, access: null, later: false });

/** « Plus tard » kept across the app's openings, until the microphone is allowed. */
const LATER = 'escouade.car-mic-later';
function keepLater(on: boolean): void {
  car.later = on;
  try {
    if (on) localStorage.setItem(LATER, '1');
    else localStorage.removeItem(LATER);
  } catch {
    // A private window: until the app closes.
  }
}
function keptLater(): boolean {
  try {
    return localStorage.getItem(LATER) === '1';
  } catch {
    return car.later;
  }
}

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

/** A car mode is on without the microphone: touching an agent in the car calls nobody. */
export function carMuted(): boolean {
  return Object.values(car.on).includes(true) && car.access !== null && car.access.microphone !== 'granted';
}

/** Keeps what `ask` answers of the phone's rights; one that cannot answer tells nothing. */
async function readAccess(ask: () => Promise<CarAccess>): Promise<void> {
  try {
    car.access = await ask();
  } catch {
    car.access = null;
    return;
  }
  if (car.access.microphone === 'granted') keepLater(false);
  else car.later = keptLater();
}

/** At the app's opening and at each return to it: the spaces whose car mode is on, and the microphone they need. */
export async function checkCar(spaces: readonly Pick<PhoneSpace, 'id'>[]): Promise<void> {
  if (!carShown()) return;
  const on = await Promise.all(spaces.map((s) => readCarMode(s.id)));
  if (on.includes(true)) await readAccess(() => deps.plugin.carAccess());
}

/** « Autoriser »: the phone asks, or its settings open once it asks no more. */
export async function allowCar(): Promise<void> {
  if (car.access?.microphone === 'denied') await deps.plugin.openAppSettings().catch(() => {});
  else await readAccess(() => deps.plugin.askCarAccess());
}

/** « Plus tard »: the band goes, and does not come back at the next opening. */
export function laterCar(): void {
  keepLater(true);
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
  if (await write(s, true)) await readAccess(() => deps.plugin.askCarAccess());
}

/** « Pas maintenant », the back, the scrim: it stays off. */
export function cancelCar(): void {
  car.asking = null;
}

async function write(s: Pick<PhoneSpace, 'id' | 'name'>, on: boolean): Promise<boolean> {
  car.busy = s.id;
  try {
    await deps.plugin.setCarMode({ space: s.id, on, name: s.name, version: deps.version });
    car.on[s.id] = on;
    return true;
  } catch {
    car.failed = s.id;
    await readCarMode(s.id);
    return false;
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

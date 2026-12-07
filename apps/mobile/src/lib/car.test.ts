// The car mode of a space (ESC-80): off by default, read from the native side, turned on only after « Allumer » with
// the space's name and the app's version, off at once, greyed under the space's policy (turning off stays), a phone's
// alone, forgotten with its space.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { car, cancelCar, carDenied, carLocked, carShown, confirmCar, forgetCar, readCarMode, toggleCar, useCarDeps } from './car.svelte';
import type { Glance } from '$shared/lib/spaces.svelte';

function fakePlugin(on: Record<string, boolean> = {}) {
  return {
    setCarMode: vi.fn(async (o: { space: string; on: boolean; name: string; version: string }) => {
      on[o.space] = o.on;
    }),
    carMode: vi.fn(async (o: { space: string }) => ({ on: on[o.space] === true })),
  };
}

const glance = (carDenied?: boolean) => ({ carDenied }) as unknown as Glance;
const work = (denied?: boolean) => ({ id: 'srv-1', name: 'Travail', glance: glance(denied) });

function reset() {
  car.on = {};
  car.asking = null;
  car.busy = null;
  car.failed = null;
}

describe('the car mode of a space', () => {
  let plugin: ReturnType<typeof fakePlugin>;
  beforeEach(() => {
    reset();
    plugin = fakePlugin();
    useCarDeps({ plugin, native: () => true, version: '2.4.0' });
  });
  afterEach(() => useCarDeps(null));

  it('is off by default, read from the native side', async () => {
    expect(await readCarMode('srv-1')).toBe(false);
    expect(plugin.carMode).toHaveBeenCalledWith({ space: 'srv-1' });
    expect(car.on['srv-1']).toBe(false);
    plugin = fakePlugin({ 'srv-1': true });
    useCarDeps({ plugin, native: () => true, version: '2.4.0' });
    expect(await readCarMode('srv-1')).toBe(true);
    expect(car.on['srv-1']).toBe(true);
  });

  it('asks before turning on, and turns on only after « Allumer », with the name and the version', async () => {
    await toggleCar(work());
    expect(car.asking).toBe('srv-1');
    expect(plugin.setCarMode).not.toHaveBeenCalled();
    await confirmCar(work());
    expect(plugin.setCarMode).toHaveBeenCalledWith({ space: 'srv-1', on: true, name: 'Travail', version: '2.4.0' });
    expect(car.on['srv-1']).toBe(true);
    expect(car.asking).toBeNull();
  });

  it('stays off on « Pas maintenant »', async () => {
    await toggleCar(work());
    cancelCar();
    await confirmCar(work());
    expect(plugin.setCarMode).not.toHaveBeenCalled();
    expect(car.on['srv-1']).toBeUndefined();
  });

  it('turns off at once, without asking', async () => {
    car.on['srv-1'] = true;
    await toggleCar(work());
    expect(car.asking).toBeNull();
    expect(plugin.setCarMode).toHaveBeenCalledWith({ space: 'srv-1', on: false, name: 'Travail', version: '2.4.0' });
    expect(car.on['srv-1']).toBe(false);
  });

  it('is greyed under a policy that denies the car, but one already on can be turned off', async () => {
    expect(carDenied(work(true))).toBe(true);
    expect(carDenied(work(false))).toBe(false);
    expect(carDenied({ glance: null })).toBe(false);
    expect(carLocked(work(true))).toBe(true);
    await toggleCar(work(true));
    expect(car.asking).toBeNull();
    // Asked before the policy came: « Allumer » does nothing.
    car.asking = 'srv-1';
    await confirmCar(work(true));
    expect(plugin.setCarMode).not.toHaveBeenCalled();
    // On before the policy: turning it off stays.
    car.on['srv-1'] = true;
    expect(carLocked(work(true))).toBe(false);
    await toggleCar(work(true));
    expect(plugin.setCarMode).toHaveBeenCalledWith(expect.objectContaining({ on: false }));
    expect(car.on['srv-1']).toBe(false);
  });

  it('says a failure and reads again what the native side holds', async () => {
    plugin.setCarMode.mockRejectedValueOnce(new Error('NoSpace'));
    await toggleCar(work());
    await confirmCar(work());
    expect(car.failed).toBe('srv-1');
    expect(car.on['srv-1']).toBe(false);
    expect(car.busy).toBeNull();
    // The next touch clears it.
    await toggleCar(work());
    expect(car.failed).toBeNull();
  });

  it('is shown on a phone alone: a browser has no car, and asks nothing of the plugin', async () => {
    expect(carShown()).toBe(true);
    useCarDeps({ plugin, native: () => false });
    expect(carShown()).toBe(false);
    expect(await readCarMode('srv-1')).toBe(false);
    expect(plugin.carMode).not.toHaveBeenCalled();
  });

  it('is forgotten with its space', () => {
    car.on['srv-1'] = true;
    car.asking = 'srv-1';
    car.failed = 'srv-1';
    forgetCar('srv-1');
    expect(car.on['srv-1']).toBeUndefined();
    expect(car.asking).toBeNull();
    expect(car.failed).toBeNull();
  });
});

describe('the e2e’s stand-in for the native side', () => {
  beforeEach(reset);
  afterEach(() => {
    delete window.__ESCOUADE_CAR__;
    useCarDeps(null);
  });

  it('is used when the page is given one, and records each call', async () => {
    useCarDeps(null);
    expect(carShown()).toBe(false);
    window.__ESCOUADE_CAR__ = { on: {}, calls: [] };
    expect(carShown()).toBe(true);
    await toggleCar(work());
    await confirmCar(work());
    expect(window.__ESCOUADE_CAR__.on['srv-1']).toBe(true);
    expect(window.__ESCOUADE_CAR__.calls).toEqual([{ space: 'srv-1', on: true, name: 'Travail', version: expect.any(String) }]);
    expect(await readCarMode('srv-1')).toBe(true);
  });
});

// The focus given back when a screen of the « + » closes (ESC-841).
import { afterEach, describe, expect, it } from 'vitest';
import { giveBack } from './focus';

const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));

describe('giveBack', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  function shell() {
    document.body.innerHTML = '<header class="head"><button class="plus">+</button></header><button class="other">x</button>';
    return {
      plus: document.querySelector<HTMLElement>('.plus')!,
      other: document.querySelector<HTMLElement>('.other')!,
    };
  }

  it('gives it back to what opened the screen, when it is still there', () => {
    const { other } = shell();
    giveBack(other);
    expect(document.activeElement).toBe(other);
  });

  it('gives it to the « + » when what opened it is gone (the sheet of the « + »)', async () => {
    const { plus } = shell();
    const gone = document.createElement('button');
    giveBack(gone);
    await frame();
    expect(document.activeElement).toBe(plus);
  });

  it('gives it to the « + » when the page itself had it', async () => {
    const { plus } = shell();
    giveBack(document.body);
    await frame();
    expect(document.activeElement).toBe(plus);
  });

  it('never takes it from a screen that opened in its place', async () => {
    const { other } = shell();
    other.focus();
    giveBack(null);
    await frame();
    expect(document.activeElement).toBe(other);
  });
});

// A gesture of the driving is made on the document the core judged (ESC-941): the real library of src-tauri
// (`browserdrive.js`), called as the core calls it, with the address it checked (`at`). When the document is now of
// another origin, the click, the text, the choice and the key are refused there and the page hears none of them.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const LIB = readFileSync(resolve(__dirname, '../../src-tauri/src/browserdrive.js'), 'utf8');

/** The library run in a document whose address is `href`. */
function lib(href: string): (args: unknown) => Record<string, unknown> {
  const run = new Function('location', `return (${LIB}\n)`)(new URL(href)) as (args: unknown) => string;
  return (args) => JSON.parse(run(args));
}

const JUDGED = 'http://localhost:4100/app?x=1';

describe('a gesture on the document the core judged', () => {
  let heard: string[] = [];
  const onKey = () => heard.push('key');
  beforeEach(() => {
    heard = [];
    document.body.innerHTML =
      '<form><input id="name" value="Ada"><select id="pick"><option value="a">A</option><option value="b">B</option></select><button type="button" id="go">Go</button></form>';
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      x: 10,
      y: 10,
      width: 40,
      height: 20,
      top: 10,
      left: 10,
      right: 50,
      bottom: 30,
      toJSON: () => ({}),
    } as DOMRect);
    const go = document.getElementById('go')!;
    const name = document.getElementById('name')!;
    go.addEventListener('click', () => heard.push('click'));
    name.addEventListener('input', () => heard.push('input'));
    document.addEventListener('keydown', onKey);
    document.getElementById('pick')!.addEventListener('change', () => heard.push('change'));
  });
  afterEach(() => {
    vi.restoreAllMocks();
    document.removeEventListener('keydown', onKey);
    document.body.innerHTML = '';
  });

  const gestures = [
    { run: 'click', target: { css: '#go' } },
    { run: 'fill', target: { css: '#name' }, text: 'x' },
    { run: 'focus', target: { css: '#name' } },
    { run: 'choose', target: { css: '#pick' }, value: 'b' },
    { run: 'key', key: 'Enter', code: 'Enter' },
    { run: 'locate', target: { css: '#go' }, reveal: true },
    { run: 'where' },
  ];

  it('is refused when the document went to another origin, and the page hears nothing', () => {
    (document.getElementById('name') as HTMLInputElement).focus();
    for (const elsewhere of [
      'http://127.0.0.1:4100/app',
      'https://localhost:4100/app',
      'http://localhost:4101/app',
      'http://evil.localhost:4100/',
    ]) {
      const run = lib(elsewhere);
      for (const g of gestures) {
        expect(run({ ...g, at: JUDGED }), `${g.run} on ${elsewhere}`).toEqual({ error: 'moved' });
      }
    }
    expect(heard).toEqual([]);
    expect((document.getElementById('name') as HTMLInputElement).value).toBe('Ada');
    expect((document.getElementById('pick') as HTMLSelectElement).value).toBe('a');
  });

  it('is made on the same origin, another path or query of it included', () => {
    const run = lib('http://localhost:4100/other#top');
    expect(run({ run: 'click', target: { css: '#go' }, at: JUDGED })).toMatchObject({ found: true });
    expect(run({ run: 'fill', target: { css: '#name' }, text: 'Grace', at: JUDGED })).toMatchObject({ found: true });
    expect(run({ run: 'choose', target: { css: '#pick' }, value: 'b', at: JUDGED })).toMatchObject({ found: true });
    expect(run({ run: 'key', key: 'Enter', code: 'Enter', at: JUDGED })).toMatchObject({ done: true });
    expect(heard).toEqual(['click', 'input', 'change', 'key']);
  });

  it('is refused when the address the core gives is not one', () => {
    const run = lib(JUDGED);
    expect(run({ run: 'click', target: { css: '#go' }, at: 'not an address' })).toEqual({ error: 'moved' });
    expect(heard).toEqual([]);
  });

  it('is made as before when the core gives no address (the gestures that only show)', () => {
    const run = lib('http://elsewhere.example/');
    expect(run({ run: 'locate', target: { css: '#go' } })).toMatchObject({ found: true });
  });
});

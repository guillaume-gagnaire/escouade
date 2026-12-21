// Every select (ESC-978): one style in src/app.css, the field's (its height, corner, well, hairline, focus and disabled
// state), the system's arrow replaced by a chevron of the theme, the native list kept. No component draws a select of
// its own again: a compact one is `select.sm` or `select.xs`. Read from the styles as written: jsdom runs no CSS.
import { globSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = import.meta.dirname;
const css = readFileSync(path.join(SRC, 'app.css'), 'utf8');

/** The declarations of the rule of app.css whose selector list is exactly `selector` (not the end of a longer list). */
function rule(selector: string): string {
  let at = css.indexOf(`\n${selector} {`);
  while (at > 0 && css[at - 1] === ',') at = css.indexOf(`\n${selector} {`, at + 1);
  expect(at, selector).toBeGreaterThanOrEqual(0);
  return css.slice(at, css.indexOf('}', at));
}

describe('the common select', () => {
  it('has the field’s look, without the system’s arrow', () => {
    const base = rule('select');
    expect(base).toMatch(/appearance: none;/);
    expect(base).toMatch(/height: var\(--control-h\);/);
    expect(base).toMatch(/border-radius: var\(--control-r\);/);
    expect(base).toMatch(/background-color: var\(--well\);/);
    expect(base).toMatch(/box-shadow: inset 0 0 0 1px var\(--line-2\);/);
    // Past `.field`'s `background` shorthand: a selector stronger than a class.
    expect(rule('select:not([multiple])')).toMatch(/background-image: var\(--select-chevron\);/);
  });

  it('draws its chevron in each theme', () => {
    const chevrons = [...css.matchAll(/--select-chevron:\s*url\("data:image\/svg\+xml,[^"]*stroke='%23([0-9a-f]{6})'/g)].map((m) => m[1]);
    // Dark, light, and light before the script says the theme.
    expect(chevrons).toEqual(['989da6', '555a63', '555a63']);
  });

  it('says its focus and its disabled state as the field does', () => {
    expect(rule('select:focus,\nselect:focus-visible')).toMatch(/0 0 0 3px color-mix\(in oklch, var\(--p\) 14%, transparent\)/);
    expect(rule('select:disabled')).toMatch(/opacity: 0\.5;/);
  });

  it('gives its options the panel’s colours', () => {
    expect(rule('select option,\nselect optgroup')).toMatch(/background-color: var\(--panel\);[\s\S]*color: var\(--text\);/);
  });

  it('has a compact size of the scale', () => {
    expect(css).toMatch(/\.segmented\.small,\nselect\.sm \{\n {2}--control-h: var\(--control-h-sm\);/);
    expect(css).toMatch(/\.btn\.xs,\nselect\.xs \{\n {2}--control-h: var\(--control-h-xs\);/);
  });

  it('is never drawn again by a component', () => {
    const offenders: string[] = [];
    for (const file of globSync('components/**/*.svelte', { cwd: SRC })) {
      const text = readFileSync(path.join(SRC, file), 'utf8');
      const style = text.slice(text.indexOf('<style'));
      if (!text.includes('<style')) continue;
      // A rule whose selector ends on a select and that sets its height, padding, background, border or font size.
      for (const m of style.matchAll(/([^{}]*(?<![.\w-])select(?:\.[\w-]+)*(?::[\w-]+)?)\s*\{([^}]*)\}/g)) {
        if (/selected|user-select|select-/.test(m[1])) continue;
        const props = m[2].match(/^\s*(height|padding|background|border|border-radius|font-size|appearance):/gm);
        if (props && !/\.sel select/.test(m[1])) offenders.push(`${file}: ${m[1].trim()} → ${props.map((p) => p.trim()).join(' ')}`);
      }
    }
    expect(offenders).toEqual([]);
  });
});

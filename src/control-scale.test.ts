// The controls' scale (ESC-71): one scale of buttons for the whole app, its tokens in src/app.css. No component sets a
// height or a font size of its own on a button or a segment: it asks for a size of the scale (`--control-h:
// var(--control-h-sm)`), or writes why it cannot, right above its rule (`/* off-scale: <why> */`).
import { globSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { buttonClasses, controlRules, isControl, offScale, onScale, subject } from './test/control-scale';

const SRC = import.meta.dirname;

describe('the scale of the controls', () => {
  const css = readFileSync(path.join(SRC, 'app.css'), 'utf8');

  it('names its sizes, its font and its corner in app.css', () => {
    for (const token of [
      '--control-h-xs',
      '--control-h-sm',
      '--control-h-md',
      '--control-pad-sm',
      '--control-pad-md',
      '--control-fs',
      '--control-fw',
      '--control-r',
      '--control-seg-pad',
    ])
      expect(css).toMatch(new RegExp(`${token}:\\s*[^;]+;`));
  });

  it('gives a button with words, an icon alone and a segment the same height', () => {
    const rule = (sel: string) => {
      const at = css.indexOf(`\n${sel} {`);
      expect(at, sel).toBeGreaterThanOrEqual(0);
      return css.slice(at, css.indexOf('}', at));
    };
    expect(rule('.btn')).toMatch(/height: var\(--control-h\);/);
    expect(rule('.btn')).toMatch(/font-size: var\(--control-fs\);/);
    expect(rule('.icon-btn')).toMatch(/height: var\(--control-h\);/);
    expect(rule('.icon-btn')).toMatch(/width: var\(--control-h\);/);
    // The segment's shell is as high as a button: its buttons inside, its padding around them.
    expect(rule('.segmented')).toMatch(/padding: var\(--control-seg-pad\);/);
    expect(rule('.segmented button')).toMatch(/height: calc\(var\(--control-h\) - 2 \* var\(--control-seg-pad\)\);/);
    expect(rule('.segmented button')).toMatch(/font-size: var\(--control-fs\);/);
  });

  it('is asked compact or normal by a bar or a button', () => {
    expect(css).toMatch(
      /\.controls-sm,\s*\.btn\.sm,\s*\.btn\.small,\s*\.segmented\.small,\s*select\.sm \{\s*--control-h: var\(--control-h-sm\);/,
    );
    expect(css).toMatch(/\.controls-md,\s*\.btn\.md \{\s*--control-h: var\(--control-h-md\);/);
  });
});

describe('the components', () => {
  const files = globSync('**/*.svelte', { cwd: SRC }).map((f) => f.split(path.sep).join('/'));

  it('are all read', () => expect(files.length).toBeGreaterThan(100));

  it('set no height nor font size of their own on a button, outside the scale', () => {
    const found = files.flatMap((f) => controlRules(f, readFileSync(path.join(SRC, f), 'utf8')));
    expect(found.map((r) => `${r.file}: ${r.selector} { ${r.property}: ${r.value} }`)).toEqual([]);
  });

  it('keep their header of a conversation on the scale, compact', () => {
    const conv = readFileSync(path.join(SRC, 'components/Conversation.svelte'), 'utf8');
    expect(conv).toMatch(/\.actions \{[^}]*--control-h: var\(--control-h-sm\);/);
    expect(conv).toMatch(/class="vseg segmented"/);
    expect(conv).toMatch(/class="layout-seg segmented icons"/);
  });
});

describe('the guard', () => {
  const svelte = (style: string, markup = '<button class="btn">x</button>') => `${markup}\n<style>\n${style}\n</style>\n`;

  it('finds a height or a font size set by hand on a button or a segment', () => {
    const rules = controlRules(
      'X.svelte',
      svelte(`
  .bar .btn { height: 28px; }
  .vseg button { font-size: 12.5px; }
  .layout-seg { height: 24px; }
  @container c (max-width: 400px) { .icon-btn { height: 22px; } }
  .x [role='tab'] { font: 550 12px/1 var(--font); }`),
    );
    expect(rules.map((r) => [r.selector, r.property])).toEqual([
      ['.bar .btn', 'height'],
      ['.vseg button', 'font-size'],
      ['.layout-seg', 'height'],
      ['.icon-btn', 'height'],
      [".x [role='tab']", 'font'],
    ]);
  });

  it('finds the classes a component gives to its buttons', () => {
    const source = svelte('  .send { height: 32px; }', '<button class="btn primary send">Envoyer</button><span class="send-x"></span>');
    expect([...buttonClasses(source)]).toEqual(['send']);
    expect(controlRules('X.svelte', source)).toHaveLength(1);
  });

  it('lets the scale, a size that is none, and what is not a button be', () => {
    expect(
      controlRules(
        'X.svelte',
        svelte(`
  .btn { height: var(--control-h-sm); font-size: var(--control-fs); }
  .seg button { height: calc(var(--control-h) - 2 * var(--control-seg-pad)); }
  .btn { height: auto; }
  .btn .lbl { font-size: 11px; }
  .card { height: 40px; }
  .btn:hover .icon { height: 14px; }`),
      ),
    ).toEqual([]);
  });

  it('lets an exception be, with its reason written above its rule', () => {
    const rule = '.menu button { min-height: 34px; }';
    expect(controlRules('X.svelte', svelte(`  /* off-scale: a menu's row, as tall as its text. */\n  ${rule}`))).toEqual([]);
    expect(controlRules('X.svelte', svelte(`  /* off-scale: */\n  ${rule}`))).toHaveLength(1);
    expect(controlRules('X.svelte', svelte(`  /* a menu */\n  ${rule}`))).toHaveLength(1);
    expect(offScale(null)).toBe(false);
  });

  it('reads the element a selector styles', () => {
    expect(subject('.head .btn:has(.lbl)')).toBe('.btn');
    expect(subject(':global(.x) > button[aria-pressed="true"]:hover')).toBe('button[aria-pressed="true"]');
    expect(isControl('.vseg button')).toBe(true);
    expect(isControl('.vseg button .lbl')).toBe(false);
    expect(isControl('.btn.view + .ext', new Set(['ext']))).toBe(true);
    expect(onScale('var(--control-h-md)')).toBe(true);
    expect(onScale('30px')).toBe(false);
  });
});

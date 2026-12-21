// What asks to be seen, or waits, may stay so for hours (ESC-829): its animation has an end. An animation without end
// paints again at every frame for as long as the window is open; under WebKitGTK, which paints in software (WSLg), the
// cards of a day of a board that runs took several cores at rest. Read from the styles as they are written: jsdom does
// not run the components' styles.
import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const root = path.resolve(import.meta.dirname, '..');

/** The declarations of the rule whose selector is `selector`, in `file` (the first such rule). */
function rule(file: string, selector: string): string {
  const css = fs.readFileSync(path.join(root, file), 'utf8');
  const at = css.indexOf(`${selector} {`);
  expect(at, `${selector} in ${file}`).toBeGreaterThanOrEqual(0);
  return css.slice(at, css.indexOf('}', at));
}

describe('what asks to be seen or waits', () => {
  it.each([
    ['components/Sidebar.svelte', '.agent.alert'],
    ['components/ProjectTile.svelte', '.tile.alert'],
    ['components/StatusDot.svelte', '.waiting::after'],
    ['app.css', '.pulse'],
    ['app.css', '.count-badge'],
  ])('%s %s moves a few times, never without end', (file, selector) => {
    const declarations = rule(file, selector);
    const animation = /animation:\s*([^;]+);/.exec(declarations)?.[1] ?? '';
    expect(animation).not.toBe('');
    expect(animation).not.toMatch(/infinite/);
    expect(animation).toMatch(/\s\d+(\s|$)/);
  });

  it('a card to look at stays lit once its breathing is over', () => {
    expect(rule('components/Sidebar.svelte', '.agent.alert')).toMatch(/background:\s*color-mix\(in oklch, var\(--alert\) 14%/);
  });
});

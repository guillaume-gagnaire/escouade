import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { DESK_COMMANDS } from './desk-commands';

it('lists the desk commands of the core, no more and no less', () => {
  const list = readFileSync('src-tauri/src/remoteapi/list.rs', 'utf8');
  const blocks = [...list.matchAll(/^ {4}desk\(\w+\) \{\r?\n([\s\S]*?)^ {4}\}/gm)].map((m) => m[1]).join('');
  const names = [...blocks.matchAll(/^\s*(?:\w+::)+(\w+),/gm)].map((m) => m[1]);
  expect(names.length).toBeGreaterThan(0);
  expect([...DESK_COMMANDS].sort()).toEqual(names.sort());
});

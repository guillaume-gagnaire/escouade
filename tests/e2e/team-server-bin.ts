// The team server the end-to-end tests start: `escouade-team-server` built with the feature `test-support`, whose hidden
// command `test-team` makes their team (ESC-862). A binary without it is built again: the app's `tauri build` makes one,
// the server being a default member of the workspace.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';

/** Whether `bin` is a team server the tests can make a team with (`test-team` known to it). */
export function hasTestTeam(bin: string): boolean {
  return fs.existsSync(bin) && spawnSync(bin, ['help', 'test-team'], { stdio: 'ignore' }).status === 0;
}

/**
 * « Installer » of a harness not found (ESC-733), in Réglages › Comptes et harness: the command its plugin's manifest
 * gives for the system of the machine of the space — a server's when the window is on one, whatever the system of the
 * computer it is shown on — run there by the core (`harness_install`), its output followed (`harness_install_status`).
 */

import { connection } from './connection.svelte';
import { t } from './i18n';
import { api } from './ipc';
import { OS, type Os } from './platform';
import type { EngineDecl, EngineId, HarnessInstallRun } from './types';

/**
 * The system of the machine of the space the window is on: this computer's, else the one the server says in its
 * handshake; a server of before that does not say it is taken for Linux (what `escouade-server` runs on).
 */
export function spaceOs(c: Pick<typeof connection, 'state' | 'machine'> = connection, here: Os = OS): Os {
  if (c.machine?.os) return c.machine.os;
  return c.state === 'local' ? here : 'linux';
}

/** The window is on another machine than its own (a server, or a browser client of one). */
export const elsewhere = (c: Pick<typeof connection, 'state'> = connection): boolean => c.state !== 'local';

/** The command that installs `d` on `os`: Windows's, else the one of macOS and Linux. */
export function installCommand(d: Pick<EngineDecl, 'install'>, os: Os = spaceOs()): string {
  return os === 'windows' ? d.install.windows : d.install.unix;
}

/** The machine of the space, as the confirmation names it: the server's name, else « escouade@vps », else « ce poste ». */
export function machineName(c: Pick<typeof connection, 'state' | 'machine' | 'server'> = connection): string {
  if (!elsewhere(c)) return t('settings.claude.installRun.thisComputer');
  if (c.server?.name) return c.server.name;
  const m = c.machine;
  if (m?.host) return m.user ? `${m.user}@${m.host}` : m.host;
  return t('settings.claude.installRun.theServer');
}

/** How often a run is read again while it runs. */
export const FOLLOW_EVERY = 700;

/** The runs of the page, by harness. */
export const installs = $state<{ runs: Record<string, HarnessInstallRun>; asking: string | null }>({ runs: {}, asking: null });

/**
 * Starts the installation of `engine` on the machine of the space and follows it until it ends; `onEnd` is called then
 * (the harness read again). A refusal (a phone, root, no command) is a failed run, its reason said.
 */
export async function install(engine: EngineId, onEnd: (run: HarnessInstallRun) => void): Promise<void> {
  let run: HarnessInstallRun;
  try {
    run = await api.harnessInstall(engine);
  } catch (e) {
    run = failedRun(engine, e);
    installs.runs[engine] = run;
    onEnd(run);
    return;
  }
  installs.runs[engine] = run;
  while (run.state === 'running') {
    await new Promise((r) => setTimeout(r, FOLLOW_EVERY));
    const now = await api.harnessInstallStatus(engine).catch(() => null);
    if (!now) continue;
    run = now;
    installs.runs[engine] = run;
  }
  onEnd(run);
}

function failedRun(engine: EngineId, e: unknown): HarnessInstallRun {
  return {
    engine,
    state: 'failed',
    command: '',
    os: spaceOs(),
    output: '',
    error: typeof e === 'string' ? e : e instanceof Error ? e.message : String(e),
    startedAt: Date.now(),
  };
}

/** The last run of `engine` the core knows of (one started from another window, or before the page opened). */
export async function readRun(engine: EngineId): Promise<HarnessInstallRun | null> {
  const run = await api.harnessInstallStatus(engine).catch(() => null);
  if (run) installs.runs[engine] = run;
  return run;
}

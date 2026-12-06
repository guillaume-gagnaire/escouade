/**
 * « Sauvegarder le serveur » (ESC-35, `docs/REMOTE.md` « Sauvegarder le serveur »): a server backed up from a paired
 * computer, without a terminal. The server archives itself while it runs and gives the archive by chunks
 * (`server_backup_*`, a computer's alone, journaled); the window carries each chunk to this computer's core, which seals
 * it under the passphrase typed here into the file chosen here (`backup_seal_*`). Nothing of the archive is written on
 * the server; the passphrase never leaves this computer.
 *
 * « Ouvrir une sauvegarde… » (`backup_unseal`) opens a sealed backup into its `tar.gz`, for its restoration.
 *
 * « Restaurer une sauvegarde… » (ESC-78, `docs/REMOTE.md` « Restaurer le serveur »): a sealed backup put back on a new
 * server. This computer's core opens it with the passphrase typed here (`backup_restore_*`, which never send it), the
 * window carries its blocks to the server (`server_restore_*`, raw bodies), which checks the archive whole, writes it
 * apart and switches at its restart.
 */

/** The shortest passphrase (`backupseal::MIN_PASSPHRASE`). */
export const MIN_PASSPHRASE = 12;

/** The extension of a sealed backup. */
export const EXTENSION = 'escouade-backup';

/** The two machines: this computer's core, and the server's. */
export interface BackupCalls {
  here<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
  there<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
}

/** A backup the server started (`server::backup::Started`). */
export interface Started {
  id: string;
  parts: string[];
}

/** What the server archived (`server::backup::Summary`). */
export interface Summary {
  files: number;
  bytes: number;
  bases: number;
  skipped: number;
  changed: string[];
  changedCount: number;
  unreadable: number;
}

/** A file kept on this computer (`backupseal::Saved`). */
export interface Saved {
  path: string;
  bytes: number;
}

export interface Done {
  saved: Saved;
  summary: Summary | null;
}

export interface BackupChoice {
  /** The file chosen on this computer. */
  path: string;
  passphrase: string;
  /** The server's name and version, written in the file's head. */
  server: string;
  version: string;
  /** The projects and their worktrees go too. */
  projects: boolean;
}

/** Why a passphrase is not taken yet: too short, or its confirmation differs; none when it is. */
export function passphraseProblem(passphrase: string, again: string): 'short' | 'differ' | null {
  if ([...passphrase].length < MIN_PASSPHRASE) return 'short';
  if (passphrase !== again) return 'differ';
  return null;
}

/** The name offered for the file: `escouade-<server>-<day>.escouade-backup`. */
export function defaultName(server: string, at: Date = new Date()): string {
  const slug =
    server
      .normalize('NFD')
      .replace(/[̀-ͯ]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'serveur';
  const day = `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, '0')}-${String(at.getDate()).padStart(2, '0')}`;
  return `escouade-${slug}-${day}.${EXTENSION}`;
}

/** The backup stopped by the user. */
export class Stopped extends Error {
  override readonly name = 'Stopped';
}

/**
 * The whole backup: the sealed file begun here, the archive read from the server chunk by chunk and sealed into it,
 * then the file kept and the server told. `received` is called with the archive's bytes so far; `stopped` is asked
 * before each chunk. Stopped or failed: the server lets the backup go, the file is removed, and it throws (`Stopped`
 * when stopped).
 */
export async function backUp(
  c: BackupCalls,
  o: BackupChoice,
  received: (bytes: number) => void = () => {},
  stopped: () => boolean = () => false,
): Promise<Done> {
  const handle = await c.here<string>('backup_seal_open', {
    path: o.path,
    passphrase: o.passphrase,
    server: o.server,
    version: o.version,
  });
  let started: Started | null = null;
  let kept = false;
  try {
    started = await c.there<Started>('server_backup_start', { projects: o.projects });
    let total = 0;
    for (;;) {
      if (stopped()) throw new Stopped();
      const chunk = new Uint8Array(await c.there<ArrayBuffer>('server_backup_read', { id: started.id }));
      if (!chunk.byteLength) break;
      if (stopped()) throw new Stopped();
      await c.here('backup_seal_write', chunk, { headers: { 'x-handle': handle } });
      total += chunk.byteLength;
      received(total);
    }
    const saved = await c.here<Saved>('backup_seal_finish', { handle, keep: true });
    kept = true;
    const summary = await c.there<Summary | null>('server_backup_end', { id: started.id, saved: true });
    return { saved, summary };
  } catch (e) {
    if (!kept) {
      await c.here('backup_seal_finish', { handle, keep: false }).catch(() => {});
      if (started) await c.there('server_backup_end', { id: started.id, saved: false }).catch(() => {});
    }
    throw e;
  }
}

/** « Ouvrir une sauvegarde… »: the sealed file `from` opened into the `tar.gz` `to`. */
export function openBackup(c: Pick<BackupCalls, 'here'>, from: string, to: string, passphrase: string): Promise<Saved> {
  return c.here<Saved>('backup_unseal', { from, to, passphrase });
}

/** The `tar.gz` offered beside a sealed backup. */
export function openedName(from: string): string {
  const base = from.split(/[\\/]/).pop() ?? from;
  const stem = base.endsWith(`.${EXTENSION}`) ? base.slice(0, -EXTENSION.length - 1) : base;
  return `${stem}.tar.gz`;
}

/** Whether the server may be restored (`server::restore::Check`). */
export interface RestoreCheck {
  fresh: boolean;
  projects: number;
  agents: number;
  pending: boolean;
  supervisor: 'docker' | 'systemd' | null;
  free: number | null;
}

/** What a restoration holds (`server::restore::Report`). */
export interface RestoreReport {
  files: number;
  bytes: number;
  folders: number;
  links: number;
  projects: number;
  harnesses: string[];
  outside: string[];
  data: string;
}

/** How the last restoration ended (`server::restore::Outcome`): `restored`, `switching` or `undone`. */
export interface RestoreOutcome {
  outcome: 'restored' | 'switching' | 'undone';
  at: number;
  by: string;
  report: RestoreReport;
  devicesKept: number;
  error?: string;
}

/** A sealed backup opened here for a restoration (`backupseal::Reading`). */
export interface Reading {
  handle: string;
  server: string;
  version: string;
  at: number;
  size: number;
}

/**
 * The whole restoration: the sealed file `from` opened here (a wrong passphrase said before anything is sent), the
 * restoration begun on the server (refused on a server in use), each block carried to it, then the archive checked and
 * written apart there; the server restarts on it. `opened` is told what the file's head says, `sent` the bytes so far, `checking` when all are sent;
 * `stopped` is asked before each block. Stopped or failed: the server lets it go, nothing is kept apart, and it throws
 * (`Stopped` when stopped).
 */
export async function restore(
  c: BackupCalls,
  from: string,
  passphrase: string,
  sent: (bytes: number) => void = () => {},
  stopped: () => boolean = () => false,
  opened: (r: Reading) => void = () => {},
  checking: () => void = () => {},
): Promise<RestoreReport> {
  const r = await c.here<Reading>('backup_restore_open', { from, passphrase });
  opened(r);
  let id: string | null = null;
  let sending = true;
  try {
    id = await c.there<string>('server_restore_start', { size: r.size });
    let total = 0;
    for (;;) {
      if (stopped()) throw new Stopped();
      const block = new Uint8Array(await c.here<ArrayBuffer>('backup_restore_read', { handle: r.handle }));
      if (!block.byteLength) break;
      if (stopped()) throw new Stopped();
      await c.there('server_restore_write', block, { headers: { 'x-restore': id } });
      total += block.byteLength;
      sent(total);
    }
    // The server checks, then lets the restoration go itself when it refuses it.
    sending = false;
    checking();
    return await c.there<RestoreReport>('server_restore_finish', { id });
  } catch (e) {
    if (id && sending) await c.there('server_restore_cancel', { id }).catch(() => {});
    throw e;
  } finally {
    await c.here('backup_restore_close', { handle: r.handle }).catch(() => {});
  }
}

/**
 * The outcome of the restoration begun at `since`, once the server restarted on it: asked every `everyMs` (the calls
 * fail while the connection is down), for `forMs` at most. Null when it did not come.
 */
export async function restored(
  status: () => Promise<RestoreOutcome | null>,
  since: number,
  forMs = 180_000,
  everyMs = 1_500,
  sleep: (ms: number) => Promise<void> = (ms) => new Promise((go) => setTimeout(go, ms)),
): Promise<RestoreOutcome | null> {
  for (let waited = 0; waited <= forMs; waited += everyMs) {
    await sleep(everyMs);
    try {
      const o = await status();
      if (o && o.at >= since && o.outcome !== 'switching') return o;
    } catch {
      // The server restarting: the connection comes back.
    }
  }
  return null;
}

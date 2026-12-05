/**
 * « Sauvegarder le serveur » (ESC-35, `docs/REMOTE.md` « Sauvegarder le serveur »): a server backed up from a paired
 * computer, without a terminal. The server archives itself while it runs and gives the archive by chunks
 * (`server_backup_*`, a computer's alone, journaled); the window carries each chunk to this computer's core, which seals
 * it under the passphrase typed here into the file chosen here (`backup_seal_*`). Nothing of the archive is written on
 * the server; the passphrase never leaves this computer.
 *
 * « Ouvrir une sauvegarde… » (`backup_unseal`) opens a sealed backup into its `tar.gz`, for its restoration.
 */

/** The shortest passphrase (`backupseal::MIN_PASSPHRASE`). */
export const MIN_PASSPHRASE = 12;

/** The extension of a sealed backup. */
export const EXTENSION = 'escouade-backup';

/** The two machines: this computer's core, and the server's. */
export interface BackupCalls {
  here<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
  there<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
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

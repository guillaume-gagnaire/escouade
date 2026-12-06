// « Restaurer une sauvegarde » (ESC-78): the sealed file opened on this computer, its blocks carried raw to the server,
// which checks and writes the archive apart; a stop or a failure lets the server's restoration go; the outcome waited
// for while the server restarts.

import { describe, expect, it } from 'vitest';
import { restore, restored, Stopped, type BackupCalls, type RestoreOutcome } from './server-backup';

interface Seen {
  side: 'here' | 'there';
  cmd: string;
  args?: unknown;
  headers?: Record<string, string>;
}

const REPORT = { files: 4, bytes: 10, folders: 2, links: 0, projects: 1, harnesses: ['.claude'], outside: [], data: 'home/.escouade' };

function machines(blocks: number[], fail?: string) {
  const seen: Seen[] = [];
  const left = [...blocks];
  const c: BackupCalls = {
    async here(cmd, args, options) {
      seen.push({ side: 'here', cmd, args, headers: options?.headers });
      if (cmd === fail) throw new Error(`${cmd} refusé`);
      if (cmd === 'backup_restore_open') return { handle: 'r1', server: 'Travail', version: '2.3.0', at: 1, size: 99 } as never;
      if (cmd === 'backup_restore_read') return new Uint8Array(left.shift() ?? 0).fill(3).buffer as never;
      return null as never;
    },
    async there(cmd, args, options) {
      seen.push({ side: 'there', cmd, args, headers: options?.headers });
      if (cmd === fail) throw new Error(`${cmd} refusé`);
      if (cmd === 'server_restore_start') return 'x1' as never;
      if (cmd === 'server_restore_finish') return REPORT as never;
      return 0 as never;
    },
  };
  return { c, seen };
}

describe('a backup restored on a new server from this computer', () => {
  it('opens the file here, carries each block raw to the server, then lets it check and switch', async () => {
    const { c, seen } = machines([5, 3]);
    const got: number[] = [];
    let head = '';
    const report = await restore(
      c,
      '/home/me/s.escouade-backup',
      'une phrase longue',
      (n) => got.push(n),
      undefined,
      (r) => (head = r.server),
    );
    expect(report.files).toBe(4);
    expect(head).toBe('Travail');
    expect(got).toEqual([5, 8]);
    expect(seen.map((s) => `${s.side}:${s.cmd}`)).toEqual([
      'here:backup_restore_open',
      'there:server_restore_start',
      'here:backup_restore_read',
      'there:server_restore_write',
      'here:backup_restore_read',
      'there:server_restore_write',
      'here:backup_restore_read',
      'there:server_restore_finish',
      'here:backup_restore_close',
    ]);
    // The size said is the sealed file's; each block goes raw, with its restoration's id; the passphrase stays here.
    expect(seen[1].args).toEqual({ size: 99 });
    expect(seen[3].args).toBeInstanceOf(Uint8Array);
    expect(seen[3].headers).toEqual({ 'x-restore': 'x1' });
    expect(JSON.stringify(seen.filter((s) => s.side === 'there').map((s) => s.args))).not.toContain('une phrase longue');
  });

  it('lets the server go when stopped or when a block fails, and never once it checks', async () => {
    let stop = false;
    const a = machines([5, 3, 2]);
    const run = restore(
      a.c,
      '/f',
      'p',
      () => (stop = true),
      () => stop,
    );
    await expect(run).rejects.toBeInstanceOf(Stopped);
    expect(a.seen.map((s) => s.cmd)).toContain('server_restore_cancel');
    expect(a.seen.at(-1)?.cmd).toBe('backup_restore_close');

    const b = machines([5], 'backup_restore_read');
    await expect(restore(b.c, '/f', 'p')).rejects.toThrow('backup_restore_read refusé');
    expect(b.seen.map((s) => s.cmd)).toContain('server_restore_cancel');

    // Refused by the server's check: it lets it go itself.
    const d = machines([5], 'server_restore_finish');
    await expect(restore(d.c, '/f', 'p')).rejects.toThrow('server_restore_finish refusé');
    expect(d.seen.map((s) => s.cmd)).not.toContain('server_restore_cancel');

    // A wrong passphrase: nothing asked of the server.
    const e = machines([5], 'backup_restore_open');
    await expect(restore(e.c, '/f', 'p')).rejects.toThrow();
    expect(e.seen.filter((s) => s.side === 'there')).toEqual([]);
  });

  it('waits through the restart for the outcome of this restoration', async () => {
    const outcome: RestoreOutcome = { outcome: 'restored', at: 50, by: 'Portable', report: REPORT, devicesKept: 1 };
    const answers: (() => Promise<RestoreOutcome | null>)[] = [
      () => Promise.reject(new Error('hors ligne')),
      () => Promise.resolve({ ...outcome, outcome: 'switching' }),
      () => Promise.resolve({ ...outcome, at: 10 }),
      () => Promise.resolve(outcome),
    ];
    const got = await restored(
      () => answers.shift()!(),
      20,
      10_000,
      1,
      () => Promise.resolve(),
    );
    expect(got).toEqual(outcome);
    expect(
      await restored(
        () => Promise.resolve(null),
        20,
        3,
        1,
        () => Promise.resolve(),
      ),
    ).toBeNull();
  });
});

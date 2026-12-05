// « Sauvegarder le serveur » (ESC-35): the server's chunks carried to this computer's core and sealed into the file
// chosen here; the server told at the end; a stop or a failure removes the file and lets the server's backup go.

import { describe, expect, it } from 'vitest';
import { backUp, defaultName, openBackup, openedName, passphraseProblem, Stopped, type BackupCalls } from './server-backup';

interface Seen {
  side: 'here' | 'there';
  cmd: string;
  args?: unknown;
  headers?: Record<string, string>;
}

function machines(chunks: number[], fail?: string) {
  const seen: Seen[] = [];
  let left = [...chunks];
  const c: BackupCalls = {
    async here(cmd, args, options) {
      seen.push({ side: 'here', cmd, args, headers: options?.headers });
      if (cmd === fail) throw new Error(`${cmd} refusé`);
      if (cmd === 'backup_seal_open') return 'h1' as never;
      if (cmd === 'backup_seal_finish')
        return ((args as { keep: boolean }).keep ? { path: '/home/me/s.escouade-backup', bytes: 99 } : null) as never;
      return 0 as never;
    },
    async there(cmd, args) {
      seen.push({ side: 'there', cmd, args });
      if (cmd === fail) throw new Error(`${cmd} refusé`);
      if (cmd === 'server_backup_start') return { id: 'b1', parts: ['home/.escouade'] } as never;
      if (cmd === 'server_backup_read') {
        const n = left.shift() ?? 0;
        return new Uint8Array(n).fill(7).buffer as never;
      }
      if (cmd === 'server_backup_end')
        return { files: 3, bytes: 10, bases: 1, skipped: 0, changed: [], changedCount: 0, unreadable: 0 } as never;
      return null as never;
    },
  };
  return { c, seen, reset: (n: number[]) => (left = [...n]) };
}

const CHOICE = { path: '/home/me/s.escouade-backup', passphrase: 'une phrase longue', server: 'Travail', version: '2.3.0', projects: true };

describe('a server backed up from this computer', () => {
  it('carries each chunk of the server to the file of this computer, then keeps it and tells the server', async () => {
    const { c, seen } = machines([5, 3]);
    const got: number[] = [];
    const done = await backUp(c, CHOICE, (n) => got.push(n));
    expect(done.saved.path).toBe('/home/me/s.escouade-backup');
    expect(done.summary?.files).toBe(3);
    expect(got).toEqual([5, 8]);
    expect(seen.map((s) => `${s.side}:${s.cmd}`)).toEqual([
      'here:backup_seal_open',
      'there:server_backup_start',
      'there:server_backup_read',
      'here:backup_seal_write',
      'there:server_backup_read',
      'here:backup_seal_write',
      'there:server_backup_read',
      'here:backup_seal_finish',
      'there:server_backup_end',
    ]);
    // The passphrase stays on this computer: never in a call to the server.
    for (const s of seen.filter((s) => s.side === 'there')) expect(JSON.stringify(s.args)).not.toContain('une phrase');
    expect(seen[0]?.args).toMatchObject({ passphrase: 'une phrase longue', server: 'Travail', version: '2.3.0' });
    expect(seen[1]?.args).toEqual({ projects: true });
    const write = seen.find((s) => s.cmd === 'backup_seal_write');
    expect(write?.headers).toEqual({ 'x-handle': 'h1' });
    expect((write?.args as Uint8Array).byteLength).toBe(5);
    expect(seen.at(-1)?.args).toEqual({ id: 'b1', saved: true });
  });

  it('stopped, removes the file and lets the server’s backup go', async () => {
    const { c, seen } = machines([5, 5, 5]);
    let reads = 0;
    await expect(
      backUp(
        c,
        CHOICE,
        () => reads++,
        () => reads >= 1,
      ),
    ).rejects.toBeInstanceOf(Stopped);
    expect(seen.filter((s) => s.cmd === 'backup_seal_finish').map((s) => s.args)).toEqual([{ handle: 'h1', keep: false }]);
    expect(seen.filter((s) => s.cmd === 'server_backup_end').map((s) => s.args)).toEqual([{ id: 'b1', saved: false }]);
  });

  it('failed on the server, removes the file and says why', async () => {
    const { c, seen } = machines([5], 'server_backup_read');
    await expect(backUp(c, CHOICE)).rejects.toThrow('server_backup_read refusé');
    expect(seen.find((s) => s.cmd === 'backup_seal_finish')?.args).toEqual({ handle: 'h1', keep: false });
    expect(seen.find((s) => s.cmd === 'server_backup_end')?.args).toEqual({ id: 'b1', saved: false });
  });

  it('refused by the server at its start (a phone, a core that is no server): the file goes, nothing else is asked', async () => {
    const { c, seen } = machines([], 'server_backup_start');
    await expect(backUp(c, CHOICE)).rejects.toThrow('refusé');
    expect(seen.map((s) => s.cmd)).toEqual(['backup_seal_open', 'server_backup_start', 'backup_seal_finish']);
  });

  it('takes a passphrase of 12 characters typed twice the same', () => {
    expect(passphraseProblem('court', 'court')).toBe('short');
    expect(passphraseProblem('une phrase longue', 'une phrase longu')).toBe('differ');
    expect(passphraseProblem('une phrase longue', 'une phrase longue')).toBeNull();
  });

  it('offers a file named by the server and the day, and its archive beside it', () => {
    expect(defaultName('Équipe Coolify', new Date(2026, 11, 5))).toBe('escouade-equipe-coolify-2026-12-05.escouade-backup');
    expect(defaultName('***', new Date(2026, 0, 9))).toBe('escouade-serveur-2026-01-09.escouade-backup');
    expect(openedName('C:\\Users\\me\\escouade-travail-2026-12-05.escouade-backup')).toBe('escouade-travail-2026-12-05.tar.gz');
    expect(openedName('/tmp/autre.bin')).toBe('autre.bin.tar.gz');
  });

  it('opens a backup on this computer alone', async () => {
    const { c, seen } = machines([]);
    await openBackup(c, '/a.escouade-backup', '/a.tar.gz', 'une phrase longue');
    expect(seen).toEqual([
      {
        side: 'here',
        cmd: 'backup_unseal',
        args: { from: '/a.escouade-backup', to: '/a.tar.gz', passphrase: 'une phrase longue' },
        headers: undefined,
      },
    ]);
  });
});

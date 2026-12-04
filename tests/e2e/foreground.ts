// What Windows shows of the test's app (ESC-41): the window in front (`GetForegroundWindow`), watched as the test goes,
// and the app's windows with whether any part of them is on a screen. Never the user's own Escouade: the processes are
// those of the test's program, by its path.

import { spawn, execFileSync, type ChildProcess } from 'node:child_process';
import path from 'node:path';

/** A string for PowerShell, single-quoted: taken as it is. */
const ps = (text: string) => `'${text.replace(/'/g, "''")}'`;

const WIN32 = `
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class Esc41 {
  public delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromRect(ref RECT r, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static uint PidOf(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); return pid; }
  public static string[] Of(uint[] pids) {
    var all = new List<string>();
    EnumWindows((h, l) => {
      if (Array.IndexOf(pids, PidOf(h)) < 0 || !IsWindowVisible(h)) return true;
      var s = new System.Text.StringBuilder(512); GetWindowText(h, s, 512);
      var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
      RECT r; GetWindowRect(h, out r);
      // MONITOR_DEFAULTTONULL: no screen holds any part of it.
      bool on = !IsIconic(h) && MonitorFromRect(ref r, 0) != IntPtr.Zero;
      all.Add(h.ToInt64() + "\\t" + (on ? 1 : 0) + "\\t" + r.Left + "," + r.Top + "," + r.Right + "," + r.Bottom + "\\t" + c.ToString() + "\\t" + GetWindowLong(h, -20).ToString("x") + "\\t" + s.ToString());
      return true;
    }, IntPtr.Zero);
    return all.ToArray();
  }
}
"@
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
`;

/** The ids of the processes of `exe`. */
const pidsOf = (exe: string) =>
  `@(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -ieq ${ps(path.resolve(exe))} } | ForEach-Object { [uint32]$_.ProcessId })`;

export interface AppWindow {
  hwnd: number;
  /** Some part of it on a screen. */
  onScreen: boolean;
  rect: string;
  /** Its class (`Tauri Window`, a WebView2 host…) and its extended style, in hex. */
  className: string;
  exStyle: string;
  title: string;
}

/** The visible top-level windows of the processes of `exe`. */
export function appWindows(exe: string): AppWindow[] {
  const script = `${WIN32}\n[Esc41]::Of(${pidsOf(exe)}) | ForEach-Object { $_ }`;
  const out = execFileSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', windowsHide: true });
  return out
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => {
      const [hwnd, on, rect, className, exStyle, ...title] = line.split('\t');
      return { hwnd: Number(hwnd), onScreen: on === '1', rect, className, exStyle, title: title.join('\t') };
    });
}

export interface Foreground {
  hwnd: number;
  pid: number;
  /** One of the processes of the test's program. */
  app: boolean;
}

/** Watches the window in front, every 20 ms, until `stop()`: what it was at the start, then each change. */
export async function watchForeground(exe: string): Promise<{ seen: Foreground[]; stop: () => void }> {
  const script = `${WIN32}
$last = [IntPtr]::Zero; $n = 0
while ($true) {
  # The app's processes again every second: a launch, a WebView's process, come and go.
  if ($n % 50 -eq 0) { $pids = ${pidsOf(exe)} }
  $n++
  $h = [Esc41]::GetForegroundWindow()
  if ($h -ne $last) {
    $p = [Esc41]::PidOf($h)
    $isApp = if ($pids -contains $p) { 1 } else { 0 }
    [Console]::Out.WriteLine("$($h.ToInt64()) $p $isApp"); [Console]::Out.Flush()
    $last = $h
  }
  Start-Sleep -Milliseconds 20
}`;
  const child: ChildProcess = spawn('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], {
    stdio: ['ignore', 'pipe', 'inherit'],
    windowsHide: true,
  });
  const seen: Foreground[] = [];
  let ready: () => void = () => {};
  const first = new Promise<void>((ok) => (ready = ok));
  let rest = '';
  child.stdout?.setEncoding('utf8');
  child.stdout?.on('data', (chunk: string) => {
    rest += chunk;
    const lines = rest.split(/\r?\n/);
    rest = lines.pop() ?? '';
    for (const line of lines.filter(Boolean)) {
      const [hwnd, pid, app] = line.trim().split(' ').map(Number);
      seen.push({ hwnd, pid, app: app === 1 });
      ready();
    }
  });
  await Promise.race([first, new Promise((_, no) => setTimeout(() => no(new Error('the foreground watcher did not start')), 30_000))]);
  return { seen, stop: () => child.kill() };
}

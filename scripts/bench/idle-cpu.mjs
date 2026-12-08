// Measures the window at rest (ESC-829), on the data folder `big-state.mjs` made: the page's CPU time (WebView2's DevTools
// protocol, Performance.getMetrics), its JS heap, and the writes of state.json, over a while.
//   node scripts/bench/idle-cpu.mjs <exe> <data folder> <devtools port> [seconds=60] [profile.json]
// Windows only (WebView2). The app is started with that data folder, measured after it settled, then ended.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';

const [exe, data, portArg, secsArg, profileOut] = process.argv.slice(2);
if (!exe || !data || !portArg) {
  console.error('usage: node scripts/bench/idle-cpu.mjs <exe> <data folder> <devtools port> [seconds] [profile.json]');
  process.exit(1);
}
const port = Number(portArg);
const SECS = Number(secsArg ?? 60);
const SETTLE_MS = 25_000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const root = path.dirname(path.resolve(data));
const fixtures = path.resolve(import.meta.dirname, '..', '..', 'tests', 'fixtures');

/** The CPU time (s) of every process of the window: WebView2's of this data folder (page, drawing, GPU) and the app's. */
function processSeconds(webview) {
  const ps = `Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq ${child.pid} -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*${webview}*') } | ForEach-Object { '{0} {1} {2}' -f $_.Name, $_.KernelModeTime, $_.UserModeTime }`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', ps], { encoding: 'utf8' });
  const by = { app: 0, webview: 0 };
  for (const line of out.trim().split(/\r?\n/)) {
    const [name, k, u] = line.trim().split(' ');
    if (!name) continue;
    by[name === 'msedgewebview2.exe' ? 'webview' : 'app'] += (Number(k) + Number(u)) / 1e7;
  }
  return by;
}

const settingsFile = path.join(data, 'settings.json');
const settings = JSON.parse(fs.readFileSync(settingsFile, 'utf8'));
Object.assign(settings, {
  claudePath: path.join(fixtures, 'fake-claude.cmd'),
  sound: false,
  osNotifications: false,
  idleStopMinutes: 0,
  language: 'fr',
  accountsVersion: 1,
  autoUpdate: false,
  pluginsVerifiedSettled: true,
  // The machine's own sign-in folder of Claude Code, here a test one (CLAUDE_CONFIG_DIR below): the fake Claude runs.
  accounts: [{ id: 'principal', name: 'Principal', engine: 'claude', configDir: '', claudePath: '', active: true }],
});
fs.writeFileSync(settingsFile, JSON.stringify(settings));

const child = spawn(exe, [], {
  env: {
    ...process.env,
    ESCOUADE_DATA_DIR: path.resolve(data),
    WEBVIEW2_USER_DATA_FOLDER: path.join(root, 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} ${process.env.NO_GPU ? '--disable-gpu ' : ''}--disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --force-device-scale-factor=1`,
    CLAUDE_CONFIG_DIR: path.join(root, 'claude'),
    FAKE_CLAUDE_HOME: path.join(root, 'home'),
  },
  stdio: 'ignore',
});

async function target() {
  for (let i = 0; i < 120; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === 'page' && !t.url.startsWith('devtools'));
      if (page) return page.webSocketDebuggerUrl;
    } catch {}
    await sleep(500);
  }
  throw new Error('no page on the DevTools port');
}

let ws;
let seq = 0;
const waiting = new Map();
function send(method, params = {}) {
  const id = ++seq;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((ok, ko) => waiting.set(id, { ok, ko }));
}

function metricsOf(r) {
  return Object.fromEntries(r.metrics.map((m) => [m.name, m.value]));
}

try {
  ws = new WebSocket(await target());
  await new Promise((r) => ws.addEventListener('open', r));
  ws.addEventListener('message', (m) => {
    const msg = JSON.parse(m.data);
    const w = waiting.get(msg.id);
    if (!w) return;
    waiting.delete(msg.id);
    if (msg.error) w.ko(new Error(JSON.stringify(msg.error)));
    else w.ok(msg.result);
  });
  await send('Performance.enable');
  await sleep(SETTLE_MS);
  // BUSY=n: n agents on a long turn that writes nothing (the fake Claude waits), as agents at work on a tool are.
  // WRITE=n: the first n agents (the long conversation, on screen, first) write a message every 250 ms for 2 minutes.
  const busy = Number(process.env.BUSY ?? 0);
  const writing = Number(process.env.WRITE ?? 0);
  const says = JSON.stringify(
    Array.from({ length: 480 }, (_, i) => [{ say: `Message ${i} : ${'texte '.repeat(40)}` }, { wait: 250 }]).flat(),
  );
  for (let i = writing ? 0 : 1; i < (writing ? writing : busy + 1); i++) {
    const id = `agent${String(i).padStart(4, '0')}`;
    const text = writing ? `faits-workflow: ${says}` : 'faits-workflow: [{"wait": 600000}]';
    const r = await send('Runtime.evaluate', {
      expression: `window.__TAURI_INTERNALS__.invoke('send_message', { id: '${id}', text: '${text}', attachments: [], files: [] })`,
      awaitPromise: true,
    });
    if (r.exceptionDetails) console.error(id, JSON.stringify(r.exceptionDetails).slice(0, 400));
  }
  // ALERT=n: n agents out of sight end a short turn, then the window rests: their cards ask to be seen, as after a day of a
  // board that runs.
  const alert = Number(process.env.ALERT ?? 0);
  for (let i = 1; i <= alert; i++) {
    const id = `agent${String(i).padStart(4, '0')}`;
    await send('Runtime.evaluate', {
      expression: `window.__TAURI_INTERNALS__.invoke('send_message', { id: '${id}', text: 'faits-workflow: [{"say": "Fini."}]', attachments: [], files: [] })`,
      awaitPromise: true,
    });
  }
  if (busy || writing) await sleep(10_000);
  if (alert) await sleep(20_000);
  const stateFile = path.join(data, 'state.json');
  const writes = [];
  let last = fs.statSync(stateFile).mtimeMs;
  const poll = setInterval(() => {
    try {
      const s = fs.statSync(stateFile);
      if (s.mtimeMs !== last) {
        last = s.mtimeMs;
        writes.push(s.size);
      }
    } catch {}
  }, 50);
  if (profileOut) {
    await send('Profiler.enable');
    await send('Profiler.setSamplingInterval', { interval: 1000 });
    await send('Profiler.start');
  }
  // MUTATIONS=1: what the page changes while it rests, by element (a change of the page is a paint, and under WebKitGTK
  // without a GPU every paint goes through a software GL).
  if (process.env.MUTATIONS) {
    await send('Runtime.evaluate', {
      expression: `(() => {
        const name = (n) => { const e = n.nodeType === 1 ? n : n.parentElement; if (!e) return '?';
          return e.tagName.toLowerCase() + (e.className && typeof e.className === 'string' ? '.' + e.className.trim().split(/\\s+/).slice(0, 3).join('.') : ''); };
        window.__mutations = {};
        new MutationObserver((list) => { for (const m of list) { const k = m.type + ' ' + (m.attributeName ?? '') + ' ' + name(m.target);
          window.__mutations[k] = (window.__mutations[k] ?? 0) + 1; } })
          .observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
      })()`,
    });
  }
  const webview = path.join(root, 'webview');
  const pa = processSeconds(webview);
  const a = metricsOf(await send('Performance.getMetrics'));
  const t0 = Date.now();
  await sleep(SECS * 1000);
  const b = metricsOf(await send('Performance.getMetrics'));
  const wall = (Date.now() - t0) / 1000;
  const pb = processSeconds(webview);
  clearInterval(poll);
  if (profileOut) {
    const { profile } = await send('Profiler.stop');
    fs.writeFileSync(profileOut, JSON.stringify(profile));
  }
  if (process.env.SHOT) {
    const { data: png } = await send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(process.env.SHOT, Buffer.from(png, 'base64'));
  }
  if (process.env.MUTATIONS) {
    const r = await send('Runtime.evaluate', { expression: 'JSON.stringify(window.__mutations)', returnByValue: true });
    const top = Object.entries(JSON.parse(r.result.value)).sort((x, y) => y[1] - x[1]);
    console.log(
      top
        .slice(0, 25)
        .map(([k, n]) => `${String(n).padStart(6)}  ${k}`)
        .join('\n'),
    );
  }
  const pct = (k) => ((100 * (b[k] - a[k])) / wall).toFixed(1);
  const dom = (await send('Runtime.evaluate', { expression: 'document.getElementsByTagName("*").length', returnByValue: true })).result
    .value;
  console.log(
    JSON.stringify(
      {
        seconds: Math.round(wall),
        webviewProcessesPct: Number(((100 * (pb.webview - pa.webview)) / wall).toFixed(1)),
        appProcessPct: Number(((100 * (pb.app - pa.app)) / wall).toFixed(1)),
        cpuTaskPct: Number(pct('TaskDuration')),
        scriptPct: Number(pct('ScriptDuration')),
        layoutPct: Number(pct('LayoutDuration')),
        stylePct: Number(pct('RecalcStyleDuration')),
        layouts: b.LayoutCount - a.LayoutCount,
        styleRecalcs: b.RecalcStyleCount - a.RecalcStyleCount,
        jsHeapMb: Math.round(b.JSHeapUsedSize / 1e6),
        domNodes: dom,
        stateWritesPerMin: Math.round((writes.length * 60) / wall),
        stateWriteKb: writes.length ? Math.round(writes[writes.length - 1] / 1024) : 0,
      },
      null,
      2,
    ),
  );
} finally {
  try {
    ws?.close();
  } catch {}
  child.kill();
}

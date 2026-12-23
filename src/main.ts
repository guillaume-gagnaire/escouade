// First: the `<style>` elements created from now on carry the page's nonce (lib/style-nonce.ts).
import './lib/style-nonce-boot';
import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { earlyAppearance } from './lib/appearance';
import { guardFileDrops } from './lib/attachments';
import { guardLinks } from './lib/links';
import { earlyPluginTheme } from './lib/plugin-theme.svelte';
import { markWebKit } from './lib/webkit';
import { app } from './lib/state.svelte';
import { seenAtStart, showWhatsUp } from './lib/whats-up';
import { startBrowserClient } from './lib/browser-client.svelte';
import { served } from './lib/transport';

// The app is a desktop window: keep the browser's own context menu out of the way,
// except in text fields where copy/paste matters.
window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest('input, textarea, .md, .xterm')) e.preventDefault();
});

// Files are dropped on the composer only: anywhere else the WebView would open them.
guardFileDrops(window);

// A link never takes the window away from the app: the ones that go outside open in the browser.
guardLinks(document);

// What's up ?: what counts as seen is known at once (and kept at the very first start), before the settings are read.
const whatsUpSeen = seenAtStart();
// Its window comes once the interface knows its language (the settings'): its notes and its words are in that one. In
// a browser without the app (`?whats-up=apercu`), the browser's language at once. The page escouade-server serves
// (vite.web.config.ts) is the app: it waits as the window does, and never looks for Tauri (the test falls away there).
const inApp = !!import.meta.env.ESCOUADE_WEB || '__TAURI_INTERNALS__' in window;
const whatsUpReady = setInterval(() => {
  if (inApp && !app.ready) return;
  clearInterval(whatsUpReady);
  showWhatsUp(document.querySelector<HTMLTemplateElement>('template#whats-up'), whatsUpSeen);
}, 50);

// The theme the page kept, before the first render: the settings say it again a moment later.
earlyAppearance();
// And the colours of the plugin's theme it showed (Réglages › Général › Apparence), until the plugins are read.
earlyPluginTheme();

// Under WebKit (Linux, macOS), what crashes its web process is turned off (app.css, `:root.webkit`).
markWebKit();

mount(App, { target: document.getElementById('app')! });

// The page escouade-server serves (BC-2): its device read, then its server, or its pairing.
if (served) void startBrowserClient();

// Study of ESC-984, never merged: what the driver (src-tauri/src/study_984.rs) asks of the page.
import { api } from './lib/ipc';
import { getXTerm } from './lib/terminals';
import { onboarding } from './lib/onboarding.svelte';
import { newTerminal } from './lib/term-actions';
const study = {
  app,
  frames: 0,
  done: null as string | null,
  async open() {
    const p = await api.createProject({ path: '/tmp/study-project', name: 'study', color: '#ff7800', worktreePerAgent: false, firstAgent: null, restore: false });
    if (!app.projects.some((x) => x.id === p.id)) app.projects.push(p);
    onboarding.shown = false;
    app.ui.activeProject = p.id;
    await newTerminal(p.id);
    app.modal = null;
  },
  x: () => getXTerm(app.terminals.at(-1)?.id ?? ''),
  text: () => {
    const b = study.x()?.term.buffer.active;
    return b ? Array.from({ length: b.length }, (_, i) => b.getLine(i)?.translateToString(true) ?? '').join('\n') : '';
  },
  resizes: 0,
  layout: () =>
    [innerWidth, innerHeight, study.x()?.term.cols, study.x()?.term.rows].join(' ') +
    [...document.querySelectorAll('header,main,aside,nav,section,button,.xterm')].map((e) => { const b = e.getBoundingClientRect(); return [b.x, b.y, b.width, b.height].map((n) => n.toFixed(1)).join(','); }).join(';'),
  // Whether a canvas of the terminal lost its context (getContext gives the one it has).
  lost: () => [...(study.x()?.host.querySelectorAll('canvas') ?? [])].some((c) => c.getContext('webgl2')?.isContextLost() ?? false),
  // Whether the terminal is what shows in the middle of its place.
  seen: () => {
    const h = study.x()?.host;
    const b = h?.getBoundingClientRect();
    return !!h && !!b && b.width > 100 && b.height > 100 && h.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2));
  },
  renderer: () => study.x()?.renderer.renderer ?? 'none',
  type: (s: string) => study.x()?.term.input(s, true),
  held: null as unknown,
  // What each canvas of the terminal holds, read in the frame that draws it: the pixels that are not its commonest.
  hold: () => {
    const x = study.x();
    if (!x) return;
    x.term.refresh(0, x.term.rows - 1);
    requestAnimationFrame(() => {
      const out: Record<string, number> = { canvases: 0 };
      for (const c of x.host.querySelectorAll('canvas')) {
        out.canvases++;
        if (!c.width || !c.height) continue;
        const gl = c.getContext('webgl2');
        const copy = document.createElement('canvas');
        copy.width = c.width;
        copy.height = c.height;
        const ctx = copy.getContext('2d')!;
        ctx.drawImage(c, 0, 0);
        const d = new Uint32Array(ctx.getImageData(0, 0, c.width, c.height).data.buffer);
        const n = new Map<number, number>();
        for (const v of d) n.set(v, (n.get(v) ?? 0) + 1);
        const kind = gl ? 'webgl' : '2d';
        out[kind] = (out[kind] ?? 0) + d.length - Math.max(...n.values());
      }
      study.held = out;
    });
  },
  canvases: () =>
    [...(study.x()?.host.querySelectorAll('canvas') ?? [])].map((c) => { const b = c.getBoundingClientRect(); const s = getComputedStyle(c); return [c.className, c.width, c.height, b.x, b.y, b.width, b.height, s.visibility, s.opacity, s.zIndex, s.display].join(' '); }),
  lose: () => {
    for (const c of study.x()?.host.querySelectorAll('canvas') ?? []) c.getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext();
  },
  square: '',
  squares: () => {
    const put = (e: HTMLElement, left: number) => {
      e.className = 'study-square';
      e.style.cssText = `position:fixed;left:${left}px;top:400px;width:60px;height:40px;z-index:99999`;
      document.body.appendChild(e);
    };
    const div = document.createElement('div');
    put(div, 700);
    div.style.background = '#ff0000';
    const flat = document.createElement('canvas');
    flat.width = 60;
    flat.height = 40;
    put(flat, 780);
    const f = flat.getContext('2d')!;
    f.fillStyle = '#ff0000';
    f.fillRect(0, 0, 60, 40);
    const deep = document.createElement('canvas');
    deep.width = 60;
    deep.height = 40;
    put(deep, 860);
    const gl = deep.getContext('webgl2');
    const draw = () => {
      if (!deep.isConnected || !gl) return;
      gl.clearColor(1, 0, 0, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      const px = new Uint8Array(4);
      gl.readPixels(5, 5, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      study.square = `webgl2 ${!!gl}, its pixel ${[...px].join(',')}`;
      requestAnimationFrame(draw);
    };
    study.square = 'no webgl2';
    draw();
  },
  unsquare: () => document.querySelectorAll('.study-square').forEach((e) => e.remove()),
};
(window as unknown as { __study: typeof study }).__study = study;
const tick = () => {
  study.frames++;
  requestAnimationFrame(tick);
};
requestAnimationFrame(tick);

addEventListener('resize', () => study.resizes++);

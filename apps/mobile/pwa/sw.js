// Escouade's service worker (ESC-5, docs/REMOTE.md « L'app du téléphone en PWA »): the one of this origin, served by
// escouade-server at /m/sw.js alone, of scope /m/ (Service-Worker-Allowed: /m/). Written by the build of the PWA
// (apps/mobile/vite.config.ts, `--mode pwa`), which puts the list of the shell's files and its version below.
//
// - It keeps the app's shell, and nothing else: its page (/m/), its scripts, styles, fonts, icons and manifest, as the
//   build lists them. The app then opens offline and says « Hors ligne », with the last state it knew (kept by the app
//   itself, never here).
// - It never keeps an answer of the API: the app speaks to the server by its WebSocket (/remote), which a service worker
//   never sees; a request that is not the shell's (another path, a query, another origin, another method) is left to
//   the network, untouched.
// - It never serves another page of the origin: its scope is /m/, and / (the browser's page) is outside it.
// - The page is asked of the network first (its policy's nonce is drawn for each answer), the copy kept only offline;
//   the other files, named from their content, from the copy.

const VERSION = '__ESCOUADE_SHELL_VERSION__';
const FILES = __ESCOUADE_SHELL_FILES__;
const CACHE = 'escouade-shell-' + VERSION;
const SCOPE = new URL('./', self.location.href);
const PAGE = SCOPE.href;
const SHELL = new Set(FILES.map((name) => new URL(name, SCOPE).href));

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll([PAGE, ...SHELL]))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k.startsWith('escouade-shell-') && k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin || url.search) return;
  const href = url.origin + url.pathname;
  if (request.mode === 'navigate') {
    if (href !== PAGE) return;
    event.respondWith(
      fetch(request)
        .then((answer) => {
          if (answer.ok && answer.type === 'basic') {
            const copy = answer.clone();
            event.waitUntil(caches.open(CACHE).then((cache) => cache.put(PAGE, copy)));
          }
          return answer;
        })
        .catch(() => caches.match(PAGE, { cacheName: CACHE }).then((kept) => kept || Response.error())),
    );
    return;
  }
  if (!SHELL.has(href)) return;
  event.respondWith(caches.match(href, { cacheName: CACHE }).then((kept) => kept || fetch(request)));
});

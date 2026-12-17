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
// - Its notifications (ESC-6, Web Push): the server encrypts each for this browser alone (RFC 8291); the push service
//   only wakes this worker, which shows what the server said may be shown (what waits, the project, the agent: never a
//   question's text, a command or a secret) and, touched, opens /m/ on what it announced, by ids alone. Nothing of it
//   is kept, and it never opens a page out of its scope. A request to enter a team (MT-6) offers « Refuser » and nothing
//   else: the worker speaks to no server, so it opens the app on that request and says the gesture to it by a message,
//   never by the address (a link that came from elsewhere refuses nothing).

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

// ---------- the notifications (ESC-6) ----------

const ICON = new URL('icons/icon-192.png', SCOPE).href;
const ID = /^[A-Za-z0-9_-]{1,80}$/;
/** The line of « À toi » of a request to enter a team: the team's id and the request's. */
const ENTRY = /^teamadmission:[0-9a-f]{32}:[0-9a-f]{32}$/;

/** What a notice opens, its ids checked: an agent's conversation, a project's board, « À toi » (on a line), or none. */
function targetOf(t) {
  if (!t || typeof t !== 'object') return null;
  if (t.open === 'agent' && ID.test(t.projectId) && ID.test(t.agentId))
    return { open: 'agent', projectId: t.projectId, agentId: t.agentId };
  if (t.open === 'board' && ID.test(t.projectId)) return { open: 'board', projectId: t.projectId };
  if (t.open === 'inbox') return ENTRY.test(t.key) ? { open: 'inbox', key: t.key } : { open: 'inbox' };
  return null;
}

/** The address of the app that opens `target`: always /m/, its fragment the target's. */
function urlOf(target) {
  if (!target) return PAGE;
  if (target.open === 'agent') return PAGE + '#agent/' + target.projectId + '/' + target.agentId;
  if (target.open === 'inbox') return PAGE + (target.key ? '#inbox/' + target.key : '#inbox');
  return PAGE + '#kanban';
}

/** What replaces what on the phone's screen: one notification an agent, one a request to enter, one for the rest. */
function tagOf(target) {
  if (target && target.open === 'agent') return 'agent-' + target.agentId;
  if (target && target.open === 'inbox') return target.key || 'entries';
  return 'escouade';
}

function text(value, most) {
  return typeof value === 'string' ? value.slice(0, most) : '';
}

self.addEventListener('push', (event) => {
  let notice = null;
  try {
    notice = event.data ? event.data.json() : null;
  } catch {
    notice = null;
  }
  // `userVisibleOnly`: every push shows a notification, at worst « Escouade ».
  const target = targetOf(notice && notice.target);
  const title = text(notice && notice.title, 120) || 'Escouade';
  const refuse = target && target.open === 'inbox' && target.key ? text(notice.refuse, 40) : '';
  event.waitUntil(
    self.registration.showNotification(title, {
      body: text(notice && notice.body, 200),
      icon: ICON,
      badge: ICON,
      tag: tagOf(target),
      renotify: true,
      // The only gesture ever offered from the notification: letting someone in is the computer's (M7-C).
      ...(refuse ? { actions: [{ action: 'refuse', title: refuse }] } : {}),
      data: { target },
    }),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const target = targetOf(event.notification.data && event.notification.data.target);
  const url = urlOf(target);
  const message = { escouade: 'open', target };
  if (event.action === 'refuse' && target && target.open === 'inbox' && target.key) message.act = 'refuse';
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((windows) => {
      const open = windows.find((w) => w.url.startsWith(PAGE));
      if (open) {
        open.postMessage(message);
        return open.focus();
      }
      // The page opened reads what its address names; a gesture is said to it by the message alone.
      return self.clients.openWindow(url).then((page) => {
        if (page && message.act) page.postMessage(message);
        return page;
      });
    }),
  );
});

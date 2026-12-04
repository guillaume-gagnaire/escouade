// The projects' logos (ESC-167), as `data:` URLs for their tiles: asked of the backend once per logo file (a new logo
// is a new file), kept for the rest of the run. Shown in an `<img>`: an SVG's scripts never run.

import { pickHere } from './poste/say';
import { coreElsewhere, inBrowserPage, onServer } from './connection.svelte';
import { chooseFiles } from './poste/browser';
import { t } from './i18n';
import { api } from './ipc';
import { baseName, bytesOfDataUrl } from './server-moves.svelte';
import { local } from './transport';
import { app } from './state.svelte';
import type { Project } from './types';

const urls = $state<Record<string, string | null>>({});
/** Asked already: not state, read and written while a tile is drawn. */
const asked = new Set<string>();

const keyOf = (p: Pick<Project, 'id' | 'logo'>) => `${p.id}/${p.logo}`;

/** The project's logo, null while it has none or until the backend gave it. */
export function logoUrl(p: Pick<Project, 'id' | 'logo'>): string | null {
  if (!p.logo) return null;
  const key = keyOf(p);
  if (!asked.has(key)) {
    asked.add(key);
    api
      .projectLogo(p.id)
      .then((url) => (urls[key] = url))
      .catch(() => (urls[key] = null));
  }
  return urls[key] ?? null;
}

/** The logo the window has already (the preview of the file chosen), for the project saved with it. */
export function knowLogo(p: Pick<Project, 'id' | 'logo'>, url: string) {
  if (!p.logo) return;
  asked.add(keyOf(p));
  urls[keyOf(p)] = url;
}

/** The extensions « Choisir une image… » offers; the backend knows an image by its bytes all the same. */
export const LOGO_EXTENSIONS = ['png', 'jpg', 'jpeg', 'webp', 'svg', 'ico'];

/**
 * « Choisir une image… »: a file chosen, read as a logo would be taken; null when none was chosen or it is refused (too
 * heavy, unreadable, of another format), which a toast says.
 */
export async function pickLogo(): Promise<{ path: string; url: string } | null> {
  if (inBrowserPage()) return pickLogoInBrowser();
  const path = await pickHere({
    multiple: false,
    title: t('settings.project.logoTitle'),
    filters: [{ name: t('settings.project.logoFilter'), extensions: LOGO_EXTENSIONS }],
  });
  if (typeof path !== 'string') return null;
  // The image is this computer's: read here, whichever core the window speaks to (ESC-538).
  const url = await app.run(onServer() ? local<string>('read_logo', { path }) : api.readLogo(path));
  return url ? { path, url } : null;
}

/** The most a logo weighs (`projectlogo::MAX_LOGO`): said here before its bytes go. */
const MAX_LOGO = 1024 * 1024;

/**
 * In the browser's page (BC-3, ESC-714): the image chosen in the browser's picker, read here as a `data:` URL for its
 * preview (an `<img>`: an SVG's scripts never run); its bytes go to the server once the project is saved
 * (`set_project_logo_bytes`, which checks them as a logo). Its name stands for its path.
 */
async function pickLogoInBrowser(): Promise<{ path: string; url: string } | null> {
  const [file] = await chooseFiles({ accept: LOGO_EXTENSIONS.map((e) => `.${e}`).join(',') });
  if (!file) return null;
  if (file.size > MAX_LOGO) {
    app.toast(t('browser.logo.tooBig', { name: file.name }), 'error');
    return null;
  }
  const url = await new Promise<string | null>((resolve) => {
    const r = new FileReader();
    r.onload = () => resolve(typeof r.result === 'string' ? r.result : null);
    r.onerror = () => resolve(null);
    r.readAsDataURL(file);
  });
  if (!url) app.toast(t('composer.attachments.unreadable', { name: file.name }), 'error');
  return url ? { path: file.name, url } : null;
}

/**
 * The logo chosen (`path` of this computer, its preview `url`) saved as the project's, or removed (null). On a server,
 * and in the browser's page (BC-3), the image is sent as bytes, never its path, which is this computer's (ESC-538).
 */
export function saveLogo(id: string, path: string | null, url?: string | null) {
  if (path && url && coreElsewhere()) return api.setProjectLogoBytes(id, baseName(path), bytesOfDataUrl(url));
  return api.setProjectLogo(id, path);
}

/** For the tests: nothing known. */
export function forgetLogos() {
  asked.clear();
  for (const k of Object.keys(urls)) delete urls[k];
}

/**
 * The phone's app served as a PWA by `escouade-server --browser` at `/m/` (ESC-5, docs/REMOTE.md « L'app du téléphone en
 * PWA »): known by its build (`vite build --mode pwa`, which writes `dist-web/m/`), never by the absence of Capacitor.
 * The app of the stores and the e2e of its page are never in this mode.
 */
export const pwa: boolean = import.meta.env.ESCOUADE_PWA === true;

/** The phone is an iPhone or an iPad (iPadOS says it is a Mac, with a touch screen). */
export function isIos(
  ua: string = typeof navigator === 'undefined' ? '' : navigator.userAgent,
  touch: number = typeof navigator === 'undefined' ? 0 : navigator.maxTouchPoints,
): boolean {
  return /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && touch > 1);
}

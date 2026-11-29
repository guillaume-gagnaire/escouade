/**
 * Proposing to install the PWA (ESC-5): « Installer l'app » where the browser offers it (Android's Chrome and its kin:
 * `beforeinstallprompt`, kept for the button); on iOS, which has no such event, a short note (« Partager › Sur l'écran
 * d'accueil »). Neither once the app runs installed (`display-mode: standalone`).
 */

import { isIos } from './mode';

/** What the browser gives to install (`BeforeInstallPromptEvent`, not in TypeScript's DOM). */
export interface InstallPrompt extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

export const install = $state<{ canPrompt: boolean; installed: boolean; ios: boolean }>({
  canPrompt: false,
  installed: false,
  ios: false,
});

let deferred: InstallPrompt | null = null;

type Win = Pick<Window, 'addEventListener' | 'matchMedia'> & { navigator: Navigator & { standalone?: boolean } };

/** Listens for the browser's offer and the installation; says whether the app already runs installed. */
export function watchInstall(win: Win = window as Win): void {
  install.installed = win.matchMedia?.('(display-mode: standalone)').matches === true || win.navigator.standalone === true;
  install.ios = isIos(win.navigator.userAgent, win.navigator.maxTouchPoints);
  win.addEventListener('beforeinstallprompt', (e: Event) => {
    e.preventDefault();
    deferred = e as InstallPrompt;
    install.canPrompt = !install.installed;
  });
  win.addEventListener('appinstalled', () => {
    deferred = null;
    install.canPrompt = false;
    install.installed = true;
  });
}

/** « Installer l'app »: the browser's own sheet; what the user chose. */
export async function promptInstall(): Promise<'accepted' | 'dismissed' | 'none'> {
  const offer = deferred;
  if (!offer) return 'none';
  deferred = null;
  install.canPrompt = false;
  await offer.prompt();
  const { outcome } = await offer.userChoice;
  if (outcome === 'accepted') install.installed = true;
  return outcome;
}

/** What the screens show: the button, the note of iOS, or nothing. */
export function installOffer(s: typeof install = install): 'button' | 'ios' | null {
  if (s.installed) return null;
  if (s.canPrompt) return 'button';
  return s.ios ? 'ios' : null;
}

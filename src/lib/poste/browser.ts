// The poste of the page escouade-server serves (BC-2, ESC-711): a browser keeps its own window, and what the desktop
// does by Tauri that this page does not do yet (picking a file of this machine, opening a link elsewhere: BC-3 and
// BC-4) is refused and said, never a `null` that would look like a success.

import { t } from '../i18n';
import { PosteRefusal, type Poste } from './index';

const refuse = (what: 'dialog' | 'opener' | 'window' | 'events'): PosteRefusal => new PosteRefusal(what, t(`browser.refused.${what}`));

export const browserPoste: Poste = {
  kind: 'browser',
  hasWindow: false,
  pick: () => Promise.reject(refuse('dialog')),
  openUrl: () => Promise.reject(refuse('opener')),
  window: () => {
    throw refuse('window');
  },
  listen: () => Promise.reject(refuse('events')),
};

/** A command of the desktop (`desk`: its servers, its voice, its windows…), refused here: a browser has no desktop. */
export function refuseDesk<T>(cmd: string): Promise<T> {
  return Promise.reject(new PosteRefusal('desk', t('browser.refused.desk', { command: cmd })));
}

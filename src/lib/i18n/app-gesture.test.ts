// EX-6 (ESC-876): each message that said to run `escouade-server` (pair, devices revoke) on the server now says the
// gesture of the app, in French and in English: a code is made in a space already paired with that server, Réglages ›
// Appareils › « Créer un code », and a device is removed there, « Retirer ». One test per message and language.

import { describe, expect, it } from 'vitest';
import { tIn, type Key } from '.';

const CREATE = { fr: 'Réglages › Appareils › « Créer un code »', en: 'Settings › Devices › “Create a code”' };
const REMOVE = { fr: 'Réglages › Appareils › « Retirer »', en: 'Settings › Devices › “Remove”' };
const PAIRED = { fr: 'déjà appairé à ce serveur', en: 'already paired with this server' };

const messages: [Key, Record<string, string>, typeof CREATE][] = [
  ['browser.pair.lead', {}, CREATE],
  ['browser.pair.reason.none', {}, CREATE],
  ['browser.pair.reason.expired', {}, CREATE],
  ['browser.forget.notRevoked', {}, REMOVE],
  ['mobile.pwa.pairLead', {}, CREATE],
  ['servers.problem.revoked.hint', {}, CREATE],
  ['servers.settings.removedNotRevoked', { name: 'Travail' }, REMOVE],
];

describe('the messages that gave a command of escouade-server give the gesture of the app', () => {
  for (const [key, params, gesture] of messages) {
    for (const lang of ['fr', 'en'] as const) {
      it(`${key} (${lang})`, () => {
        const text = (tIn as (l: string, k: Key, p?: Record<string, string>) => string)(lang, key, params);
        expect(text).toContain(gesture[lang]);
        expect(text).not.toMatch(/escouade-server|ssh /i);
        if (gesture === CREATE) expect(text).toContain(PAIRED[lang]);
      });
    }
  }

  for (const lang of ['fr', 'en'] as const) {
    it(`mobile.welcome.step1Text says where to pair a phone, never a command (${lang})`, () => {
      const text = (tIn as (l: string, k: Key) => string)(lang, 'mobile.welcome.step1Text');
      expect(text).toContain(lang === 'fr' ? 'Réglages › Téléphone' : 'Settings › Phone');
      expect(text).not.toMatch(/escouade-server/);
    });
  }
});

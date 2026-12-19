import { describe, expect, it } from 'vitest';
import { en } from './en';
import { fr } from './fr';

// ESC-976 : l'écran de prise n'a lu que /.well-known/escouade, qui ne dit pas sur quoi tourne le serveur.
// L'aide du code de prise ne suppose donc pas Coolify : elle le donne en exemple, avec Docker et systemd.
describe('aide du code de prise', () => {
  for (const [lang, catalog] of [
    ['fr', fr],
    ['en', en],
  ] as const) {
    const text = catalog.servers.add.claim.codeText;
    it(`${lang} : dit d’ouvrir le journal là où il tourne, avec Coolify, Docker et systemd en exemples`, () => {
      expect(text).toMatch(lang === 'fr' ? /là où il tourne/ : /where it runs/);
      expect(text).toContain('docker logs');
      expect(text).toContain('journalctl -u');
      // Coolify n'apparaît que dans la parenthèse des exemples.
      const outside = text.replace(/\([^)]*\)/g, '');
      expect(outside).not.toMatch(/Coolify/);
      expect(text).toMatch(/\([^)]*Coolify[^)]*\)/);
    });
  }
});

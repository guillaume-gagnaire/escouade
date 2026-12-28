// @vitest-environment node
import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { WITHDRAWN, withdrawn } from './piper-voices.mjs';

const ROOT = path.resolve(__dirname, '..');

describe('the voices withdrawn', () => {
  it('are told by their name, their repository or their dataset’s', () => {
    expect(withdrawn({ slug: 'itsrealfortune-french-fr-high', name: 'ItsRealFortune', repo: 'someone/piper' })).toBe(true);
    expect(withdrawn({ slug: 'a-voice', name: 'A voice', repo: 'someone/piper-fortune-v6' })).toBe(true);
    expect(
      withdrawn({ slug: 'a-voice', name: 'A voice', repo: 'someone/piper', dataset: { repo: 'someone/fortune-eleven-v4-piper' } }),
    ).toBe(true);
    expect(withdrawn({ slug: 'fuze-french-fr-multi-high', name: 'Fuze', repo: 'someone/piper' })).toBe(true);
    expect(withdrawn({ slug: 'siwis-french-fr-medium', name: 'Siwis', repo: 'rhasspy/piper-voices', dataset: null })).toBe(false);
  });

  it('are in no list of the repository', () => {
    for (const file of [
      'scripts/piper-voices/snapshot.json',
      'crates/escouade-voice-local/src/speech/testdata/catalog-excerpt.json',
      'crates/escouade-voice-local/src/speech/voices.json',
    ]) {
      expect(fs.readFileSync(path.join(ROOT, file), 'utf8'), file).not.toMatch(WITHDRAWN);
    }
  });
});

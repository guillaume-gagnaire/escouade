// The poste of the tests (BC-2, ESC-711): what the interface asked of it is noted, what it answers is given by the test.

import type { PickOptions, Poste, PosteWindow, SaveOptions } from './index';

export interface TestPoste extends Poste {
  /** What was asked, in order: `pick`, `pickSave`, `openUrl`, `window.<name>`, `listen`. */
  readonly asked: { what: string; arg?: unknown }[];
  /** The paths `pick` answers, one per call (null: none picked). */
  picks: (string | null)[];
  /** The paths `pickSave` answers, one per call (null: none picked). */
  saves: (string | null)[];
  /** Sends `payload` to the listeners of `name`. */
  emit(name: string, payload: unknown): void;
}

export function testPoste(options: { hasWindow?: boolean; picks?: (string | null)[]; saves?: (string | null)[] } = {}): TestPoste {
  const asked: { what: string; arg?: unknown }[] = [];
  const listeners = new Map<string, ((payload: unknown) => void)[]>();
  const note =
    (what: string) =>
    async (arg?: unknown): Promise<void> => {
      asked.push({ what: `window.${what}`, arg });
    };
  const win: PosteWindow = {
    isMaximized: async () => (asked.push({ what: 'window.isMaximized' }), false),
    onResized: async () => () => {},
    minimize: note('minimize'),
    toggleMaximize: note('toggleMaximize'),
    close: note('close'),
    hide: note('hide'),
    setTheme: note('setTheme'),
    innerSize: async () => ({ width: 1280, height: 800 }),
    setZoom: note('setZoom'),
  };
  const self: TestPoste = {
    kind: 'test',
    hasWindow: options.hasWindow ?? true,
    asked,
    picks: options.picks ?? [],
    saves: options.saves ?? [],
    async pick(o: PickOptions) {
      asked.push({ what: 'pick', arg: o });
      return self.picks.length ? (self.picks.shift() ?? null) : null;
    },
    async pickSave(o: SaveOptions) {
      asked.push({ what: 'pickSave', arg: o });
      return self.saves.length ? (self.saves.shift() ?? null) : null;
    },
    async openUrl(url: string) {
      asked.push({ what: 'openUrl', arg: url });
    },
    window: () => win,
    async listen<T>(name: string, f: (payload: T) => void) {
      asked.push({ what: 'listen', arg: name });
      const all = listeners.get(name) ?? [];
      const g = f as (payload: unknown) => void;
      all.push(g);
      listeners.set(name, all);
      return () =>
        listeners.set(
          name,
          (listeners.get(name) ?? []).filter((h) => h !== g),
        );
    },
    emit(name, payload) {
      for (const f of listeners.get(name) ?? []) f(payload);
    },
  };
  return self;
}

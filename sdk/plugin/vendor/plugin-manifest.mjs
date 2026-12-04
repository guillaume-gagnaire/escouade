// The checks of a plugin's manifest, escouade-plugin.json (docs/PLUGINS-DESIGN.md §3.1, ESC-173), as a library without
// dependencies: what the store runs on a submitted plugin (STORE-3, docs/STORE.md §3.3), reading it, never running it.
// The same rules as the app's reader (crates/escouade-plugin-cli/src/manifest.rs): both go through the cases of
// tests/fixtures/plugins/manifests.json. The schema for the editors' completion is plugin-1.json, beside this file.
//
//   import { validate, message } from '../schemas/plugin-manifest.mjs';
//   const { ok, errors, ignored } = validate(JSON.parse(text));
//   for (const e of errors) console.log(message(e, 'fr'));
//
// Its `icon` is a file of the plugin's folder: given `options.file` (a path of the folder → its bytes, or null), the
// library reads its header (a PNG, square, 256 px a side at least, 1 MB at most); without it, only the field.

import { isPublicSuffix } from './public-suffixes.mjs';

/** The major version of the plugins' protocol Escouade serves (`escouade.api`). */
export const API = 1;
/** The ids of Escouade's own plugins, which only the app gives. */
export const RESERVED_PREFIX = 'dev.escouade.';
/** The folder of the app's programs, in the `run` of a plugin of Escouade's own. */
export const ESCOUADE_DIR = '{escouade}';
/** The side an icon has at least, in pixels (512 advised). */
export const ICON_MIN = 256;
/** The weight an icon has at most, in bytes. */
export const ICON_BYTES = 1024 * 1024;

const SETTING_TYPES = ['string', 'number', 'boolean', 'select', 'profile'];
/** The values a field of a profile takes as its `type` (a secret field has none: `secret: true`). */
const FIELD_TYPES = ['string', 'number', 'boolean', 'select'];
/** Where a setting or a secret holds (`scope`): for every project (`app`, the default) or for each one (`project`). */
export const SCOPES = ['app', 'project'];
/** How many lines a field on several lines shows (`lines`): 6 without it. */
export const LINES = [3, 20];
/** How many programs a plugin may run at once (`limits.processes`): 4 without it, 16 at most. */
export const PROCESSES = [1, 16];
/** The programs at once a plugin has without asking: beyond, `limits.reason` is needed and the install says it. */
export const PROCESSES_UNASKED = 4;
/** The words of `permissions.commands` that stand for one argument of a closed form: each a whole word, never the first. */
export const JOKERS = ['{int}', '{port}', '{name}', '{pid}', '{path:temp}', '{path:plugin}'];
const POINTS_WITH_ID = ['accounts', 'ticketSources', 'forges', 'harnesses', 'workflowReaders', 'launchEnvironments'];
const OPEN_POINTS = ['themes', 'webhooks', 'commands', 'menus', 'statusBar', 'badges', 'projectTemplates'];
/**
 * The points the manifest reserves: read for their shape, served by nothing, so said as « reserved, no effect in this
 * version »: a warning, never a refusal, for a published manifest to hold (ESC-524).
 */
export const RESERVED_POINTS = ['menus', 'statusBar', 'badges', 'projectTemplates', 'escouadeYml'];

/**
 * The fields this library knows, object by object (`''` the manifest itself): any other is ignored, and said so. They
 * are the properties of plugin-1.json, the schema the app's reader publishes (crates/escouade-plugin-cli/src/manifest.rs):
 * schemas/plugin-manifest.test.ts fails when the two differ (issue #43).
 */
export const FIELDS = {
  '': [
    '$schema',
    'id',
    'name',
    'version',
    'description',
    'author',
    'license',
    'repository',
    'escouade',
    'run',
    'activation',
    'permissions',
    'limits',
    'contributes',
    'store',
    'icon',
  ],
  author: ['name', 'url', 'email'],
  escouade: ['api', 'min', 'max'],
  run: ['command', 'js', 'wasm', 'args', 'windows', 'macos', 'linux'],
  permissions: ['events', 'network', 'secrets', 'commands', 'env', 'files', 'decide'],
  limits: ['fetchSeconds', 'fetchBytes', 'fileBytes', 'memoryBytes', 'turnSeconds', 'processes', 'reason'],
  contributes: ['settings', 'secrets', 'groups', 'profiles', 'escouadeYml', ...POINTS_WITH_ID, ...OPEN_POINTS],
  store: ['categories', 'keywords', 'screenshots', 'docs'],
};

const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
const join = (path, key) => (path ? `${path}.${key}` : key);
const lowerWord = (w) => /^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/.test(w);
const isId = (s) => s.length <= 100 && s.split('.').length >= 2 && s.split('.').every(lowerWord);
const isSemver = (s) => /^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$/.test(s);
const isAppVersion = (s) => /^[0-9]+(\.[0-9]+){0,2}$/.test(s);
const isKey = (s) => /^[A-Za-z][A-Za-z0-9_.-]*$/.test(s);
const isUrl = (s) => /^https?:\/\/./.test(s);
const isInnerPath = (s) => s !== '' && !/^[/\\]/.test(s) && !/^[A-Za-z]:/.test(s) && !s.split(/[/\\]/).includes('..');

const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** An icon's path as the folder's files are named: `/` between its parts, without `./` in front. */
export const iconPath = (s) => s.replace(/\\/g, '/').replace(/^(\.\/)+/, '');

/**
 * What is wrong with an icon's bytes, from its header alone (nothing decodes it): `png`, `heavy`, `square`, `small`.
 * @param {Uint8Array} b
 * @returns {string[]}
 */
export function iconProblems(b) {
  const isPng = b.length >= 24 && PNG.every((x, i) => b[i] === x) && String.fromCharCode(...b.subarray(12, 16)) === 'IHDR';
  if (!isPng) return ['png'];
  const out = [];
  if (b.length > ICON_BYTES) out.push('heavy');
  const at = (i) => b[i] * 2 ** 24 + b[i + 1] * 2 ** 16 + b[i + 2] * 2 ** 8 + b[i + 3];
  const [width, height] = [at(16), at(20)];
  if (width !== height) out.push('square');
  if (Math.min(width, height) < ICON_MIN) out.push('small');
  return out;
}

/** A version of Escouade as numbers, `2` as much as `2.1.0`. */
const numbers = (s) => s.split('.').map(Number);
const compare = (a, b) => {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const d = (a[i] ?? 0) - (b[i] ?? 0);
    if (d) return Math.sign(d);
  }
  return 0;
};
/** Whether `v` is past `max`, compared on `max`'s own numbers (`2.4` takes every 2.4.x). */
const beyond = (v, max) => compare(numbers(v).slice(0, max.split('.').length), numbers(max)) > 0;

/**
 * Checks a manifest's value, field by field. `options.builtin`: a plugin the app itself gives, which may take the ids
 * and the programs of Escouade's own (never true for a submitted plugin). `options.firstParty`: a plugin of Escouade's own
 * hand that is not given by the app (`plugins/<id>/` of its repository, ESC-314), which may take the ids `dev.escouade.*`
 * and nothing else of the app's; the store grants it to its repository alone, the app to a version signed by the store
 * and to a folder in development. `options.file`: the bytes of a file of the
 * plugin's folder by its path (null when it is none), to read the icon's; without it, its file is not looked at.
 * @returns {{ ok: boolean, errors: { path: string, code: string, expected?: string }[], ignored: string[], reserved: string[] }}
 */
/**
 * The host of an address written whole (`https://hooks.slack.com/x` gives `hooks.slack.com`, in lower case): its user and
 * its port left out. Null for no http(s) address, or a host made by a template (`{{secrets.webhook}}`), checked once made.
 */
export function writtenHost(url) {
  const t = String(url).trim();
  const rest = t.startsWith('https://') ? t.slice(8) : t.startsWith('http://') ? t.slice(7) : null;
  if (rest === null) return null;
  const authority = rest.split(/[/?#]/)[0];
  if (authority.includes('{{') || authority.includes('}}')) return null;
  const at = authority.split('@').pop();
  const host = at.startsWith('[') ? at.slice(1).split(']')[0] : at.split(':')[0];
  return host ? host.replace(/\.+$/, '').toLowerCase() : null;
}

/** The folders a plugin may name (docs/PLUGINS-DESIGN.md §8.4.6): a closed list the host resolves. */
export const FILE_ROOTS = ['plugin', 'agent', 'agentRepo', 'agentHome', 'temp'];
export const FILE_ACCESS = ['read', 'write'];

/**
 * The words of a command as the app splits them (Rust's `split_whitespace`, the Unicode White_Space of `char`): not
 * JavaScript's `\s`, which takes U+FEFF and leaves U+0085.
 */
const SPACE = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/;
const wordsOf = (command) => command.split(SPACE).filter(Boolean);

/** Whether a word of a command is one of the jokers (`JOKERS`), whole. */
export const isJoker = (word) => JOKERS.includes(word);

/** Whether a line of `permissions.commands` holds a joker. */
export const hasJoker = (command) => wordsOf(command).some(isJoker);

/**
 * Whether a line of `permissions.commands` holds (docs/PLUGINS-CONTRACT-STUDY.md §5.3): a program's name first, never a
 * path nor a joker; a later word is a joker whole, or a literal word without a brace; a `*` only as its last word.
 */
export function commandHolds(command) {
  const words = wordsOf(command);
  if (!words.length) return false;
  const first = words[0];
  return (
    !/[/\\:*~{}]/.test(first) &&
    !first.startsWith('.') &&
    !words.slice(1, -1).includes('*') &&
    words.slice(1).every((w) => isJoker(w) || !/[{}]/.test(w))
  );
}

/**
 * What breaks a line of `permissions.commands` that does not hold, for its message (ESC-531): `program:<word>`, `star`,
 * `path:<word>` (a path no joker names), `glued:<word>` (a joker inside a word), `brace:<word>`; empty when it holds.
 * As `command_fault` of the core.
 */
export function commandFault(command) {
  const words = wordsOf(command);
  if (!words.length) return 'program:';
  const first = words[0];
  if (/[/\\:*~{}]/.test(first) || first.startsWith('.')) return `program:${first}`;
  if (words.slice(1, -1).includes('*')) return 'star';
  const w = words.slice(1).find((w) => !isJoker(w) && /[{}]/.test(w));
  if (w === undefined) return '';
  if (JOKERS.some((j) => w.includes(j))) return `glued:${w}`;
  if (w.startsWith('{path:')) return `path:${w}`;
  return `brace:${w}`;
}

/** `.ovpn`, `.tar.gz`: an extension of a file that `import` filters on. */
const isExtension = (s) => s.length <= 32 && /^(\.[A-Za-z0-9]+)+$/.test(s);

/** A name of variable: a letter or `_`, then letters, digits and `_`. */
export const isVarName = (name) => typeof name === 'string' && /^[A-Za-z_][A-Za-z0-9_]*$/.test(name);

const ENV_EXACT = [
  'JAVA_TOOL_OPTIONS',
  '_JAVA_OPTIONS',
  'JDK_JAVA_OPTIONS',
  'HOME',
  'USERPROFILE',
  'APPDATA',
  'LOCALAPPDATA',
  'PATH',
  'PATHEXT',
  'COMSPEC',
  'SHELL',
  'BASH_ENV',
  'ENV',
  'ZDOTDIR',
  'IFS',
  'PROMPT_COMMAND',
  'EDITOR',
  'VISUAL',
  'PAGER',
  'BROWSER',
  'CURL_CA_BUNDLE',
  'REQUESTS_CA_BUNDLE',
  'CODEX_CA_CERTIFICATE',
];
const ENV_PREFIXES = ['ESCOUADE_', 'LD_', 'DYLD_', 'PYTHON', 'RUBY', 'PERL', 'NODE_', 'NPM_CONFIG_', 'SSL_', 'XDG_'];

/**
 * Whether Escouade refuses the variable `name` to a plugin, even declared (ESC-424): no name; for anyone's plugin
 * (`firstParty` false), Escouade's own and the families by which a program loads other code, another configuration,
 * certificate or proxy, or finds its programs and its home elsewhere. The app's own `env_refused`.
 */
export function envRefused(name, firstParty = false) {
  if (!isVarName(name)) return true;
  if (firstParty) return false;
  const u = name.toUpperCase();
  if (u.startsWith('GIT_')) return !u.startsWith('GIT_AUTHOR_') && !u.startsWith('GIT_COMMITTER_');
  return ENV_PREFIXES.some((p) => u.startsWith(p)) || u.endsWith('_PROXY') || ENV_EXACT.includes(u);
}

const INTERPRETERS = [
  'sh',
  'bash',
  'zsh',
  'dash',
  'ksh',
  'csh',
  'tcsh',
  'fish',
  'ash',
  'busybox',
  'cmd',
  'powershell',
  'pwsh',
  'node',
  'nodejs',
  'deno',
  'bun',
  'ruby',
  'perl',
  'php',
  'lua',
  'osascript',
  'wscript',
  'cscript',
  'mshta',
  'rundll32',
  'env',
  'wsl',
];
const INTERPRETER_FAMILIES = ['python', 'pypy', 'perl', 'ruby', 'pwsh', 'powershell'];

/** Whether a harness of anyone's would run a shell or an interpreter (ESC-424): the app's own `interpreter`. */
export function interpreter(program) {
  const p = String(program)
    .toLowerCase()
    .replace(/\.(exe|com)$/, '');
  return INTERPRETERS.includes(p) || INTERPRETER_FAMILIES.some((f) => p.startsWith(f) && /^[0-9.-]*$/.test(p.slice(f.length)));
}

/**
 * Whether a word of `permissions.network` is a host too wide to declare (audit SEC-09, ESC-596): a name without a dot
 * (`com`, `intranet`, `localhost`), or a public suffix of the ICANN section of the public suffix list (`co.uk`), alone
 * or behind `*.`. A suffix of its private section (`*.blob.core.windows.net`) is one company's: it holds.
 * `{account}` and `local:shared` are no hosts.
 */
export function networkWordRefused(word) {
  const w = String(word).trim();
  if (w === '{account}' || w === 'local:shared') return false;
  let d = w.replace(/\.+$/, '').toLowerCase();
  if (d.startsWith('*.')) d = d.slice(2);
  if (!d) return false;
  return !d.includes('.') || isPublicSuffix(d);
}

/**
 * Whether `permissions.network` covers `host`, without regard to case: a host written alone covers itself; `*.exemple.dev`
 * covers its subdomains at any depth, not `exemple.dev` itself (as a TLS certificate's); nothing else covers anything.
 */
export function hostCovered(host, network) {
  const h = String(host).replace(/\.+$/, '').toLowerCase();
  if (!h) return false;
  return network.some((w) => {
    const p = String(w).trim().replace(/\.+$/, '').toLowerCase();
    if (p.startsWith('*.')) return p.length > 2 && h.endsWith(`.${p.slice(2)}`);
    return p !== '' && !p.includes('*') && h === p;
  });
}

export function validate(manifest, options = {}) {
  const builtin = !!options.builtin;
  const firstParty = builtin || !!options.firstParty;
  const errors = [];
  const ignored = [];
  const reserved = [];
  const problem = (path, code, expected) => errors.push(expected ? { path, code, expected } : { path, code });
  const ignoreOthers = (o, path, known) => {
    for (const k of Object.keys(o)) if (!known.includes(k)) ignored.push(join(path, k));
  };
  const object = (v, path) => (isObject(v) ? v : (problem(path, 'type', 'object'), null));
  const string = (v, path) => (typeof v === 'string' ? v : (problem(path, 'type', 'string'), null));
  const filled = (v, path) => {
    const s = string(v, path);
    if (s === '') problem(path, 'empty');
    return s || null;
  };
  const words = (v, path) => {
    if (!Array.isArray(v)) return problem(path, 'type', 'array');
    v.forEach((item, i) => filled(item, `${path}[${i}]`));
  };
  const text = (v, path) => {
    if (typeof v === 'string') return v === '' ? problem(path, 'empty') : undefined;
    if (!isObject(v)) return problem(path, 'type', 'text');
    const before = errors.length;
    for (const [lang, t] of Object.entries(v)) if (typeof t !== 'string') problem(join(path, lang), 'type', 'string');
    const some = ['en', 'fr'].some((l) => typeof v[l] === 'string' && v[l] !== '');
    if (!some && errors.length === before) problem(path, 'empty');
  };
  const url = (v, path) => {
    const s = string(v, path);
    if (s !== null && !isUrl(s)) problem(path, 'url');
  };
  const innerPath = (v, path) => {
    const s = string(v, path);
    if (s !== null && !isInnerPath(s)) problem(path, 'path');
  };
  const program = (v, path) => {
    const s = string(v, path);
    if (s === null) return;
    if (s.startsWith(ESCOUADE_DIR)) return builtin ? undefined : problem(path, 'reserved');
    if (!isInnerPath(s)) problem(path, 'path');
  };
  const files = (v) => {
    const path = 'permissions.files';
    if (!Array.isArray(v)) return problem(path, 'type', 'array');
    const seen = new Set();
    v.forEach((item, i) => {
      const at = `${path}[${i}]`;
      const o = object(item, at);
      if (!o) return;
      ignoreOthers(o, at, ['root', 'access']);
      const pick = (key, among) => {
        const p = join(at, key);
        if (!(key in o)) return problem(p, 'required');
        const s = string(o[key], p);
        if (s === null) return undefined;
        if (!among.includes(s)) return problem(p, 'enum', among.join(', '));
        return s;
      };
      const root = pick('root', FILE_ROOTS);
      const access = pick('access', FILE_ACCESS);
      if (!root || !access) return;
      if (root === 'plugin' && access === 'write') problem(join(at, 'access'), 'readOnly');
      else if (seen.has(root)) problem(join(at, 'root'), 'duplicate');
      else seen.add(root);
    });
  };
  const required = (o, key, path, then) => (key in o ? then(o[key], path) : problem(path, 'required'));
  /** A whole number of `[lo, hi]`, else `bounds`. */
  const bounded = (v, path, [lo, hi]) => {
    if (Number.isSafeInteger(v) && v >= lo && v <= hi) return v;
    problem(path, 'bounds', `${lo}..${hi}`);
    return null;
  };
  /** A boolean field of `it`, when it has it. */
  const flag = (it, at, key) => {
    if (!(key in it)) return undefined;
    if (typeof it[key] !== 'boolean') return (problem(join(at, key), 'type', 'boolean'), undefined);
    return it[key];
  };
  /**
   * What a field says of itself beyond its key and title (ESC-525): `description`, `multiline` and `lines`
   * (`textLike`: a `string` or a secret), `import`, and `repo` (`neverRepo`: a secret, a profile, a value imported).
   */
  const fieldExtras = (at, it, textLike, neverRepo) => {
    if ('description' in it) text(it.description, join(at, 'description'));
    const multiline = flag(it, at, 'multiline');
    if (multiline === true && !textLike) problem(join(at, 'multiline'), 'misplaced');
    if ('lines' in it) {
      if (multiline === true) bounded(it.lines, join(at, 'lines'), LINES);
      else problem(join(at, 'lines'), 'misplaced');
    }
    if ('import' in it) {
      const p = join(at, 'import');
      if (!textLike) problem(p, 'misplaced');
      else if (!Array.isArray(it.import)) problem(p, 'type', 'array');
      else
        it.import.forEach((e, i) => {
          const pe = `${p}[${i}]`;
          const x = filled(e, pe);
          if (x !== null && !isExtension(x)) problem(pe, 'extension');
        });
    }
    if (flag(it, at, 'repo') === true && (neverRepo || 'import' in it)) problem(join(at, 'repo'), 'repo');
  };
  /** `scope`: one of `SCOPES`. */
  const scope = (at, it) => {
    if (!('scope' in it)) return;
    const p = join(at, 'scope');
    const x = string(it.scope, p);
    if (x !== null && !SCOPES.includes(x)) problem(p, 'enum', SCOPES.join(', '));
  };
  /** `type` of `it`, required, one of `among`. */
  const typed = (at, it, among) => {
    const p = join(at, 'type');
    if (!('type' in it)) return (problem(p, 'required'), null);
    const x = string(it.type, p);
    if (x === null) return null;
    if (!among.includes(x)) return (problem(p, 'enum', among.join(', ')), null);
    return x;
  };
  /** The kinds of `contributes.profiles` that hold, and whether each has a secret field. */
  let kinds = [];

  const o = object(manifest, '');
  if (!o) return { ok: false, errors, ignored, reserved };
  ignoreOthers(o, '', FIELDS['']);
  if ('$schema' in o) string(o.$schema, '$schema');
  required(o, 'id', 'id', (v, p) => {
    const s = string(v, p);
    if (s === null) return;
    if (!isId(s)) problem(p, 'id');
    else if (s.startsWith(RESERVED_PREFIX) && !firstParty) problem(p, 'reserved');
  });
  required(o, 'name', 'name', text);
  required(o, 'version', 'version', (v, p) => {
    const s = string(v, p);
    if (s !== null && !isSemver(s)) problem(p, 'version');
  });
  if ('description' in o) text(o.description, 'description');
  if ('author' in o) {
    const a = object(o.author, 'author');
    if (a) {
      ignoreOthers(a, 'author', FIELDS.author);
      if ('url' in a) url(a.url, 'author.url');
      if ('email' in a) filled(a.email, 'author.email');
      required(a, 'name', 'author.name', filled);
    }
  }
  if ('license' in o) filled(o.license, 'license');
  if ('repository' in o) url(o.repository, 'repository');
  required(o, 'escouade', 'escouade', (v) => {
    const e = object(v, 'escouade');
    if (!e) return;
    ignoreOthers(e, 'escouade', FIELDS.escouade);
    required(e, 'api', 'escouade.api', (a, p) => {
      const s = string(a, p);
      if (s !== null && !/^[1-9][0-9]*$/.test(s)) problem(p, 'api');
    });
    const version = (key) => {
      const p = `escouade.${key}`;
      const s = string(e[key], p);
      if (s === null) return null;
      if (!isAppVersion(s)) return (problem(p, 'version'), null);
      return s;
    };
    if (!('min' in e)) problem('escouade.min', 'required');
    const min = 'min' in e ? version('min') : null;
    const max = 'max' in e ? version('max') : null;
    if (min && max && beyond(min, max)) problem('escouade.max', 'range');
  });
  if ('run' in o) {
    const r = object(o.run, 'run');
    if (r) {
      ignoreOthers(r, 'run', FIELDS.run);
      // A JS/TS bundle of the folder (ESC-320) or the Rust of a module (ESC-331), run by Escouade in WASM: one of the three.
      const inWasm = (key, cargo) => {
        const at = `run.${key}`;
        const s = string(r[key], at);
        if (s === null) return;
        if (!isInnerPath(s)) problem(at, 'path');
        else if (cargo && iconPath(s).split('/').pop() !== 'Cargo.toml') problem(at, 'cargo');
        else if (options.file && !options.file(iconPath(s))) problem(at, 'file');
      };
      if ('wasm' in r && ('js' in r || 'command' in r)) problem('run.wasm', 'exclusive');
      else if ('js' in r && 'command' in r) problem('run.js', 'exclusive');
      else if ('js' in r) inWasm('js', false);
      else if ('wasm' in r) inWasm('wasm', true);
      else required(r, 'command', 'run.command', program);
      if ('args' in r) words(r.args, 'run.args');
      for (const sys of ['windows', 'macos', 'linux']) if (sys in r) program(r[sys], `run.${sys}`);
    }
  }
  if ('activation' in o) words(o.activation, 'activation');
  let network = [];
  if ('permissions' in o) {
    const p = object(o.permissions, 'permissions');
    if (p) {
      ignoreOthers(p, 'permissions', FIELDS.permissions);
      for (const key of ['events', 'network', 'secrets', 'commands', 'env']) if (key in p) words(p[key], `permissions.${key}`);
      if (Array.isArray(p.env))
        p.env.forEach((v, i) => {
          if (typeof v === 'string' && v && envRefused(v, firstParty)) problem(`permissions.env[${i}]`, 'variable');
        });
      if (Array.isArray(p.commands))
        p.commands.forEach((c, i) => {
          if (typeof c === 'string' && c.trim() && !commandHolds(c)) problem(`permissions.commands[${i}]`, 'command', commandFault(c));
        });
      if ('files' in p) files(p.files);
      if (Array.isArray(p.network)) {
        network = p.network.filter((w) => typeof w === 'string');
        p.network.forEach((w, i) => {
          if (typeof w === 'string' && networkWordRefused(w)) problem(`permissions.network[${i}]`, 'host');
        });
      }
      if ('decide' in p && typeof p.decide !== 'boolean') problem('permissions.decide', 'type', 'boolean');
    }
  }
  if ('limits' in o) {
    const l = object(o.limits, 'limits');
    if (l) {
      ignoreOthers(l, 'limits', FIELDS.limits);
      for (const key of FIELDS.limits.filter((k) => k !== 'processes' && k !== 'reason'))
        if (key in l && !(Number.isSafeInteger(l[key]) && l[key] > 0)) problem(`limits.${key}`, 'type', 'positive integer');
      // The programs at once: 16 at most, and why beyond the 4 it has without asking.
      const processes = 'processes' in l ? bounded(l.processes, 'limits.processes', PROCESSES) : null;
      if ('reason' in l) text(l.reason, 'limits.reason');
      if (processes !== null && processes > PROCESSES_UNASKED && !('reason' in l)) problem('limits.reason', 'required');
    }
  }
  if ('contributes' in o) {
    const c = object(o.contributes, 'contributes');
    if (c) {
      ignoreOthers(c, 'contributes', FIELDS.contributes);
      const items = (v, path) => {
        if (!Array.isArray(v)) return (problem(path, 'type', 'array'), []);
        return v.map((item, i) => [`${path}[${i}]`, object(item, `${path}[${i}]`)]).filter(([, it]) => it);
      };
      const keys = (list, field) => {
        const seen = [];
        const good = [];
        for (const [at, it] of list) {
          const p = join(at, field);
          if (!(field in it)) {
            problem(p, 'required');
            continue;
          }
          const k = string(it[field], p);
          if (k === null) continue;
          if (seen.includes(k)) problem(p, 'duplicate');
          seen.push(k);
          if (isKey(k)) good.push(k);
          else problem(p, 'key');
        }
        return good;
      };
      const titled = (list, field, needed) => {
        for (const [at, it] of list) {
          const p = join(at, field);
          if (field in it) text(it[field], p);
          else if (needed) problem(p, 'required');
        }
      };
      // The kinds of profile first (§2.2): a setting of type `profile` names one.
      if ('profiles' in c) {
        const list = items(c.profiles, 'contributes.profiles');
        const ids = keys(list, 'id');
        titled(list, 'title', true);
        for (const [at, it] of list) {
          const p = join(at, 'fields');
          let fields = [];
          if (!('fields' in it)) problem(p, 'required');
          else if (Array.isArray(it.fields) && !it.fields.length) problem(p, 'empty');
          else fields = items(it.fields, p);
          keys(fields, 'key');
          titled(fields, 'title', true);
          let secret = false;
          // The keys a profile can be named by: a `string` field, neither secret nor on several lines.
          const names = [];
          for (const [fat, field] of fields) {
            const isSecret = flag(field, fat, 'secret') === true;
            if ('scope' in field) problem(join(fat, 'scope'), 'misplaced');
            let kind = null;
            if (isSecret) {
              secret = true;
              if ('type' in field) problem(join(fat, 'type'), 'misplaced');
            } else kind = typed(fat, field, FIELD_TYPES);
            if ('of' in field) problem(join(fat, 'of'), 'misplaced');
            fieldExtras(fat, field, isSecret || kind === 'string', true);
            if (kind === 'string' && field.multiline !== true && typeof field.key === 'string') names.push(field.key);
          }
          const pn = join(at, 'nameField');
          if (!('nameField' in it)) problem(pn, 'required');
          else {
            const n = string(it.nameField, pn);
            if (n !== null && !names.includes(n)) problem(pn, 'field');
          }
          if (typeof it.id === 'string' && ids.includes(it.id) && !kinds.some(([k]) => k === it.id)) kinds.push([it.id, secret]);
        }
      }
      const declared = [];
      if ('settings' in c) {
        const list = items(c.settings, 'contributes.settings');
        declared.push(...keys(list, 'key'));
        for (const [at, it] of list) {
          const kind = typed(at, it, SETTING_TYPES);
          const profile = kind === 'profile';
          const po = join(at, 'of');
          if ('of' in it && profile) {
            const of = string(it.of, po);
            if (of !== null && !kinds.some(([k]) => k === of)) problem(po, 'profile');
          } else if (profile) problem(po, 'required');
          else if ('of' in it) problem(po, 'misplaced');
          scope(at, it);
          fieldExtras(at, it, kind === 'string', profile);
        }
        titled(list, 'title', true);
      }
      if ('secrets' in c) {
        const list = items(c.secrets, 'contributes.secrets');
        declared.push(...keys(list, 'key'));
        titled(list, 'title', true);
        for (const [at, it] of list) {
          scope(at, it);
          fieldExtras(at, it, true, true);
        }
      }
      // The groups of its page (§4.1): the keys of its settings and secrets, each in one group at most.
      if ('groups' in c) {
        const list = items(c.groups, 'contributes.groups');
        keys(list, 'id');
        titled(list, 'title', true);
        const taken = [];
        for (const [at, it] of list) {
          if ('description' in it) text(it.description, join(at, 'description'));
          flag(it, at, 'folded');
          const p = join(at, 'fields');
          if (!('fields' in it)) problem(p, 'required');
          else if (!Array.isArray(it.fields)) problem(p, 'type', 'array');
          else if (!it.fields.length) problem(p, 'empty');
          else
            it.fields.forEach((k, i) => {
              const pk = `${p}[${i}]`;
              const x = string(k, pk);
              if (x === null) return;
              if (!declared.includes(x)) problem(pk, 'field');
              else if (taken.includes(x)) problem(pk, 'duplicate');
              else taken.push(x);
            });
        }
      }
      let accounts = [];
      for (const point of POINTS_WITH_ID) {
        if (!(point in c)) continue;
        const list = items(c[point], `contributes.${point}`);
        const ids = keys(list, 'id');
        titled(list, 'name', false);
        if (point === 'accounts') {
          accounts = ids;
          continue;
        }
        // A workflow reader says which files of the project it is given.
        if (point === 'workflowReaders') {
          for (const [at, it] of list) {
            const p = join(at, 'files');
            if (!('files' in it)) {
              problem(p, 'required');
              continue;
            }
            if (!Array.isArray(it.files)) {
              problem(p, 'type', 'array');
              continue;
            }
            it.files.forEach((f, i) => {
              const fp = `${p}[${i}]`;
              const s = filled(f, fp);
              if (s !== null && !isInnerPath(s)) problem(fp, 'path');
            });
          }
        }
        for (const [at, it] of list) {
          if (!('account' in it)) continue;
          const p = join(at, 'account');
          const a = string(it.account, p);
          if (a !== null && !accounts.includes(a)) problem(p, 'account');
        }
        // What a harness described by ACP says of its sessions, its turns, its effort and its context (ESC-491): the
        // arguments of a resume name the session (`{session}`), and what is read of its messages are JSON pointers.
        if (point === 'harnesses')
          for (const [at, it] of list) {
            if (!isObject(it.acp)) continue;
            const a = join(at, 'acp');
            const pointer = (v, p) => {
              if (typeof v !== 'string') problem(p, 'type', 'string');
              else if (!v.startsWith('/')) problem(p, 'pointer');
            };
            if ('resume' in it.acp) {
              const p = join(a, 'resume');
              const r = it.acp.resume;
              if (!isObject(r)) problem(p, 'type', 'object');
              else {
                const pa = join(p, 'args');
                if (!('args' in r)) problem(pa, 'required');
                else if (!Array.isArray(r.args)) problem(pa, 'type', 'array');
                else {
                  r.args.forEach((x, i) => {
                    if (typeof x !== 'string') problem(`${pa}[${i}]`, 'type', 'string');
                  });
                  if (!r.args.some((x) => typeof x === 'string' && x.includes('{session}'))) problem(pa, 'session');
                }
                if ('session' in r) pointer(r.session, join(p, 'session'));
              }
            }
            if ('turnEnd' in it.acp) {
              const p = join(a, 'turnEnd');
              if (!Array.isArray(it.acp.turnEnd)) problem(p, 'type', 'array');
              else
                it.acp.turnEnd.forEach((e, i) => {
                  const pe = `${p}[${i}]`;
                  if (!isObject(e)) problem(pe, 'type', 'object');
                  else if (!Object.keys(e).length) problem(pe, 'empty');
                  else for (const k of Object.keys(e)) if (!k.startsWith('/')) problem(join(pe, k), 'pointer');
                });
            }
            if ('efforts' in it.acp) {
              const p = join(a, 'efforts');
              if (!isObject(it.acp.efforts)) problem(p, 'type', 'object');
              else for (const [k, v] of Object.entries(it.acp.efforts)) if (typeof v !== 'string') problem(join(p, k), 'type', 'string');
            }
            if ('effortOption' in it.acp && typeof it.acp.effortOption !== 'string') problem(join(a, 'effortOption'), 'type', 'string');
            if ('usage' in it.acp) {
              const p = join(a, 'usage');
              if (!isObject(it.acp.usage)) problem(p, 'type', 'object');
              else for (const k of ['context', 'window']) if (k in it.acp.usage) pointer(it.acp.usage[k], join(p, k));
            }
            // ESC-20: `true`, or the ids of its sign-in methods in the order they are preferred.
            if ('authenticate' in it.acp) {
              const p = join(a, 'authenticate');
              const v = it.acp.authenticate;
              if (Array.isArray(v)) {
                if (!v.length) problem(p, 'empty');
                v.forEach((x, i) => {
                  if (typeof x !== 'string') problem(`${p}[${i}]`, 'type', 'string');
                  else if (!x) problem(`${p}[${i}]`, 'empty');
                });
              } else if (typeof v !== 'boolean') problem(p, 'type', 'auth');
            }
          }
        // The versions of a harness refused whatever its tested range (GB-1): each a version `below` which it is refused,
        // and its `reason`, a text. An app older than 2.3 ignores it.
        if (point === 'harnesses')
          for (const [at, it] of list) {
            if (!('unsupported' in it)) continue;
            const p = join(at, 'unsupported');
            if (!Array.isArray(it.unsupported)) {
              problem(p, 'type', 'array');
              continue;
            }
            it.unsupported.forEach((u, i) => {
              const pu = `${p}[${i}]`;
              if (!object(u, pu)) return;
              required(u, 'below', join(pu, 'below'), (b, pb) => {
                const s = string(b, pb);
                if (s !== null && !isAppVersion(s)) problem(pb, 'version');
              });
              required(u, 'reason', join(pu, 'reason'), text);
            });
          }
        // A harness of anyone's (ESC-424): no shell nor interpreter as its program, no variable Escouade refuses, set or
        // taken off (SEC-30).
        if (point === 'harnesses' && !firstParty) {
          for (const [at, it] of list) {
            const names = isObject(it.locate) && Array.isArray(it.locate.names) ? it.locate.names : [];
            if (names.length)
              names.forEach((n, i) => {
                if (typeof n === 'string' && interpreter(n)) problem(`${at}.locate.names[${i}]`, 'interpreter');
              });
            else if (typeof it.id === 'string' && interpreter(it.id)) problem(join(at, 'id'), 'interpreter');
            if (isObject(it.acp) && isObject(it.acp.env))
              for (const k of Object.keys(it.acp.env)) if (envRefused(k)) problem(join(join(at, 'acp.env'), k), 'variable');
            // The variables it takes off its launch, judged as those it sets (SEC-30).
            if (isObject(it.acp) && Array.isArray(it.acp.removeEnv))
              it.acp.removeEnv.forEach((k, i) => {
                if (typeof k === 'string' && envRefused(k)) problem(`${at}.acp.removeEnv[${i}]`, 'variable');
              });
            for (const key of ['accountVar', 'keyVar'])
              if (typeof it[key] === 'string' && envRefused(it[key])) problem(join(at, key), 'variable');
          }
        }
      }
      for (const point of OPEN_POINTS) {
        if (!(point in c)) continue;
        const list = items(c[point], `contributes.${point}`);
        if (point !== 'webhooks') continue;
        // A webhook goes only to a host the install window shows (`permissions.network`); one whose host is a template
        // is checked when it is sent.
        for (const [at, it] of list) {
          const host = writtenHost(typeof it.url === 'string' ? it.url : '');
          if (host !== null && !hostCovered(host, network)) problem(join(at, 'url'), 'network');
        }
      }
      if ('escouadeYml' in c) object(c.escouadeYml, 'contributes.escouadeYml');
      for (const point of RESERVED_POINTS) if (point in c) reserved.push(`contributes.${point}`);
    }
  }
  // The secrets of a profile's (`profile:<kind>`): a kind of `contributes.profiles` with a secret field, as the store's
  // check n° 9 holds `account:<kind>`.
  if (isObject(o.permissions) && Array.isArray(o.permissions.secrets))
    o.permissions.secrets.forEach((x, i) => {
      if (typeof x !== 'string' || !x.startsWith('profile:')) return;
      const kind = x.slice('profile:'.length);
      if (!kinds.some(([k, secret]) => k === kind && secret)) problem(`permissions.secrets[${i}]`, 'profile');
    });
  if ('icon' in o) {
    // A file of the folder: no address, no drive, no `..`; a PNG, never an SVG (it may carry a script).
    const s = string(o.icon, 'icon');
    if (s !== null && (!isInnerPath(s) || s.includes(':'))) problem('icon', 'path');
    else if (s !== null && !/\.png$/i.test(s)) problem('icon', 'png');
    else if (s !== null && options.file) {
      const bytes = options.file(iconPath(s));
      if (!bytes) problem('icon', 'file');
      else for (const code of iconProblems(bytes)) problem('icon', code);
    }
  }
  if ('store' in o) {
    const s = object(o.store, 'store');
    if (s) {
      ignoreOthers(s, 'store', FIELDS.store);
      for (const key of ['categories', 'keywords']) if (key in s) words(s[key], `store.${key}`);
      if ('screenshots' in s) {
        if (Array.isArray(s.screenshots)) s.screenshots.forEach((p, i) => innerPath(p, `store.screenshots[${i}]`));
        else problem('store.screenshots', 'type', 'array');
      }
      if ('docs' in s) innerPath(s.docs, 'store.docs');
    }
  }
  return { ok: errors.length === 0, errors, ignored, reserved };
}

/** Reads the text of a manifest: `validate`, or the whole file wrong when it is no JSON. */
export function validateText(text, options = {}) {
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    return { ok: false, errors: [{ path: '', code: 'type', expected: 'object' }], ignored: [], reserved: [] };
  }
  return validate(value, options);
}

const TYPES = {
  fr: {
    string: 'un texte',
    object: 'un objet',
    array: 'une liste',
    boolean: 'true ou false',
    text: 'un texte, ou un objet de textes par langue',
    auth: 'true ou false, ou la liste de ses méthodes de connexion',
  },
  en: {
    string: 'a text',
    object: 'an object',
    array: 'a list',
    boolean: 'true or false',
    text: 'a text, or an object of texts by language',
    auth: 'true or false, or the list of its sign-in methods',
  },
};

const WHAT = {
  fr: {
    required: () => 'manque.',
    type: (e) => `devrait être ${TYPES.fr[e.expected] ?? e.expected}.`,
    empty: () => "est vide (un texte, ou `en` ou `fr` d'un texte dans les deux langues).",
    id: () => "n'est pas un nom de domaine inversé en minuscules (`dev.exemple.slack`).",
    reserved: () => "est réservé aux plugins d'Escouade (`dev.escouade.*`, `{escouade}`).",
    version: () => "n'est pas un numéro de version (`1.2.0`).",
    api: () => 'n\'est pas une version majeure de l\'API des plugins (`"1"`).',
    range: () => 'est plus ancienne que `escouade.min`.',
    url: () => "n'est pas une adresse en http:// ou https://.",
    path: () => 'sort du dossier du plugin (un chemin relatif, sans `..`).',
    key: () => "n'est pas un nom (une lettre, puis lettres, chiffres, `_`, `-` ou `.`).",
    enum: (e) => `vaut l'un de : ${e.expected}.`,
    duplicate: () => 'est déjà pris plus haut.',
    account: () => "n'est pas un compte de `contributes.accounts`.",
    file: () => "n'est pas un fichier du dossier du plugin.",
    png: () => "n'est pas un PNG (ni SVG, ni JPEG : un PNG carré de 256 px au moins).",
    heavy: () => 'pèse plus de 1 Mo.',
    network: () => "va vers un hôte que `permissions.network` ne déclare pas : l'utilisateur ne le verrait pas.",
    host: () =>
      "n'est pas un hôte qu'un plugin peut déclarer : un nom à un point au moins, plus étroit qu'un suffixe public (`com`, `co.uk`), seul ou après `*.`.",
    exclusive: () =>
      'ne va pas avec `run.command`, `run.js` ou `run.wasm` : un programme est une commande, un bundle JS/TS ou un module Rust, un seul des trois.',
    cargo: () => 'doit nommer le `Cargo.toml` du plugin, jamais un binaire.',
    command: () =>
      "doit commencer par le nom d'un programme, jamais un chemin ni un joker ; un joker (`{int}`, `{port}`, `{name}`, `{pid}`, `{path:temp}`, `{path:plugin}`) est un mot entier, aucune autre accolade, et `*` n'y vient qu'en dernier mot.",
    misplaced: () =>
      "n'a pas sa place ici : `multiline` et `import` vont sur un réglage `string` ou un secret, `lines` avec `multiline: true`, `of` sur un réglage `profile` ; un champ de profil n'a pas de `scope`, ni de `type` s'il est secret.",
    repo: () => "ne peut pas être vrai : un secret, un profil ou une valeur importée d'un fichier ne vient jamais de .escouade.yml.",
    bounds: (e) => {
      const [lo, hi] = String(e.expected).split('..');
      return `doit être un nombre entier de ${lo} à ${hi}.`;
    },
    extension: () => "n'est pas une extension de fichier (`.ovpn`, `.conf`).",
    field: () =>
      'ne nomme pas un champ qui convient : dans un groupe, un réglage ou un secret du plugin ; en `nameField`, un champ `string` du profil, ni secret ni sur plusieurs lignes.',
    profile: () => "n'est pas un genre de `contributes.profiles` (qui a un champ secret, pour `profile:<genre>`).",
    readOnly: () => 'ne peut pas être en écriture : le dossier du plugin ne change pas.',
    variable: () =>
      "n'est pas une variable qu'un plugin peut poser : un nom (lettres, chiffres, `_`), hors des variables d'Escouade et des familles qui changeraient ce que lance le programme (`LD_*`, `GIT_*`, `PYTHON*`, `*_PROXY`, `HOME`, `PATH`…).",
    interpreter: () =>
      "nomme un shell ou un interpréteur (`bash`, `powershell`, `python`, `node`…) : le harness d'un tiers lance un programme à lui.",
    pointer: () => "n'est pas un pointeur JSON (`/_meta/<agent>/…`) : ce qu'Escouade lit d'un message du harness.",
    session: () => 'ne nomme pas la session à reprendre : un argument doit contenir `{session}`.',
    square: () => "n'est pas carrée (un PNG carré de 256 px au moins, 512 conseillé).",
    small: () => 'fait moins de 256 px de côté (512 conseillé).',
  },
  en: {
    required: () => 'is missing.',
    type: (e) => `should be ${TYPES.en[e.expected] ?? e.expected}.`,
    empty: () => 'is empty (a text, or the `en` or `fr` of a text in both languages).',
    id: () => 'is no reversed domain name in lower case (`dev.exemple.slack`).',
    reserved: () => "is kept for Escouade's own plugins (`dev.escouade.*`, `{escouade}`).",
    version: () => 'is no version number (`1.2.0`).',
    api: () => 'is no major version of the plugins\' API (`"1"`).',
    range: () => 'is older than `escouade.min`.',
    url: () => 'is no http:// or https:// address.',
    path: () => "leaves the plugin's folder (a relative path, without `..`).",
    key: () => 'is no name (a letter, then letters, digits, `_`, `-` or `.`).',
    enum: (e) => `is one of: ${e.expected}.`,
    duplicate: () => 'is already taken above.',
    account: () => 'is no account of `contributes.accounts`.',
    file: () => "is no file of the plugin's folder.",
    png: () => 'is no PNG (no SVG nor JPEG: a square PNG of 256 px at least).',
    heavy: () => 'weighs over 1 MB.',
    network: () => 'goes to a host `permissions.network` does not declare: the user would not see it.',
    host: () =>
      'is no host a plugin may declare: a name with a dot at least, narrower than a public suffix (`com`, `co.uk`), alone or after `*.`.',
    exclusive: () =>
      'does not go with `run.command`, `run.js` or `run.wasm`: a program is a command, a JS/TS bundle or a Rust module, one of the three.',
    cargo: () => "must name the plugin's `Cargo.toml`, never a binary.",
    command: () =>
      "must start with a program's name, never a path nor a joker; a joker (`{int}`, `{port}`, `{name}`, `{pid}`, `{path:temp}`, `{path:plugin}`) is a whole word, no other brace, and `*` comes only as its last word.",
    misplaced: () =>
      'does not belong here: `multiline` and `import` go on a `string` setting or a secret, `lines` with `multiline: true`, `of` on a `profile` setting; a field of a profile has no `scope`, nor a `type` when it is secret.',
    repo: () => 'cannot be true: a secret, a profile or a value imported from a file never comes from .escouade.yml.',
    bounds: (e) => {
      const [lo, hi] = String(e.expected).split('..');
      return `must be a whole number from ${lo} to ${hi}.`;
    },
    extension: () => 'is no extension of a file (`.ovpn`, `.conf`).',
    field: () =>
      'names no field fit for it: in a group, a setting or a secret of the plugin; as `nameField`, a `string` field of the profile, neither secret nor on several lines.',
    profile: () => 'is no kind of `contributes.profiles` (one with a secret field, for `profile:<kind>`).',
    readOnly: () => "cannot be written: the plugin's folder does not change.",
    variable: () =>
      "is no variable a plugin may set: a name (letters, digits, `_`), out of Escouade's own and of the families that would change what the program runs (`LD_*`, `GIT_*`, `PYTHON*`, `*_PROXY`, `HOME`, `PATH`…).",
    interpreter: () =>
      "names a shell or an interpreter (`bash`, `powershell`, `python`, `node`…): the harness of anyone's runs a program of its own.",
    pointer: () => 'is no JSON pointer (`/_meta/<agent>/…`): what Escouade reads of a message of the harness.',
    session: () => 'does not name the session to resume: an argument must hold `{session}`.',
    square: () => 'is not square (a square PNG of 256 px at least, 512 advised).',
    small: () => 'is under 256 px a side (512 advised).',
  },
};

/** What is said of a field of the contract of 2.2.5, by which one it is (ESC-531): the core's words, `Problem::message`. */
function contract(error, fr) {
  const path = error.path ?? '';
  const e = String(error.expected ?? '');
  const last = path.split('.').pop();
  const inProfile = path.includes('profiles[') && path.includes('.fields[');
  const t = (a, b) => (fr ? a : b);
  const word = (kind) => e.slice(kind.length + 1);
  switch (error.code) {
    case 'required':
      if (path === 'limits.reason')
        return t(
          "manque : au-delà de 4 programmes à la fois, une phrase dit pourquoi, que l'utilisateur lit à l'installation.",
          'is missing: beyond 4 programs at once, a sentence says why, which the user reads at the installation.',
        );
      if (inProfile && last === 'type')
        return t(
          'manque : un champ de profil est d\'un type (`string`, `number`, `boolean`, `select`), ou `"secret": true`.',
          'is missing: a field of a profile is of a type (`string`, `number`, `boolean`, `select`), or `"secret": true`.',
        );
      return undefined;
    case 'empty':
      return last === 'fields' ? t('est une liste vide : au moins un champ.', 'is an empty list: one field at least.') : undefined;
    case 'command':
      if (e.startsWith('program:'))
        return t(
          `commence par \`${word('program')}\` : le premier mot est le nom d'un programme, trouvé sur le PATH, jamais un chemin, un \`*\` ni un joker.`,
          `starts with \`${word('program')}\`: the first word is a program's name, found on the PATH, never a path, a \`*\` nor a joker.`,
        );
      if (e === 'star')
        return t(
          "a un `*` avant son dernier mot : `*` ne vient qu'à la fin, pour les mots qui suivent.",
          'has a `*` before its last word: `*` only comes at the end, for the words that follow.',
        );
      if (e.startsWith('path:'))
        return t(
          `\`${word('path')}\` n'est pas un joker : un chemin n'est que \`{path:temp}\` ou \`{path:plugin}\`, jamais un fichier du projet ni d'un agent, que le dépôt choisirait.`,
          `\`${word('path')}\` is no joker: a path is only \`{path:temp}\` or \`{path:plugin}\`, never a file of the project nor of an agent, which the repository would choose.`,
        );
      if (e.startsWith('glued:'))
        return t(
          `\`${word('glued')}\` colle un joker à autre chose : un joker est un mot entier (\`--pid {pid}\`, jamais \`--pid={pid}\`).`,
          `\`${word('glued')}\` glues a joker to something else: a joker is a whole word (\`--pid {pid}\`, never \`--pid={pid}\`).`,
        );
      if (e.startsWith('brace:'))
        return t(
          `\`${word('brace')}\` n'est pas un joker (\`{int}\`, \`{port}\`, \`{name}\`, \`{pid}\`, \`{path:temp}\`, \`{path:plugin}\`) : une accolade n'a pas sa place dans un autre mot.`,
          `\`${word('brace')}\` is no joker (\`{int}\`, \`{port}\`, \`{name}\`, \`{pid}\`, \`{path:temp}\`, \`{path:plugin}\`): a brace has no place in another word.`,
        );
      return undefined;
    case 'misplaced':
      if (last === 'multiline') return t('ne va que sur un réglage `string` ou un secret.', 'only goes on a `string` setting or a secret.');
      if (last === 'import')
        return t(
          "ne va que sur un réglage `string` ou un secret : il remplit le champ d'un fichier lu une fois.",
          'only goes on a `string` setting or a secret: it fills the field from a file read once.',
        );
      if (last === 'lines')
        return t(
          "ne va qu'avec `multiline: true` : les lignes que montre la zone de texte.",
          'only goes with `multiline: true`: the lines the text area shows.',
        );
      if (last === 'of' && !inProfile)
        return t(
          'ne va que sur un réglage `"type": "profile"`, dont il dit le genre.',
          'only goes on a `"type": "profile"` setting, whose kind it says.',
        );
      if (last === 'scope' || last === 'of')
        return t(
          "n'a pas sa place sur un champ de profil : un profil vaut pour chaque projet qui le choisit.",
          'has no place on a field of a profile: a profile holds for each project that chooses it.',
        );
      if (last === 'type')
        return t(
          "n'a pas sa place sur un champ secret d'un profil : un secret est un texte.",
          'has no place on a secret field of a profile: a secret is a text.',
        );
      return undefined;
    case 'bounds':
      if (path !== 'limits.processes') return undefined;
      return t(
        `${WHAT.fr.bounds(error).slice(0, -1)} : les programmes à la fois, 4 sans le demander.`,
        `${WHAT.en.bounds(error).slice(0, -1)}: the programs at once, 4 without asking.`,
      );
    case 'field':
      if (last === 'nameField')
        return t(
          'doit nommer un champ `string` du profil, ni secret ni sur plusieurs lignes : le nom du profil dans les listes.',
          "must name a `string` field of the profile, neither secret nor on several lines: the profile's name in the lists.",
        );
      if (path.startsWith('contributes.groups'))
        return t(
          'ne nomme aucun réglage ni secret du plugin (`contributes.settings`, `contributes.secrets`).',
          'names no setting nor secret of the plugin (`contributes.settings`, `contributes.secrets`).',
        );
      return undefined;
    case 'profile':
      return path.startsWith('permissions.secrets')
        ? t(
            'nomme un genre que `contributes.profiles` ne déclare pas, ou sans champ secret : `profile:<genre>` demande les secrets des profils de ce genre.',
            'names a kind `contributes.profiles` does not declare, or one without a secret field: `profile:<kind>` asks for the secrets of the profiles of that kind.',
          )
        : t('ne nomme aucun genre de `contributes.profiles`.', 'names no kind of `contributes.profiles`.');
    default:
      return undefined;
  }
}

/** What is wrong with a field, in `lang` (`fr` or `en`), its field first: the app's own words. */
export function message(error, lang = 'en') {
  const l = lang === 'fr' ? 'fr' : 'en';
  const field = error.path ? `\`${error.path}\`` : l === 'fr' ? 'Le manifeste' : 'The manifest';
  return `${field} ${contract(error, l === 'fr') ?? WHAT[l][error.code](error)}`;
}

/**
 * The version of Escouade that serves the profiles, the settings of each project, the jokers and `limits.processes`: the
 * core's `CONTRACT_MIN` and the protocol's `ESCOUADE_MIN` (`node scripts/escouade-min.mjs` writes them all).
 */
export const CONTRACT_MIN = '2.2.5';

const versionOf = (s) =>
  String(s ?? '0')
    .split('.')
    .map((n) => Number.parseInt(n, 10) || 0);
const older = (a, b) => {
  const [x, y] = [versionOf(a), versionOf(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0);
  return false;
};

/**
 * What a manifest that holds takes of the contract Escouade serves since `CONTRACT_MIN`, when its `escouade.min` is older,
 * in `lang`: a warning of `validate`, never a refusal (ESC-531), in the core's words (`Manifest::below_contract`).
 */
export function belowContract(manifest, lang = 'en') {
  const fr = lang === 'fr';
  const min = manifest?.escouade?.min;
  if (typeof min !== 'string' || !older(min, CONTRACT_MIN)) return null;
  const listed = (key) => (Array.isArray(manifest.contributes?.[key]) ? manifest.contributes[key] : []);
  const settings = listed('settings');
  const points = [];
  if (listed('profiles').length || settings.some((s) => s?.type === 'profile')) points.push(fr ? 'des profils' : 'profiles');
  if (settings.some((s) => s?.scope === 'project')) points.push(fr ? 'des réglages propres à chaque projet' : 'settings of each project');
  if ((manifest.permissions?.commands ?? []).some((c) => typeof c === 'string' && wordsOf(c).some(isJoker)))
    points.push(fr ? 'des jokers dans `permissions.commands`' : 'jokers in `permissions.commands`');
  if (manifest.limits?.processes !== undefined) points.push('`limits.processes`');
  if (!points.length) return null;
  const list = points.join(', ');
  return fr
    ? `\`escouade.min\` dit ${min}, mais ce plugin prend ${list}, qu'Escouade sert depuis ${CONTRACT_MIN} : une version plus ancienne ne les servirait pas. \`escouade.min\` devrait dire ${CONTRACT_MIN}.`
    : `\`escouade.min\` says ${min}, but this plugin takes ${list}, which Escouade serves since ${CONTRACT_MIN}: an older version would not serve them. \`escouade.min\` should say ${CONTRACT_MIN}.`;
}

/** What is said of a reserved point at `path` (`contributes.statusBar`): a warning, in the app's words (ESC-524). */
export function reservedMessage(path, lang = 'en') {
  return lang === 'fr'
    ? `\`${path}\` est réservé, sans effet dans cette version : Escouade n'en montre ni n'en appelle rien.`
    : `\`${path}\` is reserved, with no effect in this version: Escouade shows and calls nothing of it.`;
}

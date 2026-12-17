// A fake Coolify (EX-4, ESC-878): the few routes of its API (v4) « Installer un serveur » calls, with the forms and the
// refusals of Coolify's public source (routes/api.php, ServicesController, ProjectController, ServersController). No
// container starts: what Coolify would run is read by the test in `GET /_fake/state` (or `onStart`), which starts the
// real server itself.
//
// As a module: `startFakeCoolify({ port, scenario, onStart })`. As a program, for the Rust tests:
// `node fake-coolify.mjs '<scenario>'` prints `{"url": …}` and stops when its input closes.
//
// The scenario (all optional; `PUT /_fake/scenario` changes it on the way):
// - `token`: the API token accepted;
// - `abilities`: what it may do (`read`, `write`, `deploy`, `read:sensitive`; all by default);
// - `servers`: Coolify's machines; `projects`: the projects there already;
// - `taken`: `{ "<domain>": "<resource>" }`, the domains of other resources;
// - `pulls`: how many looks at the service say it is still starting;
// - `outcome`: its status then (`running:healthy` by default, `restarting:unhealthy`, `exited`…);
// - `log`: the end of its log;
// - `down`: every request is refused with this status (`503`, or `200` for a page that is not Coolify's).
import http from 'node:http';
import { fileURLToPath } from 'node:url';

export const TOKEN = '1|fakecoolifytokenofthetests';

const DEFAULTS = {
  token: TOKEN,
  abilities: ['read', 'write', 'deploy', 'read:sensitive'],
  servers: [{ uuid: 'srv-local', name: 'localhost', ip: 'host.docker.internal' }],
  projects: [],
  taken: {},
  pulls: 2,
  outcome: 'running:healthy',
  log: '',
  down: 0,
};

const CREATE_FIELDS = [
  'type',
  'name',
  'description',
  'project_uuid',
  'environment_name',
  'environment_uuid',
  'server_uuid',
  'destination_uuid',
  'instant_deploy',
  'docker_compose_raw',
  'connect_to_docker_network',
  'urls',
  'force_domain_override',
  'is_container_label_escape_enabled',
  'redact_all_env_values_in_logs',
  'tags',
];

/** The single service of a compose file as Escouade writes it: its name, its image, its variables, its ports. */
function readCompose(text) {
  const name = /^services:\n {2}([a-z-]+):\n/m.exec(text)?.[1];
  const image = /^ {4}image: (\S+)$/m.exec(text)?.[1];
  if (!name || !image) return null;
  const list = (key) => {
    const block = new RegExp(`^ {4}${key}:\\n((?: {6}- .*\\n)+)`, 'm').exec(text)?.[1] ?? '';
    return block
      .split('\n')
      .filter(Boolean)
      .map((l) => l.replace(/^ {6}- /, '').replace(/^"(.*)"$/, '$1'));
  };
  return { name, image, environment: list('environment'), ports: list('ports') };
}

/**
 * @param {{
 *   port?: number,
 *   scenario?: Partial<typeof DEFAULTS>,
 *   onStart?: (container: { name: string, image: string, env: Record<string, string>, ports: string[] }) => unknown,
 * }} [options]
 */
export async function startFakeCoolify({ port = 0, scenario = {}, onStart } = {}) {
  let play = { ...DEFAULTS, ...scenario };
  const projects = play.projects.map((p, i) => ({ uuid: `prj-${i}`, ...p }));
  const services = [];
  /** Every request of the API: its method and its path, whether the token was there. No body, no token. */
  const calls = [];

  /** What Coolify would run: the compose file's variables with the resource's values in them. */
  const container = (s) => {
    const env = {};
    for (const line of s.compose.environment) {
      const at = line.indexOf('=');
      if (at < 0) continue;
      const value = line.slice(at + 1).replace(/\$\{(\w+):-([^}]*)\}/g, (_, k, or) => s.envs[k]?.value || or);
      env[line.slice(0, at)] = value;
    }
    return { name: s.compose.name, image: s.compose.image, env, ports: s.compose.ports };
  };
  const status = (s) => {
    if (!s.started) return 'exited';
    if (s.looks < play.pulls) {
      s.looks += 1;
      return 'starting:unhealthy';
    }
    return play.outcome;
  };

  const routes = [
    ['GET', /^\/servers$/, 'read', () => [200, play.servers]],
    ['GET', /^\/projects$/, 'read', () => [200, projects.map(({ uuid, name }) => ({ uuid, name }))]],
    [
      'POST',
      /^\/projects$/,
      'write',
      (_, body) => {
        if (!body?.name) return invalid({ name: ['The name field is required.'] });
        const p = { uuid: `prj-${projects.length}`, name: body.name };
        projects.push(p);
        return [201, { uuid: p.uuid }];
      },
    ],
    [
      'GET',
      /^\/projects\/([\w-]+)$/,
      'read',
      ([id]) => {
        const p = projects.find((x) => x.uuid === id);
        if (!p) return [404, { message: 'Project not found.' }];
        return [200, { ...p, environments: [{ uuid: `${id}-env`, name: 'production' }] }];
      },
    ],
    [
      'POST',
      /^\/services$/,
      'write',
      (_, body) => {
        const extra = Object.keys(body ?? {}).filter((k) => !CREATE_FIELDS.includes(k));
        if (extra.length) return invalid(Object.fromEntries(extra.map((k) => [k, ['This field is not allowed.']])));
        if (!projects.some((p) => p.uuid === body.project_uuid)) return [404, { message: 'Project not found.' }];
        if (body.environment_name !== 'production') return [404, { message: 'Environment not found.' }];
        if (!play.servers.some((x) => x.uuid === body.server_uuid)) return [404, { message: 'Server not found.' }];
        const text = Buffer.from(body.docker_compose_raw ?? '', 'base64').toString('utf8');
        const compose = readCompose(text);
        if (!compose) return invalid({ docker_compose_raw: ['The docker_compose_raw should be base64 encoded.'] });
        for (const u of body.urls ?? []) {
          if (u.name !== compose.name) return invalid({ urls: [`Service container with '${u.name}' not found.`] });
          const domain = new URL(u.url).hostname;
          if (play.taken[domain])
            return [
              409,
              {
                message: 'Domain conflicts detected. Use force_domain_override=true to proceed.',
                warning: 'Using the same domain for multiple resources can cause routing conflicts.',
                conflicts: [
                  {
                    domain,
                    resource_name: play.taken[domain],
                    resource_uuid: 'other',
                    resource_type: 'application',
                    message: `Domain ${domain} is already in use by application '${play.taken[domain]}'`,
                  },
                ],
              },
            ];
        }
        const s = {
          uuid: `svc-${services.length}`,
          name: body.name,
          urls: body.urls ?? [],
          server: body.server_uuid,
          project: body.project_uuid,
          compose,
          text,
          envs: {},
          started: 0,
          looks: 0,
        };
        services.push(s);
        return [201, { uuid: s.uuid, domains: s.urls.map((u) => u.url) }];
      },
    ],
    [
      'PATCH',
      /^\/services\/([\w-]+)\/envs\/bulk$/,
      'write',
      ([id], body) => {
        const s = services.find((x) => x.uuid === id);
        if (!s) return [404, { message: 'Service not found.' }];
        if (!Array.isArray(body?.data)) return [400, { message: 'Bulk data is required.' }];
        for (const e of body.data) s.envs[e.key] = { value: e.value, locked: !!(e.is_shown_once || s.envs[e.key]?.locked) };
        // A locked value never comes back.
        return [
          201,
          body.data.map((e) => ({
            key: e.key,
            ...(s.envs[e.key].locked ? {} : { value: s.envs[e.key].value }),
          })),
        ];
      },
    ],
    ['GET', /^\/services\/([\w-]+)\/start$/, 'deploy', () => [405, { message: 'This endpoint has changed to a POST request.' }]],
    [
      'POST',
      /^\/services\/([\w-]+)\/start$/,
      'deploy',
      async ([id]) => {
        const s = services.find((x) => x.uuid === id);
        if (!s) return [404, { message: 'Service not found.' }];
        if (s.started && s.looks >= play.pulls && play.outcome.startsWith('running'))
          return [400, { message: 'Service is already running.' }];
        s.started += 1;
        s.looks = 0;
        await onStart?.(container(s));
        return [200, { message: 'Service starting request queued.' }];
      },
    ],
    [
      'GET',
      /^\/services\/([\w-]+)$/,
      'read',
      ([id]) => {
        const s = services.find((x) => x.uuid === id);
        if (!s) return [404, { message: 'Service not found.' }];
        const now = status(s);
        return [200, { uuid: s.uuid, name: s.name, status: now, applications: [{ name: s.compose.name, status: now }] }];
      },
    ],
    [
      'GET',
      /^\/services\/([\w-]+)\/logs$/,
      'read:sensitive',
      ([id], _, query) => {
        const s = services.find((x) => x.uuid === id);
        if (!s || query.get('sub_service_name') !== s.compose.name) return [404, { message: 'Service not found.' }];
        if (!play.log) return [404, { message: 'Container not found.' }];
        return [200, { logs: play.log }];
      },
    ],
  ];

  function invalid(errors) {
    return [422, { message: 'Validation failed.', errors }];
  }

  async function answer(req, url, body) {
    if (url.pathname === '/_fake/state')
      return [200, { calls, projects, services: services.map((s) => ({ ...s, container: container(s) })) }];
    if (url.pathname === '/_fake/scenario') {
      play = { ...play, ...body };
      return [200, {}];
    }
    if (play.down === 200) return [200, '<!doctype html><title>Welcome</title>'];
    if (play.down) return [play.down, { message: 'Server error.' }];
    if (!url.pathname.startsWith('/api/v1/')) return [404, '<!doctype html><title>Not found</title>'];
    const path = url.pathname.slice('/api/v1'.length);
    const sent = req.headers.authorization;
    calls.push({ method: req.method, path, token: !!sent });
    if (sent !== `Bearer ${play.token}`) return [401, { message: 'Unauthenticated.' }];
    for (const [method, pattern, ability, run] of routes) {
      const m = method === req.method && pattern.exec(path);
      if (!m) continue;
      if (!play.abilities.includes(ability)) return [403, { message: `Missing required permissions: ${ability}` }];
      return run(m.slice(1), body, url.searchParams);
    }
    return [404, { message: 'Not found.', docs: 'https://coolify.io/docs' }];
  }

  const server = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    let body;
    try {
      body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : undefined;
    } catch {
      body = undefined;
    }
    let code;
    let out;
    try {
      [code, out] = await answer(req, new URL(req.url, 'http://fake'), body);
    } catch (e) {
      [code, out] = [500, { message: String(e) }];
    }
    const html = typeof out === 'string';
    res.writeHead(code, { 'content-type': html ? 'text/html' : 'application/json' });
    res.end(html ? out : JSON.stringify(out));
  });
  await new Promise((done, fail) => {
    server.once('error', fail);
    server.listen(port, '127.0.0.1', done);
  });
  return {
    url: `http://127.0.0.1:${server.address().port}`,
    calls,
    services,
    set: (more) => {
      play = { ...play, ...more };
    },
    close: () =>
      new Promise((done) => {
        server.close(done);
        server.closeAllConnections();
      }),
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const fake = await startFakeCoolify({ scenario: JSON.parse(process.argv[2] ?? '{}') });
  console.log(JSON.stringify({ url: fake.url }));
  process.stdin.on('end', () => process.exit(0)).resume();
}

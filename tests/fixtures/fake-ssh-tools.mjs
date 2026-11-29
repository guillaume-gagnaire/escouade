// The fake `ssh` and `ssh-keyscan` of Réglages › Clés SSH (ESC-4), given to a debug build by ESCOUADE_SSHKEYS_FAKE
// (run by node, the tool's name first): never a real SSH. `ssh-keyscan` gives the host key of this file for any host;
// `ssh -T` reads the config (`-F`) and the known hosts (`UserKnownHostsFile`) it is given, as ssh does: an unknown host
// fails its verification, a key whose public half is not in FAKE_SSH_AUTHORIZED (the deploy keys of the fake forge) is
// refused, else « Hi tester! ».
import fs from 'node:fs';

/** The host key of the fake forge (made once by `ssh-keygen -t ed25519`), SHA256:nYYHBYcjcJKfqdcEAYirg2wa+915b23XjHNeQ+YCsRQ. */
export const HOST_KEY = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIL9HhKJvKRlFYyE4GJwKHBx5TZKUUUWlS5KSHnHlqdEC';
export const HOST_FINGERPRINT = 'SHA256:nYYHBYcjcJKfqdcEAYirg2wa+915b23XjHNeQ+YCsRQ';

const [tool, ...args] = process.argv.slice(2);
if (!tool) process.exit(0);

/** The value of `-x` in args. */
const flag = (x) => {
  const i = args.indexOf(x);
  return i >= 0 ? args[i + 1] : undefined;
};
/** The value of `-o Name=value`. */
const option = (name) => {
  for (let i = 0; i < args.length; i++)
    if (args[i] === '-o' && args[i + 1]?.toLowerCase().startsWith(`${name.toLowerCase()}=`)) return args[i + 1].slice(name.length + 1);
  return undefined;
};
const target = () => args[args.indexOf('--') + 1] ?? args[args.length - 1];

if (tool === 'ssh-keyscan') {
  const host = target();
  const port = Number(flag('-p') ?? 22);
  const field = port === 22 ? host : `[${host}]:${port}`;
  process.stderr.write(`# ${host}:${port} SSH-2.0-OpenSSH_9.6 Fake\n`);
  process.stdout.write(`${field} ${HOST_KEY}\n`);
  process.exit(0);
}

if (tool === 'ssh') {
  let [user, host] = target().includes('@') ? target().split('@') : [undefined, target()];
  let port = Number(flag('-p') ?? 22);
  let identity;
  // The host of the config, as ssh reads its first values.
  const config = flag('-F');
  if (config && fs.existsSync(config)) {
    let on = false;
    for (const raw of fs.readFileSync(config, 'utf8').split(/\r?\n/)) {
      const [k, ...rest] = raw.trim().split(/\s+/);
      const v = rest.join(' ');
      if (/^host$/i.test(k)) on = v.split(/\s+/).includes(target());
      else if (on && /^hostname$/i.test(k)) host = v;
      else if (on && /^port$/i.test(k)) port = Number(v);
      else if (on && /^user$/i.test(k)) user ??= v;
      else if (on && /^identityfile$/i.test(k)) identity ??= v.replace(/^"|"$/g, '');
    }
  }
  const field = port === 22 ? host : `[${host}]:${port}`;
  const known = option('UserKnownHostsFile');
  const lines = known && fs.existsSync(known) ? fs.readFileSync(known, 'utf8').split(/\r?\n/) : [];
  if (!lines.some((l) => l.split(/\s+/)[0].split(',').includes(field) && l.includes(HOST_KEY.split(' ')[1]))) {
    process.stderr.write(
      `No ED25519 host key is known for ${field} and you have requested strict checking.\nHost key verification failed.\n`,
    );
    process.exit(255);
  }
  const authorized =
    process.env.FAKE_SSH_AUTHORIZED && fs.existsSync(process.env.FAKE_SSH_AUTHORIZED)
      ? fs.readFileSync(process.env.FAKE_SSH_AUTHORIZED, 'utf8')
      : '';
  const pub = identity && fs.existsSync(`${identity}.pub`) ? fs.readFileSync(`${identity}.pub`, 'utf8').trim().split(/\s+/)[1] : null;
  if (!pub || !authorized.includes(pub)) {
    process.stderr.write(`${user ?? 'git'}@${host}: Permission denied (publickey).\n`);
    process.exit(255);
  }
  process.stderr.write("Hi tester! You've successfully authenticated, but the fake forge does not provide shell access.\n");
  process.exit(1);
}

process.stderr.write(`fake-ssh-tools: ${tool} is not played\n`);
process.exit(2);

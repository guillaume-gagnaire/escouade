// The fake `ssh` and `ssh-keyscan` of Réglages › Clés SSH (ESC-4), given to a debug build by ESCOUADE_SSHKEYS_FAKE
// (run by node, the tool's name first): never a real SSH. `ssh-keyscan` gives the host key of this file for any host;
// `ssh -T` reads the config (`-F`) and the known hosts (`UserKnownHostsFile`) it is given, as ssh does: an unknown host
// fails its verification; the keys it offers (the one the config names, else the default names of the folder) are said
// under `-v`, and one whose public half is not in FAKE_SSH_AUTHORIZED (the deploy keys of the fake forge) is
// refused, else « Hi tester! ».
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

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
  const verbose = args.includes('-v');
  // `-v` (ESC-10): what ssh says of the keys it offers, on lines of its own.
  const debug = (line) => verbose && process.stderr.write(`debug1: ${line}\n`);
  if (verbose) process.stderr.write('OpenSSH_9.6p1 Fake, OpenSSL 3.0.13 30 Jan 2024\n');
  let [user, host] = target().includes('@') ? target().split('@') : [undefined, target()];
  const asked = host;
  let port = Number(flag('-p') ?? 22);
  let identity;
  let only = false;
  // The host of the config, as ssh reads its first values (a `Host` matches the host asked, not its user).
  const config = flag('-F');
  if (config && fs.existsSync(config)) {
    let on = false;
    for (const raw of fs.readFileSync(config, 'utf8').split(/\r?\n/)) {
      const [k, ...rest] = raw.trim().split(/\s+/);
      const v = rest.join(' ');
      if (/^host$/i.test(k)) on = v.split(/\s+/).includes(asked);
      else if (on && /^hostname$/i.test(k)) host = v;
      else if (on && /^port$/i.test(k)) port = Number(v);
      else if (on && /^user$/i.test(k)) user ??= v;
      else if (on && /^identityfile$/i.test(k)) identity ??= v.replace(/^"|"$/g, '');
      else if (on && /^identitiesonly$/i.test(k)) only = /^yes$/i.test(v);
    }
  }
  debug(`Connecting to ${host} port ${port}.`);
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
  // The keys offered, as ssh does: the one the config names, then (without IdentitiesOnly) its default names, those of
  // the folder of the known hosts given (the tests' ~/.ssh).
  const dir = known ? path.dirname(known) : null;
  const defaults = ['id_rsa', 'id_ecdsa', 'id_ecdsa_sk', 'id_ed25519', 'id_ed25519_sk', 'id_xmss', 'id_dsa'];
  const files = [...(identity ? [identity] : []), ...(only || !dir ? [] : defaults.map((n) => path.join(dir, n)))];
  const slash = (p) => p.split(path.sep).join('/');
  const offered = [...new Set(files)].filter((f) => fs.existsSync(f) && fs.existsSync(`${f}.pub`));
  debug('Authentications that can continue: publickey');
  for (const f of offered) {
    const pub = fs.readFileSync(`${f}.pub`, 'utf8').trim().split(/\s+/)[1];
    const fp = `SHA256:${crypto.createHash('sha256').update(Buffer.from(pub, 'base64')).digest('base64').replace(/=+$/, '')}`;
    debug(`Offering public key: ${slash(f)} ED25519 ${fp} explicit`);
    if (authorized.includes(pub)) {
      debug(`Server accepts key: ${slash(f)} ED25519 ${fp} explicit`);
      process.stderr.write("Hi tester! You've successfully authenticated, but the fake forge does not provide shell access.\n");
      process.exit(1);
    }
    debug('Authentications that can continue: publickey');
  }
  debug('No more authentication methods to try.');
  process.stderr.write(`${user ?? 'git'}@${host}: Permission denied (publickey).\n`);
  process.exit(255);
}

process.stderr.write(`fake-ssh-tools: ${tool} is not played\n`);
process.exit(2);

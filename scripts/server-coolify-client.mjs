// The client of scripts/server-coolify-check.sh (EX-5, ESC-877): what Escouade does with a server reached in https, from
// the host, on the port the container publishes or through the proxy in front of it. Node 24, nothing else.
//
//   node server-coolify-client.mjs owner <seed hex>                  → the line of ESCOUADE_OWNER for that seed
//   node server-coolify-client.mjs probe <https origin>              → what the probe sees (JSON): the certificate's
//        fingerprint (base32 by groups of four, short, hex), its common name and issuer, /.well-known/escouade
//   node server-coolify-client.mjs claim <origin> <version> <seed hex> <fingerprint|public>
//        → the claim by the owner's key; the certificate compared with the fingerprint said (the log's) BEFORE anything
//          is sent, or, `public`, the server's TLS is a proxy's; prints the device's token
//   node server-coolify-client.mjs code <origin> <version> <the log's line>  → the claim by the code; prints the token
//   node server-coolify-client.mjs pair <origin> <code> <name>       → a second device by a pairing code: {id, token}
//   node server-coolify-client.mjs rotate <origin> <token>          → « Renouveler le certificat »: old and new (JSON)
//   node server-coolify-client.mjs call <origin> <version> <token> <cmd> [<args as JSON>]  → the reply (JSON)
//   node server-coolify-client.mjs agent <origin> <version> <token> <repo> <text>  → a project, an agent, a message
//
// The certificates here are a server's own or a local proxy's (Caddy's `tls internal`): Node does not validate them,
// the fingerprint is compared by hand, as Escouade pins it. The keys are fictitious, for a test.
import crypto from 'node:crypto';
import tls from 'node:tls';

process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0';
const [command, ...rest] = process.argv.slice(2);

const B32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
function base32(bytes) {
  let bits = 0;
  let value = 0;
  let out = '';
  for (const b of bytes) {
    value = (value << 8) | b;
    bits += 8;
    while (bits >= 5) {
      out += B32[(value >>> (bits - 5)) & 31];
      bits -= 5;
    }
  }
  if (bits > 0) out += B32[(value << (5 - bits)) & 31];
  return out;
}
const grouped = (s) => s.match(/.{1,4}/g).join('-');
const b64url = (b) => Buffer.from(b).toString('base64url');

function keyOf(seedHex) {
  const seed = Buffer.from(seedHex, 'hex');
  const der = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), seed]);
  const priv = crypto.createPrivateKey({ key: der, format: 'der', type: 'pkcs8' });
  const pub = crypto.createPublicKey(priv).export({ format: 'jwk' }).x;
  return { priv, line: `escouade-owner:ed25519:${pub}` };
}

/** The certificate the origin presents now: its fingerprint (the SHA-256 of its SPKI), as Escouade shows it. */
function seen(origin) {
  const u = new URL(origin);
  return new Promise((resolve, reject) => {
    const s = tls.connect(
      {
        host: u.hostname,
        port: Number(u.port || 443),
        servername: u.hostname === '127.0.0.1' ? undefined : u.hostname,
        rejectUnauthorized: false,
      },
      () => {
        const raw = s.getPeerX509Certificate();
        s.end();
        const spki = raw.publicKey.export({ type: 'spki', format: 'der' });
        const f = crypto.createHash('sha256').update(spki).digest();
        resolve({
          fingerprint: grouped(base32(f)),
          short: grouped(base32(f.subarray(0, 10))),
          hex: f.toString('hex'),
          subject: raw.subject ?? '',
          issuer: raw.issuer ?? '',
        });
      },
    );
    s.on('error', reject);
  });
}

async function probe(origin) {
  const cert = await seen(origin);
  const r = await fetch(`${origin}/.well-known/escouade`);
  return { ...cert, status: r.status, wellKnown: r.ok ? await r.json() : null };
}

function open(origin) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`${origin.replace(/^https:/, 'wss:')}/remote`);
    const queue = [];
    const waiting = [];
    ws.onmessage = (e) => {
      const m = JSON.parse(String(e.data));
      const w = waiting.shift();
      if (w) w(m);
      else queue.push(m);
    };
    ws.onopen = () =>
      resolve({
        send: (m) => ws.send(JSON.stringify(m)),
        next: () =>
          new Promise((r, fail) => {
            if (queue.length) return r(queue.shift());
            const timer = setTimeout(() => fail(new Error('no answer in 60 s')), 60_000);
            waiting.push((m) => {
              clearTimeout(timer);
              r(m);
            });
          }),
        close: () => ws.close(),
      });
    ws.onerror = (e) => reject(new Error(`the WebSocket to ${origin} failed: ${e.message ?? ''}`));
  });
}

async function connected(origin, version, token) {
  const c = await open(origin);
  c.send({ t: 'hello', version, token });
  const first = await c.next();
  if (first.t !== 'welcome') throw new Error(`the handshake was refused: ${JSON.stringify(first)}`);
  let id = 0;
  c.call = async (cmd, args) => {
    const me = ++id;
    c.send({ t: 'call', id: me, cmd, args });
    for (;;) {
      const m = await c.next();
      if (m.t === 'reply' && m.id === me) {
        if (m.error !== undefined) throw new Error(`${cmd}: ${JSON.stringify(m.error)}`);
        return m.ok;
      }
    }
  };
  return c;
}

try {
  if (command === 'owner') {
    console.log(keyOf(rest[0]).line);
  } else if (command === 'probe') {
    console.log(JSON.stringify(await probe(rest[0])));
  } else if (command === 'claim') {
    const [origin, version, seedHex, said] = rest;
    const cert = await seen(origin);
    // Compared before anything is sent: the log's fingerprint, or a proxy's certificate (no own one to pin).
    if (said === 'public') {
      if (cert.subject.includes('escouade-server')) throw new Error(`a server's own certificate behind the proxy: ${cert.subject}`);
    } else if (cert.fingerprint !== said) {
      throw new Error(`the certificate presented (${cert.fingerprint}) is not the one of the log (${said}): nothing sent`);
    }
    const key = keyOf(seedHex);
    const c = await open(origin);
    c.send({ t: 'claim', version, address: origin, name: 'Coolify check', key: key.line });
    const ch = await c.next();
    if (ch.t !== 'claimChallenge') throw new Error(`no challenge: ${JSON.stringify(ch)}`);
    if (said !== 'public' && ch.fingerprint !== cert.hex) throw new Error(`the challenge names another certificate: ${ch.fingerprint}`);
    if (said === 'public' && ch.fingerprint) throw new Error(`behind the proxy, a fingerprint in the challenge: ${ch.fingerprint}`);
    const message = [
      'escouade/claim/v1',
      origin.toLowerCase().replace(/\/$/, ''),
      'run',
      ch.server,
      ch.challenge,
      ch.fingerprint ?? '-',
    ].join('\n');
    const signature = b64url(crypto.sign(null, Buffer.from(message), key.priv));
    c.send({ t: 'proof', challenge: ch.challenge, signature });
    const m = await c.next();
    c.close();
    if (m.t !== 'paired') throw new Error(`the claim was refused: ${JSON.stringify(m)}`);
    console.log(m.token);
  } else if (command === 'code') {
    const [origin, version, line] = rest;
    const [left, right] = line.split('·');
    const code = left.split(':').pop().trim();
    const cert = await seen(origin);
    if (cert.short !== right.trim())
      throw new Error(`the line names ${right.trim()}, the server presents ${cert.short}: the code not sent`);
    const c = await open(origin);
    c.send({ t: 'claim', version, address: origin, name: 'Coolify check', code });
    const m = await c.next();
    c.close();
    if (m.t !== 'paired') throw new Error(`the claim was refused: ${JSON.stringify(m)}`);
    console.log(m.token);
  } else if (command === 'pair') {
    // A second computer, by the code the first one made (Réglages › Appareils, « Créer un code »): its device as JSON.
    const [origin, code, name] = rest;
    const c = await open(origin);
    c.send({ t: 'pair', code, name });
    const m = await c.next();
    c.close();
    if (m.t !== 'paired') throw new Error(`the pairing was refused: ${JSON.stringify(m)}`);
    console.log(JSON.stringify({ id: m.device.id, token: m.token }));
  } else if (command === 'rotate') {
    const [origin, token] = rest;
    const c = await open(origin);
    c.send({ t: 'rotateCertificate', token });
    const m = await c.next();
    c.close();
    if (m.t !== 'certificateRotated') throw new Error(`the rotation was refused: ${JSON.stringify(m)}`);
    console.log(JSON.stringify(m));
  } else if (command === 'call') {
    const [origin, version, token, cmd, args] = rest;
    const c = await connected(origin, version, token);
    console.log(JSON.stringify(await c.call(cmd, JSON.parse(args || '{}'))));
    c.close();
  } else if (command === 'agent') {
    const [origin, version, token, repo, text] = rest;
    const c = await connected(origin, version, token);
    const project = await c.call('create_project', {
      path: repo,
      name: 'coolify-check',
      color: 'oklch(0.72 0.12 48)',
      worktreePerAgent: true,
    });
    const agent = await c.call('create_agent', { projectId: project.id });
    await c.call('send_message', { id: agent.id, text, attachments: [] });
    console.log(JSON.stringify({ project: project.id, agent: agent.id }));
    c.close();
  } else {
    throw new Error('usage: owner | probe | claim | code | call | agent');
  }
  process.exit(0);
} catch (e) {
  console.error(String(e?.message ?? e));
  process.exit(1);
}

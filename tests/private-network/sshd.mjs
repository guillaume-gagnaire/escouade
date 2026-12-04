// The `sshd` of the fake private network (RP-8, ESC-605, docs/PRIVATE-NETWORK.md § 1.1, C1): a git host over SSH on
// 127.0.0.1, written with node:crypto alone (no package, no `sshd` of the system: none on Windows, none needed on Linux).
//
// What it speaks of SSH-2 (RFC 4253, 4252, 4254, 8731, 8709) and nothing more: curve25519-sha256 for the exchange,
// ssh-ed25519 for its host key and the client's, aes128-ctr and hmac-sha2-256 (both are in OpenSSH's defaults), no
// compression; « publickey » for the user `git`, the key the test generated alone; one session channel whose `exec` is
// `git-upload-pack '<repo>'` or `git-receive-pack '<repo>'` of a repository under its root (a clone and a push), anything
// else refused. Never a shell, never a forward.

import { spawn } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

const MSG = {
  DISCONNECT: 1,
  IGNORE: 2,
  UNIMPLEMENTED: 3,
  DEBUG: 4,
  SERVICE_REQUEST: 5,
  SERVICE_ACCEPT: 6,
  EXT_INFO: 7,
  KEXINIT: 20,
  NEWKEYS: 21,
  KEX_ECDH_INIT: 30,
  KEX_ECDH_REPLY: 31,
  USERAUTH_REQUEST: 50,
  USERAUTH_FAILURE: 51,
  USERAUTH_SUCCESS: 52,
  USERAUTH_PK_OK: 60,
  GLOBAL_REQUEST: 80,
  REQUEST_FAILURE: 82,
  CHANNEL_OPEN: 90,
  CHANNEL_OPEN_CONFIRMATION: 91,
  CHANNEL_OPEN_FAILURE: 92,
  CHANNEL_WINDOW_ADJUST: 93,
  CHANNEL_DATA: 94,
  CHANNEL_EXTENDED_DATA: 95,
  CHANNEL_EOF: 96,
  CHANNEL_CLOSE: 97,
  CHANNEL_REQUEST: 98,
  CHANNEL_SUCCESS: 99,
  CHANNEL_FAILURE: 100,
};

const IDENT = 'SSH-2.0-EscouadeFakeSshd_1.0';
const KEX = ['curve25519-sha256', 'curve25519-sha256@libssh.org'];
const HOSTKEY = 'ssh-ed25519';
const CIPHER = 'aes128-ctr';
const MAC = 'hmac-sha2-256';
const WINDOW = 2 * 1024 * 1024;
const MAX_PACKET = 32 * 1024;

// ---------- the wire's types ----------

const u32 = (n) => {
  const b = Buffer.alloc(4);
  b.writeUInt32BE(n >>> 0);
  return b;
};
const str = (s) => {
  const b = Buffer.isBuffer(s) ? s : Buffer.from(s, 'utf8');
  return Buffer.concat([u32(b.length), b]);
};
const byte = (n) => Buffer.from([n]);
const bool = (v) => Buffer.from([v ? 1 : 0]);
/** An mpint of the unsigned big-endian `b`. */
function mpint(b) {
  let i = 0;
  while (i < b.length && b[i] === 0) i++;
  let v = b.subarray(i);
  if (v.length && v[0] & 0x80) v = Buffer.concat([Buffer.from([0]), v]);
  return str(v);
}

/** Reads the wire's types off a payload. */
class Reader {
  constructor(buf) {
    this.buf = buf;
    this.at = 0;
  }
  byte() {
    if (this.at + 1 > this.buf.length) throw new Error('short packet');
    return this.buf[this.at++];
  }
  bool() {
    return this.byte() !== 0;
  }
  u32() {
    if (this.at + 4 > this.buf.length) throw new Error('short packet');
    const n = this.buf.readUInt32BE(this.at);
    this.at += 4;
    return n;
  }
  bytes() {
    const n = this.u32();
    if (this.at + n > this.buf.length) throw new Error('short packet');
    const b = this.buf.subarray(this.at, this.at + n);
    this.at += n;
    return b;
  }
  string() {
    return this.bytes().toString('utf8');
  }
  list() {
    const s = this.string();
    return s ? s.split(',') : [];
  }
}

// ---------- keys ----------

/** The raw 32 bytes of an Ed25519 public key. */
function rawEd25519(publicKey) {
  return Buffer.from(publicKey.export({ format: 'jwk' }).x, 'base64url');
}

/** An Ed25519 public key of its raw 32 bytes. */
function ed25519Of(raw) {
  return crypto.createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: Buffer.from(raw).toString('base64url') }, format: 'jwk' });
}

/** The SSH blob of an Ed25519 public key: string "ssh-ed25519", string raw. */
export function ed25519Blob(raw) {
  return Buffer.concat([str(HOSTKEY), str(raw)]);
}

/** The blob of a line of an `authorized_keys` or a `.pub` (`ssh-ed25519 AAAA… comment`). */
export function blobOfLine(line) {
  const [type, b64] = line.trim().split(/\s+/);
  if (type !== HOSTKEY || !b64) throw new Error(`not an ssh-ed25519 key: ${line.slice(0, 40)}`);
  return Buffer.from(b64, 'base64');
}

/** A host key of its own: the key, and its line for a `known_hosts`. */
export function makeHostKey() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const raw = rawEd25519(publicKey);
  return { privateKey, raw, line: `${HOSTKEY} ${ed25519Blob(raw).toString('base64')}` };
}

// ---------- the transport ----------

/**
 * One connection: the version lines, then binary packets, in clear until NEWKEYS, then aes128-ctr and hmac-sha2-256.
 * `onPayload(payload)` gets each packet's payload in order.
 */
class Transport {
  constructor(socket, onPayload, onIdent) {
    this.socket = socket;
    this.onPayload = onPayload;
    this.onIdent = onIdent;
    this.buf = Buffer.alloc(0);
    this.identSeen = false;
    this.seqIn = 0;
    this.seqOut = 0;
    this.in = null; // { decipher, mac }
    this.out = null; // { cipher, mac }
    this.pendingLen = null; // the first block decrypted, its length read
    this.closed = false;
    socket.on('data', (d) => {
      this.buf = Buffer.concat([this.buf, d]);
      try {
        this.pump();
      } catch (e) {
        this.fail(e);
      }
    });
  }

  fail(e) {
    if (this.closed) return;
    this.closed = true;
    this.socket.destroy();
    if (process.env.FAKE_SSHD_DEBUG) console.error(`fake sshd: ${e?.stack ?? e}`);
  }

  pump() {
    if (!this.identSeen) {
      const nl = this.buf.indexOf('\n');
      if (nl === -1) return;
      const line = this.buf.subarray(0, nl).toString('utf8').replace(/\r$/, '');
      this.buf = this.buf.subarray(nl + 1);
      // Lines before the version are allowed (RFC 4253 § 4.2): only the one that starts with SSH- counts.
      if (!line.startsWith('SSH-')) return this.pump();
      this.identSeen = true;
      this.onIdent(line);
    }
    for (;;) {
      const p = this.in ? this.readSealed() : this.readClear();
      if (!p) return;
      this.seqIn = (this.seqIn + 1) >>> 0;
      this.onPayload(p);
      if (this.closed) return;
    }
  }

  readClear() {
    if (this.buf.length < 4) return null;
    const len = this.buf.readUInt32BE(0);
    if (len > 256 * 1024) throw new Error('packet too long');
    if (this.buf.length < 4 + len) return null;
    const packet = this.buf.subarray(4, 4 + len);
    this.buf = this.buf.subarray(4 + len);
    const pad = packet[0];
    return packet.subarray(1, packet.length - pad);
  }

  readSealed() {
    const { decipher, macKey } = this.in;
    if (this.pendingLen === null) {
      if (this.buf.length < 16) return null;
      this.first = decipher.update(this.buf.subarray(0, 16));
      this.buf = this.buf.subarray(16);
      this.pendingLen = this.first.readUInt32BE(0);
      if (this.pendingLen > 256 * 1024) throw new Error('packet too long');
    }
    const rest = this.pendingLen + 4 - 16;
    if (this.buf.length < rest + 32) return null;
    const tail = rest > 0 ? decipher.update(this.buf.subarray(0, rest)) : Buffer.alloc(0);
    const mac = this.buf.subarray(rest, rest + 32);
    this.buf = this.buf.subarray(rest + 32);
    const clear = Buffer.concat([this.first, tail]);
    const want = crypto.createHmac('sha256', macKey).update(u32(this.seqIn)).update(clear).digest();
    if (!crypto.timingSafeEqual(want, mac)) throw new Error('bad MAC');
    this.pendingLen = null;
    const pad = clear[4];
    return clear.subarray(5, clear.length - pad);
  }

  send(payload) {
    if (this.closed) return;
    const block = this.out ? 16 : 8;
    let pad = block - ((5 + payload.length) % block);
    if (pad < 4) pad += block;
    const packet = Buffer.concat([u32(1 + payload.length + pad), byte(pad), payload, crypto.randomBytes(pad)]);
    if (this.out) {
      const mac = crypto.createHmac('sha256', this.out.macKey).update(u32(this.seqOut)).update(packet).digest();
      this.socket.write(Buffer.concat([this.out.cipher.update(packet), mac]));
    } else {
      this.socket.write(packet);
    }
    this.seqOut = (this.seqOut + 1) >>> 0;
  }
}

// ---------- a connection ----------

/**
 * Serves one client on `socket`: `opts.hostKey` (makeHostKey), `opts.authorized` (the blob of the one key let in),
 * `opts.root` (where the repositories are: `acme/app.git` is `<root>/acme/app.git`), `opts.log(event)`.
 */
function serve(socket, opts) {
  let clientIdent = '';
  let clientKexinit = null;
  let serverKexinit = null;
  let sessionId = null;
  let keys = null; // pending until NEWKEYS
  let user = '';
  let authed = false;
  const channels = new Map();
  let nextId = 0;

  const t = new Transport(socket, onPayload, (line) => (clientIdent = line));
  socket.on('error', () => t.fail('socket error'));
  socket.on('close', () => {
    t.closed = true;
    for (const c of channels.values()) c.child?.kill();
  });
  socket.write(`${IDENT}\r\n`);
  sendKexinit();

  function sendKexinit() {
    serverKexinit = Buffer.concat([
      byte(MSG.KEXINIT),
      crypto.randomBytes(16),
      str(KEX.join(',')),
      str(HOSTKEY),
      str(CIPHER),
      str(CIPHER),
      str(MAC),
      str(MAC),
      str('none'),
      str('none'),
      str(''),
      str(''),
      bool(false),
      u32(0),
    ]);
    t.send(serverKexinit);
  }

  function disconnect(reason) {
    t.send(Buffer.concat([byte(MSG.DISCONNECT), u32(2), str(reason), str('')]));
    t.fail(reason);
  }

  function derive(K, H, letter, len) {
    let out = crypto.createHash('sha256').update(K).update(H).update(letter).update(sessionId).digest();
    while (out.length < len) out = Buffer.concat([out, crypto.createHash('sha256').update(K).update(H).update(out).digest()]);
    return out.subarray(0, len);
  }

  function onPayload(p) {
    const r = new Reader(p);
    const type = r.byte();
    switch (type) {
      case MSG.KEXINIT: {
        clientKexinit = p;
        r.at += 16;
        const kex = r.list();
        const hostKeys = r.list();
        const c2s = r.list();
        const s2c = r.list();
        const m1 = r.list();
        const m2 = r.list();
        if (!kex.some((k) => KEX.includes(k)) || !hostKeys.includes(HOSTKEY)) return disconnect('no common key exchange');
        if (!c2s.includes(CIPHER) || !s2c.includes(CIPHER) || !m1.includes(MAC) || !m2.includes(MAC)) return disconnect('no common cipher');
        return;
      }
      case MSG.KEX_ECDH_INIT: {
        const qc = r.bytes();
        const eph = crypto.generateKeyPairSync('x25519');
        const qs = Buffer.from(eph.publicKey.export({ format: 'jwk' }).x, 'base64url');
        const shared = crypto.diffieHellman({
          privateKey: eph.privateKey,
          publicKey: crypto.createPublicKey({ key: { kty: 'OKP', crv: 'X25519', x: qc.toString('base64url') }, format: 'jwk' }),
        });
        const K = mpint(shared);
        const ks = ed25519Blob(opts.hostKey.raw);
        const H = crypto
          .createHash('sha256')
          .update(Buffer.concat([str(clientIdent), str(IDENT), str(clientKexinit), str(serverKexinit), str(ks), str(qc), str(qs), K]))
          .digest();
        if (!sessionId) sessionId = H;
        const sig = crypto.sign(null, H, opts.hostKey.privateKey);
        t.send(Buffer.concat([byte(MSG.KEX_ECDH_REPLY), str(ks), str(qs), str(Buffer.concat([str(HOSTKEY), str(sig)]))]));
        t.send(byte(MSG.NEWKEYS));
        keys = { K, H };
        // Ours sealed from now on.
        t.out = {
          cipher: crypto.createCipheriv('aes-128-ctr', derive(K, H, 'D', 16), derive(K, H, 'B', 16)),
          macKey: derive(K, H, 'F', 32),
        };
        return;
      }
      case MSG.NEWKEYS: {
        if (!keys) return disconnect('NEWKEYS before the exchange');
        const { K, H } = keys;
        t.in = {
          decipher: crypto.createDecipheriv('aes-128-ctr', derive(K, H, 'C', 16), derive(K, H, 'A', 16)),
          macKey: derive(K, H, 'E', 32),
        };
        keys = null;
        return;
      }
      case MSG.SERVICE_REQUEST: {
        const name = r.string();
        if (name !== 'ssh-userauth') return disconnect(`no service ${name}`);
        t.send(Buffer.concat([byte(MSG.SERVICE_ACCEPT), str(name)]));
        return;
      }
      case MSG.USERAUTH_REQUEST:
        return userauth(r);
      case MSG.GLOBAL_REQUEST: {
        r.string();
        if (r.bool()) t.send(byte(MSG.REQUEST_FAILURE));
        return;
      }
      case MSG.CHANNEL_OPEN:
        return channelOpen(r);
      case MSG.CHANNEL_REQUEST:
        return channelRequest(r);
      case MSG.CHANNEL_DATA: {
        const c = channels.get(r.u32());
        const data = r.bytes();
        if (!c) return;
        c.child?.stdin.write(data);
        c.ourWindow -= data.length;
        if (c.ourWindow < WINDOW / 2) {
          t.send(Buffer.concat([byte(MSG.CHANNEL_WINDOW_ADJUST), u32(c.peer), u32(WINDOW - c.ourWindow)]));
          c.ourWindow = WINDOW;
        }
        return;
      }
      case MSG.CHANNEL_WINDOW_ADJUST: {
        const c = channels.get(r.u32());
        if (!c) return;
        c.peerWindow += r.u32();
        flush(c);
        return;
      }
      case MSG.CHANNEL_EOF: {
        const c = channels.get(r.u32());
        c?.child?.stdin.end();
        return;
      }
      case MSG.CHANNEL_CLOSE: {
        const id = r.u32();
        const c = channels.get(id);
        if (!c) return;
        if (!c.closeSent) t.send(Buffer.concat([byte(MSG.CHANNEL_CLOSE), u32(c.peer)]));
        c.child?.kill();
        channels.delete(id);
        return;
      }
      case MSG.DISCONNECT:
        t.fail('the client left');
        socket.end();
        return;
      case MSG.IGNORE:
      case MSG.DEBUG:
      case MSG.UNIMPLEMENTED:
      case MSG.EXT_INFO:
        return;
      default:
        t.send(Buffer.concat([byte(MSG.UNIMPLEMENTED), u32(t.seqIn - 1)]));
    }
  }

  function userauth(r) {
    user = r.string();
    const service = r.string();
    const method = r.string();
    const failure = () => t.send(Buffer.concat([byte(MSG.USERAUTH_FAILURE), str('publickey'), bool(false)]));
    if (authed) return;
    if (user !== 'git' || service !== 'ssh-connection' || method !== 'publickey') return failure();
    const signed = r.bool();
    const alg = r.string();
    const blob = r.bytes();
    if (alg !== HOSTKEY || !blob.equals(opts.authorized)) {
      opts.log({ event: 'auth-refused', user, alg });
      return failure();
    }
    if (!signed) {
      t.send(Buffer.concat([byte(MSG.USERAUTH_PK_OK), str(alg), str(blob)]));
      return;
    }
    const sigBlob = new Reader(r.bytes());
    const sigAlg = sigBlob.string();
    const sig = sigBlob.bytes();
    const data = Buffer.concat([
      str(sessionId),
      byte(MSG.USERAUTH_REQUEST),
      str(user),
      str(service),
      str('publickey'),
      bool(true),
      str(alg),
      str(blob),
    ]);
    const raw = new Reader(blob);
    raw.string();
    if (sigAlg !== HOSTKEY || !crypto.verify(null, data, ed25519Of(raw.bytes()), sig)) {
      opts.log({ event: 'auth-refused', user, why: 'signature' });
      return failure();
    }
    authed = true;
    opts.log({ event: 'auth', user });
    t.send(byte(MSG.USERAUTH_SUCCESS));
  }

  function channelOpen(r) {
    const kind = r.string();
    const peer = r.u32();
    const peerWindow = r.u32();
    const peerMax = r.u32();
    if (!authed || kind !== 'session') {
      t.send(Buffer.concat([byte(MSG.CHANNEL_OPEN_FAILURE), u32(peer), u32(1), str('only a session'), str('')]));
      return;
    }
    const id = nextId++;
    channels.set(id, { id, peer, peerWindow, peerMax, ourWindow: WINDOW, queue: [], child: null, closeSent: false });
    t.send(Buffer.concat([byte(MSG.CHANNEL_OPEN_CONFIRMATION), u32(peer), u32(id), u32(WINDOW), u32(MAX_PACKET)]));
  }

  function channelRequest(r) {
    const c = channels.get(r.u32());
    const what = r.string();
    const wantReply = r.bool();
    const reply = (ok) => wantReply && c && t.send(Buffer.concat([byte(ok ? MSG.CHANNEL_SUCCESS : MSG.CHANNEL_FAILURE), u32(c.peer)]));
    if (!c) return;
    if (what !== 'exec' || c.child) return reply(false);
    const command = r.string();
    const m = /^(git[- ](upload-pack|receive-pack))\s+'?\/?([A-Za-z0-9._/-]+?)'?$/.exec(command.trim());
    const repo = m && path.resolve(opts.root, m[3]);
    if (!m || !repo.startsWith(path.resolve(opts.root) + path.sep) || !fs.existsSync(repo)) {
      opts.log({ event: 'exec-refused', command });
      reply(false);
      return;
    }
    opts.log({ event: 'exec', command: `git-${m[2]}`, repo: m[3] });
    reply(true);
    const child = spawn('git', [m[2], repo], { stdio: ['pipe', 'pipe', 'pipe'] });
    c.child = child;
    child.stdout.on('data', (d) => queue(c, d, false));
    child.stderr.on('data', (d) => queue(c, d, true));
    child.stdin.on('error', () => {});
    let outs = 2;
    let code = null;
    const done = () => {
      if (outs > 0 || code === null || !channels.has(c.id)) return;
      if (c.queue.length) return void (c.finish = done);
      t.send(Buffer.concat([byte(MSG.CHANNEL_REQUEST), u32(c.peer), str('exit-status'), bool(false), u32(code)]));
      t.send(Buffer.concat([byte(MSG.CHANNEL_EOF), u32(c.peer)]));
      t.send(Buffer.concat([byte(MSG.CHANNEL_CLOSE), u32(c.peer)]));
      c.closeSent = true;
    };
    child.stdout.on('end', () => (outs--, done()));
    child.stderr.on('end', () => (outs--, done()));
    child.on('exit', (n) => ((code = n ?? 1), done()));
    child.on('error', (e) => {
      queue(c, Buffer.from(`fake sshd: ${e.message}\n`), true);
      outs = 0;
      code = 127;
      done();
    });
  }

  function queue(c, data, stderr) {
    c.queue.push({ data, stderr });
    flush(c);
  }

  function flush(c) {
    while (c.queue.length && c.peerWindow > 0) {
      const head = c.queue[0];
      const n = Math.min(head.data.length, c.peerWindow, c.peerMax - 64, MAX_PACKET);
      const part = head.data.subarray(0, n);
      head.data = head.data.subarray(n);
      if (!head.data.length) c.queue.shift();
      c.peerWindow -= n;
      t.send(
        head.stderr
          ? Buffer.concat([byte(MSG.CHANNEL_EXTENDED_DATA), u32(c.peer), u32(1), str(part)])
          : Buffer.concat([byte(MSG.CHANNEL_DATA), u32(c.peer), str(part)]),
      );
    }
    if (!c.queue.length && c.finish) {
      const f = c.finish;
      c.finish = null;
      f();
    }
  }
}

/** The fake `sshd` on 127.0.0.1:`port`: resolves with the server once it listens. */
export function startSshd({ port, hostKey, authorized, root, log = () => {} }) {
  const server = net.createServer((socket) => serve(socket, { hostKey, authorized, root, log }));
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => resolve(server));
  });
}

// What a client of the proxy of the environment sees of the gate (RP-8, ESC-605): `node probe.mjs <host> <port>` sends
// CONNECT <host>:<port> to HTTPS_PROXY, with the token of its address, and prints the answer's status line and its text.
// Exit code 0 when the gate opened the way (200), 1 when it refused, 2 or 3 when it did not answer.
// Copied into the agent's folder by tests/private-network/e2e.mjs: the agent runs it as it runs anything else.

import net from 'node:net';

const [host, port] = process.argv.slice(2);
const proxy = new URL(process.env.HTTPS_PROXY);
const auth = proxy.username
  ? `Proxy-Authorization: Basic ${Buffer.from(`${decodeURIComponent(proxy.username)}:${decodeURIComponent(proxy.password)}`).toString('base64')}\r\n`
  : '';
const s = net.connect(Number(proxy.port), proxy.hostname, () =>
  s.write(`CONNECT ${host}:${port} HTTP/1.1\r\nHost: ${host}:${port}\r\n${auth}\r\n`),
);
let got = Buffer.alloc(0);
s.on('data', (d) => {
  got = Buffer.concat([got, d]);
  const end = got.indexOf('\r\n\r\n');
  if (end === -1) return;
  const head = got.subarray(0, end).toString('latin1');
  const status = head.split('\r\n')[0];
  const length = Number(/content-length: *(\d+)/i.exec(head)?.[1] ?? 0);
  if (got.length < end + 4 + length) return;
  console.log(status);
  console.log(got.subarray(end + 4, end + 4 + length).toString('utf8'));
  s.destroy();
  process.exit(/ 200 /.test(status) ? 0 : 1);
});
s.on('error', (e) => {
  console.log('error', e.message);
  process.exit(2);
});
setTimeout(() => {
  console.log('no answer:', got.toString('utf8'));
  process.exit(3);
}, 30_000);

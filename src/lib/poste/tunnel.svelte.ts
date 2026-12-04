// What the browser's page says of a port of the server (BC-3, ESC-714): there is no relay in the page (the desktop's
// `server_relay` is an SSH forward of its own), so an address of the server's loopback (a test server of an agent, at
// `localhost:5173`) is opened as it is, and the page says how to reach it: « Ouvre un tunnel vers le port 5173 du
// serveur », with the line `ssh -L` to copy (`BrowserTunnel.svelte`).

import { tunnelLine } from '../server-moves.svelte';

/** A port of the server the page asked to reach: its address, its port, the line that opens a tunnel to it. */
export interface TunnelNotice {
  address: string;
  port: number;
  line: string;
}

export const tunnel = $state<{ notice: TunnelNotice | null }>({ notice: null });

/** The tunnel to `port` of the server said, for the address `address`. */
export function sayTunnel(address: string, port: number): void {
  tunnel.notice = { address, port, line: tunnelLine(port) };
}

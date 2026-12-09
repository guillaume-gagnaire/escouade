/**
 * The protocol of the remote API the clients of this build speak (ESC-834, docs/REMOTE.md « Le protocole et ses
 * versions »): the window on a server, the browser's page, the PWA and the phone's app say it in their handshake, and a
 * server takes them by it, whatever their versions of Escouade (shown alone). The same numbers as the core's
 * (`src-tauri/src/remoteapi/proto.rs`: `PROTOCOL`, `MIN_SERVER_PROTOCOL`): `remoteapi_protocol_tests` checks they follow.
 */

/** The protocol this client speaks. */
export const PROTOCOL = 2;

/** The oldest protocol of a server this client still speaks to. */
export const MIN_SERVER_PROTOCOL = 1;

/** Whether a server that says `protocol` in its `welcome` is too old for this client (0 or none: a server of before
 * the protocols, which took it by its version alone). */
export function serverTooOld(protocol: unknown): boolean {
  return typeof protocol === 'number' && protocol > 0 && protocol < MIN_SERVER_PROTOCOL;
}

import type { PluginListenerHandle } from '@capacitor/core';

/**
 * The API the mobile app's Svelte interface sees of its native side and its Rust (`crates/escouade-mobile`, MO-3 and
 * MO-4, `docs/MOBILE.md`): the pairing of a space, its keys kept by the system (Android Keystore, iOS Keychain), its
 * tunnel and local proxy, the screen lock and the biometric lock, the opening of the sealed notifications. The Kotlin
 * (`android/…/EscouadeMobilePlugin.kt`) and Swift (`ios/…/EscouadeMobilePlugin.swift`) sides call the crate through
 * the bindings UniFFI generates; `test/api.test.ts` checks the three sides name the same methods.
 *
 * **No secret reaches the JavaScript (SR1-15, ESC-570)**: the WireGuard key, the device's token and the pairing key
 * stay in the native side, which keeps them in the Keystore or the Keychain (readable after the first unlock, this
 * device only, never backed up). The page passes a space's id; the proxy writes the token in each request. The one
 * exception is the QR code's text, read by the camera and handed over at once, unread, to {@link
 * EscouadeMobilePlugin.readPairing}, before any content of an agent is shown.
 *
 * A failure rejects the promise with `code` one of {@link EscouadeMobileErrorCode} and a message in English.
 */
export interface EscouadeMobilePlugin {
  /** Whether the phone has a screen lock, and which biometry it offers. */
  lockState(): Promise<LockState>;

  /**
   * The system's lock (M3): the fingerprint or the face, the phone's code as a fallback; `reason` says what is about
   * to go. Rejects with `Cancelled` (cancelled or failed: nothing changes, the gesture is made again) or `NoLock`.
   */
  unlock(options: UnlockOptions): Promise<void>;

  /**
   * A pairing begun for `space`: the QR code's text as the camera read it (`qr`), or the address the user typed
   * (`api`, `host:port`, a space reached without the tunnel). Kept in memory until {@link finishPairing}. Resolves with
   * what the page shows (« Ce poste · DESKTOP-7QK2 · Escouade 2.3.0 ») and the code to give. Rejects with
   * `BadPairing` (no QR of Escouade's, or of another version) or `BadConfig`.
   */
  readPairing(options: ReadPairingOptions): Promise<PairingFound>;

  /**
   * The phone's half of the pairing of `space`: a key pair made here, its public half to give with the code. Rejects
   * with `NoLock` when the phone has no screen lock (no pairing without one), `NoSpace` when no pairing was begun.
   */
  pairingKey(options: SpaceOptions): Promise<PairingKey>;

  /**
   * The pairing of `space` ended: the device's token and the pairing key derived from the core's public half, kept
   * with the space's config in the Keystore or the Keychain. Rejects with `BadKey` or `NoSpace`.
   */
  finishPairing(options: FinishPairingOptions): Promise<void>;

  /** Everything of `space` forgotten: its tunnel stopped, its keys and its token removed. Resolves even when none. */
  forgetSpace(options: SpaceOptions): Promise<void>;

  /**
   * Starts the way to a space (its tunnel, or a proxy to its address; one per space, the one running stopped first),
   * from what is kept of it, or of its pairing under way. Resolves at once: the tunnel's first handshake is on its
   * way; {@link tunnelStatus} says `'up'`, and the WebView opens `websocketUrl`. Rejects with `NoSpace`, `BadKey`,
   * `BadConfig`, `Io`.
   */
  startTunnel(options: SpaceOptions): Promise<TunnelStatus>;

  /** Where the way to `space` stands. Rejects with `NoTunnel` when none was started for it. */
  tunnelStatus(options: SpaceOptions): Promise<TunnelStatus>;

  /** Stops the way to `space`: its proxy, its connections, its UDP socket. Resolves even when none runs. */
  stopTunnel(options: SpaceOptions): Promise<void>;

  /**
   * Opens a sealed notification of `space` with its pairing key, against the replay guard's state of that pairing
   * (`''` or left out for the first). Resolves with what it says and the guard's new state, which the app keeps for
   * the next one (it is not a secret). Rejects with `Forged` (altered, or sealed under another key), `Replayed`,
   * `TooOld`, `Malformed`, `UnknownVersion`, `TooLarge`, `BadKey`, `BadGuardState` or `NoSpace`; on a refusal, the
   * state given stays the one to keep.
   */
  openNotification(options: OpenNotificationOptions): Promise<OpenedNotification>;

  /** The crate's version (`escouade-mobile 0.1.0`), for the app's « About ». */
  version(): Promise<{ version: string }>;

  /**
   * The system's dictation, live (M9, MO-11): Android's `SpeechRecognizer` (offline preferred), iOS's speech recognizer
   * (on the device when it supports it), with their partial results. Resolves once it listens: what it hears comes by
   * the `heard` event, its end by `listenEnded`. The audio never reaches Escouade's core. The microphone (and, under iOS,
   * the recognition) is asked the first time. Rejects with `NoDictation` (none on this phone, or refused).
   */
  listen(options: ListenOptions): Promise<void>;

  /** Ends the listening under way: its last words come as `heard`, then `listenEnded`. Resolves even when none. */
  stopListening(): Promise<void>;

  /** What the dictation hears, as it hears it. */
  addListener(eventName: 'heard', listener: (event: Heard) => void): Promise<PluginListenerHandle>;

  /** The dictation ended: stopped, a silence, or an error of the system. */
  addListener(eventName: 'listenEnded', listener: (event: ListenEnded) => void): Promise<PluginListenerHandle>;

  /**
   * The system's dictation (M9, MO-5), on the device when it allows: Android's recognition sheet (offline preferred),
   * iOS's speech recognizer (on the device when it supports it). Resolves with what was heard, to read again before
   * it goes; the audio never reaches Escouade's core. Rejects with `Cancelled` (closed, or nothing heard) or
   * `NoDictation` (none on this phone, or not allowed).
   */
  dictate(options: DictateOptions): Promise<Dictated>;

  /** Ends the dictation under way (iOS: the user touched the microphone again); Android's sheet ends by itself. */
  stopDictation(): Promise<void>;

  /**
   * A file of a request, downloaded, opened by the system's app that reads it (its chooser): written in the app's
   * cache, which the system empties and the app's removal takes with it, never in the phone's files. Rejects with
   * `NoApp` when no app of the phone reads it, `Io` when it cannot be written.
   */
  openFile(options: OpenFileOptions): Promise<void>;

  /**
   * Escouade in the car (CAR-4, docs/CAR.md § 7.4): turns the car mode of a paired space on or off (off by default).
   * On, the CarPlay scene lists the agents of that space that run and calls them, its way held by the car while the
   * app is in the background; `name` is what the car shows of the space, `version` the app's (the core asks for its
   * own). Rejects with `NoSpace` when the space is not paired. A browser has no car.
   */
  setCarMode(options: CarModeOptions): Promise<void>;

  /** Whether the car mode of `space` is on. */
  carMode(options: SpaceOptions): Promise<CarMode>;

  /**
   * What the phone lets the car mode do (ESC-985): a call needs the microphone, and neither Android Auto nor CarPlay
   * asks for it. Asks nothing.
   */
  carAccess(): Promise<CarAccess>;

  /** Asks the phone for the microphone, then (Android 13) for the notifications, those not given yet; what came of it. */
  askCarAccess(): Promise<CarAccess>;

  /** Opens the app's page in the phone's settings, where a right refused for good is given. */
  openAppSettings(): Promise<void>;
}

/** `prompt`: the phone can ask; `denied`: it asks no more, its settings alone give the right. */
export type MicrophoneAccess = 'granted' | 'prompt' | 'denied';

export interface CarAccess {
  microphone: MicrophoneAccess;
  /** Whether the app may notify; always true under iOS, where the car mode has no notification. */
  notifications: boolean;
}

export interface CarModeOptions {
  space: string;
  on: boolean;
  /** The space's name, as the car's list shows it (« Travail »). */
  name: string;
  /** The app's version (`__ESCOUADE_VERSION__`). */
  version: string;
}

export interface CarMode {
  on: boolean;
}

export interface DictateOptions {
  /** The language to hear (`fr-FR`, `en-US`): the app's. */
  lang: string;
}

export interface ListenOptions {
  /** The language to hear (`fr-FR`, `en-US`): the app's. */
  lang: string;
}

/**
 * A phrase under way: `text` is all of it heard so far, and replaces the last `heard` that was not `final`. A `final`
 * one is settled: the next `heard` begins another phrase.
 */
export interface Heard {
  text: string;
  final: boolean;
}

/** Why the dictation ended. */
export type ListenEndReason = 'stopped' | 'silence' | 'error';

export interface ListenEnded {
  reason: ListenEndReason;
}

export interface Dictated {
  text: string;
}

export interface OpenFileOptions {
  /** Its name (its extension tells the system what it is). */
  name: string;
  mediaType: string;
  /** Its bytes, in base64. */
  data: string;
}

/** The biometry the phone offers: `none` leaves its code alone. */
export type Biometry = 'face' | 'fingerprint' | 'none';

export interface LockState {
  /** A screen lock is set (a code, a pattern, a password): without it, no pairing. */
  screenLock: boolean;
  biometry: Biometry;
}

export interface UnlockOptions {
  /** What is about to go, as the system's sheet says it (« Autoriser la commande de tests-e2e ? · Escouade »). */
  reason: string;
}

export interface SpaceOptions {
  /** The space's id, as the app knows it (one tunnel per space). */
  space: string;
}

export interface ReadPairingOptions {
  space: string;
  /** The QR code's text, as the camera read it: handed over unread. */
  qr?: string;
  /** Or the address typed (`host:port`): a space reached without the tunnel. */
  api?: string;
}

/** How a space is reached: its WireGuard tunnel (a QR code), or its address (Tailscale's, a test's). */
export type SpaceKind = 'tunnel' | 'direct';

export interface PairingFound {
  kind: SpaceKind;
  /** The machine (`DESKTOP-7QK2`), for a QR code. */
  name?: string;
  /** This computer, not a server. */
  here?: boolean;
  /** Escouade's version on it. */
  version?: string;
  /** The pairing code a QR code holds (used once, at once). */
  code?: string;
  /** When the QR code ends (ms). */
  expiresAt?: number;
  /** Where the phone reaches it (`host:port`). */
  endpoint?: string;
  /** The short fingerprint of its own certificate (`AB3D-EF5G-HJ6K-MN7P`), when it serves one (ESC-874). */
  fingerprint?: string;
}

export interface PairingKey {
  /** The phone's public half (X25519, base64): given with the code. */
  publicKey: string;
}

export interface FinishPairingOptions {
  space: string;
  /** The core's public half (`Paired.key`). */
  coreKey: string;
}

/**
 * - `connecting`: no handshake yet, or the last one expired (WireGuard tries again every 5 s);
 * - `up`: a handshake under 3 minutes old (or the address's proxy listens), the API is reachable;
 * - `stopped`: by {@link EscouadeMobilePlugin.stopTunnel};
 * - `failed`: the engine stopped on an error of the system (`error`).
 */
export type TunnelState = 'connecting' | 'up' | 'stopped' | 'failed';

export interface TunnelStatus {
  space: string;
  state: TunnelState;
  /**
   * The local proxy, its secret included: `http://127.0.0.1:<port>/<secret>`. The proxy forwards only a request
   * whose path starts with the secret, takes it out (another app of the phone does not know it) and writes the
   * device's token.
   */
  proxyUrl: string;
  /** The remote API's WebSocket through the proxy: `ws://127.0.0.1:<port>/<secret>/remote`. */
  websocketUrl: string;
  /** Seconds since the last handshake, when there is a session. */
  lastHandshakeSecs?: number;
  /** Bytes of data sent and received in the tunnel. */
  txBytes: number;
  rxBytes: number;
  /** Connections to the proxy open now. */
  connections: number;
  /** The error that stopped the engine, when `state` is `failed`. */
  error?: string;
  /** In a browser alone (the e2e, `npm run dev`), which has no proxy: the token the page gives in its handshake. */
  token?: string;
}

export interface OpenNotificationOptions {
  space: string;
  /** The sealed text, as the push brought it. */
  sealed: string;
  /** The replay guard's state kept from the last notification of this pairing; `''` or left out for the first. */
  guardState?: string;
}

export interface OpenedNotification {
  /** From 1, increasing for each pairing. */
  seq: number;
  /** When the core sealed it, in Unix seconds. */
  at: number;
  /** What it is about (`permission`, `question`, `inbox`…). */
  kind: string;
  title: string;
  body: string;
  /** What touching it reopens, when there is one. */
  target?: string;
  /** The replay guard's new state: keep it for the next notification of this pairing. */
  guardState: string;
}

/**
 * The `code` of a rejected promise: the crate's error (`MobileError`), then the plugin's own: `NoTunnel`, `NoSpace`
 * (nothing kept of that space), `NoLock` (no screen lock), `Cancelled` (the lock or the dictation cancelled or failed),
 * `BadPairing` (not a QR code of Escouade's pairing), `NoDictation` (no dictation on this phone, or the microphone refused), `NoApp` (no app opens
 * that file).
 */
export type EscouadeMobileErrorCode =
  | 'BadKey'
  | 'BadConfig'
  | 'Io'
  | 'TooLarge'
  | 'Malformed'
  | 'UnknownVersion'
  | 'Forged'
  | 'Replayed'
  | 'TooOld'
  | 'BadGuardState'
  | 'NoTunnel'
  | 'NoSpace'
  | 'NoLock'
  | 'Cancelled'
  | 'BadPairing'
  | 'NoDictation'
  | 'NoApp';

/** The QR code's marker and version (`src-tauri/src/phone/mod.rs`, `QR_VERSION`). */
export const QR_VERSION = 'pair/1';

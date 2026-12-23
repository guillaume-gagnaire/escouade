# Escouade's mobile app

MO-1 of [`docs/MOBILE.md`](../../docs/MOBILE.md) (§ 3.14): the phone's app in **Capacitor 8** (Android, iOS), around
the app's Svelte interface. Direction B, « le fil » (`design/mobile-2-3/`).

- **Shared, never copied**: the page imports the app's interface where it is, as `$shared` (`src/` of the repository):
  its tokens (`app.css`), its icons, its texts in French and English (the `mobile` zone of `src/lib/i18n`), the plate
  of a space, and its transport to the core (`src/lib/transport.ts`, the WebSocket of the remote API). What exists on
  the phone alone lives here: its shell (`src/App.svelte`, `src/components/`), its spaces (`src/lib/phone-spaces.svelte.ts`,
  one `RemoteTransport` per space), its tabs and the system's back (`src/lib/nav.svelte.ts`), its Kanban (MO-7:
  `src/lib/board.svelte.ts`, read by `board_glance`, its gestures under the lock of `src/lib/lock.ts`), its appearance
  and Capacitor (`src/lib/appearance.ts`, `src/lib/native.ts`), its tokens (`src/mobile.css`).
- **What waits, and answering it** (MO-5, `docs/MOBILE.md` § 3.15): the thread of « À toi » (`src/lib/thread.ts`, pure; `src/lib/feed.svelte.ts`, its steady order and its dots), each space's box read with its glance (`phone-spaces.svelte.ts`), the lines unfolded on the spot (`StopFold`, `AskFold`, `ViewFold`), the gestures through each space's own connection, under the lock when they make an agent act (`src/lib/act.ts`), the conversation (`Talk.svelte`), the system's dictation and the photos (`src/lib/voice.ts`), what is kept offline (`src/lib/kept.ts`: the glance without what an agent asks, the drafts).
- **The spaces**: MO-4 pairs them by QR code. Until then, a space is given to the page by the e2e
  (`window.__ESCOUADE_SPACES__`) or by `npm run dev:server`; the app on a phone opens on « Escouade sur ce téléphone ».
- **The native projects** (`android/`, `ios/`) are Capacitor's, made by `cap add`, then: R8 and the shrinking of the
  resources in release; no backup of the app's data; cleartext allowed to `127.0.0.1` alone (the tunnel's proxy of MO-3);
  portrait; iPhone only (M10). Capacitor by SwiftPM under iOS, no CocoaPods.

## Building

`npm ci` at the repository's root (Svelte, Vite and the fonts are its own), then here:

```sh
npm ci
npm run build                  # the page, in dist/
npx cap sync                   # the page into android/ and ios/
cd android && ./gradlew assembleRelease bundleRelease   # Java 21: the APK and the AAB, R8, unsigned
```

The iOS app for the simulator is built under macOS with Xcode (`xcodebuild … -sdk iphonesimulator`,
`ARCHS=arm64`, `CODE_SIGNING_ALLOWED=NO`): the plugin's XCFramework has only the arm64 simulator slice. The CI's `mobile-app-android` and `mobile-app-ios` jobs do both when the app or `src/`
changes. Nothing is signed nor published: no account, no key (MO-8 does that).

## Trying it

```sh
cargo build --bin escouade-server                       # in src-tauri/
ESCOUADE_PORT_BASE=4170 npm run dev:server -- --demo    # the page on base + 1, on a local escouade-server
```

`--demo` makes agents stopped on a permission, a command of thirty lines, a question and a plan, and a request of the box
with its renders and its PDF (the fake `claude` of the tests): the page opens on « À toi » with all of them; and a project
whose Kanban (MO-7) has two tickets to test and one to do: `#kanban` at the end of the page's address opens that tab. The
« + » (MO-10) clones `https://git.example.test/acme/portail-v2.git` (a repository of the script's, by an `insteadOf` of
the server's: `ESCOUADE_CLONE_CONFIG`, a build of development's alone), and `…/secret.git` fails for want of access;
« Un dossier du serveur » opens on the server's `~/projets`, a folder of the script's (`ESCOUADE_BROWSE_HOME`).
`?voiture` (a build of development's alone) makes the page a phone's for the car mode (ESC-80): « Réglages », a space, « Mode voiture »; `?voiture=sans-micro`, one whose user refuses the microphone (ESC-985). `#settings` opens « Réglages » (ESC-835). `#nouveau-ticket` opens « Nouveau ticket » (MO-11): a browser has no dictation of the phone's, so what was said is typed
in its field (the e2e speak through `window.__ESCOUADE_SAY__`). The
server's API refuses a browser page's Origin on the loopback (it takes the WebView's through the phone's tunnel alone,
MO-2): a forward of the script stands for the tunnel and takes the page's Origin off.

## Tests

- **Vitest**, with the app's: `npx vitest run apps/mobile` from the root.
- **e2e**, at 360 × 780 (an Android) and 430 × 932 (an iPhone), in Chromium, against an `escouade-server` of each test
  (`e2e/harness.ts`): `npx playwright test -c apps/mobile/e2e/playwright.config.ts` from the root, after
  `cargo build --bin escouade-server`. `ESCOUADE_MOBILE_SHOTS=1` writes the captures in `design/mobile-2-3/app/`.

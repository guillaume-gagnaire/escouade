// The phone's app (MO-1): the app's tokens (src/app.css) then the phone's, the system's theme, language and safe areas,
// a connection to each space paired, the back of the system, and the shell.
import { mount } from 'svelte';
import '$shared/app.css';
import './mobile.css';
import { applyTheme } from '$shared/lib/theme';
import App from './App.svelte';
import { applyAppearance, followSystemTheme, systemTheme } from './lib/appearance';
import { checkCar } from './lib/car.svelte';
import { barsFor, onBackButton, onForeground, platformOf } from './lib/native';
import { forgetFiles } from './lib/act';
import { back, followHistory, goLine, goTab, lineOf, openSheet, openTalk, tabOf, talkOf } from './lib/nav.svelte';
import { allSpaces } from './lib/paired';
import { onSpacesChanged } from './lib/pairing.svelte';
import { pauseSpaces, phone, resumeSpaces, startSpaces } from './lib/phone-spaces.svelte';
import { startPwa } from './lib/pwa/client.svelte';
import { watchInstall } from './lib/pwa/install.svelte';
import { followNotices } from './lib/pwa/push.svelte';
import { pwa } from './lib/pwa/mode';
import { watchNetwork } from './lib/pwa/network.svelte';

const platform = platformOf();
const theme = systemTheme();
applyAppearance(theme, platform);
barsFor(theme);
followSystemTheme((next) => {
  applyAppearance(next, platform);
  barsFor(next);
});
// The views over every space take Escouade's teal (src/lib/theme.ts), as « Partout » on the desktop.
applyTheme(null);

if (pwa) {
  // The PWA (ESC-5): its one server, by the browser's key; its shell offline, its offer to install.
  watchNetwork();
  watchInstall();
  // A notification touched while the app is open (ESC-6): the worker says what it opens.
  followNotices();
  void startPwa();
} else {
  startSpaces(allSpaces());
  // A space paired or removed (MO-4): the connections opened again.
  onSpacesChanged(() => startSpaces(allSpaces()));
}
// In the background, no connection, and nothing of a request kept in memory (M13).
onForeground((active) => {
  if (active) {
    resumeSpaces();
    void checkCar(phone.spaces); // the microphone may have been given, or taken back, in the phone's settings
  } else {
    pauseSpaces();
    forgetFiles();
  }
});

const asked = tabOf(location.hash);
if (asked) goTab(asked);
// A notification touched with the app closed (ESC-6): /m/#agent/<project>/<agent>, its conversation opened.
const talk = pwa ? talkOf(location.hash) : null;
if (talk) openTalk('server', talk);
// Or /m/#inbox/<line>: a request to enter a team, unfolded in « À toi » (MT-6). The address answers nothing.
const line = pwa ? lineOf(location.hash) : null;
if (line) goLine('server', line);
// `#nouveau-ticket`: « Nouveau ticket » opened at once (MO-11), the way to try it in development.
if (location.hash === '#nouveau-ticket') openSheet('ticket');
onBackButton(back);
followHistory();

mount(App, { target: document.getElementById('app')! });

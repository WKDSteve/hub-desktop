// The entry of the hub's page: reads the pairing code, builds the app state and mounts the Svelte app.

import { mount } from 'svelte';
import { t } from './lib/i18n.svelte';
import './app.css';
import App from './App.svelte';
import { Hub } from './lib/api';
import { addressView, followAddress } from './lib/address';
import { App as AppState, realClock } from './lib/app.svelte';
import { UpdateChecker } from './lib/updates';
import { takePairingCode } from 'appkit-ui/pair';
import { installTooltips } from 'appkit-ui/tooltip';

/** `localStorage` for the once-a-day limit of the update check; a profile that blocks it checks without the limit. */
function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

// The code leaves the address bar before anything else happens; the area the address names stays (lib/address.ts).
const code = takePairingCode(window.location, window.history, undefined, { keepRoute: true });

const state = new AppState(
  new Hub((input, init) => window.fetch(input, init)),
  window.sessionStorage,
  realClock,
  null,
  new UpdateChecker((input, init) => window.fetch(input, init), storage()),
);
// The page opens at the area its address names (a reload, a link with `#view=`).
state.tab = addressView(window.location.hash);
const address = followAddress(window, (view) => (state.tab = view));
installTooltips(document, window, { regionLabel: () => t('Hints') });
mount(App, { target: document.getElementById('app') as HTMLElement, props: { app: state, address, code } });

// A link from `hub-desktop link` pasted into a tab that is already open changes only the fragment: no reload.
window.addEventListener('hashchange', () => {
  const later = takePairingCode(window.location, window.history, undefined, { keepRoute: true });
  if (later) void state.start(later);
  // With the code gone the address is the page's again: it names the area in front, and nothing else.
  address.show(state.tab);
});

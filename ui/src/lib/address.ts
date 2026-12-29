// The area in front lives in the address: `#view=testing`. A reload opens the same area, Back and Forward walk the
// areas that were open, and the address can be copied. The format is the kit's (`appkit-ui/route`): parts `key=value`
// in the fragment, which never reaches a server.
//
// The area the page starts with (Apps) is not written: a hub that was just opened has an empty address. An area the
// page does not show right now (Testing without an export folder) stays in the address: the page shows Apps until
// there is something to show, and then the area that was asked for.

import { hasPairing, readRoute, routeHash } from 'appkit-ui/route';
import type { Tab } from './tabs';

/** The areas an address may name (the `Tab` of tabs.ts). */
const VIEWS: readonly Tab[] = ['apps', 'testing', 'options', 'about'];
/** The area of an address that names none. */
export const START_VIEW: Tab = 'apps';

/** The area a fragment names; the start for none, for one the page does not know, and for a broken fragment. */
export function addressView(hash: string): Tab {
  const named = readRoute(hash)['view'];
  return VIEWS.find((view) => view === named) ?? START_VIEW;
}

/** The fragment that names `view`, empty for the start. The area is all the address of this page holds. */
export function viewHash(view: Tab): string {
  return routeHash(view === START_VIEW ? {} : { view });
}

/** How an address changes: a new entry of the history (the person went somewhere), or the same entry put right. */
export interface AddressStep {
  hash: string;
  how: 'push' | 'replace';
}

/**
 * What to do with the address `hash` so that it names `view`: nothing (null), a new entry when the area changes, or
 * the same entry rewritten when the address named this area already in another form (an area nobody knows, a part
 * that is not the area).
 */
export function addressStep(hash: string, view: Tab): AddressStep | null {
  const want = viewHash(view);
  if (want === hash) return null;
  return { hash: want, how: addressView(hash) === view ? 'replace' : 'push' };
}

/** The parts of a window the address needs. */
export interface AddressWindow {
  readonly location: { readonly hash: string; readonly pathname: string; readonly search: string };
  readonly history: {
    readonly state: unknown;
    pushState(data: unknown, unused: string, url: string): void;
    replaceState(data: unknown, unused: string, url: string): void;
  };
  addEventListener(type: 'popstate' | 'hashchange', listener: () => void): void;
  removeEventListener(type: 'popstate' | 'hashchange', listener: () => void): void;
}

/** The address of a page, kept in step with the area in front. */
export interface Address {
  /**
   * The area in front is `view`: the address follows (a new entry of the history when the area changed). An address
   * that still carries a pairing code is left alone: the code is taken out first (`takePairingCode` of the entry).
   */
  show(view: Tab): void;
  /** Stop listening. */
  stop(): void;
}

/**
 * Follow the address of `win`: `onView` hears the area whenever the address changes without the page having written it
 * (Back, Forward, a link pasted into the tab, the address edited by hand). An address that names the area in another
 * form than the page writes it (an area nobody knows) is put right in the same entry.
 */
export function followAddress(win: AddressWindow, onView: (view: Tab) => void): Address {
  const address: Address = {
    show(view) {
      if (hasPairing(win.location.hash)) return;
      const step = addressStep(win.location.hash, view);
      if (step === null) return;
      const url = `${win.location.pathname}${win.location.search}${step.hash}`;
      try {
        if (step.how === 'push') win.history.pushState(win.history.state, '', url);
        else win.history.replaceState(win.history.state, '', url);
      } catch {
        // A page that may not write its history (a sandboxed frame) still works: the address names less.
      }
    },
    stop() {
      win.removeEventListener('popstate', read);
      win.removeEventListener('hashchange', read);
    },
  };
  const read = (): void => {
    const view = addressView(win.location.hash);
    onView(view);
    // The page may show this area already: then nothing of it changes, and the address is put right here.
    address.show(view);
  };
  win.addEventListener('popstate', read);
  win.addEventListener('hashchange', read);
  return address;
}

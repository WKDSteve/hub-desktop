// The area in front lives in the address: `#view=testing`. A reload opens the same area, Back and Forward walk the
// areas that were open, and the address can be copied. The format is the kit's (`appkit-ui/route`): parts `key=value`
// in the fragment, which never reaches a server.
//
// The area the page starts with (Apps) is not written: a hub that was just opened has an empty address. An area the
// page does not show right now (Testing without an export folder) stays in the address: the page shows Apps until
// there is something to show, and then the area that was asked for.

import { readRoute, routeHash } from 'appkit-ui/route';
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

/** The fragment `hash` with its area set to `view`; the other parts of the route stay. Empty when nothing is left. */
export function withView(hash: string, view: Tab): string {
  const { view: _old, ...rest } = readRoute(hash);
  return routeHash(view === START_VIEW ? rest : { view, ...rest });
}

/** How an address changes: a new entry of the history (the person went somewhere), or the same entry put right. */
export interface AddressStep {
  hash: string;
  how: 'push' | 'replace';
}

/**
 * What to do with the address `hash` so that it names `view`: nothing (null), a new entry when the area changes, or
 * the same entry rewritten when the address named this area already but not in the kit's form (an area nobody knows,
 * a part that is no route).
 */
export function addressStep(hash: string, view: Tab): AddressStep | null {
  const want = withView(hash, view);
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
  /** The area in front is `view`: the address follows (a new entry of the history when the area changed). */
  show(view: Tab): void;
  /** Stop listening. */
  stop(): void;
}

/**
 * Follow the address of `win`: `onView` hears the area whenever the address changes without the page having written it
 * (Back, Forward, a link pasted into the tab, the address edited by hand).
 */
export function followAddress(win: AddressWindow, onView: (view: Tab) => void): Address {
  const read = (): void => onView(addressView(win.location.hash));
  win.addEventListener('popstate', read);
  win.addEventListener('hashchange', read);
  return {
    show(view) {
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
}

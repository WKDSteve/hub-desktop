import { describe, expect, it } from 'vitest';
import { addressStep, addressView, type AddressWindow, followAddress, viewHash } from './address';
import type { Tab } from './tabs';

describe('addressView', () => {
  it('reads the area of a fragment', () => {
    expect(addressView('#view=testing')).toBe('testing');
    expect(addressView('view=testing')).toBe('testing');
    expect(addressView('#other=1&view=testing')).toBe('testing');
  });

  it('is the start for no area, an unknown one and a broken fragment', () => {
    for (const hash of ['', '#', '#view=', '#view=nowhere', '#view', '#view=%E0%A4%A', '#VIEW=testing', '#view=Testing']) {
      expect(addressView(hash), hash).toBe('apps');
    }
  });

  it('is the start for the options and About, which were areas once and are a float now', () => {
    expect(addressView('#view=options')).toBe('apps');
    expect(addressView('#view=about')).toBe('apps');
  });

  it('takes the first area of two and never a name of Object', () => {
    expect(addressView('#view=testing&view=apps')).toBe('testing');
    expect(addressView('#view=constructor')).toBe('apps');
    expect(addressView('#view=__proto__')).toBe('apps');
  });
});

describe('viewHash', () => {
  it('writes the area and leaves the start out', () => {
    expect(viewHash('testing')).toBe('#view=testing');
    expect(viewHash('apps')).toBe('');
  });
});

describe('addressStep', () => {
  it('is nothing when the address names the area already', () => {
    expect(addressStep('', 'apps')).toBeNull();
    expect(addressStep('#view=testing', 'testing')).toBeNull();
  });

  it('is a new entry when the area changes', () => {
    expect(addressStep('', 'testing')).toEqual({ hash: '#view=testing', how: 'push' });
    expect(addressStep('#view=testing', 'apps')).toEqual({ hash: '', how: 'push' });
  });

  it('puts an address right in place when it names the same area in another form', () => {
    expect(addressStep('#view=nowhere', 'apps')).toEqual({ hash: '', how: 'replace' });
    expect(addressStep('#view=testing&junk', 'testing')).toEqual({ hash: '#view=testing', how: 'replace' });
    // A part of another page's route does not stay: the address of this page holds its area and nothing else.
    expect(addressStep('#view=testing&foo=bar', 'testing')).toEqual({ hash: '#view=testing', how: 'replace' });
    expect(addressStep('#foo=bar', 'apps')).toEqual({ hash: '', how: 'replace' });
  });
});

/** A window whose history is a list of fragments. */
function fakeWindow(hash = ''): AddressWindow & { entries: string[]; at: number; go(to: number): void; listeners: number } {
  const listeners = new Map<string, Set<() => void>>();
  const win = {
    entries: [hash],
    at: 0,
    location: {
      pathname: '/',
      search: '',
      get hash() {
        return win.entries[win.at] ?? '';
      },
    },
    history: {
      state: null,
      pushState(_data: unknown, _unused: string, url: string) {
        win.entries.splice(win.at + 1, Infinity, url.slice(1));
        win.at += 1;
      },
      replaceState(_data: unknown, _unused: string, url: string) {
        win.entries[win.at] = url.slice(1);
      },
    },
    addEventListener(type: string, listener: () => void) {
      listeners.set(type, (listeners.get(type) ?? new Set()).add(listener));
    },
    removeEventListener(type: string, listener: () => void) {
      listeners.get(type)?.delete(listener);
    },
    /** Back or Forward: the browser moves and says so. */
    go(to: number) {
      win.at = to;
      for (const listener of listeners.get('popstate') ?? []) listener();
    },
    get listeners() {
      return [...listeners.values()].reduce((sum, set) => sum + set.size, 0);
    },
  };
  return win;
}

describe('followAddress', () => {
  it('writes one entry per area and none for the same area twice', () => {
    const win = fakeWindow();
    const address = followAddress(win, () => undefined);
    address.show('testing');
    address.show('testing');
    address.show('apps');
    expect(win.entries).toEqual(['', '#view=testing', '']);
  });

  it('tells the page the area of Back and Forward, and writes no entry for it', () => {
    const win = fakeWindow();
    const heard: Tab[] = [];
    const address = followAddress(win, (view) => {
      heard.push(view);
      // The page then says what is in front, as its effect does.
      address.show(view);
    });
    address.show('testing');
    address.show('apps');
    win.go(1);
    win.go(0);
    win.go(2);
    expect(heard).toEqual(['testing', 'apps', 'apps']);
    expect(win.entries).toEqual(['', '#view=testing', '']);
  });

  it('puts an unknown area right without a new entry', () => {
    const win = fakeWindow('#view=nowhere');
    const address = followAddress(win, () => undefined);
    address.show(addressView(win.location.hash));
    expect(win.entries).toEqual(['']);
  });

  it('puts an address right that names the area in front in another form: the page hears nothing new', () => {
    const win = fakeWindow();
    // The page shows Apps and stays there: its effect has nothing to run for.
    followAddress(win, () => undefined);
    win.entries[0] = '#view=nowhere';
    win.go(0);
    expect(win.entries).toEqual(['']);
  });

  it('leaves an address with a pairing code alone until the code is taken out', () => {
    const pair = `#pair=${'a'.repeat(32)}`;
    const win = fakeWindow();
    const heard: Tab[] = [];
    const address = followAddress(win, (view) => heard.push(view));
    // A pairing link pasted into the tab: the page hears the area, and its effect says what is in front now.
    win.entries[0] = `${pair}&view=testing`;
    win.go(0);
    address.show('testing');
    expect(heard).toEqual(['testing']);
    expect(win.entries).toEqual([`${pair}&view=testing`]);
    // The entry takes the code out (keepRoute) and says the area again.
    win.entries[0] = '#view=testing';
    address.show('testing');
    expect(win.entries).toEqual(['#view=testing']);
  });

  it('keeps working when the history may not be written', () => {
    const win = fakeWindow();
    win.history.pushState = () => {
      throw new Error('SecurityError');
    };
    const address = followAddress(win, () => undefined);
    expect(() => address.show('testing')).not.toThrow();
  });

  it('stops listening', () => {
    const win = fakeWindow();
    const address = followAddress(win, () => undefined);
    expect(win.listeners).toBe(2);
    address.stop();
    expect(win.listeners).toBe(0);
  });
});

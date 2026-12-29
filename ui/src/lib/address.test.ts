import { describe, expect, it } from 'vitest';
import { addressStep, addressView, type AddressWindow, followAddress, withView } from './address';
import type { Tab } from './tabs';

describe('addressView', () => {
  it('reads the area of a fragment', () => {
    expect(addressView('#view=testing')).toBe('testing');
    expect(addressView('view=options')).toBe('options');
    expect(addressView('#other=1&view=about')).toBe('about');
  });

  it('is the start for no area, an unknown one and a broken fragment', () => {
    for (const hash of ['', '#', '#view=', '#view=nowhere', '#view', '#view=%E0%A4%A', '#VIEW=testing', '#view=Testing']) {
      expect(addressView(hash), hash).toBe('apps');
    }
  });

  it('takes the first area of two and never a name of Object', () => {
    expect(addressView('#view=options&view=about')).toBe('options');
    expect(addressView('#view=constructor')).toBe('apps');
    expect(addressView('#view=__proto__')).toBe('apps');
  });
});

describe('withView', () => {
  it('writes the area and leaves the start out', () => {
    expect(withView('', 'testing')).toBe('#view=testing');
    expect(withView('#view=testing', 'apps')).toBe('');
    expect(withView('#view=testing', 'about')).toBe('#view=about');
  });

  it('keeps the other parts of the route', () => {
    expect(withView('#app=tasks', 'options')).toBe('#view=options&app=tasks');
    expect(withView('#view=options&app=tasks', 'apps')).toBe('#app=tasks');
  });

  it('never writes the pairing code back', () => {
    expect(withView(`#pair=${'a'.repeat(32)}&view=testing`, 'options')).toBe('#view=options');
  });
});

describe('addressStep', () => {
  it('is nothing when the address names the area already', () => {
    expect(addressStep('', 'apps')).toBeNull();
    expect(addressStep('#view=testing', 'testing')).toBeNull();
  });

  it('is a new entry when the area changes', () => {
    expect(addressStep('', 'options')).toEqual({ hash: '#view=options', how: 'push' });
    expect(addressStep('#view=options', 'apps')).toEqual({ hash: '', how: 'push' });
  });

  it('puts an address right in place when it names the same area in another form', () => {
    expect(addressStep('#view=nowhere', 'apps')).toEqual({ hash: '', how: 'replace' });
    expect(addressStep('#view=about&junk', 'about')).toEqual({ hash: '#view=about', how: 'replace' });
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
    address.show('options');
    address.show('options');
    address.show('about');
    expect(win.entries).toEqual(['', '#view=options', '#view=about']);
  });

  it('tells the page the area of Back and Forward, and writes no entry for it', () => {
    const win = fakeWindow();
    const heard: Tab[] = [];
    const address = followAddress(win, (view) => {
      heard.push(view);
      // The page then says what is in front, as its effect does.
      address.show(view);
    });
    address.show('options');
    address.show('about');
    win.go(1);
    win.go(0);
    win.go(2);
    expect(heard).toEqual(['options', 'apps', 'about']);
    expect(win.entries).toEqual(['', '#view=options', '#view=about']);
  });

  it('puts an unknown area right without a new entry', () => {
    const win = fakeWindow('#view=nowhere');
    const address = followAddress(win, () => undefined);
    address.show(addressView(win.location.hash));
    expect(win.entries).toEqual(['']);
  });

  it('keeps working when the history may not be written', () => {
    const win = fakeWindow();
    win.history.pushState = () => {
      throw new Error('SecurityError');
    };
    const address = followAddress(win, () => undefined);
    expect(() => address.show('options')).not.toThrow();
  });

  it('stops listening', () => {
    const win = fakeWindow();
    const address = followAddress(win, () => undefined);
    expect(win.listeners).toBe(2);
    address.stop();
    expect(win.listeners).toBe(0);
  });
});

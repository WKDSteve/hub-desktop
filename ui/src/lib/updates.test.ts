import { describe, expect, it } from 'vitest';
import type { HubApp } from './api';
import { App, type TokenStore } from './app.svelte';
import {
  askable,
  buildOfRelease,
  DAY_MS,
  differs,
  due,
  isNewer,
  newestTag,
  releasesOrigin,
  releasesUrl,
  releaseUrl,
  selfApp,
  stateOf,
  stateOfApp,
  UpdateChecker,
  versionOf,
  type Memory,
} from './updates';

function app(over: Partial<HubApp> = {}): HubApp {
  return {
    id: 'tasks',
    name: 'Tasks',
    summary: '',
    status: 'available',
    installed: true,
    native: true,
    web: false,
    default_mode: 'native',
    run: 'running',
    setup: null,
    stoppable: true,
    build: '9f3b7ba',
    install: { hint: 'release', page: null, file: null },
    repo: { owner: 'WKDSteve', name: 'tasks-desktop', private: false },
    ...over,
  };
}

const release = (name: unknown) => JSON.stringify({ name, tag_name: 'latest', assets: [] });

describe('buildOfRelease', () => {
  it('takes the short commit id out of the title of the rolling release', () => {
    expect(buildOfRelease({ name: 'Rolling build (9f3b7ba)' })).toBe('9f3b7ba');
    expect(buildOfRelease({ name: `Rolling build (${'a'.repeat(40)})` })).toBe('a'.repeat(40));
  });

  it('knows nothing of any other form', () => {
    for (const doc of [
      null,
      'Rolling build (9f3b7ba)',
      [],
      {},
      { name: 7 },
      { name: '' },
      { name: 'v1.2.3' },
      { tag_name: 'latest' },
      { name: 'Rolling build (9F3B7BA)' },
      { name: 'Rolling build (9f3b7b)' },
      { name: 'Rolling build (9f3b7ba) extra' },
      { name: 'Rolling build (<script>)' },
      { name: `Rolling build (${'a'.repeat(41)})` },
      { name: `Rolling build (9f3b7ba)${' '.repeat(200)}` },
    ]) {
      expect(buildOfRelease(doc), JSON.stringify(doc)).toBeNull();
    }
  });
});

describe('differs and stateOf', () => {
  it('compares short commit ids, of any length, as the same commit when one starts the other', () => {
    expect(differs('9f3b7ba', '9f3b7ba')).toBe(false);
    expect(differs('9f3b7ba', '9f3b7ba539ab')).toBe(false);
    expect(differs('9f3b7ba539ab', '9f3b7ba')).toBe(false);
    expect(differs('9F3B7BA', '9f3b7ba')).toBe(false);
    expect(differs('9f3b7ba', '1234567')).toBe(true);
  });

  it('is not an update when either side is not known', () => {
    for (const [a, b] of [
      [null, '9f3b7ba'],
      [undefined, '9f3b7ba'],
      ['', '9f3b7ba'],
      ['9f3b7ba', null],
    ] as const) {
      expect(differs(a, b)).toBe(false);
      expect(stateOf(a, b)).toBe('unknown');
    }
    expect(stateOf('9f3b7ba', '1234567')).toBe('available');
    expect(stateOf('9f3b7ba', '9f3b7ba')).toBe('current');
  });
});

describe('askable', () => {
  it('is an installed app of a public repository that reports its build', () => {
    expect(askable(app())).toBe(true);
  });

  it('is not a private repository, an app without a build, one that is not installed, or a link of the web hub', () => {
    expect(askable(app({ repo: { owner: 'WKDSteve', name: 'ai-desktop', private: true } }))).toBe(false);
    expect(askable(app({ build: null }))).toBe(false);
    expect(askable(app({ build: undefined }))).toBe(false);
    expect(askable(app({ build: '' }))).toBe(false);
    expect(askable(app({ installed: false }))).toBe(false);
    expect(askable(app({ href: '../tasks-web/tasks.html' }))).toBe(false);
  });

  it('is not an app whose build is not a commit id: it could not be compared and would always look older', () => {
    for (const build of ['dev', 'local1', '9f3b7b', 'g123456', 'a'.repeat(41)]) {
      expect(askable(app({ build })), build).toBe(false);
    }
    expect(askable(app({ build: '9F3B7BA' }))).toBe(true);
  });

  it('takes the hub itself as public and installed, by the build it said hello with', () => {
    expect(askable(selfApp('abc1234'))).toBe(true);
    expect(releaseUrl(selfApp('abc1234').repo)).toBe('https://api.github.com/repos/WKDSteve/hub-desktop/releases/tags/latest');
    for (const build of [null, 'abc1234dirty', 'dev']) expect(askable(selfApp(build)), String(build)).toBe(false);
  });

  it('is not a repository named with anything but plain characters', () => {
    for (const name of ['../x', 'a/b', 'a b', '', 'a?x=1', 'a#b', '.hidden', 'a'.repeat(101)]) {
      expect(askable(app({ repo: { owner: 'WKDSteve', name, private: false } })), name).toBe(false);
    }
  });
});

describe('releaseUrl and due', () => {
  it('asks the one release of the rolling build', () => {
    expect(releaseUrl({ owner: 'WKDSteve', name: 'tasks-desktop' })).toBe(
      'https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest',
    );
  });

  it('asks at the origin it is given', () => {
    expect(releaseUrl({ owner: 'WKDSteve', name: 'tasks-desktop' }, 'http://127.0.0.1:4711')).toBe(
      'http://127.0.0.1:4711/repos/WKDSteve/tasks-desktop/releases/tags/latest',
    );
  });

  it('allows one question a day, and none sooner, whatever the clock says', () => {
    expect(due(null, 1_000)).toBe(true);
    expect(due(1_000, 1_000 + DAY_MS)).toBe(true);
    expect(due(1_000, 1_000 + DAY_MS - 1)).toBe(false);
    expect(due(5_000, 1_000)).toBe(true);
  });
});

/** A fetch that answers like GitHub and keeps every question. */
function github(reply: (url: string) => Response | Promise<Response>) {
  const asked: { url: string; init: RequestInit | undefined }[] = [];
  const fetchFn = (async (input: RequestInfo | URL, init?: RequestInit) => {
    asked.push({ url: String(input), init });
    return reply(String(input));
  }) as typeof fetch;
  return { fetchFn, asked };
}

function memory(initial: Record<string, string> = {}): Memory & { data: Record<string, string> } {
  const data = { ...initial };
  return { data, getItem: (k) => data[k] ?? null, setItem: (k, v) => void (data[k] = v) };
}

const ok = (name: unknown) => new Response(release(name), { status: 200 });

describe('releasesOrigin', () => {
  it('takes GitHub or a fake on loopback with a port, as the hub names it', () => {
    expect(releasesOrigin('https://api.github.com')).toBe('https://api.github.com');
    expect(releasesOrigin('http://127.0.0.1:4711')).toBe('http://127.0.0.1:4711');
  });

  it('takes nothing else: any other origin, form or type is GitHub', () => {
    for (const named of [
      undefined,
      null,
      42,
      '',
      'http://127.0.0.1',
      'http://127.0.0.1:4711/',
      'http://127.0.0.1:4711/repos',
      'https://127.0.0.1:4711',
      'http://localhost:4711',
      'http://127.0.0.2:4711',
      'http://[::1]:4711',
      'http://user@127.0.0.1:4711',
      'http://127.0.0.1:4711.example.com',
      'https://evil.example.com',
      'javascript:alert(1)',
      'not a url',
    ]) {
      expect(releasesOrigin(named), String(named)).toBe('https://api.github.com');
    }
  });
});

describe('UpdateChecker', () => {
  it('asks the fake the hub names, and keeps its answer apart from what GitHub named', async () => {
    const store = memory();
    const g = github(() => ok('Rolling build (1234567)'));
    const checker = new UpdateChecker(g.fetchFn, store, () => 1000);
    checker.useOrigin('http://127.0.0.1:4711');
    expect(checker.origin).toBe('http://127.0.0.1:4711');
    expect((await checker.check([app()])).states).toEqual({ tasks: 'available' });
    expect(g.asked[0]?.url).toBe('http://127.0.0.1:4711/repos/WKDSteve/tasks-desktop/releases/tags/latest');
    expect(Object.keys(store.data)).toEqual(['hub-desktop.update.http://127.0.0.1:4711.tasks']);
    // Back at GitHub (the hub names no fake any more): the fake's answer does not count, GitHub is asked.
    checker.useOrigin(undefined);
    expect(checker.origin).toBe('https://api.github.com');
    await checker.check([app()]);
    expect(g.asked).toHaveLength(2);
    expect(g.asked[1]?.url).toBe('https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest');
  });

  it('asks GitHub when the hub names an origin it may not take', async () => {
    const g = github(() => ok('Rolling build (1234567)'));
    const checker = new UpdateChecker(g.fetchFn, memory());
    checker.useOrigin('https://evil.example.com');
    await checker.check([app()]);
    expect(g.asked[0]?.url).toBe('https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest');
  });

  it('asks GitHub without a token, a cookie or a referrer, and finds a newer build', async () => {
    const g = github(() => ok('Rolling build (1234567)'));
    const round = await new UpdateChecker(g.fetchFn, memory()).check([app()]);
    expect(round).toEqual({ states: { tasks: 'available' }, available: { tasks: '1234567' }, failed: false });
    expect(g.asked).toHaveLength(1);
    expect(g.asked[0]?.url).toBe('https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest');
    const init = g.asked[0]?.init;
    expect(init?.credentials).toBe('omit');
    expect(init?.referrerPolicy).toBe('no-referrer');
    expect(Object.keys((init?.headers ?? {}) as Record<string, string>).map((k) => k.toLowerCase())).toEqual(['accept']);
  });

  it('says current when GitHub names the build that runs', async () => {
    const g = github(() => ok('Rolling build (9f3b7ba)'));
    const round = await new UpdateChecker(g.fetchFn, memory()).check([app()]);
    expect(round.states).toEqual({ tasks: 'current' });
  });

  it('asks an app once a day: the second round is judged from what was kept, even for another installed build', async () => {
    let now = 1_000_000;
    const g = github(() => ok('Rolling build (1234567)'));
    const checker = new UpdateChecker(g.fetchFn, memory(), () => now);
    await checker.check([app()]);
    now += DAY_MS - 1;
    expect((await checker.check([app()])).states).toEqual({ tasks: 'available' });
    // The app was updated in between: no new question, and the badge goes away.
    expect((await checker.check([app({ build: '1234567' })])).states).toEqual({ tasks: 'current' });
    expect(g.asked).toHaveLength(1);
    now += 1;
    await checker.check([app()]);
    expect(g.asked).toHaveLength(2);
  });

  it('never asks about a private repository, an app without a build, or one that is not installed', async () => {
    const g = github(() => ok('Rolling build (1234567)'));
    const round = await new UpdateChecker(g.fetchFn, memory()).check([
      app({ id: 'ai', repo: { owner: 'WKDSteve', name: 'ai-desktop', private: true } }),
      app({ id: 'rules', build: null }),
      app({ id: 'docmap', installed: false }),
    ]);
    expect(g.asked).toHaveLength(0);
    expect(round).toEqual({ states: {}, available: {}, failed: false });
  });

  it('treats a title of any other form, and an answer that is not JSON or too large, as not known', async () => {
    for (const reply of [
      () => ok('v1.2.3'),
      () => ok(null),
      () => new Response('<html>', { status: 200 }),
      () => new Response('x'.repeat(600 * 1024), { status: 200 }),
    ]) {
      const checker = new UpdateChecker(github(reply).fetchFn, memory());
      const round = await checker.check([app()]);
      // A parsed answer of a form we do not know is "not known"; an answer we cannot read is a failure.
      expect(round.states['tasks']).toBe('unknown');
    }
  });

  it('stops asking after a refusal (a rate limit holds for every repository) and does not keep it', async () => {
    const store = memory();
    const g = github(() => new Response('{}', { status: 403 }));
    const round = await new UpdateChecker(g.fetchFn, store).check([
      app(),
      app({ id: 'rules', repo: { owner: 'WKDSteve', name: 'rules-desktop', private: false } }),
    ]);
    expect(round.failed).toBe(true);
    expect(g.asked).toHaveLength(1);
    expect(round.states).toEqual({ tasks: 'unknown', rules: 'unknown' });
    expect(store.data).toEqual({});
  });

  it('takes a repository without a rolling release (404) as an answer: the other apps are still asked', async () => {
    const store = memory();
    const g = github((url) =>
      url.includes('/tasks-desktop/') ? new Response('{}', { status: 404 }) : ok('Rolling build (1234567)'),
    );
    const round = await new UpdateChecker(g.fetchFn, store, () => 1000).check([
      app(),
      app({ id: 'rules', repo: { owner: 'WKDSteve', name: 'rules-desktop', private: false } }),
    ]);
    expect(round.failed).toBe(false);
    expect(g.asked).toHaveLength(2);
    expect(round.states).toEqual({ tasks: 'unknown', rules: 'available' });
    expect(JSON.parse(store.data['hub-desktop.update.tasks'] ?? 'null')).toEqual({ at: 1000, available: null });
  });

  it('gives up a question GitHub does not answer in time, and says so', async () => {
    const hanging = ((_input: RequestInfo | URL, init?: RequestInit) =>
      new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => reject(init.signal?.reason));
      })) as typeof fetch;
    const round = await new UpdateChecker(hanging, memory(), () => 0, 20).check([app()]);
    expect(round).toEqual({ states: { tasks: 'unknown' }, available: {}, failed: true });
  });

  it('does not ask when the network fails, and says so', async () => {
    const checker = new UpdateChecker(
      (async () => {
        throw new TypeError('offline');
      }) as typeof fetch,
      memory(),
    );
    expect(await checker.check([app()])).toEqual({ states: { tasks: 'unknown' }, available: {}, failed: true });
  });

  it('ignores a kept entry of a shape we did not write, and works with a storage that throws', async () => {
    const bad = memory({ 'hub-desktop.update.tasks': '{"at":"x","available":"<b>"}' });
    const g = github(() => ok('Rolling build (1234567)'));
    expect((await new UpdateChecker(g.fetchFn, bad).check([app()])).states).toEqual({ tasks: 'available' });
    expect(g.asked).toHaveLength(1);

    const broken: Memory = {
      getItem: () => {
        throw new Error('blocked');
      },
      setItem: () => {
        throw new Error('blocked');
      },
    };
    expect((await new UpdateChecker(g.fetchFn, broken).check([app()])).states).toEqual({ tasks: 'available' });
    expect((await new UpdateChecker(g.fetchFn, null).check([app()])).states).toEqual({ tasks: 'available' });
  });
});

describe('App and the update check', () => {
  const session: TokenStore = { getItem: () => null, setItem: () => undefined, removeItem: () => undefined };

  /** A hub listing `apps`; `build` is what its own hello names (none: a release). */
  function hubWith(apps: HubApp[], build?: string) {
    const fetchFn = (async (input: RequestInfo | URL) => {
      const path = String(input);
      const json = (body: unknown) =>
        new Response(JSON.stringify(body), { status: 200, headers: { 'Content-Type': 'application/json' } });
      if (path === '/auth/exchange') return json({ token: 'a'.repeat(64) });
      if (path === '/api/hub/hello') return json({ instance: 'i', version: '1', build, engine: { ready: false, problem: null } });
      if (path === '/api/hub/apps') return json({ apps });
      return json({ state: 'not_configured' });
    }) as typeof fetch;
    return fetchFn;
  }

  it('asks GitHub only when the button is pressed, never while the page starts', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (1234567)'));
    const state = new App(
      new Hub(hubWith([app()])),
      session,
      undefined,
      null,
      new UpdateChecker(g.fetchFn, memory()),
    );
    await state.start('code');
    expect(state.phase).toBe('ready');
    expect(g.asked).toHaveLength(0);
    expect(state.canCheckUpdates).toBe(true);
    expect(state.hasUpdate('tasks')).toBe(false);

    await state.checkUpdates();
    expect(g.asked).toHaveLength(1);
    expect(state.hasUpdate('tasks')).toBe(true);
    expect(state.toast?.text).toBe('1 update is available.');
  });

  it('loses the badge when the app has been updated since the check, without asking again', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (1234567)'));
    let apps = [app()];
    const fetchFn = (async (input: RequestInfo | URL) => {
      const path = String(input);
      const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
      if (path === '/auth/exchange') return json({ token: 'a'.repeat(64) });
      if (path === '/api/hub/hello') return json({ instance: 'i', version: '1', engine: { ready: false, problem: null } });
      if (path === '/api/hub/apps') return json({ apps });
      return json({ state: 'not_configured' });
    }) as typeof fetch;
    const state = new App(new Hub(fetchFn), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(state.hasUpdate('tasks')).toBe(true);
    apps = [app({ build: '1234567' })];
    await state.reload();
    expect(state.hasUpdate('tasks')).toBe(false);
    expect(g.asked).toHaveLength(1);
  });

  it('has no button in the web hub (a presence is there) or without a checker', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (1234567)'));
    const presence = { mark: async () => undefined, canChooseFolder: false, chooseFolder: async () => ({ kind: 'unsupported' as const }) };
    const web = new App(new Hub(hubWith([app()])), session, undefined, presence, new UpdateChecker(g.fetchFn, memory()));
    expect(web.canCheckUpdates).toBe(false);
    await web.start('code');
    await web.checkUpdates();
    expect(g.asked).toHaveLength(0);

    const none = new App(new Hub(hubWith([app()])), session);
    expect(none.canCheckUpdates).toBe(false);
  });

  it('says in a sentence when GitHub refuses, and shows no badge', async () => {
    const { Hub } = await import('./api');
    const g = github(() => new Response('{}', { status: 403 }));
    const state = new App(new Hub(hubWith([app()])), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(state.toast).toEqual({ kind: 'error', text: 'GitHub did not answer. Try again later.' });
    expect(state.hasUpdate('tasks')).toBe(false);
  });

  it('does not call it up to date when GitHub names no build it can read', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('v1.2.3'));
    const state = new App(new Hub(hubWith([app()])), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(state.toast).toEqual({ kind: 'ok', text: 'GitHub names no build for 1 app; the others are up to date.' });
    expect(state.hasUpdate('tasks')).toBe(false);
  });

  it('asks about the hub itself too, and names its newer build, only when it runs a build of a commit', async () => {
    const { Hub } = await import('./api');
    const g = github((url) => ok(url.includes('/hub-desktop/') ? 'Rolling build (1234567)' : 'Rolling build (9f3b7ba)'));
    const state = new App(new Hub(hubWith([app()], 'abc1234')), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    expect(state.hubUpdate).toBeNull();
    await state.checkUpdates();
    expect(g.asked.map((a) => a.url)).toEqual([
      'https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest',
      'https://api.github.com/repos/WKDSteve/hub-desktop/releases/tags/latest',
    ]);
    expect(state.hubUpdate).toBe('1234567');
    expect(state.hasUpdate('tasks')).toBe(false);
    // No tile carries a badge, so the sentence names the hub, not "1 update".
    expect(state.toast?.text).toBe('The hub itself has a newer build (see Options).');
  });

  it('names the tiles and the hub apart when both have a newer build', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (1234567)'));
    const state = new App(new Hub(hubWith([app()], 'abc1234')), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(state.hasUpdate('tasks')).toBe(true);
    expect(state.hubUpdate).toBe('1234567');
    expect(state.toast?.text).toBe('1 update is available. The hub itself has a newer build (see Options).');
  });

  it('is quiet about the hub when it runs the build GitHub names', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (abc1234)'));
    const state = new App(new Hub(hubWith([], 'abc1234')), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(g.asked).toHaveLength(1);
    expect(state.hubUpdate).toBeNull();
    expect(state.toast?.text).toBe('Everything that could be checked is up to date.');
  });

  it('never asks about a hub that is a release or a local build with uncommitted changes', async () => {
    const { Hub } = await import('./api');
    for (const build of [undefined, 'abc1234dirty']) {
      const g = github(() => ok('Rolling build (1234567)'));
      const state = new App(new Hub(hubWith([], build)), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
      await state.start('code');
      await state.checkUpdates();
      expect(g.asked, String(build)).toHaveLength(0);
      expect(state.hubUpdate).toBeNull();
    }
  });

  it('says so when no app can be checked', async () => {
    const { Hub } = await import('./api');
    const g = github(() => ok('Rolling build (1234567)'));
    const state = new App(
      new Hub(hubWith([app({ build: null })])),
      session,
      undefined,
      null,
      new UpdateChecker(g.fetchFn, memory()),
    );
    await state.start('code');
    await state.checkUpdates();
    expect(g.asked).toHaveLength(0);
    expect(state.toast?.kind).toBe('ok');
  });
});

/** A list of releases as GitHub gives it (newest first): `[tag, draft, prerelease]`. */
const releases = (list: [string, boolean, boolean][]) =>
  new Response(
    JSON.stringify(list.map(([tag_name, draft, prerelease]) => ({ tag_name, name: tag_name, draft, prerelease }))),
    { status: 200 },
  );

describe('versions of tag releases', () => {
  it('reads X.Y.Z and vX.Y.Z, and nothing else', () => {
    expect(versionOf('0.1.0')).toEqual([0, 1, 0]);
    expect(versionOf('v10.20.30')).toEqual([10, 20, 30]);
    for (const text of ['', 'v', '1.2', '1.2.3.4', '01.2.3', 'v1.2.3-rc.1', '1.2.3+abc', 'latest', 'vv1.2.3', ' 1.2.3', null, undefined]) {
      expect(versionOf(text), String(text)).toBeNull();
    }
  });

  it('compares by number, not as text, and only forward', () => {
    expect(isNewer('v0.10.0', '0.9.0')).toBe(true);
    expect(isNewer('v0.2.0', '0.1.0')).toBe(true);
    expect(isNewer('v1.0.0', '0.99.99')).toBe(true);
    expect(isNewer('v0.9.0', '0.10.0')).toBe(false);
    expect(isNewer('v0.1.0', '0.1.0')).toBe(false);
    expect(isNewer('v0.2.0-rc.1', '0.1.0')).toBe(false);
    expect(isNewer('latest', '0.1.0')).toBe(false);
    expect(isNewer('v0.2.0', null)).toBe(false);
  });

  it('takes the newest published tag of a list and leaves out drafts, pre-releases and other names', async () => {
    const doc: unknown = await releases([
      ['latest', false, true],
      ['v0.11.0-rc.1', false, true],
      ['v0.12.0', true, false],
      ['v0.13.0', false, true],
      ['v0.9.0', false, false],
      ['v0.10.0', false, false],
      ['v0.2.0', false, false],
    ]).json();
    expect(newestTag(doc)).toBe('v0.10.0');
    expect(newestTag([])).toBeNull();
    expect(newestTag({ tag_name: 'v1.0.0' })).toBeNull();
    // A field missing is no "published, no pre-release".
    expect(newestTag([{ tag_name: 'v1.0.0' }])).toBeNull();
    expect(newestTag([{ tag_name: 'v1.0.0', draft: false, prerelease: false }, null, 'v2.0.0'])).toBe('v1.0.0');
  });

  it('judges a build of a tag release by the newest tag, and nothing of another form', () => {
    const hub = selfApp(null, '0.9.0');
    expect(stateOfApp(hub, 'v0.10.0')).toBe('available');
    expect(stateOfApp(hub, 'v0.9.0')).toBe('current');
    // Never back.
    expect(stateOfApp(hub, 'v0.8.0')).toBe('current');
    expect(stateOfApp(hub, null)).toBe('unknown');
    expect(stateOfApp(hub, '1234567')).toBe('unknown');
    // A rolling build stays with its commit.
    expect(stateOfApp(selfApp('abc1234'), '1234567')).toBe('available');
    expect(stateOfApp(selfApp('abc1234'), 'abc1234')).toBe('current');
  });

  it('asks about the hub of a tag release by its version, at the list of its releases', () => {
    expect(askable(selfApp(null, '0.1.0'))).toBe(true);
    expect(releasesUrl(selfApp(null, '0.1.0').repo)).toBe(
      'https://api.github.com/repos/WKDSteve/hub-desktop/releases?per_page=30',
    );
    // A version of another form, or a release that also names a commit, is not asked about.
    for (const release of ['v0.1.0', '0.1', '0.1.0-rc.1']) expect(askable(selfApp(null, release)), release).toBe(false);
    expect(askable(selfApp('abc1234', '0.1.0'))).toBe(false);
  });
});

describe('UpdateChecker and a hub of a tag release', () => {
  it('asks the list of releases and offers the newest higher tag', async () => {
    const store = memory();
    const g = github(() =>
      releases([
        ['v0.10.0', false, false],
        ['v0.9.0', false, false],
        ['latest', false, true],
      ]),
    );
    const round = await new UpdateChecker(g.fetchFn, store, () => 1000).check([selfApp(null, '0.9.0')]);
    expect(round).toEqual({ states: { 'hub-desktop': 'available' }, available: { 'hub-desktop': 'v0.10.0' }, failed: false });
    expect(g.asked.map((a) => a.url)).toEqual(['https://api.github.com/repos/WKDSteve/hub-desktop/releases?per_page=30']);
    expect(g.asked[0]?.init?.credentials).toBe('omit');
    // Kept for the day: the next round does not ask.
    const again = await new UpdateChecker(g.fetchFn, store, () => 2000).check([selfApp(null, '0.9.0')]);
    expect(again.states).toEqual({ 'hub-desktop': 'available' });
    expect(g.asked).toHaveLength(1);
  });

  it('says current when the newest tag runs, and not known when there is no tag release', async () => {
    const current = github(() => releases([['v0.1.0', false, false]]));
    const now = await new UpdateChecker(current.fetchFn, memory()).check([selfApp(null, '0.1.0')]);
    expect(now.states).toEqual({ 'hub-desktop': 'current' });
    const none = github(() => releases([['latest', false, true]]));
    const nothing = await new UpdateChecker(none.fetchFn, memory()).check([selfApp(null, '0.1.0')]);
    expect(nothing.states).toEqual({ 'hub-desktop': 'unknown' });
  });

  it('asks again when what was kept is of the other channel (a commit kept for a hub that is now a tag release)', async () => {
    const store = memory({ 'hub-desktop.update.hub-desktop': JSON.stringify({ at: 1000, available: '1234567' }) });
    const g = github(() => releases([['v0.2.0', false, false]]));
    const round = await new UpdateChecker(g.fetchFn, store, () => 2000).check([selfApp(null, '0.1.0')]);
    expect(g.asked).toHaveLength(1);
    expect(round.states).toEqual({ 'hub-desktop': 'available' });
  });
});

describe('App and a hub of a tag release', () => {
  const session: TokenStore = { getItem: () => null, setItem: () => undefined, removeItem: () => undefined };

  /** A hub of the channel `channel` with the version `version` (as `GET /api/hub/updates` and hello say). */
  function hubOf(channel: string, version: string, build?: string) {
    return (async (input: RequestInfo | URL) => {
      const path = String(input);
      const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
      if (path === '/auth/exchange') return json({ token: 'a'.repeat(64) });
      if (path === '/api/hub/hello') return json({ instance: 'i', version, build, engine: { ready: false, problem: null } });
      if (path === '/api/hub/apps') return json({ apps: [] });
      if (path === '/api/hub/updates') return json({ apps: [], hub: { native: 'ready', job: null, channel, version } });
      return json({ state: 'not_configured' });
    }) as typeof fetch;
  }

  it('names the newer tag release of the hub, never a lower one and never the rolling build', async () => {
    const { Hub } = await import('./api');
    const g = github((url) =>
      url.endsWith('/releases?per_page=30')
        ? releases([
            ['v0.10.0', false, false],
            ['v0.9.0', false, false],
          ])
        : ok('Rolling build (1234567)'),
    );
    const state = new App(new Hub(hubOf('tag', '0.9.0')), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    expect(state.hubSelf?.channel).toBe('tag');
    await state.checkUpdates();
    expect(g.asked.map((a) => a.url)).toEqual(['https://api.github.com/repos/WKDSteve/hub-desktop/releases?per_page=30']);
    expect(state.hubUpdate).toBe('v0.10.0');
    expect(state.toast?.text).toBe('The hub itself has a newer build (see Options).');
  });

  it('is quiet when the hub runs the newest tag release', async () => {
    const { Hub } = await import('./api');
    const g = github(() => releases([['v0.10.0', false, false]]));
    const state = new App(new Hub(hubOf('tag', '0.10.0')), session, undefined, null, new UpdateChecker(g.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(state.hubUpdate).toBeNull();
    expect(state.toast?.text).toBe('Everything that could be checked is up to date.');
  });

  it('never asks about a local build, and a rolling build stays with its commit', async () => {
    const { Hub } = await import('./api');
    const local = github(() => releases([['v9.0.0', false, false]]));
    const state = new App(new Hub(hubOf('local', '0.1.0')), session, undefined, null, new UpdateChecker(local.fetchFn, memory()));
    await state.start('code');
    await state.checkUpdates();
    expect(local.asked).toHaveLength(0);
    expect(state.hubUpdate).toBeNull();

    const rolling = github(() => ok('Rolling build (1234567)'));
    const r = new App(new Hub(hubOf('rolling', '0.1.0', 'abc1234')), session, undefined, null, new UpdateChecker(rolling.fetchFn, memory()));
    await r.start('code');
    await r.checkUpdates();
    expect(rolling.asked.map((a) => a.url)).toEqual(['https://api.github.com/repos/WKDSteve/hub-desktop/releases/tags/latest']);
    expect(r.hubUpdate).toBe('1234567');
  });
});

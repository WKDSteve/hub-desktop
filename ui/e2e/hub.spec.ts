import AxeBuilder from '@axe-core/playwright';
import { area, closeOptions, expect, FULL, launchRequests, openOptions, openTab, options, test, until, type Machine } from './fixture';
import { appColors, colorsOf } from './hubmark';

const tile = (page: import('@playwright/test').Page, id: string) => page.locator(`[data-tile="${id}"]`);

test('the hub shows what is on the machine as tiles and the rest, quieter, below', async ({ page, hub }) => {
  await hub.open(page);
  const installed = page.getByRole('region', { name: 'Installed' });
  const other = page.getByRole('region', { name: 'Install or download' });
  for (const [id, name] of [
    ['tasks', 'Tasks'],
    ['rules', 'Rules'],
    ['docmap', 'Docmap'],
    ['ai', 'AI Desktop'],
  ] as const) {
    await expect(installed.locator(`[data-tile="${id}"]`)).toContainText(name);
  }
  // Every tile and the bar show their icon, really drawn: the policy of the page lets them through.
  const drawn = (selector: string) =>
    page.locator(selector).evaluateAll((all) => all.map((i) => (i as HTMLImageElement).naturalWidth > 0));
  await expect.poll(() => drawn('[data-tile] img')).toEqual(Array(9).fill(true));
  await expect.poll(() => drawn('.kit-brand img')).toEqual([true]);
  // The hub's own mark has one node per app in "Installed", in the colour of each, in the bar and in the tab: drawn by
  // the page as a blob: URL, which the policy lets through (the bar's image is drawn above). The policy lets no fetch
  // read it (connect-src 'self'), so the test looks at its pixels: each installed app's colour is there, no other's.
  const ids = await installed.locator('[data-tile]').evaluateAll((all) => all.map((t) => (t as HTMLElement).dataset['tile'] ?? ''));
  const src = await page.locator('.kit-brand img').getAttribute('src');
  expect(src).toMatch(/^blob:/);
  await expect(page.locator('head link[rel="icon"]')).toHaveAttribute('href', src ?? '');
  const colors = await page.locator('.kit-brand img').evaluate((img) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 64;
    const context = canvas.getContext('2d');
    context?.drawImage(img as HTMLImageElement, 0, 0, 64, 64);
    const data = context?.getImageData(0, 0, 64, 64).data ?? [];
    const seen = new Set<string>();
    for (let i = 0; i < data.length; i += 4) {
      seen.add(`#${[data[i], data[i + 1], data[i + 2]].map((v) => (v ?? 0).toString(16).padStart(2, '0')).join('')}`.toUpperCase());
    }
    return [...seen];
  });
  const shown = new Set(colors);
  expect(colorsOf(ids).filter((c) => shown.has(c.toUpperCase()))).toEqual(colorsOf(ids));
  expect(appColors().filter((c) => !colorsOf(ids).includes(c) && shown.has(c.toUpperCase()))).toEqual([]);
  // A planned app is below, with its badge, and is no link; an app that is only not installed yet links to its release.
  await expect(other.getByRole('button', { name: /Takt Player/ })).toContainText('Planned');
  await expect(other.getByRole('link', { name: /streamtap/ })).toContainText('Download');
  await expect(other.getByRole('link', { name: /Testing/ })).toContainText('Download');
  await expect(other.getByRole('link', { name: /pult/ })).toContainText('Download');
  await expect(other.getByRole('link', { name: /Telemetry/ })).toContainText('Download');
  await expect(other.getByRole('link', { name: /Telemetry/ })).toHaveAttribute('href', 'https://github.com/WKDSteve/telemetry.desktop/releases/tag/latest');
  await expect(other.getByRole('link')).toHaveCount(4);
  // Quieter: the surface and the text colour are not those of an installed tile.
  const look = (id: string) =>
    tile(page, id).evaluate((el) => {
      const style = getComputedStyle(el);
      return `${style.backgroundColor}|${style.color}`;
    });
  expect(await look('testing')).not.toBe(await look('tasks'));
});

test('the sign-out button ends the session of the tab: the page asks for a link and the token is dead', async ({ page, request, hub }) => {
  await hub.open(page);
  const token = await page.evaluate(() => sessionStorage.getItem('hub-desktop.session'));
  expect(token).toMatch(/^[0-9a-f]+$/);
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { name: 'Open the hub with its link' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Sign out' })).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.getItem('hub-desktop.session'))).toBeNull();
  const dead = await request.get(new URL('/api/hub/apps', page.url()).href, { headers: { Authorization: `Bearer ${token}` } });
  expect(dead.status()).toBe(401);
});

test('every state is a word, and the mode a click opens is a chip', async ({ page, hub }) => {
  await hub.open(page);
  await expect(tile(page, 'tasks')).toContainText('Stopped');
  await expect(tile(page, 'tasks')).toContainText('native');
  await expect(tile(page, 'rules')).toContainText('Setup needed');
  await expect(tile(page, 'ai')).toContainText('Port busy');
  // A program with a window of its own has no state to show.
  await expect(tile(page, 'docmap')).not.toContainText(/Running|Stopped|Setup|busy/);
});

test('a tile says whether the app starts with the login, and says nothing when that is not known', async ({
  page,
  hub,
}) => {
  // The real registry decides what the hub reports; the page is shown a fixed answer.
  await page.route('**/api/hub/apps', async (route) => {
    const doc = await (await route.fetch()).json();
    for (const a of doc.apps) a.autostart = { tasks: true, rules: false }[a.id as string] ?? null;
    await route.fulfill({ json: doc });
  });
  await hub.open(page);
  await expect(tile(page, 'tasks')).toContainText('Starts at login');
  await expect(tile(page, 'rules')).toContainText('No autostart');
  await expect(tile(page, 'docmap')).not.toContainText(/login|autostart/i);
});

test('the hub itself: the button asks about its own build too, and About names the newer one', async ({ page, hub }) => {
  const asked: string[] = [];
  await page.route('**/api/hub/hello', async (route) => {
    const doc = await (await route.fetch()).json();
    await route.fulfill({ json: { ...doc, build: 'abc1234' } });
  });
  await page.route('https://api.github.com/**', async (route) => {
    asked.push(route.request().url());
    await route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*', 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Rolling build (1234567)', tag_name: 'latest' }),
    });
  });
  await hub.open(page);
  await openOptions(page, 'About');
  await expect(page.locator('[data-about]')).toContainText('(build abc1234)');
  await expect(page.locator('[data-hub-update]')).toContainText('Not checked yet.');

  await closeOptions(page);
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(page.getByRole('status')).toContainText('The hub itself has a newer build (see About).');
  expect(asked).toEqual(['https://api.github.com/repos/WKDSteve/hub-desktop/releases/tags/latest']);
  await openOptions(page, 'About');
  await expect(page.locator('[data-hub-update]')).toContainText('GitHub has a newer build of the hub: 1234567.');
  await expect(page.getByRole('link', { name: 'Rolling release of the hub' })).toHaveAttribute(
    'href',
    'https://github.com/WKDSteve/hub-desktop/releases/tag/latest',
  );
  // The hub of the tests stands on the workstation: it says why it does not update itself, and offers no button.
  await expect(page.locator('[data-hub-update-why]')).toContainText(
    'The hub cannot update itself here: not on the workstation',
  );
  await expect(page.getByRole('button', { name: 'Update the hub' })).toHaveCount(0);
});

test('the hub itself: the button under About says the page must pair again, and asks the hub once', async ({
  page,
  hub,
}) => {
  // The hub of the tests never installs a release (workstation): what a hub on the private machine answers is
  // played here, the request it gets is counted. No release is downloaded.
  const asked: string[] = [];
  let job: unknown = null;
  await page.route('**/api/hub/hello', async (route) => {
    const doc = await (await route.fetch()).json();
    await route.fulfill({ json: { ...doc, build: 'abc1234' } });
  });
  await page.route('https://api.github.com/**', (route) =>
    route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*', 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Rolling build (1234567)', tag_name: 'latest' }),
    }),
  );
  await page.route('**/api/hub/updates', async (route) => {
    const doc = await (await route.fetch()).json();
    await route.fulfill({ json: { ...doc, hub: { native: 'ready', job } } });
  });
  await page.route('**/api/hub/update-self', async (route) => {
    asked.push(route.request().method());
    job = {
      state: 'done',
      step: null,
      parts: [{ part: 'native', outcome: 'ok', result: 'handed_over' }],
      lines: ['$ hub-desktop-windows-x86_64 install'],
      reload: false,
      attestation: 'attested',
    };
    await route.fulfill({ json: { result: 'queued' } });
  });
  await hub.open(page);
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await openOptions(page, 'About');
  const button = page.getByRole('button', { name: 'Update the hub' });
  // Before the click the page says what the update does to it.
  await expect(button).toHaveAccessibleDescription(
    'The update stops the hub and starts the new build; this page then has to be paired again.',
  );
  await button.click();
  await expect(page.getByRole('status').filter({ hasText: 'Open the hub again and pair this page.' })).toBeVisible();
  await expect(page.locator('[data-hub-update-state]')).toHaveText('Handed over: the new build installs itself');
  await expect(button).toBeDisabled();
  expect(asked).toEqual(['POST']);
});

test('the update badge: nothing is asked at load, the button asks GitHub once, only about public apps with a build', async ({
  page,
  hub,
}) => {
  const asked: { url: string; headers: Record<string, string> }[] = [];
  await page.route('**/api/hub/apps', async (route) => {
    const doc = await (await route.fetch()).json();
    // tasks and rules are public, ai is private; only tasks and ai report a build.
    for (const a of doc.apps) a.build = { tasks: '9f3b7ba', ai: '9f3b7ba' }[a.id as string] ?? null;
    await route.fulfill({ json: doc });
  });
  await page.route('https://api.github.com/**', async (route) => {
    asked.push({ url: route.request().url(), headers: route.request().headers() });
    await route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*', 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Rolling build (1234567)', tag_name: 'latest' }),
    });
  });
  await hub.open(page);
  expect(asked).toHaveLength(0);
  await expect(tile(page, 'tasks')).not.toContainText('Update available');

  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(tile(page, 'tasks')).toContainText('Update available');
  await expect(page.getByRole('status')).toContainText('1 update is available.');
  await expect(tile(page, 'rules')).not.toContainText('Update available');
  await expect(tile(page, 'ai')).not.toContainText('Update available');
  expect(asked.map((a) => a.url)).toEqual([
    'https://api.github.com/repos/WKDSteve/tasks-desktop/releases/tags/latest',
  ]);
  expect(Object.keys(asked[0]?.headers ?? {})).not.toContain('authorization');
  expect(Object.keys(asked[0]?.headers ?? {})).not.toContain('cookie');

  // The same day, the same answer without a second question.
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(tile(page, 'tasks')).toContainText('Update available');
  expect(asked).toHaveLength(1);

  // The policy of the page lets it reach GitHub and nobody else.
  const elsewhere = await page.evaluate(() => fetch('https://example.org/', { mode: 'no-cors' }).then(() => 'reached', () => 'blocked'));
  expect(elsewhere).toBe('blocked');
});

test('an app that is not installed is a link to the page where it is had, opened safely', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, docmap: false, ai: 'none' });
  await hub.open(page);
  const link = page.getByRole('link', { name: /Docmap/ });
  await expect(link).toHaveAttribute('href', /^https:\/\/github\.com\/WKDSteve\/docmap-desktop\/releases\//);
  await expect(link).toHaveAttribute('target', '_blank');
  await expect(link).toHaveAttribute('rel', /noopener/);
  await expect(link).toContainText('docmap-desktop-windows-x86_64-setup.exe');
  await expect(page.getByRole('region', { name: 'Install or download' }).getByRole('link', { name: /AI Desktop/ })).toBeVisible();
});

test('one click starts the app once, a double click too, and the tile says it is starting', async ({ page, hub }) => {
  const requests = launchRequests(page);
  await hub.open(page);
  await tile(page, 'tasks').click();
  await expect(page.getByRole('status')).toContainText('Starting Tasks');
  await until(() => hub.starts('tasks').length === 1, 'the start of tasks');
  expect(hub.starts('tasks')).toEqual([['start', '--open']]);
  expect(requests).toHaveLength(1);
  await expect(tile(page, 'tasks')).toContainText('Starting');

  // A double click on another app: two clicks, one request, one program.
  await tile(page, 'docmap').dblclick();
  await until(() => hub.starts('docmap').length >= 1, 'the start of docmap');
  await page.waitForTimeout(700);
  expect(requests).toHaveLength(2);
  expect(hub.starts('docmap')).toEqual([[]]);
});

test('two tabs of the page start the app once', async ({ page, context, hub }) => {
  test.slow(); // waits for the fake program to log both launches: 25 s on a loaded runner, the config allows 30
  const second = await context.newPage();
  const first = launchRequests(page);
  const other = launchRequests(second);
  await hub.open(page);
  await hub.open(second);
  await Promise.all([tile(page, 'docmap').click(), tile(second, 'docmap').click()]);
  await until(() => hub.starts('docmap').length >= 1, 'the start of docmap');
  await page.waitForTimeout(700);
  expect(first.length + other.length).toBe(2);
  expect(hub.starts('docmap')).toHaveLength(1);
});

test('an app that needs setup opens its page, where its first start is, and no console', async ({ page, hub }) => {
  await hub.open(page);
  await tile(page, 'rules').click();
  await until(() => hub.starts('rules').length === 1, 'the start of rules');
  expect(hub.starts('rules')).toEqual([['start', '--open']]);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('something else on the port of ai-desktop is a refusal in words, and nothing starts', async ({ page, hub }) => {
  await hub.open(page);
  await tile(page, 'ai').click();
  await expect(page.getByRole('alert')).toContainText('busy');
  await page.waitForTimeout(500);
  expect(hub.starts('ai')).toEqual([]);
});

test('ai-desktop that runs is opened in the browser, not started again', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, ai: 'running' });
  await hub.open(page);
  await expect(tile(page, 'ai')).toContainText('Running');
  await tile(page, 'ai').click();
  await expect(page.getByRole('status')).toContainText('Opened AI Desktop');
  await until(() => hub.opened().length === 1, 'the browser');
  expect(hub.opened()[0]).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/$/);
  expect(hub.starts('ai')).toEqual([]);
});

test('a web variant opens from the listener of the hub, and the page there loads', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasks: { native: false, web: true, vault: false } });
  await hub.open(page);
  await expect(tile(page, 'tasks')).toContainText('web');
  await tile(page, 'tasks').click();
  await until(() => hub.opened().length === 1, 'the browser');
  expect(hub.opened()).toEqual([`http://127.0.0.1:${hub.webPort}/tasks-web/tasks.html`]);
  expect(hub.starts('tasks')).toEqual([]);
  const served = await page.request.get(hub.opened()[0] as string);
  expect(served.status()).toBe(200);
  expect(await served.text()).toContain('a page of the web variant');
  expect(served.headers()['content-security-policy']).toContain("connect-src 'none'");
});

test('the second action opens the other mode and can keep it as the default', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasks: { native: true, web: true, vault: true } });
  await hub.open(page);

  // Shift+Enter on the tile: the menu of the second action.
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  await menu.getByRole('menuitem', { name: 'Open as web app' }).click();
  await until(() => hub.opened().length === 1, 'the browser');
  expect(hub.opened()[0]).toContain('/tasks-web/tasks.html');
  expect(hub.starts('tasks')).toEqual([]);

  // Keep it: the choice is in config.json, and the chip and the click follow it.
  await page.waitForTimeout(3200);
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  await page.getByRole('menuitem', { name: 'Make web app the default' }).click();
  await expect(tile(page, 'tasks')).toContainText('web');
  expect(hub.settings()).toMatchObject({ tiles: { tasks: { mode: 'web' } } });
  await page.reload();
  await expect(tile(page, 'tasks')).toContainText('web');
});

test('an entry of the menu that the app cannot do is disabled, with the reason', async ({ page, hub }) => {
  await hub.open(page);
  await tile(page, 'docmap').focus();
  await page.keyboard.press('Shift+Enter');
  const item = page.getByRole('menuitem', { name: 'Open as web app' });
  await expect(item).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(tile(page, 'docmap')).toBeFocused();
});

test('the keyboard does everything: arrows between tiles, Enter, /, r, Escape, the menu key', async ({ page, hub }) => {
  const requests: string[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST') requests.push(r.url());
  });
  await hub.open(page);

  // The tiles are one stop in the tab order; the arrows move between them.
  await tile(page, 'tasks').focus();
  await page.keyboard.press('ArrowRight');
  await expect(tile(page, 'rules')).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(tile(page, 'tasks')).toBeFocused();
  await page.keyboard.press('End');
  await expect(tile(page, 'takt')).toBeFocused();
  await page.keyboard.press('Home');
  await expect(tile(page, 'tasks')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('[data-tile]:focus')).toHaveCount(1);
  await page.keyboard.press('Home');

  // Roving tab index: only one tile can be reached by Tab.
  const stops = await page.locator('[data-tile][tabindex="0"]').count();
  expect(stops).toBe(1);

  // Enter does what a click does.
  await page.keyboard.press('Enter');
  await until(() => hub.starts('tasks').length === 1, 'the start by Enter');

  // The context menu key opens the menu of the focused tile.
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');

  // `/` is the filter, Escape clears it, `r` looks at the machine again.
  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox')).toBeFocused();
  await page.keyboard.type('doc');
  await expect(tile(page, 'docmap')).toBeVisible();
  await expect(tile(page, 'tasks')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(tile(page, 'tasks')).toBeVisible();
  await page.locator('body').click({ position: { x: 5, y: 300 } });
  const before = requests.filter((u) => u.endsWith('/rescan')).length;
  await page.keyboard.press('r');
  await expect.poll(() => requests.filter((u) => u.endsWith('/rescan')).length).toBe(before + 1);
});

test('the page only talks to its own origin and only in the ways the hub knows', async ({ page, hub }) => {
  const seen: string[] = [];
  page.on('request', (r) => seen.push(`${r.method()} ${r.url()}`));
  await hub.open(page);
  await tile(page, 'tasks').click();
  await until(() => hub.starts('tasks').length === 1, 'the start');
  const origin = `http://127.0.0.1:${hub.port}`;
  for (const line of seen) {
    const [, url = ''] = line.split(' ');
    // The hub's mark is drawn by the page: a blob: URL of its own origin, nothing on the network.
    expect(url.replace(/^blob:/, '').startsWith(`${origin}/`), line).toBe(true);
  }
  expect(seen.some((l) => l.includes('/api/hub/apps'))).toBe(true);
});

test('without a link the page asks for one, and a refused code is the same', async ({ page, hub }) => {
  await page.goto(`http://127.0.0.1:${hub.port}/`);
  await expect(page.getByRole('heading', { name: 'Open the hub with its link' })).toBeVisible();
  await page.goto(`http://127.0.0.1:${hub.port}/#pair=${'0'.repeat(32)}`);
  await expect(page.getByRole('heading', { name: 'Open the hub with its link' })).toBeVisible();
});

test('an empty machine shows empty areas in words and every app below', async ({ page, hubOn }) => {
  const empty: Machine = {
    tasks: { native: false, web: false, vault: false },
    rules: false,
    docmap: false,
    ai: 'none',
  };
  const hub = await hubOn(empty);
  await hub.open(page);
  await expect(page.getByText('No app is installed on this machine yet.')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Install or download' }).getByRole('listitem')).toHaveCount(9);
  await expect(page.locator('.kit-brand img')).toHaveAttribute('src', /hub-desktop-small[^/]*\.svg$/);
});

test('a running app of the kit can be stopped from the menu, once, and the others cannot', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasksRunning: true });
  await hub.open(page);
  await expect(tile(page, 'tasks')).toContainText('Running');
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  await page.getByRole('menuitem', { name: 'Stop' }).click();
  await expect(page.getByRole('status')).toContainText('Stopping Tasks');
  // The program of the app is asked with the one word, nothing else.
  await until(() => hub.starts('tasks').length === 1, 'the program was asked to stop');
  expect(hub.starts('tasks')).toEqual([['stop']]);
  // An app that is not of the kit has no Stop to press.
  await tile(page, 'docmap').focus();
  await page.keyboard.press('Shift+Enter');
  await expect(page.getByRole('menuitem', { name: 'Stop' })).toBeDisabled();
});

test('the overlay hides and orders tiles, and an app it hides is not there to start', async ({ page, hubOn }) => {
  const hub = await hubOn({
    ...FULL,
    overlay: JSON.stringify({ schema: 'hub-catalog/1', hidden: ['docmap', 'streamtap'], order: ['ai', 'rules'] }),
  });
  await hub.open(page);
  await expect(tile(page, 'docmap')).toHaveCount(0);
  await expect(tile(page, 'streamtap')).toHaveCount(0);
  const order = await page.locator('[data-tile]').evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset['tile']));
  expect(order.slice(0, 3)).toEqual(['ai', 'rules', 'tasks']);
});

test('an overlay of a newer schema is ignored and the hub still runs', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, overlay: JSON.stringify({ schema: 'hub-catalog/2', hidden: ['tasks'] }) });
  await hub.open(page);
  await expect(tile(page, 'tasks')).toBeVisible();
});

test('the tiles fill the width, and what is not installed stands below what is', async ({ page, hub }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  await hub.open(page);
  const installed = await page.getByRole('region', { name: 'Installed' }).boundingBox();
  const other = await page.getByRole('region', { name: 'Install or download' }).boundingBox();
  if (!installed || !other) throw new Error('a section of the tiles is not drawn');
  expect(other.y).toBeGreaterThanOrEqual(installed.y + installed.height);
  expect(other.x).toBe(installed.x);
  // The page less the padding of main (1rem on each side).
  expect(installed.width).toBeGreaterThan(1000);
});

test('one row holds the areas, Options and the Help menu; the arrow keys walk the areas', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  // Logo, Apps, Testing, Options (a float), Help (a menu), and Sign out at the right end: all in the one header row.
  await expect(page.getByRole('navigation', { name: 'Areas of the hub' }).getByRole('button')).toHaveText(['Apps', 'Testing']);
  const header = page.locator('header.bar');
  const bar = await header.boundingBox();
  let left = 0;
  for (const name of ['Apps', 'Testing', 'Options', 'Help', 'Sign out']) {
    const box = await header.getByRole(name === 'Help' ? 'menuitem' : 'button', { name, exact: true }).boundingBox();
    expect(box && bar && box.y >= bar.y && box.y + box.height <= bar.y + bar.height, name).toBe(true);
    expect(box?.x, name).toBeGreaterThan(left);
    left = box?.x ?? 0;
  }
  await area(page, 'Apps').focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('region', { name: 'Testing' })).toBeVisible();
  // The row of the tools is for Apps only: the filter is gone from the other areas, and back with Apps.
  await expect(page.getByRole('searchbox')).toHaveCount(0);
  await page.keyboard.press('Home');
  await expect(page.getByRole('searchbox')).toBeVisible();
  await page.keyboard.press('End');
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
});

test('the look is picked in the options, shows at once, and is kept over a reload', async ({ page, hub }) => {
  await hub.open(page);
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Dark' }).check();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Follow the system' }).check();
  await expect(page.locator('html')).not.toHaveAttribute('data-theme');
});

test('the options are one float: the page stays usable, Escape gives the focus back, a tab walks with the arrow keys', async ({ page, hub }) => {
  await hub.open(page);
  const opener = page.getByRole('button', { name: 'Options', exact: true });
  await opener.focus();
  await page.keyboard.press('Enter');
  await expect(options(page).getByRole('tab')).toHaveText(['General', 'Updates', 'CI watcher', 'About']);
  await expect(options(page).getByRole('tab', { name: 'General' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(options(page).getByRole('tabpanel', { name: 'Updates' })).toBeVisible();
  await page.keyboard.press('End');
  await expect(page.locator('[data-about]')).toContainText(/Hub \S+/);
  // Apps stays the area in front, and the address names no page of the options.
  await expect(area(page, 'Apps')).toHaveAttribute('aria-current', 'page');
  expect(new URL(page.url()).hash).toBe('');
  // Not modal: the filter behind it takes text while the options are open.
  await page.getByRole('searchbox').fill('rules');
  await expect(tile(page, 'tasks')).toHaveCount(0);
  await expect(options(page)).toBeVisible();
  // Asked for again, the focus goes back into the float; Escape closes it and gives the focus to what opened it first.
  await opener.click();
  await expect(options(page).getByRole('tab', { name: 'About' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(options(page)).toBeHidden();
  await expect(opener).toBeFocused();
});

test('the options are as wide as their content, and no text is wider than it reads well', async ({ page, hub }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await hub.open(page);
  const width = async (locator: import('@playwright/test').Locator) => (await locator.boundingBox())?.width ?? 0;
  await openOptions(page, 'General');
  const general = await width(options(page));
  await openOptions(page, 'About');
  const about = await width(options(page));
  expect(general).toBeGreaterThan(200);
  expect(general).toBeLessThan(about);
  expect(about).toBeLessThan(800);
  for (const name of ['General', 'Updates', 'CI watcher', 'About']) {
    await openOptions(page, name);
    // 70 characters of the page's own font (`ch`), and a pixel for rounding.
    const wide = await options(page).getByRole('tabpanel').evaluate((panel) => {
      const probe = document.createElement('div');
      probe.style.width = '70ch';
      panel.append(probe);
      const limit = probe.getBoundingClientRect().width;
      probe.remove();
      return [...panel.querySelectorAll('p, label, legend')].filter((el) => el.getBoundingClientRect().width > limit + 1).length;
    });
    expect(wide, name).toBe(0);
  }
});

test('what was typed in the options and not saved is still there on another tab and after closing them', async ({ page, hub }) => {
  await hub.open(page);
  const minutes = page.getByRole('spinbutton', { name: 'Minutes between two rounds' });
  const tasks = page.locator('[data-auto-updates]').getByRole('checkbox', { name: 'Tasks', exact: true });
  const asks = () =>
    page.evaluate(() => {
      const event = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });
  await openOptions(page, 'CI watcher');
  await expect(minutes).toHaveValue('5');
  await minutes.fill('7');
  await openOptions(page, 'Updates');
  await tasks.check();
  await openOptions(page, 'CI watcher');
  await expect(minutes).toHaveValue('7');
  await closeOptions(page);
  // The browser asks before the tab goes, also while the options are closed.
  expect(await asks()).toBe(true);
  await openOptions(page, 'Updates');
  await expect(tasks).toBeChecked();
  await tasks.uncheck();
  await openOptions(page, 'CI watcher');
  await expect(minutes).toHaveValue('7');
  await minutes.fill('5');
  expect(await asks()).toBe(false);
});

test('in a narrow window the options are a sheet at the lower edge, and a message stands above it', async ({ page, hub }) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await hub.open(page);
  await openOptions(page, 'CI watcher');
  const sheet = await options(page).boundingBox();
  expect(sheet?.x).toBe(0);
  expect(sheet?.width).toBe(390);
  expect((sheet?.y ?? 0) + (sheet?.height ?? 0)).toBe(700);
  // The box of the switch stands beside its words, not above them.
  const label = await options(page).locator('label.switch').boundingBox();
  const box = await options(page).getByRole('checkbox', { name: /CI watcher/ }).boundingBox();
  const middle = (b: typeof box) => (b ? b.y + b.height / 2 : 0);
  expect(Math.abs(middle(box) - middle(label))).toBeLessThan(3);
  await page.getByRole('spinbutton', { name: 'Minutes between two rounds' }).fill('12');
  await options(page).getByRole('button', { name: 'Save' }).click();
  const message = page.getByText('The CI watcher runs every 12 min.');
  await expect(message).toBeVisible();
  // "Visible" does not say that nothing lies over it: what is drawn at its middle is the message.
  const onTop = await message.evaluate((el) => {
    const box = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
  });
  expect(onTop).toBe(true);
});

test('the language is picked in the options, kept over a reload, and speaks German', async ({ page, hub }) => {
  await hub.open(page);
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Deutsch' }).check();
  await expect(page.locator('html')).toHaveAttribute('lang', 'de');
  // The options, the headings and a tile's words follow at once, without a reload.
  await expect(options(page).getByRole('heading', { name: 'Optionen' })).toBeVisible();
  await expect(options(page).getByRole('button', { name: 'Optionen schließen' })).toBeVisible();
  await expect(page.getByRole('radio', { name: 'Dunkel' })).toBeVisible();
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('lang', 'de');
  await expect(page.getByRole('region', { name: 'Installiert' })).toBeVisible();
  await expect(tile(page, 'tasks')).toContainText('Beendet');
  await expect(page.getByRole('button', { name: 'Alles aktualisieren' })).toBeVisible();
  await openOptions(page, 'Allgemein');
  await page.getByRole('radio', { name: 'Dem Browser folgen' }).check();
  // The browser of the test speaks English: that is what the page follows now.
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(options(page).getByRole('tab', { name: 'General' })).toBeVisible();
});

test('a reason the hub sends is shown in the language of the page', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'broken' });
  await hub.open(page);
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Deutsch' }).check();
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  await expect(monitor).toContainText(
    'Der Testing-Export lässt sich nicht anzeigen: der Export-Ordner enthält keine testing-export.json',
  );
  expect(await monitor.innerText()).not.toContain('the export folder');
});

test('a refusal of the hub at the start is said in the language of the page', async ({ page, hub }) => {
  await hub.open(page);
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Deutsch' }).check();
  await page.route('**/api/hub/apps', (route) =>
    route.fulfill({
      status: 500,
      contentType: 'application/json',
      body: JSON.stringify({ error: { code: 'internal', message: 'no session could be made' } }),
    }),
  );
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Der Hub antwortet nicht' })).toBeVisible();
  await expect(page.getByRole('alert').filter({ hasText: 'es ließ sich keine Sitzung erzeugen' })).toHaveCount(1);
});

test('without an export folder the page shows no monitor', async ({ page, hub }) => {
  await hub.open(page);
  await expect(area(page, 'Testing')).toHaveCount(0);
});

test('the monitor shows a light for each repository of the export, red first, in words', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  await expect(monitor).toContainText('Export of 2026-11-01 10:00:00 UTC');
  const rows = await monitor.locator('[data-repo]').evaluateAll((els) =>
    els.map((e) => [(e as HTMLElement).dataset['repo'], (e as HTMLElement).dataset['light'], e.textContent?.replace(/\s+/g, ' ').trim()]),
  );
  expect(rows.map((r) => r[0])).toEqual(['alpha.nvim', 'gamma.nvim', 'beta.nvim', 'delta.nvim']);
  expect(rows.map((r) => r[1])).toEqual(['red', 'amber', 'green', 'unknown']);
  expect(rows[0]?.[2]).toContain('Red');
  expect(rows[0]?.[2]).toContain('local red (3 failing)');
  expect(rows[1]?.[2]).toContain('2 outdated');
  expect(rows[2]?.[2]).toContain('CI success');
  // What the check of a commit and the proof of a tree say, with where and when; the later proof counts (green above).
  expect(rows[2]?.[2]).toMatch(/quick commit check regression, no proof \(WSL2, Linux, [\d,]+ days? ago\)/);
  expect(rows[2]?.[2]).toMatch(/tree proven \(snapshot, Windows, [\d,]+ days? ago\)/);
  // "None" and "not said" are two answers.
  expect(rows[0]?.[2]).toContain('no commit check');
  expect(rows[1]?.[2]).toContain('commit check unknown');
  expect(rows[3]?.[2]).toContain('nothing recorded');
  // The hub reads, it starts nothing and writes nothing of the export.
  expect(hub.starts('tasks')).toEqual([]);
});

test('a hub of a test says in its section Testing that the CI watcher does not run', async ({ page, hubOn }) => {
  // The hub of this test has the variables of a test (a config folder of its own, no browser): whatever its
  // settings say, it never writes into a vault (`ciwatch::allowed`).
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  await expect(monitor.locator('[data-ci="off"]')).toHaveText('The CI watcher does not run: the hub runs for a test.');
  await expect(monitor.getByRole('list', { name: 'Hints of the CI watcher' })).toHaveCount(0);
});

test('the options save the interval and the switch of the CI watcher into config.json', async ({ page, hub }) => {
  await hub.open(page);
  await openOptions(page, 'CI watcher');
  const options = page.getByRole('form', { name: 'CI watcher' });
  const minutes = options.getByRole('spinbutton', { name: 'Minutes between two rounds' });
  const save = options.getByRole('button', { name: 'Save' });
  await expect(minutes).toHaveValue('5');
  await expect(save).toBeDisabled();

  // Outside the bounds: said at the field, nothing is sent. The button is not locked: sending says what is wrong and
  // puts the focus on the field.
  for (const out of ['0', '61']) {
    await minutes.fill(out);
    await expect(options.locator('#ci-interval-help')).toHaveText('The interval is 1 to 60 minutes.');
    await expect(minutes).toHaveAttribute('aria-invalid', 'true');
    await expect(save).toBeEnabled();
    await save.focus();
    await save.click();
    await expect(minutes).toBeFocused();
    expect(hub.settings()['ci_watch_interval_min']).toBeUndefined();
  }
  // An emptied field is wrong as well, and does not leave the page asking nothing.
  await minutes.fill('');
  await save.click();
  await expect(minutes).toBeFocused();

  await minutes.fill('12');
  await save.click();
  await expect(page.getByText('The CI watcher runs every 12 min.')).toBeVisible();
  expect(hub.settings()['ci_watch_interval_min']).toBe(12);
  expect(hub.settings()['ci_watch']).toBeUndefined();
  // The page shows what the hub kept, after a new load as well.
  await page.reload();
  await openOptions(page, 'CI watcher');
  await expect(options.getByRole('spinbutton', { name: 'Minutes between two rounds' })).toHaveValue('12');

  await options.getByRole('checkbox', { name: /CI watcher/ }).uncheck();
  await expect(minutes).toBeDisabled();
  await save.click();
  await expect(page.getByText('The CI watcher is switched off.')).toBeVisible();
  expect(hub.settings()['ci_watch']).toBe(false);
  expect(hub.settings()['ci_watch_interval_min']).toBe(12);
});

test('the page asks before the tab is left while an option is changed and not saved', async ({ page, hub }) => {
  await hub.open(page);
  await openOptions(page, 'CI watcher');
  const asks = () =>
    page.evaluate(() => {
      const event = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });
  const minutes = page.getByRole('form', { name: 'CI watcher' }).getByRole('spinbutton', { name: 'Minutes between two rounds' });
  expect(await asks()).toBe(false);
  await minutes.fill('7');
  expect(await asks()).toBe(true);
  await minutes.fill('5');
  expect(await asks()).toBe(false);
});

test('a red row opens its red cases by file and line, as text, and closes them again', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  // Only the red row offers its cases.
  await expect(monitor.getByRole('button', { name: 'Red cases' })).toHaveCount(1);
  const button = monitor.locator('[data-repo="alpha.nvim"]').getByRole('button', { name: 'Red cases' });
  await expect(button).toHaveAttribute('aria-expanded', 'false');
  await button.click();
  await expect(button).toHaveAttribute('aria-expanded', 'true');
  const cases = page.getByRole('region', { name: 'Red cases of alpha.nvim' });
  await expect(cases.locator('[data-case]')).toHaveCount(2);
  expect(await cases.locator('[data-case]').evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset['case']))).toEqual([
    'TESTS/a_spec.lua:20',
    'TESTS/z_spec.lua:4',
  ]);
  const first = cases.locator('[data-case]').first();
  await expect(first).toContainText('failed');
  await expect(first).toContainText('reader › case at 20');
  // The markup of a message is text: shown as it is, never an element, never run.
  await expect(first).toContainText('<img src=x onerror="window.pwned=1"> expected two');
  await expect(cases.locator('img')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { pwned?: number }).pwned)).toBeUndefined();
  await expect(first.locator('dt')).toHaveText(['Expected', 'Actual']);
  await expect(cases).toContainText('1 more red case is not shown.');
  await button.click();
  await expect(cases).toHaveCount(0);
  expect(hub.starts('tasks')).toEqual([]);
});

test('a row asks testing-desktop for a run with open --run and its key; Testing asks before it runs', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testing: true, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  const runs: string[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST' && r.url().endsWith('/api/hub/monitor/run')) runs.push(r.postData() ?? '');
  });
  // Every row of the export offers a run; none says Testing is missing.
  await expect(monitor.locator('[data-run]')).toHaveCount(4);
  await expect(monitor.locator('[data-no-run]')).toHaveCount(0);
  await monitor.getByRole('button', { name: 'Run the tests of alpha.nvim in Testing' }).click();
  await expect(page.getByText('Testing opens and asks before alpha.nvim runs.')).toBeVisible();
  await until(() => hub.starts('testing').length === 1, 'the start of testing-desktop');
  expect(hub.starts('testing')).toEqual([['open', '--run', 'alpha.nvim-0123456789ab']]);
  // One click is one request; the hub opens no page itself (testing-desktop does, with its own pairing code).
  expect(runs).toEqual([JSON.stringify({ key: 'alpha.nvim-0123456789ab' })]);
  expect(hub.opened()).toEqual([]);
  expect(hub.starts('tasks')).toEqual([]);
});

test('a red case asks for a run of its file', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testing: true, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  await page.locator('[data-repo="alpha.nvim"]').getByRole('button', { name: 'Red cases' }).click();
  const cases = page.getByRole('region', { name: 'Red cases of alpha.nvim' });
  await expect(cases.locator('[data-run-file]')).toHaveCount(2);
  await cases.getByRole('button', { name: 'Run this file in Testing: TESTS/z_spec.lua of alpha.nvim' }).click();
  await expect(page.getByText('Testing opens and asks before TESTS/z_spec.lua of alpha.nvim runs.')).toBeVisible();
  await until(() => hub.starts('testing').length === 1, 'the start of testing-desktop');
  expect(hub.starts('testing')).toEqual([['open', '--run', 'alpha.nvim-0123456789ab', '--file', 'TESTS/z_spec.lua']]);
});

test('a key the export does not have starts nothing, and the page says so', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testing: true, testingExport: 'fleet' });
  // The page asks for a repository the export does not have (a page that was open while the export changed).
  await page.route('**/api/hub/monitor/run', (route) =>
    route.continue({ postData: JSON.stringify({ key: 'omega.nvim-0123456789ab' }) }),
  );
  await hub.open(page);
  await openTab(page, 'Testing');
  await page.getByRole('button', { name: 'Run the tests of alpha.nvim in Testing' }).click();
  await expect(page.getByText('The export no longer has this: the monitor is read again.')).toBeVisible();
  await new Promise((r) => setTimeout(r, 500));
  expect(hub.starts('testing')).toEqual([]);
});

test('without testing-desktop the monitor offers no run and says how to get one', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  await expect(monitor.locator('[data-no-run]')).toHaveText('Install Testing to start a run from here.');
  await expect(monitor.locator('[data-run]')).toHaveCount(0);
  await monitor.locator('[data-repo="alpha.nvim"]').getByRole('button', { name: 'Red cases' }).click();
  await expect(page.getByRole('region', { name: 'Red cases of alpha.nvim' }).locator('[data-case]')).toHaveCount(2);
  await expect(monitor.locator('[data-run-file]')).toHaveCount(0);
});

test('an export that cannot be read is said in a sentence, without its path', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'broken' });
  await hub.open(page);
  await openTab(page, 'Testing');
  const monitor = page.getByRole('region', { name: 'Testing' });
  await expect(monitor).toContainText('The testing export cannot be shown: the export folder has no testing-export.json');
  expect(await monitor.innerText()).not.toContain(hub.root);
  // The apps are there all the same.
  await openTab(page, 'Apps');
  await expect(tile(page, 'tasks')).toBeVisible();
});

test('About: the links, and the hub of a test asks GitHub for nothing', async ({ page, hub }) => {
  const outside: string[] = [];
  page.on('request', (r) => {
    // blob: and data: are the page's own; a request to any other host is outside.
    const url = new URL(r.url());
    if (/^https?:$/.test(url.protocol) && url.hostname !== '127.0.0.1') outside.push(r.url());
  });
  await hub.open(page);
  await openOptions(page, 'About');
  await expect(page.getByRole('link', { name: 'GitHub repository' })).toHaveAttribute('href', 'https://github.com/WKDSteve/hub-desktop');
  await expect(page.getByRole('link', { name: 'License: MIT' })).toHaveAttribute(
    'href',
    'https://github.com/WKDSteve/hub-desktop/blob/main/LICENSE',
  );
  await page.getByRole('button', { name: 'Check the hub for updates' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'This hub does not ask GitHub.' })).toBeVisible();
  expect(outside).toEqual([]);
});

test('Versions: from the Help menu and from About, with the kit, and Escape gives the focus back', async ({ page, hub }) => {
  await hub.open(page);
  await page.getByRole('menuitem', { name: 'Help' }).click();
  await page.getByRole('menuitem', { name: 'Versions' }).click();
  const versions = page.getByRole('dialog', { name: 'Versions' });
  await expect(versions).toBeVisible();
  await expect(versions).toContainText('hub-desktop');
  await expect(versions).toContainText(/appkit\s*v\d+\.\d+\.\d+/);
  await expect(versions).toContainText('Desktop app');
  const seen = await new AxeBuilder({ page }).include('dialog.versions').analyze();
  expect(seen.violations.map((v) => v.id)).toEqual([]);
  // The keys of the page stay quiet while the window is open.
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Documentation' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(versions).toHaveCount(0);
  await openOptions(page, 'About');
  const button = page.getByRole('button', { name: 'Versions' });
  await button.click();
  await versions.getByRole('button', { name: 'Close' }).click();
  await expect(versions).toHaveCount(0);
  await expect(button).toBeFocused();
});

test('About: the hub is asked for its releases, and the newest version release is a link', async ({ page, hub }) => {
  // What a hub of a person answers is played here: the hub of the tests asks nothing.
  let answer = { release: 'v0.2.0', build: 'abc1234' } as { release: string | null; build: string | null };
  await page.route('**/api/hub/hello', async (route) => {
    const doc = await (await route.fetch()).json();
    await route.fulfill({ json: { ...doc, build: 'abc1234' } });
  });
  // A hub of the rolling channel (the hub of the tests is a local build, which is compared with nothing).
  await page.route('**/api/hub/updates', async (route) => {
    const doc = await (await route.fetch()).json();
    await route.fulfill({ json: { ...doc, hub: { ...doc.hub, channel: 'rolling' } } });
  });
  await page.route('**/api/hub/check-self', (route) => route.fulfill({ json: answer }));
  await hub.open(page);
  await openOptions(page, 'About');
  const check = page.getByRole('button', { name: 'Check the hub for updates' });
  await check.click();
  await expect(page.locator('[data-hub-update]')).toHaveText('The hub is current.');
  await expect(page.getByRole('link', { name: 'Version release v0.2.0' })).toHaveAttribute(
    'href',
    'https://github.com/WKDSteve/hub-desktop/releases/tag/v0.2.0',
  );
  answer = { release: null, build: '1234567' };
  await check.click();
  await expect(page.locator('[data-hub-update]')).toContainText('GitHub has a newer build of the hub: 1234567.');
  await expect(page.getByText('There is no version release yet.')).toBeVisible();
  // The hub of the tests stands on the workstation: why, and no button.
  await expect(page.locator('[data-hub-update-why]')).toContainText('not on the workstation');
  await expect(page.getByRole('button', { name: 'Update the hub' })).toHaveCount(0);
});

test('Help: the menu by keyboard, the shortcuts, the question mark, in both languages', async ({ page, hub }) => {
  await hub.open(page);
  await page.keyboard.press('Alt+h');
  await page.getByRole('menuitem', { name: 'Keyboard shortcuts' }).press('Enter');
  const help = page.getByRole('dialog', { name: 'Documentation' });
  await expect(help).toBeVisible();
  await expect(help.getByRole('article')).toContainText('the menu of the tile');
  // The keys of the page stay quiet while the window is open.
  await page.keyboard.press('Escape');
  await expect(help).toBeHidden();
  await page.keyboard.press('?');
  await expect(help).toBeVisible();
  await help.getByRole('searchbox').fill('update all');
  await expect(help.getByRole('article')).toContainText('one after the other');
  // The first Escape empties the search, the second closes the window.
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(help).toBeHidden();
  // The About entry of the menu opens the options on that page, with the focus there.
  await page.getByRole('menuitem', { name: 'Help' }).click();
  await page.getByRole('menuitem', { name: 'About the hub' }).click();
  await expect(page.locator('[data-about]')).toBeVisible();
  await expect(options(page).getByRole('tab', { name: 'About' })).toBeFocused();
  await openOptions(page, 'General');
  await page.getByRole('radio', { name: 'Deutsch' }).check();
  await page.getByRole('menuitem', { name: 'Hilfe' }).click();
  await page.getByRole('menuitem', { name: 'Tastenkürzel' }).click();
  await expect(page.getByRole('dialog', { name: 'Dokumentation' }).getByRole('article')).toContainText('das Menü der Kachel');
});

// APG modal dialog, for the one dialog of the hub: the focus goes in, Tab never reaches the page behind it, Escape
// closes it, and the focus is back where it was.
test('the help window holds the focus and gives it back', async ({ page, hub }) => {
  await hub.open(page);
  const opener = page.getByRole('menuitem', { name: 'Help', exact: true });
  await opener.focus();
  await page.keyboard.press('?');
  const help = page.getByRole('dialog', { name: 'Documentation' });
  await expect(help).toBeVisible();
  const at = (): Promise<string> =>
    help.evaluate((d) => {
      const el = document.activeElement;
      // between the last and the first field the browser has the focus itself, which the page sees as its body
      return el === null || el === document.body ? 'browser' : d.contains(el) ? 'inside' : 'outside';
    });
  await expect.poll(at).toBe('inside');
  const seen: string[] = [];
  for (const key of ['Shift+Tab', 'Shift+Tab', 'Shift+Tab', 'Tab', 'Tab', 'Tab', 'Tab', 'Tab', 'Tab']) {
    await page.keyboard.press(key);
    seen.push(await at());
  }
  expect(seen).not.toContain('outside');
  expect(seen).toContain('inside');
  await page.keyboard.press('Escape');
  if (await help.isVisible()) await page.keyboard.press('Escape');
  await expect(help).toBeHidden();
  await expect(opener).toBeFocused();
});

test('Testing and the options are loaded with the first opening, not with the start', async ({ page, hub }) => {
  const asked: string[] = [];
  page.on('request', (r) => {
    if (/\/assets\/areas-[^/]+\.js$/.test(r.url())) asked.push(r.url());
  });
  await hub.open(page);
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
  expect(asked).toEqual([]);
  await openOptions(page, 'General');
  await openOptions(page, 'About');
  expect(asked).toHaveLength(1);
});

test('an area or the options that could not be loaded say so, and the page stays usable', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await page.route(/\/assets\/areas-[^/]+\.js$/, (route) => route.abort());
  await hub.open(page);
  await page.locator('#open-options').click();
  await expect(page.getByRole('alert').filter({ hasText: 'The options could not be loaded. Load the page again.' })).toBeVisible();
  await openTab(page, 'Testing');
  // in main: the toast of the kit keeps an alert region of its own
  await expect(page.getByRole('main').getByRole('alert')).toHaveText('This area could not be loaded. Load the page again.');
  await openTab(page, 'Apps');
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
});

test('opening the page waits for the hub, however long its first answers take', async ({ page, hub }) => {
  // Longer than the five seconds an `expect` waits, as on a loaded machine.
  await page.route('**/api/hub/apps', async (route) => {
    await new Promise((done) => setTimeout(done, 6_000));
    await route.continue();
  }, { times: 1 });
  await hub.open(page);
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
});

test('the area in front is in the address: a reload opens it again, Back and Forward walk the areas', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  // The pairing code left the address, and the start names no area.
  expect(new URL(page.url()).hash).toBe('');
  await openTab(page, 'Testing');
  expect(new URL(page.url()).hash).toBe('#view=testing');

  await page.reload();
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
  expect(new URL(page.url()).hash).toBe('#view=testing');

  await openTab(page, 'Apps');
  expect(new URL(page.url()).hash).toBe('');
  await page.goBack();
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
  await page.goBack();
  await expect(area(page, 'Apps')).toHaveAttribute('aria-current', 'page');
  expect(new URL(page.url()).hash).toBe('');
  // Walking the history wrote no entry of its own: Forward still leads to Testing and to Apps after it.
  await page.goForward();
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
  await page.goForward();
  await expect(area(page, 'Apps')).toHaveAttribute('aria-current', 'page');
});

test('an address that names no area of the hub opens Apps and is put right; a hidden area waits in the address', async ({ page, hub }) => {
  await hub.open(page);
  await page.evaluate(() => {
    window.location.hash = '#view=nowhere';
  });
  await expect.poll(() => new URL(page.url()).hash).toBe('');
  await expect(area(page, 'Apps')).toHaveAttribute('aria-current', 'page');
  // The options and About were areas once: an old link opens Apps.
  await page.evaluate(() => {
    window.location.hash = '#view=options';
  });
  await expect.poll(() => new URL(page.url()).hash).toBe('');
  // Testing has nothing to show on this machine: the page shows Apps, the address keeps what was asked for.
  await page.evaluate(() => {
    window.location.hash = '#view=testing';
  });
  await expect(area(page, 'Apps')).toHaveAttribute('aria-current', 'page');
  expect(new URL(page.url()).hash).toBe('#view=testing');
  await expect(area(page, 'Testing')).toHaveCount(0);
});

test('a pairing link pasted into the open tab pairs again and opens its area', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await hub.open(page);
  // The session is gone (as after a restart of the hub), and a new link is pasted into the same tab.
  await page.evaluate(() => window.sessionStorage.clear());
  const paired = page.waitForResponse((r) => new URL(r.url()).pathname.endsWith('/auth/exchange') && r.request().method() === 'POST');
  await page.evaluate((to) => {
    window.location.hash = to;
  }, `${new URL(hub.link()).hash}&view=testing`);
  expect((await paired).ok()).toBe(true);
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
  await expect.poll(() => new URL(page.url()).hash).toBe('#view=testing');
});

test('a link with an area opens it once the page is paired', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, testingExport: 'fleet' });
  await page.goto(`${hub.link()}&view=testing`);
  await expect(area(page, 'Testing')).toHaveAttribute('aria-current', 'page');
  expect(new URL(page.url()).hash).toBe('#view=testing');
});

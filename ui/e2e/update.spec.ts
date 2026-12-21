import { DEMO, DEMO_BUILDS, expect, FULL, PAGE_AFTER, PAGE_BEFORE, TAG_HUB, test, openTab } from './fixture';

// Updates through the real hub. The machine of the tests is the workstation (see the fixture): the programs are never
// installed, the clone of tasks-web is a real git clone one commit behind an origin in the folder of the test.

const tile = (page: import('@playwright/test').Page, id: string) => page.locator(`[data-tile="${id}"]`);

function updateRequests(page: import('@playwright/test').Page): string[] {
  const seen: string[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST' && /\/api\/hub\/(apps\/[^/]+\/update|update-all)$/.test(r.url())) seen.push(r.url());
  });
  return seen;
}

test('the menu of a tile updates its clone, and the program is left on the workstation', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasksWebClone: 'behind' });
  const asked = updateRequests(page);
  await hub.open(page);
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  await page.getByRole('menuitem', { name: 'Update', exact: true }).click();
  // The tile says it first (the click leaves the person on the Apps tab), then the Updates tab has the details.
  await expect(tile(page, 'tasks')).toContainText('Updated: reload its open page', { timeout: 20_000 });
  await openTab(page, 'Updates');
  const updates = page.getByRole('region', { name: 'Updates' });
  await expect(updates).toContainText('Updated: reload its open page');
  await expect(updates).toContainText('Web page: updated');
  await expect(updates).toContainText('Program: not updated, not on the workstation');
  expect(hub.file('Repos/tasks-web/tasks.html')).toBe(PAGE_AFTER);
  expect(asked).toHaveLength(1);
  // The output is text: the lines of git, the check of the sums.
  await updates.getByText('Output of Tasks').click();
  await expect(updates.locator('pre')).toContainText('$ git pull --ff-only');
  await expect(updates.locator('pre')).toContainText('tasks.html: matches SHA256SUMS.');
  // Nothing was started or installed: no program of the machine logged a run.
  expect(hub.starts('tasks')).toEqual([]);
});

test('"Update output" in the menu of a tile jumps to the output of its last update', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasksWebClone: 'behind' });
  await hub.open(page);
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  // Nothing has run yet: the entry says so instead of jumping to an empty page.
  await expect(page.getByRole('menuitem', { name: /Update output/ })).toBeDisabled();
  await page.keyboard.press('Escape');
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  await page.getByRole('menuitem', { name: 'Update', exact: true }).click();
  await expect(tile(page, 'tasks')).toContainText('Updated: reload its open page', { timeout: 20_000 });
  // Still on the Apps tab, as before; the entry takes the person to the lines of git.
  await expect(page.getByRole('tab', { name: 'Apps' })).toHaveAttribute('aria-selected', 'true');
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  await page.getByRole('menuitem', { name: /Update output/ }).click();
  await expect(page.getByRole('tab', { name: 'Updates' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.locator('[data-update-item="tasks"] pre')).toContainText('$ git pull --ff-only');
});

test('update all leaves a clone with local changes as it is and says why', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...FULL, tasksWebClone: 'dirty' });
  const asked = updateRequests(page);
  await hub.open(page);
  const all = page.getByRole('button', { name: 'Update all' });
  await expect(all).toBeEnabled();
  await all.click();
  await openTab(page, 'Updates');
  await expect(page.getByRole('region', { name: 'Updates' })).toContainText('Update failed: the clone has local changes', {
    timeout: 20_000,
  });
  // The message of the round (one app was queued: the only one with something to update here).
  await expect(page.getByText('Tasks: Update failed: the clone has local changes.')).toBeVisible();
  expect(hub.file('Repos/tasks-web/tasks.html')).toContain('a change of the person');
  expect(hub.file('Repos/tasks-web/tasks.html')).toContain(PAGE_BEFORE.trim());
  expect(asked.filter((u) => u.endsWith('/update-all'))).toHaveLength(1);
  await expect(all).toBeEnabled();
});

test('with nothing to update on the machine, update all and the entry of the menu say why they cannot', async ({
  page,
  hub,
}) => {
  const asked = updateRequests(page);
  await hub.open(page);
  await expect(page.getByRole('button', { name: 'Update all' })).toBeDisabled();
  await tile(page, 'tasks').focus();
  await page.keyboard.press('Shift+Enter');
  const entry = page.getByRole('menuitem', { name: 'Update', exact: true });
  await expect(entry).toBeDisabled();
  await entry.hover();
  await expect(page.getByRole('tooltip')).toContainText('not on the workstation');
  expect(asked).toEqual([]);
  await expect(page.getByRole('region', { name: 'Updates' })).toHaveCount(0);
});

// The program is never installed in these tests (the machine is the workstation), so what the hub found of the
// attestation is given to the page as the hub would: the real answer, with a finished job of the program added.
for (const [word, state, result, text] of [
  ['attested', 'done', 'installed', 'Attestation: verified, built by the workflow of its repository'],
  ['not_checked', 'done', 'installed', 'Attestation: not checked'],
  ['failed', 'failed', 'attestation_failed', 'Attestation: does not verify, nothing was installed'],
] as const) {
  test(`the updates say what came of the attestation: ${word}`, async ({ page, hub }) => {
    await page.route('**/api/hub/updates', async (route) => {
      const real = await route.fetch();
      const doc = (await real.json()) as { apps: { id: string; job: unknown }[] };
      for (const app of doc.apps) {
        if (app.id !== 'tasks') continue;
        app.job = {
          state,
          step: null,
          parts: [{ part: 'native', outcome: state === 'done' ? 'ok' : 'failed', result }],
          lines: ['$ gh attestation verify tasks-hub-windows-x86_64.exe -R WKDSteve/tasks-desktop'],
          reload: false,
          attestation: word,
        };
      }
      await route.fulfill({ response: real, json: doc });
    });
    await hub.open(page);
    await openTab(page, 'Updates');
    const updates = page.getByRole('region', { name: 'Updates' });
    await expect(updates.locator(`[data-attestation="${word}"]`)).toContainText(text);
    if (word === 'failed') {
      await expect(updates).toContainText('Update failed: its attestation does not verify');
    } else {
      await expect(updates).toContainText('Program: installed');
    }
  });
}

test('on the demo machine the badge asks the fake of the releases, never GitHub, and the tile offers its update', async ({
  page,
  hubOn,
}) => {
  const hub = await hubOn(DEMO);
  const github: string[] = [];
  const fake: string[] = [];
  page.on('request', (r) => {
    const url = new URL(r.url());
    if (url.hostname === 'api.github.com') github.push(r.url());
    else if (url.pathname.endsWith('/releases/tags/latest')) fake.push(r.url());
  });
  await hub.open(page);
  await expect(tile(page, 'tasks')).toBeVisible();
  await page.getByRole('button', { name: 'Check for updates' }).click();
  const button = page.getByRole('button', { name: 'Update Tasks' });
  await expect(button).toBeVisible();
  await expect(tile(page, 'tasks')).toContainText('Update available');
  // Asked at the fake the hub named (its connect-src allowed it), about tasks-desktop, and nothing of GitHub.
  expect(fake.some((u) => u.includes('/repos/WKDSteve/tasks-desktop/'))).toBe(true);
  expect(fake.every((u) => u.startsWith('http://127.0.0.1:'))).toBe(true);
  expect(github).toEqual([]);
  // The build the fake named is the one kept for the badge (apart from what GitHub named).
  const kept = await page.evaluate(() =>
    Object.entries(localStorage)
      .filter(([k]) => k.startsWith('hub-desktop.update.'))
      .map(([k, v]) => [k, (JSON.parse(v) as { available: string | null }).available]),
  );
  expect(kept).toContainEqual([expect.stringMatching(/^hub-desktop\.update\.http:\/\/127\.0\.0\.1:\d+\.tasks$/), DEMO_BUILDS.released]);
  expect(kept.some(([k]) => k === 'hub-desktop.update.tasks')).toBe(false);
});

test('a hub of a tag release is offered the newest higher tag release, not the rolling build or a pre-release', async ({
  page,
  hubOn,
}) => {
  const hub = await hubOn(TAG_HUB);
  const asked: string[] = [];
  page.on('request', (r) => {
    const url = new URL(r.url());
    if (url.pathname.includes('/repos/')) asked.push(`${url.origin === 'https://api.github.com' ? 'github' : 'fake'} ${url.pathname}${url.search}`);
  });
  const updates = page.waitForResponse((r) => r.url().endsWith('/api/hub/updates'));
  await hub.open(page);
  // The hub says what it is a build of (its channel and version), never the page.
  const said = (await (await updates).json()) as { hub?: { channel?: string; version?: string } };
  expect(said.hub?.channel).toBe('tag');
  expect(said.hub?.version).toMatch(/^\d+\.\d+\.\d+$/);
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(page.getByRole('status')).toContainText('The hub itself has a newer build (see About).');
  // Only the list of the tag releases of the hub was asked, at the fake: not its rolling build, nothing of GitHub.
  expect(asked).toEqual(['fake /repos/WKDSteve/hub-desktop/releases?per_page=30']);
  await openTab(page, 'About');
  await expect(page.locator('[data-hub-update]')).toContainText('GitHub has a newer release of the hub: v99.0.0.');
  await expect(page.getByRole('link', { name: 'Release v99.0.0 of the hub' })).toHaveAttribute(
    'href',
    'https://github.com/WKDSteve/hub-desktop/releases/tag/v99.0.0',
  );
  // The hub of the tests stands on the workstation: no button, and why.
  await expect(page.locator('[data-hub-update-why]')).toContainText('The hub cannot update itself here: not on the workstation');
  await expect(page.getByRole('button', { name: 'Update the hub' })).toHaveCount(0);
});

test('a local build of the hub is never asked about', async ({ page, hubOn }) => {
  const hub = await hubOn({ ...TAG_HUB, hubChannel: 'local' });
  const asked: string[] = [];
  page.on('request', (r) => {
    if (new URL(r.url()).pathname.includes('/repos/')) asked.push(r.url());
  });
  await hub.open(page);
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(page.getByRole('status')).toContainText('No app can be checked');
  expect(asked).toEqual([]);
  await openTab(page, 'About');
  await expect(page.locator('[data-hub-update]')).toContainText('Not checked yet.');
});

test('the button of a tile with an update covers none of its text', async ({ page, hubOn }) => {
  test.slow();
  const hub = await hubOn({ ...FULL, tasksWebClone: 'behind' });
  await page.route('**/api/hub/apps', async (route) => {
    const doc = await (await route.fetch()).json();
    for (const a of doc.apps) {
      a.build = a.id === 'tasks' ? '9f3b7ba' : null;
      // The line that wrapped under the button in the field: the tile says it starts at login.
      if (a.id === 'tasks') a.autostart = true;
    }
    await route.fulfill({ json: doc });
  });
  await page.route('https://api.github.com/**', (route) =>
    route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*', 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Rolling build (1234567)' }),
    }),
  );
  await hub.open(page);
  await page.getByRole('button', { name: 'Check for updates' }).click();
  const button = page.getByRole('button', { name: 'Update Tasks' });
  await expect(button).toBeVisible();
  // A narrow tile makes the line wrap under the badge, as in the screenshot (the style property: the page's policy
  // allows no style element). Whatever its width, the text ends above the button: nothing lies beside or under it.
  for (const width of ['9rem', '10rem', '12rem', '20rem']) {
    const clash = await tile(page, 'tasks').evaluate((main, w) => {
      (main.parentElement as HTMLElement).style.width = w;
      const over = main.parentElement?.querySelector('.do-update')?.getBoundingClientRect();
      if (!over) return ['no button'];
      const hit: string[] = [];
      for (const el of main.querySelectorAll('.name, .state, .chip, .update, .note, .job')) {
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.bottom > over.top + 0.5) hit.push(`${el.className} ends at ${r.bottom}, the button starts at ${over.top}`);
      }
      return hit;
    }, width);
    expect(clash, width).toEqual([]);
  }
});

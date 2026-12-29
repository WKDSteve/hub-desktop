import AxeBuilder from '@axe-core/playwright';
import type { Page, TestInfo } from '@playwright/test';
import { closeOptions, expect, openOptions, options, test } from './fixture';

// Updates without a click, as the page shows them: the boxes (clear until a person ticks them), the note of the
// first start, what a round came to and what it installed. The hub of a test never runs a round and never installs
// (it is a workstation to itself), so what a round came to is answered for the hub here; the boxes go to the real
// hub, which writes them into a folder of the test. Every state leaves a picture with the report of the test.

const TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice'];

async function picture(page: Page, info: TestInfo, name: string): Promise<void> {
  await info.attach(name, { body: await page.screenshot({ fullPage: true }), contentType: 'image/png' });
}

async function noViolation(page: Page): Promise<void> {
  const result = await new AxeBuilder({ page }).withTags(TAGS).analyze();
  expect(result.violations, JSON.stringify(result.violations.map((v) => [v.id, v.nodes.map((n) => n.html)]), null, 1)).toEqual([]);
}

/** What the hub would say after a round on a private machine; `over` is the state of the test. */
const answer = (over: Record<string, unknown>) => ({
  all: false,
  apps: {},
  hint_shown: true,
  off: null,
  no_programs: null,
  round: 'ran',
  lines: [],
  updated: {},
  ...over,
});

test('every box is clear at first, the page says so once, and a ticked box is kept by the hub', async ({ page, hub }, info) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const sent: unknown[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && request.url().endsWith('/api/hub/auto-update/settings')) sent.push(request.postDataJSON());
  });
  await hub.open(page);

  // The first start: one note above the tiles, with the way to the boxes.
  const hint = page.locator('[data-auto-hint]');
  await expect(hint).toContainText('Updates are installed only when you click.');
  await picture(page, info, 'first-start-note');
  await noViolation(page);
  await hint.getByRole('button', { name: 'Open the options' }).click();

  // The options open on the page of the boxes.
  await expect(options(page).getByRole('tab', { name: 'Updates' })).toHaveAttribute('aria-selected', 'true');

  // Nothing is ticked, and nothing can be saved until a box changed.
  const form = page.locator('[data-auto-updates]');
  const all = form.getByRole('checkbox', { name: 'Update all apps automatically' });
  const tasks = form.getByRole('checkbox', { name: 'Tasks', exact: true });
  await expect(all).not.toBeChecked();
  await expect(tasks).not.toBeChecked();
  await expect(form.getByRole('button', { name: 'Save' })).toBeDisabled();
  // The hub of a test is a workstation to itself: the form says that no program is installed here.
  await expect(form.locator('[data-auto-note]')).toContainText('installs no program');
  await expect(form.locator('[data-auto-round]')).toContainText('has not looked since its start');
  await picture(page, info, 'options-all-clear');
  await noViolation(page);

  // A tick alone sends nothing; Save sends the one box that differs.
  await tasks.check();
  expect(sent).toEqual([]);
  await form.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('The choice about automatic updates is saved.')).toBeVisible();
  expect(sent).toEqual([{ id: 'tasks', on: true }]);
  await expect(form.getByRole('button', { name: 'Save' })).toBeDisabled();
  await picture(page, info, 'options-one-app');

  // The box of the hub ticks every app and locks their boxes; the hub keeps both.
  await all.check();
  await expect(tasks).toBeChecked();
  await expect(tasks).toBeDisabled();
  await expect(form.getByRole('checkbox', { name: 'Rules', exact: true })).toBeChecked();
  await form.getByRole('button', { name: 'Save' }).click();
  await expect.poll(() => sent).toEqual([{ id: 'tasks', on: true }, { all: true }]);
  await picture(page, info, 'options-all-apps');
  await noViolation(page);

  // The note of the first start goes for good with its button: the hub remembers it for every page.
  await closeOptions(page);
  await page.locator('[data-auto-hint]').getByRole('button', { name: 'Do not show again' }).click();
  await expect(page.locator('[data-auto-notice]')).toHaveCount(0);
  await expect.poll(() => sent.at(-1)).toEqual({ hint_shown: true });

  // A new page of the same hub: the boxes are what the hub holds, and the note stays away.
  await page.reload();
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
  await expect(page.locator('[data-auto-notice]')).toHaveCount(0);
  await openOptions(page, 'Updates');
  await expect(page.locator('[data-auto-updates]').getByRole('checkbox', { name: 'Update all apps automatically' })).toBeChecked();
});

test('the page says what waited and why, and what was installed until a person confirms it', async ({ page, hub }, info) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  let seen = false;
  await page.route('**/api/hub/auto-update', (route) =>
    route.fulfill({
      json: answer({
        apps: { tasks: true, rules: true, docmap: true },
        lines: [
          { id: 'tasks', part: 'native', what: 'waits', code: 'app_open', version: null },
          { id: 'rules', part: 'native', what: 'installed', code: null, version: 'abc1234' },
          // Both parts of one app came to the same: two lines of the same words.
          { id: 'rules', part: 'native', what: 'later', code: 'no_answer', version: null },
          { id: 'rules', part: 'web', what: 'later', code: 'no_answer', version: null },
          { id: 'docmap', part: 'native', what: 'failed', code: 'install_failed', version: 'def5678' },
          { id: 'ai', part: 'native', what: 'up_to_date', code: null, version: null },
        ],
        updated: seen ? {} : { rules: 'abc1234' },
      }),
    }),
  );
  const posted: unknown[] = [];
  await page.route('**/api/hub/auto-update/settings', (route) => {
    posted.push(route.request().postDataJSON());
    seen = true;
    return route.fulfill({ json: { result: 'saved' } });
  });
  await hub.open(page);

  // Above the tiles: what a round installed, until the person confirms it. No note of the first start (it was shown).
  const installed = page.locator('[data-auto-installed]');
  await expect(installed).toContainText('Rules was updated automatically to abc1234.');
  await expect(page.locator('[data-auto-hint]')).toHaveCount(0);
  await picture(page, info, 'installed-notice');
  await noViolation(page);
  await installed.getByRole('button', { name: 'Got it' }).click();
  await expect(page.locator('[data-auto-notice]')).toHaveCount(0);
  await expect.poll(() => posted).toEqual([{ seen: true }]);

  // Options: per app what the last round came to; an app with nothing new has no line.
  await openOptions(page, 'Updates');
  const round = page.locator('[data-auto-round]');
  await expect(round.locator('[data-auto-line="waits"]').first()).toHaveText('Automatic update: waits until the app is closed');
  await expect(round.locator('[data-auto-line="ok"]')).toHaveText('Updated automatically to abc1234');
  await expect(round.locator('[data-auto-line="failed"]')).toContainText('The installed version stays; it is not tried again.');
  await expect(round.locator('[data-auto-line="waits"]', { hasText: 'the hub tries again' })).toHaveCount(2);
  await expect(round).not.toContainText('AI Desktop');
  await expect(page.locator('[data-auto-note]')).toContainText('About every six hours');
  await picture(page, info, 'options-last-round');
  await noViolation(page);
});

test('a choice that cannot be read is off: the boxes are locked and the page says why', async ({ page, hub }, info) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.route('**/api/hub/auto-update', (route) =>
    route.fulfill({
      json: answer({ all: true, hint_shown: false, off: 'The file of the choice cannot be read.', round: 'waiting' }),
    }),
  );
  await hub.open(page);
  // Nothing can be chosen, so the note of the first start has nothing to point at.
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
  await expect(page.locator('[data-auto-notice]')).toHaveCount(0);
  await openOptions(page, 'Updates');
  const form = page.locator('[data-auto-updates]');
  await expect(form.locator('[data-auto-note]')).toContainText('Automatic updates are off: The file of the choice cannot be read.');
  await expect(form.getByRole('checkbox', { name: 'Update all apps automatically' })).toBeDisabled();
  await expect(form.getByRole('checkbox', { name: 'Update all apps automatically' })).not.toBeChecked();
  await expect(form.getByRole('checkbox', { name: 'Tasks', exact: true })).toBeDisabled();
  await expect(form.getByRole('button', { name: 'Save' })).toBeDisabled();
  await expect(form.locator('[data-auto-round]')).toHaveCount(0);
  await picture(page, info, 'options-choice-broken');
  await noViolation(page);
});

test('the note above the tiles is no region of the updates: that name belongs to the list under the tiles', async ({ page, hub }) => {
  await hub.open(page);
  await expect(page.locator('[data-auto-notice]')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Notes of the hub' })).toHaveCount(1);
  await expect(page.getByRole('region', { name: 'Updates' })).toHaveCount(0);
});

test('the note brings no heading of its own: the first heading of the page stays the one of the tiles', async ({ page, hub }) => {
  await hub.open(page);
  await expect(page.locator('[data-auto-notice]')).toBeVisible();
  await expect(page.locator('main h2').first()).toHaveText('Installed');
});

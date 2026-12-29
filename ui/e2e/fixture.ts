// A real hub for the browser tests: the machine of e2e/machine.ts (fake roots, fake programs, a browser that is a
// file), one per test, made and stopped by these fixtures.

import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { type Page } from '@playwright/test';
import { test as base, expect } from './load-guard';
import { FULL, makeGitTemplate, removeDir, startHub, unfinished, type Hub as MachineHub, type Machine } from './machine.ts';

export { DEMO, DEMO_BUILDS, FULL, PAGE_AFTER, PAGE_BEFORE, TAG_HUB, type Machine } from './machine.ts';

/** A hub of a test: the hub of its machine, and a way to open its page. */
export interface Hub extends MachineHub {
  /** Open the page, paired. */
  open(page: Page): Promise<void>;
}

interface Fixtures {
  /** A hub on the full machine (every app installed, ai answering as somebody else). */
  hub: Hub;
  /** Make a hub on another machine; it is stopped with the test. */
  hubOn: (machine: Machine) => Promise<Hub>;
}

interface WorkerFixtures {
  /** The git template of this worker (`makeGitTemplate`); at its end it also cleans up what a test left. */
  gitTemplate: string;
}

export const test = base.extend<Fixtures, WorkerFixtures>({
  gitTemplate: [
    async ({}, use) => {
      const dir = mkdtempSync(join(tmpdir(), 'hub-desktop-e2e-git-'));
      makeGitTemplate(dir);
      await use(dir);
      // What a test that ran out of time left: its hub, its servers, its folder.
      for (const [root, stop] of [...unfinished]) {
        await stop();
        if (unfinished.has(root) && (await removeDir(root, 50))) unfinished.delete(root);
      }
      await removeDir(dir, 50);
    },
    // Its own time, once per worker: not taken from the first test.
    { scope: 'worker', timeout: 120_000 },
  ],
  hubOn: async ({ gitTemplate }, use) => {
    const stops: (() => Promise<void>)[] = [];
    await use(async (machine) => {
      const { hub } = await startHub(machine, { gitTemplate, register: (stop) => stops.push(stop) });
      return {
        ...hub,
        open: async (page: Page) => {
          await page.goto(hub.link());
          // Until the page itself says it is connected: it asks the hub several things in a row first, and on a loaded
          // machine that takes longer than the five seconds an `expect` waits. The time of the test bounds it.
          await page.getByText('Connecting to the hub…').waitFor({ state: 'hidden' });
          await expect(page.getByRole('heading', { name: 'Installed' })).toBeVisible();
        },
      };
    });
    for (const stop of stops) await stop();
  },
  hub: async ({ hubOn }, use) => {
    await use(await hubOn(FULL));
  },
});

export { expect };

/** The requests of the page that start something: `POST /api/hub/apps/<id>/launch`. */
/** The button of an area in the one row of the bar (Apps, Testing). */
export const area = (page: Page, name: string) =>
  page.getByRole('navigation', { name: /Areas of the hub|Bereiche des Hubs/ }).getByRole('button', { name });

/** Bring an area of the page to the front (Apps, Testing). */
export async function openTab(page: Page, name: string): Promise<void> {
  await area(page, name).click();
  await expect(area(page, name)).toHaveAttribute('aria-current', 'page');
}

/** The options of the hub: one float over the page, its pages are the tabs General, Updates, CI watcher and About. */
export const options = (page: Page) => page.getByRole('dialog', { name: /^(Options|Optionen)$/ });

/** Open the options (they may be open already) on one of their pages. */
export async function openOptions(page: Page, name: string): Promise<void> {
  await page.locator('#open-options').click();
  const tab = options(page).getByRole('tab', { name, exact: true });
  await tab.click();
  await expect(tab).toHaveAttribute('aria-selected', 'true');
}

/** Close the options: they lie over the upper left part of the page. */
export async function closeOptions(page: Page): Promise<void> {
  await options(page).locator('[data-options-close]').click();
  await expect(options(page)).toBeHidden();
}

export function launchRequests(page: Page): string[] {
  const seen: string[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST' && /\/api\/hub\/apps\/[^/]+\/launch$/.test(r.url())) seen.push(r.url());
  });
  return seen;
}

/** Wait until `check` holds (a program logs its start a moment after the click). */
export async function until(check: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 10_000;
  while (Date.now() < end) {
    if (check()) return;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error(`timed out waiting for ${what}`);
}

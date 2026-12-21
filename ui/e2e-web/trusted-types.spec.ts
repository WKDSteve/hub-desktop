// The single file demands Trusted Types of the browser and runs under it: no string reaches a sink that takes markup or a
// script, the tiles are drawn and nothing is reported.

import { expect, test } from './fixture';
import { isMachineFault } from './load-guard';

test('the page runs under require-trusted-types-for, and a string sink is refused', async ({ page, site }) => {
  const seen = await site.watch(page);
  await page.goto(site.url);
  await expect(page.locator('[data-tile="tasks"]')).toBeVisible();
  const policy = await page.locator('meta[http-equiv="Content-Security-Policy"]').getAttribute('content');
  expect(policy).toContain("require-trusted-types-for 'script'");
  expect(policy).toContain('trusted-types svelte-trusted-html');
  expect(await site.violations(page)).toEqual([]);
  expect(seen.errors.filter((line) => !isMachineFault(line))).toEqual([]);

  const refused = await page.evaluate(() => {
    const tried = (write: () => void) => {
      try {
        write();
        return 'taken';
      } catch (error) {
        return error instanceof TypeError ? 'refused' : String(error);
      }
    };
    return {
      markup: tried(() => void (document.createElement('div').innerHTML = '<b>x</b>')),
      script: tried(() => void (document.createElement('script').src = 'blob:null/none')),
      policy: tried(() => void (window as unknown as { trustedTypes: { createPolicy(name: string, rules: object): unknown } }).trustedTypes.createPolicy('other', {})),
    };
  });
  expect(refused).toEqual({ markup: 'refused', script: 'refused', policy: 'refused' });
});

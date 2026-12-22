// Playwright's settings for the tests of the single-file web variant (`e2e-web/`), which open `hub.html` from disk.

import { defineConfig } from '@playwright/test';
import { normalPriority } from './e2e/priority';

// Before the workers, and what they start: they inherit it.
normalPriority();

// The single-file page of the web variant, opened from disk. No hub, no server: `pnpm web:build` makes the file first.
// The system's Chrome is used (`channel`), as for the hub's tests; one worker keeps the load low.
export default defineConfig({
  testDir: './e2e-web',
  testMatch: /.*\.spec\.ts/,
  workers: 1,
  fullyParallel: false,
  timeout: 30_000,
  reporter: 'list',
  use: {
    channel: 'chrome',
    trace: 'retain-on-failure',
    screenshot: 'off',
    video: 'off',
  },
});

// The Vite and Vitest settings: two builds (the hub's page, and the single-file web variant) and the unit-test setup.

import { readFileSync } from 'node:fs';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';
import { buildInfo } from './src/lib/buildInfo.ts';

// What this build is made of, for the window "Versions": the kit from the lock files, the commit and the release from the
// workflow that builds. The day of a build that names its commit is now; one on a developer's machine has none.
const text = (path: string): string => readFileSync(new URL(path, import.meta.url), 'utf8');
const built = process.env['APP_COMMIT'] ? { APP_DATE: new Date().toISOString() } : {};
const build = buildInfo({ ...built, ...process.env }, { packageJson: text('./package.json'), pnpmLock: text('./pnpm-lock.yaml') });
const define = { __BUILD__: JSON.stringify(build) };

const test = {
  environment: 'node' as const,
  // e2e/*.test.ts: the helpers of the browser tests (Playwright runs only e2e/*.spec.ts).
  include: ['src/**/*.test.ts', 'e2e/**/*.test.ts'],
};

// `vite build --mode web` builds the page of the web variant: one module with everything in it, out of `dist-web/`.
// `web/pack.mjs` turns that into the single `hub.html` (script and style inline, the policy). Nothing in it may fetch:
// no preload, no split chunk, no file next to the page, so an icon is a data: URL.
const web = defineConfig({
  plugins: [svelte()],
  base: './',
  define: {
    ...define,
    __WEB_VERSION__: JSON.stringify(process.env['WEB_BUILD'] ?? (JSON.parse(readFileSync('package.json', 'utf8')) as { version: string }).version),
  },
  build: {
    outDir: 'dist-web',
    target: 'es2022',
    assetsInlineLimit: (file) => file.endsWith('.svg'),
    modulePreload: false,
    cssCodeSplit: false,
    sourcemap: false,
    rollupOptions: {
      input: 'index.web.html',
      output: { codeSplitting: false },
    },
  },
  test,
});

// The page is served by the hub on a fixed origin. Nothing is inlined: no data: URL, no inline script (the CSP of
// the shell allows 'self' only).
const hub = defineConfig({
  plugins: [svelte()],
  base: './',
  define,
  build: {
    outDir: 'dist',
    target: 'es2022',
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    sourcemap: false,
  },
  test,
});

export default ({ mode }: { mode: string }) => (mode === 'web' ? web : hub);

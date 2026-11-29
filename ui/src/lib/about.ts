// What the page says about the hub itself: its version and the build it was made from. Plain functions, no DOM.

import { t } from './i18n.svelte';

/** The mark `scripts/build-install.ps1` appends to the commit id when the tree had uncommitted changes. */
const DIRTY = 'dirty';

/**
 * The build as `hello` names it, or `null`: only 1 to 40 letters and digits (what appkit's hub sends at all), so that
 * nothing else of the answer ever reaches the page.
 */
export function cleanBuild(raw: unknown): string | null {
  return typeof raw === 'string' && /^[A-Za-z0-9]{1,40}$/.test(raw) ? raw : null;
}

/**
 * The line after "Hub" under "About": the version, and the commit it was built from when the build knows it. A release
 * knows no build and is the version alone; a local build of a tree with uncommitted changes says so.
 */
export function aboutHub(version: string, build: string | null): string {
  if (build === null) return version;
  if (build.length > DIRTY.length && build.endsWith(DIRTY)) {
    return t('{version} (build {build}, with uncommitted changes)', { version, build: build.slice(0, -DIRTY.length) });
  }
  return t('{version} (build {build})', { version, build });
}

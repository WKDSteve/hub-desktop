// What the page says about the hub itself: its version and the build it was made from. Plain functions, no DOM.

import { t } from './i18n.svelte';

/** The mark `scripts/build-install.ps1` appends to the commit id when the tree had uncommitted changes. */
const DIRTY = 'dirty';

/**
 * The line after "Hub" under "About": the version, and the commit it was built from when the build knows it. A release
 * knows no build and is the version alone; a local build of a tree with uncommitted changes says so. The build comes
 * checked from the kit's `hello` (1 to 40 letters and digits, else none).
 */
export function aboutHub(version: string, build: string | null): string {
  if (build === null) return version;
  if (build.length > DIRTY.length && build.endsWith(DIRTY)) {
    return t('{version} (build {build}, with uncommitted changes)', { version, build: build.slice(0, -DIRTY.length) });
  }
  return t('{version} (build {build})', { version, build });
}

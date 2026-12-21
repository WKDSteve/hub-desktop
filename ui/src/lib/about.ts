// What the page says about the hub itself: its version and the build it was made from. Plain functions, no DOM.

import type { HubReleases } from './api';
import { t } from './i18n.svelte';
import { differs, isNewer } from './updates';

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

/** What is known about a newer build of the hub. */
export type HubStatus =
  /** A newer one is named: the commit of a rolling build or the tag of a release. */
  | { kind: 'newer'; what: string }
  | { kind: 'current' }
  /** Asked, and GitHub names nothing this build can be compared with. */
  | { kind: 'unnamed' }
  | { kind: 'unchecked' };

/**
 * The state of the hub against what the hub asked (`check`), else against what "Check for updates" of the page found
 * (`found`, only ever a newer one). A build of a tag release is compared by version, a rolling one by its commit; a
 * local build (no commit, or uncommitted changes) is compared with nothing.
 */
export function hubStatus(
  channel: string | undefined,
  build: string | null,
  version: string,
  check: HubReleases | null,
  found: string | null,
): HubStatus {
  if (!check) return found === null ? { kind: 'unchecked' } : { kind: 'newer', what: found };
  if (channel === 'tag') {
    if (check.release === null) return { kind: 'unnamed' };
    return isNewer(check.release, version) ? { kind: 'newer', what: check.release } : { kind: 'current' };
  }
  if (channel === 'local' || build === null || build.endsWith(DIRTY) || check.build === null) return { kind: 'unnamed' };
  return differs(build, check.build) ? { kind: 'newer', what: check.build } : { kind: 'current' };
}

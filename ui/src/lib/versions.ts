// What the window "Versions" shows (the panel is the kit's, the same in every app): the build of this page (`__BUILD__`,
// buildInfo.ts) put together with what the hub said of itself. The hub carries no engine, so there is no row of one.

import type { Versions } from 'appkit-ui/versions';
import type { BuildInfo } from './buildInfo';
import { REPO_URL } from './project';

const KIT_REPO = 'https://github.com/WKDSteve/appkit';

/** What the page knows when the window opens. */
export interface VersionsAsked {
  /** The page is the web hub: one file, no program behind it. */
  web: boolean;
  /** The version the hub reports; empty: it has not said hello. */
  version: string;
  /** The commit the program was built from (short), when it knows one. */
  build: string | null;
}

/** The operating system the browser names, where it does (Chromium); null elsewhere, never a guess from the agent string. */
export function systemOf(nav: object): string | null {
  const platform = (nav as { userAgentData?: { platform?: unknown } }).userAgentData?.platform;
  return typeof platform === 'string' && platform !== '' ? platform : null;
}

export function versionsOf(asked: VersionsAsked, build: BuildInfo, system: string | null): Versions {
  return {
    app: {
      name: asked.web ? 'hub-web' : 'hub-desktop',
      version: asked.version || null,
      commit: build.commit ?? asked.build,
      buildNumber: build.buildNumber,
      date: build.date,
      channel: build.channel,
      tag: build.tag,
      repo: REPO_URL,
    },
    parts: [{ name: 'appkit', version: build.kit.version, commit: build.kit.commit, repo: KIT_REPO }],
    engines: [],
    env: { variant: asked.web ? 'web' : 'desktop', os: system, arch: null },
  };
}

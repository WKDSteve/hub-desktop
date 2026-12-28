import { describe, expect, it } from 'vitest';
import packageJson from '../../package.json?raw';
import pnpmLock from '../../pnpm-lock.yaml?raw';
import { buildInfo, kitPin } from './buildInfo';

const files = { packageJson, pnpmLock };
const SHA = 'a'.repeat(40);

describe('what a build knows of itself', () => {
  it('names the kit of the lock files of this repository', () => {
    const { kit } = buildInfo({}, files);
    expect(files.packageJson).toContain(`appkit#${kit.version}&path:ui-kit`);
    expect(kit.version).toMatch(/^v\d+\.\d+\.\d+$/);
    expect(files.pnpmLock).toContain(`appkit/tar.gz/${kit.commit}`);
    expect(kit.commit).toMatch(/^[0-9a-f]{40}$/);
  });

  it('takes commit, day, channel, tag and number from the workflow', () => {
    const env = { APP_COMMIT: SHA, APP_DATE: '2026-12-28T10:00:00.000Z', APP_CHANNEL: 'latest', APP_TAG: 'v0.2.0', APP_BUILD_NUMBER: '71' };
    expect(buildInfo(env, files)).toMatchObject({ commit: SHA, date: '2026-12-28T10:00:00.000Z', channel: 'latest', tag: 'v0.2.0', buildNumber: '71' });
  });

  it('knows nothing on a machine that sets none, and takes nothing that is not what it should be', () => {
    const none = { commit: null, date: null, channel: null, tag: null, buildNumber: null };
    expect(buildInfo({}, files)).toMatchObject(none);
    const wrong = { APP_COMMIT: 'abc1234', APP_DATE: 'today', APP_CHANNEL: 'C:/x', APP_TAG: 'main', APP_BUILD_NUMBER: '7a' };
    expect(buildInfo(wrong, files)).toMatchObject(none);
    expect(kitPin('{}', '')).toEqual({ version: null, commit: null });
  });
});

import { coreTexts, lookup } from 'appkit-ui/i18n';
import { versionsLabels, versionsText } from 'appkit-ui/versions';
import { describe, expect, it } from 'vitest';
import type { BuildInfo } from './buildInfo';
import { systemOf, versionsOf } from './versions';

const SHA = '0123456789abcdef0123456789abcdef01234567';
const BUILD: BuildInfo = { commit: null, date: null, channel: null, tag: null, buildNumber: null, kit: { version: 'v0.123.0', commit: SHA } };
const labels = versionsLabels((key) => lookup(coreTexts.en, key));

describe('the window "Versions" of the hub', () => {
  it('names the program, its commit and the kit it is built with', () => {
    const shown = versionsOf({ web: false, version: '0.2.0', build: 'abc1234' }, BUILD, 'Windows');
    expect(shown.app).toMatchObject({ name: 'hub-desktop', version: '0.2.0', commit: 'abc1234' });
    expect(shown.parts).toEqual([{ name: 'appkit', version: 'v0.123.0', commit: SHA, repo: 'https://github.com/WKDSteve/appkit' }]);
    expect(shown.engines).toEqual([]);
    const text = versionsText(shown, labels);
    for (const word of ['hub-desktop', '0.2.0', 'abc1234', 'v0.123.0', 'Windows']) expect(text).toContain(word);
  });

  it('prefers the commit the page was built from, and names the web hub', () => {
    const shown = versionsOf({ web: true, version: '', build: 'abc1234' }, { ...BUILD, commit: SHA, tag: 'v0.2.0' }, null);
    expect(shown.app).toMatchObject({ name: 'hub-web', version: null, commit: SHA, tag: 'v0.2.0' });
    expect(shown.env).toEqual({ variant: 'web', os: null, arch: null });
  });

  it('takes the system only from a browser that names it', () => {
    expect(systemOf({ userAgentData: { platform: 'Linux' } })).toBe('Linux');
    expect(systemOf({ userAgent: 'Mozilla/5.0 (Windows NT 10.0)' })).toBeNull();
  });
});

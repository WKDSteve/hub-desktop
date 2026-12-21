import { describe, expect, it } from 'vitest';
import { aboutHub, hubStatus } from './about';

describe('aboutHub', () => {
  it('is the version alone for a release', () => {
    expect(aboutHub('0.1.0', null)).toBe('0.1.0');
  });

  it('names the commit of a rolling or local build', () => {
    expect(aboutHub('0.1.0', 'abc1234')).toBe('0.1.0 (build abc1234)');
  });

  it('says that a local build had uncommitted changes', () => {
    expect(aboutHub('0.1.0', 'abc1234dirty')).toBe('0.1.0 (build abc1234, with uncommitted changes)');
  });
});

describe('hubStatus', () => {
  const found = { release: 'v0.2.0', build: 'bbbbbbb' };

  it('is unchecked until something was asked, and names what the check of the page found', () => {
    expect(hubStatus('rolling', 'aaaaaaa', '0.1.0', null, null)).toEqual({ kind: 'unchecked' });
    expect(hubStatus('rolling', 'aaaaaaa', '0.1.0', null, '1234567')).toEqual({ kind: 'newer', what: '1234567' });
  });

  it('compares a rolling build by its commit', () => {
    expect(hubStatus('rolling', 'aaaaaaa', '0.1.0', found, null)).toEqual({ kind: 'newer', what: 'bbbbbbb' });
    expect(hubStatus('rolling', 'bbbbbbb', '0.1.0', found, null)).toEqual({ kind: 'current' });
    // What the hub just said wins over an older find of the page.
    expect(hubStatus('rolling', 'bbbbbbb', '0.1.0', found, '1234567')).toEqual({ kind: 'current' });
    expect(hubStatus('rolling', 'aaaaaaa', '0.1.0', { release: 'v0.2.0', build: null }, null)).toEqual({ kind: 'unnamed' });
  });

  it('compares a build of a tag release by version, never back', () => {
    expect(hubStatus('tag', null, '0.1.0', found, null)).toEqual({ kind: 'newer', what: 'v0.2.0' });
    expect(hubStatus('tag', null, '0.2.0', found, null)).toEqual({ kind: 'current' });
    expect(hubStatus('tag', null, '0.3.0', found, null)).toEqual({ kind: 'current' });
    expect(hubStatus('tag', null, '0.1.0', { release: null, build: 'bbbbbbb' }, null)).toEqual({ kind: 'unnamed' });
  });

  it('compares a local build with nothing', () => {
    expect(hubStatus('local', 'aaaaaaa', '0.1.0', found, null)).toEqual({ kind: 'unnamed' });
    expect(hubStatus(undefined, 'aaaaaaadirty', '0.1.0', found, null)).toEqual({ kind: 'unnamed' });
    expect(hubStatus(undefined, null, '0.1.0', found, null)).toEqual({ kind: 'unnamed' });
  });
});

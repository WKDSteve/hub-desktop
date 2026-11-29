import { describe, expect, it } from 'vitest';
import { aboutHub, cleanBuild } from './about';

describe('cleanBuild', () => {
  it('takes a commit id, and the mark of a local build', () => {
    expect(cleanBuild('abc1234')).toBe('abc1234');
    expect(cleanBuild('abc1234dirty')).toBe('abc1234dirty');
    expect(cleanBuild('a'.repeat(40))).toBe('a'.repeat(40));
  });

  it('is null for a release, an older hub and anything that is not a plain word', () => {
    for (const raw of [undefined, null, '', 7, 'a'.repeat(41), 'abc 123', '<b>', 'abc-123']) {
      expect(cleanBuild(raw), String(raw)).toBeNull();
    }
  });
});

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

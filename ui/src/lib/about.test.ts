import { describe, expect, it } from 'vitest';
import { aboutHub } from './about';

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

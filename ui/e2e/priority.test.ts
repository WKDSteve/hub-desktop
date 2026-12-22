// The CPU priority of a browser test run, without a hub: raised to normal under Windows, never lowered.

import os from 'node:os';
import { describe, expect, it } from 'vitest';
import { normalPriority, PRIORITY_NORMAL, type Priorities } from './priority';

const { PRIORITY_BELOW_NORMAL, PRIORITY_LOW, PRIORITY_ABOVE_NORMAL } = os.constants.priority;

/** A process of the given priority that records what is set. */
function fake(start: number): Priorities & { set: number[] } {
  let now = start;
  const set: number[] = [];
  return {
    set,
    getPriority: () => now,
    setPriority: (pid, priority) => {
      expect(pid).toBe(0);
      set.push(priority);
      now = priority;
    },
  };
}

describe('the priority of a browser test run', () => {
  it.each([PRIORITY_BELOW_NORMAL, PRIORITY_LOW])('is raised from %i to normal under Windows', (start) => {
    const sys = fake(start);
    expect(normalPriority('win32', sys)).toEqual({ found: start, now: PRIORITY_NORMAL });
    expect(sys.set).toEqual([PRIORITY_NORMAL]);
  });

  it.each([PRIORITY_NORMAL, PRIORITY_ABOVE_NORMAL])('stays at %i, never lowered', (start) => {
    const sys = fake(start);
    expect(normalPriority('win32', sys)).toEqual({ found: start, now: start });
    expect(sys.set).toEqual([]);
  });

  it('is left alone on other systems', () => {
    const sys = fake(PRIORITY_BELOW_NORMAL);
    expect(normalPriority('linux', sys)).toEqual({ found: PRIORITY_BELOW_NORMAL, now: PRIORITY_BELOW_NORMAL });
    expect(sys.set).toEqual([]);
  });

  it.runIf(process.platform === 'win32')('raises the real process of the run, started BelowNormal', () => {
    const before = os.getPriority(0);
    try {
      os.setPriority(0, PRIORITY_BELOW_NORMAL);
      expect(normalPriority()).toEqual({ found: PRIORITY_BELOW_NORMAL, now: PRIORITY_NORMAL });
      expect(os.getPriority(0)).toBe(PRIORITY_NORMAL);
    } finally {
      os.setPriority(0, before);
    }
  });
});

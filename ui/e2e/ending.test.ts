import type { ChildProcess } from 'node:child_process';
import { EventEmitter } from 'node:events';
import { describe, expect, it } from 'vitest';
import { ending, stopProgram } from './ending';

/**
 * A program as `spawn` gives it, without starting one (a real one takes seconds to start and end on a machine under
 * full load). It ends as Node's does when it is killed: `signalCode` is set, `exitCode` stays null, and `exit` comes
 * a moment after `kill()`, once. A kill of a program that has ended does nothing.
 */
class Program extends EventEmitter {
  exitCode: number | null = null;
  signalCode: NodeJS.Signals | null = null;
  kills = 0;

  kill(): boolean {
    this.kills += 1;
    if (this.exitCode !== null || this.signalCode !== null) return false;
    queueMicrotask(() => {
      this.signalCode = 'SIGTERM';
      this.emit('exit', null, 'SIGTERM');
    });
    return true;
  }
}

const program = (): Program & ChildProcess => new Program() as Program & ChildProcess;

/** `'returned'` if `p` settles before the next turn of the event loop, `'waits'` if it does not by then. */
const settlesAtOnce = (p: Promise<void>): Promise<'returned' | 'waits'> =>
  Promise.race([p.then(() => 'returned' as const), new Promise<'waits'>((r) => setImmediate(() => r('waits')))]);

describe('ending', () => {
  it('a stop after the program was killed and has ended returns at once', async () => {
    const child = program();
    const end = ending(child);
    child.kill();
    await end.ended;
    // Ended by a signal: exitCode stays null, the case the old check waited forever on.
    expect(child.exitCode).toBeNull();
    expect(child.signalCode).toBe('SIGTERM');
    // No second `exit` will come: a stop that waits for one never returns.
    expect(await settlesAtOnce(stopProgram(child, end))).toBe('returned');
    expect(child.kills).toBe(1);
  });

  it('a stop of a running program ends it', async () => {
    const child = program();
    const end = ending(child);
    expect(end.done()).toBe(false);
    await stopProgram(child, end);
    expect(end.done()).toBe(true);
    expect(child.kills).toBe(1);
  });
});

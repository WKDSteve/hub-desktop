// The monitor of the page: the light of each repository of the testing export, in words. The hub reduces the document
// to a few words of its own (`monitor.rs`); this file turns them into the text of a row. Colour is never the only
// signal: every light has a word and a shape.

import { msg, t } from './i18n.svelte';

export type Light = 'red' | 'amber' | 'green' | 'unknown';

/** One repository as `GET /api/hub/monitor` tells it. */
export interface RepoLight {
  key: string;
  name: string;
  light: Light;
  /** The last local result: `green`, `green_partial`, `red`; `null`: none (or not read on this machine). */
  local: 'green' | 'green_partial' | 'red' | null;
  fail: number | null;
  stale: number | null;
  ci_local: 'green' | 'green_partial' | 'red' | 'error' | 'infra' | null;
  /** A state word of the contract; `null`: the CI was not asked. */
  ci_remote: string | null;
  ts: string | null;
  /** The key has the form testing-desktop takes for a run; missing (an older hub): no run is offered. */
  runnable?: boolean;
}

export type MonitorReading =
  | { state: 'not_configured' }
  | { state: 'problem'; problem: string }
  | { state: 'ready'; generated_at: string | null; local_read: boolean; repos: RepoLight[] };

export const NOT_CONFIGURED: MonitorReading = { state: 'not_configured' };

/** The catalog id of testing-desktop, which the monitor asks for a run (`launch::TESTING_ID`). */
export const TESTING_ID = 'testing';

export type CaseStatus = 'fail' | 'error' | 'timeout' | 'crash' | 'xpass';

/** One red case of the last local run, as `GET /api/hub/monitor/cases` tells it (texts redacted by testing.nvim). */
export interface RedCase {
  file: string;
  line: number | null;
  status: CaseStatus;
  name: string;
  describe: string[];
  message: string | null;
  expected: string | null;
  actual: string | null;
  flaky: boolean;
  /** The file has the form testing-desktop takes for a run; missing (an older hub): no run is offered. */
  runnable?: boolean;
}

export type CasesReading =
  | { state: 'not_configured' }
  | { state: 'problem'; problem: string }
  | {
      state: 'ready';
      key: string;
      local_read: boolean;
      cases_red: number | null;
      cases_omitted: number | null;
      cases: RedCase[];
    };

/** What the page shows for the cases of a repository: the reading, or that it is under way or failed. */
export type CasesView = CasesReading | { state: 'loading' } | { state: 'failed' };

/** What a status says, in words. */
export const STATUS_WORDS: Record<CaseStatus, string> = {
  fail: msg('failed'),
  error: msg('error'),
  timeout: msg('timed out'),
  crash: msg('crashed'),
  xpass: msg('passed unexpectedly'),
};

/** A key the hub reads a document for (`plain_key` of `monitor.rs`); it is also the id of the list of cases. */
const PLAIN_KEY = /^[A-Za-z0-9_-][A-Za-z0-9._-]{0,119}$/;

/** A row whose last local run was red has cases to show, if its key is one the hub reads. */
export function hasCases(repo: RepoLight): boolean {
  return repo.local === 'red' && PLAIN_KEY.test(repo.key);
}

/** Where a case is: `file:line`, or the file alone. */
export function where(c: RedCase): string {
  return c.line ? `${c.file}:${c.line}` : c.file;
}

/** The describe titles and the name of a case, outermost first. */
export function title(c: RedCase): string {
  return [...c.describe, c.name].filter((s) => s !== '').join(' › ') || t('(no name)');
}

/** The sentence under the cases when some are not shown; `null` when all are. */
export function omitted(reading: Extract<CasesReading, { state: 'ready' }>): string | null {
  const n = reading.cases_omitted;
  if (!n) return null;
  return n === 1 ? t('1 more red case is not shown.') : t('{n} more red cases are not shown.', { n });
}

/** What the word of a light says, and the mark drawn before it. */
export const LIGHTS: Record<Light, { word: string; mark: string }> = {
  red: { word: msg('Red'), mark: '●' },
  amber: { word: msg('Check'), mark: '◐' },
  green: { word: msg('Green'), mark: '○' },
  unknown: { word: msg('No result'), mark: '–' },
};

const LOCAL = { green: msg('green'), green_partial: msg('partly run'), red: msg('red') } as const;
const PIPELINE = {
  green: msg('green'),
  green_partial: msg('partly run'),
  red: msg('red'),
  error: msg('error'),
  infra: msg('infrastructure'),
} as const;

/** The CI state as a person says it. */
function remote(state: string): string {
  return state.replace(/_/g, ' ');
}

/** The parts of the line under a repository: what each source says. */
export function parts(repo: RepoLight, localRead: boolean): string[] {
  const out: string[] = [];
  if (repo.local) {
    const fails = repo.local === 'red' && repo.fail ? ` (${t('{n} failing', { n: repo.fail })})` : '';
    out.push(t('local {state}', { state: t(LOCAL[repo.local]) }) + fails);
    if (repo.stale) out.push(t('{n} outdated', { n: repo.stale }));
  } else if (!localRead) {
    out.push(t('local not read here'));
  }
  if (repo.ci_local) out.push(t('pipeline {state}', { state: t(PIPELINE[repo.ci_local]) }));
  if (repo.ci_remote) out.push(t('CI {state}', { state: remote(repo.ci_remote) }));
  if (out.length === 0) out.push(t('nothing recorded'));
  return out;
}

/** The sentence over the rows. */
export function stamped(generated: string | null): string {
  return generated
    ? t('Export of {when}', { when: generated.replace('T', ' ').replace('Z', ' UTC') })
    : t('Export of an unknown time');
}

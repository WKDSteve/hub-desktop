// The monitor of the page: the light of each repository of the testing export, in words. The hub reduces the document
// to a few words of its own (`monitor.rs`); this file turns them into the text of a row. Colour is never the only
// signal: every light has a word and a shape.

import { lang, msg, t } from './i18n.svelte';

export type Light = 'red' | 'amber' | 'green' | 'unknown';

/** What the export says of a result testing.nvim keeps: `unknown` is not `none` (an older engine, or no local read). */
export type Kept<T> = { state: 'unknown' } | { state: 'none' } | ({ state: 'kept' } & T);

type Origin = 'snapshot' | 'wsl';
type System = 'windows' | 'linux' | 'macos';

interface Checked {
  origin: Origin | null;
  system: System | null;
  time: string | null;
}

/** The youngest kept result of `testing ci commit`; a quick one proves no tree. */
export interface CommitCheck extends Checked {
  verdict: 'clean' | 'flaky' | 'known_red' | 'regression' | 'unclassified' | 'docs_only' | 'empty' | 'nothing_affected';
  quick: boolean;
}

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
  ci_local_time: string | null;
  ci_commit: Kept<CommitCheck>;
  /** The youngest proof of a tree: a complete, green run of it. */
  ci_proof: Kept<Checked>;
  /** A state word of the contract; `null`: the CI was not asked. */
  ci_remote: string | null;
  /** When the hosted run ended; `null` while it has not. */
  ci_remote_time: string | null;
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

const COMMIT: Record<CommitCheck['verdict'], string> = {
  clean: msg('clean'),
  flaky: msg('flaky'),
  known_red: msg('red as before'),
  regression: msg('regression'),
  unclassified: msg('unclassified'),
  docs_only: msg('only docs'),
  empty: msg('nothing changed'),
  nothing_affected: msg('no test affected'),
};
const ORIGIN: Record<Origin, string> = { snapshot: msg('snapshot'), wsl: 'WSL2' };
const SYSTEM: Record<System, string> = { windows: 'Windows', linux: 'Linux', macos: 'macOS' };

/** How long ago a time of the export is ("3 hr. ago"), in the largest whole unit; `null`: no time. */
export function age(time: string | null, now: number): string | null {
  const at = time === null ? NaN : Date.parse(time);
  if (Number.isNaN(at)) return null;
  // A clock that is ahead makes no result of the future.
  const minutes = Math.max(0, Math.floor((now - at) / 60_000));
  if (minutes === 0) return t('less than a minute ago');
  const [n, unit]: [number, Intl.RelativeTimeFormatUnit] =
    minutes < 60 ? [minutes, 'minute'] : minutes < 1440 ? [Math.floor(minutes / 60), 'hour'] : [Math.floor(minutes / 1440), 'day'];
  return new Intl.RelativeTimeFormat(lang(), { style: 'short' }).format(-n, unit);
}

/** A result with where it was made and how old it is, as far as both are known: `text (WSL2, Linux, 3 hr. ago)`. */
function sourced(text: string, from: (string | null)[]): string {
  const known = from.filter((s) => s !== null);
  return known.length > 0 ? `${text} (${known.join(', ')})` : text;
}

function madeAt(c: Checked, now: number): (string | null)[] {
  return [c.origin && t(ORIGIN[c.origin]), c.system && SYSTEM[c.system], age(c.time, now)];
}

/** The CI state as a person says it. */
function remote(state: string): string {
  return state.replace(/_/g, ' ');
}

/** The parts of the line under a repository: what each source says. */
export function parts(repo: RepoLight, localRead: boolean, now: number = Date.now()): string[] {
  const out: string[] = [];
  if (repo.local) {
    const fails = repo.local === 'red' && repo.fail ? ` (${t('{n} failing', { n: repo.fail })})` : '';
    out.push(t('local {state}', { state: t(LOCAL[repo.local]) }) + fails);
    if (repo.stale) out.push(t('{n} outdated', { n: repo.stale }));
  } else if (!localRead) {
    out.push(t('local not read here'));
  }
  if (repo.ci_local) {
    const text = t('pipeline {state}', { state: t(PIPELINE[repo.ci_local]) });
    out.push(sourced(text, [t('working tree'), age(repo.ci_local_time, now)]));
  }
  const { ci_commit: check, ci_proof: proof } = repo;
  if (check.state === 'kept') {
    const state = t(COMMIT[check.verdict]);
    const text = check.quick ? t('quick commit check {state}, no proof', { state }) : t('commit check {state}', { state });
    out.push(sourced(text, madeAt(check, now)));
  }
  if (proof.state === 'kept') out.push(sourced(t('tree proven'), madeAt(proof, now)));
  if (repo.ci_remote) {
    out.push(sourced(t('CI {state}', { state: remote(repo.ci_remote) }), [age(repo.ci_remote_time, now)]));
  }
  // "None" and "unknown" are different answers; that nothing local was read is said above already.
  if (localRead && check.state === 'unknown') out.push(t('commit check unknown'));
  else if (check.state === 'none' && out.length > 0) out.push(t('no commit check'));
  if (out.length === 0) out.push(t('nothing recorded'));
  return out;
}

/** The sentence over the rows. */
export function stamped(generated: string | null): string {
  return generated
    ? t('Export of {when}', { when: generated.replace('T', ' ').replace('Z', ' UTC') })
    : t('Export of an unknown time');
}

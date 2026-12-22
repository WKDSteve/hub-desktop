import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from './i18n.svelte';
import { age, hasCases, LIGHTS, omitted, parts, type RedCase, type RepoLight, stamped, title, where } from './monitor';

const repo = (over: Partial<RepoLight> = {}): RepoLight => ({
  key: 'a-1',
  name: 'a',
  light: 'unknown',
  local: null,
  fail: null,
  stale: null,
  ci_local: null,
  ci_local_time: null,
  ci_commit: { state: 'none' },
  ci_proof: { state: 'none' },
  ci_remote: null,
  ci_remote_time: null,
  ts: null,
  ...over,
});

describe('parts', () => {
  it('says what each source says', () => {
    expect(parts(repo({ local: 'red', fail: 3, stale: 2, ci_local: 'infra', ci_remote: 'waiting_runner' }), true)).toEqual([
      'local red (3 failing)',
      '2 outdated',
      'pipeline infrastructure (working tree)',
      'CI waiting runner',
      'no commit check',
    ]);
  });

  it('does not say 0 failing for a result that is green, nor for one that is unknown', () => {
    expect(parts(repo({ local: 'green', fail: 0 }), true)).toEqual(['local green', 'no commit check']);
    expect(parts(repo({ local: 'red', fail: null }), true)).toEqual(['local red', 'no commit check']);
  });

  it('says an export from a machine without local runs does not know the local result', () => {
    const unknown = { ci_commit: { state: 'unknown' }, ci_proof: { state: 'unknown' } } as const;
    expect(parts(repo({ ci_remote: 'success', ...unknown }), false)).toEqual(['local not read here', 'CI success']);
    expect(parts(repo(), true)).toEqual(['nothing recorded']);
  });

  const now = Date.parse('2026-11-01T12:00:00Z');
  const quick = {
    state: 'kept', verdict: 'clean', quick: true, origin: 'wsl', system: 'linux', time: '2026-11-01T09:50:00Z',
  } as const;
  const proof = { state: 'kept', origin: 'snapshot', system: 'windows', time: '2026-10-30T11:00:00Z' } as const;

  it('says of each pipeline where it ran and how long ago, and that a quick check is no proof', () => {
    const row = repo({
      ci_local: 'green', ci_local_time: '2026-11-01T11:55:00Z', ci_commit: quick, ci_proof: proof,
      ci_remote: 'success', ci_remote_time: '2026-11-01T11:00:00Z',
    });
    expect(parts(row, true, now)).toEqual([
      'pipeline green (working tree, 5 min. ago)',
      'quick commit check clean, no proof (WSL2, Linux, 2 hr. ago)',
      'tree proven (snapshot, Windows, 2 days ago)',
      'CI success (1 hr. ago)',
    ]);
    expect(parts(repo({ ci_commit: { ...quick, quick: false, verdict: 'known_red', origin: null, system: null, time: null } }), true, now))
      .toEqual(['commit check red as before']);
  });

  it('says a check an export does not tell is unknown, and only one it denies is none', () => {
    const unknown = { ci_commit: { state: 'unknown' }, ci_proof: { state: 'unknown' } } as const;
    expect(parts(repo(unknown), true)).toEqual(['commit check unknown']);
    expect(parts(repo({ local: 'green', ...unknown }), true)).toEqual(['local green', 'commit check unknown']);
    expect(parts(repo({ local: 'green' }), true)).toEqual(['local green', 'no commit check']);
  });
});

describe('age', () => {
  afterEach(() => setLang('en'));
  const now = Date.parse('2026-11-01T12:00:00Z');

  it('is told in the largest whole unit, in the language of the page', () => {
    expect(age('2026-11-01T11:59:30Z', now)).toBe('less than a minute ago');
    expect(age('2026-11-01T11:01:00Z', now)).toBe('59 min. ago');
    expect(age('2026-11-01T11:00:00Z', now)).toBe('1 hr. ago');
    expect(age('2026-10-31T12:00:01Z', now)).toBe('23 hr. ago');
    expect(age('2026-10-31T12:00:00Z', now)).toBe('1 day ago');
    setLang('de');
    expect(age('2026-11-01T09:00:00Z', now)).toBe('vor 3 Std.');
  });

  it('is nothing without a time, and never in the future', () => {
    expect(age(null, now)).toBeNull();
    expect(age('2026-99-99T99:99:99Z', now)).toBeNull();
    expect(age('2026-11-01T13:00:00Z', now)).toBe('less than a minute ago');
  });
});

describe('lights', () => {
  it('has a word and a mark for each, so colour is never the only signal', () => {
    for (const { word, mark } of Object.values(LIGHTS)) expect(word && mark).toBeTruthy();
    expect(new Set(Object.values(LIGHTS).map((l) => l.mark)).size).toBe(4);
  });

  it('writes the time of the export', () => {
    expect(stamped('2026-11-01T10:00:00Z')).toBe('Export of 2026-11-01 10:00:00 UTC');
    expect(stamped(null)).toBe('Export of an unknown time');
  });
});

describe('the red cases', () => {
  const c = (over: Partial<RedCase> = {}): RedCase => ({
    file: 'TESTS/x_spec.lua',
    line: 12,
    status: 'fail',
    name: 'reads a file',
    describe: ['parser', 'open'],
    message: null,
    expected: null,
    actual: null,
    flaky: false,
    ...over,
  });

  it('says where a case is and what it is called', () => {
    expect(where(c())).toBe('TESTS/x_spec.lua:12');
    expect(where(c({ line: null }))).toBe('TESTS/x_spec.lua');
    expect(title(c())).toBe('parser › open › reads a file');
    expect(title(c({ describe: [], name: '' }))).toBe('(no name)');
  });

  it('offers the cases of a row whose last local run was red, and says how many are not shown', () => {
    const row = repo({ key: 'k', name: 'n', light: 'red', local: 'red', fail: 1, stale: 0 });
    expect(hasCases(row)).toBe(true);
    expect(hasCases({ ...row, local: 'green', light: 'green' })).toBe(false);
    expect(hasCases({ ...row, local: null })).toBe(false);
    for (const key of ['a b', '../a', '.a', '', 'k'.repeat(121)]) expect(hasCases({ ...row, key }), key).toBe(false);
    const ready = { state: 'ready' as const, key: 'k', local_read: true, cases_red: 3, cases: [] as RedCase[] };
    expect(omitted({ ...ready, cases_omitted: 0 })).toBeNull();
    expect(omitted({ ...ready, cases_omitted: null })).toBeNull();
    expect(omitted({ ...ready, cases_omitted: 1 })).toBe('1 more red case is not shown.');
    expect(omitted({ ...ready, cases_omitted: 4 })).toBe('4 more red cases are not shown.');
  });
});

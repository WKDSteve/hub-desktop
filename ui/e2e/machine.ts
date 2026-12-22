// A real hub against a machine that exists only for it: the binary of this repository with fake roots, the fake
// program of crates/fake-app for every app, a fake ai-desktop on a port, the browser replaced by a file. Nothing of
// the real machine is looked at or started: the roots, the config folders, the ports and the environment are the
// machine's, and the environment of the hub holds nothing else. The browser tests use it through e2e/fixture.ts, the
// demo machine of the test sheets (e2e/demo.ts) without Playwright: nothing here needs it.

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer as createHttp, type Server } from 'node:http';
import { createServer as createNet } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ending, stopProgram, type Ending } from './ending.ts';
import { completeLines } from './lines.ts';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const HUB = join(repo, 'target', 'debug', `hub-desktop${exe}`);
const FAKE = join(repo, 'target', 'debug', `fake-app${exe}`);

/** What the machine of a test has on it. */
export interface Machine {
  /** tasks: the program, the web variant (a page in a checkout), a vault. */
  tasks: { native: boolean; web: boolean; vault: boolean };
  rules: boolean;
  docmap: boolean;
  /** ai-desktop: not installed, or installed and its port is free, serves its health, or answers as somebody else. */
  ai: 'none' | 'stopped' | 'running' | 'busy';
  /** The program of testing-desktop (`testing-hub`), which the monitor asks for a run. */
  testing?: boolean;
  /** The hub of tasks runs: `hub.json` in its config folder and a server that answers `hello` as that hub. */
  tasksRunning?: boolean;
  /** The build the running hub of tasks says hello with (a short commit id); without it, it names none. */
  tasksBuild?: string;
  /**
   * A fake of GitHub's releases on a port of the machine, told to the hub by `HUB_DESKTOP_RELEASES_ORIGIN` (a debug
   * build only): for each repository (`owner/name`) the build its rolling release names; any other is a 404.
   */
  releases?: Record<string, string>;
  /**
   * The tag releases of the same fake, for each repository (`owner/name`) as GitHub lists them (newest first): `tag`
   * and whether it is a pre-release. The list of a repository without an entry is empty.
   */
  tagReleases?: Record<string, { tag: string; prerelease: boolean }[]>;
  /**
   * The release the hub takes itself for a build of (`HUB_DESKTOP_CHANNEL`, a debug build only): a hub of a tag
   * release compares its version with `tagReleases`. Without it, the hub of the tests is a local build.
   */
  hubChannel?: 'rolling' | 'tag' | 'local';
  /** The text of `catalog-overlay.json` in the config folder of the hub. */
  overlay?: string;
  /** The export folder of testing.nvim that `config.json` names: a fleet of four repositories, or one that cannot be read. */
  testingExport?: 'fleet' | 'broken';
  /**
   * tasks-web as a real git clone (instead of a bare page) of an origin in the test folder: one commit behind it, or
   * behind it and with a local change.
   */
  tasksWebClone?: 'behind' | 'dirty';
}

/** The page of tasks-web before and after the commit the clone does not have yet. */
export const PAGE_BEFORE = '<!doctype html><title>tasks</title><p>before</p>\n';
export const PAGE_AFTER = '<!doctype html><title>tasks</title><p>after</p>\n';

const sha256 = (text: string): string => createHash('sha256').update(text).digest('hex');

/** git in `cwd`, as the person of the test (no global config of the machine is needed). */
function git(cwd: string, ...args: string[]): void {
  const run = spawnSync('git', ['-c', 'user.name=e2e', '-c', 'user.email=e2e@example.invalid', '-c', 'core.autocrlf=false', ...args], {
    cwd,
    encoding: 'utf8',
  });
  if (run.status !== 0) throw new Error(`git ${args.join(' ')}: ${run.stderr}`);
}

/**
 * The git part of a machine with a clone of tasks-web, made once per worker in `template`: an origin with two commits
 * (`origin/tasks-web.git`) and a clone that has only the first (`Repos/tasks-web`). The clone names its origin by a
 * relative path, so a copy of both into the folder of a test is a clone of that test's origin. Twelve git processes,
 * which on Windows at low priority next to other load took most of the 30 s of a test; a copy starts none.
 */
export function makeGitTemplate(template: string): void {
  const origin = join(template, 'origin', 'tasks-web.git');
  const work = join(template, 'origin', 'work');
  const dir = join(template, 'Repos', 'tasks-web');
  mkdirSync(origin, { recursive: true });
  mkdirSync(work, { recursive: true });
  mkdirSync(dirname(dir), { recursive: true });
  git(origin, 'init', '--bare', '-b', 'main');
  git(work, 'init', '-b', 'main');
  // As in tasks-web: the page and its sums are bytes, never turned into CRLF by a checkout (`core.autocrlf` of
  // Git for Windows), or the page would no longer match its line.
  writeFileSync(join(work, '.gitattributes'), '*.html -text\nSHA256SUMS -text\n');
  git(work, 'add', '.gitattributes');
  const commit = (page: string, message: string) => {
    writeFileSync(join(work, 'tasks.html'), page);
    writeFileSync(join(work, 'SHA256SUMS'), `${sha256(page)}  tasks.html\n`);
    git(work, 'add', 'tasks.html', 'SHA256SUMS');
    git(work, 'commit', '-q', '-m', message);
    git(work, 'push', '-q', origin, 'main');
  };
  commit(PAGE_BEFORE, 'before');
  git(dirname(dir), 'clone', '-q', origin, dir);
  // The hub runs git in the clone: from there the origin of a copy is two folders up.
  git(dir, 'remote', 'set-url', 'origin', '../../origin/tasks-web.git');
  commit(PAGE_AFTER, 'after');
}

/** The origin and the clone of the template in `root` (files only, no process); `dirty`: the person changed the page. */
function cloneBehind(template: string, root: string, dirty: boolean): void {
  cpSync(join(template, 'origin', 'tasks-web.git'), join(root, 'origin', 'tasks-web.git'), { recursive: true });
  const dir = join(root, 'Repos', 'tasks-web');
  cpSync(join(template, 'Repos', 'tasks-web'), dir, { recursive: true });
  if (dirty) writeFileSync(join(dir, 'tasks.html'), PAGE_BEFORE + '<!-- a change of the person -->\n');
}

/** Remove a folder of a test; the files of a program that just ended may be held for a moment. True: it is gone. */
export async function removeDir(dir: string, tries: number): Promise<boolean> {
  for (let i = 0; i < tries; i++) {
    try {
      rmSync(dir, { recursive: true, force: true });
      return true;
    } catch {
      await new Promise((r) => setTimeout(r, 200));
    }
  }
  return false;
}

/**
 * The machines of this process that are not cleaned up yet, by folder, with their teardown. A test that runs out of
 * time may end before its teardown is done (or before `startHub` returned it): the worker cleans up what is left.
 */
export const unfinished = new Map<string, () => Promise<void>>();

export const FULL: Machine = {
  tasks: { native: true, web: false, vault: true },
  rules: true,
  docmap: true,
  ai: 'busy',
};

/** The build the running hub of tasks names on the demo machine, and the newer one its rolling release names. */
export const DEMO_BUILDS = { running: '1111111', released: '2222222' } as const;

/**
 * The demo machine of the test sheets (e2e/demo.ts): tasks installed as a program that runs and names its build, and
 * as a page of the web variant (which the hub can update, also on the workstation); rules and docmap installed; a fake
 * of GitHub's releases that names a newer build of tasks-desktop. The tile of Tasks can then show "Update".
 */
export const DEMO: Machine = {
  tasks: { native: true, web: true, vault: true },
  rules: true,
  docmap: true,
  ai: 'none',
  tasksRunning: true,
  tasksBuild: DEMO_BUILDS.running,
  releases: { 'WKDSteve/tasks-desktop': DEMO_BUILDS.released },
};

/**
 * A hub of a tag release (the version of the crate, 0.1.0 until a release bumps it) with a newer tag release, a
 * pre-release above it and the rolling build at the fake of the releases: the options name the newer tag release.
 */
export const TAG_HUB: Machine = {
  tasks: { native: false, web: false, vault: false },
  rules: false,
  docmap: false,
  ai: 'none',
  hubChannel: 'tag',
  releases: { 'WKDSteve/hub-desktop': '3333333' },
  tagReleases: {
    'WKDSteve/hub-desktop': [
      { tag: 'v99.0.0-rc.1', prerelease: true },
      { tag: 'v99.0.0', prerelease: false },
      { tag: 'v0.0.1', prerelease: false },
    ],
  },
};

/** Nothing installed, no vault, no running app: the hub of a person's first start (app `hub` of the test sheets). */
const EMPTY: Machine = {
  tasks: { native: false, web: false, vault: false },
  rules: false,
  docmap: false,
  ai: 'none',
};

/** tasks, rules and docmap installed as the fake program, which only logs its start; nothing runs. */
const INSTALLED: Machine = {
  tasks: { native: true, web: false, vault: true },
  rules: true,
  docmap: true,
  ai: 'none',
};

/**
 * The machines of the test sheets, by the name e2e/demo.ts takes (`--machine=<name>`, .testing.lua): `demo` (above),
 * `installed` (tiles), the same with an overlay of the catalog that hides docmap and streamtap and puts rules first
 * (`overlay`), the same with testing-desktop and the testing export of the e2e tests (`export`, testing-monitor), and
 * `empty` (nothing installed, the sheets ci-options, not-installed and sign-out).
 */
export const SHEET_MACHINES = {
  demo: DEMO,
  empty: EMPTY,
  installed: INSTALLED,
  overlay: {
    ...INSTALLED,
    overlay: JSON.stringify({ schema: 'hub-catalog/1', hidden: ['docmap', 'streamtap'], order: ['rules', 'tasks'] }),
  },
  export: { ...INSTALLED, testing: true, testingExport: 'fleet' },
} as const satisfies Record<string, Machine>;

export interface Hub {
  port: number;
  webPort: number;
  root: string;
  /** A one-time pairing link of the hub (`hub-desktop link`). */
  link(): string;
  /** The starts the fake program of an app logged (its argument lists). */
  starts(app: keyof typeof PROGRAMS): string[][];
  /** The links the hub opened in "the browser" (a file in the test). */
  opened(): string[];
  /** `config.json` of the hub. */
  settings(): Record<string, unknown>;
  /** A file of the machine of the test, as text (`Repos/tasks-web/tasks.html`). */
  file(below: string): string;
}

/** How `startHub` makes the machine. */
export interface StartOptions {
  /** The folder of `makeGitTemplate`, for a machine with a clone of tasks-web. */
  gitTemplate?: string;
  /**
   * Gets the teardown at once, before anything that may take long, so a test that runs out of time while the hub
   * starts still cleans up.
   */
  register?: (stop: () => Promise<void>) => void;
  /**
   * The folder the machine is made in, which must be empty or new (a test sheet's `${temp}`); it is left in place at
   * the end, its owner removes it. Without it, a new folder below the system's temp, removed at the end.
   */
  root?: string;
}

const PROGRAMS = {
  tasks: 'Local/tasks-desktop/bin/tasks-hub',
  rules: 'Local/rules-desktop/bin/rules-hub',
  docmap: 'Local/docmap-desktop/docmap-desktop',
  ai: 'Local/Programs/ai-desktop/app/ai-desktop',
  testing: 'Local/testing-desktop/bin/testing-hub',
} as const;

function freePort(): Promise<number> {
  return new Promise((resolvePort, reject) => {
    const server = createNet();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      const port = typeof address === 'object' && address !== null ? address.port : 0;
      server.close(() => resolvePort(port));
    });
  });
}

function listen(server: Server, port: number): Promise<void> {
  return new Promise((resolveListen, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => resolveListen());
  });
}

/** Starts a hub on a machine and returns it with its teardown. */
export async function startHub(
  machine: Machine,
  { gitTemplate, register, root: given }: StartOptions = {},
): Promise<{ hub: Hub; stop: () => Promise<void> }> {
  for (const file of [HUB, FAKE]) {
    if (!existsSync(file)) throw new Error(`${file} is missing: run \`cargo build --workspace\` first`);
  }
  if (given !== undefined) mkdirSync(given, { recursive: true });
  const root = given ?? mkdtempSync(join(tmpdir(), 'hub-desktop-e2e-'));
  const at = (below: string) => join(root, ...below.split('/'));
  let child: { process: ChildProcess; end: Ending } | undefined;
  const ai: Server[] = [];
  const tasksHub: Server[] = [];
  const releases: Server[] = [];
  let stopping: Promise<void> | undefined;
  const stop = (): Promise<void> =>
    (stopping ??= (async () => {
      if (child) await stopProgram(child.process, child.end);
      await Promise.all([...ai, ...tasksHub, ...releases].map((s) => new Promise<void>((r) => s.close(() => r()))));
      if (given !== undefined || (await removeDir(root, 20))) unfinished.delete(root);
    })());
  unfinished.set(root, stop);
  register?.(stop);
  const install = (below: string) => {
    const file = at(below + exe);
    mkdirSync(dirname(file), { recursive: true });
    copyFileSync(FAKE, file);
  };
  const page = (below: string) => {
    mkdirSync(dirname(at(below)), { recursive: true });
    writeFileSync(at(below), '<!doctype html><title>page</title><p>a page of the web variant</p>');
  };

  if (machine.tasks.native) install(PROGRAMS.tasks);
  if (machine.tasksWebClone) {
    if (gitTemplate === undefined) throw new Error('a machine with a clone needs the git template of the worker');
    cloneBehind(gitTemplate, root, machine.tasksWebClone === 'dirty');
  } else if (machine.tasks.web) page('Repos/tasks-web/tasks.html');
  if (machine.rules) install(PROGRAMS.rules);
  if (machine.docmap) install(PROGRAMS.docmap);
  if (machine.ai !== 'none') install(PROGRAMS.ai);
  if (machine.testing) install(PROGRAMS.testing);
  mkdirSync(at('Repos'), { recursive: true });
  mkdirSync(at('vault'), { recursive: true });

  const aiPort = await freePort();
  if (machine.ai === 'running' || machine.ai === 'busy') {
    const body =
      machine.ai === 'running'
        ? { status: 'ok', model_router_ready: true, backends: [] }
        : { hello: 'somebody else' };
    const server = createHttp((_req, res) => {
      res.setHeader('Content-Type', 'application/json');
      res.end(JSON.stringify(body));
    });
    await listen(server, aiPort);
    ai.push(server);
  }

  if (machine.tasksRunning) {
    const tasksPort = await freePort();
    const server = createHttp((_req, res) => {
      res.setHeader('Content-Type', 'application/json');
      res.end(
        JSON.stringify({
          app: 'tasks-desktop',
          instance: 'e2e-instance',
          setup_required: false,
          setup_reason: null,
          ...(machine.tasksBuild === undefined ? {} : { build: machine.tasksBuild }),
        }),
      );
    });
    await listen(server, tasksPort);
    tasksHub.push(server);
    mkdirSync(at('cfg-tasks'), { recursive: true });
    writeFileSync(
      at('cfg-tasks/hub.json'),
      JSON.stringify({ app: 'tasks-desktop', port: tasksPort, pid: 4242, version: '0.0.0', instance: 'e2e-instance' }),
    );
  }
  let releasesOrigin: string | undefined;
  if (machine.releases !== undefined || machine.tagReleases !== undefined) {
    // What the page asks GitHub (`releaseUrl` and `releasesUrl` of src/lib/updates.ts), answered from the tables; a
    // fetch of another origin, so the answer allows any (as GitHub's does).
    const named = machine.releases ?? {};
    const tagged = machine.tagReleases ?? {};
    const server = createHttp((req, res) => {
      res.setHeader('Access-Control-Allow-Origin', '*');
      res.setHeader('Content-Type', 'application/json');
      const listed = /^\/repos\/([^/]+\/[^/]+)\/releases\?per_page=30$/.exec(req.url ?? '')?.[1];
      if (req.method === 'GET' && listed !== undefined) {
        const list = (tagged[listed] ?? []).map(({ tag, prerelease }) => ({ tag_name: tag, name: tag, draft: false, prerelease }));
        res.end(JSON.stringify(list));
        return;
      }
      const repo = /^\/repos\/([^/]+\/[^/]+)\/releases\/tags\/latest$/.exec(req.url ?? '')?.[1];
      const build = repo === undefined ? undefined : named[repo];
      if (req.method !== 'GET' || build === undefined) {
        res.statusCode = 404;
        res.end(JSON.stringify({ message: 'Not Found' }));
        return;
      }
      res.end(JSON.stringify({ tag_name: 'latest', name: `Rolling build (${build})`, prerelease: true }));
    });
    const releasesPort = await freePort();
    await listen(server, releasesPort);
    releases.push(server);
    releasesOrigin = `http://127.0.0.1:${releasesPort}`;
  }
  const port = await freePort();
  const webPort = await freePort();
  const env: Record<string, string> = {
    // Nothing of the real environment: a variable of the person (a vault, a port) must not reach the hub, and the
    // programs it starts, by accident. The system's own are what a program needs to run.
    PATH: process.env['PATH'] ?? '',
    SystemRoot: process.env['SystemRoot'] ?? '',
    windir: process.env['windir'] ?? '',
    TEMP: root,
    TMP: root,
    LOCALAPPDATA: at('Local'),
    APPDATA: at('Roaming'),
    PROGRAMFILES: at('Program Files'),
    USERPROFILE: at('Home'),
    HOME: at('Home'),
    REPOS_DIR: at('Repos'),
    HUB_DESKTOP_CONFIG_DIR: at('cfg-hub'),
    TASKS_DESKTOP_CONFIG_DIR: at('cfg-tasks'),
    RULES_DESKTOP_CONFIG_DIR: at('cfg-rules'),
    TESTING_DESKTOP_CONFIG_DIR: at('cfg-testing'),
    HUB_DESKTOP_PORT: String(port),
    HUB_DESKTOP_WEB_PORT: String(webPort),
    AI_DESKTOP_PORT: String(aiPort),
    HUB_DESKTOP_BROWSER_LOG: at('browser.log'),
    HUB_DESKTOP_NO_LAUNCH: '1',
    // Never the private machine: there the hub would install real releases with the gh and PowerShell of the PATH.
    // On the workstation it only pulls clones, which the tests make in their own folder.
    NVIM_MACHINE_ROLE: 'workstation',
  };
  if (machine.tasks.vault) env['TASKS_VAULT'] = at('vault');
  // The page asks the fake instead of GitHub; a debug build of the hub takes it, a release build never.
  if (releasesOrigin !== undefined) env['HUB_DESKTOP_RELEASES_ORIGIN'] = releasesOrigin;
  // The release the hub takes itself for a build of; a debug build takes it, a release build never.
  if (machine.hubChannel !== undefined) env['HUB_DESKTOP_CHANNEL'] = machine.hubChannel;

  mkdirSync(at('cfg-hub'), { recursive: true });
  if (machine.overlay !== undefined) writeFileSync(at('cfg-hub/catalog-overlay.json'), machine.overlay);
  if (machine.testingExport !== undefined) {
    const dir = at('Export');
    mkdirSync(dir, { recursive: true });
    if (machine.testingExport === 'fleet') {
      const row = (name: string, extra: Record<string, unknown>) => ({ key: `${name}-0123456789ab`, name, ...extra });
      const fleet = JSON.stringify({
        schema: 'testing-export/1',
        kind: 'fleet',
        form: 'export',
        generated_at: '2026-11-01T10:00:00Z',
        // Every row says what is kept of `ci commit`; delta has nothing, gamma does not say.
        capabilities: ['ci_commit', 'fleet', 'manifest', 'repo'],
        classes: { checked: true, problem: null },
        repos: [
          row('beta.nvim', {
            local: { verdict: 'green', stale: 0 },
            // A red check, and the proof that came after it.
            ci_commit: {
              verdict: 'regression', sha: 'a1', base: null, quick: true, profile: 'full',
              origin: 'wsl', system: 'linux', time: '2026-11-01T08:00:00Z',
            },
            ci_proof: { tree: 'b2', commit: 'a2', profile: 'full', origin: 'snapshot', system: 'windows', time: '2026-11-01T09:00:00Z' },
            ci_remote: { state: 'success' },
          }),
          row('alpha.nvim', { local: { verdict: 'red', stale: 0 }, counts: { fail: 3, flaky: 0 }, ci_commit: null, ci_proof: null }),
          row('gamma.nvim', { local: { verdict: 'green', stale: 2 } }),
          row('delta.nvim', { local: null, ci_commit: null, ci_proof: null }),
        ],
      });
      writeFileSync(join(dir, 'fleet.json'), fleet);
      // The red cases of alpha: two files, out of order, one message with markup that must stay text.
      const red = (file: string, line: number, status: string, message: string) => ({
        id: `${file}::${line}`, file, line, status, name: `case at ${line}`, describe: ['reader'], duration_ms: 1, flaky: false,
        message, expected: status === 'fail' ? 'one\ntwo' : null, actual: status === 'fail' ? 'one\nthree' : null,
        fails: [], fails_total: null,
      });
      const alpha = JSON.stringify({
        schema: 'testing-export/1', kind: 'repo', form: 'export', local_read: true,
        repo: { key: 'alpha.nvim-0123456789ab', name: 'alpha.nvim' },
        cases_red: 3, cases_omitted: 1,
        cases: [
          red('TESTS/z_spec.lua', 4, 'timeout', 'the case ran longer than 5000 ms'),
          red('TESTS/a_spec.lua', 20, 'fail', '<img src=x onerror="window.pwned=1"> expected two'),
        ],
      });
      mkdirSync(join(dir, 'repos'), { recursive: true });
      writeFileSync(join(dir, 'repos', 'alpha.nvim-0123456789ab.json'), alpha);
      const files = [
        { path: 'fleet.json', sha256: '0'.repeat(64), bytes: Buffer.byteLength(fleet) },
        { path: 'repos/alpha.nvim-0123456789ab.json', sha256: '0'.repeat(64), bytes: Buffer.byteLength(alpha) },
      ];
      writeFileSync(join(dir, 'testing-export.json'), JSON.stringify({ schema: 'testing-export/1', kind: 'manifest', form: 'export', files }));
    }
    writeFileSync(at('cfg-hub/config.json'), JSON.stringify({ testing_export: dir }));
  }
  const running: ChildProcess = spawn(HUB, [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
  const end = ending(running);
  child = { process: running, end };
  let out = '';
  running.stdout?.on('data', (chunk: Buffer) => (out += chunk.toString()));
  running.stderr?.on('data', (chunk: Buffer) => (out += chunk.toString()));
  const started = Date.now();
  while (!/#pair=[0-9a-f]+/.test(out)) {
    if (Date.now() - started > 20_000 || end.done()) {
      running.kill();
      throw new Error(`the hub did not start:\n${out}`);
    }
    await new Promise((r) => setTimeout(r, 50));
  }

  const link = (): string => {
    const run = spawnSync(HUB, ['link'], { env, encoding: 'utf8' });
    const text = run.stdout.trim();
    if (!/^http:\/\/127\.0\.0\.1:\d+\/#pair=[0-9a-f]+$/.test(text)) throw new Error(`no link: ${text} ${run.stderr}`);
    return text;
  };

  const hub: Hub = {
    port,
    webPort,
    root,
    link,
    starts: (app) => {
      const log = at(PROGRAMS[app] + exe).replace(/[^\\/]+$/, 'fake-app.log');
      if (!existsSync(log)) return [];
      // The fake program may be writing its line right now: only finished lines count.
      return completeLines(readFileSync(log, 'utf8')).map((l) => (JSON.parse(l) as { argv: string[] }).argv);
    },
    opened: () => {
      const log = at('browser.log');
      return existsSync(log) ? completeLines(readFileSync(log, 'utf8')) : [];
    },
    settings: () => {
      const file = at('cfg-hub/config.json');
      return existsSync(file) ? (JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>) : {};
    },
    file: (below) => readFileSync(at(below), 'utf8'),
  };

  return { hub, stop };
}

// The update badge: does GitHub name a newer build than the one the app runs? The page asks (the hub does not, concept
// 5.3): only when a person presses the button, at most once a day for each app, only for public repositories, without
// a token or a cookie. What comes back is read as foreign data: one short commit id out of the title of the rolling
// release, anything else is "not known". The hub itself, when it is a build of a tag release (decided 2026-12-08,
// "tag → next tag"), is asked about its tag releases instead: the newest published `vX.Y.Z`, compared by number.

import type { HubApp } from './api';

/** The one address besides the hub that the page may reach (the same as `with_connect_src` in the hub). */
export const RELEASES_ORIGIN = 'https://api.github.com';

/**
 * The origin the checker asks, from what the hub named (`releases` of `GET /api/hub/updates`): GitHub, unless the hub
 * names a fake on loopback (`http://127.0.0.1:<port>`, only a debug build with `HUB_DESKTOP_RELEASES_ORIGIN` does).
 * Anything else, or nothing, is GitHub: the page never learns the origin from the link or its own storage, and asking
 * an origin the hub did not allow would only be refused by its `connect-src`.
 */
export function releasesOrigin(named: unknown): string {
  if (typeof named !== 'string') return RELEASES_ORIGIN;
  try {
    const url = new URL(named);
    const fake = url.protocol === 'http:' && url.hostname === '127.0.0.1' && url.port !== '' && url.origin === named;
    return fake ? named : RELEASES_ORIGIN;
  } catch {
    return RELEASES_ORIGIN;
  }
}

/** An app is asked about at most this often. */
export const DAY_MS = 24 * 60 * 60 * 1000;

/** More than this is no answer of ours (a release with its assets is a few kilobytes). */
const MAX_REPLY_CHARS = 512 * 1024;
const MAX_TITLE_CHARS = 120;

/** A question GitHub has not answered by then is given up (the button would stay disabled otherwise). */
export const ASK_TIMEOUT_MS = 15_000;

/** A build that is a commit id: only that can be compared with the commit id of a release title. */
const COMMIT = /^[0-9a-f]{7,40}$/i;

/** A tag of a release (`release.yml` takes `vX.Y.Z` only); a pre-release (`v1.0.0-rc.1`) is no tag of this form. */
const TAG = /^v(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/;

/** A version as `hello` says it (`X.Y.Z`). */
const VERSION = /^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/;

/** A release list is read up to this many entries (GitHub gives the newest first). */
export const RELEASES_PER_PAGE = 30;

/** `Rolling build (<sha7>)`: the title the release kit gives the rolling release (`release-kit/README.md`). */
const ROLLING_TITLE = /^Rolling build \(([0-9a-f]{7,40})\)$/;

/** What the check found out about one app. */
export type UpdateState = 'available' | 'current' | 'unknown';

/** The three numbers of `X.Y.Z` or of a tag `vX.Y.Z`; `null` for anything else. */
export function versionOf(text: string | null | undefined): [number, number, number] | null {
  if (typeof text !== 'string') return null;
  const m = TAG.exec(text) ?? VERSION.exec(text);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

/** Whether `tag` is a higher version than `version`, by number (`v0.10.0` is above `0.9.0`). Unknown: not higher. */
export function isNewer(tag: string | null | undefined, version: string | null | undefined): boolean {
  const a = versionOf(tag);
  const b = versionOf(version);
  if (!a || !b) return false;
  const [x, y, z] = a;
  const [p, q, r] = b;
  return x !== p ? x > p : y !== q ? y > q : z > r;
}

/**
 * The newest tag of a list of releases as GitHub gives it: published (no draft), no pre-release, named `vX.Y.Z`.
 * Anything else in the list is left out; `null`: none, or no list.
 */
export function newestTag(doc: unknown): string | null {
  if (!Array.isArray(doc)) return null;
  let best: string | null = null;
  for (const release of doc.slice(0, RELEASES_PER_PAGE)) {
    if (typeof release !== 'object' || release === null) continue;
    const { tag_name: tag, draft, prerelease } = release as { tag_name?: unknown; draft?: unknown; prerelease?: unknown };
    if (draft !== false || prerelease !== false || typeof tag !== 'string' || !TAG.test(tag)) continue;
    if (best === null || isNewer(tag, best)) best = tag;
  }
  return best;
}

/** The build a release says it is: the short commit id of its title, or `null` for any other form. */
export function buildOfRelease(doc: unknown): string | null {
  if (typeof doc !== 'object' || doc === null) return null;
  const name = (doc as { name?: unknown }).name;
  if (typeof name !== 'string' || name.length > MAX_TITLE_CHARS) return null;
  return ROLLING_TITLE.exec(name)?.[1] ?? null;
}

/**
 * Whether `available` is another build than `installed`. Both must be known; the ids are short commit ids that may
 * differ in length, so one that starts the other is the same commit.
 */
export function differs(installed: string | null | undefined, available: string | null): boolean {
  if (!installed || !available) return false;
  const a = installed.toLowerCase();
  return !(available.startsWith(a) || a.startsWith(available));
}

/** The state of an app from what is known of it. */
export function stateOf(installed: string | null | undefined, available: string | null): UpdateState {
  if (!installed || !available) return 'unknown';
  return differs(installed, available) ? 'available' : 'current';
}

/**
 * The state of an app: a build of a tag release (`release`) against the newest tag, by number and only forward; any
 * other against the commit of the rolling build.
 */
export function stateOfApp(app: HubApp, available: string | null): UpdateState {
  if (app.release) {
    if (!versionOf(app.release) || !available || !TAG.test(available)) return 'unknown';
    return isNewer(available, app.release) ? 'available' : 'current';
  }
  return stateOf(app.build, available);
}

/** Whether what was kept for an app is of the form its check gives (a tag for a tag release, else a commit). */
function fits(app: HubApp, available: string | null): boolean {
  return available === null || (app.release ? TAG.test(available) : COMMIT.test(available));
}

/**
 * Whether the app may be asked about: installed, public, with a build it reports that is a commit id (a build of
 * another form, `dev` say, cannot be compared and would always look older) or, the hub itself only, the version of
 * the tag release it is a build of, and a repository named plainly.
 */
export function askable(app: HubApp): boolean {
  const comparable = app.release
    ? !app.build && VERSION.test(app.release)
    : typeof app.build === 'string' && COMMIT.test(app.build);
  return (
    app.installed &&
    !app.href &&
    !app.repo.private &&
    comparable &&
    PLAIN.test(app.repo.owner) &&
    PLAIN.test(app.repo.name)
  );
}

const PLAIN = /^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$/;

/** The id under which the hub itself is asked about and kept (no app of the catalog is called so). */
export const SELF_ID = 'hub-desktop';

/**
 * The hub itself as the checker sees an app: installed, public, with the build it said hello with. It is not a tile;
 * it only goes into the round of "Check for updates", under the same rules. A rolling build is asked about by its
 * commit; a build of a tag release (`release`: its version, when the hub says its channel is `tag`) by its version
 * among the tag releases; a local build (no commit, no release) is never asked about.
 */
export function selfApp(build: string | null, release: string | null = null): HubApp {
  return {
    id: SELF_ID,
    name: 'Hub',
    summary: '',
    status: 'available',
    installed: true,
    native: true,
    web: false,
    default_mode: 'native',
    run: 'running',
    setup: null,
    stoppable: false,
    build,
    ...(release ? { release } : {}),
    install: { hint: 'release', page: null, file: null },
    repo: { owner: 'WKDSteve', name: 'hub-desktop', private: false },
  };
}

/** The release the rolling build is published as, at GitHub or at the origin the hub named. */
export function releaseUrl(repo: { owner: string; name: string }, origin: string = RELEASES_ORIGIN): string {
  return `${origin}/repos/${repo.owner}/${repo.name}/releases/tags/latest`;
}

/** The newest releases of a repository (the tag releases a build of a tag release is compared with). */
export function releasesUrl(repo: { owner: string; name: string }, origin: string = RELEASES_ORIGIN): string {
  return `${origin}/repos/${repo.owner}/${repo.name}/releases?per_page=${RELEASES_PER_PAGE}`;
}

/** Whether the last question is old enough for a new one. A time in the future (a clock set back) is not young. */
export function due(last: number | null, now: number): boolean {
  return last === null || last > now || now - last >= DAY_MS;
}

/** The part of `localStorage` the checker uses; a profile that blocks it keeps the check working, only without the limit. */
export interface Memory {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** What was last learned about an app: when it was asked, and which build GitHub named. */
interface Kept {
  at: number;
  available: string | null;
}

const KEY = 'hub-desktop.update.';

function safely<T>(call: () => T, fallback: T): T {
  try {
    return call();
  } catch {
    return fallback;
  }
}

/** What a round of asking came to. */
export interface Round {
  states: Record<string, UpdateState>;
  /** The build GitHub named for each app that was judged (`null`: it named none we can read). */
  available: Record<string, string | null>;
  /** GitHub did not answer in a way we can use (rate limit, offline, a form we do not know). */
  failed: boolean;
}

export class UpdateChecker {
  #origin = RELEASES_ORIGIN;

  constructor(
    private readonly fetchFn: typeof fetch,
    private readonly memory: Memory | null,
    private readonly now: () => number = () => Date.now(),
    private readonly timeoutMs: number = ASK_TIMEOUT_MS,
  ) {}

  /** Ask where the hub says (`releases` of its list of updates), see `releasesOrigin`. */
  useOrigin(named: unknown): void {
    this.#origin = releasesOrigin(named);
  }

  /** The origin the next question goes to. */
  get origin(): string {
    return this.#origin;
  }

  /** What a fake names is kept apart from what GitHub named: it must never pass for GitHub's answer of the day. */
  #key(id: string): string {
    return this.#origin === RELEASES_ORIGIN ? KEY + id : `${KEY}${this.#origin}.${id}`;
  }

  #read(id: string): Kept | null {
    const raw = safely(() => this.memory?.getItem(this.#key(id)) ?? null, null);
    if (raw === null) return null;
    const doc = safely<unknown>(() => JSON.parse(raw), null);
    if (typeof doc !== 'object' || doc === null) return null;
    const { at, available } = doc as { at?: unknown; available?: unknown };
    if (typeof at !== 'number' || !Number.isFinite(at)) return null;
    if (available !== null && (typeof available !== 'string' || !(/^[0-9a-f]{7,40}$/.test(available) || TAG.test(available))))
      return null;
    return { at, available };
  }

  #keep(id: string, kept: Kept): void {
    safely(() => this.memory?.setItem(this.#key(id), JSON.stringify(kept)), undefined);
  }

  /**
   * Ask GitHub about one repository. `undefined`: no usable answer (refused, offline, too slow); `null`: GitHub
   * answered and names no build we can read, also when the repository has no rolling release (404). For a build of a
   * tag release the answer is the newest tag release, whether above the version or not (`stateOfApp` compares).
   */
  async #ask(app: HubApp): Promise<string | null | undefined> {
    const tagged = Boolean(app.release);
    try {
      const url = tagged ? releasesUrl(app.repo, this.#origin) : releaseUrl(app.repo, this.#origin);
      const res = await this.fetchFn(url, {
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        headers: { Accept: 'application/vnd.github+json' },
        signal: AbortSignal.timeout(this.timeoutMs),
      });
      if (res.status === 404) return null;
      if (!res.ok) return undefined;
      const text = await res.text();
      if (text.length > MAX_REPLY_CHARS) return undefined;
      const doc: unknown = JSON.parse(text);
      return tagged ? newestTag(doc) : buildOfRelease(doc);
    } catch {
      return undefined;
    }
  }

  /** Check the apps that may be asked about; an app asked less than a day ago is judged from what was kept. */
  async check(apps: readonly HubApp[]): Promise<Round> {
    const states: Record<string, UpdateState> = {};
    const available: Record<string, string | null> = {};
    let failed = false;
    for (const app of apps.filter(askable)) {
      let kept = this.#read(app.id);
      // A hub that changed its channel since (a tag release after a rolling build) is asked again.
      if (kept !== null && !fits(app, kept.available)) kept = null;
      if (kept === null || due(kept.at, this.now())) {
        // After one refusal (a rate limit holds for every repository) the other apps are not asked this round; a
        // repository without a rolling release is an answer, not a refusal.
        const found = failed ? undefined : await this.#ask(app);
        if (found === undefined) {
          failed = true;
          states[app.id] = kept ? stateOfApp(app, kept.available) : 'unknown';
          if (kept) available[app.id] = kept.available;
          continue;
        }
        kept = { at: this.now(), available: found };
        this.#keep(app.id, kept);
      }
      states[app.id] = stateOfApp(app, kept.available);
      available[app.id] = kept.available;
    }
    return { states, available, failed };
  }
}

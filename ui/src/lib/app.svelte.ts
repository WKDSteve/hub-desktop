// What the page knows: whether it has a session, what the hub lists, which starts are on their way, and the
// one-line message of the last click.

import { signOut } from 'appkit-ui/signout';
import type { ToastMessage } from 'appkit-ui/toast';
import {
  ApiError,
  type Apps,
  type Hello,
  type HubApp,
  type HubApi,
  type HubReleases,
  type LaunchAsk,
  type Mode,
  type SelfUpdateInfo,
  type UpdateInfo,
  type UpdateJob,
} from './api';
import { type AutoUpdateView, changesOf } from './autoupdate';
import { CI_NONE, type CiView } from './ci';
import { kitText } from './kittext';
import { type CasesView, type MonitorReading, NOT_CONFIGURED, TESTING_ID } from './monitor';
import { askable, differs, SELF_ID, selfApp, stateOfApp, type UpdateChecker } from './updates';
import { active, handedOver, jobLabel, reasonText, roundText, updatable, whyNot } from './updating';
import type { Tab } from './tabs';
import { t } from './i18n.svelte';

/** `starting`: the code is traded. `unpaired`: no session and no code (open the link of `hub-desktop link`). */
export type Phase = 'starting' | 'ready' | 'unpaired' | 'error';

/** The place the session survives a reload of the tab: the token only, never in a store that outlives the tab. */
export interface TokenStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** Time, as the page gets it: replaced in the tests. */
export interface Clock {
  now(): number;
  sleep(ms: number): Promise<void>;
  /** Run `fn` after `ms`; the returned function cancels it. */
  later(ms: number, fn: () => void): () => void;
  /** Whether the tab is shown; a clock that does not know says nothing, and the page counts as shown. */
  visible?(): boolean;
}

export const realClock: Clock = {
  now: () => Date.now(),
  sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  later: (ms, fn) => {
    const timer = setTimeout(fn, ms);
    return () => clearTimeout(timer);
  },
  visible: () => typeof document === 'undefined' || document.visibilityState === 'visible',
};

/** The look at the list while the tab is shown, and the wait of a hidden tab between two checks of `visible`. */
const WATCH_BEAT_MS = 1000;
const HIDDEN_BEAT_MS = 30_000;

/** The viewer's word about an app of the web hub (the page cannot look at the machine). */
export interface Presence {
  mark(id: string, missing: boolean): Promise<void>;
  /** The browser has a folder dialog: the person can pick the folder of the clones once. */
  readonly canChooseFolder: boolean;
  chooseFolder(): Promise<FolderOutcome>;
}

/** What picking the folder of the clones came to. */
export type FolderOutcome =
  | { kind: 'scanned'; present: number; missing: number }
  | { kind: 'cancelled' }
  | { kind: 'unsupported' }
  | { kind: 'failed'; message: string };

const TOKEN_KEY = 'hub-desktop.session';

/** How long a start may take before the tile stops saying so, and how long a program that cannot be looked at. */
const START_LIMIT_MS = 15_000;
const BLIND_START_MS = 3_000;
/** Clicks on a tile within this time of the last one are one click (a double click). */
const SAME_CLICK_MS = 1_500;
const TOAST_MS = 6_000;

/** Run a storage call; a profile that blocks the storage keeps the page working, only without the reload. */
function safely<T>(call: () => T, fallback: T): T {
  try {
    return call();
  } catch {
    return fallback;
  }
}

/** What a refusal of a start says, in words for the person. */
function refusal(name: string, e: unknown): string {
  if (!(e instanceof ApiError)) return t('{name} could not be started.', { name });
  switch (e.code) {
    case 'not_installed':
      return t('{name} is not installed.', { name });
    case 'port_busy':
      return t('The port of {name} is busy: something else answers there.', { name });
    case 'not_available':
      return t('{name} has no such mode.', { name });
    case 'web_unavailable':
      return t('The web variants are not served: the port of the listener is taken.');
    default:
      return t('{name} could not be started.', { name });
  }
}

/** What the page says when testing-desktop was not asked for a run. */
function runRefusal(e: unknown): string {
  if (!(e instanceof ApiError)) return t('The hub did not answer.');
  switch (e.code) {
    case 'not_installed':
    case 'not_available':
      return t('Testing is not installed: install it to start a run from here.');
    case 'unknown_repo':
    case 'unknown_file':
    case 'no_export':
      return t('The export no longer has this: the monitor is read again.');
    default:
      return t('Testing could not be started.');
  }
}

export class App {
  phase = $state<Phase>('starting');
  version = $state('');
  /** The commit the hub was built from, as it said hello; `null` for a release or a hub that does not tell. */
  build = $state<string | null>(null);
  apps = $state<Apps['apps']>([]);
  /** What went wrong, in words, when `phase` is `error`. */
  problem = $state<string | null>(null);
  filter = $state('');
  /** The apps with a start on its way, by the time it began. */
  starting = $state<Record<string, number>>({});
  /** The code of the last refused start of an app, until a look finds it better. */
  failed = $state<Record<string, string>>({});
  toast = $state<ToastMessage | null>(null);
  /** The testing export the hub reads, as it showed last. */
  monitor = $state<MonitorReading>(NOT_CONFIGURED);
  /** What the CI watcher of the hub is at, as it showed last. */
  ci = $state<CiView>(CI_NONE);
  /** The choice about updates without a click and the last round, as the hub showed it last; null: nothing to show. */
  auto = $state<AutoUpdateView | null>(null);
  /** The boxes are on their way to the hub. */
  savingAuto = $state(false);
  /** The repository of the monitor whose red cases are shown (one at a time), and what was read for it. */
  openCases = $state<string | null>(null);
  cases = $state<CasesView>({ state: 'loading' });
  /** The build GitHub named at the last check, by app id; empty until a person pressed the button. */
  available = $state<Record<string, string | null>>({});
  /** A check for updates is under way. */
  checking = $state(false);
  /** What the hub can update of each app, and its last update, by app id. */
  updates = $state<Record<string, UpdateInfo>>({});
  /** What the hub can do about an update of itself, and its last one; `null`: it says nothing (web hub, older hub). */
  hubSelf = $state<SelfUpdateInfo | null>(null);
  /** The tab in front. */
  tab = $state<Tab>('apps');
  /** The app whose update output the Updates tab opens (set by the tile menu, read once by the tab). */
  updateFocus = $state<string | null>(null);

  /** Jump to the output of the last update of an app. */
  showUpdate(id: string): void {
    this.updateFocus = id;
    this.tab = 'apps';
  }

  #asked = new Map<string, number>();
  #watchingUpdates = false;
  /** The apps whose updates the running watch reports on when it ends. */
  #round = new Set<string>();
  #cancelToast: (() => void) | null = null;
  /** The waits of watch loops that stand in a hidden tab (`tabShown` wakes them). */
  #hiddenWaits = new Set<() => void>();
  /** The options of the CI watcher are being saved. */
  savingCi = $state(false);

  /**
   * The pause before the next look of a watch loop (an update, a stop, a start): a look each second while the tab is
   * shown, because the person watches the tile and the hub names no end of these by an event. A hidden tab asks
   * nothing: it waits (a long sleep, cut short by `tabShown`) and then looks once, so the tile is right the moment
   * the person is back. A loop ends by its own limit (`START_LIMIT_MS`) or the end of its job, hidden or not.
   */
  async #beat(): Promise<void> {
    await this.clock.sleep(WATCH_BEAT_MS);
    while (this.clock.visible && !this.clock.visible() && this.phase === 'ready') {
      await new Promise<void>((resolve) => {
        const wake = (): void => {
          this.#hiddenWaits.delete(wake);
          resolve();
        };
        this.#hiddenWaits.add(wake);
        void this.clock.sleep(HIDDEN_BEAT_MS).then(wake);
      });
    }
  }

  /** The tab is shown again (`visibilitychange`): every watch loop that waited looks at once. */
  tabShown(): void {
    for (const wake of [...this.#hiddenWaits]) wake();
  }

  constructor(
    private readonly hub: HubApi,
    private readonly session: TokenStore,
    private readonly clock: Clock = realClock,
    /** What only the web hub can do: keep the word of the viewer that an app is not on this machine. */
    readonly presence: Presence | null = null,
    /** What only the page of the real hub can do: ask GitHub whether an app has a newer build. */
    private readonly checker: UpdateChecker | null = null,
  ) {
    // The session that was refused is gone: the page asks for a new link instead of showing stale data.
    hub.onUnauthorized = () => this.forgetSession();
  }

  private forgetSession(): void {
    safely(() => this.session.removeItem(TOKEN_KEY), undefined);
    this.hub.setToken(null);
    this.phase = 'unpaired';
  }

  /** The web hub has no session to end. */
  get canSignOut(): boolean {
    return this.presence === null && this.phase !== 'starting' && this.phase !== 'unpaired';
  }

  /**
   * Sign this tab's session out: the hub is asked to end it, and the page goes to the pairing state whatever the hub
   * answers, also when it does not answer at all.
   */
  async signOut(): Promise<void> {
    await signOut(
      () => this.hub.logout(),
      () => this.forgetSession(),
    );
  }

  /** Trade the code of the link for a session (or take the one of this tab), then read what the hub shows. */
  async start(code: string | null): Promise<void> {
    this.phase = 'starting';
    this.problem = null;
    try {
      if (code) {
        const token = await this.hub.exchange(code);
        this.hub.setToken(token);
        safely(() => this.session.setItem(TOKEN_KEY, token), undefined);
      } else {
        const kept = safely(() => this.session.getItem(TOKEN_KEY), null);
        if (!kept) {
          this.phase = 'unpaired';
          return;
        }
        this.hub.setToken(kept);
      }
      const hello: Hello = await this.hub.hello();
      this.version = hello.version;
      this.build = hello.build ?? null;
      this.apps = (await this.hub.apps()).apps;
      await this.#readMonitor();
      await this.#readUpdates();
      await this.#readAuto();
      this.phase = 'ready';
      // Updates that run since before this page was opened are followed too.
      if (Object.values(this.updates).some((u) => active(u.job))) void this.watchUpdates();
      if (this.updatingHub) void this.watchHub();
    } catch (e) {
      // A refused session already moved the phase to `unpaired`; a refused code is the same thing for the person.
      if (e instanceof ApiError && (e.status === 401 || e.status === 400)) {
        this.hub.setToken(null);
        this.phase = 'unpaired';
        return;
      }
      this.problem = e instanceof ApiError ? kitText(e.message) : e instanceof Error ? e.message : String(e);
      this.phase = 'error';
    }
  }

  /**
   * Read the list again (the page got the focus back, a start is on its way). A failure keeps what is shown.
   * The watch of a start or stop reads the list every second and leaves the monitor (files of a folder) alone.
   */
  async reload(withMonitor = true): Promise<void> {
    if (this.phase !== 'ready') return;
    try {
      this.apps = (await this.hub.apps()).apps;
      // A look that finds the app well again takes the mark of a refused start away.
      const failed = { ...this.failed };
      for (const a of this.apps) if (a.run === 'running') delete failed[a.id];
      this.failed = failed;
    } catch {
      // The hub may be busy for a moment: the next look tries again.
    }
    if (withMonitor) {
      await this.#readMonitor();
      await this.#readUpdates();
      await this.#readAuto();
    }
  }

  /** The choice about updates without a click; a failure keeps what is shown. The web hub has none. */
  async #readAuto(): Promise<void> {
    if (!this.canUpdate) return;
    try {
      this.auto = await this.hub.autoUpdate();
    } catch {
      // A refused session already moved the phase; anything else keeps what is shown.
    }
  }

  /** Send the boxes as the person left them: only what differs from what the hub holds, one thing at a time. */
  async saveAuto(all: boolean, apps: Record<string, boolean>): Promise<void> {
    if (!this.auto || this.savingAuto) return;
    this.savingAuto = true;
    try {
      for (const choice of changesOf(this.auto, all, apps)) await this.hub.chooseAuto(choice);
      await this.#readAuto();
      this.say('ok', t('The choice about automatic updates is saved.'));
    } catch {
      // Some of it may be written: the boxes show what the hub holds now.
      await this.#readAuto();
      this.say('error', t('The choice about automatic updates could not be saved.'));
    } finally {
      this.savingAuto = false;
    }
  }

  /** The note of the first start was read: it is not shown again, on any page of this hub. */
  async autoHintSeen(): Promise<void> {
    if (!this.auto) return;
    // Gone at once; a hub that could not write it shows it again at the next look.
    this.auto = { ...this.auto, hint_shown: true };
    try {
      await this.hub.chooseAuto({ hint_shown: true });
    } catch {
      await this.#readAuto();
    }
  }

  /** What the rounds installed was read. */
  async autoSeen(): Promise<void> {
    if (!this.auto) return;
    this.auto = { ...this.auto, updated: {} };
    try {
      await this.hub.chooseAuto({ seen: true });
    } catch {
      await this.#readAuto();
    }
  }

  /** What can be updated, read from the hub; a failure keeps what is shown. The web hub has nothing to read. */
  async #readUpdates(): Promise<void> {
    if (!this.canUpdate) return;
    try {
      const list = await this.hub.updates();
      this.checker?.useOrigin(list.releases);
      this.updates = Object.fromEntries(list.apps.map((u) => [u.id, u]));
      this.hubSelf = list.hub ?? null;
    } catch {
      // A refused session already moved the phase; anything else keeps what is shown.
    }
  }

  /** Only the real hub runs updates (the web hub shows the lines to type instead). */
  get canUpdate(): boolean {
    return this.presence === null;
  }

  /** Something of some app can be updated here. */
  get anyUpdatable(): boolean {
    return Object.values(this.updates).some(updatable);
  }

  /** An update is queued or running. */
  get updating(): boolean {
    return Object.values(this.updates).some((u) => active(u.job));
  }

  /** Update one app: its program from the release, its web variant from the clone, as the hub decides. */
  async update(app: HubApp): Promise<void> {
    if (!this.canUpdate || this.phase !== 'ready') return;
    try {
      const result = await this.hub.update(app.id);
      this.say(
        'ok',
        result === 'already'
          ? t('{name} is being updated already.', { name: app.name })
          : t('Updating {name}…', { name: app.name }),
      );
      // In the round from the start: a job that is over before the next read is still reported.
      this.#round.add(app.id);
      await this.#readUpdates();
      void this.watchUpdates();
    } catch (e) {
      // After the hand-over of its own install the hub takes no update: that, not the plan of the app, is why.
      const replaced = handedOver(this.hubSelf?.job);
      const why =
        e instanceof ApiError && e.code === 'not_updatable'
          ? replaced
            ? t('Cannot be updated here: {why}', { why: reasonText('hub_updating') })
            : whyNot(this.updates[app.id])
          : t('The hub did not answer.');
      this.say('error', `${app.name}: ${why}`);
    }
  }

  /** Update every app that has something to update here, one after the other. */
  async updateAll(): Promise<void> {
    if (!this.canUpdate || this.phase !== 'ready') return;
    try {
      const queued = await this.hub.updateAll();
      if (queued === 0) {
        this.say('ok', this.updating ? t('The updates are on their way.') : t('Nothing can be updated here.'));
        return;
      }
      this.say('ok', queued === 1 ? t('Updating 1 app…') : t('Updating {n} apps…', { n: queued }));
      // The hub queued what it can update here: the same apps the page was told can be updated.
      for (const u of Object.values(this.updates)) if (updatable(u)) this.#round.add(u.id);
      await this.#readUpdates();
      void this.watchUpdates();
    } catch {
      this.say('error', t('The hub did not answer.'));
    }
  }

  /** What the hub said GitHub names for itself; `null`: not asked in this page. */
  hubCheck = $state<HubReleases | null>(null);
  /** The question is on its way. */
  hubChecking = $state(false);
  /** Why the last question had no answer (a sentence); `null`: it had one, or none was asked. */
  hubCheckProblem = $state<string | null>(null);

  /** Ask the hub which releases of itself GitHub names (a person pressed the button). */
  async checkHub(): Promise<void> {
    if (!this.canUpdate || this.phase !== 'ready' || this.hubChecking) return;
    this.hubChecking = true;
    this.hubCheckProblem = null;
    try {
      this.hubCheck = await this.hub.checkSelf();
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      this.hubCheckProblem =
        code === 'no_gh' || code === 'no_work_folder'
          ? reasonText(code)
          : code === 'no_answer'
            ? t('GitHub did not answer. Try again later.')
            : code === 'not_available'
              ? t('This hub does not ask GitHub.')
              : t('The hub did not answer.');
    } finally {
      this.hubChecking = false;
    }
  }

  /** An update of the hub itself is queued or running. */
  get updatingHub(): boolean {
    return active(this.hubSelf?.job);
  }

  /**
   * Update the hub itself from its rolling build. Its install stops this hub and starts the new one: the page says so
   * before (Options) and after, and pairs again when the new hub refuses the old session.
   */
  async updateHub(): Promise<void> {
    // A hub that handed its install over is on its way out: nothing more is asked of it.
    if (!this.canUpdate || this.phase !== 'ready' || this.updatingHub || handedOver(this.hubSelf?.job)) return;
    try {
      const result = await this.hub.updateSelf();
      this.say('ok', result === 'already' ? t('The hub is being updated already.') : t('Updating the hub…'));
      await this.#readUpdates();
      void this.watchHub();
    } catch (e) {
      const code = e instanceof ApiError && e.code === 'not_updatable' ? this.hubSelf?.native : null;
      this.say(
        'error',
        code && code !== 'ready'
          ? t('The hub cannot update itself here: {why}', { why: reasonText(code) })
          : t('The hub did not answer.'),
      );
    }
  }

  /** Read the update of the hub itself every second until it ended or was handed over, then say what came of it. */
  async watchHub(): Promise<void> {
    while (this.phase === 'ready' && this.updatingHub && !handedOver(this.hubSelf?.job)) {
      await this.#beat();
      await this.#readUpdates();
    }
    const job = this.hubSelf?.job;
    if (this.phase !== 'ready' || !job) return;
    if (handedOver(job)) {
      this.say('ok', t('The new build of the hub installs itself: this hub stops. Open the hub again and pair this page.'));
    } else if (job.state === 'failed' || job.state === 'skipped') {
      this.say('error', t('The hub was not updated: {what}', { what: jobLabel(job).text }));
    }
  }

  /** Read the updates every second while one is queued or running; then the list, and a message of the round. */
  async watchUpdates(): Promise<void> {
    if (this.#watchingUpdates) return;
    this.#watchingUpdates = true;
    const round = this.#round;
    for (const u of Object.values(this.updates)) if (active(u.job)) round.add(u.id);
    try {
      while (this.phase === 'ready') {
        await this.#beat();
        await this.#readUpdates();
        const now = Object.values(this.updates).filter((u) => active(u.job));
        for (const u of now) round.add(u.id);
        if (now.length === 0) break;
      }
    } finally {
      this.#watchingUpdates = false;
      this.#round = new Set();
    }
    if (this.phase !== 'ready' || round.size === 0) return;
    await this.reload(false);
    const jobs = [...round].flatMap((id) => {
      const job: UpdateJob | null | undefined = this.updates[id]?.job;
      const name = this.apps.find((a) => a.id === id)?.name ?? id;
      return job ? [{ name, job }] : [];
    });
    if (jobs.length > 0) this.say(jobs.some((j) => j.job.state === 'failed') ? 'error' : 'ok', roundText(jobs));
  }

  /** The monitor is a side show: a hub that does not answer for it leaves what is shown. */
  async #readMonitor(): Promise<void> {
    try {
      this.monitor = await this.hub.monitor();
    } catch {
      // A refused session already moved the phase (`onUnauthorized`); anything else keeps the rows.
    }
    try {
      this.ci = await this.hub.ci();
    } catch {
      // The same: what the watcher showed last stays.
    }
  }

  /** Show the red cases of a repository of the monitor, read now; the same one again hides them. */
  async toggleCases(key: string): Promise<void> {
    if (this.openCases === key) {
      this.openCases = null;
      return;
    }
    this.openCases = key;
    this.cases = { state: 'loading' };
    let read: CasesView;
    try {
      read = await this.hub.monitorCases(key);
    } catch {
      read = { state: 'failed' };
    }
    // Another row may have been opened while this one was read.
    if (this.openCases === key) this.cases = read;
  }

  /** testing-desktop can be asked for a run: the real hub found its program (`open --run`, `launch.rs`). */
  get canRun(): boolean {
    return this.presence === null && this.apps.some((a) => a.id === TESTING_ID && a.native);
  }

  /**
   * Ask testing-desktop for a run of a repository of the monitor, or of the spec file of one of its red cases. Its page
   * opens and asks; only a click there starts the run. A key or file the export no longer has reads the monitor again.
   */
  async runTests(name: string, key: string, file?: string): Promise<void> {
    if (!this.canRun || this.phase !== 'ready') return;
    try {
      const result = await this.hub.runTests(key, file);
      this.say(
        'ok',
        result === 'starting'
          ? t('Testing is already starting.')
          : file === undefined
            ? t('Testing opens and asks before {name} runs.', { name })
            : t('Testing opens and asks before {file} of {name} runs.', { file, name }),
      );
    } catch (e) {
      this.say('error', runRefusal(e));
      if (e instanceof ApiError && ['unknown_repo', 'unknown_file', 'no_export'].includes(e.code)) {
        await this.#readMonitor();
        // The red cases that are shown are of the export as it was: read them again too.
        const open = this.openCases;
        if (open !== null) {
          let read: CasesView;
          try {
            read = await this.hub.monitorCases(open);
          } catch {
            read = { state: 'failed' };
          }
          if (this.openCases === open) this.cases = read;
        }
      }
    }
  }

  /** The web hub has no machine to look at again. */
  get canRescan(): boolean {
    return this.presence === null;
  }

  /** Only the page of the real hub may reach GitHub (the web hub has no such source in its policy). */
  get canCheckUpdates(): boolean {
    return this.checker !== null && this.presence === null;
  }

  /** Whether the badge "Update available" belongs on this app: judged against the build it runs now, so an app that was updated since the check loses it. */
  hasUpdate(id: string): boolean {
    const app = this.apps.find((a) => a.id === id);
    return app !== undefined && askable(app) && differs(app.build, this.available[id] ?? null);
  }

  /**
   * The hub itself as the checker sees it: a build of a tag release (its channel says `tag`) by its version, any other
   * by the build it said hello with.
   */
  get hubApp(): HubApp {
    const tagged = this.hubSelf?.channel === 'tag';
    return selfApp(tagged ? null : this.build, tagged ? (this.hubSelf?.version ?? this.version) : null);
  }

  /**
   * What GitHub names for the hub itself when it is newer than the one that runs (the check found it; never a guess):
   * the commit of a rolling build, or the tag of a higher tag release. Else `null`: not checked, current, or a local
   * build.
   */
  get hubUpdate(): string | null {
    const found = this.available[SELF_ID] ?? null;
    const hub = this.hubApp;
    return askable(hub) && stateOfApp(hub, found) === 'available' ? found : null;
  }

  /** Ask GitHub about the apps, and the hub itself, that may be asked about (a person pressed the button), and say what came of it. */
  async checkUpdates(): Promise<void> {
    if (!this.checker || !this.canCheckUpdates || this.checking || this.phase !== 'ready') return;
    this.checking = true;
    try {
      const candidates = [...this.apps.filter((a) => a.id !== SELF_ID), this.hubApp];
      const askedAbout = candidates.filter(askable);
      if (askedAbout.length === 0) {
        this.say('ok', t('No app can be checked: only running apps of public repositories report their build.'));
        return;
      }
      const round = await this.checker.check(candidates);
      this.available = { ...this.available, ...round.available };
      // The count is of tiles (they carry the badge); the hub itself is named apart, its hint is under Options.
      const newer = askedAbout.filter((a) => a.id !== SELF_ID && round.states[a.id] === 'available').length;
      const hubNewer = round.states[SELF_ID] === 'available';
      const unknown = askedAbout.filter((a) => round.states[a.id] === 'unknown').length;
      const tiles = newer === 1 ? t('1 update is available.') : t('{n} updates are available.', { n: newer });
      const hub = t('The hub itself has a newer build (see About).');
      if (round.failed) this.say('error', t('GitHub did not answer. Try again later.'));
      else if (newer > 0 || hubNewer) this.say('ok', [newer > 0 ? tiles : '', hubNewer ? hub : ''].filter(Boolean).join(' '));
      else if (unknown > 0) {
        const apps = unknown === 1 ? t('1 app') : t('{n} apps', { n: unknown });
        this.say('ok', t('GitHub names no build for {apps}; the others are up to date.', { apps }));
      } else this.say('ok', t('Everything that could be checked is up to date.'));
    } finally {
      this.checking = false;
    }
  }

  /** Only the web hub has a folder of clones to look at, and only in a browser with a folder dialog. */
  get canChooseFolder(): boolean {
    return this.presence?.canChooseFolder === true;
  }

  /** The person picks the folder of the `*-web` clones; the marks follow what is there, and the list is read again. */
  async chooseFolder(): Promise<void> {
    if (!this.presence || !this.canChooseFolder || this.phase !== 'ready') return;
    const outcome = await this.presence.chooseFolder();
    if (outcome.kind === 'cancelled') return;
    if (outcome.kind !== 'scanned') {
      this.say('error', outcome.kind === 'failed' ? outcome.message : t('This browser cannot choose a folder.'));
      return;
    }
    try {
      this.apps = (await this.hub.apps()).apps;
    } catch {
      // The marks are kept; the list shows them at the next read.
    }
    const found = outcome.present === 1 ? t('1 web app found') : t('{n} web apps found', { n: outcome.present });
    this.say(
      'ok',
      outcome.missing === 0 ? `${found}.` : t('{found}, {n} not in the folder.', { found, n: outcome.missing }),
    );
  }

  /** Say an app is (not) on this machine; the list is read again. */
  async mark(app: HubApp, missing: boolean): Promise<void> {
    if (!this.presence) return;
    try {
      await this.presence.mark(app.id, missing);
      this.apps = (await this.hub.apps()).apps;
      this.say('ok', missing
          ? t('{name} is marked as not present.', { name: app.name })
          : t('{name} is marked as present.', { name: app.name }));
    } catch {
      this.say('error', t('The mark could not be kept.'));
    }
  }

  /** Ask the hub to look at the machine again, then read the list. */
  async rescan(): Promise<void> {
    if (this.phase !== 'ready' || !this.canRescan) return;
    try {
      await this.hub.rescan();
      this.apps = (await this.hub.apps()).apps;
      this.say('ok', t('Looked at the machine again.'));
    } catch {
      this.say('error', t('The hub did not answer.'));
    }
  }

  say(kind: ToastMessage['kind'], text: string): void {
    this.#cancelToast?.();
    this.toast = { kind, text };
    this.#cancelToast = this.clock.later(TOAST_MS, () => (this.toast = null));
  }

  dismissToast(): void {
    this.#cancelToast?.();
    this.toast = null;
  }

  /** Whether a click on this app would be one too many: its start is on its way, or the same click came a moment ago. */
  busy(id: string, ask?: LaunchAsk): boolean {
    if (this.starting[id] !== undefined) return true;
    const before = this.#asked.get(`${id}:${ask ?? ''}`);
    return before !== undefined && this.clock.now() - before < SAME_CLICK_MS;
  }

  /** Open an app: its default mode, or the one that is asked for. One click is one request. */
  async launch(app: HubApp, ask?: LaunchAsk): Promise<void> {
    if (this.busy(app.id, ask)) return;
    this.#asked.set(`${app.id}:${ask ?? ''}`, this.clock.now());
    const failed = { ...this.failed };
    delete failed[app.id];
    this.failed = failed;
    try {
      const result = await this.hub.launch(app.id, ask);
      switch (result) {
        case 'started':
          this.say('ok', t('Starting {name}…', { name: app.name }));
          void this.watch(app.id);
          break;
        case 'starting':
          this.say('ok', t('{name} is already starting.', { name: app.name }));
          break;
        case 'opened':
          this.say('ok', t('Opened {name}.', { name: app.name }));
          break;
        case 'setup_required':
          // An app that is not set up opens its page, where its first start is; a hub that answers this is older.
          this.say('error', t('{name} is not set up yet.', { name: app.name }));
          break;
      }
    } catch (e) {
      this.failed = { ...this.failed, [app.id]: e instanceof ApiError ? e.code : 'start_failed' };
      this.say('error', refusal(app.name, e));
    }
  }

  /** Ask an app that runs to stop; the list is read until it shows it stopped (a message says the app was asked). */
  async stop(app: HubApp): Promise<void> {
    try {
      const result = await this.hub.stop(app.id);
      if (result === 'not_running') this.say('ok', t('{name} is not running.', { name: app.name }));
      else if (result === 'starting') this.say('ok', t('{name} is busy: a start or stop is on its way.', { name: app.name }));
      else {
        this.say('ok', t('Stopping {name}…', { name: app.name }));
        void this.watchStop(app.id);
      }
    } catch (e) {
      this.say('error', e instanceof ApiError && e.code === 'not_available'
          ? t('{name} cannot be stopped from here.', { name: app.name })
          : t('{name} could not be asked to stop.', { name: app.name }),
      );
    }
  }

  /** Read the list until the app no longer runs, or the time is up. */
  async watchStop(id: string): Promise<void> {
    const began = this.clock.now();
    while (this.clock.now() - began < START_LIMIT_MS) {
      await this.#beat();
      await this.reload(false);
      if (this.apps.find((a) => a.id === id)?.run !== 'running') break;
    }
  }

  /** Switch the start with the login of an app; the tile shows what the machine says afterwards. */
  async setAutostart(app: HubApp, on: boolean): Promise<void> {
    try {
      await this.hub.setAutostart(app.id, on);
      await this.reload();
      this.say(
        'ok',
        on
          ? t('{name} starts with your login.', { name: app.name })
          : t('{name} does not start with your login.', { name: app.name }),
      );
    } catch {
      await this.reload(false);
      this.say('error', t('The start with the login could not be switched.'));
    }
  }

  /** Switch the CI watcher and set its interval; it counts from its next round, without a new start of the hub. */
  async saveCi(on: boolean, intervalMin: number): Promise<void> {
    this.savingCi = true;
    try {
      await this.hub.saveCi(on, intervalMin);
      await this.reload();
      this.say(
        'ok',
        on ? t('The CI watcher runs every {n} min.', { n: intervalMin }) : t('The CI watcher is switched off.'),
      );
    } catch {
      this.say('error', t('The options of the CI watcher could not be saved.'));
    } finally {
      this.savingCi = false;
    }
  }

  /** Keep a mode as the one a click opens. */
  async makeDefault(app: HubApp, mode: Mode): Promise<void> {
    try {
      await this.hub.setMode(app.id, mode);
      await this.reload();
      this.say(
        'ok',
        mode === 'web'
          ? t('{name} now opens as a web app.', { name: app.name })
          : t('{name} now opens natively.', { name: app.name }),
      );
    } catch {
      this.say('error', t('The choice could not be kept.'));
    }
  }

  /** The tile says "starting" until the app shows up as running, or the time is up. */
  async watch(id: string): Promise<void> {
    const began = this.clock.now();
    this.starting = { ...this.starting, [id]: began };
    while (this.starting[id] === began) {
      await this.#beat();
      await this.reload(false);
      const app = this.apps.find((a) => a.id === id);
      const waited = this.clock.now() - began;
      if (app?.run === 'running' || (app?.run == null && waited >= BLIND_START_MS) || waited >= START_LIMIT_MS) break;
    }
    if (this.starting[id] === began) {
      const next = { ...this.starting };
      delete next[id];
      this.starting = next;
    }
  }
}

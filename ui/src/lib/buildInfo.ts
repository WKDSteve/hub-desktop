// What a build of the page knows about itself before it runs: the commit it was made from and the release it belongs to
// (told by the workflow through the environment) and the kit it is built with (package.json and pnpm-lock.yaml).
// vite.config.ts puts it into the page as `__BUILD__`; nothing here reads a file or the clock, so every part is tested.
// A value that is not what it should be is `null`: the page then says "unknown" instead of showing a guess.

export interface BuildInfo {
  /** The commit the page was built from; null for a build on a developer's machine. */
  commit: string | null;
  /** When it was built (ISO 8601). */
  date: string | null;
  /** The channel of a rolling build (`latest`). */
  channel: string | null;
  /** The tag of a version release (`v1.2.3`). */
  tag: string | null;
  /** The number of the run that built it. */
  buildNumber: string | null;
  kit: { version: string | null; commit: string | null };
}

const COMMIT = /^[0-9a-f]{40}$/;
const TAG = /^v\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;
const CHANNEL = /^[a-z]{1,16}$/;
const NUMBER = /^\d{1,12}$/;
const DATE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z$/;

const only = (value: string | undefined, shape: RegExp): string | null => {
  const clean = value?.trim() ?? '';
  return shape.test(clean) ? clean : null;
};

/** The tag of appkit-ui in package.json and the commit pnpm-lock.yaml resolved it to. */
export function kitPin(packageJson: string, pnpmLock: string): BuildInfo['kit'] {
  const tag = /"appkit-ui":\s*"github:WKDSteve\/appkit#(v[\w.-]+)&path:ui-kit"/.exec(packageJson);
  const sha = /appkit-ui@https:\/\/codeload\.github\.com\/WKDSteve\/appkit\/tar\.gz\/([0-9a-f]{40})/.exec(pnpmLock);
  return { version: only(tag?.[1], TAG), commit: sha?.[1] ?? null };
}

/**
 * The build as the page carries it. `env`: `APP_COMMIT`, `APP_DATE`, `APP_CHANNEL`, `APP_TAG` (a name that is no version
 * tag, such as a branch, is none), `APP_BUILD_NUMBER`, set by the workflow that builds; none on a developer's machine.
 */
export function buildInfo(
  env: Readonly<Record<string, string | undefined>>,
  files: { packageJson: string; pnpmLock: string },
): BuildInfo {
  return {
    commit: only(env['APP_COMMIT'], COMMIT),
    date: only(env['APP_DATE'], DATE),
    channel: only(env['APP_CHANNEL'], CHANNEL),
    tag: only(env['APP_TAG'], TAG),
    buildNumber: only(env['APP_BUILD_NUMBER'], NUMBER),
    kit: kitPin(files.packageJson, files.pnpmLock),
  };
}

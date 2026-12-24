// What the page says about updates without a click: plain functions, no DOM. The hub holds the choice, decides and
// installs (`auto_update.rs`); the page shows the boxes and words what a round came to.

import { msg, t } from './i18n.svelte';
import { reasonText } from './updating';

/** One line of a round of the hub: what it did about one part of one app. */
export interface AutoLine {
  id: string;
  part: 'native' | 'web';
  what: 'installed' | 'updated' | 'up_to_date' | 'waits' | 'hint' | 'failed' | 'later';
  code: string | null;
  version: string | null;
}

/** What the hub says about updates without a click (`GET /api/hub/auto-update`). */
export interface AutoUpdateView {
  /** The box of the hub: every app. */
  all: boolean;
  /** The box of one app, by its id. */
  apps: Record<string, boolean>;
  /** The note of the first start was shown. */
  hint_shown: boolean;
  /** The choice cannot be used (its file is broken, or there is no folder for it): a sentence; everything is off. */
  off: string | null;
  /** Why the hub installs no program on this machine (`workstation`, `role_unclear`, ...); null: it does. */
  no_programs: string | null;
  /** What the last round came to. */
  lines: AutoLine[];
}

/** Whether `id` is updated without a click. A choice that cannot be used is off, whatever it says. */
export function isOn(view: AutoUpdateView | null | undefined, id: string): boolean {
  if (!view || view.off !== null) return false;
  return view.all || view.apps[id] === true;
}

/** How the box of one app stands: ticked by itself, ticked through the box of the hub, or not. */
export type BoxState = 'on' | 'on_by_all' | 'off';

export function boxState(view: AutoUpdateView | null | undefined, id: string): BoxState {
  if (!view || view.off !== null) return 'off';
  if (view.apps[id] === true) return 'on';
  return view.all ? 'on_by_all' : 'off';
}

/** Whether the boxes can be changed: not while the choice cannot be read (the hub never writes over that file). */
export function changeable(view: AutoUpdateView | null | undefined): boolean {
  return !!view && view.off === null;
}

/** The label of the box of an app, and of the one of the hub. */
export function boxLabel(all: boolean): string {
  return all ? t('Update all apps automatically') : t('Update automatically');
}

/** The sentence under a box: when the hub installs, and what it never does. */
export function boxNote(view: AutoUpdateView | null | undefined): string {
  if (!view) return '';
  if (view.off !== null) {
    return t('Automatic updates are off: {why} Nothing is changed until the file is repaired.', { why: view.off });
  }
  if (view.no_programs !== null) {
    return t(
      'On this machine the hub installs no program ({why}). Only the clone of a web variant is pulled, about every six hours.',
      { why: reasonText(view.no_programs) },
    );
  }
  return t(
    'About every six hours the hub looks for a newer build. It installs one only while the app is closed and the hub has been left alone for five minutes, with the same checks as the button, and never a build whose attestation could not be checked.',
  );
}

/** Whether the note of the first start is due: once, and only where the choice can be made. */
export function hintDue(view: AutoUpdateView | null | undefined): boolean {
  return !!view && view.off === null && !view.hint_shown;
}

export function hintText(): string {
  return t('Updates are installed only when you click. The hub can do it by itself: see Options.');
}

/** Why a round waits or did nothing by itself, in words. */
const CODES: Record<string, string> = {
  app_open: msg('waits until the app is closed'),
  hub_in_use: msg('waits until the hub has been left alone for five minutes'),
  not_told: msg('the app does not say whether it runs: update it with the button'),
  needs_person: msg('its setup has a window of its own: update it with the button'),
  failed_before: msg('this build failed before and is not tried again: update it with the button, or wait for a newer one'),
  not_known: msg('it cannot be told whether the build is newer: update it with the button'),
  hub_by_hand: msg('the hub updates itself only on a click'),
  changed: msg('the app or its release changed while the build was downloaded'),
};

function codeText(code: string | null): string {
  if (code === null) return '';
  const known = CODES[code];
  return known ? t(known) : reasonText(code);
}

export type LineKind = 'ok' | 'waits' | 'hint' | 'failed';

/** One line of a round as the tile shows it; null for a line that says nothing new (`up_to_date`). */
export function lineText(line: AutoLine): { kind: LineKind; text: string } | null {
  switch (line.what) {
    case 'up_to_date':
      return null;
    case 'installed':
      return { kind: 'ok', text: t('Updated automatically to {version}', { version: line.version ?? '?' }) };
    case 'updated':
      return { kind: 'ok', text: t('The web variant was updated automatically: reload its page') };
    case 'waits':
      return { kind: 'waits', text: t('Automatic update: {why}', { why: codeText(line.code) }) };
    case 'hint':
      return { kind: 'hint', text: t('Not updated automatically: {why}', { why: codeText(line.code) }) };
    case 'later':
      return {
        kind: 'waits',
        text: t('Automatic update not done ({why}); the hub tries again', { why: codeText(line.code) }),
      };
    case 'failed':
      return {
        kind: 'failed',
        text: t('Automatic update to {version} failed: {why}. The installed version stays; it is not tried again.', {
          version: line.version ?? '?',
          why: codeText(line.code),
        }),
      };
    default:
      return null;
  }
}

/** The lines of a round for one app, in words. */
export function linesOf(view: AutoUpdateView | null | undefined, id: string): { kind: LineKind; text: string }[] {
  if (!view) return [];
  return view.lines
    .filter((line) => line.id === id)
    .map(lineText)
    .filter((line): line is { kind: LineKind; text: string } => line !== null);
}

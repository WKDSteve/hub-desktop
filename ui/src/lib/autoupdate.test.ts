import { describe, expect, it } from 'vitest';
import {
  type AutoLine,
  type AutoUpdateView,
  autoViewOf,
  boxLabel,
  boxNote,
  boxState,
  changeable,
  changesOf,
  hintDue,
  installedOf,
  isOn,
  roundNote,
  linesOf,
  lineText,
} from './autoupdate';

const view = (over: Partial<AutoUpdateView> = {}): AutoUpdateView => ({
  all: false,
  apps: {},
  hint_shown: false,
  off: null,
  no_programs: null,
  lines: [],
  round: 'waiting',
  updated: {},
  ...over,
});

const line = (over: Partial<AutoLine>): AutoLine => ({
  id: 'tasks',
  part: 'native',
  what: 'up_to_date',
  code: null,
  version: null,
  ...over,
});

describe('the boxes for updates without a click', () => {
  it('are off until one is ticked', () => {
    expect(isOn(view(), 'tasks')).toBe(false);
    expect(boxState(view(), 'tasks')).toBe('off');
    expect(isOn(null, 'tasks')).toBe(false);
    expect(isOn(undefined, 'tasks')).toBe(false);
  });

  it('are on for one app, or for all through the box of the hub', () => {
    const one = view({ apps: { tasks: true } });
    expect(isOn(one, 'tasks')).toBe(true);
    expect(isOn(one, 'rules')).toBe(false);
    expect(boxState(one, 'tasks')).toBe('on');

    const all = view({ all: true });
    expect(isOn(all, 'rules')).toBe(true);
    expect(boxState(all, 'rules')).toBe('on_by_all');
    expect(boxState(view({ all: true, apps: { rules: true } }), 'rules')).toBe('on');
    // an app that was switched off by itself is still on through the box of the hub: the hub decides the same
    expect(isOn(view({ all: true, apps: { rules: false } }), 'rules')).toBe(true);
  });

  it('are off and cannot be changed while the choice cannot be read, whatever it says', () => {
    const broken = view({ all: true, apps: { tasks: true }, off: 'The file is not valid.' });
    expect(isOn(broken, 'tasks')).toBe(false);
    expect(boxState(broken, 'tasks')).toBe('off');
    expect(changeable(broken)).toBe(false);
    expect(changeable(view())).toBe(true);
    expect(changeable(null)).toBe(false);
    expect(boxNote(broken)).toContain('The file is not valid.');
    expect(boxNote(broken)).toContain('off');
  });

  it('say when the hub installs, and why it installs no program on the workstation', () => {
    expect(boxNote(view())).toContain('while the app is closed');
    expect(boxNote(view())).toContain('attestation');
    const workstation = boxNote(view({ no_programs: 'workstation' }));
    expect(workstation).toContain('installs no program');
    expect(workstation).toContain('workstation');
    expect(workstation).toContain('web variant');
    expect(workstation).not.toContain('while the app is closed');
    expect(boxNote(view({ no_programs: 'role_unclear' }))).toContain('NVIM_MACHINE_ROLE');
    expect(boxLabel(true)).not.toBe(boxLabel(false));
  });

  it('are pointed out once', () => {
    expect(hintDue(view())).toBe(true);
    expect(hintDue(view({ hint_shown: true }))).toBe(false);
    expect(hintDue(view({ off: 'The file is not valid.' }))).toBe(false);
    expect(hintDue(null)).toBe(false);
  });
});

describe('the words of a round', () => {
  it('say nothing about an app that is up to date', () => {
    expect(lineText(line({}))).toBeNull();
  });

  it('name the version that was installed', () => {
    const said = lineText(line({ what: 'installed', version: 'abc1234' }));
    expect(said).toEqual({ kind: 'ok', text: 'Updated automatically to abc1234' });
  });

  it('say that an open app is waited for, never that it is closed', () => {
    const said = lineText(line({ what: 'waits', code: 'app_open' }));
    expect(said?.kind).toBe('waits');
    expect(said?.text).toContain('until the app is closed');
  });

  it('name every code of a round in words, and an unknown one as it is', () => {
    for (const code of [
      'app_open',
      'hub_in_use',
      'not_told',
      'needs_person',
      'failed_before',
      'not_known',
      'hub_by_hand',
      'changed',
      'workstation',
      'dirty',
    ]) {
      const said = lineText(line({ what: 'hint', code }));
      expect(said?.kind).toBe('hint');
      expect(said?.text, code).not.toContain('_');
    }
    expect(lineText(line({ what: 'hint', code: 'a_new_code' }))?.text).toContain('a new code');
  });

  it('tell a failed build from one that is tried again', () => {
    const failed = lineText(line({ what: 'failed', code: 'install_failed', version: 'abc1234' }));
    expect(failed?.kind).toBe('failed');
    expect(failed?.text).toContain('abc1234');
    expect(failed?.text).toContain('not tried again');
    expect(failed?.text).toContain('installed version stays');

    // Without a click the attestation is always required: the sentence does not point at the setting of the button.
    const unchecked = lineText(line({ what: 'later', code: 'attestation_required' }));
    expect(unchecked?.text).toContain('asks again in a day');
    // It says why nothing was installed, and that a click still does it.
    expect(unchecked?.text).toContain('GitHub did not answer, or gh is not signed in');
    expect(unchecked?.text).toContain('the Update button still installs it');
    expect(unchecked?.text).not.toContain('require_attestation');

    const later = lineText(line({ what: 'later', code: 'download_failed' }));
    expect(later?.kind).toBe('waits');
    expect(later?.text).toContain('tries again');
  });

  it('are the lines of that app only', () => {
    const v = view({
      lines: [
        line({ what: 'waits', code: 'app_open' }),
        line({ id: 'rules', what: 'installed', version: 'def5678' }),
        line({ part: 'web', what: 'updated' }),
        line({ part: 'web' }),
      ],
    });
    expect(linesOf(v, 'tasks').map((l) => l.kind)).toEqual(['waits', 'ok']);
    expect(linesOf(v, 'rules')).toEqual([{ kind: 'ok', text: 'Updated automatically to def5678' }]);
    expect(linesOf(v, 'takt')).toEqual([]);
    expect(linesOf(null, 'tasks')).toEqual([]);
  });
});

describe('what the hub answers about updates without a click', () => {
  it('is taken as the page uses it, and an answer of another shape not at all', () => {
    const read = autoViewOf({
      all: true,
      apps: { tasks: true, rules: 'yes' },
      hint_shown: true,
      off: null,
      no_programs: 'workstation',
      round: 'ran',
      lines: [
        { id: 'tasks', part: 'native', what: 'waits', code: 'app_open', version: null },
        { id: 'tasks', part: 'native', what: 'made_up', code: null, version: null },
        { id: 7, part: 'native', what: 'waits' },
        'no line',
      ],
      updated: { tasks: 'abc1234', rules: 5 },
    });
    expect(read).toEqual({
      all: true,
      apps: { tasks: true },
      hint_shown: true,
      off: null,
      no_programs: 'workstation',
      round: 'ran',
      lines: [{ id: 'tasks', part: 'native', what: 'waits', code: 'app_open', version: null }],
      updated: { tasks: 'abc1234' },
    });
    // A hub that says nothing about its round has not looked; one without `updated` installed nothing.
    expect(autoViewOf({ all: false, apps: {}, hint_shown: false, lines: [] })).toMatchObject({ round: 'waiting', updated: {} });
    for (const bad of [null, 'x', {}, { all: 'yes', apps: {}, hint_shown: false, lines: [] }, { all: false, apps: {}, hint_shown: false }]) {
      expect(autoViewOf(bad)).toBeNull();
    }
  });

  it('sends only the boxes that differ from what the hub holds', () => {
    const held = view({ all: false, apps: { tasks: true } });
    expect(changesOf(held, false, { tasks: true, rules: false })).toEqual([]);
    expect(changesOf(held, true, { tasks: false, rules: true })).toEqual([
      { all: true },
      { id: 'tasks', on: false },
      { id: 'rules', on: true },
    ]);
  });

  it('names what the rounds installed, per app, until a person saw it', () => {
    const names = [
      { id: 'tasks', name: 'Tasks' },
      { id: 'rules', name: 'Rules' },
    ];
    expect(installedOf(view({ updated: { rules: 'def5678' } }), names)).toEqual(['Rules was updated automatically to def5678.']);
    expect(installedOf(view(), names)).toEqual([]);
    expect(installedOf(null, names)).toEqual([]);
  });

  it('says where the rounds stand', () => {
    expect(roundNote(view({ all: true }), false)).toContain('has not looked');
    expect(roundNote(view({ round: 'ran' }), false)).toContain('No box is ticked');
    expect(roundNote(view({ round: 'ran', all: true }), false)).toContain('nothing to do');
    expect(roundNote(view({ round: 'ran', apps: { tasks: true } }), true)).toContain('last round came to');
  });
});

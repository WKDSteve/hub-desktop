import { describe, expect, it } from 'vitest';
import { markOf } from './hubmark';
import { iconOf, logo, logoFor } from './icons';

const app = (id: string, default_mode: 'native' | 'web' = 'native', href: string | null = null) => ({ id, default_mode, href });
const named = (url: string | null) => url?.replace(/^.*\//, '');

describe('iconOf', () => {
  it('has an icon for every app of the catalog, in the way its tile opens it', () => {
    expect(named(iconOf(app('tasks')))).toBe('tasks-desktop.svg');
    expect(named(iconOf(app('rules')))).toBe('rules-desktop.svg');
    expect(named(iconOf(app('docmap')))).toBe('docmap-desktop.svg');
    expect(named(iconOf(app('ai')))).toBe('ai-desktop.svg');
    expect(named(iconOf(app('testing')))).toBe('testing-desktop.svg');
    expect(named(iconOf(app('testing', 'web')))).toBe('testing-web.svg');
    expect(named(iconOf(app('streamtap')))).toBe('streamtap.svg');
    expect(named(iconOf(app('telemetry')))).toBe('telemetry-desktop.svg');
  });

  it('shows the web variant for a link of the web hub', () => {
    expect(named(iconOf(app('tasks', 'native', '../tasks-web/tasks.html')))).toBe('tasks-web.svg');
  });

  it('falls back to the other variant: a program in the web hub has no web variant of its own', () => {
    expect(named(iconOf(app('rules', 'web')))).toBe('rules-desktop.svg');
    expect(named(iconOf(app('docmap', 'web')))).toBe('docmap-desktop.svg');
    expect(named(iconOf(app('streamtap', 'web')))).toBe('streamtap.svg');
  });

  it('has nothing for an app it does not know, and the tile falls back to its letter', () => {
    expect(iconOf(app('nothing'))).toBeNull();
  });

  it('takes the own mark from the own folder', () => {
    expect(logo).toMatch(/hub-(desktop|web)-small\.svg$/);
  });
});

describe('logoFor', () => {
  const drawn = async (url: string) => (await fetch(url)).text();

  it('is the mark of the installed apps, drawn by the page, as a blob: URL of the hub', async () => {
    const url = logoFor(['ai', 'tasks']);
    expect(url).toMatch(/^blob:/);
    expect(await drawn(url)).toBe(markOf('desktop', ['tasks', 'ai']));
  });

  it('keeps the URL for the same apps and lets the one before go when they change', async () => {
    const first = logoFor(['rules']);
    expect(logoFor(['rules'])).toBe(first);
    const next = logoFor(['rules', 'docmap']);
    expect(next).not.toBe(first);
    await expect(fetch(first)).rejects.toThrow();
    expect(await drawn(next)).toBe(markOf('desktop', ['rules', 'docmap']));
  });

  it('is the plain mark with no app, and the last drawn one goes', async () => {
    const last = logoFor(['takt']);
    expect(logoFor([])).toBe(logo);
    await expect(fetch(last)).rejects.toThrow();
  });
});

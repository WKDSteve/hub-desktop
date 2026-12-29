// The areas of the page (the buttons of its one header row) and the keys that move between them.

import { msg } from './i18n.svelte';

export type Tab = 'apps' | 'testing';

/** The pages of the options (the float of Options.svelte). They are no areas: the area behind them stays in front. */
export type OptionsPageId = 'general' | 'updates' | 'ci' | 'about';

export const TAB_NAMES: Record<Tab, string> = {
  apps: msg('Apps'),
  testing: msg('Testing'),
};

/** The tabs that are shown: Testing only where there is something to show (an export folder or hints of the watcher). */
export function visibleTabs(testing: boolean): Tab[] {
  return testing ? ['apps', 'testing'] : ['apps'];
}

/** The tab in front, or the first one when the one asked for is not shown (Testing went away). */
export function effectiveTab(tab: Tab, shown: Tab[]): Tab {
  return shown.includes(tab) ? tab : (shown[0] ?? 'apps');
}

/** The tab an arrow key moves to; `null` for any other key. The ends wrap round. */
export function tabAfterKey(shown: Tab[], current: Tab, key: string): Tab | null {
  const at = shown.indexOf(current);
  if (at < 0 || shown.length === 0) return null;
  switch (key) {
    case 'ArrowRight':
      return shown[(at + 1) % shown.length] ?? null;
    case 'ArrowLeft':
      return shown[(at - 1 + shown.length) % shown.length] ?? null;
    case 'Home':
      return shown[0] ?? null;
    case 'End':
      return shown[shown.length - 1] ?? null;
    default:
      return null;
  }
}

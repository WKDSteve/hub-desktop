// The help of the hub: what the Help menu lists and the documentation window of the kit shows. The documents are
// Markdown files in one folder per language, bundled with the page (they read without a network). The first line of a
// document (`# Title`) is its title.

import type { DocEntry } from 'appkit-ui/docs';
import type { Lang } from '../lib/i18n.svelte';

import deKeys from './de/keys.md?raw';
import deTabs from './de/tabs.md?raw';
import deTiles from './de/tiles.md?raw';
import deUpdates from './de/updates.md?raw';
import enKeys from './en/keys.md?raw';
import enTabs from './en/tabs.md?raw';
import enTiles from './en/tiles.md?raw';
import enUpdates from './en/updates.md?raw';

const TEXTS: Record<Lang, Record<string, string>> = {
  en: { tabs: enTabs, tiles: enTiles, updates: enUpdates, keys: enKeys },
  de: { tabs: deTabs, tiles: deTiles, updates: deUpdates, keys: deKeys },
};

/** The documents of one language, in the order the menu lists them. */
export function helpDocs(lang: Lang): DocEntry[] {
  return Object.entries(TEXTS[lang]).map(([id, text]) => {
    const [first = '', ...rest] = text.split(/\r?\n/);
    return { id, title: first.replace(/^#\s*/, ''), text: rest.join('\n').replace(/^\n+/, '') };
  });
}

// The colours of the hub's mark, for the browser tests of both hubs: what the page drew, and what it should have
// drawn for the installed apps (from the one table, assets/icons/hub-colors.json).

import { readFileSync } from 'node:fs';

interface Table {
  other: string;
  apps: { id: string; color: string }[];
}

const table = JSON.parse(readFileSync(new URL('../../assets/icons/hub-colors.json', import.meta.url), 'utf8')) as Table;

/** The colours of the nodes of a drawn mark, in their order (the last circle is the centre). */
export function nodeColors(svg: string): string[] {
  return [...svg.matchAll(/<circle [^>]*fill="([^"]+)"/g)].map((m) => m[1] ?? '').slice(0, -1);
}

/** The colours the nodes of the apps `ids` have, in the order of the table. */
export function colorsOf(ids: readonly string[]): string[] {
  return table.apps.filter((a) => ids.includes(a.id)).map((a) => a.color);
}

/** The colours of all apps of the table. */
export function appColors(): string[] {
  return table.apps.map((a) => a.color);
}

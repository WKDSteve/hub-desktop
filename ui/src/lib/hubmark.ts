// The hub's mark in the colours of the installed apps: one node per app on the ring, in the colour of that app. The
// colours come from assets/icons/hub-colors.json, the one table the links of the hub read as well
// (crates/hub-desktop/src/hubicon.rs); the drawing is the simplified one of the app-icons tool (`hub()` in
// TOOLS/scripts/app-icons/icons.mjs of the tasks vault), which hubmark.test.ts holds to the files of that tool. The
// page uses it as the image of the bar and of the tab: the hub as a blob: URL (img-src 'self' blob:), the web hub as a
// data: URL (img-src data:, the page requests nothing).

import table from '../../../assets/icons/hub-colors.json';

/** At most this many nodes; more apps still show ten. */
export const MOST_NODES = 10;

export type Variant = 'desktop' | 'web';

const CENTRE_Y = 40;

/** The installed apps in the order of their nodes: that of the table, an app it does not know after them; each once. */
export function ordered(installed: readonly string[]): string[] {
  const known = table.apps.map((a) => a.id).filter((id) => installed.includes(id));
  const unknown = [...new Set(installed.filter((id) => !table.apps.some((a) => a.id === id)))];
  return [...known, ...unknown].slice(0, MOST_NODES);
}

/** The colour of the node of `id`: the app's own, or the one of an app the table does not know. */
export function colorOf(id: string): string {
  return table.apps.find((a) => a.id === id)?.color ?? table.other;
}

/** The nodes shrink with their number, so that ten still do not touch (the simplified design). */
function nodeRadius(nodes: number): number {
  if (nodes <= 5) return 6;
  if (nodes <= 7) return 5;
  return 4;
}

/** The mark with one node per colour of `colors`, as the tool draws its simplified design. */
export function markSvg(variant: Variant, colors: readonly string[]): string {
  const bar = table.bar;
  let body =
    `<rect width="64" height="64" rx="12" fill="${table.body}"/>` +
    `<path d="M0 12A12 12 0 0 1 12 0H52A12 12 0 0 1 64 12V14H0Z" fill="${bar}"/>`;
  if (variant === 'web') body += '<rect x="8" y="3.5" width="48" height="7" rx="3.5" fill="#fff" fill-opacity="0.9"/>';
  const ring = 18;
  const r = nodeRadius(colors.length);
  let lines = '';
  let nodes = '';
  colors.forEach((color, i) => {
    const angle = -Math.PI / 2 + (i * 2 * Math.PI) / colors.length;
    const x = (32 + ring * Math.cos(angle)).toFixed(1);
    const y = (CENTRE_Y + ring * 0.92 * Math.sin(angle)).toFixed(1);
    lines += `<path d="M32 ${CENTRE_Y}L${x} ${y}" stroke="${bar}" stroke-width="3"/>`;
    nodes += `<circle cx="${x}" cy="${y}" r="${r}" fill="${color}"/>`;
  });
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">${body}${lines}${nodes}` +
    `<circle cx="32" cy="${CENTRE_Y}" r="6" fill="${table.centre}"/></svg>\n`
  );
}

/** The mark of the installed apps `installed`; null with none (the page shows the plain mark then). */
export function markOf(variant: Variant, installed: readonly string[]): string | null {
  const apps = ordered(installed);
  return apps.length ? markSvg(variant, apps.map(colorOf)) : null;
}

/** The mark as a data: URL. */
export function dataUrl(svg: string): string {
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

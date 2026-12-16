import { describe, expect, it } from 'vitest';
import table from '../../../assets/icons/hub-colors.json';
import catalog from '../web/catalog.json';
import { colorOf, markOf, markSvg, MOST_NODES, ordered } from './hubmark';

// The colours of the places on the ring of the tool's own icons (HUB_NODES in icons.mjs): with them the page draws
// exactly the files of the tool.
const PLACES = ['#5DCAA5', '#F0997B', '#AFA9EC', '#85B7EB', '#97C459', '#EF9F27', '#ED93B1', '#5BC4D6', '#E8D15A', '#D3D1C7'];

const toolFiles = import.meta.glob<string>('../../../assets/icons/hub-*-*/hub-*-*-small.svg', {
  eager: true,
  query: '?raw',
  import: 'default',
});

/** A file of the tool, with its centre written as the table writes it. */
const toolFile = (variant: string, n: number) =>
  (toolFiles[`../../../assets/icons/hub-${variant}-${n}/hub-${variant}-${n}-small.svg`] ?? '')
    .replaceAll('\r\n', '\n')
    .replace('r="6" fill="#fff"/></svg>', `r="6" fill="${table.centre}"/></svg>`);

describe('markSvg', () => {
  it('draws what the app-icons tool draws, for every number of nodes and both variants', () => {
    for (const variant of ['desktop', 'web'] as const) {
      for (let n = 1; n <= 10; n += 1) {
        const file = toolFile(variant, n);
        expect(file).toContain('<svg');
        expect(markSvg(variant, PLACES.slice(0, n))).toBe(file);
      }
    }
  });
});

describe('the table of colours', () => {
  it('has every app of the catalog, in its order', () => {
    expect(table.apps.map((a) => a.id)).toEqual(catalog.map((e) => e.id));
  });

  it('gives every app a colour of its own', () => {
    const colors = table.apps.map((a) => a.color.toUpperCase());
    expect(new Set(colors).size).toBe(colors.length);
    expect(colors).not.toContain(table.other.toUpperCase());
    for (const c of [...colors, table.body, table.bar, table.centre, table.other]) expect(c).toMatch(/^#[0-9A-F]{6}$/i);
  });

  it('gives the family apps the tint of their family and the others one of their own icon', () => {
    expect(Object.fromEntries(table.apps.map((a) => [a.id, a.color]))).toEqual({
      tasks: '#5DCAA5',
      rules: '#F0997B',
      docmap: '#AFA9EC',
      ai: '#85B7EB',
      testing: '#97C459',
      telemetry: '#7CCDE6',
      streamtap: '#E24B4A',
      pult: '#EF9F27',
      takt: '#ED93B1',
    });
  });
});

describe('markOf', () => {
  it('has a node per installed app, in the order of the table and the colour of each', () => {
    expect(ordered(['takt', 'tasks', 'ai'])).toEqual(['tasks', 'ai', 'takt']);
    expect(markOf('desktop', ['takt', 'tasks', 'ai'])).toBe(markSvg('desktop', [colorOf('tasks'), colorOf('ai'), colorOf('takt')]));
    expect(markOf('desktop', ['tasks'])).toContain(`fill="${colorOf('tasks')}"`);
  });

  it('counts an app once and puts one it does not know last, in the other colour', () => {
    expect(ordered(['rules', 'new', 'rules', 'new'])).toEqual(['rules', 'new']);
    expect(colorOf('new')).toBe(table.other);
  });

  it('stays at ten nodes', () => {
    const many = Array.from({ length: 14 }, (_, i) => `app${i}`);
    expect(ordered(many)).toHaveLength(MOST_NODES);
  });

  it('is nothing with no app', () => {
    expect(markOf('web', [])).toBeNull();
  });
});

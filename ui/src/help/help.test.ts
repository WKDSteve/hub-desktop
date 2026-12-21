import { searchDocs } from 'appkit-ui/docs';
import { describe, expect, it } from 'vitest';
import { helpDocs } from '.';

describe('the help', () => {
  const en = helpDocs('en');
  const de = helpDocs('de');

  it('has the same documents in both languages, each with a title and a text', () => {
    expect(en.map((d) => d.id)).toEqual(['tabs', 'tiles', 'updates', 'keys']);
    expect(de.map((d) => d.id)).toEqual(en.map((d) => d.id));
    for (const doc of [...en, ...de]) {
      expect(doc.title, doc.id).not.toBe('');
      expect(doc.title, doc.id).not.toMatch(/^#/);
      expect(doc.text.length, doc.id).toBeGreaterThan(100);
      expect(doc.text.startsWith('#') && !doc.text.startsWith('## '), doc.id).toBe(false);
    }
  });

  it('names every tab, tile action, update way and key', () => {
    const all = en.map((d) => d.text).join('\n');
    for (const word of ['Apps', 'Testing', 'Updates', 'Options', 'About', 'Stop', 'Start at login', 'Update all', 'Update the hub', '`/`', '`r`', '`?`', '`Shift`']) {
      expect(all, word).toContain(word);
    }
    expect(searchDocs(de, 'aktualisieren').length).toBeGreaterThan(0);
  });
});

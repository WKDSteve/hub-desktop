// The third-party notices of hub.html. MIT asks for the notice in all copies, and hub.html is handed on as one file,
// so the page carries it as a comment; the same text as a file goes next to it in hub-web. The versions come from the
// lockfile, so they cannot go stale:
//
//   node web/notices.mjs           (from ui/) write web/THIRD-PARTY-NOTICES.md
//   node web/notices.mjs --check   fail when that file is not what the lockfile gives (a test does the same)

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
export const NOTICES_FILE = join(here, 'THIRD-PARTY-NOTICES.md');

/** What the page bundles. `pkg` is the name in the lockfile, which gives the version. */
export const COMPONENTS = [
  { name: 'Svelte (client runtime)', pkg: 'svelte', license: 'MIT', copyright: 'Copyright (c) 2016-2025 Svelte Contributors.' },
  { name: 'clsx (dependency of the Svelte runtime)', pkg: 'clsx', license: 'MIT', copyright: 'Copyright (c) Luke Edwards (lukeed.com).' },
  // The Markdown reader of the documentation window (the help).
  { name: 'markdown-it', pkg: 'markdown-it', license: 'MIT', copyright: 'Copyright (c) 2014 Vitaly Puzrin, Alex Kocharin.' },
  { name: 'linkify-it (dependency of markdown-it)', pkg: 'linkify-it', license: 'MIT', copyright: 'Copyright (c) 2015 Vitaly Puzrin.' },
  { name: 'mdurl (dependency of markdown-it)', pkg: 'mdurl', license: 'MIT', copyright: 'Copyright (c) 2015 Vitaly Puzrin, Alex Kocharin.' },
  { name: 'uc.micro (dependency of markdown-it)', pkg: 'uc.micro', license: 'MIT', copyright: 'Copyright Mathias Bynens.' },
  { name: 'punycode.js (dependency of markdown-it)', pkg: 'punycode.js', license: 'MIT', copyright: 'Copyright Mathias Bynens.' },
  { name: 'entities (dependency of markdown-it)', pkg: 'entities', license: 'BSD-2-Clause', copyright: 'Copyright (c) Felix Böhm.' },
];

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

const BSD_2 = `Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

THIS IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS,
EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`;

const literal = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/**
 * The version a package has in `pnpm-lock.yaml`. A package that is not there, or there twice, stops the build: which of
 * two versions the page bundles cannot be guessed.
 */
export function versionIn(lock, pkg) {
  const packages = lock.slice(lock.indexOf('\npackages:'), lock.indexOf('\nsnapshots:'));
  const found = [...packages.matchAll(new RegExp(`^  '?${literal(pkg)}@(\\d[^:'(]*)'?:`, 'gm'))].map((m) => m[1]);
  if (found.length !== 1) throw new Error(`notices: ${pkg} is ${found.length} times in the lockfile, expected once`);
  return found[0];
}

/** The components with their versions. */
export function resolved(lock) {
  return COMPONENTS.map((c) => ({ ...c, version: versionIn(lock, c.pkg) }));
}

/** The notices as plain text, without markup and without `--`: this is what goes into the comment of the page. */
export function noticesText(lock) {
  return [
    'Third-party notices. This page bundles:',
    ...resolved(lock).map((c) => `  ${c.name} ${c.version}, ${c.license}. ${c.copyright}`),
    '',
    'First-party code in the page, all MIT, Copyright (c) 2026 Stefan Bartl: hub-desktop, appkit.',
    '',
    'MIT License (all components above marked MIT)',
    '',
    MIT,
    '',
    'BSD 2-Clause License (the components above marked BSD-2-Clause)',
    '',
    BSD_2,
  ].join('\n');
}

/** The notices as the file next to the page. */
export function noticesMarkdown(lock) {
  const all = resolved(lock);
  return `${[
    '# Third-party notices',
    '',
    '`hub.html` is built by [hub-desktop](https://github.com/WKDSteve/hub-desktop) and bundles the code below; the page',
    'also carries this text as a comment. The versions come from the lockfile of the build (`ui/web/notices.mjs`).',
    '',
    '| Component | Version | License |',
    '| --- | --- | --- |',
    ...all.map((c) => `| ${c.name} | ${c.version} | ${c.license} |`),
    '',
    'First-party code in the page, all MIT, Copyright (c) 2026 Stefan Bartl: hub-desktop (UI) and appkit (`appkit-ui`,',
    '`appkit-web`).',
    '',
    '## Copyright notices',
    '',
    ...all.map((c) => `- ${c.name}: ${c.copyright}`),
    '',
    '## MIT License (all components above marked MIT)',
    '',
    MIT,
    '',
    '## BSD 2-Clause License (the components above marked BSD-2-Clause)',
    '',
    BSD_2,
  ].join('\n')}\n`;
}

export const readLock = () => readFileSync(join(here, '..', 'pnpm-lock.yaml'), 'utf8').replaceAll('\r\n', '\n');

function main() {
  const text = noticesMarkdown(readLock());
  if (process.argv.includes('--check')) {
    if (readFileSync(NOTICES_FILE, 'utf8').replaceAll('\r\n', '\n') !== text) {
      console.error('notices: web/THIRD-PARTY-NOTICES.md is not what the lockfile gives: run node web/notices.mjs');
      process.exit(1);
    }
    return;
  }
  writeFileSync(NOTICES_FILE, text);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();

// Turns what `ng build shop` left in dist-shop into ../shop (or the folder given): the page, its parts, the screens, the face
// that it has without a company's own, and the notices. Each script and style is there twice, the second time with gzip.
import assert from 'node:assert/strict';
import {cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {constants, gzipSync} from 'node:zlib';
import {notices, plainHosts} from './bundle.mjs';

const root = new URL('..', import.meta.url).pathname;
const from = `${root}dist-shop/`;
const out = `${process.argv[2] ?? `${root}../shop`}/`;
const read = path => readFileSync(path, 'utf8');
const files = {'app.js': plainHosts(read(`${from}main.js`)), 'app.css': read(`${from}styles.css`)};
for (const name of readdirSync(from)) if (/^chunk-.*\.js$/.test(name)) files[name] = read(from + name);
assert.doesNotMatch(files['app.css'], /(?:url\s*\(\s*['"]?|@import\s*['"])(?:https?:)?\/\//i, 'CSS must use local assets');

rmSync(out, {recursive: true, force: true});
mkdirSync(out, {recursive: true});
for (const [name, text] of Object.entries(files)) {
  const packed = gzipSync(text, {level: constants.Z_BEST_COMPRESSION});
  writeFileSync(out + name, text);
  writeFileSync(`${out}${name}.gz`, packed);
  console.log(`${name}: ${Buffer.byteLength(text)} bytes, gzip ${packed.length}`);
}
for (const name of ['index.html', 'catalog.json', 'screens', 'face']) cpSync(`${root}shop/${name}`, out + name, {recursive: true});
writeFileSync(`${out}THIRD_PARTY_NOTICES.txt`, notices(from, ['@carbon/styles'], 'Madang shop client: third-party software in app.js, its parts and app.css\n'));

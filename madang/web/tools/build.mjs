// Turns what `ng build` left in dist into ../assets (or the folder given): index.html, admin.html, app.js and its parts,
// app.css and the third-party notices. The folder is emptied first, since the names of the parts change.
import assert from 'node:assert/strict';
import {mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {gzipSync} from 'node:zlib';
import {notices, plainHosts} from './bundle.mjs';

const root = new URL('..', import.meta.url).pathname;
const from = `${root}dist/`;
const out = `${process.argv[2] ?? `${root}../assets`}/`;
const read = path => readFileSync(path, 'utf8');
const files = {};

files['app.js'] = plainHosts(read(`${from}main.js`));
for (const name of readdirSync(from)) if (/^chunk-.*\.js$/.test(name)) files[name] = read(from + name);
files['app.css'] = read(`${from}styles.css`);
assert.doesNotMatch(files['app.css'], /(?:url\s*\(\s*['"]?|@import\s*['"])(?:https?:)?\/\//i, 'CSS must use local assets');

// The page of the administration: the same program under another name and in another colour.
const change = (text, from, to) => {
  assert.ok(text.includes(from), `no ${from}`);
  return text.replace(from, to);
};
files['index.html'] = read(`${root}src/index.html`);
files['admin.html'] = [
  ['<html lang="ko">', '<html lang="ko" data-channel="admin">'], ['<title>마당</title>', '<title>마당 관리</title>'],
  ['/favicon.svg', '/favicon-admin.svg'], ['마당을 여는 중입니다.', '마당 관리를 여는 중입니다.'],
].reduce((text, [from, to]) => change(text, from, to), files['index.html']);
files['favicon.svg'] = read(`${root}src/favicon.svg`);
files['favicon-admin.svg'] = change(files['favicon.svg'], '#0f62fe', '#6929c4');

const carbon = readdirSync(`${root}node_modules/@carbon`).map(name => `@carbon/${name}`);
files['THIRD_PARTY_NOTICES.txt'] = notices(from, carbon, 'Madang web client: third-party software in app.js, its parts and app.css\n'
  + 'The basic A2UI component definitions in the catalog come from a2ui.org (Apache-2.0, see @a2ui/web_core).\n');

rmSync(out, {recursive: true, force: true});
mkdirSync(out, {recursive: true});
for (const [name, text] of Object.entries(files)) {
  writeFileSync(out + name, text);
  if (/\.(js|css)$/.test(name)) console.log(`${name}: ${Buffer.byteLength(text)} bytes, gzip ${gzipSync(text).length}`);
}

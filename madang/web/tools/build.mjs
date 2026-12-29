// Turns what `ng build` left in dist into ../assets (or the folder given): index.html, admin.html, app.js and its parts,
// app.css and the third-party notices. The folder is emptied first, since the names of the parts change.
import assert from 'node:assert/strict';
import {mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {gzipSync} from 'node:zlib';

const root = new URL('..', import.meta.url).pathname;
const from = `${root}dist/`;
const out = `${process.argv[2] ?? `${root}../assets`}/`;
const read = path => readFileSync(path, 'utf8');
const files = {};

// A2UI declares `display: contents` on two hosts. Angular turns that into a style attribute, which our policy refuses.
// The declarations are in app.scss instead; the installed renderer stays as it is.
const styledHosts = /(selectors:\[\["a2ui-(?:component-host|surface)"\],\["a2ui-v09-(?:component-host|surface)"\]\]),hostAttrs:\[2,"display","contents"\]/g;
const js = read(`${from}main.js`);
assert.equal([...js.matchAll(styledHosts)].length, 2, 'Review rewritten A2UI host styles when upgrading');
files['app.js'] = js.replace(styledHosts, '$1');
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

// Every package that ends up in these files must be named in the notices. Angular lists those of the scripts; the styles
// and the icons come from Carbon.
const bundled = read(`${from}3rdpartylicenses.txt`);
const others = readdirSync(`${root}node_modules/@carbon`).map(name => `@carbon/${name}`).filter(name => !bundled.includes(`Package: ${name}\n`)).map(name => {
  const dir = `${root}node_modules/${name}/`;
  const {version, license} = JSON.parse(read(`${dir}package.json`));
  const text = readdirSync(dir).find(file => /^licen[sc]e/i.test(file));
  assert.ok(text, `no licence text in ${name}`);
  return `${'-'.repeat(80)}\nPackage: ${name} ${version}\nLicense: "${license}"\n\n${read(dir + text).trim()}\n`;
});
files['THIRD_PARTY_NOTICES.txt'] = 'Madang web client: third-party software in app.js, its parts and app.css\n'
  + 'The basic A2UI component definitions in the catalog come from a2ui.org (Apache-2.0, see @a2ui/web_core).\n\n'
  + `${bundled.trim()}\n${others.join('')}`;

rmSync(out, {recursive: true, force: true});
mkdirSync(out, {recursive: true});
for (const [name, text] of Object.entries(files)) {
  writeFileSync(out + name, text);
  if (/\.(js|css)$/.test(name)) console.log(`${name}: ${Buffer.byteLength(text)} bytes, gzip ${gzipSync(text).length}`);
}

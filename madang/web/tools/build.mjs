// Bundles the client into ../assets: index.html, admin.html, app.js, app.css and the third-party notices.
import {mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {gzipSync} from 'node:zlib';
import {build} from 'esbuild';

const root = new URL('..', import.meta.url).pathname;
const out = process.argv[2] ?? `${root}../assets`;
mkdirSync(out, {recursive: true});

const result = await build({
  absWorkingDir: root,
  entryPoints: {app: 'src/main.js', 'app-css': 'src/styles/main.css'},
  outdir: out, bundle: true, minify: true, format: 'esm', target: 'es2024', charset: 'utf8',
  legalComments: 'none', metafile: true, logLevel: 'warning', write: false,
});
for (const file of result.outputFiles) {
  const name = file.path.endsWith('.css') ? 'app.css' : 'app.js';
  writeFileSync(`${out}/${name}`, file.contents);
  console.log(`${name}: ${file.contents.length} bytes, gzip ${gzipSync(file.contents).length}`);
}
const page = readFileSync(`${root}src/index.html`, 'utf8');
writeFileSync(`${out}/index.html`, page);
// The page of the administration: the same program under another name and in another colour.
const change = (text, from, to) => {
  if (!text.includes(from)) throw new Error(`index.html has no ${from}`);
  return text.replace(from, to);
};
writeFileSync(`${out}/admin.html`, [
  ['<html lang="ko">', '<html lang="ko" data-channel="admin">'], ['<title>마당</title>', '<title>마당 관리</title>'],
  ['%2317507F', '%236B2D5C'], ['마당을 여는 중입니다.', '마당 관리를 여는 중입니다.'],
].reduce((text, [from, to]) => change(text, from, to), page));

// Every package that ends up in the bundle must be named in the notices.
const packages = new Set(Object.keys(result.metafile.inputs)
  .map(path => /node_modules\/((?:@[^/]+\/)?[^/]+)/.exec(path)?.[1]).filter(Boolean));
const notices = [...packages].sort().map(name => {
  const dir = `${root}node_modules/${name}`;
  const {version, license, homepage} = JSON.parse(readFileSync(`${dir}/package.json`, 'utf8'));
  const text = ['LICENSE', 'LICENSE.md', 'LICENSE.txt', 'license'].map(f => {
    try { return readFileSync(`${dir}/${f}`, 'utf8').trim(); } catch { return undefined; }
  }).find(Boolean);
  if (!text) console.warn(`no licence text in ${name}`);
  return `${'='.repeat(78)}\n${name} ${version}  (${license})\n${homepage ?? ''}\n\n${text ?? `Licensed under ${license}.`}\n`;
});
const head = 'Madang web client: third-party software in app.js\n'
  + 'The basic A2UI component definitions in the catalog come from a2ui.org (Apache-2.0, see @a2ui/web_core).\n\n';
writeFileSync(`${out}/THIRD_PARTY_NOTICES.txt`, head + notices.join('\n'));
rmSync(`${out}/app-css.css`, {force: true});
console.log(`packages: ${[...packages].join(', ')}`);

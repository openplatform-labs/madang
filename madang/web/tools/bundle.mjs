// What both pages need after `ng build`.
import assert from 'node:assert/strict';
import {readdirSync, readFileSync} from 'node:fs';

const root = new URL('..', import.meta.url).pathname;
const read = path => readFileSync(path, 'utf8');

// A2UI declares `display: contents` on two hosts. Angular turns that into a style attribute, which our policy refuses.
// The declarations are in the styles of each page instead; the installed renderer stays as it is.
const styledHosts = /(selectors:\[\["a2ui-(?:component-host|surface)"\],\["a2ui-v09-(?:component-host|surface)"\]\]),hostAttrs:\[2,"display","contents"\]/g;

export function plainHosts(js) {
  assert.equal([...js.matchAll(styledHosts)].length, 2, 'Review rewritten A2UI host styles when upgrading');
  return js.replace(styledHosts, '$1');
}

/** Every package that ends up in the files must be named. Angular lists those of the scripts; `others` are the styles and the
 *  icons. */
export function notices(from, others, head) {
  const bundled = read(`${from}3rdpartylicenses.txt`);
  const more = others.filter(name => !bundled.includes(`Package: ${name}\n`)).map(name => {
    const dir = `${root}node_modules/${name}/`;
    const {version, license} = JSON.parse(read(`${dir}package.json`));
    const text = readdirSync(dir).find(file => /^licen[sc]e/i.test(file));
    assert.ok(text, `no licence text in ${name}`);
    return `${'-'.repeat(80)}\nPackage: ${name} ${version}\nLicense: "${license}"\n\n${read(dir + text).trim()}\n`;
  });
  return `${head}\n${bundled.trim()}\n${more.join('')}`;
}

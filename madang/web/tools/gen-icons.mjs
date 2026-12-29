// Writes src/icons.svg: the icons of Carbon that the client shows, by the names that the catalog and the client use.
// They become part of app.js, so that they are there when the server does not answer.
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';

const root = new URL('..', import.meta.url).pathname;
const icons = {
  today: 'sunrise', lead: 'sprout', sale: 'receipt', purchase: 'shopping--cart',
  stock: 'inventory-management', ledger: 'book', base: 'table', users: 'group',
  sync: 'renew', company: 'building', module: 'package', user: 'user',
  menu: 'menu', down: 'chevron--down', next: 'arrow--right',
  check:'checkmark', close:'close', add:'add', warning:'warning', information:'information', error:'error',
  back:'arrow--left', edit:'edit', upload:'upload', download:'download', search:'search',
  view:'view', favorite:'favorite', settings:'settings', mail:'email',
  sort: 'chevron--sort', ascending: 'chevron--sort--up', descending: 'chevron--sort--down',
};
const symbols = Object.entries(icons).map(([id, name]) => {
  const icon = readFileSync(`${root}node_modules/@carbon/icons/svg/32/${name}.svg`, 'utf8').trim();
  const svg = /^<svg\b[^>]*?viewBox="([^"]+)"[^>]*>([\s\S]*?)<\/svg>$/.exec(icon);
  assert.ok(svg, `Expected a Carbon SVG for ${name}`);
  return `<symbol id="${id}" viewBox="${svg[1]}">${svg[2]}</symbol>`;
});
writeFileSync(`${root}src/icons.svg`, `<svg xmlns="http://www.w3.org/2000/svg">${symbols.join('')}</svg>\n`);

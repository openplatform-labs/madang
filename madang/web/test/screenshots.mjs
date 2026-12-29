// Renders every component, its variants and the main screens into test/out, and fails when something sticks out of the page.
// `node test/screenshots.mjs [name part]`
import {mkdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {launch} from './cdp.mjs';
import {EXAMPLES} from './fixtures/examples.mjs';
import {VARIANTS} from './fixtures/variants.mjs';
import {startMock} from './mock/server.mjs';
import {OVERFLOW} from './overflow.mjs';

const only = process.argv[2] ?? '';
const out = new URL('out/', import.meta.url).pathname;
for (const dir of ['components', 'states']) mkdirSync(`${out}${dir}`, {recursive: true});
const SCREENS = {home: 'home', list: 'list/sale.order', document: 'form/sale.order/12', board: 'list/crm.lead', form: 'form/sale.order/new', report: 'report'};
const SIZES = [['wide', 1600, 'light'], ['desk', 1280, 'light'], ['desk-dark', 1280, 'dark'], ['tablet', 820, 'light'], ['phone', 360, 'light'], ['phone-dark', 360, 'dark']];
/** Open menus, lists and messages: what a still page does not show. */
const STATES = {
  'command': ['home', async () => { await page.key('/'); await page.type('00'); await page.wait(`document.querySelector('.command-hits [role=option]')?.textContent.includes('S000')`); }],
  'user-menu': ['home', () => page.click('.account summary')],
  'more-menu': ['form/sale.order/12', () => page.click('.more-actions > button')],
  'confirm': ['form/sale.order/12', async () => { await openMore(); await page.click('.more-menu [data-kind="danger"]'); await page.wait(`document.querySelector('dialog[open]')`); }],
  'selection': ['list/sale.order', async () => { await page.click('tr[data-id="12"] input'); await page.click('tr[data-id="55"] input', 8); }],
  'picker': ['form/sale.order/new', async () => { await page.click('madang-record input'); await page.wait(`document.querySelector('.record-hits [role=option]')`); await page.key('ArrowDown'); }],
  'editing': ['form/sale.order/12', async () => {
    if (await page.js(`innerWidth < 640`)) await openMore();
    await page.click('[data-a2ui-id="edit"] button');
    await page.wait(`document.querySelector('.editable-lines')`);
    await page.click('[data-row="1203"] [data-cell="qty"]');
    await page.type('3');
    for (let i = 0; i < 2; i++) await page.key('Enter');
    await page.type('작업');
    await page.wait(`document.querySelector('.record-hits [role=option]')`);
  }],
  'errors': ['form/sale.order/new', async () => { await page.click('[data-add="item"]'); await page.sleep(80); await page.key('s', 4); await page.wait(`document.querySelector('madang-notice')`); }],
  'card-held': ['list/crm.lead', async () => { await page.js(`document.querySelector('.board-card[data-id="34"]').focus()`); await page.key(' '); await page.key('ArrowRight'); }],
  'card-dragged': ['list/crm.lead', async () => {
    const at = await page.center('.board-card[data-id="34"]');
    await page.mouse('mousePressed', at);
    await page.mouse('mouseMoved', [at[0] + 40, at[1] + 10]);
    await page.mouse('mouseMoved', [at[0] + 300, at[1] + 60]);
    await page.sleep(60);
  }],
  'card-menu': ['list/crm.lead', () => page.click('.board-slot:has([data-id="34"]) .board-move')],
  'chart-reading': ['report', async () => { await page.js(`document.querySelector('[data-a2ui-id="c2"] .chart-interaction').focus()`); await page.key('ArrowRight'); await page.key('ArrowRight'); await page.click('[data-a2ui-id="c1"] [data-as-table]'); await page.js(`document.querySelector('[data-a2ui-id="c2"] .chart-interaction').focus()`); await page.key('ArrowRight'); }],
  'offline': ['form/sale.order/12', async () => { mock.failures.push(500); await page.click('[data-a2ui-id="confirm"] button'); await page.wait(`document.querySelector('.connection-notice')`); page.logs.length = 0; }],
  'notice': ['form/sale.order/12', async () => { await page.click('[data-a2ui-id="confirm"] button'); await page.wait(`document.querySelector('.shell-notice')`); }],
  'rail-open': ['form/sale.order/12', () => page.js(`document.querySelector('.menu-toggle').click()`)],
};

async function openMore() {
  await page.click('.more-actions > button');
  await page.wait(`document.querySelector('.more-menu:not([hidden])')`);
}

const mock = await startMock();
const page = await launch(`${tmpdir()}/madang-web-shots-${process.pid}`);
let bad = 0;

async function visit(location) {
  await page.open('about:blank');
  mock.reset();
  page.logs.length = 0;
  mock.app.signedIn = !location.startsWith('login');
  await page.open(`${mock.url}/?strict#/${location}`);
  await page.wait(mock.app.signedIn ? `document.getElementById('main')?.dataset.location === '${location}' && document.getElementById('progress').hidden` : `document.querySelector('.login')`);
  await page.sleep(60);
}

async function shoot(name, location, [size, width, scheme], options, prepare) {
  const label = `${name}-${size}`;
  if (!label.includes(only)) return;
  await page.size(width, width < 500 ? 780 : 900);
  await page.scheme(scheme);
  await visit(location);
  await prepare?.();
  await page.sleep(prepare ? 80 : 0);
  await page.shot(`${out}${label}.png`, options);
  const wide = await page.js(OVERFLOW);
  if (wide || page.logs.length) {
    bad += 1;
    console.log(`${label}: ${wide ? `sticks out: ${wide}` : ''} ${page.logs.join(' | ')}`);
  }
}

try {
  for (const [name, location] of Object.entries(SCREENS)) for (const size of SIZES) await shoot(name, location, size);
  for (const [name, [location, prepare]] of Object.entries(STATES)) {
    for (const size of [SIZES[1], SIZES[4]]) await shoot(`states/${name}`, location, size, {full: false}, prepare);
  }
  await shoot('login', 'login', SIZES[1]);
  await shoot('login', 'login', SIZES[5]);
  for (const name of [...Object.keys(EXAMPLES), ...Object.keys(VARIANTS)]) {
    for (const size of [SIZES[1], SIZES[2], SIZES[4]]) await shoot(`components/${name}`, `gallery/${name}`, size, {full: name !== 'Dialog'});
  }
} finally {
  await page.close();
  mock.close();
}
for (const p of mock.problems) console.log(p);
console.log(bad || mock.problems.length ? `${bad} pictures need a look` : 'all pictures written, nothing sticks out');
process.exitCode = bad || mock.problems.length ? 1 : 0;

import assert from 'node:assert/strict';
import {afterEach, test} from 'node:test';
import {session} from '../open.mjs';

const s = session();
const onPaper = () => s.page.send('Emulation.setEmulatedMedia', {media: 'print'});
afterEach(() => s.page?.send('Emulation.setEmulatedMedia', {media: ''}).catch(() => {}));

const shown = selector => s.page.js(`[...document.querySelectorAll(${JSON.stringify(selector)})].filter(e => e.checkVisibility() && e.getBoundingClientRect().height).length`);
const none = async selectors => {
  for (const selector of selectors) assert.equal(await shown(selector), 0, `${selector} is on the paper`);
};

test('a printed document says whose it is and leaves out the buttons, the history and what is internal', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  assert.equal(await shown('.m-letterhead'), 0);
  assert.equal(await page.js(`getComputedStyle(document.querySelector('m-field [data-screen-only]')).display !== 'none'`), true);
  await onPaper();
  await none(['main button', '.m-rail', '.m-top', '.m-crumbs', 'm-timeline', 'm-stage-track', 'm-flow-strip', '[data-screen-only]']);
  assert.match(await page.js(`document.querySelector('.m-letterhead').innerText`), /다온무역\s+사업자등록번호 000-00-00000/);
  for (const part of ['h1', '.m-facts', '.m-lines thead', '.m-lines tbody tr', '.m-sums']) assert.ok(await shown(part), part);
  // the sum stands below the items, and what follows takes its place at the head
  const left = selector => page.js(`document.querySelector('${selector}').getBoundingClientRect().left`);
  assert.equal(await shown('.m-amount'), 0);
  assert.equal(await left('.m-facts'), await left('.m-letterhead'));
  s.clean();
});

test('the narrow paper keeps the tables of a wide screen, and dark is for screens', async () => {
  await s.visit('report/months');
  const {page} = s;
  await page.js(`document.documentElement.dataset.theme = 'dark'`);
  await onPaper();
  await page.size(700);
  await none(['main button', 'm-period-bar']);
  assert.equal(await page.js(`getComputedStyle(document.querySelector('.m-table thead')).display`), 'table-header-group');
  assert.equal(await page.js(`getComputedStyle(document.querySelector('.m-table tbody tr')).display`), 'table-row');
  assert.deepEqual(await page.js(`(c => [c.position, c.backgroundColor])(getComputedStyle(document.querySelector('.m-table[data-shape=statement] tbody tr > :first-child')))`), ['static', 'rgba(0, 0, 0, 0)'], 'the names cover the lines of their rows');
  assert.equal(await page.js(`getComputedStyle(document.body).colorScheme`), 'light');
  assert.equal(await page.js(`getComputedStyle(document.body).backgroundColor`), 'rgb(255, 255, 255)');
  await page.js(`delete document.documentElement.dataset.theme`);
  await page.size(1280);
  s.clean();
});

test('a printed list has no ticks and takes the whole width', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  assert.ok(await shown('.m-check'));
  await onPaper();
  await none(['.m-check > *', '.m-pager', 'm-filter-bar']);
  const ends = await page.js(`['.m-letterhead', '.m-table thead th:last-child', '.m-table tbody tr td:last-child'].map(s => document.querySelector(s).getBoundingClientRect().right)`);
  assert.deepEqual(ends, [ends[0], ends[0], ends[0]]);
  s.clean();
});

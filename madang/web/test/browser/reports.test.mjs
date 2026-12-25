import assert from 'node:assert/strict';
import {test} from 'node:test';
import {session} from '../open.mjs';

const s = session();
const scrolled = () => s.page.js('Math.round(scrollY)');
const focusedRow = () => s.page.js('document.activeElement.dataset.id');
const heads = () => s.page.js('document.activeElement.localName');

test('the way back leads to the row that was opened, by the browser and by a link of the screen', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.size(1280, 500);
  const id = await page.js(`[...document.querySelectorAll('tr[data-id]')].at(-2).dataset.id`);
  const back = [() => page.js('history.back()'), () => page.click('.m-crumbs a')];
  for (const go of back) {
    await page.js(`document.querySelector('tr[data-id="${id}"]').scrollIntoView({block: 'center'})`);
    const place = await scrolled();
    assert.ok(place > 100, 'the row lies further down');
    await page.click(`tr[data-id="${id}"] .m-type-date`);
    await s.shown(`form/sale.order/${id}`);
    assert.equal(await heads(), 'h1');
    assert.equal(await scrolled(), 0);
    await go();
    await s.shown('list/sale.order');
    assert.equal(await focusedRow(), id);
    assert.equal(await scrolled(), place);
  }
  await page.js('history.forward()');
  await s.shown(`form/sale.order/${id}`);
  await page.size(1280);
  s.clean();
});

test('the link to a list that was filtered leads back to the filtered list', async () => {
  await s.visit('list/sale.order?facets=quote');
  const {page} = s;
  await page.click('tr[data-id] .m-type-date');
  await page.wait(`document.querySelector('.m-crumbs a')`);
  await page.click('.m-crumbs a');
  await s.shown('list/sale.order?facets=quote');
  await page.click('.m-rail a[href="#/list/sale.order"]');
  await s.shown('list/sale.order');
  s.clean();
});

test('a report that leads to itself for another month can be left backwards, step by step', async () => {
  await s.visit('report/months');
  const {page} = s;
  await page.size(1280, 500);
  await page.js(`document.querySelector('tr[data-id="30"]').scrollIntoView({block: 'center'})`);
  const place = await scrolled();
  await page.click('tr[data-id="30"] td');
  await s.shown('report/months?month=30');
  assert.equal(await scrolled(), 0);
  await page.js('history.back()');
  await s.shown('report/months');
  assert.equal(await focusedRow(), '30');
  assert.equal(await scrolled(), place);
  await page.size(1280);
  s.clean();
});

test('periods: the arrows step, the chosen one is marked, and the focus stays where it is', async () => {
  await s.visit('report/months');
  const {page} = s;
  const steps = await page.js('history.length');
  assert.equal(await page.js(`document.querySelector('[data-step="left"]').ariaDisabled`), 'true');
  await page.click('[data-step="left"]');
  assert.equal(s.sent('list.query').length, 0, 'there is nothing before');
  assert.equal(await s.text('[data-choice][aria-pressed="true"]'), '1째 달');
  await page.js(`document.querySelector('[data-step="right"]').focus()`);
  await page.key('Enter');
  await s.shown('report/months?month=2');
  assert.deepEqual(s.sent('list.query').at(-1).context, {here: 'report/months', set: 'month=2'});
  assert.ok(await s.focused('[data-step="right"]'));
  await page.key('Enter');
  await s.shown('report/months?month=3');
  assert.equal(await page.js('history.length'), steps, 'leafing through is one step for the way back');
  await page.click('[data-choice="month=40"]');
  await s.shown('report/months?month=40');
  assert.equal(await page.js(`document.querySelector('[data-step="right"]').ariaDisabled`), 'true');
  s.clean();
});

test('figures: points stand below each other, minus is told by its colour too, a press names its column', async () => {
  await s.visit('report/months');
  const {page} = s;
  const points = await page.js(`(() => {
    const range = document.createRange();
    const sums = document.querySelectorAll('.m-totals-row .m-sum');
    return [...[...document.querySelectorAll('td[data-field="usd"]')].slice(0, 3), ...sums].map(td => {
      const text = document.createTreeWalker(td, NodeFilter.SHOW_TEXT);
      let node; while ((node = text.nextNode()) && !node.data.trim());
      const at = node.data.indexOf('.');
      range.setStart(node, at < 0 ? node.data.trimEnd().length : at);
      range.collapse(true);
      return Math.round(range.getBoundingClientRect().left);
    });
  })()`);
  assert.equal(points.length, 5);
  // The bold figures of the sums are a hair wider.
  assert.ok(Math.max(...points) - Math.min(...points) <= 1, `points at ${points}`);
  const colour = id => page.js(`getComputedStyle(document.querySelector('tr[data-id="${id}"] [data-field="won"]')).color`);
  assert.notEqual(await colour(1), await colour(2));
  await page.click('tr[data-id="2"] [data-field="won"]');
  await s.shown('report/months?month=2');
  assert.deepEqual(s.sent('list.open').at(-1).context, {list: 'months', id: '2', field: 'won'});
  s.clean();
});

test('on a telephone the figures stay a table: every column can be reached and the names stay beside it', async () => {
  await s.visit('report/months');
  const {page} = s;
  await page.size(390, 844);
  const place = selector => page.js(`(() => { const {left, right} = document.querySelector('${selector}').getBoundingClientRect(); return [left, right].map(Math.round); })()`);
  assert.ok(await page.js(`document.querySelector('thead').getClientRects().length > 0`), 'the names of the columns are there');
  assert.ok(await page.js('document.documentElement.scrollWidth <= innerWidth'), 'the page itself does not scroll sideways');
  const name = await place('tr[data-id="3"] td');
  await page.js(`(() => { const all = document.querySelector('.m-table-wrap'); all.scrollLeft = all.scrollWidth; })()`);
  assert.deepEqual(await place('tr[data-id="3"] td'), name);
  const [, end] = await place('tr[data-id="3"] td:last-child');
  assert.ok(end <= 390, `the last column ends at ${end}`);
  const all = await page.js(`[...document.querySelectorAll('.m-period .m-facet')].every(e => e.getBoundingClientRect().right <= innerWidth)`);
  assert.ok(all, 'every period can be pressed without a swipe');
  await page.size(1280);
  s.clean();
});

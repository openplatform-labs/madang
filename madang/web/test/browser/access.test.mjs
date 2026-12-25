// Things every screen and component must keep: names for controls, unique ids, both themes readable, usable menus.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {EXAMPLES} from '../fixtures/examples.mjs';
import {VARIANTS} from '../fixtures/variants.mjs';
import {session} from '../open.mjs';

const s = session();
const CONTROLS = new Set(['button', 'link', 'textbox', 'searchbox', 'combobox', 'checkbox', 'radio', 'listbox', 'option', 'grid', 'dialog', 'img', 'figure', 'Date', 'DateTime']);
const SCREENS = ['home', 'list/sale.order', 'list/crm.lead', 'form/sale.order/12', 'form/sale.order/new', 'report'];

/** Controls a screen reader would announce without a name, and ids used twice. */
async function problems() {
  const {nodes} = await s.page.send('Accessibility.getFullAXTree');
  const unnamed = nodes.filter(n => !n.ignored && CONTROLS.has(n.role?.value) && !n.name?.value?.trim());
  const twice = await s.page.js(`(() => { const ids = [...document.querySelectorAll('[id]')].map(e => e.id); return ids.filter((x, i) => ids.indexOf(x) !== i); })()`);
  const dangling = await s.page.js(`[...document.querySelectorAll('[aria-labelledby], [aria-controls]')].flatMap(e => ['aria-labelledby', 'aria-controls']
    .flatMap(a => (e.getAttribute(a) ?? '').split(' ')).filter(id => id && !document.getElementById(id)))`);
  const nested = await s.page.js(`document.querySelectorAll('button button, a button, button a, a a').length`);
  return [...unnamed.map(n => `no name: ${n.role.value}`), ...twice.map(id => `id twice: ${id}`), ...dangling.map(id => `no element: ${id}`), ...(nested ? ['nested controls'] : [])];
}

test('every control has a name and every id is unique', async () => {
  const found = {};
  for (const place of [...SCREENS, ...[...Object.keys(EXAMPLES), ...Object.keys(VARIANTS)].map(n => `gallery/${n}`)]) {
    await s.visit(place);
    const list = await problems();
    if (list.length) found[place] = list;
    s.clean();
  }
  assert.deepEqual(found, {});
});

test('text keeps a contrast of 4.5 in both themes', async () => {
  const measure = `(() => {
    const canvas = new OffscreenCanvas(1, 1).getContext('2d', {willReadFrequently: true});
    const rgb = c => { canvas.clearRect(0, 0, 1, 1); canvas.fillStyle = c; canvas.fillRect(0, 0, 1, 1); return [...canvas.getImageData(0, 0, 1, 1).data]; };
    const light = ([r, g, b]) => [r, g, b].map(v => v / 255).map(v => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
    const ground = e => { for (let p = e; p; p = p.parentElement) { const c = rgb(getComputedStyle(p).backgroundColor); if (c[3] === 255) return c; } return [255, 255, 255]; };
    const low = new Set();
    for (const e of document.querySelectorAll('body *')) {
      if (![...e.childNodes].some(n => n.nodeType === 3 && n.data.trim()) || !e.checkVisibility({visibilityProperty: true, opacityProperty: true}) || e.closest('.m-hidden, .m-skip, [aria-disabled="true"], :disabled')) continue;
      const style = getComputedStyle(e);
      const [a, b] = [light(rgb(e.namespaceURI.endsWith('svg') ? style.fill : style.color)), light(ground(e))].sort((x, y) => y - x);
      const ratio = (a + 0.05) / (b + 0.05);
      if (ratio < 4.5) low.add(e.localName + '.' + (e.getAttribute('class') ?? '') + ' ' + ratio.toFixed(2));
    }
    return [...low];
  })()`;
  const found = {};
  for (const scheme of ['light', 'dark']) {
    await s.page.scheme(scheme);
    for (const place of [...SCREENS, 'gallery/FlowStrip', 'gallery/Notice', 'gallery/StageTrackLost', 'gallery/DataTableLong', 'gallery/LineItemsErrors', 'gallery/ActionButton', 'gallery/Timeline']) {
      await s.visit(place);
      const low = await s.page.js(measure);
      if (low.length) found[`${scheme} ${place}`] = low;
    }
  }
  await s.page.scheme('light');
  assert.deepEqual(found, {});
});

test('the theme can be fixed and is kept for the next visit', async () => {
  await s.visit('home');
  const ground = () => s.page.js('getComputedStyle(document.body).backgroundColor');
  const before = await ground();
  await s.page.click('.m-user-button');
  await s.page.js(`[...document.querySelectorAll('[name="m-theme"]')].at(-1).click()`);
  const dark = await ground();
  assert.notEqual(dark, before);
  await s.visit('list/sale.order');
  assert.equal(await ground(), dark);
  await s.page.js('localStorage.clear()');
});

test('the menu under the name leads to the own account and closes', async () => {
  await s.visit('home');
  await s.page.click('.m-user-button');
  await s.page.click('.m-user-menu a');
  await s.settled();
  assert.equal(s.sent('nav.open').at(-1).context.location, 'form/res.users/3');
  assert.equal(await s.count('.m-user-menu'), 0);
  s.clean();
});

test('on a phone the rail is a drawer: it takes the focus, closes with Escape and after a choice', async () => {
  await s.page.size(360, 780);
  await s.visit('home');
  const {page} = s;
  await page.click('.m-rail-button');
  assert.ok(await s.focused('.m-rail a'));
  await page.key('Escape');
  assert.ok(await s.focused('.m-rail-button'));
  assert.equal(await page.js(`getComputedStyle(document.querySelector('.m-rail')).visibility`), 'hidden');
  await page.click('.m-rail-button');
  await page.sleep(50);
  await page.click('.m-rail a[href="#/list/crm.lead"]');
  await s.shown('list/crm.lead');
  assert.equal(await page.js(`document.querySelector('.m-rail').hasAttribute('data-open')`), false);
  await page.size(1280);
  s.clean();
});

test('the skip button leads to the heading of the screen', async () => {
  await s.visit('home');
  await s.page.js(`document.getElementById('skip').focus()`);
  await s.page.key('Enter');
  assert.ok(await s.focused('main h1'));
});

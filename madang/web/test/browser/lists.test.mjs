import assert from 'node:assert/strict';
import {test} from 'node:test';
import {EXAMPLE_NAMES} from '../fixtures/variants.mjs';
import {at, create} from '../fixtures/messages.mjs';
import {session} from '../open.mjs';
import {OVERFLOW} from '../overflow.mjs';

const s = session();
const queries = () => s.sent('list.query').map(a => a.context);

test('table: sorting, paging and the whole query travel with every request', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  // The heading of a column of figures ends where the figures end.
  const ends = await page.js(`(() => {
    const head = document.querySelector('[data-sort="total"] span'), th = head.closest('th'), range = document.createRange();
    range.selectNodeContents(document.querySelector('m-data-table tbody tr[data-id]').children[[...th.parentNode.children].indexOf(th)]);
    return [head.getBoundingClientRect().right, range.getBoundingClientRect().right];
  })()`);
  assert.ok(Math.abs(ends[0] - ends[1]) < 1.5, ends.join());
  await page.click('[data-sort="total"]');
  await s.settled();
  assert.deepEqual(queries().at(-1), {list: 'sale.order', q: '', facets: [], group: '', sort: 'total asc', offset: 0, open: [], view: 'table'});
  assert.equal(await page.js(`document.querySelector('[data-sort="total"]').closest('th').ariaSort`), 'ascending');
  await page.click('[data-sort="total"]');
  await s.settled();
  await page.click('[data-page="next"]');
  await s.settled();
  assert.equal(queries().at(-1).sort, 'total desc');
  assert.equal(queries().at(-1).offset, 20);
  assert.match(await s.text('.m-pager [role="status"]'), /21–40 \/ 57건/);
  s.clean();
});

test('table: the box to select a row stands beside its first word', async () => {
  await s.visit('list/sale.order');
  const gap = await s.page.js(`(() => {
    const [box, word] = [...document.querySelector('tr[data-id]').children].map(cell => {
      const range = document.createRange();
      range.selectNodeContents(cell);
      const {top, bottom} = (cell.querySelector('input') ?? range).getBoundingClientRect();
      return (top + bottom) / 2;
    });
    return Math.abs(box - word);
  })()`);
  assert.ok(gap <= 2, String(gap));
});

test('table: keyboard moves, selects a range, opens', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.js(`document.querySelector('tr[data-id][tabindex="0"]').focus()`);
  await page.key('ArrowDown');
  await page.key(' ');
  await page.key('ArrowDown', 8);
  await page.key('ArrowDown', 8);
  assert.equal((await s.model('/selection')).length, 3);
  assert.match(await s.text('.m-bulk [role="status"]'), /3개 고름/);
  assert.equal(await s.count('tr[aria-selected="true"]'), 3);
  await page.key('End');
  assert.equal(await page.js(`document.activeElement.dataset.id === [...document.querySelectorAll('tr[data-id]')].at(-1).dataset.id`), true);
  await page.key('a', 4);
  assert.equal((await s.model('/selection')).length, 20);
  const id = await page.js('document.activeElement.dataset.id');
  await page.key('Enter');
  await s.shown(`form/sale.order/${id}`);
  s.clean();
});

test('table: the headings stand on one line, with and without a button', async () => {
  await s.visit('list/sale.order');
  const middles = await s.page.js(`[...document.querySelectorAll('m-data-table thead th')].filter(c => c.offsetParent && c.textContent.trim()).map(c => {
    const words = document.createRange();
    words.selectNodeContents(document.createTreeWalker(c, NodeFilter.SHOW_TEXT, n => n.data.trim() ? 1 : 3).nextNode());
    const {top, bottom} = words.getBoundingClientRect();
    return (top + bottom) / 2;
  })`);
  assert.ok(middles.length > 4 && Math.max(...middles) - Math.min(...middles) <= 1, String(middles));
  s.clean();
});

test('table: shift-click takes the rows between, the bulk action sends the ids', async () => {
  await s.visit('list/sale.order?facets=quote');
  const {page} = s;
  const ids = await page.js(`[...document.querySelectorAll('tr[data-id]')].map(r => r.dataset.id)`);
  await page.click(`tr[data-id="${ids[0]}"] input`);
  await page.click(`tr[data-id="${ids[3]}"] input`, 8);
  assert.deepEqual(await s.model('/selection'), ids.slice(0, 4));
  await page.click('[data-a2ui-id="bulk"] button');
  await page.wait(`document.querySelector('.m-toast')?.textContent.includes('4건')`);
  assert.deepEqual(s.sent('record.action').at(-1).context.ids, ids.slice(0, 4));
  s.clean();
});

test('table: groups open and close, sums stay under their column', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.js(`(() => { const e = document.querySelector('[data-group]'); e.value = 'owner'; e.dispatchEvent(new Event('change', {bubbles: true})); })()`);
  await page.wait(`document.querySelector('.m-group-row')`);
  assert.equal(await s.count('tr[data-id]'), 0);
  await page.click('button[data-group="김서연"]');
  await page.wait(`document.querySelectorAll('tr[data-id]').length === 19`);
  assert.deepEqual(queries().at(-1).open, ['김서연']);
  const [sum, cell] = await page.js(`[document.querySelector('.m-group-row td:last-child'), document.querySelector('tr[data-id] td:last-child')].map(e => e.getBoundingClientRect().right)`);
  assert.equal(sum, cell);
  s.clean();
});

test('table: a sum stays under its column where others are hidden for want of room', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  const edges = () => page.js(`[document.querySelector('.m-totals-row td:last-child'), document.querySelector('tr[data-id] td:last-child')].map(e => e.getBoundingClientRect().right)`);
  const [wide, wideCell] = await edges();
  assert.equal(wide, wideCell);
  await page.size(1024, 800);
  assert.ok(await page.js(`[...document.querySelectorAll('.m-hide-narrow')].every(e => !e.offsetParent)`));
  const [sum, cell] = await edges();
  await page.size(1280, 860);
  assert.equal(sum, cell);
  s.clean();
});

test('table: on a telephone the total does not look like one more group', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.js(`(() => { const e = document.querySelector('[data-group]'); e.value = 'owner'; e.dispatchEvent(new Event('change', {bubbles: true})); })()`);
  await page.wait(`document.querySelector('.m-group-row')`);
  await page.size(390, 780);
  const [group, total] = await page.js(`['.m-group-row', '.m-totals-row'].map(q => getComputedStyle(document.querySelector(q)).backgroundColor)`);
  assert.notEqual(group, total);
  assert.equal(await page.js(`getComputedStyle(document.querySelector('.m-totals-row')).borderTopWidth`), '1px');
  // A sum says what it is only beside another one that is shown too.
  const named = () => page.js(`getComputedStyle(document.querySelector('.m-totals-row .m-num'), '::before').content !== 'none'`);
  await page.js(`document.querySelector('.m-totals-row').insertAdjacentHTML('beforeend', '<td class="m-num m-hide-narrow" id="extra" data-label="이익">1</td>')`);
  assert.equal(await named(), false);
  await page.js(`document.querySelector('#extra').classList.remove('m-hide-narrow')`);
  assert.equal(await named(), true);
  await page.js(`document.querySelector('#extra').remove()`);
  await page.size(1280, 860);
  s.clean();
});

test('table: on a telephone the unit stands behind its number, and not where there is none', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  s.mock.app.record_action = () => [create('dialog', [
    {id: 'root', component: 'Dialog', title: '재고', child: 'table', actions: [], onClose: {event: {name: 'dialog.close'}}},
    {id: 'table', component: 'DataTable', rows: at('/rows'), columns: [{field: 'name', label: '상품'},
      {field: 'there', label: '보유', type: 'number'}, {field: 'unit', label: '단위', unitOf: 'there'}]},
  ], {rows: [{id: '1', cells: {name: '테이프', there: '26', unit: '롤'}}, {id: '2', cells: {name: '상자', there: '', unit: '개'}}]})];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('dialog[open] tr[data-id]')`);
  const shown = () => page.js(`[...document.querySelectorAll('dialog tr[data-id]')].map(r => r.innerText.replace(/\\s+/g, ' ').trim())`);
  assert.deepEqual(await shown(), ['테이프 26 롤', '상자 개']);
  assert.equal(await page.js(`document.querySelector('dialog .m-unit').offsetParent`), null, 'it has its own column');
  await page.size(390, 780);
  assert.deepEqual(await shown(), ['테이프 26롤', '상자']);
  assert.ok(await page.js(`document.querySelector('dialog .m-unit').closest('td').dataset.field === 'there'`));
  await page.size(1280, 860);
  s.clean();
});

test('lines: on a telephone debit and credit stand on the first line and say which they are', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  s.mock.app.record_action = () => [create('dialog', [
    {id: 'root', component: 'Dialog', title: '분개', child: 'lines', actions: [], onClose: {event: {name: 'dialog.close'}}},
    {id: 'lines', component: 'LineItems', lines: at('/lines'), titleField: 'note', readonly: true, columns: [{field: 'account', label: '계정과목'}, {field: 'note', label: '내용'},
      {field: 'debit', label: '차변', kind: 'money'}, {field: 'credit', label: '대변', kind: 'money'}]},
  ], {lines: [{id: '1', cells: {account: '상품', note: '출고', debit: '', credit: '500'}}, {id: '2', cells: {account: '원가', note: '출고', debit: '500', credit: ''}}]})];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('dialog[open] tr[data-row]')`);
  await page.size(390, 780);
  const amounts = await page.js(`[...document.querySelectorAll('dialog tr[data-row]')].map(row => {
    const [name, cell] = [row.cells[0], [...row.cells].find(c => c.innerText.trim() === '500')];
    const [a, b] = [name, cell].map(e => e.getBoundingClientRect());
    return {label: getComputedStyle(cell, '::before').display !== 'none' && cell.dataset.label, beside: Math.abs(a.top - b.top) < 6, end: Math.round(b.right)};
  })`);
  await page.size(1280, 860);
  assert.deepEqual(amounts.map(a => [a.label, a.beside]), [['대변', true], ['차변', true]]);
  assert.equal(amounts[0].end, amounts[1].end);
  s.clean();
});

test('lines: a state in a table to read has the mark of the lists', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  const options = [{value: 'open', label: '준비됨', tone: 'info'}, {value: 'done', label: '완료', tone: 'good'}];
  s.mock.app.record_action = () => [create('dialog', [
    {id: 'root', component: 'Dialog', title: '입고', child: 'lines', actions: [], onClose: {event: {name: 'dialog.close'}}},
    {id: 'lines', component: 'LineItems', lines: at('/lines'), titleField: 'name', readonly: true, columns: [{field: 'name', label: '번호'},
      {field: 'state', label: '상태', kind: 'select', options}]},
  ], {lines: [{id: '1', cells: {name: 'IN-1', state: 'done'}}, {id: '2', cells: {name: 'IN-2', state: ''}}]})];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('dialog[open] tr[data-row]')`);
  assert.deepEqual(await page.js(`[...document.querySelectorAll('dialog .m-badge')].map(b => [b.textContent.trim(), b.dataset.tone])`), [['완료', 'good']]);
  s.clean();
});

test('filter: typing waits for a pause, keeps the focus, and an empty result says what to do', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.click('.m-search input');
  for (const c of ['누', '리', '테']) await page.type(c);
  assert.equal(queries().length, 0);
  await s.page.wait(`document.querySelectorAll('tr[data-id]').length === 8`);
  assert.equal(queries().length, 1);
  assert.ok(await s.focused('.m-search input'));
  await page.click('[data-facet="quote"]');
  await s.settled();
  assert.deepEqual(queries().at(-1).facets, ['quote']);
  await page.click('.m-search input');
  await page.type('zzz');
  await page.key('Enter');
  await page.wait(`document.querySelector('m-data-table .m-empty')`);
  assert.match(await s.text('m-data-table .m-empty'), /새 견적/);
  await page.click('[data-clear]');
  await page.wait(`document.querySelectorAll('tr[data-id]').length === 20`);
  s.clean();
});

test('table: a failed query says so and can be repeated', async () => {
  await s.visit('list/sale.order');
  s.mock.failures.push(400);
  await s.page.click('[data-sort="partner"]');
  await s.page.wait(`document.querySelector('.m-inline-error')`);
  await s.page.click('.m-inline-error button');
  await s.page.wait(`!document.querySelector('.m-inline-error') && document.querySelectorAll('tr[data-id]').length === 20`);
  s.clean(/Failed to load resource/);
});

const lane = id => `[data-column="${id}"]`;
const cards = id => s.page.js(`[...document.querySelectorAll('${lane(id)} .m-card')].map(c => c.dataset.id)`);

test('filter bar: the conditions stand beside the search or have a row of their own, all together', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  const look = () => page.js(`(() => {
    const box = e => e.getBoundingClientRect();
    const facets = [...document.querySelectorAll('.m-facet')];
    return {beside: box(document.querySelector('.m-facet-row')).x > box(document.querySelector('.m-search')).right,
      rows: new Set(facets.map(f => Math.round(box(f).y))).size};
  })()`);
  assert.deepEqual(await look(), {beside: true, rows: 1});
  await page.js(`(model => model.set('/facets', Array.from({length: 9}, (_, i) => ({id: 'f' + i, label: '조건 이름 ' + i, group: String(i)}))))(
    document.querySelector('a2ui-surface[data-surface-id="main"]').surface.dataModel)`);
  await page.sleep(60);
  assert.deepEqual(await look(), {beside: false, rows: 1});
  assert.ok(await page.js(`(b => b('[data-clear]').y < b('.m-facet-row').y)(e => document.querySelector(e).getBoundingClientRect())`), 'no row for one button');
  await page.size(1000);
  await page.sleep(60);
  assert.ok(await page.js(`(b => b.scrollWidth <= b.clientWidth)(document.querySelector('.m-filter'))`), 'nothing sticks out');
  assert.equal(await page.js(`(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector('.m-filter-end label span')); return r.getClientRects().length; })()`), 1, 'a word in one piece');
  await page.size(1700);
  await page.sleep(60);
  assert.deepEqual(await look(), {beside: true, rows: 1});
  await page.size(1280);
  s.clean();
});

test('filter bar: on a telephone the conditions fade out where there are more', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.size(390, 780);
  await page.js(`(model => model.set('/facets', Array.from({length: 9}, (_, i) => ({id: 'f' + i, label: '조건 ' + i, group: String(i)}))))(
    document.querySelector('a2ui-surface[data-surface-id="main"]').surface.dataModel)`);
  const row = `document.querySelector('.m-facet-row')`;
  const ends = () => page.js(`['data-before', 'data-after'].map(it => ${row}.hasAttribute(it))`);
  await page.wait(`${row}.hasAttribute('data-after')`);
  assert.deepEqual(await ends(), [false, true]);
  assert.match(await page.js(`getComputedStyle(${row}).maskImage`), /gradient/);
  await page.js(`${row}.scrollLeft = 40`);
  await page.sleep(60);
  assert.deepEqual(await ends(), [true, true]);
  await page.js(`${row}.scrollLeft = 9999`);
  await page.sleep(60);
  assert.deepEqual(await ends(), [true, false]);
  await page.size(1280);
  s.clean();
});

test('board: a card is dragged to a place between two others', async () => {
  await s.visit('list/crm.lead');
  const {page} = s;
  const from = await page.center('.m-card[data-id="34"]');
  const box = await page.js(`(() => { const b = document.querySelector('.m-card[data-id="37"]').getBoundingClientRect(); return [b.x + 60, b.y + 8]; })()`);
  await page.mouse('mousePressed', from);
  await page.mouse('mouseMoved', [from[0] + 20, from[1] + 5]);
  await page.mouse('mouseMoved', box);
  await page.sleep(60);
  assert.equal(await s.count('.m-ghost'), 1);
  await page.mouse('mouseReleased', box);
  await s.settled();
  assert.deepEqual(s.sent('board.move').map(a => a.context), [{list: 'crm.lead', id: '34', from: 'new', to: 'qualified', after: '33'}]);
  assert.deepEqual(await cards('qualified'), ['33', '34', '37']);
  assert.equal(s.sent('list.open').length, 0, 'the release of a drag does not open the card');
  assert.equal(await s.count('.m-ghost'), 0);
  s.clean();
});

for (const width of [1280, 1000]) test(`board: every column of a sales board has room at ${width}, and a folded one takes a card too`, async () => {
  await s.visit('list/crm.lead');
  const {page} = s;
  await page.size(width);
  await page.js(`(model => { const columns = model.get('/columns'); model.set('/columns', [...columns.slice(0, -2), {id: 'talks', label: '협상', count: 0, cards: []},
    {...columns.at(-2), folded: true, cards: []}, columns.at(-1)]); })(document.querySelector('a2ui-surface[data-surface-id="main"]').surface.dataModel)`);
  await page.wait(`document.querySelectorAll('.m-lane-folded').length === 2`);
  assert.ok(await page.js(`(b => b.scrollWidth <= b.clientWidth)(document.querySelector('.m-board'))`));
  const from = await page.center('.m-card[data-id="34"]');
  const to = await page.center('.m-lane-folded[data-column="lost"]');
  await page.mouse('mousePressed', from);
  await page.mouse('mouseMoved', [from[0] + 20, from[1] + 5]);
  await page.mouse('mouseMoved', to);
  await page.sleep(60);
  assert.equal(await s.count('.m-lane-folded[data-target]'), 1);
  await page.mouse('mouseReleased', to);
  await s.settled();
  assert.deepEqual(s.sent('board.move').map(a => a.context), [{list: 'crm.lead', id: '34', from: 'new', to: 'lost', after: ''}]);
  assert.match(await s.text('.m-lane-folded[data-column="lost"]'), /^실주1/);
  assert.ok(await s.count('.m-lane-folded[data-column="lost"]'), 'the drop does not press the button');
  await page.size(1280);
  s.clean();
});

test('board: Escape cancels a drag', async () => {
  await s.visit('list/crm.lead');
  const {page} = s;
  const from = await page.center('.m-card[data-id="34"]');
  await page.mouse('mousePressed', from);
  await page.mouse('mouseMoved', [from[0] + 300, from[1]]);
  await page.key('Escape');
  await page.mouse('mouseReleased', [from[0] + 300, from[1]]);
  assert.equal(s.sent('board.move').length, 0);
  assert.equal(await s.count('.m-ghost, .m-drop-end, [data-before]'), 0);
  s.clean();
});

test('board: a card is moved with the keyboard and announced', async () => {
  await s.visit('list/crm.lead');
  const {page} = s;
  await page.js(`document.querySelector('.m-card[data-id="34"]').focus()`);
  await page.key(' ');
  assert.match(await s.text('m-board [aria-live]'), /집음/);
  await page.key('ArrowRight');
  await page.key('ArrowDown');
  await page.key(' ');
  await s.settled();
  assert.deepEqual(s.sent('board.move').at(-1).context, {list: 'crm.lead', id: '34', from: 'new', to: 'qualified', after: '33'});
  assert.ok(await s.focused('.m-card[data-id="34"]'), 'focus stays on the moved card');
  await page.key(' ');
  await page.key('ArrowLeft');
  await page.key('Escape');
  assert.deepEqual(await cards('qualified'), ['33', '34', '37']);
  assert.equal(s.sent('board.move').length, 1);
  await page.key('Enter');
  await s.shown('form/crm.lead/34');
  s.clean();
});

test('board: the menu moves without dragging, a refused move goes back', async () => {
  await s.visit('list/crm.lead');
  const {page} = s;
  await page.click('.m-card-slot:has([data-id="36"]) .m-card-move');
  await page.click('.m-move-menu [data-to="won"]');
  await page.wait(`document.querySelector('.m-toast')`);
  await s.settled();
  assert.deepEqual(await cards('new'), ['34', '35', '36']);
  assert.match(await s.text('m-board [aria-live]'), /돌렸습니다/);
  s.clean();
});

test('chart: arrow keys read the values, Enter selects, a table shows all', async () => {
  await s.visit('report');
  const {page} = s;
  await page.wait(`document.querySelector('[data-a2ui-id="c2"] .m-plot')`); // it is drawn once its width is known
  await page.js(`document.querySelector('[data-a2ui-id="c2"] .m-plot').focus()`);
  await page.key('ArrowRight');
  await page.key('ArrowRight');
  assert.match(await s.text('[data-a2ui-id="c2"] .m-reading'), /^8월김서연 ₩6,700,000/);
  await page.key('Enter');
  await s.settled();
  // The chart has three series, and the band stands for all of them.
  assert.deepEqual(queries().at(-1), {list: 'sale.order', category: '8월', series: ''});
  await page.click('[data-a2ui-id="c1"] [data-as-table]');
  assert.equal(await s.count('[data-a2ui-id="c1"] tbody tr'), 6);
  s.clean();
});

test('a bar chart keeps all names, however long and however narrow it is', async () => {
  const {page} = s;
  const names = () => page.js(`[...document.querySelectorAll('.m-chart .m-row-name')].map(e => e.textContent.trim())`);
  const labels = EXAMPLE_NAMES.map(name => name.label);
  for (const width of [360, 1280]) {
    await page.size(width, 800);
    await s.visit('gallery/ChartNames');
    await page.wait(`document.querySelector('.m-chart .m-rows')`);
    assert.deepEqual(await names(), labels);
    const cut = `[...document.querySelectorAll('.m-row-name, .m-rows .m-num')].filter(e => e.scrollWidth > e.clientWidth + 1).length`;
    assert.equal(await page.js(cut), 0);
    assert.equal(await page.js(OVERFLOW), '');
  }
  await page.click('.m-rows li:nth-child(2) button');
  await s.settled();
  assert.equal(s.mock.actions().at(-1).context.category, EXAMPLE_NAMES[1].id);
  s.clean();
});

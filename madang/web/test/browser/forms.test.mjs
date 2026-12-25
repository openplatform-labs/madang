import assert from 'node:assert/strict';
import {test} from 'node:test';
import {EXAMPLES} from '../fixtures/examples.mjs';
import {at, create, put} from '../fixtures/messages.mjs';
import {session} from '../open.mjs';

const s = session();
const cell = (row, field) => `[data-row="${row}"] [data-cell="${field}"]`;
const lines = () => s.model('/draft/line_ids');
const changes = () => s.sent('form.change').map(a => a.context);

async function edit() {
  await s.visit('form/sale.order/12');
  await s.page.click('[data-a2ui-id="edit"] button');
  await s.page.wait(`document.querySelector('.m-lines[data-editable]')`);
  await s.settled();
}

test('lines: a new quantity is recalculated by the server while typing goes on in the next cell', async () => {
  await edit();
  const {page} = s;
  s.mock.delay = 250;
  await page.click(cell('1202', 'qty'));
  await page.type('20');
  await page.key('Tab');
  assert.ok(await s.focused(cell('1202', 'price')));
  await page.type('1000');
  await page.wait(`document.querySelector('#progress').hidden`);
  assert.equal(await s.value(cell('1202', 'price')), '1000', 'the answer to the first change must not touch the cell being typed in');
  assert.ok(await s.focused(cell('1202', 'price')));
  assert.equal(await s.value(cell('1202', 'qty')), '20');
  await page.key('Tab');
  await s.settled();
  assert.equal(await s.text('[data-row="1202"] td.m-num .m-cell-text'), '20,000');
  assert.equal((await lines())[1].cells.price, '1000');
  assert.deepEqual(changes(), [{model: 'sale.order', id: '12', field: 'qty', row: '1202', op: 'set'}, {model: 'sale.order', id: '12', field: 'price', row: '1202', op: 'set'}]);
  assert.match(await s.text('m-totals'), /₩352,000/);
  s.clean();
});

test('form: Enter goes from box to box, over a date in one step', async () => {
  await edit();
  const {page} = s;
  await page.click('m-record-picker input');
  await page.key('Escape'); // the hits
  const trail = [];
  for (let i = 0; i < 5; i++) {
    await page.key('Enter');
    trail.push(await page.js(`document.activeElement.type`));
  }
  // A text of several lines keeps the key for itself.
  assert.deepEqual(trail, ['date', 'select-one', 'text', 'textarea', 'textarea']);
  s.clean();
});

test('lines: the server may send single cells and a form error instead of all lines', async () => {
  await edit();
  const {page} = s;
  s.mock.app.form_change = () => [
    {version: '1.0', updateDataModel: {surfaceId: 'main', path: '/draft/line_ids/1/cells/subtotal', value: '777'}},
    {version: '1.0', updateDataModel: {surfaceId: 'main', path: '/errors/line_ids', value: '한도를 넘었습니다.'}},
  ];
  await page.click(cell('1202', 'qty'));
  await page.type('5');
  await page.key('Tab');
  await page.type('90');
  await s.settled();
  assert.equal(await s.text('[data-row="1202"] td.m-num .m-cell-text'), '777');
  assert.equal(await s.value(cell('1202', 'price')), '90');
  assert.match(await s.text('m-line-items > .m-error'), /한도/);
  s.clean();
});

test('lines: add with Enter, pick a product, reorder and remove with the keyboard', async () => {
  await edit();
  const {page} = s;
  await page.click(cell('1203', 'qty'));
  await page.key('Enter'); // the next line is a note without that field: its first cell takes the focus
  assert.ok(await s.focused(cell('1204', 'name')));
  await page.key('Enter');
  await s.settled();
  assert.equal((await lines()).length, 5);
  const added = (await lines()).at(-1).id;
  assert.match(added, /^new_/);
  assert.ok(await s.focused(`${cell(added, 'product_id')} input`));
  await page.type('접이식');
  await page.wait(`document.querySelector('.m-hit')`);
  await page.key('Enter');
  await s.settled();
  assert.equal((await lines()).at(-1).cells.product_id.id, '45');
  assert.equal((await lines()).at(-1).cells.price, '224000', 'the price came from the server');
  assert.ok(await s.focused(`${cell(added, 'product_id')} input`));
  await page.key('ArrowUp', 1);
  await s.settled();
  assert.equal((await lines()).at(-2).id, added);
  await page.js(`document.querySelector('[data-row="${added}"] .m-handle').focus()`);
  await page.key('ArrowUp');
  await s.settled();
  assert.equal((await lines())[2].id, added);
  assert.ok(await s.focused(`[data-row="${added}"] .m-handle`));
  await page.click(`[data-row="${added}"] [data-remove]`);
  await s.settled();
  assert.deepEqual((await lines()).map(l => l.id), ['1201', '1202', '1203', '1204']);
  assert.ok(await s.focused('[data-row="1203"] [data-remove]'), 'focus moves to the line that took the place');
  assert.deepEqual(changes().map(c => c.op), ['add', 'set', 'move', 'move', 'remove']);
  s.clean();
});

test('lines: drag by the handle, section and note rows', async () => {
  await edit();
  const {page} = s;
  await page.click('[data-add="section"]');
  await page.type('2층');
  await page.key('Tab');
  await s.settled();
  assert.deepEqual((await lines()).at(-1).cells, {name: '2층'});
  const from = await page.center('[data-row="1204"] .m-handle');
  const to = await page.js(`(() => { const b = document.querySelector('[data-row="1202"]').getBoundingClientRect(); return [b.x + 20, b.y + 4]; })()`);
  await page.mouse('mousePressed', from);
  await page.mouse('mouseMoved', [from[0], from[1] - 20]);
  await page.mouse('mouseMoved', to);
  await page.sleep(60);
  await page.mouse('mouseReleased', to);
  await s.settled();
  assert.deepEqual((await lines()).slice(0, 3).map(l => l.id), ['1201', '1204', '1202']);
  s.clean();
});

test('lines: a finger drags a line by its handle on a phone', async () => {
  const {page} = s;
  await page.size(360, 780);
  await s.visit('gallery/LineItems');
  const from = await page.center('[data-row="104"] .m-handle');
  const to = await page.js(`(() => { const b = document.querySelector('[data-row="102"]').getBoundingClientRect(); return [b.x + 12, b.y + 6]; })()`);
  const touch = (type, points) => page.send('Input.dispatchTouchEvent', {type, touchPoints: points.map(([x, y]) => ({x, y}))});
  await touch('touchStart', [from]);
  await touch('touchMove', [[from[0], from[1] - 30]]);
  await touch('touchMove', [to]);
  await page.sleep(60);
  await touch('touchEnd', []);
  await s.settled();
  await page.size(1280);
  assert.deepEqual((await lines()).map(l => l.id), ['101', '104', '102', '103']);
  s.clean();
});

test('numbers: grouped when resting, raw while editing, nonsense is kept and explained', async () => {
  await edit();
  const {page} = s;
  assert.equal(await s.value(cell('1202', 'price')), '250,000');
  await page.click(cell('1202', 'price'));
  assert.equal(await s.value(cell('1202', 'price')), '250000');
  await page.type('12a');
  await page.key('Tab');
  await s.settled();
  assert.equal(await s.value(cell('1202', 'price')), '12a');
  assert.equal(await page.js(`document.querySelector('${cell('1202', 'price')}').getAttribute('aria-invalid')`), 'true');
  await page.click('m-input-field[data-a2ui-id="discount"] input');
  await page.type('120');
  await page.key('Enter');
  await page.wait(`document.querySelector('m-input-field[data-a2ui-id="discount"] .m-error')`);
  assert.match(await s.text('m-input-field[data-a2ui-id="discount"] .m-error'), /0에서 100/);
  s.clean();
});

test('record picker: says that there is more than it shows, and takes a whole name at once', async () => {
  await s.visit('form/sale.order/new');
  const {page} = s;
  const input = 'm-record-picker[data-a2ui-id="partner"] input';
  await page.click(input);
  await page.wait(`document.querySelectorAll('.m-hit').length > 2`);
  assert.equal(await s.count('.m-hits-more'), 0, 'these are all');
  s.mock.app.data.manyPartners = true;
  await page.type('지점');
  await page.wait(`document.querySelector('.m-hits-more')`);
  assert.equal(await s.count('.m-hit'), 12);
  assert.match(await s.text('.m-hits-more'), /이름을 적어/);
  // Enter comes with the last letter, as from a scanner, when there are several hits but one of them is meant.
  await page.js(`document.querySelector('${input}').select()`);
  await page.type('지점 1');
  await page.key('Enter');
  await page.wait(`document.querySelector('${input}').value === '지점 1' && !document.querySelector('.m-hit')`);
  await s.settled();
  assert.equal((await s.model('/draft/partner_id')).label, '지점 1');
  s.clean();
});

test('record picker: arrows, Tab takes the hit, Escape restores, clearing empties', async () => {
  await s.visit('form/sale.order/new');
  const {page} = s;
  const input = 'm-record-picker[data-a2ui-id="partner"] input';
  await page.click(input);
  await page.wait(`document.querySelectorAll('.m-hit').length > 2`);
  await page.key('ArrowDown');
  assert.equal(await page.js(`document.getElementById(document.activeElement.getAttribute('aria-activedescendant')).textContent.trim().startsWith('한빛상사')`), true);
  await page.type('누리');
  await page.wait(`document.querySelectorAll('.m-hit').length === 2`);
  await page.key('Tab');
  await s.settled();
  assert.equal((await s.model('/draft/partner_id')).label, '누리테크');
  assert.equal(await s.value(input), '누리테크');
  await page.click(input);
  await page.type('아무개');
  await page.key('Escape');
  await page.key('Tab');
  assert.equal(await s.value(input), '누리테크', 'text that names no record is not kept');
  assert.equal(changes().length, 1);
  await page.js(`document.querySelector('${input}').select()`);
  await page.key('Backspace');
  await page.key('Tab');
  await s.settled();
  assert.deepEqual(await s.model('/draft/partner_id'), {id: '', label: ''});
  s.clean();
});

test('record picker: many records become chips that Backspace removes', async () => {
  await s.visit('gallery/RecordPicker');
  const {page} = s;
  const input = '[data-a2ui-id="tags"] input';
  await page.click(input);
  await page.type('선입');
  // The list that opened with the click may still be there.
  await page.wait(`document.querySelectorAll('.m-hit').length === 1`);
  await page.key('Enter');
  assert.deepEqual((await s.model('/draft/tag_ids')).map(t => t.label), ['우수 고객', '선입금']);
  assert.equal(await s.value(input), '');
  await page.key('Backspace');
  assert.deepEqual((await s.model('/draft/tag_ids')).map(t => t.label), ['우수 고객']);
  s.clean();
});

test('saving: errors are shown where they are, then Ctrl+S stores and shows the document', async () => {
  await s.visit('form/sale.order/new');
  const {page} = s;
  assert.equal(await s.count('.m-actions'), 0, 'no action bar before the first change');
  await page.click('[data-add="item"]');
  await s.settled();
  await page.key('s', 4);
  await page.wait(`document.querySelector('m-notice .m-notice-box')`);
  await s.settled();
  assert.equal(await s.count('[aria-invalid="true"]'), 2);
  assert.ok(await s.focused('m-record-picker[data-a2ui-id="partner"] input'));
  await page.type('한빛');
  await page.wait(`document.querySelectorAll('.m-hit').length === 1`);
  await page.key('Enter');
  await s.settled(); // the message at the field goes away, and what is below moves up
  await page.click('.m-lines m-record-input input');
  await page.type('회의용 의자');
  await page.wait(`document.querySelectorAll('.m-hit').length === 1`);
  await page.key('Enter');
  await s.settled();
  await page.key('s', 2);
  await s.shown('form/sale.order/58');
  assert.match(await s.text('m-page-header'), /S00058.*₩70,400/);
  assert.equal(s.mock.app.order('58').partner, '한빛상사');
  assert.equal(s.sent('form.save').length, 2);
  s.clean();
});

test('a form starts at its first field, also when it is opened from the menu of a narrow screen', async () => {
  const {page} = s;
  await page.size(560, 800);
  await s.visit('form/sale.order/12');
  await page.click('.m-more > button');
  await page.click('.m-more-menu [data-a2ui-id="edit"] button');
  await page.wait(`document.querySelector('.m-lines[data-editable]')`);
  await s.settled();
  assert.ok(await s.focused('m-record-picker[data-a2ui-id="partner"] input'));
  await page.size(1280);
  s.clean();
});

test('saving with keys keeps the place: a refusal finds the cursor where it was, the saved page has the focus', async () => {
  await edit();
  const {page, mock} = s;
  const note = 'm-input-field[data-a2ui-id="note"] textarea';
  await page.click(note);
  await page.type('바뀐 ');
  mock.app.form_save = () => [put('main', '/errors', {_form: '다른 사람이 먼저 고쳤습니다.'})];
  await page.key('s', 4);
  await page.wait(`document.querySelector('m-notice .m-notice-box')`);
  assert.ok(await s.focused(note));
  delete mock.app.form_save;
  await page.key('s', 4);
  await page.wait(`!document.querySelector('m-action-bar .m-actions')`);
  await s.settled();
  assert.equal(await page.js(`document.querySelector('[data-slot="main"]').contains(document.activeElement)`), true);
  s.clean();
});

test('an answer that the server refuses in a dialog has the focus, a table too', async () => {
  await s.visit('form/sale.order/12');
  const {page, mock} = s;
  const {components} = EXAMPLES.Dialog.createSurface;
  const own = components.filter(c => !['root', 'body'].includes(c.id));
  const columns = [{field: 'item', label: '품목', kind: 'text'}, {field: 'qty', label: '수량', kind: 'number', digits: 0}];
  mock.app.record_action = () => [create('dialog', [
    {...components.find(c => c.id === 'root'), child: 'body'}, ...own,
    {id: 'body', component: 'Column', children: ['word', 'day', 'rows']},
    {id: 'word', component: 'InputField', label: '남길 말', value: at('/answers/word'), error: at('/errors/word')},
    {id: 'day', component: 'InputField', label: '새 날짜', kind: 'date', value: at('/answers/day'), error: at('/errors/day')},
    {id: 'rows', component: 'LineItems', columns, lines: at('/answers/rows'), titleField: 'item', canAdd: false, canRemove: false, canReorder: false, error: at('/errors/rows')},
  ], {errors: {}, answers: {word: '', day: '', rows: [{id: '1', cells: {item: '의자', qty: '3'}}]}}, {sendDataModel: true})];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('dialog[open]')`);
  for (const [name, wanted] of [['day', '[data-a2ui-id="day"] input'], ['rows', cell('1', 'item')]]) {
    mock.app.dialog_submit = () => [put('dialog', '/errors', {[name]: '다시 고르십시오.'})];
    await page.click('dialog[open] .m-button-primary');
    await s.settled();
    await page.wait(`document.activeElement?.matches(${JSON.stringify(wanted)})`);
  }
  s.clean();
});

test('a form to fill in starts at its first field', async () => {
  await edit();
  assert.ok(await s.focused('m-record-picker[data-a2ui-id="partner"] input'));
  s.clean();
});

test('Ctrl+S saves while the Korean keyboard is on', async () => {
  await edit();
  const {page} = s;
  await page.click('m-input-field[data-a2ui-id="note"] textarea');
  await page.type('새 메모 ');
  await page.wait(`document.querySelector('.m-actions')`);
  // What a browser reports for Ctrl+S then.
  await page.send('Input.dispatchKeyEvent', {type: 'rawKeyDown', key: 'ㄴ', code: 'KeyS', windowsVirtualKeyCode: 229, modifiers: 2});
  await page.wait(`!document.querySelector('.m-actions')`);
  assert.equal(s.sent('form.save').length, 1);
  s.clean();
});

test('saving over a newer version is refused and keeps the text', async () => {
  await edit();
  await s.page.click('m-input-field[data-a2ui-id="note"] textarea');
  await s.page.type('새 메모 ');
  s.mock.app.order('12').seq = 5;
  await s.page.click('[data-a2ui-id="save"] button');
  await s.page.wait(`document.querySelector('m-notice .m-notice-box')`);
  assert.match(await s.text('m-notice'), /다른 사람이/);
  assert.match(await s.value('m-input-field[data-a2ui-id="note"] textarea'), /새 메모/);
  s.clean();
});

test('a note is posted and the box is emptied only then', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  await page.click('.m-post textarea');
  await page.type('내일 다시 전화');
  s.mock.failures.push(400);
  await page.click('.m-post button');
  await page.wait(`document.querySelector('.m-post .m-error')`);
  assert.equal(await s.value('.m-post textarea'), '내일 다시 전화');
  await page.click('.m-post button');
  await page.wait(`document.querySelector('.m-timeline li')?.textContent.includes('내일 다시 전화')`);
  await s.settled();
  assert.equal(await s.value('.m-post textarea'), '');
  s.clean(/Failed to load resource/);
});

test('a dangerous action asks first', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  await page.click('.m-more > button');
  await page.click('.m-more-menu .m-button-danger');
  await page.wait(`document.querySelector('dialog[open]')`);
  assert.deepEqual(await page.js(`[...document.querySelectorAll('dialog[open] footer button')].map(e => e.textContent)`), ['돌아가기', '취소하기']);
  await page.key('Escape');
  assert.equal(s.sent('record.action').length, 0);
  await page.click('.m-more > button');
  await page.click('.m-more-menu .m-button-danger');
  await page.click('dialog[open] .m-button-danger-solid');
  await page.wait(`document.querySelector('.m-track [data-state="off"]')`);
  s.clean();
});

test('a name in a table to read leads to its record, and among inputs it is an input', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  const link = await page.js(`document.querySelector('.m-lines tbody a').getAttribute('href')`);
  assert.match(link, /^#\/form\/product\.product\/\d+$/);
  await edit();
  assert.equal(await page.js(`document.querySelectorAll('.m-lines tbody a').length`), 0);
  s.clean();
});

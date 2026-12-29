import assert from 'node:assert/strict';
import {test} from 'node:test';
import {at, create} from '../fixtures/messages.mjs';
import {lineCell as cell, session} from './madang-browser.mjs';

const s = session();
const onto = (row, field) => s.page.wait(`document.activeElement?.matches(${JSON.stringify(cell(row, field))})`);
const rows = async () => {
  await s.settled();
  return s.mock.requests.findLast(r=>r.messages[0]?.action?.name==='form.change')?.metadata
    .a2uiRendererDataModel.surfaces.dialog.answers.rows ?? ROWS;
};
/** What a scanner does while no input has the focus. */
const scan = code => s.page.js(`[...${JSON.stringify(code)}, 'Enter'].map(key => (document.activeElement ?? document.body)
  .dispatchEvent(new KeyboardEvent('keydown', {key, bubbles: true, cancelable: true}))).at(-1)`);

const COLUMNS = [
  {field: 'item', label: '상품', readonly: true}, {field: 'lot', label: '로트', help: '받은 물건에 적힌 번호입니다.', placeholder: '예: L-1'},
  {field: 'qty', label: '수량', kind: 'number', digits: 2},
];
const ROWS = [
  {id: '1', cells: {item: '포장 상자', lot: '', qty: '30'}, readonly: ['lot'], fixed: true, codes: ['PCK-BX', '8801234567890']},
  {id: '2', cells: {item: '라벨', lot: '', qty: '4'}, codes: ['PCK-LBL']},
  {id: '3', cells: {item: '프린터', lot: 'LM-5', qty: ''}, readonly: ['lot'], fixed: true, single: true, codes: ['DEV-LM', 'LM-5']},
];

async function open() {
  await s.visit('form/sale.order/12');
  s.mock.app.form_change = () => [];
  s.mock.app.record_action = () => [create('dialog', [
    {id: 'root', component: 'Dialog', title: '처리한 수량', child: 'rows', actions: ['run'], onClose: {event: {name: 'dialog.close'}}},
    {id: 'run', component: 'ActionButton', label: '완료', variant: 'primary', action: {event: {name: 'dialog.submit', context: {}}}},
    {id: 'rows', component: 'LineItems', columns: COLUMNS, lines: at('/answers/rows'), titleField: 'item', onChange:{event:{name:'form.change',context:{lines:'rows'}}}, canAdd: false, canRemove: false, canReorder: false, canSplit: true},
  ], {answers: {rows: structuredClone(ROWS)}}, {sendDataModel: true})];
  await s.page.click('[data-a2ui-id="confirm"] button');
  await s.page.wait(`document.querySelector('dialog[open]')`);
}

test('a scanned code leads to its line, and the cell keeps its number', async () => {
  await open();
  const {page} = s;
  await onto('1', 'qty');
  await page.type('LM-5');
  await page.key('Enter');
  await onto('3', 'qty');
  assert.deepEqual((await rows()).map(r => r.cells.qty), ['30', '4', '1'], 'there is one of it');
  // A quantity and the next code end up in one cell.
  await page.type('28801234567890');
  await page.key('Enter');
  await onto('1', 'qty');
  assert.deepEqual((await rows()).map(r => r.cells.qty), ['30', '4', '2']);
  await page.type('pck-lbl');
  await page.key('Enter');
  await onto('2', 'lot'); // the lot is still missing there
  await page.type('L-77');
  await page.key('Enter');
  assert.equal((await rows())[1].cells.lot, 'L-77');
  assert.equal(s.sent('dialog.submit').length, 0);
  await s.clean();
});

test('a code of something else is said and is no quantity', async () => {
  await open();
  const {page} = s;
  await onto('1', 'qty');
  await page.type('8809999999999');
  await page.key('Enter');
  await page.wait(`/8809999999999.*없는 코드/.test(document.querySelector('dialog madang-lines [role="alert"]')?.textContent)`);
  assert.equal(await s.value(cell('1', 'qty')), '30');
  assert.equal((await rows())[0].cells.qty, '30');
  // The next one takes its place.
  await page.type('PCK-BX');
  await page.key('Enter');
  assert.equal(await s.count('dialog madang-lines [role="alert"]'), 0);
  assert.equal((await rows())[0].cells.qty, '30');
  await s.clean();
});

test('a scan while a button has the focus does not press it', async () => {
  await open();
  const {page} = s;
  await page.js(`document.querySelector('dialog button[data-primary]').focus()`);
  assert.equal(await scan('PCK-LBL'), false, 'the Enter of the scanner is used up');
  await onto('2', 'lot');
  assert.equal(s.sent('dialog.submit').length, 0);
  await s.clean();
});

test('a line is split into two of the same thing, and only the new one can go again', async () => {
  await open();
  const {page} = s;
  assert.equal(await s.count('[data-split]'), 1, 'not where the program has fixed the line');
  await page.click('[data-row="2"] [data-split]');
  const [, , split] = await rows();
  assert.deepEqual({...split, id: ''}, {id: '', of: '2', cells: {item: '라벨', lot: '', qty: ''}, codes: ['PCK-LBL']});
  await onto(split.id, 'lot');
  assert.equal(await s.count('[data-remove]'), 1);
  await page.click('[data-remove]');
  assert.equal((await rows()).length, 3);
  await s.clean();
});

test('Enter leads through what is missing to the button, which takes a second one', async () => {
  await open();
  const {page} = s;
  await page.click('[data-row="2"] [data-split]');
  const split = (await rows())[2].id;
  await page.type('L-9');
  await page.key('Enter');
  await onto(split, 'qty'); // the number of the new line comes before the next line
  await page.type('2');
  await page.key('Enter');
  await onto('3', 'qty');
  await page.type('1');
  await page.key('Enter');
  await page.wait(`document.activeElement?.matches('dialog button[data-primary]')`);
  assert.equal(s.sent('dialog.submit').length, 0);
  await page.key('Enter');
  await s.settled();
  assert.equal(s.sent('dialog.submit').length, 1);
  await s.clean();
});

test('columns explain themselves below the table and in their empty cells', async () => {
  await open();
  const lot = cell('2', 'lot');
  assert.equal(await s.page.js(`document.querySelector('${lot}').placeholder`), '예: L-1');
  assert.equal(await s.page.js(`document.getElementById(document.querySelector('${lot}').getAttribute('aria-describedby')).textContent`), '로트 받은 물건에 적힌 번호입니다.');
  await s.clean();
});

test('the command line opens what was scanned, with and without the cursor in it', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.click('.command cds-ng-search');
  await page.type('S00012');
  await page.key('Enter'); // long before there are hits
  await s.shown('form/sale.order/12');
  await s.visit('list/sale.order');
  await scan('S00012');
  await s.shown('form/sale.order/12');
  await scan('NOWHERE-1');
  await page.wait(`document.querySelector('.command-hits [role=status]')?.textContent.includes('NOWHERE-1')`);
  await page.type('S00012');
  await page.key('Enter');
  await s.shown('form/sale.order/12');
  await s.clean();
});

test('a picker takes the only record for a scanned code', async () => {
  await s.visit('form/sale.order/new');
  const {page} = s;
  const input = '[data-a2ui-id=partner] madang-record input';
  await page.click(input);
  await page.type('한빛');
  await page.key('Enter');
  await page.wait(`document.querySelector('${input}').value === '한빛상사'`);
  await s.settled();
  assert.equal(s.mock.requests.findLast(r=>r.messages[0]?.action?.name==='form.change').metadata.a2uiRendererDataModel.surfaces.main.draft.partner_id.label, '한빛상사');
  await s.clean();
});

/** What a scanner sends and a Korean input method makes of it. Letters are put together below the cursor; the first Enter
 *  only ends that and comes a second time. `pause`: milliseconds between two keys, whatever time this takes here. */
async function scanKorean(code, letters, pause = 5) {
  const {page} = s;
  let now = Date.now();
  const press = async (key, name, more = {}) => {
    const event = {key, code: name, timestamp: (now += pause) / 1000, ...more};
    await page.send('Input.dispatchKeyEvent', {type: 'rawKeyDown', windowsVirtualKeyCode: 229, ...event});
    await page.send('Input.dispatchKeyEvent', {type: 'keyUp', ...event});
  };
  let open = false;
  for (const [i, sign] of [...code].entries()) {
    const letter = letters[i];
    const name = /[A-Z]/.test(sign) ? `Key${sign}` : sign === '-' ? 'Minus' : `Digit${sign}`;
    await press(letter === sign ? sign : 'Process', name, {modifiers: /[A-Z]/.test(sign) ? 8 : 0});
    if (open && letter === sign) await page.type(letters[i - 1]);
    if (letter === sign) await page.type(letter);
    else await page.send('Input.imeSetComposition', {text: letter, selectionStart: 1, selectionEnd: 1});
    open = letter !== sign;
  }
  const ends = open ? [press('Process', 'Enter'), page.type(letters.at(-1))] : [];
  await Promise.all([...ends, press('Enter', 'Enter', {windowsVirtualKeyCode: 13})]);
}

test('a scan with the Korean input method on is the same scan', async () => {
  await open();
  const {page} = s;
  await onto('1', 'qty');
  await scanKorean('LM-5', 'ㅣㅡ-5');
  await onto('3', 'qty');
  assert.deepEqual((await rows()).map(r => r.cells.qty), ['30', '4', '1']);
  // A quantity stands before it, and the last letter is still open when the Enter comes.
  await page.type('2');
  await page.sleep(80);
  await scanKorean('PCK-LBL', 'ㅔㅊㅏ-ㅣㅠㅣ');
  await onto('2', 'lot');
  assert.deepEqual((await rows()).map(r => r.cells.qty), ['30', '4', '2']);
  // A number that is new to the table goes into the cell as it stands on the goods.
  await scanKorean('L26-A', 'ㅣ26-ㅁ');
  await onto('3', 'qty');
  assert.equal((await rows())[1].cells.lot, 'L26-A');
  assert.equal(s.sent('dialog.submit').length, 0);
  await s.clean();
});

test('what somebody writes in Korean stays Korean', async () => {
  await open();
  const {page} = s;
  await page.js(`document.querySelector('${cell('2', 'lot')}').focus()`);
  await scanKorean('L26-A', 'ㅣ26-ㅁ', 60);
  await page.sleep(100);
  assert.match((await rows())[1].cells.lot, /ㅣ26-ㅁ/);
  await s.clean();
});

test('the command line and pickers know a scan with the Korean input method on', async () => {
  await s.visit('list/sale.order');
  await s.page.click('.command cds-ng-search');
  await scanKorean('S00012', 'ㄴ00012');
  await s.shown('form/sale.order/12');
  // The cursor is nowhere, and there is no input method, but the keyboard is still the Korean one.
  await s.visit('list/sale.order');
  await s.page.js(`[['ㄴ', 'KeyS', true], ...[...'00012'].map(it => [it, 'Digit' + it, false]), ['Enter', 'Enter', false]].forEach(([key, code, shiftKey]) =>
    document.body.dispatchEvent(new KeyboardEvent('keydown', {key, code, shiftKey, bubbles: true, cancelable: true})))`);
  await s.shown('form/sale.order/12');
  await s.clean();
});

// From extensions/: node test/approval.mjs target/release/approval_program platform/assets [01|06|08|27 ...]
import assert from 'node:assert/strict';
import {mkdirSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {randomUUID} from 'node:crypto';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work} = await import('../platform/crates/madang/tests/running.mjs');

const FLAG = 'approval_required';
const CUSTOMER = '푸른고래섬 문구점';
const OTHER_CUSTOMER = '달팽이언덕 카페';

async function session(number, logins, act) {
  const password = randomUUID();
  const server = start(['--data', join(work, number, 'data'), '--demo'], {MADANG_ADMIN_PASSWORD: password});
  const pages = [];
  try {
    const address = await server.ready;
    const people = {};
    for (const login of logins) {
      const page = await launch(join(work, number, login));
      pages.push(page);
      const person = hands(page, address, join(work, number, login));
      await person.open();
      await person.signIn(login, password);
      await person.shown('home');
      people[login] = Object.assign(person, {page});
    }
    await act(people);
  } finally {
    await Promise.allSettled(pages.map(page => page.close()));
    server.child.kill('SIGTERM');
    await server.ended;
  }
}

async function openRow(person, words) {
  const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes(${JSON.stringify(words)}))?.dataset.id`);
  assert.ok(id, `Missing row: ${words}`);
  await person.click(`madang-table tr[data-id="${id}"] td:not(:has(input))`);
}

async function setFlag(person, enabled) {
  await person.visit('list/res.partner');
  await openRow(person, CUSTOMER);
  const id = await person.saved('res.partner');
  const place = `form/res.partner/${id}`;
  await person.press('edit');
  await person.fill({[FLAG]: enabled});
  await person.save();
  assert.equal(await person.saved('res.partner'), id);
  await person.visit('list/res.partner');
  await person.visit(place);
  await person.press('edit');
  const checked = await person.page.js(`document.querySelector('${person.at(FLAG)} input[type="checkbox"]')?.checked`);
  assert.equal(checked, enabled, 'the saved flag must survive reopening');
  await person.visit('list/res.partner');
}

async function readFlag(person, customer) {
  await person.visit('list/res.partner');
  await openRow(person, customer);
  await person.press('edit');
  return person.page.js(`document.querySelector('${person.at(FLAG)} input[type="checkbox"]')?.checked`);
}

async function quote(person, sent = false) {
  await person.visit('list/sale.quote');
  await person.press('new');
  await person.fill({partner_id: CUSTOMER});
  await person.addLine('line_ids', {product_id: 'PEN-HB', quantity: '12'});
  await person.save();
  const id = await person.saved('sale.order');
  if (sent) await person.press('run_send');
  return `form/sale.order/${id}`;
}

function deliveryLinks(person) {
  return person.page.js(`[...document.querySelectorAll('madang-flow a[href*="stock.transfer"]')].map(a => a.getAttribute('href'))`);
}

function orderDate(person) {
  return person.page.js(`readable([...document.querySelectorAll('madang-page-header .doc-facts div')].find(fact => readable(fact.querySelector('dt')) === '주문일')?.querySelector('dd'))`);
}

async function answer(person) {
  await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await person.settled();
}

async function invoice(seller, accountant, order, kind) {
  // The page may still show the order as it was before the delivery.
  await seller.visit('list/sale.order');
  await seller.visit(order);
  await seller.press('run_invoice');
  const id = await seller.saved('account.move');
  await seller.reads({kind, state: '초안'});
  await accountant.visit(`form/account.move/${id}`);
  await accountant.press('run_post');
  await accountant.reads({state: '전기됨'});
  return id;
}

const cases = {
  '01': () => session('01', ['approval_partner', 'manager', 'sales'], async ({approval_partner, manager, sales}) => {
    const location = await quote(sales);
    for (const actor of [approval_partner, manager]) {
      for (const enabled of [true, false]) {
        await setFlag(actor, enabled);
        assert.equal(await readFlag(actor, OTHER_CUSTOMER), false);
        await sales.visit('list/sale.quote');
        await sales.visit(location);
        await sales.reads({state: '견적 작성'});
        assert.equal(await sales.count(`${sales.at('approved_by_id')} a`), 0);
        assert.deepEqual(await deliveryLinks(sales), []);
      }
    }
  }),
  '06': () => session('06', ['manager', 'sales'], async ({manager, sales}) => {
    await setFlag(manager, true);
    for (const sent of [false, true]) {
      const location = await quote(sales, sent);
      await sales.press('run_confirm');
      assert.match(await sales.toast(), /승인이 필요/);
      await sales.visit(location);
      await sales.reads({state: sent ? '견적 보냄' : '견적 작성'});
      assert.deepEqual(await deliveryLinks(sales), []);
    }
  }),
  '08': () => session('08', ['manager', 'sales'], async ({manager, sales}) => {
    await setFlag(manager, true);
    for (const sent of [false, true]) {
      const location = await quote(sales, sent);
      await manager.visit(location);
      await manager.press('run_review_approval');
      assert.match(await manager.text('dialog[open]'), /대표 거래처/);
      await answer(manager);
      const fields = ['approved_by_id', 'approved_at', 'approved_partner_id', 'approved_total'];
      const before = await Promise.all(fields.map(name => manager.text(manager.at(name))));
      assert.ok(before.every(Boolean), 'approval details must be present');
      await sales.visit(location);
      await sales.press('run_confirm');
      await sales.reads({state: '주문'});
      assert.equal((await deliveryLinks(sales)).length, 1);
      await manager.visit('list/sale.order');
      await manager.visit(location);
      const after = await Promise.all(fields.map(name => manager.text(manager.at(name))));
      assert.deepEqual(after, before);
    }
  }),
  '27': () => session('27', ['manager', 'sales', 'stock', 'account'], async ({manager, sales, stock, account}) => {
    const location = await quote(sales);
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
    const originalDate = await orderDate(sales);
    assert.ok(originalDate, 'the initial confirmation date must be visible');
    const [outgoing] = await deliveryLinks(sales);
    assert.ok(outgoing);
    await stock.visit(outgoing.replace(/^#\//, ''));
    await stock.press('run_enter');
    const first = await stock.page.js(`document.querySelector('dialog[open] [data-row]').dataset.row`);
    await stock.fillLine(first, {quantity: '5'});
    await answer(stock);
    await stock.reads({state: '완료'});
    const bill = await invoice(sales, account, location, '매출 송장');
    await setFlag(manager, true);
    await sales.visit(location);
    await sales.press('edit');
    const line = await sales.page.js(`document.querySelector('${sales.at('line_ids')} [data-row]').dataset.row`);
    await sales.fillLine(line, {quantity: '13'});
    await sales.save();
    await sales.saved('sale.order');
    const deliveries = await deliveryLinks(sales);
    assert.ok(deliveries.includes(outgoing));
    const outstanding = deliveries.filter(path => path !== outgoing);
    assert.equal(outstanding.length, 1);
    await stock.visit(outstanding[0].replace(/^#\//, ''));
    await stock.reads({state: '준비됨'});
    assert.match(await stock.text(stock.at('move_ids')), /(?<!\d)8 ?개/);
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    const second = await invoice(sales, account, location, '매출 송장');
    assert.notEqual(bill, second);
    await stock.press('run_return');
    const returned = await stock.page.js(`document.querySelector('dialog[open] [data-row]').dataset.row`);
    await stock.fillLine(returned, {quantity: '1'});
    await answer(stock);
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    const refund = await invoice(sales, account, location, '매출 환불');
    assert.notEqual(refund, second);
    await sales.visit(location);
    await sales.reads({state: '주문', invoice_state: '청구 완료'});
    assert.equal(await orderDate(sales), originalDate);
    assert.equal(await sales.count(`${sales.at('approved_by_id')} a`), 0);
    assert.doesNotMatch(await sales.toast() ?? '', /승인이 필요/);
  }),
};

const selected = process.argv.slice(4);
let failed = 0;
for (const number of selected.length ? selected : ['01', '06', '08', '27']) {
  try {
    assert.ok(cases[number], `Unknown browser case ${number}`);
    await cases[number]();
    console.log(`ok   ${number}`);
  } catch (error) {
    failed++;
    console.error(`FAIL ${number}: ${error.stack}`);
  }
}
process.exitCode = failed ? 1 : 0;

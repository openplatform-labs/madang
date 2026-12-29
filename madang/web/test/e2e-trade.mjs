// What business modules do with the screens, tried at the example in crates/madang/examples/trade: a table with taxes, three
// documents in one flow, dialogs, the home queue, a later module and a report.
// Usage, from the workspace: cargo build --release -p madang --example trade
//   node web/test/e2e-trade.mjs target/release/examples/trade [ASSETS]
import assert from 'node:assert/strict';
import {openOffice} from './real/office.mjs';

const office = await openOffice('trade');
const boss = await office.person('boss');
const {page} = boss;
const order = {};
const day = days => new Date(Date.now() + days * 86400000 + 9 * 3600000).toISOString().slice(0, 10);
const dialog = {
  async fill(values) {
    await boss.shows('dialog[open]');
    await boss.fill(values);
  },
  async run() {
    await boss.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await page.wait(`!document.querySelector('dialog[open]')`);
    await boss.settled();
  },
};
const totals = () => boss.texts('madang-totals dd');

await office.work({
  async 'the day begins with what waits, each with its next step'() {
    await boss.open('home');
    await boss.signIn('admin', office.password);
    await boss.shown('home');
    await boss.shot('1-home');
    assert.equal(await boss.count('madang-queue li[data-id]'), 2);
    boss.quiet();
  },

  async 'the amounts and taxes of an order follow what is typed'() {
    await boss.visit('list/trade.order');
    await boss.shot('2-orders');
    await boss.press('new');
    await boss.fill({partner_id: '주식회사 구름다리모의출판', due: day(4), needs_check: true, standard: '낱장마다 인쇄 확인'});
    await boss.addLine('line_ids', {product_id: 'PAP-A4-75', quantity: '10'});
    assert.deepEqual(await totals(), ['₩48,400', '₩4,840', '₩53,240', '₩53,240']);
    await boss.addLine('line_ids', {product_id: 'PEN-ER', quantity: '3', unit_price: '333', discount: '5'});
    assert.deepEqual(await totals(), ['₩49,349', '₩4,935', '₩54,284', '₩54,284']);
    await boss.shot('3-new-order');
    await boss.save();
    order.id = await boss.saved('trade.order');
    assert.deepEqual(await totals(), ['₩49,349', '₩4,935', '₩54,284', '₩54,284']);
    await boss.shot('4-order');
    boss.quiet();
  },

  async 'a confirmed order brings its delivery and what a later module adds'() {
    await boss.press('run_confirm');
    const flow = await boss.text('madang-flow');
    for (const words of ['주문', '검수', '납품', '청구', '검수 전', '준비']) assert.ok(flow.includes(words), `no ${words} in ${flow}`);
    assert.equal(await boss.count(boss.at('edit')), 0, 'a confirmed order is locked');
    await boss.shot('5-confirmed');
    boss.quiet();
  },

  async 'a dialog of the home queue says why it can not go on, and goes on later'() {
    await boss.visit('home');
    const row = `madang-queue li[data-id]:has(a[href*="trade.delivery"]):nth-of-type(3)`;
    assert.match(await boss.text(row), /구름다리/);
    await boss.shot('6-home');
    await boss.click(`${row} [data-action]`);
    await dialog.fill({carrier: '가상택배', boxes: '2'});
    await boss.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    assert.match(await boss.text('dialog[open] madang-notice'), /검수에 합격해야/);
    await boss.shot('7-refused');
    await boss.click('dialog[open] .dialog-close');
    await boss.visit('list/trade.check');
    await boss.click('tr[data-id] td');
    await boss.press('edit');
    await boss.fill({result: 'pass', note: '이상 없음'});
    await boss.save();
    await boss.saved('trade.check');
    await boss.shot('8-check');
    await boss.visit('home');
    await boss.click(`${row} [data-action]`);
    await dialog.fill({carrier: '가상택배', boxes: '2'});
    await dialog.run();
    assert.match(await boss.toast(), /1건을 내보냈습니다/);
    boss.quiet();
  },

  async 'a part is billed, then the rest, and the money ends the order'() {
    for (const [values, total] of [[{part: 'percent', percent: '30'}, '₩16,285'], [{part: 'rest'}, '₩37,999']]) {
      await boss.visit(`form/trade.order/${order.id}`);
      await boss.press('run_bill');
      await dialog.fill(values);
      await boss.shot(`9-bill-${values.part}`, {full: false});
      await dialog.run();
      await boss.saved('trade.bill');
      assert.ok((await boss.text(boss.at('header'))).includes(total));
      await boss.press('run_pay');
      await dialog.run();
      await boss.shot(`10-paid-${values.part}`);
    }
    await boss.visit(`form/trade.order/${order.id}`);
    assert.match(await boss.text(boss.at('header')), /완료/);
    await boss.shot('11-done');
    boss.quiet();
  },

  async 'a card on the board asks the question of its action'() {
    await boss.visit('list/trade.order?view=board');
    await boss.shot('12-board');
    await page.hover?.('.board-card');
    await boss.click('.board-slot .board-move');
    await boss.click('.board-move-menu:popover-open [data-to="cancel"]');
    assert.match(await boss.text('dialog[open]'), /이 주문을 취소할까요/);
    await boss.shot('13-question', {full: false});
    await boss.click('dialog[open] > .dialog-actions button');
    await boss.visit('list/trade.order?view=chart');
    await boss.shot('14-chart');
    boss.quiet();
  },

  async 'a report follows its params and leads to the documents'() {
    await boss.visit('report/trade.products');
    const all = (await boss.rows()).length;
    await boss.shot('15-report');
    await boss.fill({partner: '구름다리'});
    await boss.settled();
    const some = (await boss.rows()).length;
    assert.ok(some > 0 && some < all, `${some} of ${all} rows`);
    await boss.shot('16-report-partner');
    await boss.click('madang-table tr[data-id] td');
    assert.match(await boss.location(), /^list\/trade\.order/);
    await boss.shot('17-orders-of-product');
    boss.quiet();
  },

  async 'phones and dark rooms'() {
    for (const [name, width, scheme] of [['phone', 390, 'light'], ['dark', 1280, 'dark']]) {
      await page.size(width);
      await page.scheme(scheme);
      for (const [screen, place] of [['home', 'home'], ['orders', 'list/trade.order'], ['order', `form/trade.order/${order.id}`], ['draft', 'form/trade.order/3'], ['report', 'report/trade.products']]) {
        await boss.visit(place);
        await boss.shot(`${name}/${screen}`);
      }
      await boss.visit('form/trade.order/3');
      await boss.press('edit');
      await boss.shot(`${name}/edit`);
      await boss.press('discard');
    }
    boss.quiet();
  },

  async 'every answer keeps to the protocol and the program has nothing to complain about'() {
    console.log(`     ${office.checkMessages()} visits checked`);
    office.clean();
  },
});

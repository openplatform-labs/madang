// Goods come back after they were paid: order, delivery, invoice, money, return, refund, and the money goes back too.
// Usage: node web/test/flow/back.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/back.
import assert from 'node:assert/strict';
import {booksAgree, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('back', ['sales', 'stock', 'account']);
const {sales, stock, account} = team;
const CUSTOMER = '도토리숲 가상유치원';
const made = {};

await office.work({
  async 'an order is delivered, invoiced and paid'() {
    for (const person of Object.values(team)) await person.arrive();
    await sales.visit('list/sale.quote');
    await sales.press('new');
    await sales.fill({partner_id: CUSTOMER});
    await sales.addLine('line_ids', {product_id: 'FIL-CL', quantity: '30'});
    await sales.addLine('line_ids', {product_id: 'PEN-HB', quantity: '48'});
    await sales.shot('1-quotation');
    await sales.save();
    made.order = await sales.saved('sale.order');
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
    await stock.today();
    await stock.shot('2-home');
    await stock.visit('list/stock.out');
    made.name = await sales.number();
    await stock.openRow(made.name);
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    made.delivery = await stock.saved('stock.transfer');
    await sales.today();
    await sales.take('청구할 주문', made.name);
    made.invoice = await sales.saved('account.move');
    await account.visit(`form/account.move/${made.invoice}`);
    await account.press('run_post');
    await account.press('run_pay');
    await account.run();
    await account.reads({payment_state: '완결'});
  },

  async 'ten folders come back to the storekeeper'() {
    assert.equal(await stock.next(), undefined);
    await stock.press('run_return');
    const [folders, pencils] = await stock.lines('moves');
    await stock.fillLine(folders, {quantity: '10'});
    await stock.fillLine(pencils, {quantity: '0'});
    await stock.shot('3-return', {full: false});
    await stock.run();
    made.back = await stock.saved('stock.transfer');
    assert.notEqual(made.back, made.delivery);
    await stock.shot('4-coming-back');
    assert.equal(await stock.next(), '입고 완료');
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await stock.shot('5-back');
  },

  async 'the seller refunds what came back'() {
    await sales.today();
    await sales.shot('6-home');
    await sales.follow('돌려줄 환불');
    await sales.openRow(made.name);
    await sales.reads({delivery_state: '출고 완료', invoice_state: '환불할 것'});
    await sales.shot('7-order');
    assert.equal(await sales.next(), '환불 만들기');
    await sales.press('run_invoice');
    made.refund = await sales.saved('account.move');
    await sales.reads({kind: '매출 환불', state: '초안'});
    // 10 of the clips at 2,000
    assert.equal((await sales.texts('madang-totals dd'))[2], '₩22,000');
    await sales.shot('8-refund');
  },

  async 'the accountant gives the money back'() {
    await account.today();
    await account.take('전기할 초안', CUSTOMER);
    await account.visit(`form/account.move/${made.refund}`);
    await account.reads({state: '전기됨', payment_state: '미결'});
    assert.equal(await account.next(), '지급');
    await account.shot('9-refund-posted');
    await account.press('run_pay');
    await account.shot('10-pay-back', {full: false});
    await account.run();
    await account.reads({payment_state: '완결'});
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.shot('11-order-done');
    await sales.reads({invoice_state: '청구 완료', invoiced_total: '₩70,400'});
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

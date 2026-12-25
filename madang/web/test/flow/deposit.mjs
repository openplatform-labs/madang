// A third in advance: order, deposit, money, delivery, and a last invoice that takes the deposit off to the won.
// Usage: node web/test/flow/deposit.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in
// web/test/out/flow/deposit.
import assert from 'node:assert/strict';
import {booksAgree, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('deposit', ['sales', 'stock', 'account']);
const {sales, stock, account} = team;
const CUSTOMER = '세모네모가상건축사사무소';
const made = {};

/** The accountant posts a draft and writes down that all of it was paid. */
async function getMoney(invoice) {
  await account.visit(`form/account.move/${invoice}`);
  await account.press('run_post');
  await account.press('run_pay');
  await account.run();
  await account.reads({payment_state: '완결'});
}

await office.work({
  async 'an order with 30 percent in advance'() {
    for (const person of Object.values(team)) await person.arrive();
    await sales.visit('list/sale.quote');
    await sales.press('new');
    await sales.fill({partner_id: CUSTOMER});
    await sales.addLine('line_ids', {product_id: 'DEV-CAL', quantity: '7'});
    await sales.addLine('line_ids', {product_id: 'PAP-LBL-21', quantity: '13', unit_price: '7777'});
    await sales.save();
    made.order = await sales.saved('sale.order');
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
    made.name = await sales.number();
    made.total = await sales.amount(2);
    await sales.press('run_deposit');
    await sales.fill({percent: '30'});
    await sales.shot('1-deposit', {full: false});
    await sales.run();
    made.deposit = await sales.saved('account.move');
    made.advance = await sales.amount(2);
    assert.equal(made.advance, Math.round(made.total * 0.3));
    await sales.shot('2-deposit-invoice');
  },

  async 'the money comes before the goods go'() {
    await getMoney(made.deposit);
    await account.shot('3-deposit-paid');
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.shot('4-order');
    await stock.visit('list/stock.out');
    await stock.openRow(made.name);
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
  },

  async 'the last invoice asks only for the rest'() {
    await sales.today();
    await sales.take('청구할 주문', made.name);
    made.last = await sales.saved('account.move');
    await sales.shot('5-last-invoice');
    assert.equal(await sales.amount(2), made.total - made.advance);
    await getMoney(made.last);
    await account.shot('6-last-paid');
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({invoice_state: '청구 완료'});
    await sales.reads({invoiced_total: `₩${made.total.toLocaleString('ko-KR')}`});
    await sales.shot('7-order-done');
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

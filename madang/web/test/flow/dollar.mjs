// A customer abroad: dollar prices, an invoice without tax, and won in the bank that aren't those of the invoice.
// Usage: node web/test/flow/dollar.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in
// web/test/out/flow/dollar.
import assert from 'node:assert/strict';
import {balanceOf, booksAgree, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('dollar', ['manager', 'stock', 'account']);
const {manager, stock, account} = team;
const CUSTOMER = 'Papercrane Sample Goods';
const GAIN = '7020';
const made = {};

await office.work({
  async 'the price list of the customer is in dollars'() {
    for (const person of Object.values(team)) await person.arrive();
    await manager.shot('1-home');
    await manager.visit('list/sale.quote');
    await manager.press('new');
    await manager.fill({partner_id: CUSTOMER});
    await manager.addLine('line_ids', {product_id: 'DEV-CAL', quantity: '10'});
    assert.match((await manager.texts('madang-totals dd'))[0], /^\$/);
    assert.equal(await manager.amount(1), 0, 'exports are free of tax');
    await manager.shot('2-quotation');
    await manager.save();
    made.order = await manager.saved('sale.order');
    await manager.press('run_confirm');
    await manager.reads({state: '주문'});
    made.name = await manager.number();
    made.total = await manager.amount(2);
  },

  async 'the goods go, and the invoice is in dollars'() {
    await stock.visit('list/stock.out');
    await stock.openRow(made.name);
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await manager.today();
    await manager.take('청구할 주문', made.name);
    made.invoice = await manager.saved('account.move');
    assert.equal(await manager.amount(2), made.total);
    await manager.shot('3-invoice');
    await account.visit(`form/account.move/${made.invoice}`);
    await account.press('run_post');
    await account.reads({state: '전기됨'});
    await account.shot('4-posted');
  },

  async 'the bank pays out more won than the invoice was worth'() {
    made.gain = await balanceOf(account, GAIN);
    await account.visit(`form/account.move/${made.invoice}`);
    // The line of the customer: what the dollars were worth on the day of the invoice.
    const [due] = (await account.rowsOf('line_ids')).filter(row => row.includes('1110'));
    made.worth = Math.max(...due.match(/[\d,]+(?:\.\d+)?/g).map(words => Number(words.replaceAll(',', ''))).filter(value => value !== 1110));
    await account.press('run_pay');
    await account.fill({book_amount: String(made.worth + 5000)});
    await account.shot('5-pay', {full: false});
    await account.run();
    await account.reads({payment_state: '완결'});
    await account.shot('6-paid');
    assert.equal(await balanceOf(account, GAIN), made.gain - 5000);
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

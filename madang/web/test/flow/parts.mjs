// Work that is paid for in parts of its amount: what is left of an order stays right, on the side of the vendor and of the
// customer. Usage: node web/test/flow/parts.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in
// web/test/out/flow/parts.
import assert from 'node:assert/strict';
import {finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('parts', ['purchase', 'sales']);
const {purchase, sales} = team;
const made = {};

await office.work({
  async 'everyone comes in'() {
    for (const person of [purchase, sales]) await person.arrive();
  },

  async 'the buyer orders work that comes in parts'() {
    await purchase.visit('form/purchase.order/new');
    await purchase.fill({partner_id: '무지개못 모의제지'});
    await purchase.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: '1500000', basis: 'amount'});
    await purchase.save();
    made.order = await purchase.saved('purchase.order');
    await purchase.press('run_confirm');
    await purchase.reads({state: '발주함', invoice_state: '청구서 대기'});
    await purchase.shot('1-ordered');
  },

  async 'the first bill leaves the rest open'() {
    await purchase.press('run_bill');
    const [row] = await purchase.lines('parts');
    await purchase.fillLine(row, {amount: '600000'});
    await purchase.shot('2-how-much', {full: false});
    await purchase.run();
    await purchase.saved('account.move');
    assert.equal(await purchase.amount(0), 600000);
    await purchase.shot('3-bill');
    await purchase.visit(`form/purchase.order/${made.order}`);
    await purchase.reads({invoice_state: '청구서 대기'});
    assert.match((await purchase.texts('madang-totals dd')).at(-1), /990,000/);
    await purchase.shot('4-left');
  },

  async 'the seller is asked how much'() {
    await sales.visit('form/sale.order/new');
    await sales.fill({partner_id: '세모네모가상건축사사무소'});
    await sales.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: '100000000', invoice_rule: 'amount'});
    await sales.save();
    made.sale = await sales.saved('sale.order');
    await sales.press('run_confirm');
    await sales.press('run_invoice');
    const [row] = await sales.lines('lines');
    await sales.shot('5-how-much', {full: false});
    await sales.fillLine(row, {amount: '55000000'});
    await sales.run();
    await sales.saved('account.move');
    assert.equal(await sales.amount(0), 55000000);
    await sales.shot('6-invoice');
    await sales.visit(`form/sale.order/${made.sale}`);
    await sales.reads({invoice_state: '청구할 것'});
    await sales.shot('7-left');
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

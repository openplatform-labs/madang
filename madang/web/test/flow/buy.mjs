// From an empty shelf to the money for it: what is missing, order, approval, receipt, a bill with another price, payment.
// Usage: node web/test/flow/buy.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/buy.
import assert from 'node:assert/strict';
import {booksAgree, day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('buy', ['purchase', 'director', 'stock', 'account']);
const {purchase, director, stock, account} = team;
const VENDOR = '무지개못 모의제지';
const made = {};

await office.work({
  async 'everyone finds the work of the day'() {
    for (const person of [purchase, director, stock, account]) await person.arrive();
    await purchase.shot('home-purchase');
    await director.shot('home-director');
  },

  async 'what is missing goes to the draft for its vendor'() {
    const before = await purchase.waiting('모자란 상품');
    await purchase.take('모자란 상품', 'PAP-A4-75');
    made.order = await purchase.saved('purchase.order');
    made.name = (await purchase.title()).match(/PO\S+/)[0];
    await purchase.reads({partner_id: VENDOR, state: '작성 중'});
    // 510 reams in boxes of 5, at the price for 40 boxes and more
    assert.match((await purchase.rowsOf('line_ids')).at(-1), /PAP-A4-75.*102 박스\(5권\) 18,200/);
    await purchase.shot('1-draft');
    await purchase.today();
    assert.equal(await purchase.waiting('모자란 상품'), before - 1);
  },

  async 'an order this large waits for the director'() {
    await purchase.visit(`form/purchase.order/${made.order}`);
    assert.equal(await purchase.next(), '발주');
    await purchase.press('run_confirm');
    await purchase.reads({state: '승인 대기'});
    assert.equal(await purchase.count(purchase.at('run_approve')), 0);
    await purchase.shot('2-waiting');
    await director.today();
    await director.take('승인할 발주', made.name, 'a');
    await director.shot('3-approve');
    assert.equal(await director.next(), '승인');
    await director.press('run_approve');
    await director.reads({state: '발주함', receipt_state: '입고 대기'});
    await director.shot('4-ordered');
  },

  async 'the storekeeper puts the goods on the shelf'() {
    await stock.visit('list/stock.in');
    await stock.shot('5-receipts');
    await stock.openRow(made.name);
    made.receipt = await stock.saved('stock.transfer');
    await stock.shot('6-receipt');
    assert.equal(await stock.next(), '입고 완료');
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await stock.shot('7-received');
  },

  async 'the buyer writes down the bill of the vendor'() {
    await purchase.today();
    await purchase.shot('8-home');
    await purchase.take('받을 청구서', made.name, 'a');
    await purchase.reads({receipt_state: '입고 완료', invoice_state: '청구서 대기'});
    await purchase.shot('8-to-bill');
    assert.equal(await purchase.next(), '청구서 적기');
    await purchase.press('run_bill');
    await purchase.fill({date: day(0), ref: 'MJ-2612-0417'});
    await purchase.shot('9-bill', {full: false});
    await purchase.run();
    made.bill = await purchase.saved('account.move');
    await purchase.reads({state: '초안', ref: 'MJ-2612-0417'});
    await purchase.shot('10-billed');
  },

  async 'the accountant sees that the vendor asks for more than agreed'() {
    await account.today();
    await account.take('전기할 초안', VENDOR, 'a');
    assert.equal(await account.saved('account.move'), made.bill);
    await account.press('edit');
    const [, paper] = await account.lines('item_ids');
    await account.fillLine(paper, {unit_price: '18500'});
    // 102 boxes at 300 more, with tax
    assert.equal((await account.texts('madang-totals dd'))[2], '₩2,264,900');
    await account.save();
    await account.saved('account.move');
    await account.shot('11-gaps');
    assert.match((await account.texts('madang-notice')).join(' '), /발주한 내용과 다릅니다/);
  },

  async 'the bill is right, so it is posted and paid'() {
    assert.equal(await account.next(), '전기');
    await account.press('run_post');
    await account.reads({state: '전기됨', payment_state: '미결'});
    await account.shot('12-posted');
    assert.equal(await account.next(), '지급');
    await account.press('run_pay');
    assert.equal(await account.value('dialog[open] [data-a2ui-id="amount"] input'), '2,264,900');
    await account.shot('13-pay', {full: false});
    await account.run();
    await account.reads({payment_state: '완결'});
    await account.shot('14-paid');
  },

  async 'nothing is left to do for this order'() {
    await purchase.visit(`form/purchase.order/${made.order}`);
    await purchase.reads({state: '발주함', receipt_state: '입고 완료', invoice_state: '청구 완료'});
    await purchase.shot('15-order-done');
    await director.visit(`form/purchase.order/${made.order}`);
    await director.shot('16-order-for-director');
    await account.visit('list/stock.value');
    await account.shot('17-values');
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

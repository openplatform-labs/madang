// Segments in the books: who manages the books says which goods are of which, a buyer finds the segment on the line
// without choosing, and a cost that nobody gave one is moved by an entry. Usage: node web/test/flow/segment.mjs
// [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/segment.
import assert from 'node:assert/strict';
import {booksAgree, day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('segment', ['admin', 'purchase', 'account']);
const {admin, purchase, account} = team;
const made = {};

const create = async (model, values) => {
  await admin.visit(`form/${model}/new`);
  await admin.fill(values);
  await admin.save();
  return admin.saved(model);
};

await office.work({
  async 'everyone comes in'() {
    for (const person of Object.values(team)) await person.arrive();
  },

  async 'before there are segments nobody is asked for one'() {
    await purchase.visit('form/purchase.order/new');
    await purchase.fill({partner_id: '무지개못 모의제지'});
    const row = await purchase.addLine('line_ids', {product_id: 'PAP-A4-75', quantity: '1', unit_price: '20000'});
    assert.equal(await purchase.count(purchase.cell(row, 'segment_id')), 0);
    await purchase.save();
    await purchase.saved('purchase.order');
  },

  async 'the manager of the books makes two, and says what is whose'() {
    for (const name of ['사무용품사업부', '공통']) await create('segment.segment', {name});
    await admin.visit('list/segment.segment');
    await admin.shot('1-segments');
    await admin.visit('form/account.settings/1');
    await admin.press('edit');
    await admin.fill({segments_since: day(-30), common_segment_id: '공통'});
    await admin.save();
    await admin.visit('form/segment.first/new');
    await admin.fill({category_id: '사무용품', segment_id: '사무용품사업부'});
    await admin.shot('2-first');
    await admin.save();
    await admin.saved('segment.first');
  },

  async 'the buyer chooses nothing and the line has it'() {
    await purchase.today();
    await purchase.visit('form/purchase.order/new');
    await purchase.fill({partner_id: '무지개못 모의제지'});
    await purchase.addLine('line_ids', {product_id: 'PAP-A4-75', quantity: '1', unit_price: '20000'});
    await purchase.save();
    await purchase.saved('purchase.order');
    await purchase.shot('3-order');
    assert.match((await purchase.cellsOf('line_ids'))[0]['부문'], /사무용품사업부/);
  },

  async 'a cost without one is posted'() {
    await account.today();
    await account.visit('form/account.move/new');
    await account.addLine('line_ids', {account_id: '6010', name: '부문 없는 급여', debit: '700000'});
    await account.addLine('line_ids', {account_id: '1020', name: '부문 없는 급여', credit: '700000'});
    await account.save();
    made.entry = await account.saved('account.move');
    await account.press('run_post');
    await account.reads({state: '전기'});
    await account.shot('4-entry');
  },

  async 'the accountant moves it, and both lines say so'() {
    await account.visit('list/account.move.line');
    await account.shot('5-ledger');
    const id = await account.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes('6010') && readable(r).includes('700,000'))?.dataset.id`);
    assert.ok(id, 'the line of the wage');
    await account.click(`tr[data-id="${id}"] td:has(input)`);
    await account.shot('6-chosen');
    const button = await account.page.js(`(b => { b?.setAttribute('data-taken', ''); return Boolean(b); })([...document.querySelectorAll('button')].find(b => b.offsetParent && readable(b) === '부문 옮기기'))`);
    assert.ok(button, 'the button for the chosen lines');
    await account.click('[data-taken]');
    await account.fill({segment: '공통', reason: '부문을 빠뜨림'});
    await account.shot('7-dialog', {full: false});
    await account.run();
    await account.shot('8-moved');
    await account.reads({state: '전기'});
    const lines = await account.rowsOf('line_ids');
    assert.equal(lines.length, 2);
    assert.equal(lines.filter(words => words.includes('공통')).length, 1);
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'nothing was wrong on the way': finish(office, Object.values(team)),
});

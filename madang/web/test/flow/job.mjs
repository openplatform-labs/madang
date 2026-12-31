// A project from its first order to what it has cost: the documents say which piece of the work they are for, and the
// one in charge sees what is promised, what waits in the warehouse and what is spent. Usage: node web/test/flow/job.mjs
// [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/job.
import assert from 'node:assert/strict';
import {booksAgree, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('job', ['project', 'purchase', 'stock', 'account']);
const {project, purchase, stock, account} = team;
const made = {};

/** Each row of the costs: number, name, and what is promised, kept and spent. */
const costs = async () => {
  await project.visit('list/job.job');
  await project.openRow('포장 설비 납품');
  made.code = (await project.text('madang-page-header')).match(/J\d+-\d+/)[0];
  return (await project.cellsOf('cost_ids')).map(row => ['번호', '작업 이름', '약정', '확보한 자재', '실적'].map(name => row[name] || '-').join(' '));
};

await office.work({
  async 'everyone comes in'() {
    for (const person of [project, purchase, stock, account]) await person.arrive();
    await project.shot('0-home');
  },

  async 'the project has four pieces of work and no costs'() {
    await project.visit('list/job.job');
    await project.shot('1-projects');
    const rows = await costs();
    assert.equal(rows.length, 5);
    assert.match(rows[0], /^1 자재 - - -$/);
    await project.shot('2-project');
  },

  async 'the buyer says for which piece each line is'() {
    await purchase.visit('form/purchase.order/new');
    await purchase.fill({partner_id: '무지개못 모의제지'});
    await purchase.addLine('line_ids', {product_id: 'PAP-A4-75', quantity: '10', unit_price: '20000', job_element_id: '1 자재'});
    await purchase.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: '500000', basis: 'amount', job_element_id: '2 제작 외주'});
    await purchase.save();
    made.order = await purchase.saved('purchase.order');
    made.name = (await purchase.title()).match(/PO\S+/)[0];
    await purchase.shot('3-order');
    await purchase.press('run_confirm');
    await purchase.reads({state: '발주함'});
    const rows = await costs();
    assert.match(rows[0], /자재 200,000 - -$/);
    assert.match(rows[1], /외주 500,000 - -$/);
    assert.match(rows.at(-1), /모두 700,000 - -$/);
  },

  async 'the goods come and wait for the project'() {
    await stock.visit('list/stock.in');
    await stock.openRow(made.name);
    await stock.shot('4-receipt');
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await project.today();
    assert.match((await costs())[0], /1 자재 - 200,000 -$/);
  },

  async 'a part of the work is billed and posted'() {
    await purchase.visit(`form/purchase.order/${made.order}`);
    await purchase.press('run_bill');
    const [row] = await purchase.lines('parts');
    await purchase.fillLine(row, {amount: '200000'});
    await purchase.run();
    made.bill = await purchase.saved('account.move');
    await account.visit(`form/account.move/${made.bill}`);
    await account.shot('5-bill');
    await account.press('run_post');
    await account.reads({state: '전기'});
    await account.shot('6-posted');
    await project.today();
    const rows = await costs();
    assert.match(rows[1], /2 제작 외주 300,000 - 200,000$/);
    await project.shot('7-costs');
  },

  async 'material is asked for and sent'() {
    await project.press('run_issue');
    await project.shot('8-issue', {full: false});
    const [row] = await project.lines('rows');
    await project.fillLine(row, {quantity: '20'});
    await project.run();
    await project.shot('9-asked');
    await stock.visit('list/stock.out');
    await stock.openRow(made.code);
    // Older orders wait for the same paper, so the keeper has to give it to the project first.
    assert.equal(await stock.next(), '먼저 배정');
    await stock.press('run_claim');
    await stock.shot('10-to-the-site');
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await project.today();
    const rows = await costs();
    await project.shot('11-spent');
    assert.match(rows[0], /1 자재 - [\d,]+ [\d,]+$/);
  },

  async 'the numbers lead to their documents'() {
    await project.visit('list/job.cost');
    await project.shot('12-all-costs');
    await project.openRow('포장 설비 납품');
    await project.shot('13-behind');
    assert.ok((await project.rowsOf('order_line_ids')).length === 2);
    assert.ok((await project.rowsOf('cost_line_ids')).length >= 2);
  },

  async 'the books agree, and show the element on their lines'() {
    await account.visit('list/account.move.line');
    await account.shot('14-lines');
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

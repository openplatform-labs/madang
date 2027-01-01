// A contract paid as the work goes on: 20 percent in advance, claims turn by turn, less agreed to than was asked, 5
// percent held back, and in the end nothing open. Usage: node web/test/flow/claim.mjs [PROGRAM [ASSETS]], from the
// workspace. Pictures are left in web/test/out/flow/claim.
import assert from 'node:assert/strict';
import {booksAgree, day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('claim', ['project', 'sales', 'account', 'purchase']);
const {project, sales, account, purchase} = team;
const JOB = '포장 설비 납품';
const made = {};

const openJob = async () => {
  await project.today();
  await project.visit('list/job.job');
  await project.openRow(JOB);
};

/** The sums below the lines: agreed, deducted, held, to receive, tax, and all of it. */
const sums = async () => {
  const found = [];
  for (let place = 0; place < 6; place++) found.push(Math.abs(await project.amount(place)));
  return found;
};

const post = async invoice => {
  await account.today();
  await account.visit(`form/account.move/${invoice}`);
  await account.press('run_post');
  await account.reads({state: '전기'});
};

const getMoney = async invoice => {
  await account.today();
  await account.visit(`form/account.move/${invoice}`);
  await account.press('run_pay');
  await account.run();
};

/** The invoice of the claim on the screen, by its link. */
const invoiceOf = async () => {
  await project.reads({invoice_state: '송장 초안'});
  await account.today();
  await account.visit('list/account.move');
  await account.openRow(made.customerRow);
  return account.saved('account.move');
};

await office.work({
  async 'everyone comes in'() {
    for (const person of Object.values(team)) await person.arrive();
  },

  async 'the one in charge writes what is held back'() {
    await openJob();
    await project.press('edit');
    await project.fill({held_percent: '5'});
    await project.save();
    await project.settled();
    await project.shot('1-project');
  },

  async 'the contract names the work, and a part is paid in advance'() {
    await sales.visit('form/sale.order/new');
    await sales.fill({partner_id: '세모네모가상건축사사무소'});
    await sales.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: '100000000', invoice_rule: 'amount', job_element_id: '2 제작 외주'});
    await sales.save();
    made.order = await sales.saved('sale.order');
    made.customerRow = '세모네모가상건축사사무소';
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
    await sales.press('run_deposit');
    await sales.fill({percent: '20'});
    await sales.run();
    made.deposit = await sales.saved('account.move');
    assert.equal(await sales.amount(2), 22000000);
    await post(made.deposit);
    await getMoney(made.deposit);
  },

  async 'the order leaves the contract to the claims'() {
    await sales.today();
    await sales.shot('1b-today');
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({invoice_state: '기성으로 청구'});
    assert.match(await sales.text('body'), /프로젝트의 '기성 청구'에서 만듭니다/);
    assert.doesNotMatch(await sales.text('body'), /송장 만들기|일부만 청구/);
    await sales.shot('1c-order');
  },

  async 'the first claim: 55 percent, 41,250,000 to receive'() {
    await openJob();
    await project.press('run_claim');
    made.first = await project.saved('job.claim');
    await project.shot('2-new-claim');
    await project.press('edit');
    const [row] = await project.lines('line_ids');
    await project.fillLine(row, {percent: '55'});
    await project.save();
    await project.settled();
    assert.deepEqual(await sums(), [55000000, 11000000, 2750000, 41250000, 4400000, 45650000]);
    await project.shot('3-written');
    await project.press('run_ask');
    await project.reads({state: '청구함'});
    await project.shot('4-asked');
    await project.press('run_accept');
    await project.run();
    await project.reads({state: '인정받음'});
    assert.deepEqual(await sums(), [55000000, 11000000, 2750000, 41250000, 4400000, 45650000]);
    await project.shot('5-agreed');
  },

  async 'the accountant posts it and gets what is due now'() {
    made.invoice = await invoiceOf();
    await account.shot('6-invoice');
    await post(made.invoice);
    await getMoney(made.invoice);
    await account.shot('7-paid');
    await account.reads({payment_state: '일부 결제'});
    await openJob();
    await project.shot('8-project');
  },

  async 'the customer agrees to less, and the rest comes with the last turn'() {
    await project.press('run_claim');
    await project.settled();
    await project.press('edit');
    let [row] = await project.lines('line_ids');
    await project.fillLine(row, {percent: '90'});
    await project.save();
    await project.settled();
    await project.press('run_ask');
    await project.reads({state: '청구함'});
    await project.press('edit');
    [row] = await project.lines('line_ids');
    await project.fillLine(row, {agreed: '30000000'});
    await project.save();
    await project.settled();
    await project.shot('9-less');
    assert.equal((await sums())[0], 30000000);
    await project.press('run_accept');
    await project.run();
    await post(await invoiceOf());
    await openJob();
    await project.press('run_claim');
    await project.settled();
    await project.press('edit');
    [row] = await project.lines('line_ids');
    await project.fillLine(row, {percent: '100'});
    await project.save();
    await project.settled();
    assert.deepEqual((await sums()).slice(0, 3), [15000000, 3000000, 750000]);
    await project.press('run_ask');
    await project.press('run_accept');
    await project.run();
    await post(await invoiceOf());
    await sales.today();
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({invoice_state: '청구 완료', invoiced_total: '₩110,000,000'});
  },

  async 'the day for what is held back'() {
    await openJob();
    await project.shot('10-all-turns');
    await project.press('run_release');
    await project.fill({date: day(365)});
    await project.shot('11-release', {full: false});
    await project.run();
    await project.click('.shell-notice button');
    await account.today();
    await account.visit(`form/account.move/${made.invoice}`);
    await account.shot('12-released');
    await getMoney(made.invoice);
    await account.reads({payment_state: '완결'});
  },

  async 'nobody else sees the claims'() {
    await purchase.visit('list/job.job');
    assert.doesNotMatch(await purchase.text('body'), /기성/);
    await purchase.shot('13-buyer');
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

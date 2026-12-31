// Where a project will end: the dates that follow each other, how far each piece is, the hours, and what all of it will
// have cost, up to the record of a day that is over. The figures are those of the first chapter of docs/PROJECTS.md.
// Usage: node web/test/flow/outlook.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in
// web/test/out/flow/outlook.
import assert from 'node:assert/strict';
import {booksAgree, day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('outlook', ['project', 'sales', 'purchase', 'account', 'director']);
const {project, sales, purchase, account, director} = team;
const JOB = '포장 설비 납품';
const WORK = ['1 자재', '2 제작 외주', '3 설치', '4 시운전과 경비'];
const pieces = {};

const openJob = async () => {
  await project.today();
  await project.visit('list/job.job');
  await project.openRow(JOB);
};
const clean = row => row.replace(/\s+/g, ' ').trim();
const costs = async () => (await project.rowsOf('cost_ids')).map(clean);
const piece = async name => {
  await project.today();
  await project.visit(`form/job.element/${pieces[name]}`);
};

/** An order for a piece of the work, of which a part is billed and posted. */
const spend = async (work, price, billed) => {
  await purchase.visit('form/purchase.order/new');
  await purchase.fill({partner_id: '무지개못 모의제지'});
  await purchase.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: price, basis: 'amount', job_element_id: work});
  await purchase.save();
  const order = await purchase.saved('purchase.order');
  await purchase.press('run_confirm');
  if (Number(price) > 5000000) {
    await director.today();
    await director.visit(`form/purchase.order/${order}`);
    await director.press('run_approve');
    await purchase.today();
    await purchase.visit(`form/purchase.order/${order}`);
  }
  await purchase.reads({state: '발주함'});
  await purchase.press('run_bill');
  const [row] = await purchase.lines('parts');
  await purchase.fillLine(row, {amount: billed});
  await purchase.run();
  const bill = await purchase.saved('account.move');
  await account.today();
  await account.visit(`form/account.move/${bill}`);
  await account.press('run_post');
  await account.reads({state: '전기'});
  await purchase.today();
};

const measure = async (name, percent, date) => {
  await piece(name);
  await project.press('run_measure');
  await project.fill({percent, note: '현장에서 봄', ...(date && {date})});
  await project.run();
};

/** The lines of the schedule: what a screen reader hears of each. */
const schedule = async () => {
  await project.today();
  await project.visit('list/job.element');
  await project.shows('.gantt-plot');
  return new Map((await project.texts('.gantt-names button')).map(clean).map(words => [Object.keys(pieces).find(name => words.startsWith(name)), words]));
};

await office.work({
  async 'everyone comes in'() {
    for (const person of Object.values(team)) await person.arrive();
  },

  async 'the budget is 80,000,000 and the contract 100,000,000'() {
    await openJob();
    await project.press('run_plan');
    await project.press('edit');
    const rows = await project.lines('line_ids');
    for (const [i, amount] of ['30000000', '25000000', '15000000', '10000000'].entries()) await project.fillLine(rows[i], {amount});
    await project.save();
    await project.settled();
    await project.press('run_ask');
    await director.today();
    await director.take('승인할 예산', JOB, 'a');
    await director.press('run_approve');
    await director.run();
    await sales.visit('form/sale.order/new');
    await sales.fill({partner_id: '세모네모가상건축사사무소'});
    await sales.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: '100000000', invoice_rule: 'amount', job_element_id: WORK[0]});
    await sales.save();
    await sales.saved('sale.order');
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
  },

  async 'the pieces follow each other'() {
    await openJob();
    await project.press('edit');
    const rows = await project.lines('element_ids');
    await project.fillLine(rows[0], {days: '10', start_set: day(-20)});
    await project.fillLine(rows[1], {days: '20'});
    await project.fillLine(rows[2], {days: '10', start_set: day(12)});
    await project.fillLine(rows[3], {days: '3'});
    await project.save();
    await project.settled();
    await project.visit('list/job.element?view=table');
    for (const [name, id] of await project.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].map(r => [readable(r), r.dataset.id])`)) {
      const own = ['자재', '제작 외주', '설치', '시운전과 경비'].find(it => name.includes(it));
      pieces[own] = id;
    }
    for (const [name, before] of [['제작 외주', WORK[0]], ['설치', WORK[1]], ['시운전과 경비', WORK[2]]]) {
      await piece(name);
      await project.press('edit');
      await project.addLine('before_ids', {before_id: before});
      await project.save();
      await project.settled();
    }
    const lines = await schedule();
    await project.shot('1-schedule');
    assert.match(lines.get('자재'), new RegExp(`${day(-20)} ~ ${day(0)} · 21일 · 0%.*늦음`));
    // Its predecessor is late and counts as if it ended today. What a person has fixed stays where it is.
    assert.match(lines.get('제작 외주'), new RegExp(`${day(1)} ~ ${day(20)}`));
    assert.match(lines.get('설치'), new RegExp(`${day(12)} ~ ${day(21)}.*시작일 고정`));
    assert.match(lines.get('시운전과 경비'), new RegExp(`${day(22)} ~ ${day(24)}`));
    await project.page.js(`document.querySelector('[data-row="1"]').focus()`);
    await project.shot('2-links');
  },

  async 'the manager says what an hour is worth, and a hundred of them are written down'() {
    await director.visit('form/job.grade/new');
    await director.fill({name: '기능공'});
    await director.addLine('rate_ids', {date: day(-30), amount: '40000'});
    await director.save();
    await director.settled();
    await director.shot('3-grade');
    await project.visit('form/job.time/new');
    await project.click(`${project.at('user_id')} .record-clear`);
    await project.fill({element_id: WORK[2], date: day(-1), hours: '100', grade_id: '기능공', note: '설치 인원'});
    await project.save();
    await project.saved('job.time');
    await project.shot('4-hours');
  },

  async 'yesterday is recorded'() {
    await openJob();
    await project.press('run_record');
    await project.fill({date: day(-1), note: '첫 기록'});
    await project.shot('5-record');
    await project.run();
    await project.settled();
    await project.visit('list/job.snapshot');
    await project.openRow(JOB);
    pieces.record = await project.saved('job.snapshot');
    pieces.was = (await project.rowsOf('line_ids')).map(clean);
    assert.match(pieces.was[2], /4,000,000/);
    await project.shot('6-recorded');
  },

  async 'money is spent, and each piece is measured'() {
    await spend(WORK[0], '28000000', '28000000');
    await spend(WORK[1], '26000000', '10000000');
    await spend(WORK[3], '1000000', '1000000');
    await project.today();
    await project.shot('7-to-measure');
    await measure('자재', '100');
    await measure('제작 외주', '40');
    await measure('설치', '20');
    await project.shot('8-measured');
    await measure('시운전과 경비', '10');
  },

  async 'the table of the plan is on the screen'() {
    await openJob();
    await project.shot('9-project');
    assert.deepEqual(await costs(), [
      '1 자재 30,000,000 28,000,000 100 30,000,000 28,000,000',
      '2 제작 외주 25,000,000 16,000,000 10,000,000 40 10,000,000 26,000,000',
      '3 설치 15,000,000 4,000,000 20 3,000,000 15,000,000',
      '4 시운전과 경비 10,000,000 1,000,000 10 1,000,000 10,000,000',
      '모두 80,000,000 16,000,000 39,000,000 4,000,000 55 44,000,000 79,000,000',
    ]);
    const head = await project.text('madang-page-header');
    for (const words of ['100,000,000', '79,000,000', '21,000,000', '55']) assert.ok(head.includes(words), `${words} in ${head}`);
  },

  async 'the material is there, so the rest follows'() {
    const lines = await schedule();
    await project.shot('10-schedule');
    assert.doesNotMatch(lines.get('자재'), /늦음/);
    assert.match(lines.get('설치'), new RegExp(`${day(12)} ~ ${day(21)}`));
  },

  async 'somebody knows better than the budget'() {
    // The name in the table leads to what is behind its figures.
    await openJob();
    const third = await project.page.js(`[...document.querySelectorAll('${project.at('cost_ids')} [data-row]')][2].dataset.row`);
    await project.click(`${project.at('cost_ids')} [data-row="${third}"] a`);
    await project.shown(`form/job.cost/${third}`);
    await project.press('run_expect');
    await project.fill({rest: '14000000', note: '인원이 더 듭니다'});
    await project.run();
    await project.shot('11-expected');
    await openJob();
    assert.match((await costs())[2], /18,000,000$/);
    assert.match(await project.text('madang-page-header'), /18,000,000/);
  },

  async 'the record of yesterday is what it was, and yesterday is closed'() {
    await project.visit(`form/job.snapshot/${pieces.record}`);
    assert.deepEqual((await project.rowsOf('line_ids')).map(clean), pieces.was);
    await piece('설치');
    await project.press('run_measure');
    await project.fill({percent: '30', note: '다시 봄', date: day(-1)});
    await project.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await project.page.wait(`/이미 기록했습니다/.test(document.body.innerText)`);
    await project.shot('12-closed', {full: false});
    await project.press('cancel');
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

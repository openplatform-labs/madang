// What a project may cost, from the first budget to an order that is over it: told, approved, stopped, and two people who
// order the rest of a budget at once. Usage: node web/test/flow/budget.mjs [PROGRAM [ASSETS]], from the workspace.
// Pictures are left in web/test/out/flow/budget.
import assert from 'node:assert/strict';
import {finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('budget', ['project', 'purchase', 'director', 'root']);
const {project, purchase, director, root} = team;
const JOB = '포장 설비 납품';
const PIECE = '2 제작 외주';

/** A draft of an order for the second piece of the work. Returns its id. */
const draft = async (person, price) => {
  await person.visit('form/purchase.order/new');
  await person.fill({partner_id: '무지개못 모의제지'});
  await person.addLine('line_ids', {product_id: 'SVC-PRT', quantity: '1', unit_price: price, job_element_id: PIECE});
  await person.save();
  return person.saved('purchase.order');
};

const openJob = async () => {
  await project.today();
  await project.visit('list/job.job');
  await project.openRow(JOB);
};

/** The second piece in the table of the project: its budget, what is promised, and what it will have cost. */
const piece = async () => {
  await openJob();
  const row = (await project.cellsOf('cost_ids'))[1];
  return ['작업 이름', '예산', '약정', '예상 완료 원가'].map(name => row[name] || '-').join(' ');
};

const setRule = async words => {
  await root.visit('list/res.company');
  await root.visit('form/res.company/1');
  await root.press('edit');
  await root.fill({job_budget_rule: words});
  await root.save();
  await root.settled();
};

await office.work({
  async 'everyone comes in'() {
    for (const person of [project, purchase, director, root]) await person.arrive();
  },

  async 'the one in charge plans what each piece may cost'() {
    await openJob();
    await project.press('run_plan');
    await project.press('edit');
    const rows = await project.lines('line_ids');
    assert.equal(rows.length, 4);
    await project.fillLine(rows[0], {amount: '3000000'});
    await project.fillLine(rows[1], {amount: '1000000'});
    await project.save();
    await project.settled();
    await project.shot('1-planned');
    await project.press('run_ask');
    await project.reads({state: '승인 기다림'});
    await project.shot('2-asked');
  },

  async 'the manager approves it, and it is closed'() {
    await director.today();
    await director.shot('3-to-approve');
    await director.take('승인할 예산', JOB, 'a');
    await director.shot('4-budget');
    await director.press('run_approve');
    await director.run();
    await director.reads({state: '승인'});
    await director.shot('5-approved');
    assert.match(await piece(), /외주 1,000,000 - 1,000,000$/);
    await project.shot('6-project');
  },

  async 'an order over the budget is given and told'() {
    const order = await draft(purchase, '1100000');
    await purchase.press('run_confirm');
    await purchase.reads({state: '발주함'});
    const page = await purchase.text('#main');
    assert.match(page, /예산을 넘은 발주입니다/);
    await purchase.shot('7-over');
    assert.match(await piece(), /외주 1,000,000 1,100,000 1,100,000$/);
    await project.shot('8-project-over');
    await project.today();
    await project.shot('9-told');
    await project.take('예산을 넘은 발주', '제작 외주');
    await project.today();
    assert.equal(await project.waiting('예산을 넘은 발주'), 0);
    await purchase.press('run_cancel');
    await purchase.run('[data-kind="danger"]');
    await purchase.reads({state: '취소'});
    assert.ok(order);
  },

  async 'the company wants an approval first'() {
    await setRule('approve');
    await root.shot('10-company');
    const order = await draft(purchase, '1100000');
    await purchase.press('run_confirm');
    await purchase.shot('11-refused');
    await purchase.reads({state: '작성 중'});
    await purchase.press('run_ask_budget');
    await purchase.shot('12-asked');
    assert.match(await purchase.text('#main'), /승인을 기다립니다/);
    await director.today();
    await director.shot('13-to-decide');
    await director.take('예산 초과 승인', '제작 외주', 'a');
    await director.shot('14-decide');
    await director.press('run_approve');
    await purchase.today();
    await purchase.visit(`form/purchase.order/${order}`);
    await purchase.shot('15-may-order');
    await purchase.press('run_confirm');
    await purchase.reads({state: '발주함'});
    await purchase.press('run_cancel');
    await purchase.run('[data-kind="danger"]');
  },

  async 'two people order the rest at once, and one of them gets it'() {
    await setRule('block');
    const orders = [await draft(purchase, '600000'), await draft(director, '600000')];
    await Promise.all([purchase.press('run_confirm'), director.press('run_confirm')]);
    await purchase.shot('16-one');
    await director.shot('17-other');
    // What was refused stands over the menu until somebody has read it.
    for (const person of [purchase, director]) await person.click('.shell-notice button');
    const states = [];
    for (const id of orders) {
      await director.today();
      await director.visit(`form/purchase.order/${id}`);
      states.push(await director.text(director.at('state')) ?? await director.text(director.at('header')));
    }
    assert.equal(states.filter(state => state.includes('발주함')).length, 1, states.join(' / '));
    assert.match(await piece(), /외주 1,000,000 600,000 1,000,000$/);
  },

  async 'a change is a paper of its own'() {
    await openJob();
    await project.press('run_plan');
    await project.press('edit');
    const rows = await project.lines('line_ids');
    await project.fill({reason: '외주 단가가 올랐습니다'});
    await project.fillLine(rows[1], {amount: '200000'});
    await project.save();
    await project.settled();
    await project.press('run_ask');
    await director.today();
    await director.take('승인할 예산', JOB, 'a');
    await director.press('run_approve');
    await director.run();
    await director.shot('18-change');
    assert.match(await piece(), /외주 1,200,000 600,000 1,200,000$/);
    await project.shot('19-both');
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

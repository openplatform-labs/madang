// Somebody starts, gets an account, works, and leaves while the page is still open. The administrator does it at two
// browsers, one at the office and one at the administration, and the new colleague sits at a third.
import assert from 'node:assert/strict';
import {openTeam} from './team.mjs';

const {office, team} = await openTeam('people', ['admin', 'root', 'purchase']);
const {admin, root, purchase} = team;
const newcomer = await office.person('newcomer');
const NAME = '신입사';
const PASSWORD = `new-${crypto.randomUUID()}`;
let employee;

await office.work({
  async 'everybody finds a colleague, without the file of the person'() {
    await Promise.all([admin.arrive(), root.arrive(), purchase.arrive()]);
    await purchase.visit('list/hr.employee');
    assert.ok((await purchase.rows()).some(row => row.includes('김영업')));
    assert.ok(!(await purchase.rows()).some(row => row.includes('오배송')), 'who left is still in the list');
    await purchase.shot('colleague-list');
    await purchase.openRow('김영업');
    assert.equal(await purchase.count(purchase.at('code')), 0);
    assert.equal(await purchase.count(purchase.at('timeline')), 0);
    await purchase.shot('colleague');
  },

  async 'a new employee is taken in'() {
    await admin.visit('list/hr.employee');
    await admin.shot('list');
    await admin.press('new');
    await admin.fill({name: NAME, department_id: '영업1팀', title: '영업 담당', manager_id: '정팀장', email: 'new@mosang.example', code: 'M010', hired_on: '2026-01-02'});
    await admin.shot('new');
    await admin.save();
    employee = await admin.saved('hr.employee');
    await admin.shot('employee');
  },

  async 'a number that is taken is refused beside its input'() {
    await admin.press('edit');
    await admin.fill({code: 'M001'});
    await admin.save();
    assert.match((await admin.errors()).join(' '), /같은 사원이 이미 있습니다/);
    await admin.shot('taken');
    await admin.fill({code: 'M010'});
    await admin.save();
    await admin.saved('hr.employee');
  },

  async 'the administrator gives an account and the new colleague logs in'() {
    await admin.visit(`form/hr.employee/${employee}`);
    assert.equal(await admin.count(admin.at('run_give_account')), 0, 'the office gives out no accounts');
    await root.visit(`form/hr.employee/${employee}`);
    await root.press('run_give_account');
    await root.fill({login: 'newcomer', password: PASSWORD});
    await root.shot('give-account', {full: false});
    await root.run();
    await root.reads({user_id: NAME});
    await newcomer.open('home');
    await newcomer.signIn('newcomer', PASSWORD);
    await newcomer.shown('home');
    await newcomer.visit(`form/hr.employee/${employee}`);
    assert.match(await newcomer.title(), new RegExp(NAME));
  },

  async 'the departments show who leads them and who is in them'() {
    await admin.visit('list/hr.department');
    await admin.shot('departments');
    await admin.openRow('영업1팀');
    assert.ok((await admin.rowsOf('employee_ids')).some(row => row.includes(NAME)));
    await admin.shot('department');
  },

  async 'who leaves is out at the next step'() {
    await admin.visit(`form/hr.employee/${employee}`);
    await admin.press('run_leave');
    await admin.shot('leave', {full: false});
    await admin.run();
    assert.match(await admin.toast(), /계정을 막았습니다/);
    await admin.shot('left');
    await newcomer.page.js(`window.location.hash = '#/list/hr.employee'`);
    await newcomer.shows('.m-login', 15000);
    await newcomer.signIn('newcomer', PASSWORD);
    assert.match(await newcomer.text('.m-login .m-error'), /맞지 않습니다/);
    newcomer.page.logs.length = 0;
  },

  async 'the boss who leaves is missed on the home screen'() {
    await admin.visit('list/hr.employee');
    await admin.openRow('정팀장');
    await admin.press('run_leave');
    await admin.run();
    await admin.today();
    assert.match(await admin.text('main'), /상사가 퇴사한 사원/);
    assert.match(await admin.text('main'), /부서장이 퇴사한 부서/);
    await admin.shot('home');
    await admin.visit('list/hr.employee?facets=lost_boss');
    await admin.openRow('김영업');
    await admin.shot('lost-boss');
  },

  async 'on a telephone nothing sticks out'() {
    await admin.page.size(360);
    await admin.shot('phone-form');
    await admin.visit('list/hr.employee');
    await admin.shot('phone-list');
    await admin.visit('list/hr.department');
    await admin.shot('phone-departments');
  },

  async 'every answer keeps to the schema, and nobody has logged an error'() {
    office.checkMessages();
    office.clean();
    admin.quiet();
    root.quiet();
    purchase.quiet();
  },
});

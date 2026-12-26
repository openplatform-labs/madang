// The first synchronization with a made up directory: the administrator links those who are here already, approves, and
// gives a password to somebody new.
import assert from 'node:assert/strict';
import {openTeam} from './team.mjs';

const {office, team} = await openTeam('sync', ['admin', 'sales']);
const {admin, sales} = team;

await office.work({
  async 'the home screen says that something waits'() {
    await Promise.all([admin.arrive(), sales.arrive()]);
    assert.match(await admin.text('main'), /승인할 동기화/);
    assert.ok(!/동기화/.test(await sales.text('main')), 'a seller is told of it');
    await admin.shot('home');
    await admin.visit('list/hr.directory');
    await admin.shot('directories');
    await admin.openRow('모의 AD');
    await admin.shot('directory');
  },

  async 'the plan is read'() {
    await admin.visit('list/hr.sync.run');
    await admin.openRow('승인 대기');
    await admin.shot('run');
    await admin.press('run_show_items');
    await admin.shows('main table');
    const names = (await admin.rows()).join(' ');
    assert.ok(names.includes('서신입') && names.includes('김영업'), `the plan leaves somebody out: ${names}`);
    await admin.shot('items');
  },

  async 'those who are here already are linked'() {
    await admin.visit('list/hr.sync.held');
    assert.equal((await admin.rows()).length, 8);
    await admin.shot('held');
    await admin.openRow('김영업');
    await admin.shot('item');
    await admin.press('run_link');
    await admin.run();
    await admin.visit('list/hr.sync.held');
    assert.equal((await admin.rows()).length, 7);
  },

  async 'the plan is approved'() {
    await admin.visit('list/hr.sync.run');
    await admin.openRow('승인 대기');
    await admin.press('run_approve');
    await admin.shot('ask', {full: false});
    await admin.run();
    assert.match(await admin.toast(), /동기화를 적용했습니다/);
    await admin.shot('applied');
  },

  async 'somebody new is here, and still needs a password'() {
    await admin.visit('list/hr.employee?facets=no_password');
    assert.ok((await admin.rows()).some(row => row.includes('서신입')));
    await admin.shot('no-password');
    await admin.visit('list/hr.employee');
    await admin.openRow('김영업');
    assert.match(await admin.text('main'), /AD와 이어진 사원입니다/);
    assert.equal(await admin.count(admin.at('run_leave')), 0);
    await admin.shot('linked');
    await admin.visit('list/res.users');
    await admin.openRow('서신입');
    assert.match(await admin.text('main'), /영업/);
    await admin.shot('user');
  },

  async 'on a telephone nothing sticks out'() {
    await admin.page.size(360);
    await admin.visit('list/hr.sync.run');
    await admin.shot('phone-runs');
    await admin.visit('list/hr.sync.held');
    await admin.shot('phone-held');
    await admin.visit('list/hr.directory');
    await admin.openRow('모의 AD');
    await admin.shot('phone-directory');
  },

  async 'every answer keeps to the schema, and nobody has logged an error'() {
    office.checkMessages();
    office.clean();
    admin.quiet();
    sales.quiet();
  },
});

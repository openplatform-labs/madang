// The first synchronization with a made up directory: the administrator links those who are here already, approves, and
// gives a password to somebody new.
import assert from 'node:assert/strict';
import {openTeam} from './team.mjs';

const {office, team} = await openTeam('sync', ['root', 'sales']);
const {root, sales} = team;

await office.work({
  async 'the home screen says that something waits'() {
    await Promise.all([root.arrive(), sales.arrive()]);
    assert.match(await root.text('main'), /승인할 동기화/);
    assert.ok(!/동기화/.test(await sales.text('main')), 'a seller is told of it');
    await root.shot('home');
    await root.visit('list/hr.directory');
    await root.shot('directories');
    await root.openRow('모의 AD');
    await root.shot('directory');
  },

  async 'the plan is read'() {
    await root.visit('list/hr.sync.run');
    await root.openRow('승인 대기');
    await root.shot('run');
    await root.press('run_show_items');
    await root.shows('main table');
    const names = (await root.rows()).join(' ');
    assert.ok(names.includes('서신입') && names.includes('김영업'), `the plan leaves somebody out: ${names}`);
    await root.shot('items');
  },

  async 'those who are here already are linked'() {
    await root.visit('list/hr.sync.held');
    assert.equal((await root.rows()).length, 8);
    await root.shot('held');
    await root.openRow('김영업');
    await root.shot('item');
    await root.press('run_link');
    await root.run();
    await root.visit('list/hr.sync.held');
    assert.equal((await root.rows()).length, 7);
  },

  async 'the plan is approved'() {
    await root.visit('list/hr.sync.run');
    await root.openRow('승인 대기');
    await root.press('run_approve');
    await root.shot('ask', {full: false});
    await root.run();
    assert.match(await root.toast(), /동기화를 적용했습니다/);
    await root.shot('applied');
  },

  async 'somebody new is here, and still needs a password'() {
    await root.visit('list/hr.employee?facets=no_password');
    assert.ok((await root.rows()).some(row => row.includes('서신입')));
    await root.shot('no-password');
    await root.visit('list/hr.employee');
    await root.openRow('김영업');
    assert.match(await root.text('main'), /AD와 이어진 사원입니다/);
    assert.equal(await root.count(root.at('run_leave')), 0);
    await root.shot('linked');
    await root.visit('list/res.users');
    await root.openRow('서신입');
    assert.match(await root.text('main'), /영업/);
    await root.shot('user');
  },

  async 'on a telephone nothing sticks out'() {
    await root.page.size(360);
    await root.visit('list/hr.sync.run');
    await root.shot('phone-runs');
    await root.visit('list/hr.sync.held');
    await root.shot('phone-held');
    await root.visit('list/hr.directory');
    await root.openRow('모의 AD');
    await root.shot('phone-directory');
  },

  async 'every answer keeps to the schema, and nobody has logged an error'() {
    office.checkMessages();
    office.clean();
    root.quiet();
    sales.quiet();
  },
});

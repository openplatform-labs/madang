// What stage 5-3 of docs/PROJECTS.md asks for, as people meet it: who is in charge writes what is to happen when a task
// changes, the others hear of it and get it to do, nobody hears of what they can't see, and a rule that can't do its part
// takes nothing back.
// From extensions/: node test/project-automation.mjs platform/target/release/madang platform/assets
// With DATABASE and DATABASE_PASSWORD_FILE the records are in that PostgreSQL, which has to be empty.
import assert from 'node:assert/strict';
import {randomUUID} from 'node:crypto';
import {mkdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(join(target, 'project-automation'), {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const NEW = resolve('packages/project.madang');
const [MODEL, PROJECT, TASK, RULE] = ['ir.module', 'project.project', 'project.task', 'project.automation'];
const PRIMARY = 'dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)';
const LAST = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
const data = join(work, 'data');
const out = join(target, 'project-automation');
const password = randomUUID();
const store = process.env.DATABASE ? ['--database', process.env.DATABASE, '--database-password-file', process.env.DATABASE_PASSWORD_FILE] : [];
const docs = {};
let server;

async function as(login, check) {
  const page = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const office = await server.ready;
    const person = {page, ...hands(page, login === 'admin' ? server.admin : office, `${out}/`)};
    await page.size(1440);
    await person.open();
    await person.signIn(login, password);
    await person.shown('home');
    await check(person);
    person.quiet(/^dialog: beforeunload$/);
  } catch (error) {
    await page.shot(join(out, `failed-${login}.png`), {full: false}).catch(() => {});
    throw error;
  } finally {
    await page.close();
  }
}

async function confirm(person, button = PRIMARY) {
  await person.shows(button);
  await person.click(button);
  await person.page.wait(`!document.querySelector('dialog[open]')`);
  await person.settled();
}

async function again() {
  server.child.kill('SIGTERM');
  await server.ended;
  server = start(['--data', data, ...store], {MADANG_ADMIN_PASSWORD: password});
  await server.ready;
}


/** A new rule with these answers. What others depend on comes first. */
async function rule(person, answers) {
  await person.visit(`form/${RULE}/new`);
  await person.fill(answers);
  await person.save();
  return `form/${RULE}/${await person.saved(RULE)}`;
}

async function task(person, project, title, assignee) {
  await person.visit(project);
  await person.press('run_add_task');
  await person.fill({title});
  await confirm(person);
  await person.visit(`list/${TASK}?q=${encodeURIComponent(title)}`);
  const at = `form/${TASK}/${await person.page.js(`document.querySelector('madang-table tr[data-id]').dataset.id`)}`;
  if (assignee) await hand(person, at, assignee);
  return at;
}

async function hand(person, at, assignee) {
  await person.visit(at);
  await person.press('run_assign');
  await person.fill({person: assignee});
  await confirm(person);
}

const home = async person => {
  await person.visit('home');
  return (await person.text('#main')).replace(/\s+/g, ' ');
};

const checks = {
  async 'the module is in use, with a team'() {
    server = start(['--data', data, '--demo', ...store], {MADANG_ADMIN_PASSWORD: password});
    await as('admin', async person => {
      await person.visit(`list/${MODEL}`);
      await person.press('new');
      await person.shows(`${person.at('text')} input[type="file"]`);
      await person.page.js(`(async () => {
        const input = document.querySelector('${person.at('text')} input[type="file"]');
        const files = new DataTransfer();
        files.items.add(new File([${JSON.stringify(readFileSync(NEW, 'utf8'))}], 'project.madang'));
        input.files = files.files;
        input.dispatchEvent(new Event('change', {bubbles: true}));
        await new Promise(done => setTimeout(done, 100));
      })()`);
      await person.save();
      await person.saved(MODEL);
      await person.press('run_install');
      await confirm(person, LAST);
    });
    await again();
    await as('admin', async person => {
      await person.visit('list/res.users');
      const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes('서납품')).dataset.id`);
      await person.visit(`form/res.users/${id}`);
      await person.press('edit');
      await person.fill({group_ids: '프로젝트 책임'});
      await person.save();
      await person.saved('res.users');
      for (const [name, login, group] of [['한도면', 'drawer', '작업 담당'], ['구경민', 'looker', '프로젝트 조회']]) {
        await person.visit('form/res.users/new');
        await person.fill({name, login, email: `${login}@mosang.example`, group_ids: group});
        await person.save();
        await person.saved('res.users');
        await person.click('madang-notice button');
        await person.shows('dialog[open]');
        await person.page.click('dialog[open] input');
        await person.page.type(password);
        await confirm(person);
      }
    });
  },

  async 'who is in charge writes the rules, and the form asks only for what a rule uses'() {
    await as('project', async person => {
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '공장 이전', customer_id: '푸른고래섬 문구점'});
      await person.save();
      docs.project = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      await person.visit(`form/${RULE}/new`);
      const there = async () => Object.fromEntries(await Promise.all(['when_state', 'what', 'days', 'to_followers'].map(async id => [id, await person.page.js(`+!!document.querySelector('${person.at(id)} :is(input, select)')?.checkVisibility()`)])));
      assert.deepEqual(await there(), {when_state: 1, what: 0, days: 0, to_followers: 1});
      await person.fill({cause: 'assignee_id', does: 'todo'});
      assert.deepEqual(await there(), {when_state: 0, what: 1, days: 1, to_followers: 0});
      await person.fill({name: '맡으면 일정부터', scope_id: '공장 이전', to_assignee_id: true, what: '일정 적기', days: '2'});
      await person.shot('1-new');
      await person.save();
      await person.saved(RULE);
      docs.tell = await rule(person, {name: '끝나면 책임자에게', scope_id: '공장 이전', when_state: 'done', to_project_id_owner_id: true});
      await person.shot('2-rule');
      // Without anybody it is for nobody, and says so.
      await person.visit(`form/${RULE}/new`);
      await person.fill({name: '누구에게도', scope_id: '공장 이전', when_state: 'done'});
      await person.save();
      assert.match(await person.text('#main'), /누구에게 할지 한 사람 이상 정하십시오/);
    });
    await as('project', async person => {
      await person.visit(`list/${RULE}`);
      assert.equal((await person.rows()).length, 2);
    });
  },

  async 'the others get it to do and hear of it, once'() {
    await as('project', async person => { docs.task = await task(person, docs.project, '도면 그리기', '한도면'); });
    await as('drawer', async person => {
      const text = await home(person);
      assert.equal(text.split('일정 적기').length, 3, text);
      await person.shot('3-to-do');
      await person.visit(docs.task);
      await person.press('run_complete');
    });
    await as('project', async person => {
      const text = await home(person);
      assert.equal(text.split("자동화 '끝나면 책임자에게'").length, 2, text);
      await person.shot('4-news');
      await person.visit(docs.task);
      // Who did it stands beside the name of the rule.
      const log = (await person.text('#main')).replace(/\s+/g, ' ');
      assert.match(log, /자동화 '끝나면 책임자에게': 서납품에게 알림/);
      assert.match(log, /자동화 '맡으면 일정부터': 한도면에게 할 일 맡김: 일정 적기/);
      await person.shot('5-history');
    });
  },

  async 'nobody hears of what they can not see, and the work stays'() {
    await as('project', async person => {
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '비밀 기획안', customer_id: '푸른고래섬 문구점', private: true});
      await person.save();
      docs.secret = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      docs.failing = await rule(person, {name: '시작하면 구경민에게', scope_id: '비밀 기획안', when_state: 'running', person_id: '구경민'});
      await rule(person, {does: 'todo', name: '시작하면 살펴보기', scope_id: '비밀 기획안', when_state: 'running', person_id: '구경민', what: '비밀 살펴보기'});
      docs.hidden = await task(person, docs.secret, '비밀 초안');
      await person.visit(docs.hidden);
      await person.press('run_start');
      await person.reads({state: '진행 중'});
      await person.visit(docs.failing);
      assert.match(await person.text('#main'), /구경민에게는 보내지 않았습니다/);
      assert.match(await person.text('#main'), /사람이 한 일은 그대로 남아 있습니다/);
      await person.shot('6-trouble');
      await person.visit(`list/${RULE}`);
      await person.shot('7-list');
    });
    await as('looker', async person => {
      assert.doesNotMatch(await home(person), /비밀|자동화/);
      await person.visit(`list/${RULE}`);
      const rows = (await person.rows()).join(' ');
      assert.match(rows, /끝나면 책임자에게/);
      assert.doesNotMatch(rows, /비밀|시작하면/);
      await person.visit(docs.tell);
      assert.equal(await person.count(`${person.at('edit')} button`), 0);
    });
  },

  async 'a telephone shows it'() {
    await as('project', async person => {
      for (const [name, place] of [['8-narrow-rule', docs.failing], ['9-narrow-list', `list/${RULE}`]]) {
        await person.page.size(390, 844);
        await person.visit(place);
        await person.shot(name);
      }
    });
  },

  async 'the data is sound'() {
    server.child.kill('SIGTERM');
    await server.ended;
    assert.doesNotMatch(server.log, / (error|warn) /);
    if (store.length) return;
    const check = start(['--data', data, '--check-data']);
    assert.equal(await check.ended, 0, check.log);
  },
};
let isBroken = false;
// Each builds on the one before it.
await run(Object.fromEntries(Object.entries(checks).map(([name, check]) => [name, async () => {
  if (isBroken) throw Object.assign(new Error(), {stack: 'not tried'});
  isBroken = true;
  await check();
  isBroken = false;
}])));

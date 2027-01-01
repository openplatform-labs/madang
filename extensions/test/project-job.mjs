// What stage 5-1 of docs/PROJECTS.md asks for, as people meet it. Projects and tasks 1.0.0 are in use and give way to the
// version of today. What there was stays. Then a team finishes tasks for a contract, and its progress follows.
// From extensions/: node test/project-job.mjs platform/target/release/madang platform/assets
import assert from 'node:assert/strict';
import {randomUUID} from 'node:crypto';
import {mkdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(join(target, 'project-job'), {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const [OLD, NEW] = ['updates/old/project.madang', 'packages/project.madang'].map(it => resolve(it));
const [MODEL, PROJECT, TASK, ELEMENT] = ['ir.module', 'project.project', 'project.task', 'job.element'];
const CONTRACT = '포장 설비 납품';
const PRIMARY = 'dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)';
const data = join(work, 'data');
const out = join(target, 'project-job');
const password = randomUUID();
const docs = {};
let server;
let before;

/** Every session ends with a new start, so each check begins with a new one. */
async function as(login, check) {
  const page = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const office = await server.ready;
    const person = {page, ...hands(page, login === 'admin' ? server.admin : office, `${out}/`)};
    await page.size(1280);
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

async function upload(person, file) {
  await person.visit(`list/${MODEL}`);
  await person.press('new');
  await person.shows(`${person.at('text')} input[type="file"]`);
  await person.page.js(`(async () => {
    const input = document.querySelector('${person.at('text')} input[type="file"]');
    const files = new DataTransfer();
    files.items.add(new File([${JSON.stringify(readFileSync(file, 'utf8'))}], 'project.madang'));
    input.files = files.files;
    input.dispatchEvent(new Event('change', {bubbles: true}));
    await new Promise(done => setTimeout(done, 100));
  })()`);
  await person.save();
  return `form/${MODEL}/${await person.saved(MODEL)}`;
}

const LAST = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';

async function again() {
  server.child.kill('SIGTERM');
  await server.ended;
  server = start(['--data', data], {MADANG_ADMIN_PASSWORD: password});
  await server.ready;
}

/** The address of a document with these words in a list. */
async function place(person, model, words, query = '') {
  await person.visit(`list/${model}${query}`);
  const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes(${JSON.stringify(words)}))?.dataset.id`);
  assert.ok(id, `${words} is not in ${model}`);
  return `form/${model}/${id}`;
}

async function addTask(person, at, values) {
  await person.visit(at);
  await person.press('run_add_task');
  await person.fill(values);
  await confirm(person);
  return place(person, TASK, values.title);
}

async function edit(person, at, values) {
  await person.visit(at);
  await person.press('edit');
  await person.fill(values);
  await person.save();
  await person.saved(at.split('/')[1]);
}

async function assign(person, at, name) {
  await person.visit(at);
  await person.press('run_assign');
  await person.fill({person: name});
  await confirm(person);
}

async function finish(person, at) {
  await person.visit(at);
  await person.press('run_complete');
  await person.reads({state: '완료'});
}

const clean = row => row.replace(/\s+/g, ' ').trim();
const readings = async person => (await person.page.js(`[...document.querySelectorAll('${person.at('progress_ids')} [data-row]')].map(r => [...r.children].map(c => readable(c)).join(' '))`)).map(clean);

/** What has to be the same with the new version. */
async function look() {
  const found = {};
  await as('project', async person => {
    for (const at of [docs.inside, docs.drawer, docs.shelf]) {
      await person.visit(at);
      found[at] = {};
      for (const id of ['name', 'state', 'assignee_id', 'total_hours', 'progress', 'customer_id', 'project_id']) found[at][id] = await person.text(person.at(id));
    }
    await person.visit('list/project.time');
    found.times = await person.rows();
    assert.equal(found.times.length, 1);
  });
  return found;
}

const checks = {
  async 'version 1.0.0 is in use'() {
    server = start(['--data', data, '--demo'], {MADANG_ADMIN_PASSWORD: password});
    await as('admin', async person => {
      docs.module = await upload(person, OLD);
      await person.press('run_install');
      await confirm(person, LAST);
    });
    await again();
    await as('admin', async person => {
      await edit(person, await place(person, 'res.users', '서납품'), {group_ids: '프로젝트 책임'});
      await person.visit('form/res.users/new');
      await person.fill({name: '한도면', login: 'drawer', email: 'drawer@mosang.example', group_ids: '작업 담당'});
      await person.save();
      await person.saved('res.users');
      await person.click('madang-notice button');
      await person.shows('dialog[open]');
      await person.page.click('dialog[open] input');
      await person.page.type(password);
      await confirm(person);
    });
    await as('project', async person => {
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '사무실 정리', customer_id: '푸른고래섬 문구점'});
      await person.save();
      docs.inside = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      docs.drawer = await addTask(person, docs.inside, {title: '서랍 비우기'});
      docs.shelf = await addTask(person, docs.inside, {title: '선반 달기'});
      await assign(person, docs.shelf, '한도면');
      await finish(person, docs.drawer);
      await person.visit('form/project.time/new');
      await person.fill({task_id: '서랍 비우기', hours: '1.5'});
      await person.save();
      await person.saved('project.time');
    });
    before = await look();
  },

  async 'the new version says that it counts, and what there was stays'() {
    await as('admin', async person => {
      const at = await upload(person, NEW);
      for (let i = 0; /복사본에서 새 버전을 열어 보는 중/.test(await person.text('body')); i++) {
        assert.ok(i < 100, server.log);
        await person.page.sleep(100);
        await person.press('run_look');
      }
      await person.visit(at);
      const gains = await person.text(person.at('gains'));
      assert.match(gains, /진척에 넣을 것을 셈: job\.element ← project\.task/);
      await person.shot('1-new-version');
      await person.press('run_exchange');
      await confirm(person, LAST);
    });
    await again();
    await as('admin', async person => {
      await person.visit(docs.module);
      await person.reads({state: '사용 중', version: '1.6.0'});
    });
    assert.deepEqual(await look(), before);
  },

  async 'work inside goes on as before'() {
    await as('drawer', async person => finish(person, docs.shelf));
    await as('project', async person => {
      await person.visit(docs.inside);
      await person.reads({progress: '100'});
      assert.match(await person.text('#main'), /비어 있는 항목: 수주 프로젝트/);
      await person.shot('2-inside');
    });
  },

  async 'a contract is worked on by a team'() {
    await as('project', async person => {
      docs.element = await place(person, ELEMENT, '설치', '?view=table');
      await edit(person, docs.element, {way: 'tasks'});
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '설비 설치', customer_id: '푸른고래섬 문구점', job_id: CONTRACT});
      await person.save();
      docs.project = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      docs.tasks = [];
      for (const title of ['기초 치기', '기계 앉히기', '배선하기']) {
        const at = await addTask(person, docs.project, {title, element: '설치'});
        await assign(person, at, '한도면');
        docs.tasks.push(at);
      }
      await person.visit(docs.tasks[0]);
      await person.shot('3-task');
      await person.visit(docs.element);
      assert.equal(await person.count(person.at('run_measure')), 0, 'nobody says it by hand');
      await person.reads({project_task_ids_done: '0', project_task_ids_all: '3'});
      assert.deepEqual(await readings(person), []);
      // The pieces and the contract lead to the tasks of the team as well.
      const team = () => person.texts('[data-related="project_tasks"] strong');
      assert.deepEqual(await team(), ['3']);
      await person.visit(await place(person, 'job.job', CONTRACT));
      assert.deepEqual(await team(), ['3']);
      await person.click('[data-related="project_tasks"]');
      await person.page.wait(`document.getElementById('main').dataset.location.startsWith('list/${TASK}')`);
      await person.settled();
      for (const title of ['기초 치기', '기계 앉히기', '배선하기']) assert.match(await person.text('#main'), new RegExp(title));
    });
  },

  async 'what the team finishes is the progress'() {
    await as('drawer', async person => {
      await finish(person, docs.tasks[0]);
      await finish(person, docs.tasks[1]);
      // Of the contract itself he sees nothing.
      await person.page.js(`window.location.hash = '#/${docs.element}'`);
      await person.page.sleep(300);
      await person.settled();
      assert.doesNotMatch(await person.text('#main'), /진척/);
    });
    await as('project', async person => {
      await person.visit(docs.element);
      await person.reads({percent: '66.66', project_task_ids_done: '2', project_task_ids_all: '3'});
      const rows = await readings(person);
      assert.equal(rows.length, 2);
      assert.match(rows[0], /66\.66.*2 \/ 3건.*한도면/);
      await person.shot('4-progress');
      await person.visit(docs.tasks[2]);
      await person.press('run_cancel');
      await person.settled();
      await person.visit(docs.element);
      await person.reads({percent: '100', project_task_ids_all: '2'});
      await person.visit(`${docs.element.replace('form', 'list').replace(/\/\d+$/, '')}`);
      await person.shows('.gantt-plot');
      await person.shot('5-schedule');
      await person.page.size(390);
      await person.visit(docs.element);
      await person.shot('6-narrow');
    });
  },

  async 'the data is sound'() {
    server.child.kill('SIGTERM');
    await server.ended;
    assert.doesNotMatch(server.log, / (error|warn) /);
    const check = start(['--data', data, '--check-data']);
    assert.equal(await check.ended, 0, check.log);
  },
};
let isBroken = false;
// Each builds on the one before it.
await run(Object.fromEntries(Object.entries(checks).map(([name, check]) => [name, async () => {
  assert.ok(!isBroken, 'not tried');
  isBroken = true;
  await check();
  isBroken = false;
}])));

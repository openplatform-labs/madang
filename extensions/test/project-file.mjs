// The plain program with projects and tasks as a bundle: the nine points of project/ACCEPTANCE.md, as people meet them.
// From extensions/: node test/project-file.mjs platform/target/release/madang platform/assets [hundred]
import assert from 'node:assert/strict';
import {createHash, randomUUID} from 'node:crypto';
import {copyFileSync, mkdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const FILE = resolve('packages/project.madang');
const PROJECT = 'project.project';
const TASK = 'project.task';
const TIME = 'project.time';
const MILESTONE = 'project.milestone';
const PEOPLE = {ga: ['책임가', '프로젝트 책임'], na: ['책임나', '프로젝트 책임'], da: ['담당다', '작업 담당'],
  ra: ['담당라', '작업 담당'], ma: ['직원마', '프로젝트 조회']};
const data = join(work, 'data');
const out = join(target, 'project-file');
const password = randomUUID();
const sum = path => createHash('sha256').update(readFileSync(path)).digest('hex');
const program = sum(resolve(process.argv[2]));
const pages = [];
const tasks = {};
let server;
let ga, na, da, ra, ma;
let project;

async function person(login, address) {
  const page = await launch(join(work, `chrome-${login}`));
  pages.push(page);
  const it = {page, ...hands(page, address, `${out}/`)};
  await page.size(1280);
  await it.open();
  await it.signIn(login, password);
  await it.shown('home');
  return it;
}

const id = async (who, model) => `form/${model}/${await who.saved(model)}`;

async function newProject(who, name, isPrivate = false) {
  await who.visit(`form/${PROJECT}/new`);
  await who.fill({name, customer_id: '푸른고래섬 문구점'});
  if (isPrivate) await who.fill({private: true});
  await who.save();
  return id(who, PROJECT);
}

async function confirm(who) {
  await who.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await who.page.wait(`!document.querySelector('dialog[open]')`);
  await who.settled();
}

async function newTask(who, place, name) {
  await who.visit(place);
  await who.press('run_add_task');
  await who.fill({title: name});
  await confirm(who);
}

/** The address of a document that this person sees in a list. */
async function place(who, model, name) {
  await who.visit(`list/${model}`);
  const found = await who.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes(${JSON.stringify(name)}))?.dataset.id`);
  assert.ok(found, `${name} is not in ${model}`);
  return `form/${model}/${found}`;
}

async function edit(who, at, values) {
  await who.visit(at);
  await who.press('edit');
  await who.fill(values);
  await who.save();
}

/** What the screen says against it. Then the change is dropped. */
async function refused(who, words) {
  const said = [await who.text('madang-notice'), await who.toast(), ...(await who.errors())].join(' ');
  assert.match(said, words);
  await who.open();
  await who.shown('home');
}

async function assign(at, name) {
  await ga.visit(at);
  await ga.press('run_assign');
  await ga.fill({person: name});
  await confirm(ga);
}

async function press(who, at, button) {
  await who.visit(at);
  await who.press(`run_${button}`);
}

async function spend(who, task, hours) {
  await who.visit(`form/${TIME}/new`);
  await who.fill({task_id: task, hours});
  await who.save();
}

/** None of the names is on the screens of a person who has nothing to do with the project. */
async function sees(who, secret, expected) {
  for (const [at, name] of secret) {
    const model = at.split('/')[1];
    await who.visit(`list/${model}`);
    assert.equal((await who.text('body')).includes(name), expected, `${name} in the list`);
    await who.page.click('.command cds-ng-search');
    await who.page.type(name);
    await who.page.sleep(400);
    await who.settled();
    assert.equal((await who.texts('.command-hits [role=option]')).join().includes(name), expected, `${name} in the command line`);
    await who.page.key('Escape');
    await who.page.js(`window.location.hash = '#/${at}'`);
    await who.page.sleep(200);
    await who.settled();
    assert.equal((await who.text('#main')).includes(name), expected, `${name} at its address`);
    await who.visit('home');
  }
}

const isLong = process.argv[4] === 'hundred';
const checks = {
  async 'the module is allowed, and five people get their parts'() {
    mkdirSync(join(data, 'modules'), {recursive: true});
    copyFileSync(FILE, join(data, 'modules', 'project.madang'));
    server = start(['--data', data, '--demo', '--approve-module', `project:${sum(FILE)}`], {MADANG_ADMIN_PASSWORD: password});
    const office = await server.ready;
    const root = await person('admin', server.admin);
    for (const [login, [name, group]] of Object.entries(PEOPLE)) {
      await root.visit('form/res.users/new');
      await root.fill({name, login, email: `${login}@mosang.example`, group_ids: group});
      await root.save();
      await root.saved('res.users');
      await root.click('madang-notice button');
      await root.shows('dialog[open]');
      await root.page.click('dialog[open] input');
      await root.page.type(password);
      await root.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await root.page.wait(`!document.querySelector('dialog[open]')`);
    }
    // One after another, as the program refuses to check many passwords at the same time.
    const all = [];
    for (const login of Object.keys(PEOPLE)) all.push(await person(login, office));
    [ga, na, da, ra, ma] = all;
  },

  async '1 a task goes from the project to its end'() {
    project = await newProject(ga, '홈페이지 개편');
    for (const name of ['시안 그리기', '원고 쓰기', '검수 받기', '공개하기']) {
      await newTask(ga, project, name);
      tasks[name] = await place(ga, TASK, name);
    }
    await ga.visit(project);
    await ga.shot('project');
    const at = tasks['시안 그리기'];
    await assign(at, '담당다');
    await edit(ga, at, {due_date: '2020-01-02', priority: 'high'});
    await ga.saved(TASK);
    for (const facet of ['remaining', 'mine', 'overdue']) {
      await da.visit(`list/${TASK}?facets=${facet}`);
      assert.match(await da.text('madang-table'), /시안 그리기/, facet);
    }
    await press(da, at, 'start');
    await da.reads({state: '진행 중'});
    await press(da, at, 'complete');
    await da.reads({state: '완료'});
    await da.shot('task');
  },

  async '2 the hours add up'() {
    await spend(da, '시안 그리기', '1.5');
    await da.saved(TIME);
    await spend(da, '시안 그리기', '0.25');
    const second = await id(da, TIME);
    await assign(tasks['원고 쓰기'], '담당라');
    await spend(ra, '원고 쓰기', '2');
    const third = await id(ra, TIME);
    await ga.visit(project);
    await ga.reads({total_hours: '3.75'});
    await edit(da, second, {hours: '0.5'});
    await da.saved(TIME);
    await ga.visit(tasks['시안 그리기']);
    await ga.reads({total_hours: '2'});
    await ga.visit(project);
    await ga.reads({total_hours: '4'});
    await spend(da, '시안 그리기', '0');
    await refused(da, /0보다 커야/);
    await ra.visit(third);
    await ra.press('run_delete');
    if (await ra.count('dialog[open]')) await ra.click('dialog[open] > .dialog-actions button');
    await ga.visit('home');
    await ga.visit(project);
    await ga.reads({total_hours: '2'});
  },

  async '3 the progress counts what is done of what was not dropped'() {
    await ga.reads({progress: '25'});
    const small = await newProject(ga, '세 가지 일');
    for (const name of ['하나째', '둘째', '셋째']) await newTask(ga, small, name);
    for (const [name, button, percent] of [['하나째', 'complete', '33'], ['둘째', 'complete', '67'], ['셋째', 'cancel', '100']]) {
      await press(ga, await place(ga, TASK, name), button);
      await ga.visit(small);
      await ga.reads({progress: percent});
    }
  },

  async '4 what is left holds the end back'() {
    const at = tasks['공개하기'];
    await ga.visit(at);
    await ga.press('edit');
    await ga.addLine('dependency_ids', {before_id: '원고 쓰기'});
    await ga.save();
    await ga.saved(TASK);
    await edit(ga, tasks['검수 받기'], {parent_id: '공개하기'});
    await ga.saved(TASK);
    await press(ga, at, 'complete');
    await ga.shot('held-back', {full: false});
    await refused(ga, /선행 작업이 남아 있으면|하위 작업이 남아 있으면/);
    await press(ga, tasks['원고 쓰기'], 'complete');
    await press(ga, at, 'complete');
    await refused(ga, /하위 작업이 남아 있으면 상위 작업을 완료 상태로 둘 수 없습니다/);
    // 7: the same at the form, without the button.
    await edit(ga, at, {state: 'done'});
    await refused(ga, /하위 작업이 남아 있으면 상위 작업을 완료 상태로 둘 수 없습니다/);
  },

  async '5 two tasks do not wait for each other'() {
    for (const [task, other] of [['공개하기', '검수 받기'], ['검수 받기', '공개하기']]) {
      await ga.visit(tasks[task]);
      await ga.press('edit');
      await ga.addLine('dependency_ids', {before_id: other});
      await ga.save();
      if (task === '공개하기') await ga.saved(TASK);
    }
    await refused(ga, /서로의 완료를 기다릴 수 없습니다/);
    await edit(ga, tasks['공개하기'], {parent_id: '검수 받기'});
    await refused(ga, /서로의 하위 작업/);
  },

  async '6 a milestone waits for its tasks'() {
    await ga.visit(`form/${MILESTONE}/new`);
    await ga.fill({name: '새 화면 공개', project_id: '홈페이지 개편'});
    await ga.save();
    const milestone = await id(ga, MILESTONE);
    for (const name of ['검수 받기', '공개하기']) {
      await edit(ga, tasks[name], {milestone_id: '새 화면 공개'});
      await ga.saved(TASK);
    }
    await press(ga, milestone, 'achieve');
    await refused(ga, /남은 작업이 연결된 마일스톤은 달성 상태로 둘 수 없습니다/);
    await press(ga, tasks['검수 받기'], 'complete');
    await press(ga, tasks['공개하기'], 'complete');
    await ga.reads({state: '완료'});
    await press(ga, milestone, 'achieve');
    await ga.reads({state: '달성'});
    await newTask(ga, project, '늦은 일');
    tasks['늦은 일'] = await place(ga, TASK, '늦은 일');
    await edit(ga, tasks['늦은 일'], {milestone_id: '새 화면 공개'});
    await refused(ga, /남은 작업이 연결된 마일스톤은 달성 상태로 둘 수 없습니다/);
  },

  async '8 each does what is his'() {
    await assign(tasks['늦은 일'], '담당라');
    for (const who of [na, da, ma]) {
      await who.visit(project);
      assert.equal(await who.count(who.at('edit')), 0);
      await who.visit(tasks['늦은 일']);
      assert.equal(await who.count(who.at('edit')), 0);
      assert.equal(await who.count(who.at('run_assign')), 0);
    }
    // Whose task it is not finds no button for it, since 1.3.0.
    await da.visit(tasks['늦은 일']);
    for (const button of ['start', 'complete', 'cancel']) assert.equal(await da.count(da.at(`run_${button}`)), 0);
    await press(ra, tasks['늦은 일'], 'complete');
    await ra.reads({state: '완료'});
  },

  async '9 a private project is for its people'() {
    const at = await newProject(ga, '비밀 기획안', true);
    await newTask(ga, at, '비밀 초안');
    const task = await place(ga, TASK, '비밀 초안');
    await ga.visit(`form/${MILESTONE}/new`);
    await ga.fill({name: '비밀 검수일', project_id: '비밀 기획안'});
    await ga.save();
    const milestone = await id(ga, MILESTONE);
    await assign(task, '담당다');
    await spend(da, '비밀 초안', '3');
    const time = await id(da, TIME);
    await da.visit(`list/${TIME}`);
    const label = (await da.text('madang-table')).match(/PT-\d+(?=\s*비밀 초안)/)[0];
    const secret = [[at, '비밀 기획안'], [task, '비밀 초안'], [milestone, '비밀 검수일'], [time, label]];
    await sees(da, secret, true);
    await sees(ma, secret, false);
    await sees(na, secret, false);
    await edit(ga, at, {participant_first_id: '직원마'});
    await ga.saved(PROJECT);
    await sees(ma, secret, true);
    await ma.visit(at);
    await ma.shot('private');
    await ga.visit(at);
    await ga.press('edit');
    await ga.write(`${ga.at('participant_first_id')} input`, '');
    await ga.save();
    await ga.saved(PROJECT);
    await sees(ma, secret, false);
  },

  async '3 a hundred tasks, one at a time'() {
    const at = await newProject(ga, '백 가지 일');
    for (let n = 1; n <= 100; n++) await newTask(ga, at, `백일 ${String(n).padStart(3, '0')}`);
    const first = Number((await place(ga, TASK, '백일 100')).match(/\d+$/)[0]) - 99;
    for (let n = 0; n < 60; n++) await press(ga, `form/${TASK}/${first + n}`, n < 40 ? 'complete' : 'cancel');
    await ga.visit(at);
    await ga.reads({progress: '50'});
    await ga.shot('hundred');
  },
};
const [first, ...rest] = Object.keys(checks);
const chosen = [first, ...rest.filter(name => name.includes('hundred') === isLong)];
let isBroken = false;
// Each builds on the one before it.
await run(Object.fromEntries(chosen.map(name => [name, async () => {
  assert.ok(!isBroken, 'not tried');
  isBroken = true;
  await checks[name]();
  isBroken = false;
}])), async () => {
  await Promise.all(pages.map(page => page.close()));
  assert.equal(sum(resolve(process.argv[2])), program, 'the program is another one');
});

// New versions of two modules come in through the page of the administration while the old ones have documents:
// updates/ACCEPTANCE.md. Then the program is killed at many moments of an exchange, and what it starts with next is looked at.
// From extensions/: node test/update-page.mjs platform/target/release/madang platform/assets [bundler]
// With platform/tools/rattle-program.sh in place of the program, `bundler` is a program of this machine that makes the
// bundles. Its data is on another machine then, so nothing is killed.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {createHash, randomUUID} from 'node:crypto';
import {cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const isHere = !process.argv[2].endsWith('.sh');
const bundler = resolve(process.argv[4] ?? process.argv[2]);
const MODEL = 'ir.module';
const CONFIRM = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
const out = join(target, 'update-page');
const data = join(work, 'data');
const password = randomUUID();
const sum = path => createHash('sha256').update(readFileSync(path)).digest('hex');
const NEW = {manufacturing: bundle('manufacturing'), project: bundle('project')};
const OLD = {manufacturing: resolve('packages/manufacturing.mod'), project: resolve('updates/old/project.madang')};
const PEOPLE = {ga: ['책임가', '프로젝트 책임'], na: ['책임나', '프로젝트 책임'], da: ['담당다', '작업 담당'], ra: ['담당라', '작업 담당']};
const module = {};
const docs = {};
let server;

/** Makes the bundle of a new version, `change` is one of wrong/changes.json. */
function bundle(name, change) {
  const folder = join(work, change?.name ?? name);
  cpSync(resolve('updates', name), folder, {recursive: true});
  if (change) {
    const file = join(folder, change.file);
    const text = readFileSync(file, 'utf8');
    assert.equal(text.split(change.old).length, 2, change.name);
    writeFileSync(file, text.replace(change.old, change.new));
  }
  const file = `${folder}.madang`;
  execFileSync(bundler, ['--bundle-module', folder, '--output', file]);
  return file;
}

/** Someone at one of the two channels. Every session ends with a new start, so each check begins with a new one. */
async function as(login, check) {
  const chrome = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const office = await server.ready;
    const person = {page: chrome, ...hands(chrome, login === 'admin' ? server.admin : office, `${out}/`)};
    await chrome.size(1280);
    await person.open();
    await person.signIn(login, password);
    await person.shown('home');
    await check(person);
    // Leaving what was refused asks once more.
    person.quiet(/^dialog: beforeunload$/);
  } finally {
    await chrome.close();
  }
}

/** The same administrator at the daily work. */
async function office(check) {
  const {admin} = server;
  server.admin = await server.ready;
  try {
    await as('admin', check);
  } finally {
    server.admin = admin;
  }
}

async function confirm(person) {
  await person.shows(CONFIRM);
  await person.click(CONFIRM);
  await person.settled();
}

async function restart(person) {
  const before = server.log.split('ready at').length;
  const began = Date.now();
  await person.press('run_restart');
  await confirm(person);
  for (let i = 0; server.log.split('ready at').length === before; i++) {
    assert.ok(i < 600, server.log);
    await new Promise(done => setTimeout(done, 50));
  }
  return Date.now() - began;
}

async function upload(person, file) {
  await person.visit(`list/${MODEL}`);
  await person.press('new');
  await person.shows(`${person.at('text')} input[type="file"]`);
  await person.page.js(`(async () => {
    const input = document.querySelector('${person.at('text')} input[type="file"]');
    const files = new DataTransfer();
    files.items.add(new File([${JSON.stringify(readFileSync(file, 'utf8'))}], 'a.mod'));
    input.files = files.files;
    input.dispatchEvent(new Event('change', {bubbles: true}));
    await new Promise(done => setTimeout(done, 100));
  })()`);
  await person.save();
}

/** Uploads a new version and waits for what its try gives. */
async function offer(person, file) {
  await upload(person, file);
  const at = `form/${MODEL}/${await person.saved(MODEL)}`;
  for (let i = 0; /복사본에서 새 버전을 열어 보는 중/.test(await person.text('body')); i++) {
    assert.ok(i < 100, server.log);
    await person.page.sleep(100);
    await person.press('run_look');
    assert.doesNotMatch((await person.toast()) ?? '', /할 수 없습니다/);
  }
  return at;
}

const has = (text, parts) => {
  for (const part of parts) assert.ok(text.includes(part), `${part} is not in: ${text}`);
};

async function seen(person, ids) {
  const found = {};
  for (const id of ids) found[id] = await person.text(person.at(id));
  return found;
}

async function make(person, model, values) {
  await person.visit(`form/${model}/new`);
  await person.fill(values);
  await person.save();
  return `form/${model}/${await person.saved(model)}`;
}

async function addTask(person, title) {
  await person.visit(docs.project);
  await person.press('run_add_task');
  await person.fill({title});
  await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await person.settled();
  await person.visit('list/project.task');
  const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes(${JSON.stringify(title)}))?.dataset.id`);
  assert.ok(id, title);
  return `form/project.task/${id}`;
}

/** What has to be the same after it. */
async function look() {
  const found = {};
  await office(async person => {
    for (const at of [...docs.works, docs.bom]) {
      await person.visit(at);
      found[at] = await seen(person, ['name', 'state', 'done_date', 'bom_id', 'product_id', 'product_qty', 'material_ids', 'header']);
    }
    for (const list of ['stock.transfer', 'account.move', 'stock.value']) {
      await person.visit(`list/${list}`);
      found[list] = await person.rows();
      assert.ok(found[list].length > 0, list);
    }
  });
  await as('ga', async person => {
    for (const at of [docs.project, docs.task, docs.free, docs.linked]) {
      await person.visit(at);
      found[at] = await seen(person, ['name', 'state', 'priority', 'assignee_id', 'total_hours', 'progress', 'project_id']);
    }
    await person.visit('list/project.time');
    found.times = await person.rows();
    assert.equal(found.times.length, 2);
  });
  return found;
}

let before;
await run({
  async 'the old versions have documents'() {
    server = start(['--data', data, '--demo'], {MADANG_ADMIN_PASSWORD: password});
    await as('admin', async person => {
      for (const [name, file] of Object.entries(OLD)) {
        await upload(person, file);
        module[name] = `form/${MODEL}/${await person.saved(MODEL)}`;
        await person.press('run_install');
        await confirm(person);
      }
      await restart(person);
    });
    await as('admin', async person => {
      await person.visit('list/res.users');
      const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes('admin'))?.dataset.id`);
      await person.visit(`form/res.users/${id}`);
      await person.press('edit');
      await person.fill({group_ids: '제조 관리자'});
      await person.save();
      await person.saved('res.users');
    });
    await as('admin', async person => {
      for (const [login, [name, group]] of Object.entries(PEOPLE)) {
        await person.visit('form/res.users/new');
        await person.fill({name, login, email: `${login}@mosang.example`, group_ids: group});
        await person.save();
        await person.saved('res.users');
        await person.click('madang-notice button');
        await person.shows('dialog[open]');
        await person.page.click('dialog[open] input');
        await person.page.type(password);
        await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
        await person.page.wait(`!document.querySelector('dialog[open]')`);
      }
    });
    await office(async person => {
      await person.visit('form/manufacturing.bom/new');
      await person.fill({name: '소형 포장', product_id: '스테이플러 소형', product_qty: '3'});
      await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity: '4'});
      await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity: '2'});
      await person.save();
      docs.bom = `form/manufacturing.bom/${await person.saved('manufacturing.bom')}`;
      docs.works = [];
      for (const name of ['끝낸 일', '남은 일']) {
        docs.works.push(await make(person, 'manufacturing.work', {name, bom_id: '소형 포장'}));
      }
      await person.visit(docs.works[0]);
      await person.press('run_finish');
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.reads({state: '완료'});
    });
    await as('ga', async person => {
      docs.project = await make(person, 'project.project', {name: '홈페이지 개편', customer_id: '푸른고래섬 문구점'});
      docs.task = await addTask(person, '시안 그리기');
      await person.visit(docs.task);
      await person.press('run_assign');
      await person.fill({person: '담당다'});
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.visit(docs.task);
      await person.press('edit');
      await person.fill({priority: 'urgent'});
      await person.save();
      await person.saved('project.task');
      docs.free = await make(person, 'project.milestone', {name: '연결 없음', project_id: '홈페이지 개편'});
      docs.linked = await make(person, 'project.milestone', {name: '연결 있음', project_id: '홈페이지 개편'});
      await person.visit(docs.task);
      await person.press('edit');
      await person.fill({milestone_id: '연결 있음'});
      await person.save();
      await person.saved('project.task');
    });
    await as('da', async person => {
      docs.long = await make(person, 'project.time', {task_id: '시안 그리기', hours: '25', note: '밤새 그림'});
      await make(person, 'project.time', {task_id: '시안 그리기', hours: '1.5'});
    });
    before = await look();
  },

  async 'what can not be is said before anybody stops'() {
    const said = {'used-priority': [/없어진 선택지 'urgent'.*1건/], 'empty-note-required': [/꼭 있어야 하는 값이 없는 것이 1건/]};
    const refused = {'same-version': /1\.0\.0으로 같은데 내용이 다릅니다/, 'different-maker': /제작자가 다릅니다/, 'older-version': /1\.0\.0보다 낮은 0\.9\.0/};
    const files = () => isHere && [...readdirSync(join(data, 'modules')).map(name => sum(join(data, 'modules', name))), sum(join(data, 'modules.approved'))];
    const there = files();
    const changes = JSON.parse(readFileSync(resolve('updates/wrong/changes.json'), 'utf8'));
    assert.equal(changes.length, 5);
    await as('admin', async person => {
      for (const change of changes) {
        const file = bundle(change.of, change);
        if (refused[change.name]) {
          await upload(person, file);
          await person.page.sleep(100);
          const text = [await person.toast(), await person.text('body'), ...(await person.errors())].join(' ');
          assert.match(text, refused[change.name], `${change.name}: ${text}`);
          await person.open();
          await person.shown('home');
          continue;
        }
        await offer(person, file);
        const text = await person.text('body');
        for (const words of said[change.name]) assert.match(text, words, change.name);
        assert.equal(await person.count(person.at('run_exchange')), 0, change.name);
        await person.shot(`refused-${change.name}`);
        await person.press('run_drop');
      }
    });
    assert.deepEqual(files(), there);
  },

  async 'the page says what changes, and the work goes on'() {
    await as('admin', async person => {
      const at = await offer(person, NEW.manufacturing);
      await person.reads({gains: '늘어난 권한이 없습니다', terms: '없습니다', rules: '없습니다', was: '1.0.0', version: '1.1.0'});
      has(await person.text(person.at('effects')), ['되돌릴 수 없습니다', '원재료 줄 수']);
      await person.shot('manufacturing');
      docs.page = await offer(person, NEW.project);
      has(await person.text(person.at('gains')), ['project.owner: project.milestone 지우기', 'project_id.owner_id == me', '2명']);
      has(await person.text(person.at('terms')), ['시작', '전: where state == "planned"', 'assignee_id == me or project_id.owner_id == me']);
      has(await person.text(person.at('rules')), ['바뀜: 지키기 project.time', '후: require this.hours <= 24']);
      has(await person.text(person.at('effects')), ['있던 1건이 지키기에 맞지 않습니다', '24시간까지']);
      await person.shot('project');
      await person.page.size(390);
      await person.visit(`list/${MODEL}`);
      await person.visit(docs.page);
      await person.shot('project-narrow');
      await person.page.size(1280);
      await person.visit(at);
      await person.reads({gains: '늘어난 권한이 없습니다'});
    });
    assert.deepEqual(await look(), before);
  },

  async 'both change at once'() {
    await as('admin', async person => {
      await person.visit(docs.page);
      await person.press('run_exchange');
      await person.shot('allow', {full: false});
      await confirm(person);
      await person.shot('allowed');
      if (isHere) {
        // For the kills: all is allowed and nothing has been done.
        server.child.kill('SIGTERM');
        await server.ended;
        cpSync(data, join(work, 'allowed'), {recursive: true});
        server = start(['--data', data], {MADANG_ADMIN_PASSWORD: password});
        await server.ready;
        assert.match(server.log, /module project: exchange/);
      } else {
        await restart(person);
      }
      person.page.logs.splice(0);
    });
    await as('admin', async person => {
      for (const [name, at] of Object.entries(module)) {
        await person.visit(at);
        await person.reads({state: '사용 중', version: '1.1.0'});
        assert.match(await person.text('body'), /1\.0\.0 → 1\.1\.0/);
        await person.shot(`after-${name}`);
      }
    });
    if (isHere) {
      assert.deepEqual(readdirSync(join(data, 'modules')).sort(), ['manufacturing.madang', 'project.madang']);
      for (const [name, file] of Object.entries(NEW)) assert.equal(sum(join(data, 'modules', `${name}.madang`)), sum(file));
      assert.ok(!existsSync(join(data, 'modules.changing')) && !existsSync(join(data, 'modules.trial')));
      assert.equal(readdirSync(join(data, 'backups')).length, 1);
    }
    const now = await look();
    // The new column of the form is not among what was looked at.
    assert.deepEqual(now, before);
  },

  async 'the new parts work'() {
    await office(async person => {
      await person.visit(docs.bom);
      await person.reads({material_count: '2'});
      await person.visit('form/manufacturing.bom/new');
      await person.fill({name: '세 줄', product_id: '스테이플러 소형', product_qty: '1'});
      for (const quantity of ['1', '2', '3']) await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity});
      await person.save();
      await person.saved('manufacturing.bom');
      await person.reads({material_count: '3'});
      await person.visit(docs.works[1]);
      await person.press('run_finish');
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.reads({state: '완료'});
    });
    for (const login of ['ra', 'na']) await as(login, async person => {
      await person.visit(docs.task);
      assert.equal(await person.count(person.at('run_start')), 0);
      await person.visit(docs.free);
      assert.equal(await person.count(person.at('run_delete')), 0);
    });
    await as('ga', async person => {
      await person.visit(docs.task);
      assert.equal(await person.count(person.at('run_start')), 1);
      await person.press('edit');
      await person.fill({handover_note: '색을 다시 볼 것'});
      await person.save();
      await person.saved('project.task');
      await person.visit('home');
      await person.visit(docs.task);
      await person.reads({handover_note: '색을 다시 볼 것'});
      // What the new right lets the owner delete: a planned milestone of his that no task has.
      const remove = async at => {
        await person.visit(at);
        await person.press('run_delete');
        await confirm(person);
      };
      await remove(docs.linked);
      await person.visit('list/project.milestone');
      assert.match(await person.text('madang-table'), /연결 있음/);
      await remove(docs.free);
      await person.visit('list/project.milestone');
      assert.doesNotMatch(await person.text('madang-table'), /연결 없음/);
    });
    await as('da', async person => {
      const change = async values => {
        await person.visit(docs.long);
        await person.press('edit');
        await person.fill(values);
        await person.save();
      };
      await change({note: '이틀 그림'});
      await person.saved('project.time');
      await change({hours: '26'});
      const said = [await person.text('body'), ...(await person.errors())].join(' ');
      assert.match(said, /24시간까지/);
      await person.open();
      await person.shown('home');
      await change({hours: '24'});
      await person.saved('project.time');
    });
    server.child.kill('SIGTERM');
    await server.ended;
  },

  ...(isHere && {
    async 'whenever it is killed, it starts with the old or with the new'() {
      const name = data => existsSync(join(data, 'modules/manufacturing.mod')) ? 'old' : 'new';
      const time = async folder => {
        const began = performance.now();
        const it = start(['--data', folder]);
        await it.ready;
        const took = performance.now() - began;
        it.child.kill('SIGTERM');
        await it.ended;
        return [took, it.log];
      };
      const whole = join(work, 'whole');
      cpSync(join(work, 'allowed'), whole, {recursive: true});
      const [took] = await time(whole);
      const found = {old: 0, new: 0, back: 0};
      const KILLS = 40;
      for (let n = 0; n < KILLS; n++) {
        const folder = join(work, `kill-${n}`);
        cpSync(join(work, 'allowed'), folder, {recursive: true});
        const it = start(['--data', folder]);
        await new Promise(done => setTimeout(done, took * n / (KILLS - 5)));
        it.child.kill('SIGKILL');
        await it.ended;
        const wasMarked = existsSync(join(folder, 'modules.changing'));
        const [, log] = await time(folder);
        const which = name(folder);
        // A kill before it has begun leaves it to the next start.
        assert.equal(/went back to the modules/.test(log), wasMarked, log);
        if (wasMarked) assert.equal(which, 'old');
        const approved = JSON.parse(readFileSync(join(folder, 'modules.approved'), 'utf8')).modules;
        for (const one of approved) {
          assert.equal(one.version, which === 'old' ? '1.0.0' : '1.1.0');
          assert.equal(one.sha256, sum((which === 'old' ? OLD : NEW)[one.name]));
        }
        assert.ok(!existsSync(join(folder, 'modules.changing')));
        // The ledger is that of the same version: the next start has nothing to compute and nothing to tell.
        const [, again] = await time(folder);
        assert.doesNotMatch(again, /warning|error/, again);
        assert.equal(name(folder), which);
        found[which]++;
        if (wasMarked) found.back++;
      }
      console.log(`     ${KILLS} kills within ${Math.round(took)} ms: ${found.back} went back, ${found.new} have the new version`);
      assert.ok(found.back > 0 && found.new > 0);
    },
  }),
});

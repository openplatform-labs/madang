// What stage 5-4 of docs/PROJECTS.md asks for, as people meet it: the administrator adds fields to the tasks while the
// program runs, the team fills them in, finds, groups and drags by them, and they go again with what was in them.
// From extensions/: node test/project-extras.mjs platform/target/release/madang platform/assets
// With DATABASE and DATABASE_PASSWORD_FILE the records are in that PostgreSQL, which has to be empty.
import assert from 'node:assert/strict';
import {randomUUID} from 'node:crypto';
import {mkdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(join(target, 'project-extras'), {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const NEW = resolve('packages/project.madang');
const [MODEL, PROJECT, TASK, EXTRA] = ['ir.module', 'project.project', 'project.task', 'ir.extra'];
const PRIMARY = 'dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)';
const LAST = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
const data = join(work, 'data');
const out = join(target, 'project-extras');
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

/** Pulls from one place to another, as with a mouse. */
async function pull(page, from, to) {
  await page.mouse('mousePressed', from);
  for (const part of [.3, .7, 1]) await page.mouse('mouseMoved', [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part]);
  await page.sleep(60);
  await page.mouse('mouseReleased', to);
  await page.sleep(150);
}

async function optionOf(person, at, label) {
  await person.shows(`${person.at(at)} select`);
  docs.option = await person.page.js(`[...document.querySelector(${JSON.stringify(`${person.at(at)} select`)}).options].find(it => it.textContent.trim() === '${label}').value.replace(/^\\d+: /, '')`);
  return docs.option;
}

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

  async 'the administrator adds four, and reads what they are not for'() {
    await as('admin', async person => {
      await person.visit(`list/${EXTRA}`);
      await person.shot('1-none');
      for (const [name, kind] of [['장비 번호', 'text'], ['검사 구분', 'choice'], ['견적 금액', 'number'], ['검사 예정일', 'date']]) {
        await person.visit(`form/${EXTRA}/new`);
        assert.match(await person.text('#main'), /비밀을 적는 항목은 만들지 마십시오.*어떤 합계, 예산, 청구에도 들어가지 않습니다/s);
        await person.fill({name, model: TASK, kind});
        if (kind === 'choice') for (const option of ['입고 검사', '출하 검사']) await person.addLine('option_ids', {name: option});
        if (kind === 'choice') await person.shot('2-new');
        await person.save();
        docs[name] = (await person.saved(EXTRA));
      }
      // The name of a field of the program is taken.
      await person.visit(`form/${EXTRA}/new`);
      await person.fill({name: '담당자', model: TASK, kind: 'text'});
      await person.save();
      assert.match(await person.text('#main'), /담당자/);
      assert.match(await person.location(), /new/);
      await person.press('discard');
      if (await person.count('dialog[open]')) await confirm(person, LAST);
      await person.visit(`list/${EXTRA}`);
      assert.equal((await person.rows()).length, 4);
      await person.shot('3-list');
    });
  },

  async 'the team fills them in, without a restart'() {
    await as('project', async person => {
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '공장 이전', customer_id: '푸른고래섬 문구점'});
      await person.save();
      docs.project = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      docs.task = await task(person, docs.project, '도면 그리기', '한도면');
      docs.other = await task(person, docs.project, '배선 점검');
      await person.visit(docs.task);
      await person.press('edit');
      const at = name => `extra_${docs[name]}`;
      // What can't be read stays as it was typed, with the reason beside it.
      await person.fill({[at('장비 번호')]: 'EQ-100', [at('검사 구분')]: await optionOf(person, at('검사 구분'), '입고 검사'), [at('견적 금액')]: '열두 개'});
      await person.save();
      assert.ok((await person.errors()).length > 0);
      await person.fill({[at('견적 금액')]: '1,250,000', [at('검사 예정일')]: '2027-01-15'});
      await person.shot('4-edit');
      await person.save();
      await person.saved(TASK);
      await person.reads({[at('장비 번호')]: 'EQ-100', [at('검사 구분')]: '입고 검사', [at('견적 금액')]: '1,250,000', [at('검사 예정일')]: '2027-01-15'});
      const log = (await person.text('#main')).replace(/\s+/g, ' ');
      assert.match(log, /더한 항목을 바꿨습니다: /);
      await person.shot('5-read');
    });
  },

  async 'they are columns, conditions, groups and a board'() {
    await as('project', async person => {
      const [check, option] = [docs['검사 구분'], docs.option];
      await person.visit(`list/${TASK}`);
      assert.match(await person.text('madang-table'), /장비 번호[\s\S]*EQ-100/);
      await person.shot('6-table');
      await person.visit(`list/${TASK}?q=eq-100`);
      assert.equal((await person.rows()).length, 1);
      await person.visit(`list/${TASK}?facets=extra.${check}:${option}`);
      assert.equal((await person.rows()).length, 1);
      await person.visit(`list/${TASK}?facets=extra.${check}:empty`);
      assert.match((await person.rows()).join(' '), /배선 점검/);
      assert.equal((await person.rows()).length, 1);
      await person.visit(`list/${TASK}?view=board`);
      await person.choose('[data-group]', `extra.${check}`);
      await person.settled();
      await person.page.wait(`document.querySelectorAll('madang-board [data-column]').length === 3`);
      const names = (await person.texts('madang-board [data-column]')).map(it => it.replace(/\s+/g, ' '));
      assert.match(names[0], /없음.*배선 점검/);
      assert.match(names[1], /입고 검사.*도면 그리기/);
      await person.shot('7-board');
      const id = docs.other.split('/').pop();
      const spot = selector => person.page.js(`(r => [r.x + r.width / 2, r.y + Math.min(r.height / 2, 60)])(document.querySelector('${selector}').getBoundingClientRect())`);
      const from = await spot(`madang-board [data-id="${id}"]`);
      const to = await person.page.js(`(r => [r.x + r.width / 2, r.y + 80])(document.querySelectorAll('madang-board [data-column]')[2].getBoundingClientRect())`);
      await pull(person.page, from, to);
      await person.settled();
      await person.page.wait(`document.querySelectorAll('madang-board [data-column]')[2].textContent.includes('배선 점검')`);
      await person.visit(docs.other);
      await person.reads({[`extra_${check}`]: '출하 검사'});
    });
    await as('looker', async person => {
      await person.visit(docs.task);
      await person.reads({[`extra_${docs['장비 번호']}`]: 'EQ-100'});
      assert.equal(await person.count(`${person.at('edit')} button`), 0);
    });
  },

  async 'a telephone shows it'() {
    await as('project', async person => {
      for (const [name, place] of [['8-narrow-task', docs.task], ['9-narrow-board', `list/${TASK}?group=extra.${docs['검사 구분']}&view=board`]]) {
        await person.page.size(390, 844);
        await person.visit(place);
        await person.shot(name);
      }
    });
  },

  async 'renamed, hidden, brought back, and erased only after one more question'() {
    const at = `form/${EXTRA}/${docs['장비 번호']}`;
    const sees = async wanted => as('project', async person => {
      await person.visit(docs.task);
      const text = await person.text('#main');
      for (const [words, is] of Object.entries(wanted)) assert.equal(text.includes(words), is, words);
    });
    await as('admin', async person => {
      await person.visit(at);
      await person.press('edit');
      await person.fill({name: '설비 번호'});
      await person.save();
      await person.saved(EXTRA);
    });
    await sees({'설비 번호': true, 'EQ-100': true, '장비 번호': false});
    await as('admin', async person => {
      await person.visit(at);
      assert.equal(await person.count(`${person.at('run_erase')} button`), 0);
      await person.press('run_hide');
    });
    await sees({'EQ-100': false});
    await as('admin', async person => {
      await person.visit(at);
      await person.press('run_show');
    });
    await sees({'EQ-100': true});
    await as('admin', async person => {
      await person.visit(at);
      await person.press('run_hide');
      await person.press('run_erase');
      await person.shows('dialog[open]');
      const asked = await person.page.js(`document.querySelector('dialog[open]').textContent + [...document.querySelectorAll('dialog[open] input')].map(e => e.value).join(' ')`);
      assert.match(asked, /되살릴 수 없습니다/);
      assert.match(asked, /1/);
      await person.shot('10-erase');
      await confirm(person, LAST);
      await person.visit(`list/${EXTRA}`);
      assert.equal((await person.rows()).length, 3);
    });
    await sees({'EQ-100': false, '설비 번호': false, '입고 검사': true});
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

// What stage 5-2 of docs/PROJECTS.md asks for, as people meet it: a thousand tasks as a table, a board, a schedule and a
// calendar, who can drag them and who can't, and all of it on a telephone.
// From extensions/: node test/project-views.mjs platform/target/release/madang platform/assets
// With DATABASE and DATABASE_PASSWORD_FILE the records are in that PostgreSQL, which has to be empty.
import assert from 'node:assert/strict';
import {randomUUID} from 'node:crypto';
import {mkdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(join(target, 'project-views'), {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const NEW = resolve('packages/project.madang');
const [MODEL, PROJECT, TASK] = ['ir.module', 'project.project', 'project.task'];
const VIEWS = {table: 'madang-table tr[data-id]', board: 'madang-board [data-card],madang-board [data-id]', gantt: '.gantt-plot', calendar: '.calendar-month,.calendar-days'};
const PRIMARY = 'dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)';
const LAST = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
const MANY = 1000;
const data = join(work, 'data');
const out = join(target, 'project-views');
const password = randomUUID();
const store = process.env.DATABASE ? ['--database', process.env.DATABASE, '--database-password-file', process.env.DATABASE_PASSWORD_FILE] : [];
const docs = {};
let server;

const day = number => new Date(Date.now() + number * 864e5).toISOString().slice(0, 10);

async function as(login, check) {
  const page = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const office = await server.ready;
    const person = {page, ...hands(page, login === 'admin' ? server.admin : office, `${out}/`)};
    // What was sent last, so that it can be sent many times.
    await page.send('Page.addScriptToEvaluateOnNewDocument', {source: `{const own=window.fetch;window.fetch=function(url,options){if(options?.body)window.lastSent=[String(url),options];return own.apply(this,arguments)}}`});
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

/** Opens a view and says how long it took until it was drawn. */
async function see(person, view, more = '') {
  await person.visit('home');
  const from = Date.now();
  // The program writes the address in its own way.
  await person.page.js(`location.hash = '#/' + ${JSON.stringify(`list/${TASK}?view=${view}${more}`)}`);
  await person.page.wait(`document.getElementById('main').dataset.location.startsWith('list/${TASK}')`);
  await person.settled();
  await person.shows(VIEWS[view]);
  await person.page.js('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
  return Date.now() - from;
}

const spot = (page, selector) => page.js(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
const into = (page, selector) => page.js(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({block: 'center', inline: 'nearest'})`);

async function pull(page, from, to) {
  await page.mouse('mousePressed', from);
  for (const part of [.3, .7, 1]) await page.mouse('mouseMoved', [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part]);
  await page.sleep(60);
  await page.mouse('mouseReleased', to);
  await page.sleep(150);
}

/** What the list says of the two tasks that somebody will pull at: the days, the assignee and the state. */
async function look() {
  const found = {};
  await as('project', async person => {
    for (const words of ['도면 그리기', '배선 점검']) {
      await see(person, 'table', `&q=${encodeURIComponent(words)}`);
      const rows = await person.rows();
      assert.equal(rows.length, 1);
      found[words] = rows[0].replace(/\s+/g, ' ');
    }
  });
  return found;
}

/** Pulls at one task in the three views in which something can be pulled. */
async function pullAll(person, at, words) {
  const id = at.split('/').pop();
  const {page} = person;
  const only = `&q=${encodeURIComponent(words)}`;
  await see(person, 'calendar', only);
  const item = `.calendar-item[data-id="${id}"]`;
  await into(page, item);
  const other = await page.js(`[...document.querySelectorAll('.calendar-month td[data-day]')].find(td => !td.querySelector('.calendar-item') && td.getBoundingClientRect().top > 60 && td.getBoundingClientRect().bottom < innerHeight).dataset.day`);
  await pull(page, await spot(page, item), await spot(page, `td[data-day="${other}"]`));
  await person.settled();
  await see(person, 'gantt', only);
  const bar = `[data-bar="${id}"] .gantt-bar`;
  await into(page, bar);
  const [x, y] = await spot(page, bar);
  await pull(page, [x, y], [x + 100, y]);
  await person.settled();
  await see(person, 'board', only);
  const card = `madang-board [data-id="${id}"]`;
  await into(page, card);
  const columns = await page.js(`[...document.querySelectorAll('madang-board [data-column]')].map(e => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + 80]; })`);
  await pull(page, await spot(page, card), columns[1]);
  await person.settled();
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

  async 'a thousand tasks are there'() {
    await as('project', async person => {
      const {page} = person;
      await person.visit(`form/${PROJECT}/new`);
      await person.fill({name: '공장 이전', customer_id: '푸른고래섬 문구점'});
      await person.save();
      docs.project = `form/${PROJECT}/${await person.saved(PROJECT)}`;
      const add = async (title, from, until) => {
        await person.visit(docs.project);
        await person.press('run_add_task');
        await person.fill({title, ...(from && {start: from}), ...(until && {due: until})});
        await confirm(person);
        await see(person, 'table', `&q=${encodeURIComponent(title)}`);
        return `form/${TASK}/${await page.js(`document.querySelector('madang-table tr[data-id]').dataset.id`)}`;
      };
      docs.own = await add('도면 그리기', day(0), day(1));
      docs.shared = await add('배선 점검', day(-1), day(0));
      await person.visit(docs.shared);
      await person.press('run_assign');
      await person.fill({person: '한도면'});
      await confirm(person);
      // The rest is sent as the dialog sends it, without the dialog.
      await person.visit(docs.project);
      await person.press('run_add_task');
      await page.js('window.opening = window.lastSent');
      await person.fill({title: '마지막 점검', start: day(70), due: day(71)});
      await confirm(person);
      await page.js('window.adding = window.lastSent');
      const answers = {};
      for (let first = 1; first < MANY - 2; first += 100) Object.entries(await page.js(`(async () => {
        const [url, options] = window.adding, found = {}, old = JSON.parse(options.body).messages[0].action.context.dialog;
        const day = n => new Date(Date.now() + n * 864e5).toISOString().slice(0, 10);
        let many = ${100000 + first * 2};
        const send = async body => {
          const {rid} = JSON.parse(body).metadata;
          const answer = await fetch(url, {...options, body: body.replaceAll(rid, rid.slice(0, -6) + String(many++)), signal: undefined});
          return [answer.status, await answer.text()];
        };
        for (let i = ${first}; i < ${Math.min(MANY - 2, first + 100)}; i++) {
          // Each dialog has a number, and is good for one task.
          const [, opened] = await send(window.opening[1].body);
          const dialog = opened.match(/"dialog":"(\\d+)"/)[1];
          const [status, text] = await send(options.body.replace('"dialog":"' + old + '"', '"dialog":"' + dialog + '"').replaceAll('마지막 점검', '작업 ' + String(i).padStart(3, '0'))
            .replaceAll('"${day(70)}"', i % 4 ? 'null' : JSON.stringify(day(i % 60 - 20))).replaceAll('"${day(71)}"', i % 7 ? JSON.stringify(day(i % 60 - 15)) : 'null'));
          const key = status + (text.includes('작업을 추가했습니다') ? '' : text.slice(0, 300));
          found[key] = (found[key] ?? 0) + 1;
        }
        return found;
      })()`)).forEach(([key, count]) => { answers[key] = (answers[key] ?? 0) + count; });
      assert.deepEqual(answers, {200: MANY - 3});
      // Each has a name of its own.
      await see(person, 'gantt');
      assert.equal(new Set(await person.texts('[data-name]')).size > MANY * .8, true);
    });
  },

  async 'each view opens soon, and all four have the same tasks'() {
    await as('project', async person => {
      const {page} = person;
      for (const view of Object.keys(VIEWS)) console.log(`     ${view}: ${await see(person, view)} ms`);
      await see(person, 'calendar');
      assert.match(await person.text('.days-count'), /전체 1000건/);
      await person.shot('1-calendar', {full: false});
      await see(person, 'gantt');
      assert.match(await person.text('.days-count'), /전체 1000건/);
      await person.shot('2-gantt', {full: false});
      await see(person, 'table');
      assert.match(await person.text('#main'), /1,?000/);
      // Twenty tasks with a condition, by their names, in each of the views.
      const only = `&q=${encodeURIComponent('작업 01')}`;
      const names = {};
      for (const [view, each] of Object.entries({table: 'madang-table tr[data-id]', board: 'madang-board [data-id]', gantt: 'madang-gantt [data-name]', calendar: null})) {
        await see(person, view, only);
        if (view === 'calendar') {
          // The months are turned until everything has been seen.
          const ids = new Set();
          const turn = async to => {
            const before = await person.text('.calendar-turn h2');
            await page.click(`[data-turn="${to}"]`);
            await page.wait(`document.querySelector('.calendar-turn h2').textContent !== ${JSON.stringify(before)}`);
          };
          for (let i = 0; i < 4; i++) await turn('before');
          for (let i = 0; i < 9; i++) {
            for (const id of await page.js(`[...document.querySelectorAll('.calendar-item')].map(e => e.dataset.id)`)) ids.add(id);
            await turn('after');
          }
          names[view] = [...ids].sort();
        } else names[view] = (await page.js(`[...new Set([...document.querySelectorAll('${each}')].map(e => e.dataset.id ?? e.dataset.name))]`)).sort();
      }
      assert.equal(names.table.length, 20);
      for (const view of ['board', 'gantt', 'calendar']) assert.deepEqual(names[view], names.table, view);
      // Another view keeps the condition.
      await see(person, 'table', only);
      await page.click('[data-view="calendar"]');
      await person.shows('.calendar-month');
      assert.match(await person.location(), /view=calendar/);
      assert.match(await person.text('.days-count'), /전체 20건/);
    });
  },

  async 'a line below the head says how much belongs to it, and leads there'() {
    const line = person => person.page.js(`Object.fromEntries([...document.querySelectorAll('madang-related button')].map(e => [e.dataset.related, e.querySelector('strong').textContent]))`);
    await as('project', async person => {
      await person.visit('home');
      const begun = Date.now();
      await person.visit(docs.project);
      await person.shows('madang-related button');
      console.log(`     the project: ${Date.now() - begun} ms`);
      assert.deepEqual(await line(person), {tasks: MANY.toLocaleString('ko-KR')});
      await person.shot('related', {full: false});
      await person.click('[data-related="tasks"]');
      await person.page.wait(`document.getElementById('main').dataset.location.startsWith('list/${TASK}')`);
      await person.settled();
      assert.match(await person.text('#main'), /공장 이전 작업/);
      assert.match(await person.text('#main'), /1,?000/);
      await person.visit(docs.own);
      assert.deepEqual(await line(person), {}, 'what there is none of is left out');
    });
  },

  async 'nobody drags what is not theirs'() {
    const before = await look();
    await as('looker', async person => {
      await pullAll(person, docs.own, '도면 그리기');
      await pullAll(person, docs.shared, '배선 점검');
      assert.equal(await person.count('.days-move'), 0);
    });
    assert.deepEqual(await look(), before);
    await as('drawer', async person => pullAll(person, docs.own, '도면 그리기'));
    assert.deepEqual(await look(), before);
  },

  async 'who has a part drags, and the keyboard does too'() {
    const before = (await look())['도면 그리기'];
    assert.match(before, new RegExp(`${day(0)} ${day(1)} .*예정`));
    await as('project', async person => pullAll(person, docs.own, '도면 그리기'));
    const after = (await look())['도면 그리기'];
    assert.match(after, /진행 중/);
    const days = after.match(/\d{4}-\d\d-\d\d/g);
    assert.ok(days[0] !== day(0) && days[1] !== day(1), after);
    await as('project', async person => {
      await see(person, 'calendar', `&q=${encodeURIComponent('배선 점검')}`);
      const {page} = person;
      await page.js(`document.querySelector('.calendar-item').focus()`);
      for (const key of [' ', 'ArrowDown', 'Enter']) { await page.key(key); await page.sleep(60); }
      await person.settled();
    });
    assert.match((await look())['배선 점검'], new RegExp(`${day(-1)} ${day(7)}`));
  },

  async 'a telephone shows all four'() {
    await as('project', async person => {
      for (const [at, view] of Object.keys(VIEWS).entries()) {
        await person.page.size(390, 844);
        await see(person, view);
        await person.shot(`${3 + at}-narrow-${view}`, {full: false});
        assert.ok(await person.page.js('document.documentElement.scrollWidth <= innerWidth'), view);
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

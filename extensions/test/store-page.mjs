// A store is read, and a module comes from it together with what it needs, after one permission.
// From extensions/: node test/store-page.mjs platform/target/release/madang platform/assets [live]
// The browser gets what this test puts in the place of GitHub. With `live` it also gets the manufacturing module of the real store.
// With platform/tools/rattle-program.sh in place of the program, its data is on another machine and isn't looked at.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {randomUUID} from 'node:crypto';
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const RAW = 'https://raw.githubusercontent.com';
const REPO = 'someone/modules';
const REAL = 'openplatform-labs/madang-store';
const MAKER = resolve('platform/target/release/madang');
const isHere = !process.argv[2].endsWith('.sh');
const isLive = process.argv[4] === 'live';
const [STORE, OFFER, MODEL] = ['ir.module.store', 'ir.module.offer', 'ir.module'];
const CONFIRM = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
const out = join(target, 'store-page');
const password = randomUUID();
const shelf = join(work, 'shelf');
/** What GitHub does instead of giving the file, by the end of the address. */
const tricks = new Map();
const asked = [];
let server;

const small = (name, version, needs = '') => `module ${name} "작은 것 ${name}"
  maker someone
  version ${version}
  language 1
  platform 1
  summary "${name}을(를) 적습니다."
  needs app_base${needs}

group ${name}.user "담당" includes base.user

model ${name}.note "메모"
  field name text "이름" required
  allow ${name}.user read, create, write, delete

menu crm ${name} "메모장"

list ${name}.note "메모" in ${name}
  columns name

form ${name}.note
  section main "메모": name

about
  {"version": "1.0", "createSurface": {"surfaceId": "about", "catalogId": "urn:madang:catalog:1",
    "components": [{"id": "root", "component": "Text", "text": "${name}"}]}}
`;

function stock() {
  mkdirSync(join(shelf, 'modules'), {recursive: true});
  writeFileSync(join(shelf, 'modules', 'note-1.0.0.mod'), small('note', '1.0.0'));
  writeFileSync(join(shelf, 'modules', 'above-1.0.0.mod'), small('above', '1.0.0', ', someone/note 1.0'));
  execFileSync(MAKER, ['--make-store', shelf, '--store-name', 'trial', '--store-title', '시험 스토어'], {stdio: 'pipe'});
}

async function pretend(chrome) {
  chrome.on('Fetch.requestPaused', ({requestId, request}) => {
    asked.push(request);
    const path = request.url.slice(`${RAW}/${REPO}/HEAD/`.length);
    const trick = tricks.get(path);
    if (trick === 'offline') return void chrome.send('Fetch.failRequest', {requestId, errorReason: 'InternetDisconnected'});
    const file = join(shelf, path);
    const isThere = request.url.startsWith(`${RAW}/${REPO}/HEAD/`) && existsSync(file);
    const text = isThere ? readFileSync(file, 'utf8') : '404: Not Found';
    const body = Buffer.from(trick ? trick(text) : text).toString('base64');
    const responseHeaders = [{name: 'Access-Control-Allow-Origin', value: '*'}, {name: 'Content-Type', value: 'text/plain; charset=utf-8'}];
    return void chrome.send('Fetch.fulfillRequest', {requestId, responseCode: isThere ? 200 : 404, responseHeaders, body});
  });
  await chrome.send('Fetch.enable', {patterns: [{urlPattern: `${RAW}/*`}]});
}

/** A new browser for each: the sessions end with every new start of the program. */
async function boss(check, {isOffice = false, isReal = false, allowed} = {}) {
  const chrome = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const address = await server.ready;
    if (!isReal) await pretend(chrome);
    const person = {page: chrome, ...hands(chrome, isOffice ? address : server.admin, `${out}/`)};
    await chrome.size(1280);
    await person.open();
    await person.signIn('admin', password);
    await person.shown('home');
    await check(person);
    person.quiet(allowed);
  } finally {
    await chrome.close();
  }
}

async function confirm(person) {
  await person.shows(CONFIRM);
  await person.click(CONFIRM);
  await person.settled();
}

async function restart(person) {
  const before = server.log.split('ready at').length;
  await person.press('run_restart');
  await confirm(person);
  for (let i = 0; server.log.split('ready at').length === before; i++) {
    assert.ok(i < 200, server.log);
    await new Promise(done => setTimeout(done, 50));
  }
}

async function openRow(person, model, words) {
  await person.visit(`list/${model}`);
  const id = await person.page.js(`(e => e?.dataset.id ?? e?.dataset.moduleId)([...document.querySelectorAll('madang-table :is(tr[data-id], [data-module-id])')].find(r => readable(r).includes(${JSON.stringify(words)})))`);
  assert.ok(id, `${words} in ${await person.text('madang-table')}`);
  await person.visit(`form/${model}/${id}`);
}

const arrives = (person, start, limit = 20000) => person.page.wait(`(document.getElementById('main')?.dataset.location ?? '').startsWith(${JSON.stringify(start)})`, limit);

async function readList(person, repo) {
  await openRow(person, STORE, repo);
  await person.press('run_read');
  await arrives(person, `list/${OFFER}`);
  await person.settled();
}

await run({
  async 'a store is added and its list read'() {
    stock();
    server = start(['--data', join(work, 'data'), '--demo'], {MADANG_ADMIN_PASSWORD: password});
    await boss(async person => {
      await person.visit(`list/${STORE}`);
      assert.match((await person.rows()).join(), /openplatform-labs\/madang-store/);
      await person.press('new');
      await person.fill({repo: REPO});
      await person.save();
      await person.saved(STORE);
      await person.shot('store');
      await readList(person, REPO);
      assert.equal((await person.rows()).length, 2);
      await person.shot('offers');
      // Once more, as after some days.
      await readList(person, REPO);
      assert.equal(asked.filter(it => it.url === `${RAW}/${REPO}/HEAD/store.json`).length, 2);
      for (const {headers} of asked) assert.deepEqual(Object.keys(headers).filter(name => /cookie|referer|authorization/i.test(name)), []);
    });
  },

  async 'what goes wrong is said, and can be tried again'() {
    await boss(async person => {
      await openRow(person, OFFER, '작은 것 note');
      await person.shot('offer');
      tricks.set('modules/note-1.0.0.mod', 'offline');
      await person.press('run_fetch');
      await person.page.wait(`readable(document.querySelector('dialog[open]'))?.includes('닿지 못했습니다')`);
      await person.shot('offline', {full: false});
      tricks.set('modules/note-1.0.0.mod', text => text.replace('메모장', '공책장'));
      await person.click('dialog[open] madang-input .madang-button');
      await person.page.wait(`readable(document.querySelector('dialog[open]'))?.includes('목록에 적힌 것과 다릅니다')`);
      await person.shot('changed', {full: false});
      tricks.clear();
      await person.click('dialog[open] madang-input .madang-button');
      await arrives(person, `form/${MODEL}/`);
      await person.settled();
      await person.reads({state: '허락 필요'});
      await person.press('run_drop');
      await person.settled();
    }, {allowed: /ERR_INTERNET_DISCONNECTED/});
  },

  async 'a module comes with what it needs after one permission'() {
    await boss(async person => {
      await openRow(person, OFFER, '작은 것 above');
      await person.press('run_fetch');
      await arrives(person, `form/${MODEL}/`);
      await person.settled();
      const text = await person.text('body');
      assert.match(text, /함께 설치하는 모듈/);
      assert.match(text, /someone\/note 1\.0\.0/);
      assert.match(text, /누가 만들었는지 마당이 확인하지 못했습니다/);
      await person.shot('waiting');
      await person.page.size(390);
      await person.shot('waiting-narrow');
      await person.page.size(1280);
      if (isHere) assert.ok(!existsSync(join(work, 'data/modules/above.mod')));
      await person.press('run_install');
      await confirm(person);
      await restart(person);
    });
    if (isHere) {
      for (const name of ['note', 'above']) {
        assert.equal(readFileSync(join(work, `data/modules/${name}.mod`), 'utf8'), readFileSync(join(shelf, `modules/${name}-1.0.0.mod`), 'utf8'));
      }
      assert.equal(readFileSync(join(work, 'data/modules.approved'), 'utf8').split(REPO).length, 3);
    }
    await boss(async person => {
      for (const name of ['note', 'above']) {
        await openRow(person, MODEL, `작은 것 ${name}`);
        await person.reads({state: '사용 중'});
      }
      await openRow(person, OFFER, '작은 것 above');
      await person.reads({state: '있음'});
      assert.equal(await person.count(person.at('run_fetch')), 0);
    });
  },

  async 'only the pages of the administration read elsewhere, and only there'() {
    const tries = url => `fetch(${JSON.stringify(url)}).then(() => 'came', () => 'refused')`;
    const allowed = /Content Security Policy|violates|Refused to connect|Fetch API cannot load/;
    await boss(async person => {
      assert.equal(await person.page.js(tries(`${RAW}/${REPO}/HEAD/store.json`)), 'came');
      assert.equal(await person.page.js(tries('https://api.github.com/')), 'refused');
    }, {allowed});
    await boss(async person => {
      assert.equal(await person.page.js(tries(`${RAW}/${REPO}/HEAD/store.json`)), 'refused');
    }, {allowed, isOffice: true});
  },

  ...(isLive && {
    async 'the real store gives the manufacturing module, and it works'() {
      let page;
      await boss(async person => {
        await readList(person, REAL);
        await person.shot('real');
        await openRow(person, OFFER, '제조');
        await person.press('run_fetch');
        await arrives(person, `form/${MODEL}/`);
        await person.settled();
        page = await person.location();
        await person.shot('real-waiting');
        await person.press('run_install');
        await confirm(person);
        await restart(person);
      }, {isReal: true});
      if (isHere) {
        const list = JSON.parse(await (await fetch(`${RAW}/${REAL}/HEAD/store.json`)).text());
        const newest = list.modules.filter(it => it.name === 'manufacturing').at(-1);
        const approved = JSON.parse(readFileSync(join(work, 'data/modules.approved'), 'utf8')).modules.find(it => it.name === 'manufacturing');
        assert.deepEqual([approved.sha256, approved.version, approved.store], [newest.sha256, newest.version, REAL]);
      }
      await boss(async person => {
        await person.visit(page);
        await person.reads({state: '사용 중'});
        await openRow(person, 'res.users', 'admin');
        await person.press('edit');
        await person.fill({group_ids: '제조 관리자'});
        await person.save();
        await person.saved('res.users');
      });
      await boss(async person => {
        await person.visit('list/manufacturing.bom');
        await person.press('new');
        await person.fill({name: '소형 포장', product_id: '스테이플러 소형', product_qty: '3'});
        await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity: '4'});
        await person.save();
        await person.saved('manufacturing.bom');
        await person.visit('list/manufacturing.work');
        await person.press('new');
        await person.fill({name: '첫 일', bom_id: '소형 포장'});
        await person.save();
        await person.saved('manufacturing.work');
        await person.press('run_finish');
        await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
        await person.settled();
        await person.reads({state: '완료'});
      }, {isOffice: true});
    },
  }),
}, async () => {
  server?.child.kill('SIGTERM');
  await server?.ended;
});

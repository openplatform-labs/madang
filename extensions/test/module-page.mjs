// A module comes in through the page of the administration, works, rests, works again, and goes when it has no data.
// From extensions/: node test/module-page.mjs platform/target/release/madang platform/assets [bundle]
// With `bundle` the same module comes in several files, and the bundle of the project module too.
// With platform/tools/rattle-program.sh in place of the program, its data is on another machine and isn't looked at.
import assert from 'node:assert/strict';
import {createHash, randomUUID} from 'node:crypto';
import {chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const isBundle = process.argv[4] === 'bundle';
const PROJECT = resolve('packages/project.madang');
const FILE = isBundle ? bundled(resolve('packages/manufacturing.mod')) : resolve('packages/manufacturing.mod');
const NAME = isBundle ? 'manufacturing.madang' : 'manufacturing.mod';
const MODEL = 'ir.module';
const WORK = 'manufacturing.work';
const BOM = 'manufacturing.bom';
const out = join(target, isBundle ? 'module-page-bundle' : 'module-page');
const password = randomUUID();
const sum = path => createHash('sha256').update(readFileSync(path)).digest('hex');
const isHere = !process.argv[2].endsWith('.sh');
const CONFIRM = 'dialog[open] > .dialog-actions > :last-child:is(button), dialog[open] > .dialog-actions > :last-child button';
let server;
let page;
let place;
let orders;

/** The same module, taken apart, with remarks that make it nearly as large as a bundle may be. */
function bundled(file) {
  const text = readFileSync(file, 'utf8');
  const [first, about] = [text.indexOf('\n\n') + 1, text.indexOf('\nabout\n') + 1];
  const remarks = [1, 2, 3, 4].map(n => [`parts/remarks${n}.mod`, '# ""\n'.repeat(24000)]);
  const parts = ['parts/all.mod', ...remarks.map(([path]) => path)];
  const pieces = [
    ['module.mod', `${text.slice(0, first)}${parts.map(path => `  part ${path}\n`).join('')}`],
    ['about.a2ui', text.slice(about + 'about\n'.length)],
    ['parts/all.mod', text.slice(first, about)],
    ...remarks,
  ];
  const whole = join(work, 'a.madang');
  const lines = pieces.map(([path, piece]) => `file ${path} ${Buffer.byteLength(piece)}\n${piece}\n`);
  writeFileSync(whole, `madang bundle 1\n${lines.join('')}end\n`);
  return whole;
}

/** A new browser for each: the sessions end with every new start of the program. */
async function boss(check, isOffice = false) {
  const chrome = await launch(join(work, `chrome-${randomUUID()}`));
  try {
    const address = await server.ready;
    const person = {page: chrome, ...hands(chrome, isOffice ? address : server.admin, `${out}/`)};
    await chrome.size(1280);
    await person.open();
    await person.signIn('admin', password);
    await person.shown('home');
    await check(person);
    person.quiet();
  } finally {
    await chrome.close();
  }
}

async function confirm(person) {
  await person.shows(CONFIRM);
  await person.click(CONFIRM);
  await person.settled();
}

/** Presses the button that starts the program again, and waits until it answers. */
async function restart(person) {
  const before = server.log.split('ready at').length;
  await person.press('run_restart');
  await confirm(person);
  for (let i = 0; server.log.split('ready at').length === before; i++) {
    assert.ok(i < 200, server.log);
    await new Promise(done => setTimeout(done, 50));
  }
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
  await person.shot('upload');
  await person.save();
  return person.saved(MODEL);
}

async function install(data) {
  server = start(['--data', data, '--demo'], {MADANG_ADMIN_PASSWORD: password});
  await boss(async person => {
    await person.visit(`list/${MODEL}`);
    await person.shot('list');
    page = `form/${MODEL}/${await upload(person, FILE)}`;
    const text = await person.text('body');
    assert.match(text, /누가 만들었는지 마당이 확인하지 못했습니다/);
    assert.match(text, /필요한 권한/);
    assert.match(text, /제작자의 소개/);
    assert.equal(/들어 있는 파일/.test(text), isBundle);
    if (isBundle) assert.match(text, /module\.mod \([\d,]+바이트\)\s+parts\/all\.mod \([\d,]+바이트\)\s+parts\/remarks1\.mod/);
    await person.shot('waiting');
    if (isHere) assert.ok(!existsSync(join(data, 'modules', NAME)));
    await person.press('run_install');
    await person.shot('allow', {full: false});
    await confirm(person);
    await person.shot('allowed');
    await restart(person);
  });
  if (isHere) assert.equal(sum(join(data, 'modules', NAME)), sum(FILE));
}

async function stop() {
  server.child.kill('SIGTERM');
  await server.ended;
}

/** Gives the administrator the rights of the module. Returns the page of the user. */
async function makeManager(person) {
  await person.visit('list/res.users');
  const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes('admin'))?.dataset.id`);
  await person.visit(`form/res.users/${id}`);
  await person.press('edit');
  await person.fill({group_ids: '제조 관리자'});
  await person.save();
  return `form/res.users/${await person.saved('res.users')}`;
}

/** The folder of the files can't be changed, so the deletion fails after the ledger has lost the module's groups. */
async function removeInVain() {
  const files = join(place, 'modules');
  let user;
  await boss(async person => {
    user = await makeManager(person);
    await person.visit(page);
    await person.press('run_remove');
    await confirm(person);
    chmodSync(files, 0o500);
    await restart(person);
  });
  chmodSync(files, 0o700);
  assert.match(server.log, /going back to the modules from before/);
  await boss(async person => {
    await person.visit(page);
    await person.reads({state: '사용 중'});
    assert.match(await person.text('body'), /지우기: 하지 못했습니다/);
    await person.shot('not-gone');
    await person.visit(user);
    assert.match(await person.text('body'), /제조 관리자/);
  });
}

await run({
  async 'it is put in from the page and works'() {
    place = join(work, 'used');
    await install(place);
    await boss(async person => {
      await person.visit(page);
      await person.reads({state: '사용 중'});
      await person.shot('in-use');
      await makeManager(person);
    });
    await boss(async person => {
      await person.visit(`list/${BOM}`);
      await person.press('new');
      await person.fill({name: '소형 포장', product_id: '스테이플러 소형', product_qty: '3'});
      await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity: '4'});
      await person.save();
      const bom = `form/${BOM}/${await person.saved(BOM)}`;
      const made = [];
      for (const name of ['끝낸 일', '남은 일']) {
        await person.visit(`list/${WORK}`);
        await person.press('new');
        await person.fill({name, bom_id: '소형 포장'});
        await person.save();
        made.push(`form/${WORK}/${await person.saved(WORK)}`);
      }
      await person.visit(made[0]);
      await person.press('run_finish');
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.reads({state: '완료'});
      orders = [bom, ...made];
    }, true);
  },

  async 'with data it can not be deleted, but it can rest'() {
    await boss(async person => {
      await person.visit(page);
      await person.press('run_remove');
      await confirm(person);
      const text = await person.text('body');
      assert.match(text, /남은 자료가 있어 지우지 않았습니다/);
      assert.match(text, /작업 지시 2건/);
      await person.shot('kept', {full: false});
      await person.visit(page);
      await person.press('run_stop');
      await confirm(person);
      await restart(person);
    });
    await boss(async person => {
      await person.visit(page);
      await person.reads({state: '중지'});
      await person.shot('stopped');
    });
    await boss(async person => {
      assert.doesNotMatch(await person.text('body'), /작업 지시/);
      for (const order of orders) {
        await person.visit(order);
        assert.equal(await person.location(), order);
        assert.equal(await person.count(person.at('edit')), 0, order);
        assert.equal(await person.count(person.at('run_finish')), 0, order);
      }
      await person.shot('read-only');
    }, true);
  },

  async 'it works again as before'() {
    await boss(async person => {
      await person.visit(page);
      await person.press('run_start');
      await person.settled();
      await restart(person);
    });
    await boss(async person => {
      await person.visit(orders[2]);
      await person.press('run_finish');
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.reads({state: '완료'});
    }, true);
    await stop();
  },

  async 'without data it goes'() {
    place = join(work, 'empty');
    await install(place);
    if (isHere) await removeInVain();
    await boss(async person => {
      await person.visit(page);
      await person.press('run_remove');
      await confirm(person);
      await restart(person);
    });
    if (isHere) assert.ok(!existsSync(join(place, 'modules', NAME)));
    if (isHere) assert.equal(readdirSync(join(place, 'backups')).length, 2);
    await boss(async person => {
      await person.visit(`list/${MODEL}`);
      assert.doesNotMatch((await person.rows()).join(), /manufacturing|제조/);
      await person.shot('gone');
    });
    // The next start on its own finds nothing to do.
    await stop();
    server = start(['--data', place]);
    await server.ready;
    await stop();
  },

  ...(isBundle && {
    async 'the project module comes as one bundle, and says why it can not rest'() {
      place = join(work, 'project');
      server = start(['--data', place], {MADANG_ADMIN_PASSWORD: password});
      await boss(async person => {
        page = `form/${MODEL}/${await upload(person, PROJECT)}`;
        assert.match(await person.text('body'), /rules\/buttons\.mod/);
        await person.press('run_install');
        await confirm(person);
        await restart(person);
      });
      if (isHere) assert.equal(sum(join(place, 'modules', 'project.madang')), sum(PROJECT));
      await boss(async person => {
        await person.visit(page);
        await person.reads({state: '사용 중'});
        await person.shot('project');
        await person.page.size(390);
        await person.visit(`list/${MODEL}`);
        await person.visit(page);
        await person.shot('project-narrow');
        await person.page.size(1280);
        await person.press('run_stop');
        await confirm(person);
        assert.match(await person.text('body'), /중지할 수 없습니다/);
        await person.visit(page);
        await person.press('run_remove');
        await confirm(person);
        await restart(person);
      });
      if (isHere) assert.ok(!existsSync(join(place, 'modules', 'project.madang')));
      await stop();
    },
  }),
});

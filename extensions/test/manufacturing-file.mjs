// The plain program, and the module as a file beside its data. Nothing is built in between.
// From extensions/: node test/manufacturing-file.mjs platform/target/release/madang platform/assets
import assert from 'node:assert/strict';
import {createHash, randomUUID} from 'node:crypto';
import {copyFileSync, mkdirSync, readFileSync, renameSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const FILE = resolve('packages/manufacturing.mod');
const WORK = 'manufacturing.work';
const BOM = 'manufacturing.bom';
const data = join(work, 'data');
const out = join(target, 'manufacturing-file');
const password = randomUUID();
const sum = path => createHash('sha256').update(readFileSync(path)).digest('hex');
const program = sum(resolve(process.argv[2]));
const base = ['--data', data, '--demo'];
let server;
let order;
let moves;

const transfers = person => person.page.js(`[...document.querySelectorAll('madang-flow a')]
  .map(a => a.getAttribute('href').replace(/^#\\//, '')).filter(href => href.startsWith('form/stock.transfer/'))`);

/** The lines with the amounts, of the goods that went out and of those that came in. */
async function values(person) {
  const rows = [];
  for (const move of moves) {
    await person.visit(move);
    rows.push(await person.texts(`${person.at('value_ids')} [data-row]`));
  }
  return rows.sort((a, b) => b.length - a.length);
}

async function stop() {
  server.child.kill('SIGTERM');
  await server.ended;
}

/** The administrator at the office, or at the administration. */
async function boss(check, isOffice = true) {
  const page = await launch(join(work, `chrome-${isOffice}`));
  try {
    const address = await server.ready;
    const person = {page, ...hands(page, isOffice ? address : server.admin, `${out}/`)};
    await page.size(1280);
    await person.open();
    await person.signIn('admin', password);
    await person.settled();
    await check(person);
    person.quiet();
  } finally {
    await page.close();
  }
}

await run({
  async 'without the file there is no such thing'() {
    server = start(base, {MADANG_ADMIN_PASSWORD: password});
    await boss(async person => {
      assert.doesNotMatch(await person.text('body'), /작업 지시/);
    });
    await stop();
  },

  async 'a file that nobody has allowed is left out, and the program says what it wants'() {
    mkdirSync(join(data, 'modules'), {recursive: true});
    copyFileSync(FILE, join(data, 'modules', 'manufacturing.mod'));
    server = start(base);
    await boss(async person => assert.doesNotMatch(await person.text('body'), /제조/));
    await stop();
    assert.match(server.log, /manufacturing.*허락하지 않은 모듈이라 쓰지 않습니다/);
    assert.ok(server.log.includes(`--approve-module manufacturing:${sum(FILE)}`), server.log);
  },

  async 'once allowed, the recipe is written and the order is finished'() {
    server = start([...base, '--approve-module', `manufacturing:${sum(FILE)}`]);
    await boss(async person => {
      await person.visit('list/res.users');
      const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes('admin'))?.dataset.id`);
      await person.visit(`form/res.users/${id}`);
      await person.press('edit');
      await person.fill({group_ids: '제조 관리자'});
      await person.save();
      await person.saved('res.users');
    }, false);
    await boss(async person => {
      await person.visit(`list/${WORK}`);
      await person.visit(`list/${BOM}`);
      await person.press('new');
      await person.fill({name: '포장 다이어리', product_id: '맞춤 다이어리 A5', product_qty: '3'});
      await person.addLine('material_ids', {product_id: '택배 상자 중', quantity: '7'});
      await person.addLine('material_ids', {product_id: '더블클립 25mm', quantity: '4'});
      await person.shot('recipe');
      await person.save();
      assert.match((await person.errors()).join(' '), /'완제품'은 로트나 일련번호 없이 재고를 관리하는 상품이어야 합니다/);
      await person.shot('refused');
      await person.fill({product_id: '스테이플러 소형'});
      await person.save();
      await person.saved(BOM);
      await person.visit(`list/${WORK}`);
      await person.press('new');
      await person.fill({name: '다이어리 포장', bom_id: '포장 다이어리'});
      await person.save();
      order = `form/${WORK}/${await person.saved(WORK)}`;
      await person.press('run_finish');
      const asked = await person.text('dialog[open]');
      assert.match(asked, /택배 상자 중.*7\s*개.*더블클립.*4\s*개.*스테이플러 소형.*3\s*개/);
      const [wide, room] = await person.page.js(`(t => [t.scrollWidth, document.querySelector('dialog[open]').clientWidth])(document.querySelector('dialog[open] table'))`);
      assert.ok(wide <= room, `the table of the review is cut off: ${wide} in ${room}`);
      await person.shot('review', {full: false});
      await person.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
      await person.settled();
      await person.reads({state: '완료'});
      await person.shot('done');
      moves = await transfers(person);
      assert.equal(new Set(moves).size, 2);
      const [went, came] = await values(person);
      assert.ok(went.some(row => row.includes('택배 상자 중') && row.includes('-2,505')), went.join());
      assert.ok(went.some(row => row.includes('더블클립') && row.includes('-4,200')), went.join());
      assert.equal(came.length, 1);
      assert.match(came[0], /스테이플러 소형.*6,705/);
    });
    await stop();
  },

  async 'after another start the order is still there, and the permission too'() {
    server = start(base);
    await boss(async person => {
      await person.visit(order);
      await person.reads({state: '완료'});
      assert.deepEqual(await transfers(person), moves);
    });
    await stop();
  },

  async 'without its file the program does not open the books, and with it all is as before'() {
    const place = join(data, 'modules', 'manufacturing.mod');
    renameSync(place, join(work, 'away.mod'));
    server = start(base);
    assert.equal(await Promise.race([server.ready.then(() => 'started', () => 'refused'), server.ended.then(() => 'refused')]), 'refused');
    assert.match(server.log, /허락한 모듈의 파일이 없습니다/);
    renameSync(join(work, 'away.mod'), place);
    server = start(base);
    await boss(async person => {
      await person.visit(order);
      await person.reads({state: '완료'});
    });
    await stop();
  },
}, () => assert.equal(sum(resolve(process.argv[2])), program, 'the program is another one'));

// What was agreed on, from both sides: a customer orders, signs with a key of their device and takes the file home, and a
// program outside keeps the hashes. Then somebody changes the database behind the back of Madang, once only the document
// and once everything. Usage: node web/test/flow/evidence.mjs [PROGRAM [ASSETS]], from the workspace, with `madang_shop` beside
// PROGRAM. The changes need PostgreSQL: see the part `evidence` of tools/postgres-tests.sh. Pictures are left in
// web/test/out/flow/evidence.
import assert from 'node:assert/strict';
import {execFileSync, spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {work} from '../../../crates/madang/tests/running.mjs';
import {launch} from '../cdp.mjs';
import {openOffice} from '../real/office.mjs';
import {customers, free} from './customers.mjs';
import {finish, openChannel, openTeamOf} from './team.mjs';

const OUTSIDE = fileURLToPath(new URL('../../../../connectors/evidence/', import.meta.url));
const {MADANG_TEST_POSTGRES: server, MADANG_TEST_POSTGRES_PASSWORD_FILE: secret, MADANG_TEST_CONTAINER: container} = process.env;
const sql = (text, base = 'evidence_walk') => execFileSync('docker', ['exec', '-i', container, 'psql', '-h', '127.0.0.1', '-U', 'madang', '-d', base, '-v', 'ON_ERROR_STOP=1', '-At'], {input: text, encoding: 'utf8'}).trim();
const database = server ? ['--database', `postgres://madang@${server}/evidence_walk`, '--database-password-file', secret] : [];
if (server) sql('create database evidence_walk', 'madang');

const [port, api] = [await free(), await free()];
const office = await openOffice('flow/evidence', ['--demo', '--commerce-port', String(port), '--api-port', String(api), ...database]);
const {root, admin, stock, account} = await openTeamOf(office, ['root', 'admin', 'stock', 'account']);
const {openShop, customer} = customers(office, port);
const GOODS = '링바인더 5cm';
const folder = join(work, 'evidence');
const made = {};
let buyer;

/** The program outside, as cron would run it. */
function keep(command = 'run') {
  const {status, stdout, stderr} = spawnSync(process.execPath, [join(OUTSIDE, 'madang-evidence.mjs'), '--config', join(folder, 'config.json'), command], {encoding: 'utf8'});
  assert.ok(!made.token || !(stdout + stderr).includes(made.token), 'the token is told');
  return [status, (stdout + stderr).trim()];
}

/** Somebody else with the tool alone. */
function check(...files) {
  const {status, stdout} = spawnSync(process.execPath, [join(OUTSIDE, 'check-file.mjs'), ...files.map(name => join(folder, name))], {encoding: 'utf8', env: {}});
  return [status, stdout];
}

/** Follows the link on the order. */
async function takeHome(name) {
  await buyer.go('orders', '.papers td a');
  await buyer.page.click('.papers td a');
  await buyer.shows('shop-proofs a[download]');
  const text = await buyer.page.js(`fetch(document.querySelector('shop-proofs a[download]').href).then(it => it.text())`);
  writeFileSync(join(folder, name), text);
  return JSON.parse(text);
}

async function restart() {
  await office.restart('SIGTERM');
  await buyer.page.js('location.reload()');
  await buyer.page.sleep(300);
  await buyer.login();
  await buyer.calm();
  for (const one of [admin]) {
    await one.open('home');
    await one.signIn(one.label, office.password);
    await one.shown('home');
  }
}

const steps = {
  async 'a manager starts to keep evidence, and a program outside gets a token'() {
    await root.arrive();
    await root.visit('list/ir.connection');
    await root.press('new');
    await root.fill({name: '증거 보관', task_ids: '증거'});
    await root.save();
    await root.saved('ir.connection');
    await root.press('help');
    await root.shows('dialog[open]');
    made.token = await root.value('dialog[open] textarea');
    await root.click('dialog[open] button[data-primary]');
    mkdirSync(folder);
    writeFileSync(join(folder, 'token'), made.token, {mode: 0o600});
    writeFileSync(join(folder, 'config.json'), JSON.stringify({madangUrl: `http://127.0.0.1:${api}`, madangTokenFile: 'token', stateDir: 'state'}));
    assert.deepEqual(keep('init'), [0, 'initialized']);
    assert.deepEqual(keep(), [0, 'off']);
    await admin.arrive();
    await admin.visit('form/commerce.watch/new');
    await admin.fill({person_id: '관리자'});
    await admin.save();
    await admin.saved('commerce.watch');
    await admin.press('run_start');
    await admin.run();
    await admin.shot('1-started');
    const [status, said] = keep();
    assert.equal(status, 0, said);
    assert.match(said, /^last=\d+ signed=\d+$/);
    await admin.visit('list/commerce.evidence');
    await admin.shot('2-evidence');
  },

  async 'a customer orders, makes a key for the device and signs what they have read'() {
    const shop = await openShop(await openChannel(admin, '고객 매장', {}, {name: '사무용품', category_ids: '사무용품'}));
    for (const [name, more] of [['모의상사 갑', {type: 'company'}], ['모의상사 갑 담당', {parent_id: '모의상사 갑', type: 'contact'}]]) {
      await admin.visit('form/res.partner/new');
      await admin.fill({name, ...more});
      await admin.save();
      await admin.saved('res.partner');
    }
    // A device signs for a name, not for an address.
    buyer = await customer('buyer', shop.address.replace('127.0.0.1', 'localhost'));
    await admin.visit('form/commerce.member/new');
    await admin.fill({partner_id: '모의상사 갑 담당', email: buyer.email, channel_ids: '고객 매장'});
    await admin.save();
    await admin.saved('commerce.member');
    await admin.press('run_invite');
    await admin.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await admin.shows(`dialog[open] ${admin.at('code')} textarea`);
    const code = await admin.value(`dialog[open] ${admin.at('code')} textarea`);
    await admin.run();
    await buyer.page.click('a[href="#/join"]');
    for (const [name, words] of [['code', code], ['new', buyer.password], ['again', buyer.password]]) await buyer.fill(`[name=${name}]`, words);
    await buyer.page.key('Enter');
    await buyer.shows('.shelf li', 15000);
    await buyer.calm();
    await buyer.put(GOODS, '120');
    await buyer.go('basket', '.send');
    await buyer.page.click('.send');
    await buyer.shows('.papers .state', 15000);
    await buyer.calm();
    made.order = await buyer.text('shop-order h1');
    assert.match(await buyer.text('shop-proofs'), /서명 없이 확인/);
    await buyer.shot('1-order');

    const {page} = buyer;
    await page.send('WebAuthn.enable');
    const {authenticatorId} = await page.send('WebAuthn.addVirtualAuthenticator', {options: {
      protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true}});
    await page.click('.who a');
    await buyer.shows('shop-keys form');
    for (const [password, sign] of [['wrong-one', '.note'], [buyer.password, '.key']]) {
      await buyer.fill('[name=key-password]', password);
      await page.key('Enter');
      await buyer.shows(sign, 15000);
      await buyer.calm();
    }
    await buyer.shot('2-key');
    await buyer.go('orders', '.papers td a');
    await page.click('.papers td a');
    await buyer.shows('shop-proofs td a');
    await page.click('shop-proofs td a');
    await buyer.shows('.with-key');
    assert.match(await buyer.text('shop-evidence'), /링바인더 5cm 120/);
    await buyer.shot('3-evidence');
    // Whoever isn't at the device can't.
    await page.send('WebAuthn.setUserVerified', {authenticatorId, isUserVerified: false});
    await page.click('.with-key');
    await buyer.shows('.wrong', 15000);
    await page.send('WebAuthn.setUserVerified', {authenticatorId, isUserVerified: true});
    await page.click('.with-key');
    await buyer.says('서명을 보냈습니다');
    made.place = await page.js('location.hash');
    const [status, said] = keep();
    assert.equal(status, 0, said);
    assert.match(said, /signatures=1 bad=0/);
    await page.js('location.reload()');
    await page.sleep(300);
    await buyer.shows('shop-evidence .state', 15000);
    made.signed = await buyer.text('shop-evidence .state');
    await buyer.shot('4-signed');
  },

  async 'the order, the goods and the invoice each leave one more, and the customer says that the goods have come'() {
    await admin.visit('home');
    await admin.take('고객이 보낸 주문', made.order, '.work-info a');
    await admin.shows('.timeline');
    await admin.press('run_confirm');
    if (await admin.count('dialog[open]')) await admin.run();
    made.form = await admin.location();
    await stock.arrive();
    await stock.take('오늘 보낼 것', '모의상사 갑', 'a');
    await stock.press('run_enter');
    const [line] = await stock.lines('moves');
    await stock.fillLine(line, {quantity: '20'});
    await stock.run();
    await admin.visit('home');
    await admin.visit(made.form);
    await admin.press('run_invoice');
    const invoice = await admin.saved('account.move');
    await account.arrive();
    await account.visit(`form/account.move/${invoice}`);
    await account.press('run_post');
    await buyer.go('shipments', '.papers td button');
    await buyer.page.click('.papers td button');
    await buyer.says('받았다는 확인');
    await buyer.shot('5-received');
    assert.equal(keep()[0], 0);
    await admin.visit('home');
    await admin.visit(made.form);
    await admin.shot('3-order');
    assert.equal(await admin.count('[data-tone="bad"]'), 0);
  },

  async 'the file is good to somebody with the tool alone, and to a browser without a network'() {
    const file = await takeHome('before.json');
    await buyer.shot('6-order');
    const [status, said] = check('before.json');
    assert.equal(status, 0, said);
    for (const word of ['고객이 수락한 것', '확정한 주문', '납품 확인', '청구서', '고객의 서명이 맞습니다', '판매자의 서명이 맞습니다']) assert.ok(said.includes(word), `${word}: ${said}`);
    assert.ok(!JSON.stringify(file).includes('담당'), 'somebody is named in what cannot be changed');
    const page = await launch(join(work, 'chrome-tool'));
    await page.size(1000);
    await page.send('Network.enable');
    await page.send('Network.emulateNetworkConditions', {offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0});
    await page.open(pathToFileURL(join(OUTSIDE, 'check.html')).href);
    const choose = async (...names) => {
      const {root: {nodeId}} = await page.send('DOM.getDocument');
      const {nodeId: input} = await page.send('DOM.querySelector', {nodeId, selector: '#files'});
      await page.js(`document.querySelector('#result').replaceChildren()`);
      await page.send('DOM.setFileInputFiles', {nodeId: input, files: names.map(name => join(folder, name))});
      await page.wait(`document.querySelector('.verdict')`);
      return page.js(`document.querySelector('.verdict').className`);
    };
    assert.equal(await choose('before.json'), 'verdict good');
    await page.shot(`${office.out}tool-good.png`);
    writeFileSync(join(folder, 'changed.json'), readFileSync(join(folder, 'before.json'), 'utf8').replaceAll('\\"120\\"', '\\"121\\"'));
    assert.equal(await choose('changed.json'), 'verdict bad');
    await page.shot(`${office.out}tool-bad.png`);
    assert.deepEqual(page.logs.filter(line => !line.startsWith('verbose')), []);
    await page.close();
  },
};

const line = () => `madang."sale.order.line" where quantity = 120 and order_id = (select id from madang."sale.order" where name = '${made.order}')`;
const attack = {
  async 'only the document is changed in the database: Madang finds it when it starts'() {
    office.server.child.kill('SIGTERM');
    await office.server.ended;
    assert.equal(sql(`update ${line().replace(' where', ' set quantity = 121 where')}`), 'UPDATE 1');
    await restart();
    assert.match(office.server.log, /evidence: \d+ checked, 1 troubles/);
    await admin.visit('list/commerce.trouble');
    assert.ok((await admin.rows()).some(row => row.includes(made.order)));
    await admin.shot('4-trouble');
    await admin.visit(made.form);
    await admin.shot('5-warning');
    assert.match(await admin.text('main'), /이 문서가 증거와 다릅니다/);
  },

  async 'document, evidence and every hash are made again: Madang finds nothing, and both outside do'() {
    office.server.child.kill('SIGTERM');
    await office.server.ended;
    const rows = JSON.parse(sql('select json_agg(json_build_object(\'id\', id, \'text\', text, \'hash\', hash, \'previous\', null) order by no) from madang."commerce.evidence"'));
    const now = new Map();
    let previous = null, script = '';
    for (const row of rows) {
      const told = JSON.parse(row.text);
      told.previous = previous;
      told.former &&= now.get(told.former) ?? told.former;
      told.deal = told.deal.map(hash => now.get(hash) ?? hash);
      if (told.document.number === made.order) for (const it of told.document.lines) if (it.quantity === '120') it.quantity = '121';
      const text = JSON.stringify(told);
      previous = createHash('sha256').update(text).digest('hex');
      now.set(row.hash, previous);
      if (previous !== row.hash) script += `update madang."commerce.evidence" set text = $e$${text}$e$, hash = '${previous}' where id = ${row.id};\n`;
    }
    assert.ok(script);
    sql(`begin; ${script} update madang."commerce.head" set last_hash = '${previous}'; delete from madang."commerce.signature"; commit`);
    await restart();
    assert.match(office.server.log, /evidence: \d+ checked, 0 troubles/);
    const [status, said] = keep();
    assert.equal(status, 1);
    assert.match(said, /^other_hash_from=\d+$/);
    await admin.visit('list/commerce.trouble');
    await admin.shot('6-kept');
    assert.ok((await admin.rows()).length >= 1);
    await takeHome('after.json');
    assert.equal(check('after.json')[0], 0, 'alone it looks good');
    const [both, why] = check('before.json', 'after.json');
    assert.equal(both, 1);
    assert.match(why, /둘 가운데 하나는 나중에 다시 만든 것입니다/);
    await buyer.shot('7-after');
  },
};
if (!server) console.log('skipped: without PostgreSQL nobody changes the database here');

await office.work({
  ...steps, ...(server && attack),
  async 'on a telephone nothing sticks out, and nobody has logged a secret'() {
    await buyer.page.size(360);
    for (const place of ['shipments', 'orders']) {
      await buyer.go(place);
      await buyer.shot(`phone-${place}`);
    }
    await buyer.page.click('.papers td a');
    await buyer.shows('shop-proofs td a');
    await buyer.shot('phone-order');
    await buyer.page.click('shop-proofs td a');
    await buyer.shows('shop-evidence h1');
    await buyer.shot('phone-evidence');
    await buyer.page.click('.who a');
    await buyer.shows('shop-keys');
    await buyer.shot('phone-account');
    await admin.page.size(360);
    for (const list of ['commerce.evidence', 'commerce.watch', 'commerce.key']) {
      await admin.visit(`list/${list}`);
      await admin.shot(`phone-${list}`);
      await admin.click('madang-table tr[data-id] td:not(:has(input))');
      await admin.page.wait(`location.hash.startsWith('#/form/${list}')`);
      await admin.settled();
      await admin.shot(`phone-form-${list}`);
    }
    for (const word of [made.token, buyer.password]) assert.ok(!office.server.log.includes(word));
    buyer.quiet(/status of 40/);
    await buyer.page.close();
  },
  ...(!server && {'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, [root, admin, stock, account])}),
});

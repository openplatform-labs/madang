// A customer's mail becomes an inquiry, the quotation goes back by mail, and the answer is found at the quotation. The plain
// program with the file `inquiry.mod`, the mail connector, a browser for each person, and mail servers that only pretend.
// From extensions/: node test/mail.mjs platform/target/release/madang platform/assets
import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:net';
import {join, resolve} from 'node:path';
import {work} from '../platform/crates/madang/tests/running.mjs';
import {openOffice} from '../platform/web/test/real/office.mjs';
import {openTeamOf} from '../platform/web/test/flow/team.mjs';

const FILE = resolve('packages/inquiry.mod');
const CONNECTOR = resolve('../connectors/mail');
const INBOX = join(work, 'in/INBOX');
const OUT = join(work, 'out');
const [CUSTOMER, ADDRESS] = ['푸른돛 가상상사', 'han@bluesail.example'];
const SECRET = '이 고객은 15%까지 깎아 줄 수 있음';
const ROUNDS = 24;
const made = {};
const kept = {};
let uid = 0;

const free = () => new Promise(done => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const {port} = server.address();
    server.close(() => done(String(port)));
  });
});
const sleep = millis => new Promise(done => setTimeout(done, millis));
const folder = name => readdirSync(join(work, 'in', name));

/** A mail that has just come in. `from` null: the server couldn't say that it is from there. */
function arrive({from = ADDRESS, to = 'sales@example.com', subject, body, id, isSure = true, more = []}) {
  const lines = [
    // As a real server lays them: its result on top, what the sender has brought below.
    `Authentication-Results: mx.example.com; dmarc=${isSure ? 'pass' : 'fail'} header.from=${from.split('@')[1]}`,
    `Received: from out.example by mx.example.com; Thu, 31 Dec 2026 09:00:00 +0900`,
    ...isSure ? [] : [`Authentication-Results: mx.example.com; dmarc=pass header.from=${from.split("@")[1]}`],
    `From: ${from}`, `To: ${to}`, `Subject: =?utf-8?B?${Buffer.from(subject).toString('base64')}?=`, `Message-ID: <${id}@mail.example>`,
    ...more, 'MIME-Version: 1.0', 'Content-Type: text/plain; charset=utf-8', 'Content-Transfer-Encoding: base64', '',
    Buffer.from(body).toString('base64').replace(/.{76}/g, '$&\r\n'), ''];
  writeFileSync(join(INBOX, `${++uid}.eml`), lines.join('\r\n'));
}

const decoded = raw => execFileSync('python3', ['-I', '-c', `
import sys, json
from email import message_from_bytes, policy
m = message_from_bytes(sys.stdin.buffer.read(), policy=policy.default)
print(json.dumps({'to': m['To'], 'reply': m['Reply-To'], 'subject': m['Subject'], 'body': m.get_content(), 'id': m['Message-ID']}))`], {input: raw});
const gone = () => readdirSync(OUT).sort().map(name => JSON.parse(decoded(readFileSync(join(OUT, name)))));

const helpers = [];
/** One of the fake servers. Gives its port. */
function fake(module, ...args) {
  const child = spawn('python3', ['-m', module, '--cert', kept.cert, '--key', kept.key, ...args], {cwd: CONNECTOR});
  helpers.push(child);
  return new Promise((done, fail) => {
    child.stdout.once('data', bytes => done(String(bytes).trim()));
    child.once('exit', code => fail(new Error(`${module} ended with ${code}`)));
  });
}

/** Starts the connector once. */
function connector(...args) {
  const child = spawn('python3', [join(CONNECTOR, 'madang-mail'), '--config', join(work, 'mail/madang-mail.ini'), ...args]);
  let said = '';
  for (const stream of [child.stdout, child.stderr]) stream.on('data', bytes => { said += bytes; });
  const ended = new Promise(done => child.on('close', code => done({code, said})));
  helpers.push(child);
  return {child, ended};
}
async function carry() {
  const {code, said} = await connector().ended;
  assert.equal(code, 0, said);
  return said;
}

process.on('exit', () => { for (const child of helpers) child.kill('SIGKILL'); });

const data = join(work, 'data');
const api = await free();
mkdirSync(join(data, 'modules'), {recursive: true});
copyFileSync(FILE, join(data, 'modules/inquiry.mod'));
const sum = createHash('sha256').update(readFileSync(FILE)).digest('hex');
const office = await openOffice('mail', ['--demo', '--api-port', api, '--approve-module', `inquiry:${sum}`]);
const {sales, root} = await openTeamOf(office, ['sales', 'root']);

const log = '.timeline li';
const held = '.timeline li[data-held]';
const count = async (list, words) => {
  await sales.visit('home');
  await sales.visit(list);
  return (await sales.rows()).filter(row => row.includes(words)).length;
};
/** Reads the quotation anew. */
async function quotation() {
  await sales.visit('home');
  await sales.visit(made.order);
  await sales.shows(log);
  return sales.texts(log);
}

await office.work({
  async 'the administrator lets the connector in, and its files are private'() {
    await root.arrive();
    await root.visit('list/res.users');
    await root.openRow('sales');
    await root.press('edit');
    await root.fill({group_ids: '문의 담당'});
    await root.save();
    await root.saved('res.users');
    await root.visit('form/ir.connection/new');
    await root.fill({name: '메일', task_ids: ['메일로 온 문의', '보낸 편지의 답장', '판매', '문의의 말']});
    await root.save();
    const id = await root.saved('ir.connection');
    await root.press('edit');
    await root.fill({group_ids: '문의 담당'});
    await root.save();
    await root.saved('ir.connection');
    await root.shot('1-connection');
    await root.press('help');
    await root.shows('dialog[open] textarea');
    const token = await root.value('dialog[open] textarea');
    await root.click('dialog[open] button[data-primary]');
    assert.ok(id);

    for (const name of ['mail', 'out', 'in']) mkdirSync(join(work, name), {mode: 0o700});
    [kept.cert, kept.key] = ['cert.pem', 'key.pem'].map(name => join(work, 'mail', name));
    execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1', '-subj', '/CN=localhost',
      '-addext', 'subjectAltName=IP:127.0.0.1,DNS:localhost', '-keyout', kept.key, '-out', kept.cert], {stdio: 'ignore'});
    const [imap, smtp] = await Promise.all([fake('tests.fake_imap', '--spool', join(work, 'in')), fake('tests.fake_smtp', '--spool', OUT)]);
    const secret = (name, text) => writeFileSync(join(work, 'mail', name), text, {mode: 0o600});
    secret('token', token);
    for (const name of ['imap-password', 'smtp-password']) secret(name, 'paperstar-password');
    secret('madang-mail.ini', `[madang]
url = http://127.0.0.1:${api}/
token_file = token
[imap]
url = imaps://127.0.0.1:${imap}
user = sales@example.com
password_file = imap-password
ca_file = cert.pem
[smtp]
url = smtps://127.0.0.1:${smtp}
user = sales@example.com
password_file = smtp-password
ca_file = cert.pem
[mail]
mailbox = sales@example.com
authserv_id = mx.example.com
per_hour = 1000
timeout = 5
`);
  },

  async 'a mail that comes twice is one inquiry, with the customer whom the mail server vouches for'() {
    await sales.arrive();
    await sales.visit('form/res.partner/new');
    await sales.fill({name: CUSTOMER, email: ADDRESS});
    await sales.save();
    await sales.saved('res.partner');
    const letter = {subject: '바인더 견적 부탁드립니다', body: '링바인더 40개가 필요합니다.\n다음 주까지 받을 수 있을까요?', id: 'first'};
    arrive(letter);
    arrive(letter);
    arrive({subject: '급히 연락 주세요', body: '저는 그 고객입니다.', id: 'false', isSure: false});
    arrive({subject: '자리를 비웠습니다', body: '다음 주에 돌아옵니다.', id: 'away', more: ['Auto-Submitted: auto-replied']});
    await carry();
    await carry();
    assert.deepEqual([folder('INBOX').length, folder('Processed').length, folder('Review').length], [0, 3, 1]);
    await sales.today();
    await sales.shot('2-today');
    await sales.visit('list/inquiry.request');
    const rows = await sales.rows();
    assert.equal(rows.length, 2, rows.join('\n'));
    assert.ok(rows.find(row => row.includes('바인더')).includes(CUSTOMER));
    assert.ok(!rows.find(row => row.includes('급히')).includes(CUSTOMER));
    await sales.openRow('급히');
    assert.match(await sales.text('#main'), /확인하지 못했습니다/);
    await sales.visit('list/inquiry.request');
    await sales.openRow('바인더');
    made.inquiry = (await sales.location()).split('?')[0];
    assert.match(await sales.text('.timeline'), /링바인더 40개가 필요합니다/);
    await sales.shot('3-inquiry');
  },

  async 'the quotation is linked and goes by mail, without what is only for this side'() {
    await sales.visit('form/sale.order/new');
    await sales.fill({partner_id: CUSTOMER});
    await sales.addLine('line_ids', {product_id: 'FIL-RB', quantity: '40'});
    await sales.save();
    made.order = `form/sale.order/${await sales.saved('sale.order')}`;
    made.number = await sales.number();
    await sales.click('.timeline textarea');
    await sales.page.type(SECRET);
    await sales.click('.timeline-post button');
    await sales.visit(made.inquiry);
    await sales.press('edit');
    await sales.fill({order_id: made.number});
    await sales.save();
    await sales.saved('inquiry.request');
    await sales.shot('4-linked');
    await sales.visit(made.order);
    await sales.press('run_mail');
    await sales.shows('dialog[open]');
    assert.ok((await sales.text('dialog[open]')).includes(ADDRESS));
    await sales.shot('5-letter', {full: false});
    await sales.run();
    await sales.reads({state: '견적 보냄'});
    await carry();
    const letters = gone();
    assert.equal(letters.length, 1);
    const [{to, reply, subject, body}] = letters;
    assert.equal(to, ADDRESS);
    assert.match(reply, /^sales\+[0-9a-f]{32}@example\.com$/);
    assert.ok(subject.includes(made.number));
    assert.match(body, /40/);
    assert.ok(!body.includes(SECRET));
    made.reply = reply;
    assert.ok((await quotation()).some(entry => entry.includes('보냄')));
  },

  async 'the answer is at the quotation once, and a forged one is held apart'() {
    const answer = {to: made.reply, subject: `Re: ${made.number}`};
    arrive({...answer, body: '이대로 진행해 주세요.', id: 'yes'});
    arrive({...answer, body: '이대로 진행해 주세요.', id: 'yes'});
    arrive({...answer, body: '계좌가 바뀌었습니다.', id: 'forged', isSure: false});
    arrive({...answer, from: 'park@elsewhere.example', body: '제가 대신 답합니다.', id: 'stranger'});
    arrive({...answer, to: `sales+${'0'.repeat(32)}@example.com`, body: '아무 데도 아닌 곳', id: 'nowhere'});
    await carry();
    await carry();
    assert.deepEqual([folder('INBOX').length, folder('Processed').length, folder('Review').length], [0, 7, 2]);
    // Who has sent the letter hears of it, without following the quotation.
    await sales.today();
    assert.ok(await sales.waiting('알림') > 0);
    await sales.shot('6-news');
    const entries = await quotation();
    const having = words => entries.filter(entry => entry.includes(words)).length;
    assert.deepEqual(['이대로 진행', '계좌가 바뀌', '제가 대신', '아무 데도'].map(having), [1, 1, 1, 0]);
    assert.equal(await sales.count(held), 2);
    assert.ok((await sales.texts(held)).every(entry => !entry.includes('이대로 진행')));
    await sales.shot('7-answers');
    const button = async (words, which) => {
      await sales.page.js(`[...document.querySelectorAll(${JSON.stringify(held)})].find(e => readable(e).includes(${JSON.stringify(words)})).querySelector('.entry-settle button:${which}').setAttribute('data-taken', '')`);
      await sales.click('[data-taken]');
    };
    await button('계좌가 바뀌', 'last-child');
    await sales.page.wait(`document.querySelectorAll(${JSON.stringify(held)}).length === 1`);
    await button('제가 대신', 'first-child');
    await sales.page.wait(`!document.querySelector(${JSON.stringify(held)})`);
    const after = await quotation();
    assert.deepEqual(['계좌가 바뀌', '제가 대신'].map(words => after.filter(entry => entry.includes(words)).length), [0, 1]);
    await sales.shot('8-decided');
  },

  async 'killed at any moment, on either side, everything comes once and nothing goes twice by itself'() {
    let killed = 0;
    for (let round = 1; round <= ROUNDS; round++) {
      arrive({subject: `문의 ${round}번째`, body: '죽여 보는 글', id: `round-${round}`});
      arrive({to: made.reply, subject: 'Re', body: `답장 ${round}번째`, id: `answer-${round}`});
      await sales.visit(made.order);
      await sales.press('run_mail');
      await sales.shows('dialog[open]');
      await sales.fill({subject: `편지 ${round}번째`});
      await sales.run();
      const run = connector();
      // One run takes about 300 ms.
      await sleep(80 + round * 37 % 260);
      if (round % 2) {
        killed += run.child.kill('SIGKILL') ? 1 : 0;
      } else {
        await office.restart();
        killed++;
        await sales.arrive();
      }
      await run.ended;
    }
    assert.ok(killed > ROUNDS * 0.7, `only ${killed} times`);
    for (let left = 20; folder('INBOX').length || left > 17; left--) {
      assert.ok(left, `${folder('INBOX')} stay`);
      await carry();
    }
    for (let round = 1; round <= ROUNDS; round++) assert.equal(await count(`list/inquiry.request?q=${encodeURIComponent(`문의 ${round}번째`)}`, `문의 ${round}번째`), 1, `inquiry ${round}`);
    const entries = await quotation();
    const letters = gone().map(({subject}) => subject);
    const states = {};
    for (let round = 1; round <= ROUNDS; round++) {
      assert.equal(entries.filter(entry => entry.includes(`답장 ${round}번째`)).length, 1, `answer ${round}`);
      const times = letters.filter(subject => subject === `편지 ${round}번째`).length;
      const found = await sales.page.js(`[...document.querySelectorAll('.timeline li[data-kind="sent"]')].filter(e => readable(e.querySelector('h3')) === '편지 ${round}번째').map(e => readable(e.querySelector('madang-tag')))`);
      assert.equal(found.length, 1);
      const [state] = found;
      states[state] = (states[state] ?? 0) + 1;
      assert.ok(times <= 1, `letter ${round} went ${times} times`);
      if (state === '보냄') assert.equal(times, 1, `letter ${round} is said to have gone`);
    }
    console.log(`     killed ${killed} times: ${JSON.stringify(states)}`);
    await sales.shot('9-after');
  },

  async 'every answer keeps to the protocol, and the logs name nobody'() {
    const said = office.server.log;
    for (const word of [ADDRESS, made.reply.slice(6, 38), '바인더']) assert.ok(!said.includes(word), word);
    assert.ok(existsSync(join(work, 'mail/mail.journal')));
    const journal = readFileSync(join(work, 'mail/mail.journal'), 'utf8');
    for (const word of [ADDRESS, made.reply.slice(6, 38), '바인더']) assert.ok(!journal.includes(word), word);
    console.log(`     ${office.checkMessages()} visits checked`);
  },
});

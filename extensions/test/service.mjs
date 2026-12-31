// The points 8 to 14 of service/ACCEPTANCE.md, and the story as people see it: the plain program with the file `service.mod`,
// the connector `connectors/portal`, and the customers' desk of service/portal.mjs. Written by those who judge.
// From extensions/: node test/service.mjs platform/target/release/madang platform/assets [NEXT_PROGRAM NEXT_ASSETS]
// With a next version, the same data are opened by it at the end, and the story goes on.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {chmodSync, copyFileSync, cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:net';
import {join, resolve} from 'node:path';
import {hasNext, next} from './versions.mjs';
import {work} from '../platform/crates/madang/tests/running.mjs';
import {openOffice} from '../platform/web/test/real/office.mjs';
import {openTeamOf} from '../platform/web/test/flow/team.mjs';
import {openPortal} from '../service/portal.mjs';

const FILE = resolve('packages/service.mod');
const CONNECTOR = resolve('../connectors/portal/madang-portal.mjs');
const LIST = 'list/service.request';
const [CUSTOMER, ADDRESS] = ['푸른돛 가상상사', 'han@bluesail.example'];
const KEY = 'portal-key-paperstar';
const KILLS = 24;
const made = {};
const children = new Set();
const place = join(work, 'portal');
const config = join(place, 'config.json');
const state = join(place, 'state');

const sleep = millis => new Promise(done => setTimeout(done, millis));
const free = () => new Promise(done => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const {port} = server.address();
    server.close(() => done(String(port)));
  });
});
process.on('exit', () => { for (const child of children) child.kill('SIGKILL'); });

let said = '';
function connector(command = [], file = config) {
  const child = spawn(process.execPath, [CONNECTOR, '--config', file, ...command]);
  children.add(child);
  let words = '';
  for (const stream of [child.stdout, child.stderr]) stream.on('data', bytes => { words += bytes; });
  const ended = new Promise(done => child.on('close', code => {
    children.delete(child);
    said += words;
    done({code, said: words});
  }));
  return {child, ended};
}
async function carry(...command) {
  const {code, said: words} = await connector(command).ended;
  assert.equal(code, 0, words);
  return words;
}
async function refused(...command) {
  const {code, said: words} = await connector(command).ended;
  assert.notEqual(code, 0, words);
  return words;
}

const portal = await openPortal(KEY);
let counted = 1000;
/** A customer writes. */
function ticket(more = {}) {
  const id = `T-${++counted}`;
  portal.add({id, customer: {name: '한바다', email: ADDRESS, email_confirmed: true}, product: {code: 'FIL-RB', serial: 'SN-7781'},
    title: `접수 ${id}`, message: '닫히지 않습니다.', preferred_date: '2027-01-05', urgent: false, photos: [], ...more});
  return id;
}
const followup = (thread, message, more = {}) => ticket({kind: 'followup', thread, message, product: undefined, preferred_date: undefined, urgent: undefined, ...more});
const stateOf = id => portal.tickets.get(id).state;
const answers = words => [...portal.replies.values()].filter(it => it.title === words || it.message === words);

const data = join(work, 'data');
const api = await free();
mkdirSync(join(data, 'modules'), {recursive: true});
copyFileSync(FILE, join(data, 'modules/service.mod'));
const sum = createHash('sha256').update(readFileSync(FILE)).digest('hex');
const office = await openOffice('service', ['--demo', '--api-port', api, '--approve-module', `service:${sum}`]);
const {sales, stock, root} = await openTeamOf(office, ['sales', 'stock', 'root']);

const page = (facet, offset) => {
  const query = [facet && `facets=${facet}`, offset && `offset=${offset}`].filter(Boolean).join('&');
  return query ? `${LIST}?${query}` : LIST;
};
/** All rows of the list, of every page. The list itself finds the number only. */
async function everything(facet = '') {
  await sales.visit('home');
  const found = [];
  for (let offset = 0; ; offset += 40) {
    await sales.visit(page(facet, offset));
    const rows = await sales.rows();
    found.push(...rows.map(row => ({row, offset})));
    if (rows.length < 40) return found;
  }
}
const having = (rows, words) => rows.filter(({row}) => row.includes(words));
const listed = async (words, facet) => having(await everything(facet), words);
async function openTicket(title) {
  const found = await listed(title);
  assert.equal(found.length, 1, title);
  if (!found[0].offset) await sales.visit('home');
  await sales.visit(page('', found[0].offset));
  await sales.openRow(title);
  return (await sales.location()).split('?')[0];
}
async function reload(where) {
  await sales.visit('home');
  await sales.visit(where);
}
async function write(subject, body) {
  await sales.press('run_send_to_partner_id');
  await sales.shows('dialog[open]');
  await sales.fill({subject, body});
  await sales.run();
}
const entries = () => sales.texts('.timeline li');
const letter = subject => sales.page.js(`[...document.querySelectorAll('.timeline li[data-kind="sent"]')].filter(e => readable(e.querySelector('h3')) === ${JSON.stringify(subject)}).map(e => ({tag: readable(e.querySelector('madang-tag')), all: readable(e)}))`);
async function token() {
  await root.visit('list/ir.connection');
  await root.visit(made.connection);
  await root.press('help');
  await root.shows('dialog[open] textarea');
  const text = await root.value('dialog[open] textarea');
  await root.click('dialog[open] button[data-primary]');
  writeFileSync(join(place, 'token'), text, {mode: 0o600});
  return text;
}

await office.work({
  async 'the administrator lets the connector in'() {
    await root.arrive();
    await root.visit('list/res.users');
    await root.openRow('sales');
    await root.press('edit');
    await root.fill({group_ids: '수리 담당'});
    await root.save();
    await root.saved('res.users');
    await root.visit('form/ir.connection/new');
    await root.fill({name: '고객 창구', task_ids: ['고객 창구의 수리 접수', '보낸 편지의 답장', '수리 접수의 말']});
    await root.save();
    made.connection = `form/ir.connection/${await root.saved('ir.connection')}`;
    await root.press('edit');
    await root.fill({group_ids: '수리 담당'});
    await root.save();
    await root.saved('ir.connection');
    await root.shot('1-connection');
    mkdirSync(place, {mode: 0o700});
    writeFileSync(join(place, 'key'), KEY, {mode: 0o600});
    writeFileSync(config, JSON.stringify({connection: 'desk', madangUrl: `http://127.0.0.1:${api}`, portalUrl: portal.url,
      madangTokenFile: 'token', portalKeyFile: 'key', stateDir: 'state'}));
    made.token = await token();
    await carry('init');
    await sales.arrive();
    await sales.visit('form/res.partner/new');
    await sales.fill({name: CUSTOMER, email: ADDRESS});
    await sales.save();
    await sales.saved('res.partner');
  },

  async '8. every ticket of several pages is one document, however often it is read'() {
    const first = ticket({title: '고리가 닫히지 않습니다', message: '어제부터 닫히지 않습니다.\r\n사진을 붙입니다.', photos: [{name: 'ring.jpg', bytes: 182044}]});
    const many = Array.from({length: 120}, () => ticket({title: `여럿 ${counted}`, product: null}));
    await carry();
    for (const id of [first, ...many]) assert.equal(stateOf(id), 'taken', id);
    // As if the mark had been lost.
    for (const id of [first, many[5], many[77]]) portal.tickets.get(id).state = 'new';
    await carry();
    assert.equal((await listed('여럿')).length, 120);
    made.first = await openTicket('고리가 닫히지');
    const seen = await sales.text('#main');
    for (const words of [CUSTOMER, 'SN-7781', '사진을 붙입니다', 'ring.jpg', '182044']) assert.ok(seen.includes(words), words);
    assert.equal(portal.replies.size, 0);
    await sales.shot('2-ticket');
    await sales.visit(LIST);
    await sales.shot('3-list');
  },

  async '6. nobody else sees them'() {
    await stock.arrive();
    assert.ok(!(await stock.page.js(`document.body.innerHTML`)).includes('service.request'));
    for (const where of [LIST, made.first]) {
      await stock.page.js(`window.location.hash = ${JSON.stringify(`#/${where}`)}`);
      await sleep(300);
      await stock.settled();
      assert.ok(!(await stock.text('body')).includes('고리가 닫히지'), where);
    }
  },

  async '7, 8. the answer is seen once, and what the customer adds is in the conversation'() {
    await sales.visit(made.first);
    await sales.press('run_take_request');
    await reload(made.first);
    await write('부품을 보냅니다', '내일 새 고리를 보냅니다.');
    await sales.shot('4-answered');
    await carry();
    await carry();
    assert.equal(answers('부품을 보냅니다').length, 1);
    const [reply] = answers('부품을 보냅니다');
    assert.deepEqual([reply.email, reply.message], [ADDRESS, '내일 새 고리를 보냅니다.']);
    made.thread = reply.thread;
    const added = followup(reply.thread, '고맙습니다. 기다리겠습니다.');
    const unsure = followup(reply.thread, '계좌로 돈을 보내 주세요.', {customer: {name: '모름', email: ADDRESS, email_confirmed: false}});
    await carry();
    portal.tickets.get(added).state = 'new';
    await carry();
    assert.deepEqual([stateOf(added), stateOf(unsure)], ['taken', 'taken']);
    await reload(made.first);
    const all = await entries();
    assert.equal(all.filter(entry => entry.includes('기다리겠습니다')).length, 1);
    assert.ok((await sales.texts('.timeline li[data-held]')).some(entry => entry.includes('계좌로 돈을')));
    assert.equal((await letter('부품을 보냅니다'))[0].tag, '보냄');
    await sales.shot('5-conversation');
  },

  async '9. odd tickets come in, and what cannot is set aside without stopping the others'() {
    const odd = [
      ticket({title: '줄\r\n바꿈\t과 \u0007소리', message: '첫 줄\r\n둘째 줄\r셋째\u0000 줄'}),
      ticket({title: '긴 글', message: '가나다 '.repeat(60000)}),
      ticket({title: `긴 제목 ${'아'.repeat(5000)}`}),
      ticket({title: '날이 이상함', preferred_date: '되도록 빨리'}),
      ticket({title: '없는 날', preferred_date: '2027-02-30'}),
      ticket({title: null, product: null, preferred_date: null, photos: null, urgent: null, message: '제목 없이'}),
      ticket({title: '빠진 것', product: {}, message: undefined, preferred_date: '', photos: undefined, urgent: undefined}),
    ];
    const aside = [
      ticket({kind: 'warranty', title: '모르는 종류'}),
      followup('0'.repeat(32), '아무 데도 아닌 곳'),
      followup('엉뚱한 글자', '아무 데도 아닌 곳'),
    ];
    const changed = ticket({title: '고치기 전'});
    await carry();
    Object.assign(portal.tickets.get(changed), {state: 'new'}).ticket.title = '고친 뒤';
    const last = ticket({title: '맨 끝'});
    await carry();
    for (const id of [...odd, last]) assert.equal(stateOf(id), 'taken', JSON.stringify(portal.tickets.get(id).ticket).slice(0, 200));
    for (const id of [...aside, changed]) assert.equal(stateOf(id), 'aside', id);
    assert.equal((await listed('고친 뒤')).length, 0);
    assert.equal((await listed('맨 끝')).length, 1);
  },

  async '8. a ticket that the customer changes before it was ever taken is one document with the last words'() {
    const id = ticket({title: '처음에 적은 말'});
    office.server.child.kill('SIGKILL');
    await office.server.ended;
    await refused();
    portal.tickets.get(id).ticket.title = '고쳐 적은 말';
    await office.restart();
    await sales.arrive();
    await carry();
    assert.equal(stateOf(id), 'taken');
    assert.equal((await listed('고쳐 적은 말')).length, 1);
  },

  async '10. what the desk refuses is said to have failed, and why'() {
    await sales.visit(made.first);
    await write('너무 긴 글', '나'.repeat(9000));
    portal.customers.delete(ADDRESS);
    await write('없는 고객', '이제 없는 분께');
    await carry();
    portal.customers.add(ADDRESS);
    await reload(made.first);
    for (const [subject, why] of [['너무 긴 글', /8,?000/], ['없는 고객', /고객이 없/]]) {
      const [{tag, all}] = await letter(subject);
      assert.match(all, why);
      console.log(`     ${subject}: ${tag}`);
      assert.equal(answers(subject).length, 0);
    }
    await sales.shot('6-refused');
  },

  async '11. killed at any moment, with answers that get lost, everything comes once'() {
    // A document shows the last 50 entries of its conversation, so two of them share what is to come.
    const talks = [];
    for (const title of ['첫째 이야기', '둘째 이야기']) {
      ticket({title});
      await carry();
      const where = await openTicket(title);
      await sales.press('run_take_request');
      await reload(where);
      await write(`${title}의 답`, '이어 쓰십시오.');
      await carry();
      talks.push({where, thread: answers(`${title}의 답`)[0].thread});
    }
    let [killed, midway, cut, works] = [0, 0, 0, 0];
    portal.trouble = (when, {method, path}) => {
      const isWork = method === 'PUT' || path.endsWith('/state');
      if (isWork && when === 'after' && ++works % 4 === 0) {
        cut++;
        return 'cut';
      }
      return portal.calls.length % 29 === 0 && when === 'before' ? {status: 503, body: {error: {code: 'down'}}} : undefined;
    };
    const tickets = [];
    let rounds = 0;
    while (killed < KILLS) {
      const round = ++rounds;
      assert.ok(round <= KILLS * 2, `only ${killed} times`);
      const {where, thread} = talks[round >> 1 & 1];
      tickets.push(ticket({title: `판 ${round}번째`}), followup(thread, `이어 쓴 ${round}번째`));
      await sales.visit(where);
      await write(`답 ${round}번째`, `답의 글 ${round}`);
      const run = connector();
      // One run takes about 150 ms, the first half of it for Node to start.
      const worked = works;
      await sleep(70 + round * 37 % 70);
      if (round % 2) {
        killed += run.child.kill('SIGKILL') ? 1 : 0;
      } else {
        await office.restart();
        killed++;
        await sales.arrive();
      }
      await run.ended;
      if (works > worked) midway++;
      // What the desk cuts off may end this one too.
      await connector().ended;
    }
    portal.trouble = () => undefined;
    await carry();
    // Of an answer whose fate could not be asked for at once, the connector says that it is to be tried again. That is
    // safe, since the desk knows its key, and it comes after a minute.
    await sleep(61_000);
    for (let time = 0; time < 2; time++) await carry();
    for (const id of tickets) assert.equal(stateOf(id), 'taken', id);
    const rows = await everything();
    for (let round = 1; round <= rounds; round++) assert.equal(having(rows, `판 ${round}번째`).length, 1, `ticket ${round}`);
    const states = {};
    for (const [which, {where}] of talks.entries()) {
      await reload(where);
      const all = await entries();
      for (let round = 1; round <= rounds; round++) {
        if ((round >> 1 & 1) !== which) continue;
        assert.equal(all.filter(entry => entry.includes(`이어 쓴 ${round}번째`)).length, 1, `followup ${round}`);
        const times = answers(`답 ${round}번째`).length;
        const [{tag}] = await letter(`답 ${round}번째`);
        states[tag] = (states[tag] ?? 0) + 1;
        assert.notEqual(tag, '갔는지 모름', `answer ${round}`);
        assert.ok(times <= 1, `answer ${round} is there ${times} times`);
        // The other way round too: the desk can be asked, so nobody has to guess about what it has.
        assert.equal(tag === '보냄', times === 1, `answer ${round} is said to be "${tag}" and is there ${times} times`);
      }
    }
    console.log(`     killed ${killed} times, in ${midway} of ${rounds} rounds something at the desk had changed by then, ${cut} answers of the desk were lost: ${JSON.stringify(states)}`);
    await sales.shot('7-after');
  },

  async '12. an old backup sends nothing again, and what was lost comes back'() {
    const stop = async () => {
      office.server.child.kill('SIGKILL');
      await office.server.ended;
    };
    await sales.visit(made.first);
    await write('되돌리기 전에 쓴 답', '백업에는 기다리는 것으로 있음');
    await stop();
    cpSync(data, join(work, 'backup'), {recursive: true});
    await office.restart();
    await sales.arrive();
    const lost = ticket({title: '백업 뒤의 접수'});
    await sales.visit(made.first);
    await write('백업 뒤에 쓴 답', '백업에는 없음');
    await carry();
    assert.equal(stateOf(lost), 'taken');
    const before = portal.replies.size;
    assert.equal(answers('되돌리기 전에 쓴 답').length, 1);
    await stop();
    rmSync(data, {recursive: true});
    cpSync(join(work, 'backup'), data, {recursive: true});
    await office.restart();
    await sales.arrive();
    await sales.visit(made.first);
    await write('되돌린 뒤 새로 쓴 답', '같은 번호를 받을 수 있음');
    await refused();
    await refused();
    assert.equal(portal.replies.size, before);
    await carry('compare');
    await root.arrive();
    await root.visit(made.connection);
    await root.shot('8-stopped');
    await root.page.js(`[...document.querySelectorAll('#main button')].find(it => readable(it) === '다시 열기').setAttribute('data-taken', '')`);
    await root.click('[data-taken]');
    await root.shows('dialog[open]');
    await root.run();
    await carry('replay');
    await carry();
    assert.equal((await listed('백업 뒤의 접수')).length, 1);
    assert.equal((await listed('고리가 닫히지')).length, 1);
    for (const subject of ['되돌리기 전에 쓴 답', '백업 뒤에 쓴 답']) assert.equal(answers(subject).length, 1, subject);
    await reload(made.first);
    assert.equal((await letter('되돌리기 전에 쓴 답'))[0].tag, '보냄');
    // It waited when the connection stopped, so a person decides.
    console.log(`     written after the backup was put back: ${(await letter('되돌린 뒤 새로 쓴 답'))[0].tag}`);
    await write('다시 연 뒤에 쓴 답', '이것은 나감');
    await carry();
    assert.equal(answers('다시 연 뒤에 쓴 답').length, 1);
  },

  async '13. secrets stay secret, two at once are one, and a wrong token stops it'() {
    const secrets = [made.token, KEY, made.thread, ADDRESS, '고리가 닫히지', '내일 새 고리'];
    const files = readdirSync(state).map(name => readFileSync(join(state, name), 'utf8')).join('\n');
    for (const secret of secrets) {
      assert.ok(!files.includes(secret), `its record has ${secret}`);
      assert.ok(!said.includes(secret), `it said ${secret}`);
      assert.ok(!office.server.log.includes(secret), `the log has ${secret}`);
    }
    for (const name of readdirSync(state)) assert.equal(statSync(join(state, name)).mode & 0o077, 0, name);
    for (const name of ['token', 'key']) {
      chmodSync(join(place, name), 0o644);
      await refused();
      chmodSync(join(place, name), 0o600);
    }
    const plain = join(place, 'plain.json');
    for (const url of ['http://desk.example', 'http://10.0.0.7:80', 'http://127.0.0.1.desk.example']) {
      writeFileSync(plain, JSON.stringify({...JSON.parse(readFileSync(config, 'utf8')), portalUrl: url}));
      const calls = portal.calls.length;
      const {code} = await connector([], plain).ended;
      assert.notEqual(code, 0, url);
      assert.equal(portal.calls.length, calls);
    }
    portal.trouble = async when => { if (when === 'before') await sleep(400); };
    const two = await Promise.all([connector().ended, connector().ended]);
    portal.trouble = () => undefined;
    assert.deepEqual(two.map(it => it.code === 0).sort(), [false, true]);
    const good = readFileSync(join(place, 'token'), 'utf8');
    writeFileSync(join(place, 'token'), good.replace(/.$/, last => last === '0' ? '1' : '0'), {mode: 0o600});
    await refused();
    writeFileSync(join(place, 'token'), good, {mode: 0o600});
    await carry();
  },

  async '4, 5. the work is closed'() {
    await sales.visit(made.first);
    await sales.press('edit');
    await sales.fill({work_done: '새 고리를 보냈습니다.'});
    await sales.save();
    await sales.saved('service.request');
    await sales.press('run_finish_request');
    await reload(made.first);
    assert.match(await sales.text('#main'), /끝냄/);
    assert.ok(!(await sales.count(sales.at('edit'))));
    await sales.shot('9-closed');
    ticket({title: '급한 접수입니다', urgent: true, preferred_date: '2020-01-01'});
    await carry();
    for (const facet of ['incoming', 'urgent', 'overdue']) assert.equal((await listed('급한 접수입니다', facet)).length, 1, facet);
    assert.equal((await listed('급한 접수입니다', 'mine')).length, 0);
  },

  async '14. the next version goes on with the same data, the same file and the same connector'() {
    if (!hasNext) {
      console.log('     not asked for');
      return;
    }
    const waiting = ticket({title: '앞 버전의 끝에 온 접수', message: '새 버전이 받습니다.'});
    const second = await openTicket('판 1번째');
    await sales.press('run_take_request');
    await reload(second);
    await write('앞 버전에서 쓴 답', '새 버전이 내보냅니다.');
    const [before, replies] = [(await everything()).length, portal.replies.size];
    next();
    await office.restart('SIGTERM');
    await sales.arrive();
    await root.arrive();
    assert.equal((await everything()).length, before);
    await sales.visit(made.first);
    assert.match(await sales.text('#main'), /끝냄/);
    await carry();
    assert.equal(stateOf(waiting), 'taken');
    assert.equal(answers('앞 버전에서 쓴 답').length, 1);
    assert.equal(portal.replies.size, replies + 1);
    const late = followup(answers('앞 버전에서 쓴 답')[0].thread, '새 버전에 이어 쓴 말');
    const old = followup(made.thread, '앞 버전의 편지에 이어 쓴 말');
    await carry();
    assert.deepEqual([stateOf(late), stateOf(old)], ['taken', 'taken']);
    await reload(second);
    assert.ok((await entries()).some(entry => entry.includes('새 버전에 이어 쓴 말')));
    assert.equal((await letter('앞 버전에서 쓴 답'))[0].tag, '보냄');
    await reload(made.first);
    assert.ok((await entries()).some(entry => entry.includes('앞 버전의 편지에 이어 쓴 말')));
    await sales.shot('10-next');
  },

  async 'every answer keeps to the protocol'() {
    console.log(`     ${office.checkMessages()} visits checked`);
  },
});

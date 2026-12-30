// A connector that only pretends, against a program that is killed again and again and whose old backups are put back:
// nothing goes or comes twice, and nothing is there only in half. With MADANG_TEST_POSTGRES the records are in PostgreSQL.
// Usage: node crates/madang/tests/letters.mjs [PROGRAM [ASSETS]], PROGRAM is the example `letters`.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {cpSync, mkdirSync, readFileSync, rmSync} from 'node:fs';
import {join, resolve} from 'node:path';

// Before the import, which reads it.
process.argv[2] ??= resolve('target/release/examples/letters');
const {run, start, work} = await import('./running.mjs');
const PASSWORD = 'long enough';
const MANY = 60;
const INQUIRY = resolve('crates/mprogram/tests/files/inquiry.mod');
const sleep = millis => new Promise(done => setTimeout(done, millis));
const isFalse = error => error.code === 'ERR_ASSERTION';

const {MADANG_TEST_POSTGRES: server, MADANG_TEST_POSTGRES_PASSWORD_FILE: secret, MADANG_TEST_CONTAINER: container} = process.env;
const sql = text => execFileSync('docker', ['exec', container, 'psql', '-h', '127.0.0.1', '-U', 'madang', '-d', 'madang', '-Atc', text]);

/** The first part of an answer that `is` likes. */
function find(it, is) {
  if (is(it)) return it;
  for (const inner of Object.values(it ?? {})) {
    const found = typeof inner === 'object' && find(inner, is);
    if (found) return found;
  }
}

/** An installation: its folder, its database if there is one, and the program while it runs. */
class House {
  static count = 0;

  constructor(name) {
    this.data = join(work, name);
    this.env = {MADANG_ADMIN_PASSWORD: PASSWORD, LETTERS_TOKEN: join(work, `${name}-token`)};
    this.more = [];
    mkdirSync(this.data, {recursive: true});
    if (server) this.useBase(this.newBase());
  }

  newBase(from) {
    const name = `madang_letters_${++House.count}`;
    if (from) {
      // What a killed program has left open would be in the way.
      const own = `datname = '${from}' and pid <> pg_backend_pid()`;
      sql(`select pg_terminate_backend(pid, 5000) from pg_stat_activity where ${own}`);
    }
    sql(`create database ${name} ${from ? `template ${from}` : ''}`);
    return name;
  }

  useBase(name) {
    this.base = name;
    this.database = ['--database', `postgres://madang@${server}/${name}`, '--database-password-file', secret];
  }

  args() {
    return ['--data', this.data, ...(this.database ?? [])];
  }

  async start() {
    this.it = start([...this.args(), '--demo', '--api-port', '0', ...this.more], this.env);
    this.address = await this.it.ready;
    this.api = this.it.log.match(/connections at (http:\S+)\//)[1];
    this.cookies = {};
  }

  async end(signal = 'SIGTERM') {
    this.it.child.kill(signal);
    await this.it.ended;
  }

  /** While it doesn't run. */
  backUp() {
    const folder = `${this.data}-backup-${++House.count}`;
    cpSync(this.data, folder, {recursive: true});
    return {folder, base: this.base && this.newBase(this.base)};
  }

  putBack({folder, base}) {
    rmSync(this.data, {recursive: true});
    cpSync(folder, this.data, {recursive: true});
    if (base) this.useBase(this.newBase(base));
  }

  /** Presses something as the administrator, in the office or in the administration. */
  async act(name, context, {at = this.address, dialog} = {}) {
    if (!this.cookies[at]) await this.send(at, 'auth.login', {login: 'admin', password: PASSWORD});
    return this.send(at, name, context, dialog);
  }

  async send(at, name, context, dialog) {
    const response = await fetch(`${at}/a2ui`, {
      method: 'POST',
      headers: {'Content-Type': 'application/json', 'X-Madang': '1', Cookie: this.cookies[at] ?? ''},
      body: JSON.stringify({
        messages: [{action: {name, context}}],
        metadata: {rid: `r${++House.count}`, a2uiRendererDataModel: {surfaces: {dialog}}},
      }),
    });
    const cookie = response.headers.get('set-cookie');
    if (cookie) this.cookies[at] = cookie.split(';')[0];
    return response.text();
  }

  async write() {
    const text = await this.act('record.action', {here: 'form/letters.case/1', action: 'send_many'});
    assert.ok(!text.includes('"bad"'), text.slice(0, 300));
  }
}

/** What it has done is in here, and stays when Madang goes back. One at a time takes, any number bring. */
class Connector {
  last = {out: null, in: null};
  world = new Map(); // what has really gone, by its number and mark
  came = new Map(); // key -> id
  unheard = []; // what the program hasn't confirmed
  isOver = false;
  key = 0;

  constructor(house) {
    this.house = house;
    this.token = readFileSync(house.env.LETTERS_TOKEN, 'utf8');
  }

  async call(path, body) {
    const response = await fetch(`${this.house.api}/api/${path}`, {
      method: 'POST',
      headers: {'Content-Type': 'application/json', 'X-Madang': '1', Authorization: `Bearer ${this.token}`},
      body: JSON.stringify({last: this.last, ...body}),
    });
    return {status: response.status, ...await response.json()};
  }

  async report() {
    while (this.unheard.length) {
      const {no, mark, attempt} = this.unheard[0];
      const answer = await this.call('out/done', {no, mark, attempt, end: 'sent'});
      if (answer.stopped) return answer;
      assert.equal(answer.status, 200, JSON.stringify(answer));
      this.unheard.shift();
    }
  }

  /** Takes and sends once. */
  async carry() {
    const stopped = await this.report();
    if (stopped) return stopped;
    const answer = await this.call('out/take', {});
    if (answer.stopped) return answer;
    assert.equal(answer.status, 200, JSON.stringify(answer));
    // Written down before anything goes.
    const last = answer.messages.at(-1);
    if (last) this.last.out = {no: last.no, mark: last.mark, attempt: last.attempt};
    for (const message of answer.messages) {
      const name = `${message.no} ${message.mark}`;
      this.world.set(name, (this.world.get(name) ?? 0) + 1);
      this.unheard.push(message);
    }
    return answer;
  }

  async carryAll() {
    for (;;) {
      const answer = await this.carry();
      if (answer.stopped || !answer.messages.length) return answer;
    }
  }

  async bring(key, task = 'letters.new', more = {}) {
    const answer = await this.call(`in/${task}`, {key, parts: {sender: 'kim@example.com', subject: key, ...more}});
    if (answer.status === 200) {
      this.last.in = {task, key};
      this.came.set(key, answer.id);
    }
    return answer;
  }

  /** This tells of everything that has gone, so nothing is left to report. */
  async compare() {
    const sent = [...this.world.keys()].map(name => ({no: Number(name.split(' ')[0]), mark: name.split(' ')[1]}));
    const answer = await this.call('out/compare', {sent: sent.slice(-1000)});
    if (answer.status === 200) this.unheard = [];
    return answer;
  }

  check() {
    assert.ok([...this.world.values()].every(times => times === 1), 'something went twice');
  }

  /** Does this until it is over. The program may be dead at any time. */
  async loop(step) {
    while (!this.isOver) {
      try {
        await step();
      } catch (error) {
        if (isFalse(error)) throw error;
        await sleep(20);
      }
    }
  }
}

await run({
  async 'what is killed at any moment sends and takes everything at most once'() {
    const house = new House('letters');
    await house.start();
    const connector = new Connector(house);
    let [pressed, deaths] = [0, 0];
    const incoming = () => connector.loop(async () => {
      const mine = `m${++connector.key}`;
      for (;;) {
        try {
          const {status, error} = await connector.bring(mine);
          assert.equal(status, 200, error);
          return;
        } catch (error) {
          if (isFalse(error)) throw error;
          await sleep(20);
        }
      }
    });
    const workers = [
      connector.loop(async () => {
        const answer = await connector.carry();
        assert.ok(!answer.stopped, answer.error);
        if (!answer.messages.length) await sleep(5);
      }),
      incoming(), incoming(), incoming(),
      connector.loop(async () => { await house.write(); pressed++; await sleep(60); }),
    ];
    const failed = Promise.race(workers);
    // On a busy machine a life may be too short for a button, so there are more of them until some have been pressed.
    while (deaths < 25 || (pressed < 3 && deaths < 200)) {
      await Promise.race([sleep(100 + Math.random() * 250), failed]);
      await house.end('SIGKILL');
      deaths++;
      await house.start();
    }
    await sleep(300);
    connector.isOver = true;
    await Promise.all(workers);
    await connector.report();

    const {came, world} = connector;
    assert.ok(came.size > 50 && world.size > 50, `${came.size} in, ${world.size} out, pressed ${pressed} times, killed ${deaths} times`);
    connector.check();
    // Asked again, each key still names its own document, and there are no others.
    for (const [mine, id] of [...came]) assert.equal((await connector.bring(mine)).id, id);
    assert.equal(new Set(came.values()).size, came.size);
    assert.equal(Math.max(...came.values()), came.size + 1, 'a document that nobody has heard of');
    await house.end();
    for (const word of [connector.token, 'example.com', '안녕하십니까']) assert.ok(!house.it.log.includes(word), word);
    console.log(`     killed ${deaths} times, ${came.size} came in, ${world.size} went out, buttons pressed ${pressed} times (${MANY} letters each)`);
  },

  async 'an old backup that is put back sends nothing again'() {
    const house = new House('back');
    await house.start();
    const connector = new Connector(house);
    let [doubtful, missed] = [0, 0];
    // How many calls of ten letters go before the backup and after it. The first letters wait at the time of the backup.
    for (const [before, after, isWriting] of [[0, 1, false], [2, 1, true], [1, 6, false], [6, 3, true]]) {
      await house.write();
      for (let n = 0; n < before; n++) await connector.carry();
      await connector.bring(`before-${before}-${after}`);
      await house.end('SIGKILL');
      const backup = house.backUp();
      await house.start();
      if (isWriting) await house.write();
      for (let n = 0; n < after; n++) assert.ok(!(await connector.carry()).stopped);
      const key = `after-${before}-${after}`;
      await connector.bring(key);
      const gone = connector.world.size;
      await house.end('SIGKILL');
      house.putBack(backup);
      await house.start();
      // The people have begun to work again before anybody notices.
      await house.write();
      const stopped = await connector.carryAll();
      assert.ok(stopped.stopped && stopped.status === 409, JSON.stringify(stopped));
      assert.equal((await connector.bring('meanwhile')).status, 409);
      assert.equal(connector.world.size, gone);
      const {status, missing} = await connector.compare();
      assert.equal(status, 200);
      missed += missing;
      const text = await house.act('record.action', {here: 'form/ir.connection/1', action: 'reopen'}, {at: house.it.admin});
      assert.ok(text.includes('다시 열었습니다'), text.slice(0, 500));
      const more = await connector.carryAll();
      assert.ok(!more.stopped, more.error);
      assert.equal(connector.world.size, gone, 'something that may have gone went by itself');
      doubtful += MANY;
      assert.equal((await connector.bring(key)).status, 200);
      // A person who knows that the last one has not gone sends it again from the document.
      const here = 'form/letters.case/1';
      const page = JSON.parse(await house.act('nav.open', {location: here}));
      const open = find(page, it => it?.undecided === true);
      const settled = await house.act('message.settle', {here, id: open.id, how: 'again'});
      assert.ok(settled.includes('보낼 차례를 기다림'), settled.slice(0, 500));
      await connector.carryAll();
      assert.equal(connector.world.size, gone + 1);
      // It goes on as before.
      await house.write();
      await connector.carryAll();
      assert.equal(connector.world.size, gone + 1 + MANY);
      connector.check();
    }
    console.log(`     4 backups, ${connector.world.size} went out once, ${missed} of them after a backup, ${doubtful} and more wait for a person`);
    await house.end();

    // Whoever doesn't trust the connector ends all tokens before the first start.
    const backup = house.backUp();
    house.putBack(backup);
    const it = start([...house.args(), '--after-restore'], house.env);
    let said = '';
    it.child.stdout.on('data', bytes => { said += bytes; });
    assert.equal(await it.ended, 0, it.log);
    assert.match(said, /토큰 1개를 없앴습니다/);
    await house.start();
    for (const path of ['out/take', 'out/done', 'out/compare', 'in/letters.new']) assert.equal((await connector.call(path, {})).status, 401, path);
    await house.end();
  },

  async 'a module that comes as a file receives and sends'() {
    const house = new House('file');
    mkdirSync(join(house.data, 'modules'));
    cpSync(INQUIRY, join(house.data, 'modules/inquiry.mod'));
    const sum = createHash('sha256').update(readFileSync(INQUIRY)).digest('hex');
    house.more = ['--approve-module', `inquiry:${sum}`];
    await house.start();
    const connector = new Connector(house);
    const mail = {body: '열 상자\n부탁합니다', is_urgent: true};
    const {id, model, status, error} = await connector.bring('m1', 'inquiry.mail', mail);
    assert.deepEqual([status, model], [200, 'inquiry.request'], error);
    assert.equal((await connector.bring('m1', 'inquiry.mail', mail)).id, id);
    assert.equal((await connector.bring('m1', 'inquiry.mail', {...mail, body: '다른 말'})).status, 409);
    assert.equal((await connector.bring('m2', 'inquiry.mail', {phone: '1'})).status, 422);

    const here = `form/inquiry.request/${id}`;
    const opened = await house.act('record.action', {here, action: 'send_to_partner_id'});
    assert.ok(opened.includes('kim@example.com'), opened.slice(0, 500));
    const submit = find(JSON.parse(opened), it => it?.event?.name === 'dialog.submit').event.context;
    const {answers: shown} = find(JSON.parse(opened), it => it?.answers);
    const answers = {subject: '답장', body: '있습니다.'};
    const done = await house.act('dialog.submit', submit, {dialog: {answers: {...shown, ...answers}}});
    assert.ok(done.includes('보낼 것에 넣었습니다'), done.slice(0, 800));
    const {messages} = await connector.carry();
    assert.deepEqual(messages.map(({model, id, to, subject, body}) => ({model, id, to, subject, body})),
      [{model: 'inquiry.request', id, to: 'kim@example.com', ...answers}]);
    await connector.report();
    await house.end();
  },

  async 'the port stays closed unless it is asked for'() {
    const it = start(['--data', join(work, 'closed')], {MADANG_ADMIN_PASSWORD: PASSWORD});
    await it.ready;
    assert.ok(!it.log.includes('connections at'), it.log);
    it.child.kill('SIGTERM');
    await it.ended;
    const same = start(['--data', join(work, 'same'), '--port', '7003', '--api-port', '7003']);
    assert.equal(await same.ended, 1);
    assert.ok(same.log.includes('--api-port'));
  },
});

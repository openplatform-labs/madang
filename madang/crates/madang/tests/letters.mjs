// A connector that only pretends, against a program that is killed again and again: nothing goes or comes twice, and nothing
// is there only in half.
// Usage: node crates/madang/tests/letters.mjs [PROGRAM [ASSETS]], PROGRAM is the example `letters`.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';

// Before the import, which reads it.
process.argv[2] ??= resolve('target/release/examples/letters');
const {run, start, work} = await import('./running.mjs');
const PASSWORD = 'long enough';
const MANY = 60;
const sleep = millis => new Promise(done => setTimeout(done, millis));

const args = data => ['--data', data, '--demo', '--api-port', '0'];
const env = {MADANG_ADMIN_PASSWORD: PASSWORD, LETTERS_TOKEN: join(work, 'token')};
const api = it => it.log.match(/connections at (http:\S+)\//)[1];

async function call(it, path, body) {
  const response = await fetch(`${api(it)}/api/${path}`, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-Madang': '1', Authorization: `Bearer ${readFileSync(env.LETTERS_TOKEN, 'utf8')}`},
    body: JSON.stringify(body),
  });
  return {status: response.status, ...await response.json()};
}

let count = 0;
async function act(address, name, context, cookie = '') {
  const response = await fetch(`${address}/a2ui`, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-Madang': '1', Cookie: cookie},
    body: JSON.stringify({messages: [{action: {name, context}}], metadata: {rid: `r${++count}`}}),
  });
  return {cookie: response.headers.get('set-cookie')?.split(';')[0], text: await response.text()};
}

await run({
  async 'what is killed at any moment sends and takes everything at most once'() {
    const data = join(work, 'letters');
    let it = start(args(data), env);
    let address = await it.ready;
    let {cookie} = await act(address, 'auth.login', {login: 'admin', password: PASSWORD});
    const wrote = [];
    const came = new Map(); // key -> id
    const world = new Map(); // what has really gone, by its number
    let isOver = false;
    let deaths = 0;

    const outgoing = async () => {
      const unheard = []; // what the program hasn't confirmed
      while (!isOver || unheard.length) {
        try {
          while (unheard.length) {
            const {no, mark, attempt} = unheard[0];
            assert.equal((await call(it, 'out/done', {no, mark, attempt, end: 'sent'})).status, 200);
            unheard.shift();
          }
          if (isOver) break;
          const {messages} = await call(it, 'out/take', {});
          for (const message of messages) {
            world.set(message.no, (world.get(message.no) ?? 0) + 1);
            unheard.push(message);
          }
          if (!messages.length) await sleep(5);
        } catch (error) {
          if (error.code === 'ERR_ASSERTION') throw error;
          await sleep(20); // it is dead
        }
      }
    };
    let key = 0;
    const incoming = async () => {
      while (!isOver) {
        const mine = `m${++key}`;
        for (;;) {
          try {
            const answer = await call(it, 'in/letters.new', {key: mine, parts: {sender: 'kim@example.com', subject: mine}});
            assert.equal(answer.status, 200);
            came.set(mine, answer.id);
            break;
          } catch (error) {
            if (error.code === 'ERR_ASSERTION') throw error;
            await sleep(20);
          }
        }
      }
    };
    const writing = async () => {
      while (!isOver) {
        try {
          const {text} = await act(address, 'record.action', {here: 'form/letters.case/1', action: 'send_many'}, cookie);
          if (text.includes('다시 로그인')) {
            ({cookie} = await act(address, 'auth.login', {login: 'admin', password: PASSWORD}));
            continue;
          }
          assert.ok(!text.includes('"bad"'), text.slice(0, 300));
          wrote.push(true);
          await sleep(60);
        } catch (error) {
          if (error.code === 'ERR_ASSERTION') throw error;
          await sleep(20);
        }
      }
    };
    const workers = [outgoing(), outgoing(), incoming(), incoming(), incoming(), writing()];
    const failed = Promise.race(workers);
    while (deaths < 25) {
      await Promise.race([sleep(100 + Math.random() * 250), failed]);
      it.child.kill('SIGKILL');
      assert.equal(await it.ended, 'SIGKILL');
      deaths++;
      it = start(args(data), env);
      address = await it.ready;
    }
    await sleep(300);
    isOver = true;
    await Promise.all(workers);

    assert.ok(came.size > 50 && world.size > 50, `${came.size} in, ${world.size} out`);
    assert.ok([...world.values()].every(times => times === 1), 'something went twice');
    // Asked again, each key still names its own document, and there are no others.
    for (const [mine, id] of came) {
      const again = await call(it, 'in/letters.new', {key: mine, parts: {sender: 'kim@example.com', subject: mine}});
      assert.equal(again.id, id);
    }
    assert.equal(new Set(came.values()).size, came.size);
    assert.equal(Math.max(...came.values()), came.size + 1, 'a document that nobody has heard of');
    it.child.kill('SIGTERM');
    await it.ended;
    const secret = readFileSync(env.LETTERS_TOKEN, 'utf8');
    for (const word of [secret, 'example.com', '안녕하십니까']) assert.ok(!it.log.includes(word), word);
    console.log(`     killed ${deaths} times, ${came.size} came in, ${world.size} went out, buttons pressed ${wrote.length} times (${MANY} letters each)`);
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

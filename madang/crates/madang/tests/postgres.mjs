// The running program with its records in PostgreSQL. `tools/postgres-tests.sh running` starts the server for it.
// Usage: node crates/madang/tests/postgres.mjs [PROGRAM [ASSETS]]
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {cpSync, readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {run, start, work} from './running.mjs';

const {MADANG_TEST_POSTGRES: server, MADANG_TEST_POSTGRES_PASSWORD_FILE: secret, MADANG_TEST_CONTAINER: container} = process.env;
const password = 'long enough';
const docker = (...args) => execFileSync('docker', args, {encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']});
const sql = (base, text) => docker('exec', container, 'psql', '-h', '127.0.0.1', '-U', 'madang', '-d', base, '-Atc', text).trim();
const sleep = millis => new Promise(done => setTimeout(done, millis));

let count = 0;
function base() {
  const name = `madang_running_${++count}`;
  sql('madang', `create database ${name}`);
  return {name, args: ['--database', `postgres://madang@${server}/${name}`, '--database-password-file', secret]};
}

async function post(address, name) {
  const context = {login: 'admin', password};
  const response = await fetch(`${address}/a2ui`, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-Madang': '1'},
    body: JSON.stringify({messages: [{action: {name: 'auth.login', context}}], metadata: {rid: name}}),
  });
  return response.headers.get('set-cookie') !== null;
}

async function health(address) {
  return (await fetch(`${address}/health`)).status;
}

async function until(what, check, seconds = 30) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(100)) if (await check()) return;
  assert.fail(`${what}: not after ${seconds} seconds`);
}

/** Runs it to its end. */
async function once(args, env) {
  const it = start(args, env);
  let said = '';
  it.child.stdout.on('data', bytes => { said += bytes; });
  return {code: await it.ended, said, log: it.log};
}

async function stop(it) {
  it.child.kill('SIGTERM');
  await it.ended;
}

/** The books of the demo company, in files. */
let demo;
async function filled(name) {
  if (!demo) {
    demo = join(work, 'demo');
    const it = start(['--data', demo, '--demo'], {MADANG_ADMIN_PASSWORD: password});
    await it.ready;
    await stop(it);
  }
  const data = join(work, name);
  cpSync(demo, data, {recursive: true});
  return data;
}

await run({
  async 'the demo books go to PostgreSQL and come back the same'() {
    const [data, {name, args}] = [await filled('there'), base()];
    const move = way => once([way, '--data', data, ...args]);
    const there = await move('--move-to-postgres');
    assert.equal(there.code, 0, there.log);
    const moved = Number(there.said.match(/레코드 (\d+)개/)[1]);
    assert.ok(moved > 500, there.said);
    assert.equal((await move('--move-to-postgres')).code, 1);
    assert.equal((await move('--move-to-files')).code, 0);
    const first = readFileSync(join(data, 'snapshot'));
    const [second, third] = [base(), base()];
    args.splice(1, 1, second.args[1]);
    assert.equal((await move('--move-to-postgres')).code, 0);
    const forgotten = await once(['--data', data]);
    assert.ok(forgotten.code === 1 && forgotten.log.includes('--database'), forgotten.log);
    assert.equal((await move('--move-to-files')).code, 0);
    assert.ok(first.equals(readFileSync(join(data, 'snapshot'))));
    assert.equal((await once(['--check-data', '--data', data])).code, 0);
    assert.equal((await once(['--move-to-postgres', '--data', data, ...third.args])).code, 0);
    const check = await once(['--check-data', '--data', data, ...third.args]);
    assert.ok(check.code === 0 && check.said.includes('맞습니다'), check.log);
    // What was left behind is still complete.
    assert.ok(Number(sql(name, 'select count(*) from madang."res.users"')) > 0);
  },

  async 'the password is nowhere to be seen'() {
    const [data, {args}] = [join(work, 'quiet'), base()];
    const words = readFileSync(secret, 'utf8').trim();
    const it = start(['--data', data, ...args], {MADANG_ADMIN_PASSWORD: password});
    assert.ok(await post(await it.ready, 'one'));
    assert.ok(!it.log.includes(words));
    for (const name of readdirSync(data, {withFileTypes: true}).filter(it => it.isFile()))
      assert.ok(!readFileSync(join(data, name.name)).includes(words), name.name);
    await stop(it);
    const wrong = await once(['--data', data, ...args.slice(0, 2)], {MADANG_DATABASE_PASSWORD: 'not-the-one'});
    assert.ok(wrong.code === 1 && !wrong.log.includes('not-the-one'), wrong.log);
    assert.equal((await once(['--data', data, ...args.slice(0, 2)])).code, 1);
    const open = join(work, 'open-password');
    writeFileSync(open, words, {mode: 0o644});
    const loose = await once(['--data', data, ...args.slice(0, 2), '--database-password-file', open]);
    assert.ok(loose.code === 1 && loose.log.includes('chmod 600'), loose.log);
  },

  async 'a backup from the middle of the work opens on another server'() {
    const [data, {name, args}] = [await filled('backup'), base()];
    assert.equal((await once(['--move-to-postgres', '--data', data, ...args])).code, 0);
    const it = start(['--data', data, ...args]);
    const address = await it.ready;
    let [works, done] = [true, 0];
    const working = (async () => { while (works) if (await post(address, `w${done}`)) done++; })();
    await until('some work', () => done > 2);
    const file = '/tmp/madang.dump';
    docker('exec', container, 'pg_dump', '-h', '127.0.0.1', '-U', 'madang', '-Fc', '-f', file, name);
    const copy = join(work, 'copy');
    cpSync(data, copy, {recursive: true});
    works = false;
    await working;
    await stop(it);
    const other = base();
    docker('exec', container, 'pg_restore', '-h', '127.0.0.1', '-U', 'madang', '--exit-on-error', '-d', other.name, file);
    const check = await once(['--check-data', '--data', copy, ...other.args]);
    assert.equal(check.code, 0, check.log);
    const again = start(['--data', copy, ...other.args]);
    assert.ok(await post(await again.ready, 'after'));
    await stop(again);
  },

  async 'whoever has lost the records ends, and says so'() {
    const [data, {name, args}] = [join(work, 'taken'), base()];
    const it = start(['--data', data, ...args], {MADANG_ADMIN_PASSWORD: password});
    await it.ready;
    // As another program does it. Nobody asks this one for anything.
    sql(name, 'update madang_meta.state set owner = owner + 1000000');
    assert.equal(await it.ended, 1);
    assert.ok(it.log.includes('PostgreSQL'), it.log);
  },

  async 'health tells that the server is away, and all goes on when it is back'() {
    const [data, {args}] = [join(work, 'away'), base()];
    const it = start(['--data', data, ...args], {MADANG_ADMIN_PASSWORD: password});
    const address = await it.ready;
    assert.equal(await health(address), 200);
    docker('stop', '-t', '5', container);
    await until('503', async () => await health(address) === 503);
    assert.ok(!(await post(address, 'away')));
    docker('start', container);
    await until('200', async () => await health(address) === 200);
    assert.ok(await post(address, 'back'));
    await stop(it);
  },
});

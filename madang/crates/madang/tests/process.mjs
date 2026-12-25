// What only a running program shows: the first start, being killed, and starting again.
// Usage: node crates/madang/tests/process.mjs [PROGRAM [ASSETS]]
import assert from 'node:assert/strict';
import {existsSync, readFileSync, readdirSync, rmSync, statSync} from 'node:fs';
import {join} from 'node:path';
import {run, start, work} from './running.mjs';

let count = 0;
async function post(address, messages, cookie = '') {
  const response = await fetch(`${address}/a2ui`, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-Madang': '1', Cookie: cookie},
    body: JSON.stringify({messages, metadata: {rid: `p${++count}`}}),
  });
  return {status: response.status, cookie: response.headers.get('set-cookie')?.split(';')[0], text: await response.text()};
}

const login = (address, password) => post(address, [{action: {name: 'auth.login', context: {login: 'admin', password}}}]);

await run({
  async 'a first start makes up a password that only the owner can read'() {
    const data = join(work, 'random');
    const first = start(['--data', data]);
    const address = await first.ready;
    const file = join(data, 'admin-password');
    const password = readFileSync(file, 'utf8').trim();
    assert.equal(statSync(file).mode & 0o777, 0o600);
    assert.ok(first.log.includes(file) && !first.log.includes(password), first.log);
    assert.ok((await login(address, password)).cookie);
    assert.ok(!(await login(address, 'admin')).cookie);
    assert.equal((await fetch(`${address}/health`)).status, 200);
    const page = await fetch(`${address}/`);
    assert.ok(page.headers.get('content-type').startsWith('text/html'));

    // Killed without a warning, it keeps everything that it has answered.
    first.child.kill('SIGKILL');
    assert.equal(await first.ended, 'SIGKILL');
    rmSync(file);
    const second = start(['--data', data]);
    assert.ok((await login(await second.ready, password)).cookie);
    assert.ok(!existsSync(file) && !second.log.includes('first start'));

    second.child.kill('SIGTERM');
    assert.equal(await second.ended, 'SIGTERM');
    const third = start(['--data', data]);
    assert.ok((await login(await third.ready, password)).cookie);
    third.child.kill('SIGTERM');
    await third.ended;
  },

  async 'a chosen password is neither in the log nor in a file'() {
    const data = join(work, 'chosen');
    const password = 'a-chosen-password-7';
    const it = start(['--data', data], {MADANG_ADMIN_PASSWORD: password});
    assert.ok((await login(await it.ready, password)).cookie);
    assert.ok(!it.log.includes(password));
    for (const name of readdirSync(data)) assert.ok(!readFileSync(join(data, name)).includes(password), name);
    assert.ok(!existsSync(join(data, 'admin-password')));
    it.child.kill('SIGTERM');
    await it.ended;
  },

  async 'a password that is too short stops the first start, and the next one goes on'() {
    const data = join(work, 'short');
    const short = start(['--data', data], {MADANG_ADMIN_PASSWORD: 'short'});
    assert.equal(await short.ended, 1);
    const better = start(['--data', data], {MADANG_ADMIN_PASSWORD: 'long enough'});
    assert.ok((await login(await better.ready, 'long enough')).cookie);
    better.child.kill('SIGTERM');
    await better.ended;
  },

  async 'a forgotten password is replaced on the machine of the server'() {
    const data = join(work, 'forgotten');
    const first = start(['--data', data], {MADANG_ADMIN_PASSWORD: 'long enough'});
    await first.ready;
    const reset = ['--new-admin-password', '--data', data];
    assert.equal(await start(reset).ended, 1, 'not while the server uses the data');
    first.child.kill('SIGTERM');
    await first.ended;
    const it = start(reset);
    assert.equal(await it.ended, 0);
    const file = join(data, 'admin-password');
    const password = readFileSync(file, 'utf8').trim();
    assert.equal(statSync(file).mode & 0o777, 0o600);
    assert.ok(it.log.includes(file) && !it.log.includes(password), it.log);
    const again = start(['--data', data]);
    const address = await again.ready;
    assert.ok((await login(address, password)).cookie);
    assert.ok(!(await login(address, 'long enough')).cookie);
    again.child.kill('SIGTERM');
    await again.ended;
    const nowhere = join(work, 'nowhere');
    assert.equal(await start(['--new-admin-password', '--data', nowhere]).ended, 1);
    assert.ok(!existsSync(nowhere));
  },

  async 'it stops by itself when stdin ends'() {
    const it = start(['--data', join(work, 'stdin'), '--stop-with-stdin'], {MADANG_ADMIN_PASSWORD: 'long enough'});
    const address = await it.ready;
    assert.equal((await fetch(`${address}/health`)).status, 200);
    it.child.stdin.end();
    assert.equal(await it.ended, 0);
    assert.ok(it.log.includes('stopped'));
  },

  async 'two programs never use the same data or the same port'() {
    const data = join(work, 'one');
    const first = start(['--data', data], {MADANG_ADMIN_PASSWORD: 'long enough'});
    const address = await first.ready;
    assert.equal(await start(['--data', data]).ended, 1);
    const other = join(work, 'other');
    assert.equal(await start(['--data', other, '--port', new URL(address).port]).ended, 1);
    assert.ok(!existsSync(other), 'it has left a folder behind');
    assert.equal((await fetch(`${address}/health`)).status, 200);
    first.child.kill('SIGTERM');
    await first.ended;
  },

  async 'a wrong option or a missing folder is told at once'() {
    for (const args of [['--prot', '1'], ['--assets', join(work, 'nowhere')], ['--bind', '0.0.0.0']]) {
      const it = start(args);
      assert.equal(await it.ended, 1, args.join(' '));
      assert.ok(it.log.includes(' error '), args.join(' '));
    }
    const help = start(['--help']);
    let text = '';
    help.child.stdout.on('data', bytes => { text += bytes; });
    assert.equal(await help.ended, 0);
    assert.ok(text.includes('--data'));
  },
});

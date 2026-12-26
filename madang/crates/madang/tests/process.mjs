// What only a running program shows: the first start, being killed, and starting again.
// Usage: node crates/madang/tests/process.mjs [PROGRAM [ASSETS]]
import assert from 'node:assert/strict';
import {existsSync, readFileSync, readdirSync, rmSync, statSync} from 'node:fs';
import {request} from 'node:http';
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

  async 'the administration has its own port, login and names'() {
    const password = 'long enough';
    const it = start(['--data', join(work, 'two'), '--stop-with-stdin', '--host', 'erp.example', '--admin-host', 'admin.example',
      '--office-url', 'http://erp.example/', '--admin-url', 'https://admin.example/'], {MADANG_ADMIN_PASSWORD: password});
    const office = await it.ready;
    assert.ok(it.admin && it.admin !== office, it.log);
    assert.equal((await fetch(`${it.admin}/health`)).status, 200);
    const [one, other] = [await login(office, password), await login(it.admin, password)];
    assert.ok(one.cookie.startsWith('madang_session=') && other.cookie.startsWith('madang_admin_session='));
    const enters = async (address, cookie) => (await post(address, [], cookie)).text.includes('AppShell');
    assert.ok(await enters(office, one.cookie) && await enters(it.admin, other.cookie));
    assert.ok(!(await enters(it.admin, one.cookie)) && !(await enters(office, other.cookie)));
    // The menu of the administrator leads to the other channel.
    assert.ok((await post(office, [], one.cookie)).text.includes('https://admin.example/'));
    assert.ok((await post(it.admin, [], other.cookie)).text.includes('http://erp.example/'));
    // Each serves its own page, and not that of the other.
    const page = async address => (await fetch(`${address}/`)).text();
    assert.ok((await page(office)).includes('<title>마당</title>'));
    assert.ok((await page(it.admin)).includes('<title>마당 관리</title>'));
    assert.equal((await fetch(`${office}/admin.html`)).status, 404);
    // `fetch` doesn't let anybody choose the host.
    const ask = (address, host, headers = {}) => new Promise((done, fail) => {
      const {hostname, port} = new URL(address);
      const method = headers.Origin ? 'POST' : 'GET';
      request({hostname, port, path: headers.Origin ? '/a2ui' : '/health', method, headers: {Host: host, ...headers}},
        answer => { answer.resume(); done(answer.statusCode); }).on('error', fail).end(headers.Origin ? '{"messages":[],"metadata":{"rid":"o"}}' : undefined);
    });
    assert.equal(await ask(office, 'erp.example'), 200);
    assert.equal(await ask(office, 'admin.example'), 421);
    assert.equal(await ask(it.admin, 'admin.example'), 200);
    assert.equal(await ask(it.admin, 'erp.example'), 421);
    // A script on a page of the office may not call the administration, though the host is the same.
    const from = origin => ask(it.admin, new URL(it.admin).host, {Origin: origin, 'X-Madang': '1', 'Content-Type': 'application/json'});
    assert.equal(await from(it.admin), 200);
    assert.equal(await from(office), 403);
    it.child.stdin.end();
    assert.equal(await it.ended, 0);
    await assert.rejects(fetch(`${it.admin}/health`));
  },

  async 'the administration can stay closed'() {
    const it = start(['--data', join(work, 'closed'), '--no-admin'], {MADANG_ADMIN_PASSWORD: 'long enough'});
    const office = await it.ready;
    assert.equal(it.admin, undefined);
    assert.ok((await login(office, 'long enough')).cookie);
    it.child.kill('SIGTERM');
    await it.ended;
  },

  async 'two programs never use the same data or the same port'() {
    const data = join(work, 'one');
    const first = start(['--data', data], {MADANG_ADMIN_PASSWORD: 'long enough'});
    const address = await first.ready;
    assert.equal(await start(['--data', data]).ended, 1);
    const other = join(work, 'other');
    assert.equal(await start(['--data', other, '--port', new URL(address).port]).ended, 1);
    assert.equal(await start(['--data', other, '--admin-port', new URL(first.admin).port]).ended, 1);
    assert.equal(await start(['--data', other, '--admin-port', new URL(address).port]).ended, 1);
    assert.ok(!existsSync(other), 'it has left a folder behind');
    assert.equal((await fetch(`${address}/health`)).status, 200);
    first.child.kill('SIGTERM');
    await first.ended;
  },

  async 'a wrong option or a missing folder is told at once'() {
    for (const args of [['--prot', '1'], ['--assets', join(work, 'nowhere')], ['--bind', '0.0.0.0'], ['--admin-bind', '0.0.0.0'], ['--port', '7003', '--admin-port', '7003']]) {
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

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { openPortal } from '../../extensions/service/portal.mjs';

const cli = fileURLToPath(new URL('./madang-portal.mjs', import.meta.url));
const email = 'yun@repair.example';
const subject = '샘플 답변';
const message = '부품을 교체했습니다.';
const mark = 'sample-mark';
const thread = 'b'.repeat(32);

function start(config, command, t) {
  const child = spawn(process.execPath, [cli, '--config', config, ...(command ? [command] : [])], {
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  t.after(() => child.kill());
  const output = { stdout: '', stderr: '' };
  for (const name of Object.keys(output)) {
    child[name].setEncoding('utf8');
    child[name].on('data', chunk => { output[name] += chunk; });
  }
  const done = once(child, 'close').then(([code, signal]) => ({ code, signal, ...output }));
  return { child, done };
}

function reply(res, status, json) {
  const text = JSON.stringify(json);
  res.writeHead(status, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(text) });
  res.end(text);
}

async function setup(t, handle) {
  const dir = mkdtempSync(join(tmpdir(), 'madang-portal-socket-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const errors = [];
  const madang = createServer(async (req, res) => {
    try {
      const chunks = [];
      for await (const chunk of req) chunks.push(chunk);
      const bytes = Buffer.concat(chunks);
      assert.equal(req.method, 'POST');
      assert.equal(req.headers.authorization, 'Bearer example-madang-token');
      assert.equal(req.headers['x-madang'], '1');
      assert.equal(req.headers['content-type'], 'application/json');
      assert.equal(req.headers['content-length'], String(bytes.length));
      assert.match(req.headers.host, /^127\.0\.0\.1:\d+$/);
      for (const header of ['transfer-encoding', 'origin', 'expect']) {
        assert.equal(req.headers[header], undefined);
      }
      await handle(req.url, res, JSON.parse(bytes.toString('utf8')));
    } catch (error) {
      errors.push(error.message);
      if (!res.headersSent) reply(res, 500, { error: 'test_failure' });
      else res.destroy();
    }
  });
  const listening = once(madang, 'listening');
  madang.listen(0, '127.0.0.1');
  await listening;
  t.after(() => {
    madang.closeAllConnections();
    madang.close();
    assert.deepEqual(errors, []);
  });
  const portal = await openPortal('example-portal-key');
  t.after(() => portal.close());
  const config = join(dir, 'config.json');
  writeFileSync(join(dir, 'madang.token'), 'example-madang-token\n', { mode: 0o600 });
  writeFileSync(join(dir, 'portal.key'), 'example-portal-key\n', { mode: 0o600 });
  writeFileSync(config, JSON.stringify({
    connection: 'socket-test', madangUrl: `http://127.0.0.1:${madang.address().port}`,
    portalUrl: portal.url, madangTokenFile: 'madang.token', portalKeyFile: 'portal.key', stateDir: 'state',
  }));
  const init = await start(config, 'init', t).done;
  assert.equal(init.code, 0, init.stderr);
  return { dir, config, portal };
}

test('CLI with the published portal fixture over HTTP, including a dropped reply response', { timeout: 25000 }, async t => {
  const last = { in: null, out: null };
  const inbox = new Map();
  const notices = [];
  let queued = true;
  const { config, dir, portal } = await setup(t, (path, res, body) => {
    assert.deepEqual(body.last, last);
    if (path.startsWith('/api/in/')) {
      const id = inbox.get(body.key)?.id ?? inbox.size + 1;
      inbox.set(body.key, { id, path, parts: body.parts });
      last.in = { key: body.key, task: path.split('/').at(-1) };
      return reply(res, 200, { model: 'service.request', id, future: true });
    }
    if (path === '/api/out/take' && queued) {
      queued = false;
      last.out = { no: 1, mark, attempt: 1 };
      return reply(res, 200, { messages: [{
        ...last.out, to: email, subject, body: message, reply: thread,
        until: new Date(Date.now() + 300000).toISOString(),
      }] });
    }
    if (path === '/api/out/take') return reply(res, 200, { messages: [] });
    assert.equal(path, '/api/out/done');
    notices.push(body);
    return reply(res, 200, { no: body.no });
  });
  for (let id = 0; id < 51; id++) portal.add({
    id: `T-${id}`, customer: { email, email_confirmed: true }, message: '첫째 줄\r\n둘째 줄',
  });
  portal.trouble = (when, req, response) =>
    when === 'after' && req.method === 'PUT' && response.status === 201 ? 'cut' : undefined;
  const first = await start(config, undefined, t).done;
  assert.equal(first.code, 0, first.stderr);
  assert.match(first.stdout, /taken=51 aside=0/);
  assert.equal(portal.replies.size, 1);
  assert.equal(notices[0].end, 'sent');
  const sent = [...portal.replies.values()][0];
  portal.add({ id: 'T-next', kind: 'followup', thread: sent.thread, customer: {
    email, email_confirmed: true,
  } });
  const second = await start(config, undefined, t).done;
  assert.equal(second.code, 0, second.stderr);
  assert.equal(inbox.size, 52);
  const followup = [...inbox.values()].find(row => row.path === '/api/in/mail.reply');
  assert.equal(followup.parts.reply, thread);
  assert.equal(followup.parts.is_verified, true);
  const log = readFileSync(join(dir, 'state', 'journal.jsonl'), 'utf8') + first.stdout + first.stderr;
  for (const secret of [email, subject, message, thread, 'example-madang-token', 'example-portal-key']) {
    assert.ok(!log.includes(secret));
  }
});

test('a concurrent process exits, a killed PID is reclaimed, and 401 and stopped both fail', { timeout: 20000 }, async t => {
  let onTake;
  const taking = new Promise(resolve => { onTake = resolve; });
  let responseStatus;
  let connected = 0;
  const { config } = await setup(t, (path, res, body) => {
    connected++;
    assert.equal(path, '/api/out/take');
    assert.deepEqual(body.last, { in: null, out: null });
    if (responseStatus) {
      return reply(res, responseStatus, responseStatus === 409 ? { stopped: true, error: '멈춤' } : { error: '토큰' });
    }
    onTake();
  });
  const first = start(config, undefined, t);
  await taking;
  const overlap = await start(config, undefined, t).done;
  assert.equal(overlap.code, 1);
  assert.match(overlap.stderr, /already_running/);
  assert.equal(connected, 1);
  first.child.kill('SIGKILL');
  const killed = await first.done;
  assert.equal(killed.signal, 'SIGKILL');
  responseStatus = 401;
  const denied = await start(config, undefined, t).done;
  assert.equal(denied.code, 1);
  assert.match(denied.stderr, /madang_http_401/);
  responseStatus = 409;
  const stopped = await start(config, undefined, t).done;
  assert.equal(stopped.code, 1);
  assert.match(stopped.stderr, /madang_stopped/);
});

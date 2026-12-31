import assert from 'node:assert/strict';
import { appendFileSync, chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { connector } from './connector.mjs';
import { madangClient, origin } from './http.mjs';
import { attemptKey, claimDirectory, Failure, identity, initJournal, openJournal, secret } from './storage.mjs';
import { replyKey, ticketRequest } from './ticket.mjs';

const validThread = 'a'.repeat(32);
const accepted = (status, json) => ({ status, json });
const item = (no = 1, attempt = 1) => ({
  no, mark: 'portal-mark', attempt, to: 'mira@repair.example', subject: '수리 안내',
  body: '부품을 확인했습니다.', reply: validThread, until: new Date(Date.now() + 600000).toISOString(),
});

function workspace(t) {
  const root = mkdtempSync(join(tmpdir(), 'portal-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dir = join(root, 'state');
  initJournal(dir, 'test');
  return { root, dir, file: join(dir, 'journal.jsonl') };
}

async function withJournal(dir, fn) {
  const journal = openJournal(dir, 'test');
  try {
    return await fn(journal);
  } finally {
    journal.close();
  }
}

function fakeService() {
  const tickets = new Map();
  const replies = new Map();
  const inbox = new Map();
  const outbox = [];
  const taken = [];
  const notices = [];
  const compared = [];
  const reports = [];
  const api = {
    tickets, replies, inbox, outbox, taken, notices, compared, reports,
    expectedLast: { in: null, out: null },
    stopped: false,
    offline: false,
    loseIn: false,
    loseMark: false,
    losePut: false,
    loseDone: false,
    sendStatus: null,
    lookupStatus: null,
    cutBeforePut: 0,
    putKeys: [],
    putCalls: 0,
    getCalls: 0,
  };

  const request = async (method, path, body) => {
    assert.equal(method, 'POST');
    if (api.offline) throw new Failure('madang_connection_failed');
    if (path === '/api/out/compare') {
      assert.equal(body.last, undefined);
      compared.push(...body.sent);
      return accepted(200, { missing: 0 });
    }
    if (api.stopped) return accepted(409, { stopped: true, error: '멈춤' });
    assert.deepEqual(body.last, api.expectedLast);
    if (path.startsWith('/api/in/')) {
      const task = path.split('/').at(-1);
      if (task === 'mail.reply' && body.parts.reply !== validThread) {
        return accepted(422, { error: '모르는 답장' });
      }
      const idem = JSON.stringify([task, body.key]);
      const prior = inbox.get(idem);
      if (prior && JSON.stringify(body.parts) !== JSON.stringify(prior.parts)) {
        return accepted(409, { error: '내용이 바뀌었습니다.' });
      }
      const row = prior ?? { id: inbox.size + 1, parts: body.parts };
      inbox.set(idem, row);
      if (api.loseIn) {
        api.loseIn = false;
        throw new Failure('madang_connection_failed');
      }
      api.expectedLast.in = { task, key: body.key };
      return accepted(200, { model: 'service.request', id: row.id });
    }
    if (path === '/api/out/take') {
      const messages = outbox.splice(0, 10);
      if (messages.length) {
        const { no, mark, attempt } = messages.at(-1);
        api.expectedLast.out = { no, mark, attempt };
      }
      taken.push(...messages);
      return accepted(200, { messages });
    }
    assert.equal(path, '/api/out/done');
    notices.push(body);
    if (api.loseDone) {
      api.loseDone = false;
      throw new Failure('madang_connection_failed');
    }
    return accepted(200, { no: body.no });
  };

  const portal = async (method, path, body) => {
    const url = new URL(path, 'https://repair.example');
    const [, , action, id] = url.pathname.split('/');
    if (action === 'tickets' && method === 'GET') {
      // This cursor indexes the filtered list, so marking during paging would skip rows.
      const listed = [...tickets.values()].filter(row =>
        url.searchParams.get('state') === 'all' || !row.state);
      const at = Number(url.searchParams.get('after') ?? 0);
      return accepted(200, {
        tickets: listed.slice(at, at + 50).map(row => row.data),
        next: listed.length > at + 50 ? String(at + 50) : null,
      });
    }
    if (action === 'tickets') {
      if (api.loseMark) {
        api.loseMark = false;
        throw new Failure('portal_connection_failed');
      }
      Object.assign(tickets.get(decodeURIComponent(id)), body);
      return accepted(204);
    }
    if (method === 'GET') {
      api.getCalls++;
      if (api.lookupStatus !== null) return accepted(api.lookupStatus);
      return replies.has(id) ? accepted(200, { key: id }) : accepted(404);
    }
    api.putCalls++;
    api.putKeys.push(id);
    if (api.cutBeforePut > 0) {
      api.cutBeforePut--;
      throw new Failure('portal_connection_failed');
    }
    if (api.sendStatus !== null) return accepted(api.sendStatus);
    if (replies.has(id)) {
      const prior = replies.get(id);
      assert.deepEqual([prior.email, prior.title, prior.message], [body.email, body.title, body.message]);
      return accepted(200);
    }
    replies.set(id, body);
    if (api.losePut) {
      api.losePut = false;
      throw new Failure('portal_connection_failed');
    }
    return accepted(201);
  };
  api.add = (id, fields = {}) => tickets.set(id, {
    data: { id, kind: 'repair', customer: { email: 'mira@repair.example', email_confirmed: true }, ...fields },
  });
  api.commands = journal => connector({
    journal, portal, madang: madangClient(request, journal.state), report: message => reports.push(message),
  });
  return api;
}

test('normalizes dates, controls, missing values and long text while retaining photo metadata', () => {
  const { parts } = ticketRequest({
    id: 'T-1', kind: 'repair', title: '제목\r\n두번째\t\0\u0085줄',
    message: '첫줄\r\n마트\t\u0001' + '😀'.repeat(18000),
    preferred_date: '2025-02-29', photos: [{ name: '보내는\r\n사진.jpg', bytes: 1567 }],
    product: { code: 'COD\nE', serial: '일련번호' },
  });
  assert.equal(parts.subject, '제목 두번째 줄');
  assert.equal(parts.preferred_date, null);
  assert.equal(parts.is_verified, false);
  assert.equal(parts.is_urgent, false);
  assert.equal(parts.product_code_changed, true);
  assert.equal(parts.serial_changed, false);
  assert.match(parts.body, /^첫줄\n마트\t/);
  assert.match(parts.body, /줄였습니다\.\]\n\n사진: 보내는 사진.jpg \(1567바이트\)$/);
  assert.ok(Buffer.byteLength(parts.body) <= 65536);
  assert.equal(ticketRequest({ id: 'T-2', kind: 'repair', preferred_date: '2024-02-29' }).parts.preferred_date, '2024-02-29');
});

test('handles complete pagination and keeps unknown, edited and unrouteable tickets aside', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  for (let i = 1; i <= 101; i++) service.add(`T-${i}`);
  service.add('future', { kind: 'unknown' });
  service.add('wrong', { kind: 'followup', thread: 'b'.repeat(32) });
  service.add('follow', { kind: 'followup', thread: validThread, customer: { email: 'mira@repair.example' } });
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.inbox.size, 102);
  assert.equal(service.tickets.get('T-101').state, 'taken');
  assert.equal(service.tickets.get('future').state, 'aside');
  assert.equal(service.tickets.get('wrong').state, 'aside');
  assert.equal(service.tickets.get('follow').state, 'taken');
  service.add('T-1', { message: '고친 내용' });
  await withJournal(dir, journal => service.commands(journal).replay());
  assert.equal(service.inbox.size, 102);
  assert.equal(service.tickets.get('T-1').reference, 'madang_key_conflict');
});

test('receives an edited ticket after Madang was offline', async t => {
  const { dir, file } = workspace(t);
  const service = fakeService();
  service.add('T-1', { message: '처음 쓴 내용' });
  const { key } = ticketRequest(service.tickets.get('T-1').data);
  service.offline = true;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /madang_connection_failed/);
  assert.equal(service.inbox.size, 0);
  assert.equal(service.tickets.get('T-1').state, undefined);
  assert.doesNotMatch(readFileSync(file, 'utf8'), /"type":"seen"/);
  service.add('T-1', { message: '고친 접수 내용' });
  service.offline = false;
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.tickets.get('T-1').state, 'taken');
  assert.equal(service.inbox.size, 1);
  assert.equal(service.inbox.get(JSON.stringify(['service.portal', key])).parts.body, '고친 접수 내용');
});

test('reads legacy fingerprints and reclassifies a previously acknowledged unsure reply', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  service.add('T-1', { message: '바뀐 내용' });
  const { key } = ticketRequest(service.tickets.get('T-1').data);
  const lease = identity(item());
  const leaseKey = attemptKey(lease);
  service.expectedLast.out = lease;
  await withJournal(dir, journal => {
    journal.add({ type: 'seen', key, fingerprint: 'a'.repeat(64) });
    journal.add({ type: 'take', items: [lease] });
    journal.add({ type: 'put', key: leaseKey });
    journal.add({ type: 'result', key: leaseKey, end: 'unsure', reason: 'uncertain' });
    journal.add({ type: 'ack', key: leaseKey });
  });
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.tickets.get('T-1').state, 'taken');
  assert.equal(service.notices[0].end, 'failed');
});

test('replays an inbound commit with lost response and only marks after durable receipt', async t => {
  const { dir, file } = workspace(t);
  const service = fakeService();
  service.add('T-1', { title: '수리 제목', message: '수리 내용' });
  service.loseIn = true;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /madang_connection_failed/);
  assert.equal(service.tickets.get('T-1').state, undefined);
  service.loseMark = true;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /portal_connection_failed/);
  assert.match(readFileSync(file, 'utf8'), /"type":"in"/);
  assert.equal(service.tickets.get('T-1').state, undefined);
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.tickets.get('T-1').state, 'taken');
  assert.equal(service.inbox.size, 1);
  assert.doesNotMatch(readFileSync(file, 'utf8'), /수리 제목|수리 내용|mira@repair.example/);
});

test('an interrupted PUT that succeeded is located and a lost done response is replayed', async t => {
  const { dir, file } = workspace(t);
  const service = fakeService();
  service.outbox.push(item());
  service.losePut = true;
  service.loseDone = true;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /madang_connection_failed/);
  assert.equal(service.replies.size, 1);
  assert.equal(service.putCalls, 1);
  assert.equal(service.getCalls, 1);
  await withJournal(dir, journal => service.commands(journal).run());
  assert.deepEqual(service.notices[0], service.notices[1]);
  assert.equal(service.notices[1].end, 'sent');
  assert.doesNotMatch(readFileSync(file, 'utf8'), new RegExp(`수리 안내|부품을 확인|mira@repair.example|${validThread}`));
});

test('a 404 after an interrupted PUT schedules a same-key retry even if the first PUT arrives late', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  const message = item();
  const identity = { no: message.no, mark: message.mark, attempt: message.attempt };
  service.expectedLast.out = identity;
  await withJournal(dir, journal => {
    journal.add({ type: 'take', items: [identity] });
    journal.add({ type: 'put', key: JSON.stringify([identity.no, identity.mark, identity.attempt]) });
  });
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.notices[0].end, 'failed');
  assert.match(service.notices[0].reason, /같은 발송 번호로 다시 시도/);
  assert.equal(service.getCalls, 1);
  assert.equal(service.putCalls, 0);
  service.replies.set(replyKey(message), {
    email: message.to, title: message.subject, message: message.body, thread: message.reply,
  });
  service.outbox.push({ ...message, attempt: 2, reply: 'b'.repeat(32) });
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.notices[1].end, 'sent');
  assert.equal(service.notices[1].attempt, 2);
  assert.deepEqual(service.putKeys, [replyKey(message)]);
  assert.equal(service.replies.size, 1);
  assert.equal(service.replies.get(replyKey(message)).thread, message.reply);
});

test('two interrupted PUTs notify failed and compare can find a late success before the retry', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  const message = item();
  service.outbox.push(message);
  service.cutBeforePut = 2;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /portal_connection_failed/);
  assert.deepEqual(service.putKeys, [replyKey(message), replyKey(message)]);
  assert.equal(service.notices[0].end, 'failed');
  service.stopped = true;
  await withJournal(dir, journal => service.commands(journal).compare());
  assert.deepEqual(service.compared, []);
  service.replies.set(replyKey(message), {});
  await withJournal(dir, journal => service.commands(journal).compare());
  assert.deepEqual(service.compared, [{ no: message.no, mark: message.mark }]);
});

test('an unavailable lookup after an interrupted PUT still schedules retry, then exits with the portal error', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  service.outbox.push(item());
  service.cutBeforePut = 1;
  service.lookupStatus = 503;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /portal_http_503/);
  assert.equal(service.putCalls, 1);
  assert.equal(service.notices[0].end, 'failed');
});

test('expired leases, unknown customers and rejected payloads are reported as failed', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  service.sendStatus = 404;
  service.outbox.push({ ...item(1), until: '1970-01-01T00:00:00Z' }, item(2));
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.putCalls, 1);
  assert.match(service.notices[0].reason, /시간이 지났/);
  assert.match(service.notices[1].reason, /등록된 고객/);
  service.sendStatus = 422;
  service.outbox.push(item(3));
  await withJournal(dir, journal => service.commands(journal).run());
  assert.match(service.notices[2].reason, /8,000자/);
  assert.deepEqual(service.notices.map(notice => notice.end), ['failed', 'failed', 'failed']);
});

test('uses the same portal key across attempts, and compare runs only on command', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  assert.equal(replyKey(item(8)), replyKey(item(8, 2)));
  assert.notEqual(replyKey(item(8)), replyKey({ ...item(8), mark: 'different' }));
  service.outbox.push(item(1), item(2));
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.compared.length, 0);
  service.stopped = true;
  await assert.rejects(withJournal(dir, journal => service.commands(journal).run()), /madang_stopped/);
  assert.equal(service.putCalls, 2);
  await withJournal(dir, journal => service.commands(journal).compare());
  assert.deepEqual(service.compared, [
    { no: 1, mark: 'portal-mark' }, { no: 2, mark: 'portal-mark' },
  ]);
});

test('a known portal key conflict never becomes a successful lookup on a later attempt', async t => {
  const { dir } = workspace(t);
  const service = fakeService();
  service.sendStatus = 409;
  service.outbox.push(item());
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.notices[0].end, 'failed');
  const retry = item(1, 2);
  service.replies.set(replyKey(retry), { message: '다른 고객 답' });
  service.outbox.push(retry);
  await withJournal(dir, journal => service.commands(journal).run());
  assert.equal(service.putCalls, 1);
  assert.equal(service.notices[1].end, 'failed');
  await withJournal(dir, journal => service.commands(journal).compare());
  assert.deepEqual(service.compared, []);
});

test('HTTP status handling halts on credentials, stopped and unreadable conflict', async () => {
  const state = { last: { out: null, in: null } };
  for (const status of [401, 403, 429, 500, 503]) {
    const madang = madangClient(async () => accepted(status), state);
    await assert.rejects(madang('/api/out/take', {}), new RegExp(`madang_http_${status}`));
  }
  const unreadable = madangClient(async () => accepted(409), state);
  await assert.rejects(unreadable('/api/in/service.portal', {}, { accepted: [409] }), /madang_unreadable_409/);
  const stopped = madangClient(async () => accepted(409, { stopped: true }), state);
  await assert.rejects(stopped('/api/in/service.portal', {}, { accepted: [409] }), /madang_stopped/);
});

test('truncates a torn journal tail and fails closed on a complete invalid line', async t => {
  const { dir, file } = workspace(t);
  const before = readFileSync(file, 'utf8');
  appendFileSync(file, '{"type":"in"');
  await withJournal(dir, ({ state }) => assert.deepEqual(state.last, { in: null, out: null }));
  assert.equal(readFileSync(file, 'utf8'), before);
  appendFileSync(file, '{"type":"unknown"}\n');
  assert.throws(() => openJournal(dir, 'test'), /bad_journal/);
});

test('refuses unsafe credential files and non-local HTTP or embedded credentials', t => {
  const { root } = workspace(t);
  const path = join(root, 'secret');
  writeFileSync(path, 'example-token\n', { mode: 0o600 });
  assert.equal(secret(path), 'example-token');
  chmodSync(path, 0o644);
  assert.throws(() => secret(path), /private_file_required/);
  assert.throws(() => origin('http://repair.example'), /portal_tls_required/);
  assert.throws(() => origin('https://key@repair.example'), /bad_endpoint/);
  assert.equal(origin('http://localhost:18763').hostname, '127.0.0.1');
  assert.equal(origin('https://repair.example').hostname, 'repair.example');
});

test('a live local claimant blocks the same state directory', async t => {
  const { dir } = workspace(t);
  const first = await claimDirectory(dir);
  try {
    await assert.rejects(claimDirectory(dir), /already_running/);
  } finally {
    first.release();
  }
  const second = await claimDirectory(dir);
  second.release();
});

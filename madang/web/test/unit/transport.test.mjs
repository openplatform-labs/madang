import test from 'node:test';
import assert from 'node:assert/strict';
import {Transport} from '../../src/host/transport.js';

const action = (name, context = {}, sourceComponentId = 'c') =>
  ({version: '1.0', action: {name, surfaceId: 'main', sourceComponentId, timestamp: '2026-12-24T00:00:00Z', context}});
const reply = (status, body) => ({ok: status < 300, status, json: async () => body});
const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));
/** A busy machine runs the timers of a retry late. */
const until = async check => { for (let i = 0; i < 400 && !check(); i++) await tick(5); };

/** A server whose answers the test releases one by one. */
function setup(options = {}) {
  const calls = [];
  const log = {applied: [], items: [], status: []};
  const transport = new Transport({
    url: '/a2ui', metadata: () => ({}), snapshot: () => 'snap', delays: [5, 5],
    fetch: (_url, init) => new Promise((resolve, reject) => calls.push({body: JSON.parse(init.body), init, resolve, reject})),
    applyReply: async (messages, snapshot) => { log.applied.push([messages, snapshot]); },
    onItem: (message, state) => log.items.push(`${message?.action?.name ?? 'start'} ${state}`),
    onStatus: status => log.status.push(status?.kind),
    ...options,
  });
  return {transport, calls, log};
}

test('requests leave one at a time, in order, with the required headers and fresh ids', async () => {
  const {transport, calls, log} = setup();
  transport.send(undefined);
  transport.send(action('nav.open', {location: 'home'}));
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0].body.messages, []);
  assert.equal(calls[0].init.headers['x-madang'], '1');
  assert.equal(calls[0].init.headers['content-type'], 'application/json');
  calls[0].resolve(reply(200, {messages: [{m: 1}]}));
  await tick();
  assert.deepEqual(log.applied, [[[{m: 1}], 'snap']]);
  assert.equal(calls.length, 2);
  assert.match(calls[1].body.metadata.rid, /^[0-9a-f]{32}$/);
  assert.notEqual(calls[1].body.metadata.rid, calls[0].body.metadata.rid);
});

test('the same decision is sent once, a different one is not swallowed', () => {
  const {transport} = setup();
  assert.equal(transport.send(action('record.action', {id: '1'})), true);
  assert.equal(transport.send(action('record.action', {id: '1'})), false);
  assert.equal(transport.send(action('record.action', {id: '2'})), true);
  assert.equal(transport.send(action('record.action', {id: '2'})), false);
});

test('only the newest of several waiting changes is sent', async () => {
  const {transport, calls} = setup();
  transport.send(action('form.change', {field: 'a'}));
  transport.send(action('form.change', {field: 'b'}));
  transport.send(action('form.change', {field: 'c'}));
  calls[0].resolve(reply(200, {messages: []}));
  await tick();
  calls[1].resolve(reply(200, {messages: []}));
  await tick();
  assert.deepEqual(calls.map(c => c.body.messages[0].action.context.field), ['a', 'c']);
});

test('a lost connection is retried with the same request id', async () => {
  const {transport, calls, log} = setup();
  transport.send(action('form.save'));
  calls[0].reject(new TypeError('failed to fetch'));
  await until(() => calls.length > 1);
  assert.equal(calls.length, 2);
  assert.equal(calls[1].body.metadata.rid, calls[0].body.metadata.rid);
  assert.equal(transport.send(action('record.action')), false, 'no new decisions while the last one is unknown');
  calls[1].resolve(reply(200, {messages: []}));
  await tick();
  assert.equal(transport.status, undefined);
  assert.ok(log.items.includes('form.save done'));
});

test('a server error waits for the user, who can retry or give up', async () => {
  const {transport, calls, log} = setup();
  transport.send(action('form.save'));
  transport.send(action('form.change'));
  calls[0].resolve(reply(500, {}));
  await tick(20);
  assert.equal(calls.length, 1, 'no automatic retry');
  void transport.retry();
  await tick();
  assert.equal(calls[1].body.metadata.rid, calls[0].body.metadata.rid);
  calls[1].resolve(reply(503));
  await tick();
  transport.cancel();
  assert.equal(transport.status, undefined);
  assert.deepEqual(log.items.slice(-2), ['form.save failed', 'form.change failed']);
  assert.equal(transport.send(action('form.save')), true);
});

test('an answer that is not our JSON counts as a server error', async () => {
  const {transport, calls} = setup();
  transport.send(action('form.save'));
  calls[0].resolve({ok: true, status: 200, json: async () => { throw new SyntaxError('x'); }});
  await tick();
  assert.equal(transport.status.kind, 'server');
});

test('a refusal is reported once and does not block what follows', async () => {
  const {transport, calls, log} = setup();
  transport.send(action('form.save'));
  transport.send(action('nav.open'));
  calls[0].resolve(reply(401));
  await tick();
  assert.equal(log.status.at(-1), 'signedOut');
  calls[1].resolve(reply(403, {messages: [{m: 1}]}));
  await tick();
  assert.equal(log.status.at(-1), undefined);
  assert.equal(log.applied.length, 1);
});

test('messages of a screen that has gone are dropped', async () => {
  const {transport, calls, log} = setup();
  let alive = true;
  transport.send(action('nav.open'));
  transport.send(action('record.action'), () => alive);
  alive = false;
  calls[0].resolve(reply(200, {messages: []}));
  await tick();
  assert.equal(calls.length, 1);
  assert.equal(log.items.at(-1), 'record.action dropped');
});

test('a failed search does not hold the connection', async () => {
  const {transport, calls} = setup();
  transport.send({version: '1.0', callAgentFunction: {surfaceId: 'main', functionCallId: 'f', callFunction: {'@call': 'recordSearch', args: {source: 's'}}}});
  calls[0].reject(new TypeError());
  await tick();
  assert.equal(transport.status, undefined);
  assert.equal(transport.send(action('form.save')), true);
});

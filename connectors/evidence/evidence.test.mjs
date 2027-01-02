import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { appendFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { check, fits, SIGNED } from './check.mjs';
import { keeper } from './keeper.mjs';
import { Failure, init, open } from './store.mjs';

const near = name => fileURLToPath(new URL(name, import.meta.url));
const sha = data => createHash('sha256').update(data).digest('hex');
const digest = data => createHash('sha256').update(data).digest();

function folder(t) {
  const dir = mkdtempSync(join(tmpdir(), 'madang-evidence-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function pair(algorithm) {
  const made = {
    ES256: () => generateKeyPairSync('ec', { namedCurve: 'P-256' }),
    EdDSA: () => generateKeyPairSync('ed25519'),
    RS256: () => generateKeyPairSync('rsa', { modulusLength: 2048 }),
  }[algorithm]();
  const spki = made.publicKey.export({ type: 'spki', format: 'der' });
  const way = algorithm === 'EdDSA' ? null : 'sha256';
  return {
    algorithm, public: spki.toString('base64url'), print: sha(spki),
    pem: made.publicKey.export({ type: 'spki', format: 'pem' }),
    sign: bytes => sign(way, bytes, made.privateKey),
  };
}

/** What a device gives for a hash. */
function device(key, hash, { place = 'shop.example.com', bits = 5, challenge = hash } = {}) {
  const told = Buffer.concat([digest(place), Buffer.from([bits, 0, 0, 0, 9])]);
  const client = Buffer.from(JSON.stringify({
    type: 'webauthn.get', challenge: Buffer.from(challenge, 'hex').toString('base64url'), origin: `https://${place}`,
  }));
  return {
    device: told.toString('base64url'), client: client.toString('base64url'),
    signature: key.sign(Buffer.concat([told, digest(client)])).toString('base64url'),
  };
}

/** A small Madang: a chain, and what the program asks of it. */
class Chain {
  items = [];
  keys = [];
  asked = [];
  signatures = [];
  signed = new Map();
  on = true;

  add(document = {}, kind = 'order', extra = {}) {
    const no = this.items.length + 1;
    const text = JSON.stringify({
      format: 'madang-evidence/1', kind, no, edition: 1, previous: this.items.at(-1)?.hash ?? null, former: null,
      deal: [], random: randomBytes(32).toString('hex'), made: '2027-01-02T00:00:00Z', reason: '',
      seller: { mark: 'seller' }, buyer: null, document: { number: `S${no}`, ...document }, ...extra,
    });
    this.items.push({ no, text, hash: sha(text) });
    return this.items.at(-1);
  }

  /** Changes one and makes all after it again. */
  forge(no, change) {
    const old = this.items;
    this.items = old.slice(0, no - 1);
    for (const { text } of old.slice(no - 1)) {
      const told = JSON.parse(text);
      if (told.no === no) change(told);
      told.previous = this.items.at(-1)?.hash ?? null;
      const now = JSON.stringify(told);
      this.items.push({ no: told.no, text: now, hash: sha(now) });
    }
  }

  ask = async (what, body) => {
    this.asked.push(what);
    if (!this.on) return { on: false };
    if (what === 'take') {
      const heads = this.items.filter(it => it.no > body.after).slice(0, 5)
        .map(({ no, hash, text }) => ({ no, hash, previous: JSON.parse(text).previous }));
      const here = this.items.find(it => it.no === body.after)?.hash ?? null;
      return { on: true, here, heads, signatures: this.signatures.splice(0) };
    }
    if (what === 'key') {
      const print = sha(Buffer.from(body.public, 'base64url'));
      if (!this.keys.some(key => key.print === print)) {
        this.keys.push({ ...body, print, owner: 'seller' });
        this.add({ state: 'used', ...body }, 'key');
      }
      return { print };
    }
    if (what === 'done') {
      this.checked = body.checked ?? this.checked;
      for (const one of body.signed ?? []) {
        assert.equal(this.items.find(it => it.no === one.no).hash, one.hash);
        assert.ok(this.keys.some(key => key.print === body.print));
        this.signed.set(one.no, [...this.signed.get(one.no) ?? [], { ...one, key: body.print }]);
      }
    }
    if (what === 'differs') this.differs = body.no;
    if (what === 'same') this.same = body.no;
    return {};
  };

  file() {
    return {
      format: 'madang-evidence-file/1', made: '2027-01-02T00:00:00Z', keys: this.keys,
      evidence: this.items.map(({ no, text, hash }) => ({
        text, hash,
        signatures: [...(this.signed.get(no) ?? []).map(it => ({ owner: 'seller', way: 'key', ...it })), ...this.extra?.[no] ?? []],
      })),
    };
  }
}

const named = (file, name = 'a.json') => ({ name, text: JSON.stringify(file) });
const why = async promise => {
  try {
    await promise;
  } catch (error) {
    assert.ok(error instanceof Failure, error.stack);
    return error.message;
  }
  assert.fail('it went well');
};

function program(t, chain, now) {
  const dir = join(folder(t), 'state');
  init(dir);
  const round = async (what = 'run') => {
    const store = open(dir);
    try {
      await keeper({ ask: chain.ask, store, report: () => {}, ...now && { now } })[what]();
    } finally {
      store.close();
    }
  };
  return { dir, round };
}

test('each is kept and signed once, and everybody can check it', async t => {
  const chain = new Chain();
  for (let i = 0; i < 12; i++) chain.add();
  const { dir, round } = program(t, chain);
  await round();
  assert.equal(chain.same, 13);
  await round();
  chain.add();
  await round();
  assert.deepEqual([...chain.signed.values()].map(it => it.length), Array(14).fill(1));
  const told = await check([named(chain.file())]);
  assert.deepEqual([told.ok, told.bad, told.evidence.length], [true, [], 14]);
  assert.ok(told.evidence.every(it => it.signatures[0].state === 'good'));
  const store = open(dir);
  const heads = keeper({ ask: chain.ask, store }).heads('seller');
  store.close();
  assert.equal((await check([named(chain.file()), named(heads, 'heads.json')])).ok, true);
  chain.forge(3, it => { it.document.number = 'X'; });
  chain.signed.clear();
  const forged = await check([named(chain.file())]);
  assert.equal(forged.ok, true);
  const compared = await check([named(chain.file()), named(heads, 'heads.json')]);
  assert.equal(compared.bad.length, 12);
});

test('whoever makes everything again is found, and nothing is signed until a person has looked', async t => {
  let time = 1e12;
  for (const forge of [
    chain => chain.forge(8, it => { it.document.number = 'X'; }),
    chain => chain.forge(12, it => { it.document.number = 'X'; }),
    chain => { chain.items.length = 7; },
    chain => { chain.items.length = 7; for (let i = 0; i < 9; i++) chain.add(); },
  ]) {
    const chain = new Chain();
    for (let i = 0; i < 12; i++) chain.add();
    const { round } = program(t, chain, () => time);
    await round();
    const before = chain.items.map(it => it.hash);
    forge(chain);
    const at = before.findIndex((hash, place) => chain.items[place]?.hash !== hash) + 1;
    chain.signed.clear();
    for (let i = 0; i < 2; i++) {
      assert.equal(await why(round()), `other_hash_from=${at}`);
      assert.equal(chain.differs, at);
    }
    assert.equal(chain.signed.size, 0);
    await round('accept');
    assert.equal(chain.same, chain.items.length);
    assert.equal(await why(round('accept')), 'nothing_to_accept');
    await round();
  }
  // One in the middle whose chain wasn't made again is found within a day.
  const chain = new Chain();
  for (let i = 0; i < 12; i++) chain.add();
  const { round } = program(t, chain, () => time);
  await round();
  chain.items[4].hash = '0'.repeat(64);
  await round();
  time += 25 * 3600 * 1000;
  assert.equal(await why(round()), 'other_hash_from=5');
  // And one that is taken away for good can be accepted as well.
  chain.items.splice(4, 1);
  await round('accept');
  chain.add({}, 'order', { no: 14 });
  chain.items.at(-1).no = 14;
  await round();
  assert.equal(chain.same, 14);
});

test('a new key is signed with the old one', async t => {
  const chain = new Chain();
  chain.add();
  const { round } = program(t, chain);
  await round('newKey');
  chain.add();
  await round();
  const [old, next] = chain.keys.map(key => key.print);
  assert.deepEqual([...chain.signed.values()].map(it => it.map(one => one.key)), [[old], [old], [old], [next]]);
  const told = await check([named(chain.file())], [old]);
  assert.equal(told.ok, true, told.bad.join());
  assert.ok(told.keys.every(key => key.isWritten));
});

test('a failure of the power loses nothing that was told', async t => {
  const chain = new Chain();
  for (let i = 0; i < 7; i++) chain.add();
  const { dir, round } = program(t, chain);
  await round();
  appendFileSync(join(dir, 'heads.jsonl'), '{"type":"head","no":9,"ha');
  chain.add();
  await round();
  assert.equal(chain.same, 9);
  // Madang has the signatures, and the program hasn't heard that it has.
  const list = readFileSync(join(dir, 'heads.jsonl'), 'utf8').split('\n');
  writeFileSync(join(dir, 'heads.jsonl'), list.filter(line => !line.includes('signed')).join('\n'));
  await round();
  const held = open(dir);
  assert.throws(() => open(dir), /already_running/);
  held.close();
  chain.on = false;
  await round();
});

test('signatures of devices fit their key, their place and just this hash', async () => {
  for (const algorithm of ['ES256', 'EdDSA', 'RS256']) {
    const [key, other] = [pair(algorithm), pair(algorithm)];
    // An ECDSA signature has now and then shorter numbers.
    for (let i = 0; i < (algorithm === 'ES256' ? 300 : 2); i++) {
      const bytes = randomBytes(40);
      const signature = key.sign(bytes).toString('base64url');
      assert.equal(await fits(algorithm, key.public, signature, bytes), true);
      assert.equal(await fits(algorithm, other.public, signature, bytes), false);
    }
    const chain = new Chain();
    const { hash } = chain.add();
    const mine = { owner: 'customer', algorithm, public: key.public, print: key.print, place: 'shop.example.com' };
    chain.keys.push(mine);
    chain.add({ state: 'used', public: key.public }, 'key');
    const of = signed => ({ owner: 'customer', way: 'key', key: key.print, ...signed });
    chain.extra = { 1: [of(device(key, hash))] };
    assert.equal((await check([named(chain.file())])).ok, true);
    for (const signed of [
      device(other, hash),
      device(key, hash, { place: 'evil.example.com' }),
      device(key, hash, { bits: 1 }),
      device(key, hash, { challenge: '00'.repeat(32) }),
      { ...device(key, hash), signature: 'AAAA' },
      { ...device(key, hash), owner: 'seller' },
      { ...device(key, hash), key: other.print },
    ]) {
      chain.extra = { 1: [{ ...of(signed), ...signed }] };
      const told = await check([named(chain.file())]);
      assert.deepEqual(told.bad, ['1번 확정한 주문 S1 (판 1): ' + (signed.owner ? '판매자' : '고객') + '의 서명이 맞지 않습니다.']);
    }
  }
});

test('the tool finds each change, and another program comes to the same', async t => {
  const chain = new Chain();
  for (let i = 0; i < 4; i++) chain.add();
  await program(t, chain).round();
  const good = JSON.stringify(chain.file());
  const changed = change => {
    const file = JSON.parse(good);
    change(file);
    return check([named(file)]);
  };
  for (const change of [
    it => { it.evidence[1].text = it.evidence[1].text.replace('"S2"', '"S9"'); },
    it => { it.evidence[1].text += ' '; },
    it => { it.evidence[1].hash = '00'; },
    it => { it.evidence[1].signatures[0].signature = it.evidence[2].signatures[0].signature; },
    it => { it.evidence[1].text = 'x'; },
    it => { it.keys[0].public = it.keys[0].public.replace(/.$/, 'B'); },
    it => { it.keys = []; },
    it => { it.format = 'x'; },
    it => { it.evidence = []; },
    it => { it.evidence[1].text = it.evidence[1].text.replace('"S2"', '"S9"'); it.evidence[1].hash = sha(it.evidence[1].text); },
  ]) {
    assert.equal((await changed(change)).ok, false, String(change));
  }
  const dir = folder(t);
  const path = join(dir, 'deal.json');
  writeFileSync(path, good);
  const run = (...args) => spawnSync(process.execPath, [near('./check-file.mjs'), ...args], { encoding: 'utf8' });
  const told = run(path);
  assert.equal(told.status, 0, told.stderr);
  assert.match(told.stdout, /증거 5건의 내용이 그때 그대로입니다/);
  writeFileSync(path, good.replaceAll('S2', 'S9'));
  assert.equal(run(path).status, 1);
  assert.equal(run(join(dir, 'none')).status, 2);
  // Nothing of ours: the hash and the signature with openssl.
  const { evidence, keys } = JSON.parse(good);
  const file = name => join(dir, name);
  const pem = `-----BEGIN PUBLIC KEY-----\n${Buffer.from(keys[0].public, 'base64url').toString('base64')}\n-----END PUBLIC KEY-----\n`;
  writeFileSync(file('key.pem'), pem);
  writeFileSync(file('text'), evidence[0].text);
  const hash = execFileSync('openssl', ['dgst', '-sha256', '-r', file('text')], { encoding: 'utf8' }).split(' ')[0];
  assert.equal(hash, evidence[0].hash);
  writeFileSync(file('signed'), SIGNED + hash);
  writeFileSync(file('signature'), Buffer.from(evidence[0].signatures[0].signature, 'base64url'));
  const verified = execFileSync('openssl', [
    'dgst', '-sha256', '-verify', file('key.pem'), '-signature', file('signature'), file('signed'),
  ], { encoding: 'utf8' });
  assert.match(verified, /Verified OK/);
});

test('the page has the same checking, and asks nobody', () => {
  const told = spawnSync(process.execPath, [near('./page.mjs'), '--check'], { encoding: 'utf8' });
  assert.equal(told.status, 0, told.stdout);
  const page = readFileSync(near('./check.html'), 'utf8');
  assert.ok(!/src=|href=|fetch\(|import /.test(page));
});

test('the program talks to Madang here and nowhere else', async t => {
  const chain = new Chain();
  chain.add();
  const server = createServer(async (request, response) => {
    let text = '';
    for await (const chunk of request) text += chunk;
    assert.equal(request.headers.authorization, 'Bearer example-token');
    assert.equal(request.headers['x-madang'], '1');
    assert.equal(request.headers.origin, undefined);
    response.end(JSON.stringify(await chain.ask(request.url.split('/').at(-1), JSON.parse(text))));
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  t.after(() => server.close());
  const dir = folder(t);
  const config = join(dir, 'config.json');
  const write = madangUrl => writeFileSync(config, JSON.stringify({ madangUrl, madangTokenFile: 'token', stateDir: 'state' }));
  write(`http://127.0.0.1:${server.address().port}`);
  writeFileSync(join(dir, 'token'), 'example-token\n', { mode: 0o600 });
  const { spawn } = await import('node:child_process');
  const run = command => new Promise(done => {
    const child = spawn(process.execPath, [near('./madang-evidence.mjs'), '--config', config, command]);
    let text = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', chunk => { text += chunk; });
    child.on('close', code => done([code, text.trim()]));
  });
  assert.deepEqual(await run('init'), [0, 'initialized']);
  assert.deepEqual(await run('init'), [1, 'state_directory_exists']);
  assert.deepEqual(await run('run'), [0, 'last=2 signed=2']);
  write('http://madang.example.com');
  assert.deepEqual(await run('run'), [1, 'bad_madang_endpoint']);
});

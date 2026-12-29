// From extensions/: node test/manufacturing.mjs target/release/manufacturing_program platform/assets [01|09|11|20 ...]
import assert from 'node:assert/strict';
import {mkdirSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {randomUUID} from 'node:crypto';
import {launch} from '../platform/web/test/cdp.mjs';
import {hands} from '../platform/web/test/real/hands.mjs';

const target = resolve('target');
mkdirSync(target, {recursive: true});
process.env.TMPDIR = target;
const {start, work, run} = await import('../platform/crates/madang/tests/running.mjs');

const BOM = 'manufacturing.bom';
const WORK = 'manufacturing.work';
const TRANSFER = 'stock.transfer';
const ACCOUNT = 'account.move';

async function session(number, logins, check) {
  const password = randomUUID();
  const server = start(['--data', join(work, number, 'data'), '--demo'], {MADANG_ADMIN_PASSWORD: password});
  const pages = [];
  try {
    const address = await server.ready;
    const people = [];
    for (const [label, login] of logins) {
      const folder = join(work, number, label);
      const page = await launch(folder);
      pages.push(page);
      const person = Object.assign(hands(page, address, folder), {page});
      await person.open();
      await person.signIn(login, password);
      await person.shown('home');
      people.push(person);
    }
    await check(...people);
  } finally {
    await Promise.allSettled(pages.map(page => page.close()));
    server.child.kill('SIGTERM');
    await server.ended;
  }
}

async function order(actor) {
  await actor.visit(`list/${WORK}`);
  await actor.press('new');
  await actor.fill({name: '고무 패드 작업 지시', bom_id: '고무 패드 배합표'});
  await actor.save();
  return `form/${WORK}/${await actor.saved(WORK)}`;
}

async function review(actor, material = 6) {
  await actor.press('run_review_completion');
  const text = await actor.text('dialog[open]');
  assert.match(text, /고무 원료/);
  assert.match(text, new RegExp(`${material}\\s*kg`));
  assert.match(text, /고무 패드/);
  assert.match(text, /3\s*개/);
  assert.doesNotMatch(text, /원가|7,500/);
}

async function finish(actor) {
  await actor.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await actor.settled();
}

async function links(actor, selector, model) {
  const path = `form/${model}/`;
  return actor.page.js(`[...document.querySelectorAll(${JSON.stringify(selector + ' a')})]
    .map(a => a.getAttribute('href')?.replace(/^#\\//, ''))
    .filter(href => href?.startsWith(${JSON.stringify(path)}))`);
}

const transfers = actor => links(actor, 'madang-flow', TRANSFER);

const cases = {
  '01': () => session('01', [['maker', 'maker']], async maker => {
    await order(maker);
    await review(maker);
    await finish(maker);
    await maker.reads({state: '완료'});
    assert.equal((await transfers(maker)).length, 2);
  }),
  '09': () => session('09', [['first', 'maker'], ['second', 'maker']], async (first, second) => {
    const place = await order(first);
    await second.visit(place);
    await review(first);
    await review(second);
    await finish(first);
    const stored = await transfers(first);
    assert.equal(stored.length, 2);
    await finish(second);
    assert.match(await second.text('dialog[open]') ?? await second.toast() ?? '', /지금 상태|이미 완료/);
    await second.visit(`list/${WORK}`);
    await second.visit(place);
    await second.reads({state: '완료'});
    assert.deepEqual(await transfers(second), stored);
  }),
  '11': () => session('11', [['manager', 'factory_manager'], ['maker', 'maker']], async (manager, maker) => {
    await manager.visit(`list/${BOM}`);
    await manager.click('madang-table tr[data-id] td:not(:has(input))');
    await manager.press('edit');
    await manager.fill({material_qty: '13'});
    await manager.save();
    await manager.saved(BOM);
    const place = await order(maker);
    await review(maker, 13);
    await finish(maker);
    assert.match(await maker.text('dialog[open]') ?? await maker.toast() ?? '', /고무 원료.*1\s*kg.*모자랍니다/s);
    assert.equal((await transfers(maker)).length, 0);
    await maker.visit(`list/${WORK}`);
    await maker.visit(place);
    await maker.reads({state: '초안'});
    assert.deepEqual(await transfers(maker), []);
  }),
  '20': () => session('20', [['maker', 'maker'], ['reader', 'factory_reader']], async (maker, reader) => {
    const place = await order(maker);
    await review(maker);
    await finish(maker);
    await reader.visit(place);
    const movements = await transfers(reader);
    assert.equal(new Set(movements).size, 2);

    const evaluations = [];
    const journals = [];
    for (const movement of movements) {
      await reader.visit(movement);
      assert.deepEqual(await links(reader, 'madang-flow', WORK), [place]);
      const value = reader.at('value_ids');
      const text = await reader.text(value);
      assert.match(text, /7,500/);
      evaluations.push(text);
      const entries = await links(reader, value, ACCOUNT);
      assert.equal(entries.length, 1);
      journals.push(entries[0]);
      await reader.visit(entries[0]);
      await reader.reads({state: '전기됨'});
      assert.ok((await links(reader, reader.at('stock_value_ids'), TRANSFER)).includes(movement));

      await maker.visit(movement);
      assert.deepEqual(await links(maker, maker.at('value_ids'), ACCOUNT), []);
    }
    assert.equal(new Set(journals).size, 2);
    assert.ok(evaluations.some(text => text.includes('고무 원료')));
    assert.ok(evaluations.some(text => text.includes('고무 패드')));
  }),
};

const selected = process.argv.slice(4);
for (const number of selected) assert.ok(cases[number], `Unknown browser case ${number}`);
await run(selected.length ? Object.fromEntries(selected.map(number => [number, cases[number]])) : cases);

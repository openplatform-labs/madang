import test from 'node:test';
import assert from 'node:assert/strict';
import {merge, writes} from '../../src/host/merge.js';

const line = (id, qty, price, subtotal) => ({id, cells: {qty, price, subtotal}});

test('a form nobody touched takes the answer as it is', () => {
  const base = {draft: {note: 'a'}};
  assert.deepEqual(merge(base, structuredClone(base), {draft: {note: 'b'}}), {draft: {note: 'b'}});
});

test('later typing survives, recalculated cells still arrive', () => {
  const base = [line('1', '2', '100', '100'), line('2', '1', '50', '50')];
  const mine = [line('1', '2', '100', '100'), line('2', '1', '75', '50')];
  const theirs = [line('1', '2', '100', '200'), line('2', '1', '50', '50')];
  assert.deepEqual(merge(base, mine, theirs), [line('1', '2', '100', '200'), line('2', '1', '75', '50')]);
});

test('rows added, removed or moved meanwhile stay that way', () => {
  const [a, b, c] = ['a', 'b', 'c'].map(id => line(id, '1', '1', '1'));
  const added = line('new_1', '1', '0', '0');
  assert.deepEqual(merge([a, b], [a, added, b], [a, b]).map(r => r.id), ['a', 'new_1', 'b']);
  assert.deepEqual(merge([a, b], [added, a, b], [a, b]).map(r => r.id), ['new_1', 'a', 'b']);
  assert.deepEqual(merge([a, b, c], [a, c], [a, b, c]).map(r => r.id), ['a', 'c']);
  assert.deepEqual(merge([a, b, c], [c, a, b], [a, b, c]).map(r => r.id), ['c', 'a', 'b']);
});

test('a row the server adds or drops is respected', () => {
  const [a, b, tax] = ['a', 'b', 'tax'].map(id => line(id, '1', '1', '1'));
  const mine = [line('a', '9', '1', '1'), b];
  assert.deepEqual(merge([a, b], mine, [a, tax, b]).map(r => r.id), ['a', 'tax', 'b']);
  assert.deepEqual(merge([a, b], mine, [a]).map(r => r.cells.qty), ['9']);
});

test('a key the user cleared does not come back, and the server can add keys', () => {
  assert.deepEqual(merge({x: 1, y: 1}, {y: 1}, {x: 1, y: 1, z: 2}), {y: 1, z: 2});
});

test('writes lists only what differs, with escaped pointers', () => {
  assert.deepEqual(writes({a: {b: 1, c: 2}, d: [1]}, {a: {b: 1, c: 3}, d: [2]}), [['/a/c', 3], ['/d', [2]]]);
  assert.deepEqual(writes({'a/b': 1}, {'a/b': 2}), [['/a~1b', 2]]);
  assert.deepEqual(writes({a: 1}, {a: 1}), []);
});

import test from 'node:test';
import assert from 'node:assert/strict';
import {typedBy} from '../../src/kit/keys.js';
import {codeIn, isStrayCode} from '../../src/kit/scan.js';

const CODES = ['8801234567890', 'PCK-LBL', 'L2612-A', '120'];

test('a code is found where a number belongs, also behind a number', () => {
  const found = text => codeIn(text, CODES, true);
  assert.deepEqual(found('8801234567890'), {code: '8801234567890', before: ''});
  assert.deepEqual(found('pck-lbl'), {code: 'PCK-LBL', before: ''});
  assert.deepEqual(found('308801234567890'), {code: '8801234567890', before: '30'});
  assert.deepEqual(found('1.5L2612-A'), {code: 'L2612-A', before: '1.5'});
  assert.equal(found('XL2612-A'), undefined, 'another code that ends the same');
  assert.equal(found('120'), undefined, 'a quantity, although there is such a code');
  assert.equal(found(''), undefined);
});

test('among texts only the whole code counts', () => {
  assert.deepEqual(codeIn('120', CODES, false), {code: '120', before: ''});
  assert.equal(codeIn('N-PCK-LBL', CODES, false), undefined);
});

test('what nobody types as a quantity was scanned', () => {
  for (const code of ['8809999999999', 'LM26-009', '20260001']) assert.ok(isStrayCode(code), code);
  for (const typed of ['12', '1,200.5', '1200개', '1234567', '', '-3', 'ㅁㅁㅁㅁ']) assert.ok(!isStrayCode(typed), typed);
});

test('a key says what a scanner meant, also with a Korean keyboard on', () => {
  const key = (it, code, shiftKey = false) => typedBy({key: it, code, shiftKey});
  assert.equal(key('ㅔ', 'KeyP'), 'p'); // macOS
  assert.equal(key('Process', 'KeyP', true), 'P'); // Windows
  assert.equal(key('Process', 'Digit7'), '7');
  assert.equal(key('Process', 'Minus'), '-');
  assert.equal(key('Process', 'Minus', true), '_');
  assert.equal(key('q', 'KeyA'), 'q', 'a French keyboard');
  for (const other of [key('Tab', 'Tab'), key('ArrowUp', 'ArrowUp'), key('Process', ''), key('Process', 'Digit7', true)]) assert.equal(other, undefined);
});

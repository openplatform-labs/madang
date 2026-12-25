import test from 'node:test';
import assert from 'node:assert/strict';
import {groupDigits, readDecimal} from '../../src/kit/decimal.js';

test('grouping keeps every digit, however long', () => {
  assert.equal(groupDigits('1234567.50'), '1,234,567.50');
  assert.equal(groupDigits('-999'), '-999');
  assert.deepEqual(['103.5', '0', '-1000.25', '12.345', '', '-'].map(t => groupDigits(t, 2)), ['103.50', '0.00', '-1,000.25', '12.345', '', '-']);
  assert.equal(groupDigits('-1000'), '-1,000');
  assert.equal(groupDigits('9007199254740993.000001'), '9,007,199,254,740,993.000001');
  assert.equal(groupDigits(''), '');
  assert.equal(groupDigits('12abc'), '12abc');
});

test('typed numbers become canonical decimals', () => {
  const cases = [['1,234.50', '1234.5'], ['₩ 3,000', '3000'], ['１２３', '123'], ['.5', '0.5'], ['5.', '5'], ['007', '7'], ['-0.00', '0'], ['−3', '-3'], ['', '']];
  for (const [typed, value] of cases) assert.deepEqual(readDecimal(typed, 2), {value}, typed);
});

test('unreadable numbers keep the typed text and say why', () => {
  assert.deepEqual(readDecimal('12개', 2), {value: '12개', error: '숫자를 입력하십시오.'});
  assert.equal(readDecimal('-', 2).error, '숫자를 입력하십시오.');
  assert.equal(readDecimal('1.234', 2).error, '소수 2자리까지 입력할 수 있습니다.');
  assert.equal(readDecimal('1.5', 0).error, '소수는 입력할 수 없습니다.');
  assert.deepEqual(readDecimal('1.500', 1), {value: '1.5'});
});

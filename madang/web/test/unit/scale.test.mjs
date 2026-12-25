import assert from 'node:assert/strict';
import {test} from 'node:test';
import {fit, namesBelow, textWidth} from '../../src/kit/scale.js';

test('a name below a chart keeps its beginning when there is no room for all of it', () => {
  assert.equal(fit('라벨 프린터', 200), '라벨 프린터');
  const cut = fit('[PCK-LBL] 감열 라벨 100×150mm 500매', 90);
  assert.match(cut, /^\[PCK-LBL\].*…$/);
  assert.ok(textWidth(cut) <= 90);
  assert.equal(fit('라벨', 3), '…');
});

test('names below a plot stand in two lines, or not at all if one of them would touch the next', () => {
  assert.deepEqual(namesBelow(['라벨 프린터', '용지'], 50), [['라벨', '프린터'], ['용지']]);
  assert.deepEqual(namesBelow(['라벨 프린터', '용지'], 80), [['라벨 프린터'], ['용지']]);
  assert.equal(namesBelow(['라벨프린터', '용지'], 50), undefined);
});

test('the year of a period stands only where a new one begins', () => {
  const months = ['2025년 11월', '2025년 12월', '2026년 1월', '2026년 2월'];
  assert.deepEqual(namesBelow(months, 26), [['11월', '2025년'], ['12월', ''], ['1월', '2026년'], ['2월', '']]);
  assert.equal(namesBelow(['2024년 3월', '2025년 3월', '2026년 3월'], 26), undefined, 'the years would touch');
  assert.deepEqual(namesBelow(['2024년 3월', '2025년 3월'], 200), [['2024년 3월'], ['2025년 3월']]);
});

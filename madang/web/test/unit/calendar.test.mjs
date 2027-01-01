import assert from 'node:assert/strict';
import {test} from 'node:test';
import {dayName, dayNumber, dayText, frame, headings, linkPath, monthLater, monthOf, movedDays, scaleFor, weeksOf, weekends} from '../../src/kit/calendar.js';

test('a day is a number that no time zone moves', () => {
  assert.equal(dayNumber('1970-01-01'), 0);
  assert.equal(dayNumber('2027-01-01') - dayNumber('2026-12-31'), 1);
  // The clocks of many countries change on these days.
  assert.equal(dayNumber('2026-03-30') - dayNumber('2026-03-28'), 2);
  assert.equal(dayNumber('2028-03-01') - dayNumber('2028-02-28'), 2);
  for (const wrong of ['', undefined, '2026-13-01', '24.12.2026']) assert.equal(dayNumber(wrong), undefined);
});

test('the scale follows the length of the period', () => {
  assert.deepEqual([1, 45, 46, 270, 271, 730].map(scaleFor), ['day', 'day', 'week', 'week', 'month', 'month']);
  const {first, last} = frame(100, 110, 'day');
  assert.ok(first < 100 && last > 110);
});

test('the headings cover every day once', () => {
  const first = dayNumber('2026-12-28'), last = dayNumber('2027-02-03');
  for (const scale of ['day', 'week', 'month']) {
    const {upper, lower} = headings(first, last, scale);
    assert.equal(upper.reduce((sum, name) => sum + name.days, 0), last - first + 1, scale);
    assert.ok(lower.length, scale);
  }
  assert.deepEqual(headings(first, last, 'week').upper.map(name => name.text), ['2026년 12월', '2027년 1월', '2027년 2월']);
  assert.deepEqual(headings(first, last, 'week').lower.map(name => name.text), ['28', '4', '11', '18', '25', '1']);
  assert.deepEqual(headings(first, last, 'month').lower.map(name => name.text), ['12월', '1월', '2월']);
});

test('Saturdays and Sundays are off', () => {
  const monday = dayNumber('2026-12-28');
  assert.deepEqual(weekends(monday, monday + 6), [monday + 5, monday + 6]);
});

test('a link goes straight where there is room, and around where there is none', () => {
  assert.equal(linkPath(10, 17, 60, 51, 34), 'M10 17H16V51H60');
  assert.equal(linkPath(50, 17, 40, 51, 34), 'M50 17H56V34H34V51H40');
  assert.equal(linkPath(50, 51, 40, 17, 34), 'M50 51H56V34H34V17H40');
});

test('a month is whole weeks from Sunday', () => {
  for (let month = 2026 * 12; month < 2029 * 12; month++) {
    const days = weeksOf(month).flat(), own = days.filter(day => monthOf(day) === month);
    assert.equal(days.length % 7, 0);
    assert.ok(days.every((day, i) => i === 0 || day === days[i - 1] + 1));
    assert.equal(new Date(days[0] * 864e5).getUTCDay(), 0);
    assert.equal(own.length, new Date(Date.UTC(Math.floor(month / 12), month % 12 + 1, 0)).getUTCDate());
  }
});

test('the same date in another month is its last day at most', () => {
  const later = (text, months) => dayText(monthLater(dayNumber(text), months));
  assert.equal(later('2026-12-31', 2), '2027-02-28');
  assert.equal(later('2028-01-31', 1), '2028-02-29');
  assert.equal(later('2027-01-15', -1), '2026-12-15');
  assert.equal(dayName(dayNumber('2026-12-24')), '12월 24일 (목)');
});

test('days are moved together or at one end, and never pass each other', () => {
  const both = {start: '2026-12-30', end: '2027-01-02'};
  assert.deepEqual(movedDays(both, 3), {start: '2027-01-02', end: '2027-01-05'});
  assert.deepEqual(movedDays(both, 9, 'start'), {start: '2027-01-02', end: '2027-01-02'});
  assert.deepEqual(movedDays(both, -9, 'end'), {start: '2026-12-30', end: '2026-12-30'});
  assert.deepEqual(movedDays({start: '', end: '2027-01-02'}, -2), {start: '', end: '2026-12-31'});
  assert.deepEqual(movedDays({start: '', end: ''}, 4), {start: '', end: ''});
});

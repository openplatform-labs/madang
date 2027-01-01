// A schedule and a calendar whose records are moved in time.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {OVERFLOW} from '../overflow.mjs';
import {frames, openMadang} from './madang-browser.mjs';

/** A server that writes what it is told, or refuses everything. */
async function show(t, name, {refuses = false} = {}) {
  const moved = [];
  const session = await openMadang(t, {location: 'gallery/' + name, setup(app) {
    app.days_move = context => { moved.push(context); return [app.notice(refuses ? 'bad' : 'good', refuses ? '옮길 수 없습니다.' : '옮겼습니다.')]; };
    app.list_open = context => { moved.push({opened: context.id}); return [app.notice('good', '열었습니다.')]; };
  }});
  await session.page.wait("document.querySelector(':is(madang-gantt,madang-calendar) :is(.gantt-plot,.calendar-month,.calendar-days,.empty)')");
  const until = async many => { for (let i = 0; moved.length < many && i < 100; i++) await session.page.sleep(20); };
  return {...session, moved, until};
}
const middle = (page, selector) => page.js(`(()=>{const e=document.querySelector(${JSON.stringify(selector)});e.scrollIntoView({block:'center',inline:'nearest'});
  const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
const spot = (page, selector) => page.js(`(()=>{const r=document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
const mouse = (page, type, [x, y]) => page.send('Input.dispatchMouseEvent', {type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1});
/** Both must be in sight before one of them is measured. */
const between = async (page, from, to) => { await middle(page, to); return [await spot(page, from), await spot(page, to)]; };
async function drag(page, from, to) {
  await mouse(page, 'mousePressed', from);
  for (const part of [.3, .7, 1]) await mouse(page, 'mouseMoved', [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part]);
  await page.sleep(60);
  await mouse(page, 'mouseReleased', to);
}
/** The answer is there. The page first has to draw that it waits. */
const answered = async page => { await frames(page); await page.wait(`document.querySelector('.days-split').getAttribute('aria-busy')==='false'`); };
const days = ({id, fromStart, fromEnd, start, end}) => [id, fromStart, fromEnd, start, end];

test('calendar: each record stands on its day, and what has none beside the month', async t => {
  const {page, clean} = await show(t, 'Calendar');
  assert.equal(await page.js(`document.querySelector('.calendar-turn h2').textContent`), '2026년 12월');
  assert.deepEqual(await page.js(`[...document.querySelectorAll('[data-day="2026-12-24"] .calendar-item strong')].map(e=>e.textContent)`), ['자재 발주', '용접 지그 제작']);
  assert.match(await page.js(`document.querySelector('.days-count').textContent`), /전체 6건 · 이 달 4건 · 마감일 없음 1건/);
  assert.match(await page.js(`document.querySelector('.days-aside').textContent`), /교육 자료/);
  await page.click('[data-turn="after"]');
  await page.wait(`document.querySelector('[data-day="2027-01-20"] .calendar-item')?.textContent.includes('설치')`);
  assert.match(await page.js(`document.querySelector('.days-count').textContent`), /이 달 1건/);
  await page.click('[data-turn="today"]');
  await page.wait(`document.querySelector('.calendar-turn h2').textContent==='2026년 12월'`);
  await clean();
});

test('calendar: a pointer moves a record to another day, and away from every day', async t => {
  const {page, moved, until, clean} = await show(t, 'Calendar');
  await drag(page, ...await between(page, '[data-id="2"]', '[data-day="2026-12-29"]'));
  await until(1);
  await answered(page);
  await drag(page, ...await between(page, '[data-id="6"]', '[data-day="2026-12-30"]'));
  await until(2);
  await answered(page);
  await drag(page, ...await between(page, '[data-id="4"]', '.days-aside h3'));
  await until(3);
  assert.deepEqual(moved.map(days), [['2', '', '2026-12-24', '', '2026-12-29'], ['6', '', '', '', '2026-12-30'], ['4', '', '2026-12-31', '', '']]);
  await clean();
});

test('calendar: what may not be moved stays, and a refused move goes back', async t => {
  const {page, moved, until, clean} = await show(t, 'Calendar', {refuses: true});
  await drag(page, ...await between(page, '[data-id="1"]', '[data-day="2026-12-29"]'));
  await page.js(`document.querySelector('[data-id="1"]').focus()`);
  await page.key(' ');
  await page.wait(`document.querySelector('madang-calendar [role=status]').textContent.includes('옮길 수 없습니다')`);
  assert.equal(await page.js(`document.querySelector('[data-id="1"]').parentElement.querySelectorAll('.days-move').length`), 0);
  assert.equal(moved.filter(it => it.end !== undefined).length, 0);
  await drag(page, ...await between(page, '[data-id="2"]', '[data-day="2026-12-29"]'));
  await until(1);
  await page.wait(`!!document.querySelector('[data-day="2026-12-24"] [data-id="2"]')&&document.querySelector('madang-calendar [role=status]').textContent.includes('돌렸습니다')`);
  await clean();
});

test('calendar: the keyboard carries a record over the days and the months', async t => {
  const {page, moved, until, clean} = await show(t, 'Calendar');
  await page.js(`document.querySelector('[data-id="4"]').focus()`);
  await page.key(' '); await page.key('ArrowRight');
  await page.wait(`!!document.querySelector('[data-day="2027-01-01"] [data-id="4"]')&&document.activeElement.dataset.id==='4'`);
  await page.key('Escape');
  await page.wait(`!document.querySelector('[data-held]')`);
  assert.equal(moved.length, 0);
  await page.click('[data-turn="today"]');
  await page.js(`document.querySelector('[data-id="4"]').focus()`);
  await page.key(' ');
  for (const key of ['ArrowUp', 'PageDown', 'PageDown']) {
    await page.key(key);
    await page.wait(`document.activeElement.dataset.id==='4'`);
  }
  await page.key('Enter');
  await until(1);
  assert.deepEqual(moved.map(days), [['4', '', '2026-12-31', '', '2027-02-24']]);
  await clean();
});

test('calendar: a day is chosen in a field, also on a telephone', async t => {
  const {page, moved, until, clean} = await show(t, 'Calendar');
  await page.size(390, 844);
  await page.wait("document.querySelector('.calendar-days')");
  assert.deepEqual(await page.js(`[...document.querySelectorAll('.calendar-days [data-id]')].map(e=>e.dataset.id)`), ['1', '2', '3', '4']);
  assert.deepEqual(await page.js(OVERFLOW), '');
  await page.click('.days-aside .days-move');
  await page.wait(`document.querySelector('.day-choice:popover-open input')===document.activeElement`);
  await page.js(`(()=>{const e=document.querySelector('.day-choice input');e.value='2027-01-05'})()`);
  await page.click('.day-choice [data-kind="primary"]');
  await until(1);
  assert.deepEqual(moved.map(days), [['6', '', '', '', '2027-01-05']]);
  await clean();
});

test('gantt: a bar, its ends and the days of a line are moved', async t => {
  const {page, moved, until, clean} = await show(t, 'GanttMoves');
  const day = await page.js(`Number(document.querySelector('[data-bar="1"] .gantt-bar').getAttribute('width'))/5`);
  const still = () => answered(page);
  const by = async (selector, many) => { const [x, y] = await middle(page, selector); await drag(page, [x, y], [x + many * day, y]); };
  await by('[data-bar="1"] .gantt-bar', 3); await until(1); await still();
  await by('[data-bar="1"] [data-end="end"]', 2); await until(2); await still();
  // The names stand over what is left of today.
  await page.js(`document.querySelector('.gantt-scroll').scrollLeft=0`);
  await by('[data-bar="1"] [data-end="start"]', 9); await until(3); await still();
  // One of both days is one day, and stays the only one.
  await by('[data-bar="2"] .gantt-bar', -2); await until(4); await still();
  await by('[data-bar="3"] .gantt-bar', 4);
  assert.deepEqual(moved.map(days), [
    ['1', '2026-12-14', '2026-12-18', '2026-12-17', '2026-12-21'], ['1', '2026-12-14', '2026-12-18', '2026-12-14', '2026-12-20'],
    ['1', '2026-12-14', '2026-12-18', '2026-12-18', '2026-12-18'], ['2', '', '2026-12-24', '', '2026-12-22']]);
  await clean();
});

test('gantt: what has no day stands beside it, and the keyboard moves a line', async t => {
  const {page, moved, until, clean} = await show(t, 'GanttMoves');
  assert.match(await page.js(`document.querySelector('.days-count').textContent`), /전체 4건 · 날짜 없음 1건/);
  assert.match(await page.js(`document.querySelector('.days-aside').textContent`), /교육 자료.*다른 설비 · 이도윤/s);
  assert.equal(await page.js(`document.querySelectorAll('.gantt-names [data-name]').length`), 3);
  await page.js(`document.querySelector('[data-name="1"]').focus()`);
  await page.key(' '); await page.key('ArrowRight'); await page.key('ArrowRight'); await page.key('Escape');
  assert.equal(moved.length, 0);
  await page.key(' '); await page.key('ArrowLeft'); await page.key(' ');
  await until(1);
  assert.deepEqual(days(moved[0]), ['1', '2026-12-14', '2026-12-18', '2026-12-13', '2026-12-17']);
  await answered(page);
  await page.click('.days-aside .days-move');
  await page.wait(`document.querySelectorAll('.day-choice:popover-open input').length===2`);
  await page.js(`(()=>{const [a,b]=document.querySelectorAll('.day-choice input');a.value='2026-12-20';b.value='2026-12-21'})()`);
  await page.click('.day-choice [data-kind="primary"]');
  await until(2);
  assert.deepEqual(days(moved[1]), ['4', '', '', '2026-12-20', '2026-12-21']);
  await clean();
});

for (const name of ['GanttThousand', 'CalendarThousand'])
  test(`${name}: a thousand are there soon and can be turned`, async t => {
    const {page, clean} = await show(t, 'Calendar');
    const shown = name === 'GanttThousand' ? '.gantt-plot' : '.calendar-month [data-id="2"],.calendar-more';
    const ms = await page.js(`(async()=>{const from=performance.now();location.hash='#/gallery/${name}';
      while(!document.querySelector('main')?.dataset.location?.endsWith('${name}')||!document.querySelector('${shown}')) await new Promise(requestAnimationFrame);
      await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));return performance.now()-from})()`);
    console.log(name, Math.round(ms), 'ms');
    assert.ok(ms < 4000, `${ms} ms`);
    assert.match(await page.js(`document.querySelector('.days-count').textContent`), /전체 1000건/);
    await clean();
  });

for (const name of ['Calendar', 'CalendarLong', 'CalendarUndated', 'CalendarEmpty', 'GanttMoves'])
  test(`${name}: fits every width`, async t => {
    const {page, clean} = await show(t, name);
    for (const scheme of ['light', 'dark']) {
      await page.scheme(scheme);
      for (const width of [1440, 1024, 768, 390]) {
        await page.size(width, 860);
        await page.sleep(80);
        assert.deepEqual(await page.js(OVERFLOW), '', `${scheme} ${width}`);
        assert.ok(await page.js('document.documentElement.scrollWidth<=innerWidth'), `${scheme} ${width}`);
      }
    }
    await clean();
  });

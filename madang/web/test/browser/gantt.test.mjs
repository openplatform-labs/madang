import assert from 'node:assert/strict';
import {test} from 'node:test';
import {OVERFLOW} from '../overflow.mjs';
import {openMadang} from './madang-browser.mjs';

const opened = [];
async function show(t, name = 'Gantt') {
  opened.length = 0;
  const session = await openMadang(t, {location: 'gallery/' + name, setup(app) {
    app.list_open = context => { opened.push(context.id); return [app.notice('good', '줄을 열었습니다.')]; };
  }});
  await session.page.wait("document.querySelector('madang-gantt :is(.gantt-plot,.empty)')");
  return session;
}
const bar = id => `document.querySelector('[data-bar="${id}"] .gantt-bar')`;
const number = (page, id, name) => page.js(`Number(${bar(id)}.getAttribute('${name}'))`);

test('gantt: the bars stand where their days are', async t => {
  const {page, clean} = await show(t);
  // 11 days from December 1, and the next one starts right where they end.
  const [x, width, next] = [await number(page, 1, 'x'), await number(page, 1, 'width'), await number(page, 3, 'x')];
  assert.ok(Math.abs(x + width - next) < .1, `${x} + ${width} = ${next}`);
  const day = width / 11;
  assert.ok(Math.abs(await number(page, 5, 'x') - x - 50 * day) < .1);
  assert.ok(Math.abs(await page.js(`Number(document.querySelector('.gantt-plot .gantt-today').getAttribute('x1'))`) - x - 23.5 * day) < .1);
  // Sixty percent of it is done, and that it is late stands there in words.
  assert.ok(Math.abs(await page.js(`Number(document.querySelector('[data-bar="3"] .gantt-done').getAttribute('width'))`) - 11 * day * .6) < .1);
  assert.equal(await page.js(`document.querySelector('[data-bar="3"] text').textContent`), '늦음 · 60%');
  assert.ok(await page.js(`!!document.querySelector('[data-bar="2"] .gantt-sum') && !!document.querySelector('[data-bar="5"] .gantt-pin')`));
  assert.ok(await page.js(`!document.querySelector('[data-bar="6"]') && document.querySelector('[data-row="5"]').textContent.includes('날짜 없음')`));
  await clean();
});

test('gantt: the keyboard goes from line to line, shows what is linked and opens', async t => {
  const {page, clean} = await show(t);
  await page.js(`document.querySelector('[data-row="0"]').focus()`);
  await page.key('ArrowDown'); await page.key('ArrowDown');
  assert.equal(await page.js(`document.activeElement.dataset.row`), '2');
  await page.wait(`[...document.querySelectorAll('.gantt-way[data-on]')].map(way=>way.dataset.link).join()==='1 3,3 4'`);
  assert.match(await page.js(`document.activeElement.textContent`), /자재.*늦음.*먼저 끝나야 하는 일: 설계/s);
  await page.wait(`document.activeElement.tabIndex===0&&document.querySelectorAll('.gantt-name[tabindex="0"]').length===1`);
  await page.key('End');
  assert.equal(await page.js(`document.activeElement.dataset.row`), '5');
  await page.key('Home');
  await page.key('Enter');
  await page.wait(`document.querySelector('.shell-notice')?.textContent.includes('줄을 열었습니다')`);
  assert.deepEqual(opened, ['1']);
  await clean();
});

test('gantt: the days are drawn closer or wider, and the names stay in sight', async t => {
  const {page, clean} = await show(t, 'GanttYear');
  const pressed = () => page.js(`document.querySelector('[data-scale][aria-pressed="true"]').dataset.scale`);
  assert.equal(await pressed(), 'month');
  const before = await number(page, 1, 'width');
  await page.click('[data-scale="day"]');
  await page.wait(`document.querySelector('[data-scale="day"][aria-pressed="true"]')`);
  assert.ok(await number(page, 1, 'width') > before * 3);
  // Today is in sight.
  await page.wait(`(()=>{const line=document.querySelector('.gantt-plot .gantt-today').getBoundingClientRect(),box=document.querySelector('.gantt-scroll').getBoundingClientRect();return line.x>box.x&&line.x<box.right})()`);
  await page.js(`document.querySelector('.gantt-scroll').scrollTo(900,300)`);
  assert.ok(await page.js(`(()=>{const box=document.querySelector('.gantt-scroll').getBoundingClientRect(),
    names=document.querySelector('.gantt-names').getBoundingClientRect(),head=document.querySelector('.gantt-head').getBoundingClientRect();
    return Math.abs(names.x-box.x)<3&&Math.abs(head.y-box.y)<3})()`));
  await clean();
});

test('gantt: the table says the same', async t => {
  const {page, clean} = await show(t);
  await page.click('[data-as-table]');
  await page.wait("document.querySelector('.gantt-table')");
  const cells = await page.js(`[...document.querySelectorAll('.gantt-table tr[data-id]')].map(row=>[...row.children].map(cell=>cell.textContent.trim()))`);
  assert.deepEqual(cells[2], ['자재', '2026-12-12', '2026-12-22', '60%', '늦음', '설계']);
  assert.deepEqual(cells[4].slice(0, 3), ['설치', '2027-01-20 (고정)', '2027-02-05']);
  assert.deepEqual(cells[5].slice(0, 2), ['경비', '날짜 없음']);
  await page.click('[data-as-table]');
  await page.wait("document.querySelector('.gantt-plot')");
  await clean();
});

for (const name of ['Gantt', 'GanttYear', 'GanttUndated', 'GanttDay', 'GanttEmpty'])
  test(`gantt: ${name} stays inside a narrow screen`, async t => {
    const {page, clean} = await show(t, name);
    await page.size(390, 844);
    await page.js(`new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)))`);
    assert.equal(await page.js(OVERFLOW), '');
    await clean();
  });

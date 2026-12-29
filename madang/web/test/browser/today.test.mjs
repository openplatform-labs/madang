import assert from 'node:assert/strict';
import { test } from 'node:test';
import { create } from '../fixtures/messages.mjs';
import { openMadang, checkResponsive } from './madang-browser.mjs';

test('today prioritizes queues and keeps command search keyboard operable', {timeout:65000}, async t => {
  const screen = await openMadang(t);
  const {page} = screen;
  await page.wait("document.querySelector('.today-work .work-queue li')");
  assert.equal(await page.js("document.querySelector('main h1').textContent.trim()"),'오늘');
  assert.ok(await page.js(`Boolean(document.querySelector('.today-work').compareDocumentPosition(document.querySelector('.today-stats')) &
    Node.DOCUMENT_POSITION_FOLLOWING)`));
  assert.ok(await page.js("[...document.querySelectorAll('.work-queue li')].filter(row => row.getBoundingClientRect().bottom <= 900).length >= 4"));
  assert.ok(await page.js("document.querySelector('.today-stats svg polyline')"));
  await checkResponsive(page,'.today-head, .today-work, .today-stats, .today-layout .section-grid, .work-queue, .stat-tile, .queue-idle','.work-info, .work-meta, .stat-tile h3');
  const rail = await page.js(`(() => {
    const stats = document.querySelector('.today-stats');
    const grid = stats.querySelector('.section-grid');
    const tiles = [...grid.querySelectorAll('.stat-tile')];
    return { fits: grid.getBoundingClientRect().right <= stats.getBoundingClientRect().right + 1,
      columns: getComputedStyle(grid).gridTemplateColumns.split(' ').length,
      distinctRows: new Set(tiles.map(tile => tile.getBoundingClientRect().top)).size, tiles: tiles.length };
  })()`);
  assert.deepEqual(rail,{fits:true,columns:1,distinctRows:4,tiles:4});
  await page.click('.work-queue li button');
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('처리했습니다')");
  assert.equal(screen.actions('record.action').at(-1).context.action,'confirm');
  await page.key('/');
  await page.wait("document.querySelector('.command cds-ng-search').shadowRoot.activeElement?.matches('input')");
  await page.type('새 견적');
  await page.wait("document.querySelector('#command-results [role=option]')");
  await page.key('ArrowDown');
  assert.ok(await page.js("document.querySelector('.command cds-ng-search').shadowRoot.querySelector('input').getAttribute('aria-activedescendant')"));
  await page.key('Enter');
  await page.wait("document.querySelector('.editable-lines')");
  assert.ok(screen.actions('command.run').length);
  await screen.clean();
});

test('admin today lets grouped statistics use the full content when there are no queues', {timeout:65000}, async t => {
  const screen = await openMadang(t,{admin:true,setup(app) {
    const start = app.start.bind(app);
    app.start = () => {
      const [shell] = start();
      return [shell,create('main',[
        {id:'root',component:'Column',children:['head','stats']},
        {id:'head',component:'PageHeader',title:'오늘'},
        {id:'stats',component:'Section',columns:4,children:['approvals','conflicts']},
        {id:'approvals',component:'StatTile',label:'승인할 동기화',value:'1건',location:'list/hr.sync'},
        {id:'conflicts',component:'StatTile',label:'동기화에서 정할 사람',value:'8명',location:'list/hr.sync'},
      ],{})];
    };
  }});
  const {page} = screen;
  await page.wait("document.querySelectorAll('.today-stats .stat-tile').length === 2");
  assert.ok(await page.js(`(() => {
    const head = document.querySelector('.today-head').getBoundingClientRect();
    const grid = document.querySelector('.today-stats .section-grid').getBoundingClientRect();
    return !document.querySelector('.today-work') && Math.abs(head.left - grid.left) <= 1 &&
      Math.abs(head.right - grid.right) <= 1 && grid.width > 900;
  })()`));
  await checkResponsive(page,'.today-head, .today-stats, .section-grid, .stat-tile','.stat-tile h3');
  await screen.clean();
});

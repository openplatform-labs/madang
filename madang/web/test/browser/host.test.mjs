import assert from 'node:assert/strict';
import {test} from 'node:test';
import {at, create} from '../fixtures/messages.mjs';
import {session} from '../open.mjs';
import {OVERFLOW} from '../overflow.mjs';

const s = session();
const NET = /ERR_|Failed to load resource/;

test('signs in, clears the password, and reports a wrong one', async () => {
  await s.visit('home', {signedIn: false});
  const {page} = s;
  assert.ok(await s.focused('[name="login"]'));
  await page.key('Enter');
  assert.equal(await s.text('.m-login .m-error'), '계정을 입력하십시오.');
  await page.type('admin');
  await page.key('Tab');
  await page.type('nope');
  await page.key('Enter');
  await page.wait(`document.querySelector('.m-login .m-error').textContent.includes('맞지 않습니다')`);
  await s.settled();
  assert.equal(await s.value('[name="password"]'), '');
  assert.ok(await s.focused('[name="password"]'));
  await page.type('madang');
  await page.key('Enter');
  await s.shown('home');
  assert.equal(await page.js(`location.hash`), '#/home');
  assert.ok(!JSON.stringify(s.mock.requests.at(-1).metadata).includes('madang"'), 'the password is only in the action');
  s.clean();
});

test('a deep link survives the login', async () => {
  await s.visit('form/sale.order/12', {signedIn: false});
  await s.page.type('admin');
  await s.page.key('Tab');
  await s.page.type('madang');
  await s.page.key('Enter');
  await s.shown('form/sale.order/12');
  assert.match(await s.text('m-page-header h1'), /S00012/);
  s.clean();
});

test('history: back and forward reopen screens, a document title follows', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.click('tr[data-id="12"] .m-type-date');
  await s.shown('form/sale.order/12');
  assert.equal(await page.js('document.title'), '12 - 마당');
  assert.ok(await s.focused('h1'), 'focus starts at the heading of the new screen');
  await page.js('history.back()');
  await s.shown('list/sale.order');
  await page.js('history.forward()');
  await s.shown('form/sale.order/12');
  await page.click('.m-crumbs a');
  await s.shown('list/sale.order');
  assert.equal(s.sent('nav.open').at(-1).context.location, 'list/sale.order');
  s.clean();
});

test('the home screen is read again when somebody comes back to it, and only that one', async () => {
  const back = `document.dispatchEvent(new Event('visibilitychange'))`;
  await s.visit('home');
  const opened = s.sent('nav.open').length;
  await s.page.js(back);
  await s.page.sleep(50);
  await s.settled();
  assert.equal(s.sent('nav.open').length, opened + 1);
  assert.equal(await s.page.js(`document.querySelector('m-app-shell').p.location`), 'home');
  await s.page.click('.m-rail a[href^="#/list/"]');
  await s.settled();
  const listed = s.sent('nav.open').length;
  await s.page.js(back);
  await s.page.sleep(50);
  assert.equal(s.sent('nav.open').length, listed);
  s.clean();
});

test('leaving a changed form asks first; staying keeps the address and the text', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.click('[data-a2ui-id="new"] button');
  await s.shown('form/sale.order/new');
  await page.click('m-input-field[data-a2ui-id="note"] textarea');
  await page.type('후문');
  await page.click('.m-stage[href="#/home"]');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.key('Escape');
  await page.wait(`!document.querySelector('dialog[open]')`);
  assert.equal(await s.model('/draft/note'), '후문');
  await page.js('history.back()');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.js(`[...document.querySelectorAll('dialog[open] button')].find(b => b.textContent.includes('계속')).click()`);
  await page.wait(`location.hash === '#/form/sale.order/new'`);
  assert.equal(await s.value('m-input-field[data-a2ui-id="note"] textarea'), '후문');
  await page.click('.m-stage[href="#/home"]');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.click('dialog[open] .m-button-danger-solid');
  await s.shown('home');
  s.clean();
});

test('another address takes a question and the menus of the old screen away', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  await page.click('tr[data-id="12"] .m-type-date');
  await s.shown('form/sale.order/12');
  await page.click('.m-more > button');
  await page.click('.m-more-menu .m-button-danger');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.js('history.back()');
  await s.shown('list/sale.order');
  assert.equal(await s.count('dialog[open]'), 0);
  assert.equal(s.sent('record.action').length, 0, 'the question was not answered with yes');

  await page.click('.m-user-button');
  await page.wait(`document.querySelector('.m-user-menu')`);
  await page.js('history.forward()');
  await s.shown('form/sale.order/12');
  assert.equal(await s.count('.m-user-menu'), 0);
  s.clean();
});

test('going back twice from a changed form asks once and stays in place', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  await page.click('.m-crumbs a');
  await s.shown('list/sale.order');
  await page.click('[data-a2ui-id="new"] button');
  await s.shown('form/sale.order/new');
  await page.click('m-input-field[data-a2ui-id="note"] textarea');
  await page.type('후문');
  await page.js('history.back()');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.js('history.back()');
  await page.sleep(150);
  assert.equal(await s.count('dialog[open]'), 1);
  await page.key('Escape');
  await page.wait(`location.hash === '#/form/sale.order/new'`);
  assert.equal(await s.value('m-input-field[data-a2ui-id="note"] textarea'), '후문');
  await page.js('history.back()');
  await page.wait(`document.querySelector('dialog[open]')`);
  await page.click('dialog[open] .m-button-danger-solid');
  await s.shown('list/sale.order');
  s.clean();
});

test('a lost answer is retried with the same request id and acts once', async () => {
  await s.visit('form/sale.order/12');
  s.mock.failures.push('drop');
  await s.page.click('[data-a2ui-id="confirm"] button');
  await s.page.wait(`document.querySelector('.m-toast')?.textContent.includes('S00012')`, 6000);
  assert.equal(s.mock.app.confirmed, 1);
  const rids = s.mock.requests.slice(-2).map(r => r.metadata.rid);
  assert.equal(rids[0], rids[1]);
  s.clean(NET);
});

test('a server error keeps the typed text and offers to try again', async () => {
  await s.visit('form/sale.order/new');
  const {page} = s;
  await page.click('m-input-field[data-a2ui-id="note"] textarea');
  await page.type('지우면 안 되는 메모');
  s.mock.failures.push(500);
  await page.click('[data-a2ui-id="save"] button');
  await page.wait(`document.querySelector('.m-connection')`);
  assert.equal(await s.value('m-input-field[data-a2ui-id="note"] textarea'), '지우면 안 되는 메모');
  await page.click('[data-retry]');
  await page.wait(`document.querySelector('m-notice .m-notice-box')`);
  assert.equal(await s.count('.m-connection'), 0);
  assert.equal(await s.value('m-input-field[data-a2ui-id="note"] textarea'), '지우면 안 되는 메모');
  assert.ok(await s.focused('m-record-picker input'), 'focus goes to the first wrong field');
  s.clean(NET);
});

/** Names what lies over the buttons and totals of a form, and where a notice leaves the top bar. */
const COVERED = `(() => {
  const box = selector => document.querySelector(selector).getBoundingClientRect();
  const [bar, toast] = [box('.m-top'), box('.m-toast')];
  const outside = toast.top < bar.top || toast.bottom > bar.bottom || toast.left < 0 || toast.right > innerWidth ? ['the notice leaves the bar'] : [];
  const needed = [...document.querySelectorAll('.m-actions button, .m-totals dd, .m-rail-button')].filter(e => e.getClientRects().length);
  const under = needed.filter(e => { const b = e.getBoundingClientRect(); const top = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2); return b.bottom < innerHeight && b.top > bar.bottom && !e.contains(top); });
  return [...outside, ...under.map(e => e.textContent.trim())];
})()`;

test('a notice covers nothing that is needed next', async () => {
  const {page} = s;
  for (const width of [1280, 360]) {
    await page.size(width, 700);
    await s.visit('form/sale.order/12');
    await page.js(`scrollTo(0, document.body.scrollHeight)`);
    await page.js(`document.querySelector('[data-a2ui-id="confirm"] button').click()`);
    await page.wait(`document.querySelector('.m-toast')`);
    await s.settled();
    assert.deepEqual(await page.js(COVERED), [], `${width}`);
    assert.equal(await page.js(OVERFLOW), '');
    // The command line is still there for whoever wants to go on.
    await page.click('.m-command-box');
    assert.ok(await s.focused('.m-command input'));
    assert.ok(await page.js(`document.querySelector('.m-command input').offsetWidth > 120`), `${width}`);
    s.clean();
  }
  await page.size(1280);
});

test('a notice that needs more room makes it and stays until it is read', async () => {
  const {page} = s;
  await page.size(360, 700);
  await s.visit('form/sale.order/12');
  const text = '주문 12건 가운데 9건을 확정했습니다. 나머지 3건은 거래처의 여신 한도를 넘어 승인을 기다립니다.';
  s.mock.app.record_action = () => [s.mock.app.notice('good', text)];
  await page.js(`document.querySelector('[data-a2ui-id="confirm"] button').click()`);
  await page.wait(`document.querySelector('.m-toast')`);
  assert.deepEqual(await page.js(COVERED), []);
  assert.ok(await page.js(`document.querySelector('[data-slot="main"]').getBoundingClientRect().top >= document.querySelector('.m-top').getBoundingClientRect().bottom`));
  await page.sleep(6500);
  assert.equal(await s.text('.m-toast p'), text);
  await page.click('.m-toast button');
  await page.wait(`!document.querySelector('.m-toast')`);
  s.clean();
  await page.size(1280);
});

test('what the last step said goes with the next one, on the same document too', async () => {
  await s.visit('form/sale.order/12');
  const {page, mock} = s;
  mock.app.record_action = () => [mock.app.notice('good', '확정했습니다.')];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('.m-toast')`);
  mock.app.record_action = () => mock.app.main(mock.app.screen(mock.app.location));
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`!document.querySelector('.m-toast')`, 2000);
  s.clean();
});

test('what an action said comes along to where it leads, and no further', async () => {
  await s.visit('form/sale.order/12');
  const {page, mock} = s;
  mock.app.record_action = () => [...mock.app.nav_open({location: 'list/sale.order'}), mock.app.notice('good', '확정했습니다.')];
  await page.click('[data-a2ui-id="confirm"] button');
  await s.shown('list/sale.order');
  assert.equal(await s.text('.m-toast p'), '확정했습니다.');
  await page.click('tr[data-id="12"] .m-type-date');
  await s.shown('form/sale.order/12');
  await page.sleep(20);
  assert.equal(await s.count('.m-toast'), 0);
  s.clean();
});

test('double clicks and repeated presses send an action once', async () => {
  await s.visit('form/sale.order/12');
  s.mock.delay = 150;
  await s.page.doubleClick('[data-a2ui-id="confirm"] button');
  await s.page.sleep(60);
  await s.page.click('[data-a2ui-id="confirm"] button');
  await s.page.wait(`document.querySelector('.m-toast')`);
  await s.settled();
  assert.equal(s.sent('record.action').length, 1);
  await s.visit('list/sale.order');
  await s.page.doubleClick('tr[data-id="12"] .m-type-date');
  await s.shown('form/sale.order/12');
  assert.equal(s.sent('list.open').length, 1);
  s.clean();
});

test('the second click of a double click does not press the button that has taken the place', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  const at = await page.center('[data-a2ui-id="confirm"] button');
  await page.press(at, 1);
  await page.wait(`document.querySelector('[data-a2ui-id="deliver"] button')`);
  assert.ok(await page.js(`document.elementFromPoint(${at}).closest('[data-a2ui-id="deliver"]') !== null`), 'the next step is under the pointer');
  await page.press(at, 2);
  await page.sleep(80);
  assert.deepEqual(s.sent('record.action').map(a => a.context.action), ['confirm']);
  await page.press(at, 1);
  await page.wait(`document.querySelector('m-dialog')`);
  s.clean();
});

test('the command line searches, is walked with arrows, and opens', async () => {
  await s.visit('home');
  const {page} = s;
  await page.key('/');
  assert.ok(await s.focused('.m-command input'));
  await page.type('S00012');
  await page.wait(`document.querySelector('.m-hit')?.textContent.includes('S00012')`);
  assert.equal(await page.js(`document.activeElement.getAttribute('aria-expanded')`), 'true');
  await page.key('Enter');
  await s.shown('form/sale.order/12');
  await page.key('k', 4);
  await page.type('없는것');
  await page.wait(`document.querySelector('.m-hits-note')?.textContent.includes('없습니다')`);
  await page.key('Escape');
  await page.key('Escape');
  assert.equal(await s.count('.m-hits'), 0);
  s.clean();
});

test('a dialog traps focus, submits its input and gives the focus back', async () => {
  await s.visit('form/sale.order/11');
  const {page} = s;
  await page.click('[data-a2ui-id="deliver"] button');
  await page.wait(`document.querySelector('m-dialog dialog[open]')`);
  await page.sleep(50);
  assert.ok(await s.focused('m-dialog input'));
  await page.key('Escape');
  await page.wait(`!document.querySelector('m-dialog')`);
  assert.equal(s.sent('dialog.close').length, 1);
  assert.ok(await s.focused('[data-a2ui-id="deliver"] button'));
  await page.key('Enter');
  await page.wait(`document.querySelector('m-dialog dialog[open]')`);
  await page.click('m-dialog .m-button-primary');
  await page.wait(`!document.querySelector('m-dialog')`);
  await s.settled();
  assert.deepEqual(s.sent('dialog.submit').map(a => a.context), [{dialog: 'backorder', choice: 'keep'}]);
  assert.ok(await s.focused('[data-a2ui-id="deliver"] button'));
  s.clean();
});

test('a question that belongs to one answer comes and goes with it', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  s.mock.app.record_action = () => [create('dialog', [
    {id: 'root', component: 'Dialog', title: '수금', child: 'body', actions: [], onClose: {event: {name: 'dialog.close'}}},
    {id: 'body', component: 'Section', columns: 1, children: ['rest', 'frame']},
    {id: 'rest', component: 'InputField', label: '차액', kind: 'select', value: at('/answers/rest'), options: [{value: 'open', label: '남기기'}, {value: 'close', label: '정리하기'}]},
    {id: 'frame', component: 'Section', columns: 1, shownBy: at('/answers/rest'), shownFor: 'close', children: ['account']},
    {id: 'account', component: 'InputField', label: '차액 계정', kind: 'text', value: at('/answers/account')},
  ], {answers: {rest: 'open', account: ''}}, {sendDataModel: true})];
  await page.click('[data-a2ui-id="confirm"] button');
  await page.wait(`document.querySelector('dialog[open] select')`);
  const isShown = () => page.js(`document.querySelector('[data-a2ui-id="account"]').checkVisibility()`);
  const choose = value => page.js(`(e => { e.value = '${value}'; e.dispatchEvent(new Event('change', {bubbles: true})); })(document.querySelector('dialog select'))`);
  assert.equal(await isShown(), false);
  await choose('close');
  await page.sleep(40);
  assert.equal(await isShown(), true);
  await choose('open');
  await page.sleep(40);
  assert.equal(await isShown(), false);
  s.clean();
});

test('a refused dialog leaves the focus where the mistake is', async () => {
  await s.visit('form/sale.order/11');
  const {page} = s;
  await page.click('[data-a2ui-id="deliver"] button');
  await page.wait(`document.querySelector('m-dialog dialog[open]')`);
  await page.sleep(50);
  await page.js(`(input => { input.value = ''; input.dispatchEvent(new Event('input', {bubbles: true})); })(document.querySelector('m-dialog input'))`);
  await page.key('Enter');
  await page.wait(`document.querySelector('.m-toast')?.textContent.includes('날짜를 넣으십시오')`);
  await s.settled();
  assert.ok(await s.focused('m-dialog input'));
  await page.key('Escape');
  await page.wait(`!document.querySelector('m-dialog')`);
  s.clean();
});

test('when the session ends, signing in again keeps the form', async () => {
  await s.visit('form/sale.order/12');
  const {page} = s;
  await page.click('[data-a2ui-id="edit"] button');
  await page.wait(`document.querySelector('.m-lines[data-editable]')`);
  await page.click('m-input-field[data-a2ui-id="note"] textarea');
  await page.type('긴 메모 ');
  s.mock.app.expired = true;
  await page.key('s', 4);
  await page.wait(`document.querySelector('m-dialog .m-login')`);
  await page.sleep(60);
  assert.ok(await s.focused('m-dialog [name="login"]'));
  await page.type('admin');
  await page.key('Tab');
  await page.type('madang');
  await page.key('Enter');
  await page.wait(`!document.querySelector('m-dialog')`);
  assert.match(await s.value('m-input-field[data-a2ui-id="note"] textarea'), /긴 메모/);
  await page.key('s', 4);
  await page.wait(`document.querySelector('.m-toast')`);
  assert.match(s.mock.app.order('12').note, /긴 메모/);
  s.clean(NET);
});

test('Korean composition survives the answers that arrive in the middle of it', async () => {
  await s.visit('list/sale.order');
  const {page} = s;
  const compose = text => page.send('Input.imeSetComposition', {text, selectionStart: text.length, selectionEnd: text.length});
  await page.click('.m-search input');
  await compose('누');
  await page.wait(`document.querySelectorAll('tr[data-id]').length < 20`);
  await s.settled();
  await compose('눌');
  await compose('누리');
  await page.type('누리');
  await page.sleep(400);
  await s.settled();
  assert.equal(await s.value('.m-search input'), '누리');
  assert.equal(s.sent('list.query').at(-1).context.q, '누리');
  await page.click('.m-command input');
  await compose('오');
  await page.wait(`document.querySelector('.m-hit')?.textContent.includes('오늘')`);
  await compose('온');
  await page.type('온누리');
  await page.wait(`document.querySelector('.m-hit')?.textContent.includes('온누리')`);
  assert.equal(await s.value('.m-command input'), '온누리');
  s.clean();
});

test('a broken answer is reported and does not take the rest of the page with it', async () => {
  await s.visit('list/sale.order');
  s.mock.app.list_query = () => [
    {version: '1.0', updateComponents: {surfaceId: 'main', components: [{id: 'table', component: 'NoSuchThing'}]}},
    {version: '1.0', updateDataModel: {surfaceId: 'main', path: '/total', value: 3}},
  ];
  await s.page.click('[data-sort="name"]');
  await s.settled();
  assert.ok(s.mock.requests.some(r => r.messages.some(m => m.error)), 'the server hears about it');
  await s.page.click('.m-stage[href="#/home"]');
  await s.shown('home');
});

test('sign out goes back to the login and forgets the screen', async () => {
  await s.visit('home');
  await s.page.click('.m-user-button');
  await s.page.click('[data-logout]');
  await s.page.wait(`document.querySelector('.m-login')`);
  assert.equal(await s.count('m-app-shell'), 0);
  s.clean();
});

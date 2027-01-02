// A customer who orders by themselves: a manager opens a channel at a site, makes an account for somebody at a customer and hands over the
// invitation, that person comes in at the port of the customers and orders, and who looks after them finds the order in the
// office and confirms it. Their side is plain calls here, and market.mjs does it with the pages. Usage: node web/test/flow/shop.mjs
// [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/shop.
import assert from 'node:assert/strict';
import {createServer} from 'node:net';
import {openOffice} from '../real/office.mjs';
import {finish, openChannel, openTeamOf} from './team.mjs';

const port = await new Promise(resolve => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const {port} = probe.address();
    probe.close(() => resolve(port));
  });
});
const office = await openOffice('flow/shop', ['--demo', '--commerce-port', String(port)]);
const {admin, sales} = await openTeamOf(office, ['admin', 'sales']);
const [EMAIL, PASSWORD] = ['buyer@example.com', `customer-${crypto.randomUUID()}`];
const QUEUE = '고객이 보낸 주문';
const made = {};

/** What the program in front of the customers would do. */
async function call(path, body = {}, token = made.token) {
  const headers = {'Content-Type': 'application/json', 'X-Madang': '1', 'X-Madang-Site': made.site, ...(token && {Authorization: `Bearer ${token}`})};
  const answer = await fetch(`http://127.0.0.1:${port}/commerce/${path}`, {method: 'POST', headers, body: JSON.stringify(body)});
  return {status: answer.status, ...await answer.json()};
}

async function invite() {
  await admin.press('run_invite');
  await admin.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await admin.shows(`dialog[open] ${admin.at('code')} textarea`);
  const code = await admin.value(`dialog[open] ${admin.at('code')} textarea`);
  assert.match(code, /^madang_i\d+_[0-9a-f]{64}$/);
  return code;
}

await office.work({
  async 'a manager makes a channel with some goods and opens it at a site'() {
    await admin.arrive();
    await admin.visit('list/commerce.channel');
    await admin.shot('1-none');
    made.site = await openChannel(admin, '고객 매장', {}, {name: '사무용품', category_ids: '사무용품'});
    await admin.shot('2-site');
    await admin.visit('list/commerce.channel');
    await admin.openRow('고객 매장');
    await admin.shot('2-channel');
  },

  async 'somebody at a customer gets an account and an invitation'() {
    await admin.visit('form/res.partner/new');
    await admin.fill({name: '모의 구매처', type: 'company'});
    await admin.save();
    await admin.saved('res.partner');
    await admin.visit('form/res.partner/new');
    await admin.fill({name: '모의 담당', parent_id: '모의 구매처', type: 'contact'});
    await admin.save();
    await admin.saved('res.partner');
    await admin.visit('form/commerce.member/new');
    await admin.fill({partner_id: '모의 담당', email: EMAIL, channel_ids: '고객 매장'});
    await admin.save();
    await admin.saved('commerce.member');
    await admin.shot('3-member');
    made.code = await invite();
    await admin.shot('4-invitation', {full: false});
    await admin.run();
    assert.ok(!(await admin.text('main')).includes(made.code), 'the invitation is still there');
  },

  async 'they choose a password and order'() {
    assert.equal((await call('login', {email: EMAIL, password: PASSWORD})).status, 401);
    const joined = await call('join', {code: made.code, password: PASSWORD});
    assert.equal(joined.status, 200, joined.error);
    made.token = joined.token;
    assert.equal((await call('join', {code: made.code, password: PASSWORD})).status, 401);
    assert.equal((await call('me')).company, '모의 구매처');
    const {rows} = await call('products');
    assert.ok(rows.length > 0);
    const lines = [{mark: rows[0].mark, quantity: 3}];
    made.goods = rows[0].name;
    assert.equal((await call('prices', {lines})).rows.length, 1);
    const {cart, version} = await call('cart', {lines});
    const {total} = await call('cart/total', {cart});
    const wish = {cart, version, total, reference: 'PO-77'};
    const [one, two] = await Promise.all([call('orders/new', wish), call('orders/new', wish)]);
    assert.equal(one.status, 200, one.error);
    assert.deepEqual(one, two);
    assert.equal(one.order.state, '접수');
    made.order = one.order;
  },

  async 'who sells finds it on the first page, looks at it and confirms it'() {
    await sales.arrive();
    assert.equal(await sales.waiting(QUEUE), 1);
    await sales.shot('5-today');
    await sales.take(QUEUE, made.order.name, '.work-info a');
    await sales.shows('.timeline');
    await sales.shot('6-order');
    assert.match(await sales.text('main'), /고객이 직접 보낸 주문입니다/);
    await sales.reads({customer_ref: 'PO-77'});
    await sales.press('run_confirm');
    await sales.reads({state: '주문'});
    assert.equal((await call('orders/one', {mark: made.order.mark})).order.state, '확정');
    await sales.today();
    assert.equal(await sales.waiting(QUEUE), 0);
  },

  async 'who only sells has neither the channels nor the accounts in the menu'() {
    assert.equal(await sales.count('a[href*="#/list/commerce."]'), 0);
  },

  async 'the customer cannot log in at the office, and a new invitation ends the old password'() {
    const stranger = await office.person('stranger');
    await stranger.open('home');
    await stranger.signIn(EMAIL, PASSWORD);
    await stranger.settled();
    assert.equal(await stranger.count('.rail'), 0);
    await admin.visit('list/commerce.member');
    await admin.shot('7-members');
    await admin.openRow(EMAIL);
    await invite();
    await admin.run();
    assert.equal((await call('me')).status, 401);
    assert.equal((await call('login', {email: EMAIL, password: PASSWORD})).status, 401);
  },

  async 'on a telephone nothing sticks out'() {
    await admin.page.size(360);
    for (const list of ['commerce.channel', 'commerce.catalog', 'commerce.site', 'commerce.member']) {
      await admin.visit(`list/${list}`);
      await admin.shot(`phone-${list}`);
      await admin.click('madang-table tr[data-id] td:not(:has(input))');
      await admin.shows('.timeline');
      await admin.shot(`phone-form-${list}`);
    }
  },

  async 'nobody has logged a secret'() {
    for (const secret of ['madang_i', PASSWORD, made.token]) assert.ok(!office.server.log.includes(secret));
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, [admin, sales]),
});

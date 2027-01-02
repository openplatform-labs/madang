// Two customers at the site that they have for themselves, from the invitation to the invoice: each sees their own prices, one
// order comes of pressing twice, going back and losing the answer, and without Madang the goods stay and no order goes.
// Usage: node web/test/flow/market.mjs [PROGRAM [ASSETS]], from the workspace. The program `madang_shop` is looked for beside
// PROGRAM. Pictures are left in web/test/out/flow/market.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createServer} from 'node:net';
import {dirname, join, resolve} from 'node:path';
import {work} from '../../../crates/madang/tests/running.mjs';
import {launch} from '../cdp.mjs';
import {OVERFLOW} from '../overflow.mjs';
import {openOffice} from '../real/office.mjs';
import {finish, openChannel, openTeamOf} from './team.mjs';

const free = () => new Promise(done => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const {port} = probe.address();
    probe.close(() => done(port));
  });
});
const port = await free();
const office = await openOffice('flow/market', ['--demo', '--commerce-port', String(port)]);
const {admin, stock, account} = await openTeamOf(office, ['admin', 'stock', 'account']);

/** The program in front of the customers, without or with the look of a company. */
async function openShop(code, options = []) {
  const program = join(dirname(resolve(process.argv[2] ?? 'target/release/madang')), 'madang_shop');
  const child = spawn(program, ['--port', '0', '--madang-port', String(port), '--code', code, ...options], {stdio: ['ignore', 'ignore', 'pipe']});
  process.on('exit', () => child.kill('SIGKILL'));
  const shop = {log: '', code};
  shop.address = await new Promise((done, fail) => {
    child.stderr.on('data', bytes => {
      shop.log += bytes;
      const found = shop.log.match(/ready at (http:\S+)\//);
      if (found) done(found[1]);
    });
    child.on('exit', code => fail(new Error(`ended with ${code}: ${shop.log}`)));
  });
  return shop;
}

/** A customer at a browser of their own. */
async function customer(label, address) {
  const page = await launch(join(work, `chrome-${label}`));
  await page.size(1280);
  await page.scheme('light');
  const at = JSON.stringify;
  const it = {
    page, password: `customer-${crypto.randomUUID()}`, email: `${label}@example.com`,
    text: s => page.js(`readable(document.querySelector(${at(s)}))`),
    count: s => page.js(`document.querySelectorAll(${at(s)}).length`),
    shows: (s, limit) => page.wait(`document.querySelector(${at(s)})`, limit),
    calm: () => page.wait(`document.querySelector('main')?.getAttribute('aria-busy') === 'false'`, 15000),
    says: words => page.wait(`readable(document.querySelector('.note'))?.includes(${at(words)})`, 15000),
    async fill(s, words) {
      await it.shows(s);
      await page.js(`(e => { e.focus(); e.select(); })(document.querySelector(${at(s)}))`);
      if (words) await page.type(words); else await page.key('Backspace');
    },
    async put(name, quantity) {
      await it.fill(`input[aria-label="${name} 수량"]`, quantity);
      await page.key('Tab');
      await page.sleep(50);
      await it.calm();
    },
    async go(place, shown = 'h1') {
      await page.click(`.top a[href="#/${place}"]`);
      await page.wait(`location.hash === ${at(`#/${place}`)}`);
      await page.sleep(50);
      await it.calm();
      await it.shows(shown);
    },
    async login(password = it.password) {
      await it.shows('shop-login');
      await it.fill('[name=email]', it.email);
      await it.fill('[name=password]', password);
      await page.key('Enter');
      await page.sleep(50);
      await it.calm();
    },
    async shot(name) {
      await page.shot(`${office.out}${label}-${name}.png`);
      assert.equal(await page.js(OVERFLOW), '', `${name} sticks out`);
    },
    quiet(allowed = /^$/) {
      assert.deepEqual(page.logs.splice(0).filter(line => !line.startsWith('verbose') && !allowed.test(line)), []);
    },
  };
  await page.open(`${address}/`);
  return it;
}
/** The sites of two channels: for those with a contract, and for dealers. */
let shop, dealers, gap, eul;
const GOODS = '링바인더 5cm';
const PRICE = `li:has(input[aria-label="${GOODS} 수량"]) .price`;
const made = {};

async function makeList(name, rules) {
  await admin.visit('form/product.pricelist/new');
  await admin.fill({name});
  await admin.save();
  const id = await admin.saved('product.pricelist');
  for (const rule of rules) {
    await admin.press('run_add_rule');
    await admin.fill({product: 'FIL-RB', ...rule});
    await admin.run();
  }
  return id;
}

async function makeCustomer(name, list, {email}, more) {
  await admin.visit('form/res.partner/new');
  await admin.fill({name, type: 'company', ...(list && {pricelist_id: list})});
  await admin.save();
  await admin.saved('res.partner');
  await admin.visit('form/res.partner/new');
  await admin.fill({name: `${name} 담당`, parent_id: name, type: 'contact'});
  await admin.save();
  await admin.saved('res.partner');
  await admin.visit('form/commerce.member/new');
  await admin.fill({partner_id: `${name} 담당`, email, channel_ids: '고객 매장', ...more});
  await admin.save();
  await admin.saved('commerce.member');
  await admin.press('run_invite');
  await admin.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  await admin.shows(`dialog[open] ${admin.at('code')} textarea`);
  const code = await admin.value(`dialog[open] ${admin.at('code')} textarea`);
  await admin.run();
  return code;
}

await office.work({
  async 'a manager opens two channels and invites two customers with prices of their own'() {
    await admin.arrive();
    shop = await openShop(await openChannel(admin, '고객 매장', {}, {name: '사무용품', category_ids: '사무용품'}));
    await makeList('대리점 단가', [{price: '950'}]);
    dealers = await openShop(await openChannel(admin, '대리점', {pricelist_id: '대리점 단가'}, '사무용품'), ['--face', 'web/shop/example']);
    gap = await customer('gap', shop.address);
    eul = await customer('eul', shop.address);
    made.list = await makeList('갑의 단가', [{price: '850'}, {price: '800', quantity: '100'}]);
    await makeList('을의 단가', [{price: '900'}]);
    gap.code = await makeCustomer('모의상사 갑', '갑의 단가', gap);
    eul.code = await makeCustomer('모의상사 을', '을의 단가', eul);
  },

  async 'each chooses a password with the invitation'() {
    for (const one of [gap, eul]) {
      await one.shows('shop-login');
      await one.page.click('a[href="#/join"]');
      await one.fill('[name=code]', 'madang_i1_wrong');
      await one.fill('[name=new]', one.password);
      await one.fill('[name=again]', one.password);
      await one.page.key('Enter');
      await one.shows('.wrong');
      await one.fill('[name=code]', one.code);
      await one.fill('[name=new]', one.password);
      await one.fill('[name=again]', `${one.password}x`);
      await one.page.key('Enter');
      assert.equal(await one.page.js(`document.querySelector('[name=again]').validity.customError`), true);
      await one.fill('[name=again]', one.password);
      if (one === gap) await one.shot('1-join');
      await one.page.key('Enter');
      await one.shows('.shelf li', 15000);
      await one.calm();
      assert.equal(await one.page.js('location.hash'), '#/goods');
    }
    await gap.shot('2-goods');
  },

  async 'the price follows the quantity, and each sees only their own'() {
    assert.match(await gap.text(PRICE), /^850원/);
    assert.match(await eul.text(PRICE), /^900원/);
    await gap.put(GOODS, '120');
    await gap.page.wait(`readable(document.querySelector('${PRICE}')).startsWith('800원')`);
    await eul.put(GOODS, '120');
    assert.match(await eul.text(PRICE), /^900원/);
    for (const [one, other] of [[gap, '을'], [eul, '갑']]) assert.ok(!(await one.text('body')).includes(`모의상사 ${other}`));
  },

  async 'a search keeps the focus and the basket'() {
    await gap.fill('input[type=search]', 'FIL-RB');
    await gap.page.wait(`document.querySelectorAll('.shelf li').length === 1`);
    assert.equal(await gap.page.js('document.activeElement.type'), 'search');
    assert.equal(await gap.text('.count'), '1');
    assert.match(await gap.text(PRICE), /^800원/);
  },

  async 'the basket comes to what Madang says, also after a reload'() {
    await gap.go('basket', '.send');
    assert.equal(await gap.text('.sum .total'), '105,600원');
    await eul.go('basket', '.send');
    assert.equal(await eul.text('.sum .total'), '118,800원');
    await gap.page.js('location.reload()');
    await gap.page.sleep(300);
    await gap.shows('.send', 15000);
    assert.equal(await gap.text('.sum .total'), '105,600원');
    await gap.shot('3-basket');
  },

  async 'another price in the meantime makes no order, and what they typed stays'() {
    await gap.fill('[name=reference]', 'PO-77');
    await admin.visit(`form/product.pricelist/${made.list}`);
    await admin.press('run_add_rule');
    await admin.fill({product: 'FIL-RB', price: '820', quantity: '110'});
    await admin.run();
    await gap.page.click('.send');
    await gap.says('금액이 바뀌어');
    assert.equal(await gap.text('.sum .total'), '108,240원');
    assert.equal(await gap.page.js(`document.querySelector('[name=reference]').value`), 'PO-77');
    await gap.shot('4-changed');
  },

  async 'pressing twice while the answer gets lost makes one order'() {
    let lost = 0;
    const {page} = gap;
    page.on('Fetch.requestPaused', ({requestId, request}) => {
      const isLost = request.postData?.includes('"order.send"') && !lost++;
      void page.send(isLost ? 'Fetch.failRequest' : 'Fetch.continueRequest', {requestId, ...(isLost && {errorReason: 'ConnectionReset'})}).catch(() => {});
    });
    await page.send('Fetch.enable', {patterns: [{urlPattern: '*/a2ui', requestStage: 'Response'}]});
    await page.doubleClick('.send');
    await gap.shows('.papers .state', 15000);
    await page.send('Fetch.disable');
    assert.ok(lost >= 2);
    assert.match(await gap.text('.papers'), /접수.*PO-77.*108,240원/);
    await gap.says('주문을 보냈습니다');
    made.order = await gap.text('.papers h1');
    assert.equal(await gap.count('.count'), 0);
    await gap.shot('5-order');
  },

  async 'back and on again: still one'() {
    await gap.page.js('history.back()');
    await gap.page.wait(`location.hash === '#/basket'`);
    await gap.page.sleep(100);
    await gap.calm();
    assert.equal(await gap.count('.send'), 0);
    await gap.page.js('history.forward()');
    await gap.shows('.papers .state');
    await gap.go('orders', '.papers td a');
    assert.equal(await gap.count('.papers tbody tr'), 1);
    await gap.shot('6-orders');
  },

  async 'an answer that is lost for good is found after a reload'() {
    const {page} = eul;
    page.on('Fetch.requestPaused', ({requestId, request}) => {
      const isLost = request.postData?.includes('"order.send"');
      void page.send(isLost ? 'Fetch.failRequest' : 'Fetch.continueRequest', {requestId, ...(isLost && {errorReason: 'ConnectionReset'})}).catch(() => {});
    });
    await page.send('Fetch.enable', {patterns: [{urlPattern: '*/a2ui', requestStage: 'Response'}]});
    await page.click('.send');
    await eul.says('응답을 받지 못했습니다');
    await eul.shot('7-lost');
    await page.send('Fetch.disable');
    await page.js('location.reload()');
    await eul.says('이미 들어와 있습니다');
    assert.match(await eul.text('.papers'), /접수.*118,800원/);
    assert.equal(await eul.count('.count'), 0);
    await eul.go('orders', '.papers td a');
    assert.equal(await eul.count('.papers tbody tr'), 1);
    assert.ok(!(await eul.text('body')).includes(made.order));
    await page.js(`location.hash = '#/order/${'0'.repeat(32)}'`);
    await eul.says('찾을 수 없습니다');
  },

  async 'what goes out and what is billed comes to them'() {
    await admin.visit('home');
    await admin.take('고객이 보낸 주문', made.order, '.work-info a');
    await admin.shows('.timeline');
    await admin.press('run_confirm');
    if (await admin.count('dialog[open]')) await admin.run();
    const order = await admin.location();
    await stock.arrive();
    await stock.take('오늘 보낼 것', '모의상사 갑', 'a');
    await stock.press('run_enter');
    const [line] = await stock.lines('moves');
    await stock.fillLine(line, {quantity: '20'});
    await stock.run();
    await admin.visit('home');
    await admin.visit(order);
    await admin.press('run_invoice');
    const invoice = await admin.saved('account.move');
    await account.arrive();
    await account.visit(`form/account.move/${invoice}`);
    await account.press('run_post');
    await gap.go('shipments', '.papers td');
    assert.match(await gap.text('.papers tbody'), new RegExp(`OUT.*${made.order}`));
    await gap.shot('8-shipments');
    await gap.go('invoices', '.papers td');
    // 20 x 820 and a tenth
    assert.match(await gap.text('.papers tbody'), /18,040원 18,040원/);
    await gap.shot('9-invoices');
    await gap.go('orders', '.papers td a');
    await gap.page.click('.papers td a');
    await gap.shows('.papers .state');
    assert.equal(await gap.text('.papers .state'), '일부 출고');
    await eul.go('invoices');
    assert.equal(await eul.count('.papers td'), 0);
  },

  async 'the same person at the site of another channel: refused, then let in, with another basket and other orders'() {
    const other = await customer('dealer', dealers.address);
    Object.assign(other, {email: gap.email, password: gap.password});
    await other.login('wrong-one-here');
    await other.shows('.wrong');
    const wrong = await other.text('.wrong');
    await other.login();
    await other.calm();
    assert.equal(await other.text('.wrong'), wrong);
    assert.equal(await other.count('.shelf'), 0);
    await admin.visit('list/commerce.member');
    await admin.openRow(gap.email);
    await admin.press('edit');
    await admin.fill({channel_ids: '대리점'});
    await admin.save();
    await other.login();
    await other.shows('.shelf li', 15000);
    await other.calm();
    // The price of their contract goes before that of the channel.
    await other.put(GOODS, '5');
    assert.match(await other.text('.row .basket'), /링바인더 5cm 5/);
    assert.match(await other.text('body'), /850원/);
    await other.go('orders');
    assert.equal(await other.count('.papers tbody tr'), 0);
    await other.shot('1-none');
    await gap.go('orders', '.papers td a');
    assert.equal(await gap.count('.papers tbody tr'), 1);
    assert.equal(await gap.count('.count'), 0);
    other.quiet(/status of 401/);
    await other.page.close();
    // And somebody without a contract pays what the channel says.
    const jeong = await customer('jeong', dealers.address);
    jeong.code = await makeCustomer('모의상사 정', '', jeong, {channel_ids: '대리점'});
    await jeong.page.click('a[href="#/join"]');
    await jeong.fill('[name=code]', jeong.code);
    await jeong.fill('[name=new]', jeong.password);
    await jeong.fill('[name=again]', jeong.password);
    await jeong.page.key('Enter');
    await jeong.shows('.shelf li', 15000);
    await jeong.calm();
    assert.match(await jeong.text('body'), /950원/);
    await jeong.shot('1-goods');
    jeong.quiet();
    await jeong.page.close();
  },

  async 'without Madang the goods stay, and no order goes'() {
    await gap.go('goods', '.shelf li');
    await gap.put(GOODS, '3');
    await gap.go('basket', '.send');
    office.server.child.kill('SIGKILL');
    await office.server.ended;
    await gap.page.click('.send');
    await gap.says('지금은 주문을 보낼 수 없습니다');
    await gap.shot('10-refused');
    await gap.page.click('.top a[href="#/goods"]');
    await gap.shows('.shelf li', 15000);
    await gap.fill('input[type=search]', '바인더');
    await gap.says('전에 보신 상품만');
    assert.ok(await gap.count('.shelf li') >= 1);
    assert.equal(await gap.count('.shelf .price b'), 0);
    await gap.shot('11-offline');
    await gap.go('basket');
    await gap.says('지금은 주문할 수 없습니다');
    assert.match(await gap.text('.basket'), /링바인더/);
  },

  async 'when it is back they log in, the basket is there, and there is no second order'() {
    await office.restart();
    await gap.go('orders', 'shop-login');
    await gap.login();
    await gap.shows('.papers td a');
    assert.equal(await gap.page.js('location.hash'), '#/orders');
    assert.equal(await gap.count('.papers tbody tr'), 1);
    await gap.go('basket', '.send');
    assert.equal(await gap.text('.sum .total'), '2,805원');
  },

  async 'another password ends the other sessions'() {
    const other = await customer('other', shop.address);
    Object.assign(other, {email: gap.email});
    await other.login(gap.password);
    await other.shows('.shelf li');
    await gap.page.click('.who a');
    await gap.shows('[name=old]');
    const wanted = `customer-${crypto.randomUUID()}`;
    for (const [old, sign] of [['wrong-one', '.wrong'], [gap.password, '.note']]) {
      await gap.fill('[name=old]', old);
      await gap.fill('[name=new]', wanted);
      await gap.fill('[name=again]', wanted);
      await gap.page.key('Enter');
      await gap.shows(sign, 15000);
      await gap.calm();
    }
    await gap.says('비밀번호를 바꿨습니다');
    await gap.shot('12-account');
    gap.password = wanted;
    await other.go('orders', 'shop-login');
    await other.page.close();
  },

  async 'on a telephone nothing sticks out'() {
    await gap.page.size(360);
    for (const place of ['goods', 'basket', 'orders', 'shipments', 'invoices']) {
      await gap.go(place);
      await gap.shot(`phone-${place}`);
    }
    await gap.page.size(1280);
  },

  async 'after logging out nothing is left for the next one'() {
    await gap.page.click('.who button');
    await gap.shows('shop-login');
    await gap.calm();
    assert.doesNotMatch(await gap.text('body'), /모의상사|PO-77|링바인더/);
    assert.doesNotMatch(await gap.page.js('JSON.stringify({...sessionStorage})'), /모의상사|링바인더/);
    assert.equal(await gap.page.js('document.cookie'), '');
  },

  async 'who may only look has neither basket nor price'() {
    // The restart has ended the work of the manager too.
    await admin.arrive();
    const viewer = await customer('viewer', shop.address);
    viewer.code = await makeCustomer('모의상사 병', '을의 단가', viewer, {role: 'viewer', sees_prices: false});
    await viewer.page.click('a[href="#/join"]');
    await viewer.fill('[name=code]', viewer.code);
    await viewer.fill('[name=new]', viewer.password);
    await viewer.fill('[name=again]', viewer.password);
    await viewer.page.key('Enter');
    await viewer.shows('.shelf li', 15000);
    await viewer.calm();
    assert.equal(await viewer.count('.top a[href="#/basket"], .top a[href="#/invoices"], .amount'), 0);
    assert.doesNotMatch(await viewer.text('body'), /\d원/);
    await viewer.shot('1-goods');
    viewer.quiet(/status of 401/);
    await viewer.page.close();
  },

  async 'a company has its own look without another program'() {
    const own = await openShop(shop.code, ['--face', 'web/shop/example']);
    const buyer = await customer('example', own.address);
    Object.assign(buyer, {email: gap.email});
    await buyer.login(gap.password);
    await buyer.shows('.shelf[data-shape=cards] li');
    await buyer.put(GOODS, '120');
    assert.match(await buyer.text('.row .basket'), /링바인더 5cm 120/);
    assert.match(await buyer.text('.top'), /다온 자재몰/);
    await buyer.shot('1-goods');
    await buyer.page.click('.row .basket .button');
    await buyer.shows('.send');
    assert.equal(await buyer.text('.sum .total'), '108,240원');
    await buyer.shot('2-basket');
    buyer.quiet();
    await buyer.page.close();
  },

  async 'nobody has logged a secret, and nobody complains'() {
    for (const secret of ['madang_i', gap.password, eul.password, gap.email]) {
      assert.ok(!shop.log.includes(secret) && !office.server.log.includes(secret), secret);
    }
    assert.deepEqual(shop.log.split('\n').filter(line => /Z error /.test(line)), []);
    for (const one of [gap, eul]) {
      one.quiet(/ERR_CONNECTION_RESET|ERR_FAILED|net::ERR/);
      await one.page.close();
    }
    await finish(office, [admin, stock, account])();
  },
});

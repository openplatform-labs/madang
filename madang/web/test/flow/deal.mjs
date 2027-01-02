// The rules between two companies at their site: a customer decides who of them may order how much, what goes beyond needs a yes
// of somebody else there, a quotation is asked for, answered and accepted, and over the credit limit an order waits for us.
// Usage: node web/test/flow/deal.mjs [PROGRAM [ASSETS]], from the workspace. The program `madang_shop` is looked for beside
// PROGRAM. Pictures are left in web/test/out/flow/deal.
import assert from 'node:assert/strict';
import {openOffice} from '../real/office.mjs';
import {customers, free} from './customers.mjs';
import {finish, openChannel, openTeamOf} from './team.mjs';

const port = await free();
const office = await openOffice('flow/deal', ['--demo', '--commerce-port', String(port)]);
const {admin} = await openTeamOf(office, ['admin']);
const {openShop, customer} = customers(office, port);

const GOODS = '링바인더 5cm';
let shop, boss, buyer;
const made = {};
const at = JSON.stringify;

async function join(one, code) {
  await one.shows('shop-login');
  await one.page.click('a[href="#/join"]');
  await one.fill('[name=code]', code);
  await one.fill('[name=new]', one.password);
  await one.fill('[name=again]', one.password);
  await one.page.key('Enter');
  await one.shows('.shelf li', 15000);
  await one.calm();
}
const choose = (one, select, value) => one.page.js(`(e => { e.value = ${at(value)}; e.dispatchEvent(new Event('change', {bubbles: true})); })(document.querySelector(${at(select)}))`);
const press = async (one, button) => { await one.page.click(button); await one.page.sleep(50); await one.calm(); };
/** A list as it is now: a click to where they are already asks nobody. */
async function list(one, place) {
  await one.go('goods', '.shelf li');
  await one.go(place, '.papers td a');
}
/** From the list to the one on top. */
async function first(one, place) {
  await list(one, place);
  await press(one, '.papers td a');
}
/** Puts goods into the basket and goes there. */
async function fill(one, quantity) {
  await one.go('goods', '.shelf li');
  await one.put(GOODS, quantity);
  await one.go('basket', '.sum .total');
}

await office.work({
  async 'a manager opens a site that takes quotations, with a customer who has a limit'() {
    await admin.arrive();
    shop = await openShop(await openChannel(admin, '고객 매장', {takes_quotes: true, confirms_itself: true}, {name: '사무용품', category_ids: '사무용품'}));
    await admin.visit('form/res.partner/new');
    await admin.fill({name: '모의상사 갑', type: 'company'});
    await admin.save();
    made.gap = await admin.saved('res.partner');
    await admin.visit('form/res.partner/new');
    await admin.fill({name: '갑 관리자', parent_id: '모의상사 갑', type: 'contact'});
    await admin.save();
    await admin.saved('res.partner');
    await admin.visit('form/commerce.member/new');
    await admin.fill({partner_id: '갑 관리자', email: 'boss@example.com', channel_ids: '고객 매장', role: 'admin'});
    await admin.save();
    await admin.saved('commerce.member');
    await admin.press('run_invite');
    await admin.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await admin.shows(`dialog[open] ${admin.at('code')} textarea`);
    made.code = await admin.value(`dialog[open] ${admin.at('code')} textarea`);
    await admin.run();
  },

  async 'the one who manages them lets a buyer order up to an amount'() {
    boss = await customer('boss', shop.address);
    await join(boss, made.code);
    await boss.go('people', '.person');
    await boss.fill('shop-people > section > shop-rights [name=name]', '갑 구매자');
    await boss.fill('shop-people > section > shop-rights [name=email]', 'buyer@example.com');
    await choose(boss, 'shop-people > section > shop-rights [name=alone]', 'limit');
    await boss.fill('shop-people > section > shop-rights [name=limit]', '50,000');
    await boss.shot('1-people');
    await press(boss, 'shop-people > section > shop-rights [type=submit]');
    await boss.says('저장했습니다');
    const mine = `[...document.querySelectorAll('.person')].find(it => it.textContent.includes('갑 구매자'))`;
    await boss.page.js(`${mine}.open = true`);
    await boss.page.js(`${mine}.querySelector('.invite').click()`);
    await boss.shows('.invited .hash', 15000);
    made.code = (await boss.text('.invited .hash')).trim();
    await boss.shot('2-invited');
    buyer = await customer('buyer', shop.address);
    await join(buyer, made.code);
    assert.equal(await buyer.count('.top a[href="#/people"]'), 0);
  },

  async 'within the amount it is an order, beyond it waits for a yes'() {
    await fill(buyer, '5');
    assert.match(await buyer.text('.send'), /주문하기$/);
    await press(buyer, '.send');
    await buyer.says('주문을 보냈습니다');
    assert.equal(await buyer.text('.papers .state'), '확정');
    await fill(buyer, '100');
    made.total = await buyer.text('.sum .total');
    assert.match(await buyer.text('.send'), /승인 올리기$/);
    await buyer.fill('[name=words]', '다음 달에 쓸 것입니다');
    await buyer.shot('3-basket');
    await press(buyer, '.send');
    await buyer.says('승인을 올렸습니다');
    assert.equal(await buyer.count('.top nav .count'), 0);
    await press(buyer, '.papers td a');
    assert.equal(await buyer.count('.yes'), 0);
    await list(buyer, 'orders');
    assert.equal(await buyer.count('.papers tbody tr'), 1);
  },

  async 'two presses of the yes make one order, which the buyer sees'() {
    await boss.page.js('location.reload()');
    await boss.page.sleep(300);
    await boss.calm();
    // Who they are is remembered for a minute, and the list is not.
    await first(boss, 'approvals');
    assert.match(await boss.text('.papers'), /다음 달에 쓸 것입니다/);
    assert.ok((await boss.text('.yes')).startsWith(made.total));
    await boss.shot('4-approval');
    await boss.page.doubleClick('.yes');
    await boss.says('승인했습니다');
    made.order = await boss.text('.papers h1');
    await list(buyer, 'orders');
    assert.equal(await buyer.count('.papers tbody tr'), 2);
    assert.ok((await buyer.text('.papers tbody')).includes(made.order));
  },

  async 'what was sent back goes into the basket again'() {
    await fill(buyer, '90');
    await press(buyer, '.send');
    await first(boss, 'approvals');
    await boss.fill('[name=words]', '80개만 삽시다');
    await press(boss, '.no');
    await first(buyer, 'approvals');
    assert.match(await buyer.text('.papers'), /돌려보냄.*80개만 삽시다/);
    await press(buyer, '.mine');
    await buyer.says('다시 담았습니다');
    assert.match(await buyer.text('.basket .line'), /90/);
  },

  async 'a quotation is asked for, and answered in the office'() {
    await buyer.fill('[name=words]', '90개면 얼마입니까');
    await press(buyer, '.quote');
    await buyer.says('견적을 요청했습니다');
    made.quote = (await buyer.text('.papers h1')).replace('견적 ', '');
    assert.equal(await buyer.count('.papers .total'), 0);
    await buyer.shot('5-asked');
    await admin.visit('home');
    await admin.take('답할 견적 요청', made.quote, '.work-info a');
    await admin.shows('.timeline');
    made.place = await admin.location();
    await admin.press('run_answer_quote');
    await admin.fill({words: '이 값으로 드립니다'});
    await admin.run();
  },

  async 'its yes needs the same yes, and both see what was said'() {
    await first(buyer, 'quotes');
    assert.match(await buyer.text('.talk'), /90개면 얼마입니까.*이 값으로 드립니다/);
    assert.equal(await buyer.count('.yes'), 0);
    await buyer.shot('6-answered');
    await press(buyer, '.ask');
    await buyer.says('승인을 올렸습니다');
    await first(boss, 'approvals');
    assert.match(await boss.text('.papers h1'), new RegExp(made.quote));
    await press(boss, '.yes');
    await boss.says('승인했습니다');
    assert.equal(await boss.text('.papers h1'), made.quote);
    assert.equal(await boss.text('.papers .state'), '확정');
  },

  async 'over the credit limit the order waits, and whoever confirms it is asked'() {
    await admin.visit(`form/res.partner/${made.gap}`);
    await admin.press('edit');
    await admin.fill({has_credit_limit: true});
    await admin.fill({credit_limit: '1000'});
    await admin.save();
    await first(buyer, 'orders');
    await press(buyer, '.again');
    await buyer.says('오늘의 단가');
    await press(buyer, '.send');
    await first(boss, 'approvals');
    await press(boss, '.yes');
    await boss.says('승인했습니다');
    assert.equal(await boss.text('.papers .state'), '접수');
    assert.ok(!(await boss.text('body')).includes('여신'));
    made.order = await boss.text('.papers h1');
    await admin.visit('home');
    await admin.take('고객이 보낸 주문', made.order, '.work-info a');
    await admin.shows('.timeline');
    await admin.press('run_confirm');
    await admin.shows('dialog[open]');
    assert.match(await admin.text('dialog[open]'), /여신 한도를 넘습니다/);
    await admin.run();
    await boss.page.js('location.reload()');
    await boss.page.sleep(300);
    await boss.calm();
    assert.equal(await boss.text('.papers .state'), '확정');
  },

  async 'on a phone nothing sticks out'() {
    for (const [one, places] of [[boss, ['people', 'approvals', 'quotes']], [buyer, ['basket']]]) {
      await one.page.size(390);
      for (const place of places) {
        await one.go(place);
        await one.shot(`phone-${place}`);
      }
      await first(one, 'approvals');
      await one.shot('phone-approval');
    }
    for (const one of [boss, buyer]) { one.quiet(); await one.page.close(); }
  },

  'nobody complains': finish(office, [admin]),
});

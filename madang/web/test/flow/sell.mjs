// From a phone call to the money: inquiry, chance, quotation, order, two deliveries, two invoices, paid in parts.
// Usage: node web/test/flow/sell.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/sell.
import assert from 'node:assert/strict';
import {booksAgree, day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('sell', ['sales', 'stock', 'account']);
const {sales, stock, account} = team;
const CUSTOMER = '느린구름 가상상사';
const made = {};

await office.work({
  async 'everyone finds the work of the day'() {
    for (const person of [sales, stock, account]) {
      await person.arrive();
      assert.ok(await person.count('madang-queue li[data-id]') >= 3, `${person.label} has nothing to do`);
      await person.shot(`home-${person.label}`);
    }
  },

  async 'a phone call becomes an inquiry with a next step for today'() {
    const before = await sales.waiting('오늘까지 할 행동');
    await sales.visit('list/crm.inquiry');
    await sales.press('new');
    await sales.fill({
      name: '사무실 이전 정리용품', next_action: '필요한 수량 묻기', next_date: day(0),
      company_name: CUSTOMER, contact_name: '오가상', phone: '02-0000-7301', email: 'office@slowcloud.example',
    });
    await sales.shot('1-inquiry-new');
    await sales.save();
    made.lead = await sales.saved('crm.lead');
    await sales.shot('2-inquiry');
    await sales.today();
    assert.equal(await sales.waiting('오늘까지 할 행동'), before + 1);
  },

  async 'the inquiry becomes a chance with a new partner, and the step is done'() {
    await sales.visit(`form/crm.lead/${made.lead}`);
    assert.equal(await sales.next(), '기회로 바꾸기');
    await sales.press('run_convert');
    assert.equal(await sales.value('dialog[open] [data-a2ui-id="company_name"] input'), CUSTOMER);
    await sales.shot('3-convert', {full: false});
    await sales.run();
    await sales.reads({partner_id: CUSTOMER});
    assert.equal(await sales.next(), '행동 마치기');
    await sales.press('run_finish_step');
    await sales.fill({memo: '링바인더 40개와 보관 상자 20개, 다음 주까지', next_action: '견적 보내기', next_date: day(0)});
    await sales.shot('4-finish', {full: false});
    await sales.run();
    await sales.reads({next_action: '견적 보내기'});
    await sales.shot('5-chance');
  },

  async 'the quotation knows the customer, and its prices come from the products'() {
    await sales.press('run_quote');
    made.order = await sales.saved('sale.order');
    await sales.press('edit');
    await sales.addLine('line_ids', {product_id: 'FIL-RB', quantity: '40'});
    await sales.addLine('line_ids', {product_id: 'FIL-PB', quantity: '20', discount: '5'});
    // 40 x 4,900 + 20 x 3,900 less 5 %
    assert.deepEqual(await sales.texts('madang-totals dd'), ['₩270,100', '₩27,010', '₩297,110']);
    await sales.shot('6-quotation-edit');
    await sales.save();
    await sales.saved('sale.order');
    assert.equal(await sales.next(), '보냄으로 표시');
    await sales.press('run_send');
    await sales.reads({state: '견적 보냄'});
    await sales.shot('7-quotation');
  },

  async 'a yes makes it an order, wins the chance and plans the delivery'() {
    assert.equal(await sales.next(), '주문 확정');
    await sales.press('run_confirm');
    await sales.shot('8-confirm', {full: false});
    await sales.run();
    await sales.reads({state: '주문'});
    assert.match(await sales.text('madang-flow'), /출고 진행 중 OUT\d{4}-\d+/);
    await sales.shot('9-order');
    await sales.visit(`form/crm.lead/${made.lead}`);
    await sales.reads({state: '수주', expected_revenue: '₩270,100'});
    await sales.shot('10-won');
  },

  async 'the storekeeper sends what fits into the car today, the rest stays planned'() {
    await stock.today();
    await stock.take('오늘 보낼 것', CUSTOMER, 'a');
    await stock.shot('11-delivery');
    assert.equal(await stock.next(), '출고 완료');
    await stock.press('run_enter');
    const [binders] = await stock.lines('moves');
    await stock.fillLine(binders, {quantity: '25'});
    await stock.shot('12-quantities', {full: false});
    await stock.run();
    await stock.reads({state: '완료'});
    assert.match(await stock.text('madang-flow'), /나머지 진행 중 OUT\d{4}-\d+/);
    await stock.shot('13-sent');
  },

  async 'the seller invoices what has gone'() {
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({delivery_state: '일부 출고', invoice_state: '청구할 것'});
    assert.equal(await sales.next(), '송장 만들기');
    await sales.shot('14-order-sent');
    await sales.press('run_invoice');
    made.first = await sales.saved('account.move');
    // 25 binders and all boxes
    assert.deepEqual((await sales.texts('madang-totals dd')).slice(0, 3), ['₩196,600', '₩19,660', '₩216,260']);
    await sales.shot('15-invoice');
  },

  async 'the accountant posts it and gets the money in two parts'() {
    await account.today();
    await account.take('전기할 초안', CUSTOMER);
    await account.visit(`form/account.move/${made.first}`);
    await account.reads({state: '전기됨', payment_state: '미결'});
    assert.equal(await account.next(), '수금');
    await account.press('run_pay');
    await account.fill({amount: '100000'});
    await account.shot('16-pay', {full: false});
    await account.run();
    await account.reads({payment_state: '일부 결제'});
    assert.equal((await account.texts('madang-totals dd')).at(-1), '₩116,260');
    await account.shot('17-part-paid');
    await account.press('run_pay');
    assert.equal(await account.value('dialog[open] [data-a2ui-id="amount"] input'), '116,260');
    await account.run();
    await account.reads({payment_state: '완결'});
    await account.shot('18-paid');
  },

  async 'the rest goes the same way, and then nothing is open'() {
    await stock.click('madang-flow a[href*="stock.transfer"]');
    await stock.press('run_complete');
    await stock.reads({state: '완료'});
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({delivery_state: '출고 완료', invoice_state: '청구할 것'});
    await sales.press('run_invoice');
    made.second = await sales.saved('account.move');
    assert.equal((await sales.texts('madang-totals dd'))[2], '₩80,850');
    await account.visit(`form/account.move/${made.second}`);
    await account.press('run_post');
    await account.press('run_pay');
    await account.run();
    await account.reads({payment_state: '완결'});
    await sales.visit(`form/sale.order/${made.order}`);
    await sales.reads({delivery_state: '출고 완료', invoice_state: '청구 완료', invoiced_total: '₩297,110'});
    await sales.shot('19-order-done');
    await account.visit(`form/sale.order/${made.order}`);
    await account.shot('20-order-for-account');
  },

  async 'the books agree'() {
    await booksAgree(account);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

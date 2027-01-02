// Works with the base data as people do, in the real page on the real program: every screen, every kind of field, mistakes,
// two people at one record, and a program that is killed. Needs a release build of the program and the built assets.
// Usage: node web/test/e2e-base.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/real.
import assert from 'node:assert/strict';
import {openOffice} from './real/office.mjs';

const office = await openOffice('real');
const boss = await office.person('admin');
const {page} = boss;
/** The same administrator at the administration, with a login of its own. */
const root = await office.person('root', office.administration);
/** Someone who may change partners but not products, made by the first check that needs him. */
let clerk;
let clerkPassword = `check-${crypto.randomUUID()}`;

/** A number with the right check digit at a tax office that doesn't exist. */
function businessNumber(serial) {
  const digits = [...`00013${String(serial).padStart(4, '0')}`].map(Number);
  const sum = digits.reduce((total, digit, i) => total + digit * [1, 3, 7, 1, 3, 7, 1, 3, 5][i], Math.floor(digits[8] * 5 / 10));
  const all = [...digits, (10 - sum % 10) % 10].join('');
  return `${all.slice(0, 3)}-${all.slice(3, 5)}-${all.slice(5)}`;
}

const table = person => person.rows();
/** No picture is taken while a message is fading in or out. */
const calm = person => person.page.wait(`!document.querySelector('.shell-notice')`, 12000);

const partner = {number: businessNumber(7)};
const product = {};
/** Its last digit is one off. */
const wrongNumber = partner.number.replace(/\d$/, digit => (Number(digit) + 1) % 10);

// All lists of the administration. What a synchronization has written down is for nobody to change, and employees are changed
// in the office.
const ADMINISTERED = ['hr.directory', 'ir.access', 'ir.connection', 'ir.extra', 'ir.outgoing', 'ir.sequence', 'res.company', 'res.country', 'res.currency', 'res.groups', 'res.users'];
// What the invented company does without until somebody begins with it.
const NOT_BEGUN = ['commerce.catalog', 'commerce.channel', 'commerce.key', 'commerce.site', 'commerce.watch', 'job.grade', 'segment.first', 'segment.segment'];
const ONLY_READ = ['hr.employee', 'hr.sync.held', 'hr.sync.run'];

/** Opens a stage of the rail with all its groups. Gives the addresses below it. */
async function openStage(person, stage) {
  await person.click(`${stage} > a`);
  const folded = '.rail .rail-group[aria-expanded="false"]';
  while (await person.count(folded)) await person.click(folded);
  return person.page.js(`[...document.querySelectorAll('.rail ul ul a')].map(a => a.getAttribute('href').slice(2))`);
}

/** Goes through all that these stages of the rail offer. Gives the lists whose records can be changed, and the others. */
async function walk(person, folder, stages) {
  const places = [];
  for (const stage of stages) places.push(...await openStage(person, stage));
  await person.shot(`${folder}rail-open`, {full: false});
  const changed = new Set(), read = new Set(), empty = [];
  for (const place of places) {
    const [kind, name] = place.split('?')[0].split('/');
    await person.visit(place);
    await person.shot(`${folder}${name}/${kind}`);
    if (kind !== 'list') continue;
    if (!(await person.count('tr[data-id]'))) {
      empty.push(name);
      // Others make these, never a person here.
      if (!(await person.count(person.at('new')))) {
        read.add(name);
        continue;
      }
      changed.add(name);
      await person.press('new');
      await person.shot(`${folder}${name}/new`);
      await person.press('discard');
      continue;
    }
    await person.click('tr[data-id] td:not(.check)');
    await person.shot(`${folder}${name}/read`);
    if (!(await person.count(person.at('edit')))) {
      read.add(name);
      continue;
    }
    changed.add(name);
    await person.press('edit');
    await person.shot(`${folder}${name}/edit`);
    await person.press('discard');
    assert.equal(await person.count('.doc-actions'), 0, `${name} is still open for changes`);
    await person.visit(place);
    if (!(await person.count(person.at('new')))) continue;
    await person.press('new');
    await person.shot(`${folder}${name}/new`);
    await person.press('discard');
  }
  person.quiet();
  return {changed: [...changed].sort(), read: [...read].sort(), empty: empty.sort()};
}

await office.work({
  async 'a wrong password is refused, the right one opens the home screen'() {
    await boss.open('home');
    await boss.shows('.login');
    await boss.shot('login');
    await boss.signIn('admin', 'not this one');
    assert.match(await boss.text('#login-error'), /맞지 않습니다/);
    await boss.shot('login-refused');
    await page.type(office.password);
    await page.key('Enter');
    await boss.shown('home');
    await boss.shot('home');
    boss.quiet();
  },

  async 'every screen opens, for reading, changing and making new'() {
    // The base data is the last stage of the rail.
    const base = '.rail > ul > li:last-child';
    await boss.click(`${base} > a`);
    await boss.shot('rail', {full: false});
    assert.equal(await boss.count('.rail .rail-group[aria-expanded="true"]'), 1, 'only the group of this screen is open');
    const daily = await walk(boss, '', [base]);
    assert.deepEqual(daily.read, ['commerce.key']);
    assert.deepEqual(daily.empty, NOT_BEGUN);
    assert.ok(daily.changed.length >= 13, `only ${daily.changed}`);
    assert.deepEqual(daily.changed.filter(name => ADMINISTERED.includes(name)), []);
    assert.ok(daily.changed.includes('res.currency.rate'));
    await root.open('home');
    await root.signIn('admin', office.password);
    await root.shown('home');
    await root.shot('admin/home');
    // A connector gets a token, which is shown this once. Its account isn't one of the people.
    await root.visit('list/ir.connection');
    await root.press('new');
    await root.fill({name: '메일'});
    await root.save();
    const connection = `form/ir.connection/${await root.saved('ir.connection')}`;
    await root.shot('admin/ir.connection/closed');
    await root.press('help');
    await root.shows('dialog[open]');
    assert.match(await root.value('dialog[open] textarea'), /^madang_c\d+_[0-9a-f]{64}$/);
    await root.shot('admin/ir.connection/token', {full: false});
    await root.click('dialog[open] button[data-primary]');
    await root.visit(connection);
    assert.equal(await root.count(root.at('run_new_token')), 0);
    await root.visit('list/res.users');
    assert.ok(!(await root.rows()).some(row => row.includes('메일')));
    // Nothing leaves for a machine until somebody says so here.
    await root.visit('form/ir.outgoing/new');
    await root.fill({model: 'sale.order', field: 'note'});
    await root.save();
    await root.saved('ir.outgoing');
    const {changed, read, empty} = await walk(root, 'admin/', [2, 3, 4, 5].map(n => `.rail > ul > li:nth-child(${n})`));
    assert.deepEqual(changed, ADMINISTERED);
    assert.deepEqual(read, ONLY_READ);
    assert.deepEqual(empty, ['ir.extra']);
    assert.equal(await root.count('.rail > ul > li'), 6, 'the last one has the modules, which have their own check');
    assert.equal(await root.page.js('document.title.endsWith("마당 관리")'), true);
    assert.equal(await boss.page.js('document.title.endsWith("마당")'), true);
    boss.quiet();
  },

  async 'a new partner says what is missing and what is wrong, and keeps the rest'() {
    await boss.visit('list/res.partner');
    await boss.press('new');
    await boss.fill({phone: '02-0000-7001', business_number: wrongNumber});
    await boss.save();
    assert.match(await boss.text(`${boss.at('name')} .field-error`), /./);
    await boss.shot('partner/1-missing');
    await boss.fill({name: '가온누리 가상상사'});
    await boss.save();
    assert.match(await boss.text(`${boss.at('business_number')} .field-error`), /사업자등록번호/);
    assert.equal(await boss.value(`${boss.at('phone')} input`), '02-0000-7001');
    await boss.shot('partner/2-wrong-number');
    boss.quiet();
  },

  async 'a partner is saved with every kind of field and lines'() {
    await boss.fill({
      business_number: partner.number, is_customer: true, user_id: '관리자', tag_ids: ['도매상', '기업'],
      mobile: '010-0000-7001', email: 'office7001@partner.example', website: 'www.gaon.example',
      zip: '00107', state_id: '경기도', city: '가상시', street: '모의로 7', street2: '2층',
      representative: '가대표', business_type: '도매', business_item: '문구', pricelist_id: '기본', note: '첫 줄\n둘째 줄',
    });
    await boss.addLine('child_ids', {name: '가담당', type: 'contact', position: '과장', phone: '02-0000-7002', email: 'person7002@partner.example'});
    await boss.addLine('child_ids', {name: '제1창고', type: 'delivery', phone: '02-0000-7003'});
    await boss.shot('partner/3-filled');
    await boss.save();
    partner.id = await boss.saved('res.partner');
    await boss.shot('partner/4-saved');
    assert.match(await boss.text(boss.at('header')), /C\d+/);
    await boss.reads({
      header: '가온누리 가상상사', business_number: partner.number, is_customer: '예', user_id: '관리자', tag_ids: '도매상', email: 'office7001@partner.example',
      state_id: '경기도', street2: '2층', pricelist_id: '기본 가격표', note: '둘째 줄',
    });
    assert.deepEqual((await boss.texts(`${boss.at('child_ids')} tbody tr`)).length, 2);
    boss.quiet();
  },

  async 'a partner is changed, a line goes, the history tells it'() {
    await boss.press('edit');
    await boss.fill({name: '가온누리 모의상사', city: '나눔시', note: '한 줄'});
    await boss.click(`${boss.at('child_ids')} tr[data-row]:nth-of-type(2) [data-remove]`);
    await boss.save();
    await boss.saved('res.partner');
    await boss.reads({header: '가온누리 모의상사', city: '나눔시', note: '한 줄'});
    assert.equal(await boss.count(`${boss.at('child_ids')} tbody tr`), 1);
    assert.match(await boss.text('madang-timeline'), /가온누리 가상상사.*가온누리 모의상사/, 'the old and the new name');
    await page.click('madang-timeline textarea');
    await page.type('전화로 확인했습니다.');
    await boss.click('madang-timeline button');
    assert.match(await boss.text('madang-timeline'), /전화로 확인했습니다\./);
    assert.equal(await boss.value('madang-timeline textarea'), '');
    await calm(boss);
    await boss.shot('partner/5-history');
    boss.quiet();
  },

  async 'the same business number is a warning, not an error'() {
    await boss.visit('form/res.partner/new');
    await boss.fill({name: '두 번째 가온', business_number: partner.number});
    await boss.save();
    await boss.saved('res.partner');
    assert.match(await boss.text('madang-notice'), /번호가 같은 거래처/);
    await boss.shot('partner/6-same-number');
    await boss.press('run_delete');
    await boss.shows('dialog[open]');
    await boss.shot('partner/7-delete', {full: false});
    await boss.click('dialog[open] [data-kind="danger"]:not(dialog:not([open]) *)');
    await boss.shown('list/res.partner');
    assert.ok(!(await table(boss)).some(row => row.includes('두 번째 가온')));
    boss.quiet();
  },

  async 'a product is saved with numbers, choices and checks'() {
    await boss.visit('form/product.product/new');
    await boss.fill({name: '가상 색연필 12색', category_id: '필기구', unit_id: '세트', list_price: '12a'});
    await boss.save();
    assert.match(await boss.text(`${boss.at('list_price')} .field-error`), /숫자/);
    assert.equal(await boss.value(`${boss.at('list_price')} input`), '12a');
    await boss.shot('product/1-no-number');
    await boss.fill({list_price: '12500', cost: '7300.5', barcode: '2000000000015', weight: '0.21', volume: '0.0004', can_buy: false, sale_text: '열두 가지 색', note: '시험 상품'});
    await boss.save();
    assert.ok((await boss.errors()).length, 'the barcode is taken');
    assert.match(await boss.text(`${boss.at('barcode')} .field-error`), /./);
    await boss.shot('product/2-barcode-taken');
    await boss.fill({barcode: '2000000007014'});
    await boss.save();
    product.id = await boss.saved('product.product');
    await boss.reads({header: '가상 색연필 12색', category_id: '필기구', unit_id: '세트', list_price: '12,500', barcode: '2000000007014', weight: '0.21', sale_text: '열두 가지 색'});
    await boss.shot('product/3-saved');
    boss.quiet();
  },

  async 'the form of a product answers while it is filled in'() {
    await boss.press('edit');
    await boss.fill({type: 'service'});
    assert.equal(await boss.count(`${boss.at('is_stocked')} input:checked`), 0, 'a service has no stock');
    await boss.press('discard');
    await boss.press('edit');
    await boss.fill({unit_id: '박스'});
    assert.match(await boss.toast(), /새 단위로 바뀌지 않습니다/);
    await boss.shot('product/4-other-unit', {full: false});
    await boss.press('discard');
    await boss.reads({type: '물품', unit_id: '세트'});
    boss.quiet();
  },

  async 'options make products'() {
    await boss.visit('form/product.template/new');
    await boss.fill({name: '가상 앞치마', list_price: '9000'});
    for (const [value, extra] of [['검정', '0'], ['파랑', '500']]) await boss.addLine('option_ids', {value_id: value, extra});
    await boss.shot('product/5-options');
    await boss.save();
    await boss.saved('product.template');
    const made = await boss.texts(`${boss.at('variant_ids')} tbody tr`);
    assert.equal(made.length, 2, made.join());
    assert.ok(made.some(row => row.includes('파랑') && row.includes('9,500')), made.join());
    await boss.shot('product/6-variants');
    boss.quiet();
  },

  async 'a list is searched, filtered, sorted, grouped and leafed through'() {
    await boss.visit('list/res.partner');
    const all = (await table(boss)).length;
    await page.click('madang-filter cds-ng-search');
    await page.type('가온누리');
    await page.wait(`document.querySelectorAll('tr[data-id]').length === 1`);
    await boss.settled();
    await boss.click('[data-facet="vendor"]');
    assert.equal(await boss.count('tr[data-id]'), 0);
    await boss.shot('list/1-nothing-found');
    await boss.click('[data-clear]');
    await boss.click('[data-facet="customer"]');
    const customers = (await table(boss)).length;
    assert.ok(customers > 0 && customers !== all, `${customers} of ${all}`);
    await boss.click('[data-facet="vendor"]');
    assert.ok((await table(boss)).length > customers, 'facets of one group add up');
    await boss.shot('list/2-facets');
    await boss.visit('list/product.product');
    await boss.click('[data-sort="price"]');
    const prices = (await boss.texts('madang-table tr[data-id] td:nth-child(4)')).map(text => Number(text.replaceAll(',', '')));
    assert.deepEqual(prices, [...prices].sort((a, b) => a - b));
    await boss.click('[data-sort="price"]');
    assert.match((await table(boss))[0], /DEV-LM/);
    await boss.choose('select[data-group]', 'category_id');
    await boss.settled();
    await boss.shows('.group-row');
    assert.equal(await boss.count('tr[data-id]'), 0);
    await boss.click('.group-row button');
    assert.ok(await boss.count('tr[data-id]'));
    await boss.shot('list/3-groups');
    await root.visit('list/ir.access');
    const first = (await table(root))[0];
    await root.click('[data-page="next"]');
    assert.notEqual((await table(root))[0], first);
    await root.shot('list/4-second-page');
    root.quiet();
    boss.quiet();
  },

  async 'the board and the chart show the same list'() {
    await boss.visit('list/product.product');
    await boss.click('[data-view="board"]');
    await boss.shows('madang-board .board-card');
    await boss.shot('list/5-board');
    const card = '[PAP-A3-75]';
    const id = await page.js(`[...document.querySelectorAll('.board-card')].find(c => readable(c).includes('${card}')).dataset.id`);
    const lane = () => page.js(`document.querySelector('.board-card[data-id="${id}"]').closest('[data-column]').dataset.column`);
    const from = await lane();
    const move = async to => {
      await page.click(`.board-slot:has([data-id="${id}"]) .board-move`);
      await boss.click(`.board-move-menu:popover-open [data-to="${to}"]`);
    };
    await page.click(`.board-slot:has([data-id="${id}"]) .board-move`);
    await boss.shot('list/6-board-menu', {full: false});
    const to = await page.js(`document.querySelector('.board-move-menu:popover-open [data-to]:not([data-to="${from}"]):not([disabled])').dataset.to`);
    await boss.click(`.board-move-menu:popover-open [data-to="${to}"]`);
    assert.equal(await lane(), to);
    await move(from);
    assert.equal(await lane(), from);
    await boss.click('[data-view="chart"]');
    await boss.shows('madang-chart .chart-plot');
    await boss.shot('list/7-chart');
    await page.js(`document.querySelector('madang-chart .chart-interaction').focus()`);
    await page.key('ArrowRight');
    await page.key('Enter');
    await boss.settled();
    await boss.shows('tr[data-id]');
    await boss.shot('list/8-behind-a-bar');
    boss.quiet();
  },

  async 'the command line finds screens, commands and records'() {
    await boss.command('ㄱㄹㅊ', '거래처');
    await boss.shown('list/res.partner');
    await boss.command('가온누리');
    await boss.shown(`form/res.partner/${partner.id}`);
    await page.click('.command cds-ng-search');
    await page.type('A4');
    await page.wait(`document.querySelectorAll('.command-hits [role=option]').length > 1`);
    await boss.shot('command', {full: false});
    await page.key('Escape');
    await page.key('Escape');
    boss.quiet();
  },

  async 'back and forward, and a question before changes are lost'() {
    await boss.visit('list/product.product');
    await boss.click('[data-facet="bought"]');
    await boss.click('tr[data-id] td:not(.check)');
    const form = await boss.location();
    assert.match(form, /^form\/product\.product\//);
    await page.js('history.back()');
    await boss.shown('list/product.product');
    assert.equal(await boss.count('[data-facet="bought"][aria-pressed="true"]'), 1, 'the list is as it was left');
    await page.js('history.forward()');
    await boss.shown(form);
    await boss.press('edit');
    await boss.fill({note: '저장하지 않은 말'});
    await page.js('history.back()');
    await boss.shows('dialog[open]');
    await boss.shot('unsaved', {full: false});
    await page.key('Escape');
    await page.wait(`!document.querySelector('dialog[open]')`);
    await boss.settled();
    assert.equal(await boss.value(`${boss.at('note')} textarea`), '저장하지 않은 말');
    await boss.press('discard');
    boss.quiet();
  },

  async 'a price is explained by the report'() {
    await boss.visit('report/base.price_check');
    await boss.fill({product: 'PAP-A4-75', quantity: '10'});
    await boss.shows('tbody tr');
    await boss.shot('price-check');
    assert.match(await boss.text('tbody'), /기본 가격표/);
    boss.quiet();
  },

  async 'a price for one product is agreed with the keyboard, and the report knows it'() {
    await boss.command('도매 가격표');
    assert.equal(await boss.title(), '가격표 도매 가격표');
    await page.js(`document.querySelector('${boss.at('run_add_rule')} button').focus()`);
    await page.key('Enter');
    await boss.shows('dialog[open]');
    await boss.settled();
    await page.type('색연필');
    await page.wait(`[...document.querySelectorAll('.record-hits [role=option]')].some(h => readable(h).includes('가상 색연필 12색')) && !document.querySelector('.record-field [role=status]')`);
    await page.key('Enter');
    await boss.fill({price: '11000', percent: '5'});
    await boss.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await boss.settled();
    assert.match(await boss.text('dialog[open] madang-notice'), /표시한 곳/);
    assert.match(await boss.text('dialog[open] .field-error'), /하나만/);
    assert.ok(await page.js(`document.activeElement.closest('dialog[open]') && document.activeElement.getAttribute('aria-invalid') === 'true'`), 'the marked input can be corrected at once');
    await boss.shot('price/1-two-prices', {full: false});
    await boss.fill({percent: ''});
    await page.key('Enter');
    await page.wait(`!document.querySelector('dialog[open]')`);
    await boss.settled();
    assert.equal(await page.js(`document.activeElement.closest('[data-a2ui-id]')?.dataset.a2uiId`), 'run_add_rule', 'the next rule can follow at once');
    assert.ok((await boss.texts(`${boss.at('rule_ids')} tbody tr`)).some(row => row.includes('색연필') && row.includes('11,000')));
    await calm(boss);
    await boss.shot('price/2-rule');
    await boss.visit('report/base.price_check');
    await boss.fill({product: '색연필', quantity: '3'});
    await boss.shows('tbody tr');
    const agreed = (await boss.texts('tbody tr')).find(row => row.startsWith('도매 가격표'));
    assert.match(agreed, /₩11,000 ?₩33,000/);
    await boss.shot('price/3-report');
    boss.quiet();
  },

  async 'a new person gets rights and a password, and sees only what is his'() {
    await root.visit('form/res.users/new');
    await root.fill({name: '나직원', login: 'clerk', email: 'clerk@mosang.example', group_ids: '거래처 관리'});
    await root.save();
    await root.saved('res.users');
    // As long as there is no password, the button stands in the warning that says so.
    assert.equal(await root.count(root.at('run_reset_password')), 0);
    await root.press('help');
    await root.shows('dialog[open]');
    await root.shot('user/1-password', {full: false});
    await root.page.click('dialog[open] input');
    await root.page.type('short');
    await root.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    assert.match(await root.text('dialog[open] madang-notice'), /8자 이상/);
    await root.shot('user/2-password-refused', {full: false});
    await root.page.js(`document.querySelector('dialog[open] input').select()`);
    await root.page.type(clerkPassword);
    await root.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await root.page.wait(`!document.querySelector('dialog[open]')`);
    root.quiet();

    clerk = await office.person('clerk');
    await clerk.open('home');
    await clerk.signIn('clerk', clerkPassword);
    await clerk.shown('home');
    await clerk.visit('list/product.product');
    assert.equal(await clerk.count(clerk.at('new')), 0, 'he may not make products');
    await clerk.click('tr[data-id] td:not(.check)');
    assert.equal(await clerk.count(clerk.at('edit')), 0, 'he may not change products');
    await clerk.shot('user/3-may-only-read');
    await clerk.visit('list/res.partner');
    assert.equal(await clerk.count(clerk.at('new')), 1);
    clerk.quiet();
  },

  async 'he changes his own password with the keyboard'() {
    const own = clerk.page;
    await own.js(`document.querySelector('.account summary').focus()`);
    await own.key('Enter');
    await clerk.shows('.account[open] .account-link');
    await own.key('Tab');
    await own.key('Enter');
    await own.wait(`readable(document.querySelector('madang-page-header h1'))?.includes('나직원')`);
    await clerk.settled();
    await clerk.press('run_change_password');
    await clerk.shows('dialog[open]');
    const next = `check-${crypto.randomUUID()}`;
    await own.type('not this one');
    await own.key('Tab');
    await own.type(next);
    await own.key('Enter');
    await clerk.settled();
    assert.match(await clerk.text('dialog[open] madang-notice'), /비밀번호/);
    await clerk.shot('user/4-wrong-password', {full: false});
    await clerk.write(`${clerk.at('current')} input`, clerkPassword);
    await clerk.write(`${clerk.at('password')} input`, next);
    await clerk.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
    await own.wait(`!document.querySelector('dialog[open]')`);
    await clerk.settled();
    await clerk.shot('user/5-own-account');
    await clerk.signOut();
    await clerk.signIn('clerk', clerkPassword);
    assert.match(await clerk.text('#login-error'), /맞지 않습니다/, 'the old one is worth nothing');
    clerkPassword = next;
    await clerk.signIn('clerk', clerkPassword);
    await clerk.shows('madang-shell');
    clerk.quiet(/401/);
  },

  async 'two people change one partner: the second is told and loses nothing'() {
    const place = `form/res.partner/${partner.id}`;
    for (const person of [boss, clerk]) {
      await person.visit(place);
      await person.press('edit');
    }
    await boss.fill({phone: '02-0000-7010'});
    await clerk.fill({phone: '02-0000-7020', website: 'clerk.example'});
    await boss.save();
    await boss.saved('res.partner');
    await clerk.save();
    assert.match(await clerk.text('madang-notice'), /다른 사람/);
    assert.equal(await clerk.value(`${clerk.at('website')} input`), 'clerk.example');
    await clerk.shot('conflict');
    await boss.visit('home');
    await boss.visit(place);
    await boss.reads({phone: '02-0000-7010'});
    clerk.quiet();
    boss.quiet();
  },

  async 'phones and dark rooms'() {
    for (const [name, width, scheme] of [['phone', 390, 'light'], ['dark', 1280, 'dark'], ['phone-dark', 390, 'dark']]) {
      await page.size(width, width < 500 ? 844 : 900);
      await page.scheme(scheme);
      for (const [screen, place] of [
        ['partners', 'list/res.partner'], ['partner', `form/res.partner/${partner.id}`], ['products', 'list/product.product'], ['new', 'form/product.template/new'],
      ]) {
        await boss.visit(place);
        await boss.shot(`${name}/${screen}`);
      }
      await boss.press('discard');
      await boss.visit('list/product.product?view=board');
      await boss.shot(`${name}/board`);
    }
    await page.size(1280);
    await page.scheme('light');
    boss.quiet();
  },

  async 'what was saved is there after the program was killed'() {
    await boss.signOut();
    assert.equal(await boss.count('madang-shell'), 0);
    await office.restart('SIGKILL');
    await boss.open(`form/res.partner/${partner.id}`);
    await boss.signIn('admin', office.password);
    await boss.shown(`form/res.partner/${partner.id}`);
    await boss.reads({header: '가온누리 모의상사', city: '나눔시', phone: '02-0000-7010', business_number: partner.number});
    await boss.visit(`form/product.product/${product.id}`);
    await boss.reads({header: '가상 색연필 12색', list_price: '12,500', cost: '7,300.5'});
    await boss.visit('home');
    boss.quiet(/401/);
  },

  async 'every answer keeps to the protocol and the program has nothing to complain about'() {
    console.log(`     ${office.checkMessages()} visits checked`);
    office.clean();
  },
});

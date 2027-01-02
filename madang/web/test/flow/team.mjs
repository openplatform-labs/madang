// The people of the demo company, each with a browser of his own and no more rights than his role, and the questions that
// every part of `e2e-flow.mjs` asks at its end: do the books agree with the goods and with themselves?
import assert from 'node:assert/strict';
import {openOffice} from '../real/office.mjs';

const ACCOUNT = {goods: '1210', receivable: '1110', payable: '2010', vatOwed: '2050', vatPaid: '1160'};

/** `logins` are demo users, and `root` is the user `admin` at the administration. Gives the office with `team`, one person for each. */
export async function openTeam(name, logins) {
  const office = await openOffice(`flow/${name}`);
  return {office, team: await openTeamOf(office, logins)};
}

/** The same in an office that is open. */
export async function openTeamOf(office, logins) {
  const team = {};
  for (const login of logins) team[login] = withWork(await office.person(login, login === 'root' ? office.administration : office.address), office);
  return team;
}

const queue = title => `[...document.querySelectorAll('.work-queue')].find(q => readable(q.querySelector('h2')) === ${JSON.stringify(title)})`;

/** What people do again and again in this part of the checks. */
function withWork(person, office) {
  const work = {
    async arrive() {
      await person.open('home');
      await person.signIn(person.label === 'root' ? 'admin' : person.label, office.password);
      await person.shown('home');
    },
    /** Reads the home screen anew. */
    async today() {
      await person.click('.rail a[href="#/home"]');
      await person.shown('home');
    },
    /** The button in the header that stands out: the next thing to do. */
    next: () => person.text('madang-page-header [data-header-action="primary"] button'),
    /** The number in the title of a document. */
    number: async () => (await person.title()).match(/\S+-\d+/)[0],
    /** A row of the sums below the lines, counted from 0: untaxed, tax, total. */
    amount: async place => number((await person.texts('madang-totals dd'))[place]),
    async run(button = '[data-kind="primary"]:not(dialog:not([open]) *)') {
      await person.click(`dialog[open] ${button}`);
      await person.page.wait(`!document.querySelector('dialog[open]')`);
      await person.settled();
    },
    /** The ids of the lines in a table of a form or a dialog. */
    lines: field => person.page.js(`[...document.querySelectorAll('${person.at(field)} [data-row]')].map(e => e.dataset.row)`),
    /** The lines of such a table as text. */
    rowsOf: field => person.page.js(`[...document.querySelectorAll('${person.at(field)} [data-row]')].map(r => [...r.children].map(c => readable(c)).join(' '))`),
    /** The same as cells by the headings of their columns. A column in which nobody has anything isn't there. */
    cellsOf: field => person.page.js(`(table => { const heads = [...table.querySelectorAll('thead th')].map(readable);
      return [...table.querySelectorAll('[data-row]')].map(r => Object.fromEntries([...r.children].map((c, i) => [heads[i], readable(c)]))); })(document.querySelector('${person.at(field)}'))`),
    /** Opens the row with these words in the list on the screen. */
    async openRow(words) {
      const id = await person.page.js(`[...document.querySelectorAll('madang-table tr[data-id]')].find(r => readable(r).includes(${JSON.stringify(words)}))?.dataset.id`);
      assert.ok(id, `no ${words} in the list`);
      await person.click(`madang-table tr[data-id="${id}"] td:not(:has(input))`);
    },
    /** How many wait in the queue with this title on the home screen. */
    waiting: title => person.page.js(`(q => !q ? 0 : Number(readable(q.querySelector('header strong')).replace(/\\D/g, '')))(${queue(title)})`),
    /** Presses the button of the row with these words in a queue on the home screen, or opens its document with `a`. */
    async take(title, words, what = '[data-action]') {
      const found = await person.page.js(`(q => { const row = [...q.querySelectorAll('li[data-id]')].find(e => readable(e).includes(${JSON.stringify(words)}));
        row?.querySelector(${JSON.stringify(what)}).setAttribute('data-taken', ''); return row ? '' : readable(q); })(${queue(title)})`);
      assert.equal(found, '', `no ${words} in "${title}"`);
      await person.click('[data-taken]');
    },
    /** Opens what a figure on the home screen has counted. */
    async follow(title) {
      const found = await person.page.js(`(a => { a?.setAttribute('data-taken', ''); return Boolean(a); })([...document.querySelectorAll('madang-stat h3 a')].find(a => readable(a) === ${JSON.stringify(title)}))`);
      assert.ok(found, `no figure "${title}"`);
      await person.click('[data-taken]');
    },
  };
  return Object.assign(person, work);
}

const number = words => Number((words || '0').replace(/[^\d.-]/g, ''));

/** The rows of the table on the screen by the text of their first cell, the last one being its totals. */
const tableOf = async person => new Map(await person.page.js(
  `[...document.querySelectorAll('madang-table tbody tr, madang-table tfoot tr')].map(r => [...r.children].map(c => readable(c))).map(c => [c[0], c])`));

const balanceIn = (trial, code) => {
  const row = [...trial.values()].find(cells => cells[0].startsWith(code)) ?? [];
  return number(row[1]) - number(row[4]);
};

/** The balance of an account today, less than zero if it is a credit. */
export async function balanceOf(accountant, code) {
  await accountant.visit('report/account.trial');
  return balanceIn(await tableOf(accountant), code);
}

/** Debit and credit are the same, and the accounts of goods, partners and VAT have what their lists say. */
export async function booksAgree(accountant) {
  await accountant.visit('report/account.trial');
  const trial = await tableOf(accountant);
  const [, debit, allDebit, allCredit, credit] = trial.get('합계').map(number);
  assert.ok(debit > 0);
  assert.equal(debit, credit, 'debit and credit balances');
  assert.equal(allDebit, allCredit, 'debit and credit sums');
  const balance = code => balanceIn(trial, code);
  await accountant.shot('books-trial');

  await accountant.visit('list/stock.value');
  const goods = number(await accountant.text('madang-table .totals-row td.num:has(.record-sum)'));
  assert.equal(goods, balance(ACCOUNT.goods), 'goods in stock and in the books');

  for (const [side, sign] of [['receivable', 1], ['payable', -1]]) {
    await accountant.visit(`report/account.${side}`);
    const open = (await tableOf(accountant)).get('합계').map(number);
    assert.equal(open.at(-1), sign * balance(ACCOUNT[side]), `${side} by partner and in the books`);
    await accountant.shot(`books-${side}`);
  }

  await accountant.visit('report/account.vat');
  await accountant.fill({since: '2000-01-01'});
  const vat = await tableOf(accountant);
  const tax = name => number(vat.get(name)[4]);
  assert.equal(tax('매출 계'), -balance(ACCOUNT.vatOwed), 'VAT on sales');
  assert.equal(tax('매입 계'), balance(ACCOUNT.vatPaid), 'VAT on purchases');
  // Who has paid more than he owes gets the rest back.
  const due = vat.has('낼 세액') ? tax('낼 세액') : -tax('돌려받을 세액');
  assert.equal(due, tax('매출 계') - tax('매입 계'));
  await accountant.shot('books-vat');
}

/** The day `days` after today in Korea. */
export const day = days => new Date(Date.now() + days * 86400000 + 9 * 3600000).toISOString().slice(0, 10);

/** The last step of each part. */
export function finish(office, people) {
  return async () => {
    for (const person of people) person.quiet();
    console.log(`     ${office.checkMessages()} visits checked`);
    office.clean();
  };
}

/** A channel with these goods, or with those of a catalog that is there, and the site that opens it. Gives the code of the site. */
export async function openChannel(admin, name, terms, catalog) {
  if (typeof catalog === 'object') {
    await admin.visit('form/commerce.catalog/new');
    await admin.fill(catalog);
    await admin.save();
    await admin.saved('commerce.catalog');
  }
  await admin.visit('form/commerce.channel/new');
  await admin.fill({name, ...terms, catalog_ids: catalog.name ?? catalog});
  await admin.save();
  await admin.saved('commerce.channel');
  await admin.visit('form/commerce.site/new');
  await admin.fill({name, channel_id: name});
  await admin.save();
  await admin.saved('commerce.site');
  const code = await admin.value(`${admin.at('code')} input`) ?? await admin.text(admin.at('code'));
  const [found] = code.match(/[0-9a-f]{16}/) ?? [];
  if (!found) throw new Error(`no code in '${code}'`);
  return found;
}

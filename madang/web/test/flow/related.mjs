// The line below the head of a document: what belongs to it, each with its number. People of different roles open the same
// partner, product and project, and press everything that is there. The list behind it has to show as many.
// Usage: node web/test/flow/related.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in
// web/test/out/flow/related.
import assert from 'node:assert/strict';
import {openTeam} from './team.mjs';

const {office, team} = await openTeam('related', ['sales', 'purchase', 'account', 'stock', 'project', 'director']);
const [CUSTOMER, VENDOR, GOODS, JOB] = ['푸른고래섬 문구점', '무지개못 모의제지', 'FIL-RB', '포장 설비 납품'];
const seen = {};

const line = person => person.page.js(`[...document.querySelectorAll('madang-related button')].map(e => [e.dataset.related, e.querySelector('span').textContent.trim(), Number(e.querySelector('strong').textContent.replace(/,/g, ''))])`);

/** Opens the record, presses each of its line, counts, and comes back by the way that the list shows. */
async function follow(person, model, words) {
  await person.today();
  await person.visit(`list/${model}`);
  await person.openRow(words);
  await person.shows('madang-page-header h1');
  await person.settled();
  const place = (await person.location()).split('?')[0];
  const items = await line(person);
  for (const [id, label, count] of items) {
    await person.click(`madang-related [data-related="${id}"]`);
    await person.page.wait(`document.getElementById('main').dataset.location.startsWith('list/')`);
    await person.settled();
    assert.ok(count > 0, label);
    // A page of a table has forty rows. A board says at each of its columns, also a folded one, how many are in it.
    const wide = await person.page.js(`(board => board ? [...board.querySelectorAll('small')].reduce((sum, e) => sum + (Number(readable(e).match(/^(\\d+)건$/)?.[1]) || 0), 0)
      : document.querySelectorAll('madang-table tr[data-id], .gantt-names button').length)(document.querySelector('.board-columns'))`);
    assert.equal(wide, Math.min(count, 40), `${person.label}: ${words} ${label}`);
    await person.click('madang-page-header nav a');
    await person.page.wait(`document.getElementById('main').dataset.location.startsWith(${JSON.stringify(place)})`);
    await person.settled();
  }
  assert.deepEqual(await line(person), items);
  (seen[words] ??= {})[person.label] = Object.fromEntries(items.map(([id, , count]) => [id, count]));
  console.log(`     ${person.label} ${words}: ${items.map(([, label, count]) => `${label} ${count}`).join(' · ') || '(none)'}`);
  await person.shot(`${person.label}-${model}`, {full: false});
}

await office.work({
  async 'everyone comes in'() {
    for (const person of Object.values(team)) await person.arrive();
  },
  async 'a customer, as each role knows it'() {
    for (const name of ['sales', 'account', 'director']) await follow(team[name], 'res.partner', CUSTOMER);
    const {sales, account} = seen[CUSTOMER];
    assert.ok(sales.orders > 0);
    assert.ok(account.sale_invoices > 0);
    assert.ok(!('sale_invoices' in sales) && !('open' in sales), 'who sells does not read the books');
  },
  async 'a vendor'() {
    for (const name of ['purchase', 'account']) await follow(team[name], 'res.partner', VENDOR);
    assert.ok(seen[VENDOR].purchase.purchases > 0);
  },
  async 'a product'() {
    for (const name of ['sales', 'purchase', 'stock']) await follow(team[name], 'product.product', GOODS);
    assert.ok(seen[GOODS].stock.moved > 0);
    assert.ok(!('sales' in seen[GOODS].purchase));
  },
  async 'a project'() {
    await follow(team.project, 'job.job', JOB);
    assert.ok(seen[JOB].project.work > 0);
  },
  async 'on a telephone it wraps'() {
    const {director} = team;
    await director.today();
    await director.visit('list/res.partner');
    await director.openRow(CUSTOMER);
    await director.page.size(390, 844);
    await director.settled();
    assert.ok(await director.page.js(`document.documentElement.scrollWidth <= innerWidth`));
    await director.shot('narrow', {full: false});
  },

  async 'every answer keeps to the schema, and nobody has logged an error'() {
    office.checkMessages();
    office.clean();
    for (const person of Object.values(team)) person.quiet();
  },
});

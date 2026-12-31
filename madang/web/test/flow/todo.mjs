// Somebody asks a colleague for something beside a document, and it is done from "오늘".
// Usage: node web/test/flow/todo.mjs [PROGRAM [ASSETS]], from the workspace. Pictures are left in web/test/out/flow/todo.
import assert from 'node:assert/strict';
import {day, finish, openTeam} from './team.mjs';

const {office, team} = await openTeam('todo', ['sales', 'account']);
const {sales, account} = team;
const [WHAT, QUEUE] = ['입금 약속 다시 받기', '맡은 할 일'];
const made = {};
const nameOf = async person => (await person.text('.account summary')).split(' ')[0];

await office.work({
  async 'something to do is given beside a document'() {
    for (const person of [sales, account]) await person.arrive();
    await sales.visit('list/sale.order');
    await sales.click('madang-table tr[data-id] td:not(:has(input))');
    await sales.shows('.todos');
    made.place = (await sales.location()).split('?')[0];
    await sales.click('.todos [data-new]');
    await sales.shows('dialog[open]');
    await sales.fill({what: WHAT, user: await nameOf(account), due: day(-1)});
    await sales.shot('1-give', {full: false});
    await sales.run();
    assert.ok((await sales.text('.todos')).includes(WHAT));
    await sales.shot('2-given');
  },

  async 'the colleague finds it on the first screen, sees the document and finishes it'() {
    assert.equal(await account.waiting(QUEUE), 0);
    await account.today();
    assert.equal(await account.waiting(QUEUE), 1);
    await account.shot('3-today');
    await account.take(QUEUE, WHAT, '.work-info a');
    await account.shows('.todos li');
    assert.equal((await account.location()).split('?')[0], made.place);
    await account.today();
    await account.take(QUEUE, await nameOf(sales));
    await account.settled();
    assert.equal(await account.waiting(QUEUE), 0);
  },

  async 'who has asked sees that it is done'() {
    await sales.today();
    await sales.visit(made.place);
    await sales.shows('.todos [data-over]');
    assert.ok((await sales.text('.todos [data-over]')).includes(`${await nameOf(account)} 끝냄`));
    await sales.shot('4-done');
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

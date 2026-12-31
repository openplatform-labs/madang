// Somebody asks a colleague for something beside a document, and it is done from "오늘". Each hears of what the other does.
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
    assert.equal(await account.waiting('알림'), 1);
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

  async 'who follows a document is told, and to open it is to have seen it'() {
    await sales.today();
    assert.equal(await sales.waiting('알림'), 0);
    await sales.visit(made.place);
    await sales.click('.followers button');
    await sales.shows('.followers button[aria-pressed="true"]');
    await account.visit(made.place);
    await account.shows('.timeline textarea');
    await account.click('.timeline textarea');
    await account.page.type('금요일에 입금한다고 합니다');
    await account.click('.timeline-post button');
    await account.settled();
    await sales.today();
    assert.equal(await sales.waiting('알림'), 1);
    assert.equal(await sales.text('.rail a[href="#/home"] small'), '1');
    await sales.shot('5-news');
    await sales.take('알림', '금요일에 입금한다고', '.work-info a');
    await sales.shows('.followers');
    await sales.shot('6-followed');
    assert.equal(await sales.count('.rail a[href="#/home"] small'), 0);
    await sales.today();
    assert.equal(await sales.waiting('알림'), 0);
  },

  'every answer keeps to the protocol, and nobody has anything to complain about': finish(office, Object.values(team)),
});

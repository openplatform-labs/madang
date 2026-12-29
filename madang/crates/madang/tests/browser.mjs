// The real page against the real program, in an installed Chrome with a temporary profile.
// Usage: node crates/madang/tests/browser.mjs [PROGRAM [ASSETS]]
import assert from 'node:assert/strict';
import {join} from 'node:path';
import {launch} from '../../../web/test/cdp.mjs';
import {run, start, work} from './running.mjs';

const PASSWORD = 'a-password-for-checks';
const args = ['--data', join(work, 'data')];
let it = start(args, {MADANG_ADMIN_PASSWORD: PASSWORD});
const address = await it.ready;
const page = await launch(join(work, 'chrome'));
await page.size(1280);

const text = selector => page.js(`readable(document.querySelector(${JSON.stringify(selector)}))`);
const shown = location => page.wait(
  `document.getElementById('main')?.dataset.location === ${JSON.stringify(location)} && document.getElementById('progress').hidden`);
/** With the strictest checks of the renderer. */
const open = location => page.open(`${address}/?strict#/${location}`);
const signIn = async password => {
  await page.type('admin');
  await page.key('Tab');
  await page.type(password);
  await page.key('Enter');
};
const NAME = '[data-a2ui-id="name"] input';
/** Begins a new customer. */
const write = async name => {
  await page.open('about:blank');
  await open('form/res.partner/new');
  await shown('form/res.partner/new');
  await page.click(NAME);
  await page.type(name);
};
const signInAgainAndSave = async name => {
  await page.key('s', 4);
  await page.wait(`document.querySelector('madang-dialog .login')`);
  await page.sleep(100);
  await signIn(PASSWORD);
  await page.wait(`!document.querySelector('madang-dialog')`);
  assert.equal(await page.js(`document.querySelector(${JSON.stringify(NAME)}).value`), name);
  await page.key('s', 4);
  await page.wait(`/^#\\/form\\/res\\.partner\\/\\d+/.test(location.hash)`);
  assert.ok((await text('madang-page-header h1')).includes(name));
};
/** The page has logged nothing that it shouldn't, and the server neither. */
const clean = () => {
  assert.deepEqual(page.logs.filter(line => !line.includes('401')), []); // the answer when a session has ended
  assert.doesNotMatch(it.log, / error /);
};

await run({
  async 'signing in opens the home screen'() {
    await open('home');
    await page.wait(`document.querySelector('.login')`);
    await signIn('wrong');
    await page.wait(`readable(document.querySelector('#login-error'))?.includes('맞지 않습니다')`);
    await page.wait(`document.getElementById('progress').hidden`);
    await page.type(PASSWORD);
    await page.key('Enter');
    await shown('home');
    assert.equal(await text('madang-page-header h1'), '오늘');
    assert.ok(await page.js(`document.querySelectorAll('.rail a').length`) > 1);
    clean();
  },

  async 'the command line opens the screen of a module by its initial consonants'() {
    await page.click('.command cds-ng-search');
    await page.type('ㄱㄹㅊ');
    await page.wait(`readable(document.querySelector('.command-hits [role=option]'))?.includes('거래처')`);
    await page.key('Enter');
    await shown('list/res.partner');
    assert.equal(await text('madang-page-header h1'), '거래처');
    await page.click('.rail a[href="#/home"]');
    await shown('home');
    clean();
  },

  async 'a form survives a lost session'() {
    await write('누리상사');
    await page.send('Network.clearBrowserCookies');
    await signInAgainAndSave('누리상사');
    clean();
  },

  async 'a killed program loses neither what was saved nor what is being written'() {
    await write('온누리');
    it.child.kill('SIGKILL');
    await it.ended;
    it = start([...args, '--port', new URL(address).port]);
    await it.ready;
    await signInAgainAndSave('온누리');
    await page.click('.doc-crumbs a');
    await shown('list/res.partner');
    for (const name of ['누리상사', '온누리']) {
      await page.wait(`[...document.querySelectorAll('tr[data-id]')].some(row => readable(row).includes(${JSON.stringify(name)}))`);
    }
    clean();
  },

  async 'signing out forgets the screen'() {
    await page.click('.account summary');
    await page.click('[data-logout]');
    await page.wait(`document.querySelector('.login')`);
    assert.equal(await page.js(`document.querySelectorAll('madang-shell').length`), 0);
    clean();
  },
}, () => page.close());

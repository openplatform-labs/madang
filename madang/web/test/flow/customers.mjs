// What the checks with customers share: the program in front of them, and somebody at a browser of their own.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createServer} from 'node:net';
import {dirname, join, resolve} from 'node:path';
import {work} from '../../../crates/madang/tests/running.mjs';
import {launch} from '../cdp.mjs';
import {OVERFLOW} from '../overflow.mjs';

export const free = () => new Promise(done => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const {port} = probe.address();
    probe.close(() => done(port));
  });
});

/** `port` is the one for customers of Madang. */
export function customers(office, port) {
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
  return {openShop, customer};
}

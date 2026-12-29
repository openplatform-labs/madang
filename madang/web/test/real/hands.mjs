// What a person does at the screen, and what he sees there. Component ids are those of `crates/mui/GUIDE.md`.
import assert from 'node:assert/strict';
import {mkdirSync} from 'node:fs';
import {dirname} from 'node:path';
import {OVERFLOW} from '../overflow.mjs';

const SLOW = 15000;
const quoted = JSON.stringify;

export function hands(page, address, out) {
  const at = id => `[data-a2ui-id="${id}"]`;
  const cell = (row, field) => `[data-row="${row}"] [data-cell="${field}"]`;
  const text = selector => page.js(`readable(document.querySelector(${quoted(selector)}))`);
  const texts = selector => page.js(`[...document.querySelectorAll(${quoted(selector)})].map(readable)`);
  const value = selector => page.js(`document.querySelector(${quoted(selector)})?.value`);
  const count = selector => page.js(`document.querySelectorAll(${quoted(selector)}).length`);
  const shows = (selector, limit) => page.wait(`document.querySelector(${quoted(selector)})`, limit);
  const location = () => page.js(`document.getElementById('main')?.dataset.location`);

  /** Every request has its answer and the screen has been drawn. */
  const settled = async () => {
    for (let quiet = 0; quiet < 2; quiet++) {
      await page.sleep(15);
      await page.wait(`document.getElementById('progress').hidden`, SLOW);
    }
  };
  /** The screen of this place is open. `at` may leave out what follows the question mark. */
  const shown = async place => {
    await page.wait(`(l => l === ${quoted(place)} || (l ?? '').split('?')[0] === ${quoted(place)})(document.getElementById('main')?.dataset.location)`, SLOW);
    await settled();
  };
  const click = async (selector, modifiers) => {
    await shows(selector);
    await page.click(selector, modifiers);
    await settled();
  };
  /** Presses a button by the id of its component, in the menu of the header if it is there. */
  const press = async id => {
    if (await page.js(`!!document.querySelector(${quoted(`.more-menu[hidden] ${at(id)} button`)})`)) {
      await page.click('.more-actions > button');
      await shows('.more-menu:not([hidden])');
    }
    await click(`${at(id)} button`);
  };

  /** Types over what is in a cell or an input, and leaves it. */
  const write = async (selector, words) => {
    await shows(selector);
    await page.click(selector);
    await page.js(`document.querySelector(${quoted(selector)}).select?.()`);
    if (words) await page.type(words);
    else await page.key('Backspace');
    await page.key('Tab');
  };
  const choose = async (selector, option) => {
    await shows(selector);
    await page.js(`(() => { const e = document.querySelector(${quoted(selector)}); e.focus(); e.value = ${quoted(option)}; e.dispatchEvent(new Event('change', {bubbles: true})); })()`);
  };
  /** Finds a record by words and takes the first hit that has them. */
  const find = async (selector, words) => {
    await shows(selector);
    await page.click(selector);
    await page.js(`document.querySelector(${quoted(selector)}).select()`);
    await page.type(words);
    await page.wait(`[...document.querySelectorAll('.record-hits [role="option"]')].some(h => h.textContent.includes(${quoted(words)}))`, SLOW);
    await settled();
    await page.key('Enter');
  };

  /** Fills the inputs of the dialog that is open, or else of the form, by the path of the field. A list means several
   *  records. */
  const fill = async values => {
    const within = await count('dialog[open]') ? 'dialog[open] ' : '';
    for (const [path, wanted] of Object.entries(values)) {
      const field = within + at(path);
      await shows(field);
      const kind = await page.js(`(e => e.querySelector('madang-record') ? 'record' : e.querySelector('select') ? 'select' : e.querySelector('[type="checkbox"]') ? 'check' : e.querySelector('[type="date"], [type="datetime-local"]') ? 'date' : 'text')(document.querySelector(${quoted(field)}))`);
      if (kind === 'record') for (const words of [wanted].flat()) await find(`${field} input`, words);
      else if (kind === 'select') await choose(`${field} select`, wanted);
      else if (kind === 'check') {
        if ((await page.js(`document.querySelector(${quoted(`${field} input`)}).checked`)) !== wanted) await page.click(`${field} input`);
      } else if (kind === 'date') {
        await page.js(`(() => { const e = document.querySelector(${quoted(`${field} input`)}); e.focus(); e.value = ${quoted(wanted)}; for (const kind of ['input', 'change']) e.dispatchEvent(new Event(kind, {bubbles: true})); e.blur(); })()`);
      } else await write(`${field} :is(input, textarea)`, wanted);
      await settled();
    }
  };
  /** Adds a line to the table of a field and fills its cells. Returns its id. */
  const addLine = async (field, values) => {
    await click(`${at(field)} [data-add="item"]`);
    const row = await page.js(`[...document.querySelectorAll('${at(field)} [data-row]')].at(-1).dataset.row`);
    await fillLine(row, values);
    return row;
  };
  const fillLine = async (row, values) => {
    for (const [field, wanted] of Object.entries(values)) {
      const target = cell(row, field);
      await shows(target);
      const kind = await page.js(`(e => e.getAttribute('role') === 'combobox' ? 'record' : e.localName === 'select' ? 'select' : e.type === 'checkbox' ? 'check' : 'text')(document.querySelector(${quoted(target)}))`);
      if (kind === 'record') await find(target, wanted);
      else if (kind === 'select') await choose(target, wanted);
      else if (kind === 'check') await page.click(target);
      else await write(target, wanted);
      await settled();
    }
  };

  const pictures = new Set();
  /** Takes a picture for people to look at, and sees that nothing sticks out of the window. `full`: in a window as high as
   *  the page. */
  const shot = async (name, {full = true} = {}) => {
    const file = `${out}${name}.png`;
    mkdirSync(dirname(file), {recursive: true});
    const [width, height, wanted] = await page.js('[innerWidth, innerHeight, document.documentElement.scrollHeight]');
    const isLong = full && wanted > height;
    if (isLong) await page.size(width, wanted);
    await page.sleep(40);
    await page.shot(file, {full: false});
    if (isLong) await page.size(width, height);
    pictures.add(name);
    assert.equal(await page.js(OVERFLOW), '', `${name} sticks out`);
  };

  const person = {
    at, cell, text, texts, value, count, shows, location, settled, shown, click, press, write, find, choose, fill, addLine, fillLine, shot, pictures,
    /** The text of the message that comes and goes. */
    toast: () => text('.shell-notice'),
    title: () => text('madang-page-header h1'),
    rows: () => texts('madang-table :is(tr[data-id], [data-module-id])'),
    /** The messages beside the inputs. */
    errors: () => texts('.field-error'),
    save: async () => {
      await page.key('s', 4);
      await settled();
    },
    /** The form has become a saved document of this model. Returns its id. */
    async saved(model) {
      await page.wait(`(document.getElementById('main')?.dataset.location ?? '').match(/^form\\/([^/]+)\\/\\d+/)?.[1] === ${quoted(model)} && !document.querySelector('.doc-actions')`);
      await settled();
      return (await location()).match(/\d+/)[0];
    },
    /** What a document shows by the paths of its fields. What the first section leaves to the header is looked for there;
     *  `header` is the whole head of the page. */
    async reads(wanted) {
      for (const [path, words] of Object.entries(wanted)) {
        const seen = await text(at(path)) ?? await text(at('header'));
        assert.ok(seen?.includes(words), `${path} shows "${seen}", not "${words}"`);
      }
    },
    /** Starts the page at an address, as a bookmark does. */
    async open(place = 'home') {
      await page.open('about:blank');
      await page.open(`${address}/?strict#/${place}`);
    },
    /** Goes to a place as if its address had been typed. */
    async visit(place) {
      if ((await location()) !== place) await page.js(`window.location.hash = ${quoted(`#/${place}`)}`);
      await shown(place);
    },
    async signIn(login, password) {
      await shows('.login', SLOW);
      await page.sleep(100);
      await page.js(`document.querySelector('#login').select()`);
      await page.type(login);
      await page.key('Tab');
      await page.type(password);
      await page.key('Enter');
      await settled();
    },
    async signOut() {
      await page.click('.account summary');
      await page.click('[data-logout]');
      await shows('.login');
      await settled();
    },
    /** Runs the best hit of the command line. */
    async command(words, expected = words) {
      await page.click('.command cds-ng-search');
      await page.type(words);
      await page.wait(`document.querySelector('.command-hits [role=option]')?.textContent.includes(${quoted(expected)})`, SLOW);
      await page.key('Enter');
      await settled();
    },
    /** The page has logged nothing but advice of the browser. `allowed` names what a check has provoked. */
    quiet(allowed = /^$/) {
      const lines = page.logs.splice(0);
      assert.deepEqual(lines.filter(line => !line.startsWith('verbose') && !allowed.test(line)), []);
    },
  };
  return person;
}

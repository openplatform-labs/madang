// One Chrome and one mock server for a test file. Each test starts signed in on a fresh mock.
import assert from 'node:assert/strict';
import {after, before} from 'node:test';
import {tmpdir} from 'node:os';
import {launch} from './cdp.mjs';
import {startMock} from './mock/server.mjs';

export function session() {
  const s = {};
  before(async () => {
    s.mock = await startMock();
    s.page = await launch(`${tmpdir()}/madang-web-test-${process.pid}`);
    await s.page.size(1280);
    await s.page.scheme('light');
  });
  after(async () => {
    await s.page?.close();
    s.mock?.close();
  });

  /** Opens `location` with the strictest renderer checks switched on. */
  s.visit = async (location = 'home', {signedIn = true} = {}) => {
    await s.page.open('about:blank'); // the old page must be gone before the mock forgets its session
    s.mock.reset();
    s.mock.problems.length = 0;
    s.page.logs.length = 0;
    s.mock.app.signedIn = signedIn;
    await s.page.open(new URL(`/?strict#/${location}`, s.mock.url).href);
    if (signedIn) await s.shown(location);
    else await s.page.wait(`document.querySelector('.m-login')`);
  };
  s.shown = location => s.page.wait(`document.querySelector('m-app-shell')?.p.location === ${JSON.stringify(location)} && document.getElementById('progress').hidden`);
  s.settled = () => s.page.wait(`document.getElementById('progress').hidden && !document.querySelector('.m-board[aria-busy="true"]')`);
  s.text = selector => s.page.js(`document.querySelector(${JSON.stringify(selector)})?.textContent.replace(/\\s+/g, ' ').trim()`);
  s.value = selector => s.page.js(`document.querySelector(${JSON.stringify(selector)})?.value`);
  s.count = selector => s.page.js(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
  s.focused = selector => s.page.js(`document.activeElement?.matches(${JSON.stringify(selector)}) ?? false`);
  s.model = (path, surface = 'main') => s.page.js(`document.querySelector('a2ui-surface[data-surface-id="${surface}"]').surface.dataModel.get(${JSON.stringify(path)})`);
  s.sent = name => s.mock.actions().filter(a => a.name === name);
  /** Neither side broke the protocol, and the page logged nothing unexpected. */
  s.clean = (allowed = /^$/) => {
    assert.deepEqual(s.mock.problems, []);
    assert.deepEqual(s.page.logs.filter(l => !allowed.test(l)), []);
  };
  return s;
}

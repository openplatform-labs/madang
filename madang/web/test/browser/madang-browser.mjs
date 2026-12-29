import assert from 'node:assert/strict';
import {after,before,beforeEach} from 'node:test';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {launch} from '../cdp.mjs';
import {startMock} from '../mock/server.mjs';

async function browser(owner,{admin=false,raw}={}) {
  const mock = await startMock(0,{admin});
  const downloads = [], unexpected = [];
  owner.after(()=>mock.close());
  const directory = await mkdtemp(join(tmpdir(),'madang-browser-'));
  let page;
  owner.after(async () => {
    await page?.close();
    await rm(directory,{recursive:true,force:true});
  });
  try {
    page = await launch(join(directory,'chrome'));
  } catch (error) {
    if (error.code !== 'ENOENT' || !error.path?.endsWith('DevToolsActivePort')) throw error;
    page = await launch(join(directory,'chrome-retry'));
  }
  // A person presses what stands still. The machine is quick enough to press while a new dialog still finds its size.
  const press = page.click.bind(page);
  page.click = async (selector,...rest) => {
    await page.js(`(async () => {
      let last = '';
      for (let still = 0, i = 0; still < 3 && i < 60; i++) {
        await new Promise(done => requestAnimationFrame(done));
        const box = document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect(), now = box ? [box.x,box.y,box.width,box.height].join() : '';
        still = now && now === last ? still + 1 : 0;
        last = now;
      }
    })()`);
    return press(selector,...rest);
  };
  const origin = mock.url;
  await page.send('Fetch.enable',{patterns:[{urlPattern:'http*://*'}]});
  page.on('Fetch.requestPaused', async ({requestId,request}) => {
    if (new URL(request.url).origin === origin) void page.send('Fetch.continueRequest',{requestId}).catch(() => {}); // the browser may be closing
    else if (raw?.urls.includes(request.url) && request.method === 'GET') {
      downloads.push(request);
      try {
        const text = await raw.reply(request.url, downloads.length);
        await page.send('Fetch.fulfillRequest',{requestId,responseCode:200,
          responseHeaders:[{name:'Access-Control-Allow-Origin',value:'*'},{name:'Content-Type',value:'text/plain'}],
          body:Buffer.from(text).toString('base64')});
      } catch (error) {
        unexpected.push(String(error));
      }
    } else {
      unexpected.push(request.url);
      void page.send('Fetch.failRequest',{requestId,errorReason:'BlockedByClient'}).catch(() => {}); // the browser may be closing
    }
  });
  await page.send('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.violations = [];
    document.addEventListener('securitypolicyviolation', event => violations.push(event.violatedDirective + ' ' + event.blockedURI));
  `});
  await page.size(1440,900);
  return {page,mock,downloads,
    async clean(expectedLog = /^$/, expectedProblems = []) {
      assert.deepEqual(unexpected,[]);
      assert.deepEqual(await page.js('violations'),[]);
      assert.deepEqual(mock.problems,expectedProblems);
      assert.ok(!page.logs.some(line => /exception:|A2UI validation|JIT compilation|error:/.test(line) && !expectedLog.test(line)),page.logs.join('\n'));
    },
  };
}

export async function openMadang(t,{location='',admin=false,setup,raw,signedIn=false,login=true}={}) {
  const session = await browser(t,{admin,raw});
  const {page,mock} = session;
  mock.app.signedIn = signedIn;
  setup?.(mock.app);
  await page.open(mock.url+'/?strict'+(location ? '#/'+location : ''));
  if (!signedIn) {
    await page.wait("document.querySelector('madang-login input[name=login]')");
    if (login) {
      await page.click('#login'); await page.type('admin');
      await page.click('#password'); await page.type('madang'); await page.key('Enter');
    }
  }
  if (signedIn || login) await page.wait("document.querySelector('madang-shell')");
  return {...session,app:mock.app,requests:mock.requests,actions:name=>mock.actions().filter(a=>a.name===name)};
}

export const searchInput = scope => `document.querySelector(${JSON.stringify(scope+' cds-ng-search')}).shadowRoot.querySelector('input')`;
export const lineCell = (row,field) => `[data-row="${row}"] [data-cell="${field}"]`;
export const frames = page => page.js('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
export async function settled(page,mock) {
  await frames(page);
  const until=Date.now()+4000;
  while(mock.pending && Date.now()<until) await page.sleep(25);
  assert.equal(mock.pending,0,'the mock has finished its requests');
  await frames(page);
}

export function session() {
  const s = {};
  const cleanup=[];
  after(async()=>{ for(const close of cleanup.reverse()) await close(); });
  before(async()=>Object.assign(s,await browser({after:close=>cleanup.push(close)})));
  beforeEach(async()=>{ await s.page.scheme('light'); await s.page.size(1280,860); });
  s.visit=async(location='home',{signedIn=true,setup}={})=>{
    await s.page.open('about:blank');
    s.mock.reset();
    s.page.logs.length=0;
    s.mock.app.signedIn=signedIn;
    setup?.(s.mock.app);
    await s.page.open(s.mock.url+'/?strict#/'+location);
    if(signedIn) await s.shown(location);
    else await s.page.wait("document.querySelector('madang-login')");
  };
  s.settled=()=>settled(s.page,s.mock);
  s.shown=async location=>{
    await s.page.wait(`document.querySelector('main')?.dataset.location===${JSON.stringify(location)} &&
      !document.querySelector('main')?.ariaBusy?.includes('true')`);
    await s.settled();
  };
  s.text=selector=>s.page.js(`document.querySelector(${JSON.stringify(selector)})?.textContent.replace(/\\s+/g,' ').trim()`);
  s.value=selector=>s.page.js(`document.querySelector(${JSON.stringify(selector)})?.value`);
  s.count=selector=>s.page.js(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
  s.focused=selector=>s.page.js(`document.activeElement?.matches(${JSON.stringify(selector)}) ?? false`);
  s.sent=name=>s.mock.actions().filter(a=>a.name===name);
  return s;
}

function geometry(cardSelectors, textSelectors, controlSelectors) {
  const visible = selector => [...document.querySelectorAll(selector)].filter(item => item.getClientRects().length);
  const bounds = element => element.getBoundingClientRect();
  const main = bounds(document.getElementById('main'));
  const cards = visible(cardSelectors);
  const clipped = visible(textSelectors).filter(element => {
    if (element.scrollWidth <= element.clientWidth + 1) return false;
    const style = getComputedStyle(element);
    return ['hidden','clip'].includes(style.overflowX) || bounds(element).right > main.right + 1;
  }).map(item => item.textContent.trim());
  const overflow = cards.filter(element => {
    const rect = bounds(element);
    return rect.left < main.left - 1 || rect.right > main.right + 1;
  }).map(item => item.className);
  const overlap = (x,y) => Math.min(x.right,y.right) - Math.max(x.left,y.left) > 1 &&
    Math.min(x.bottom,y.bottom) - Math.max(x.top,y.top) > 1;
  const controls = controlSelectors ? visible(controlSelectors) : [];
  const textOverlaps = visible(textSelectors).flatMap(element => {
    if (getComputedStyle(element).visibility !== 'visible') return [];
    const range = document.createRange();
    range.selectNodeContents(element);
    return controls.filter(control => {
      if (element.contains(control) || control.contains(element)) return false;
      if (element.matches('.record-value') && control.parentElement === element.parentElement &&
          control.matches('input')) return false; // this text renders the current value of that same input
      return [...range.getClientRects()].some(rect => overlap(rect,bounds(control)));
    }).map(control => [element.textContent.trim(),control.id || control.getAttribute('aria-label') || control.textContent.trim()]);
  });
  const pairs = cards.flatMap((a,i) => cards.slice(i+1).flatMap(b => {
    if (a.contains(b) || b.contains(a)) return [];
    const x = bounds(a), y = bounds(b);
    return overlap(x,y) ? [[a.className,b.className]] : [];
  }));
  return {clipped,overflow,pairs,textOverlaps,horizontal: document.documentElement.scrollWidth > innerWidth, count:cards.length};
}

export async function checkResponsive(page,cardSelectors,textSelectors,controlSelectors = '') {
  for (const scheme of ['light','dark']) {
    await page.scheme(scheme);
    for (const width of [1440,1024,768,390]) {
      await page.size(width,900);
      const label = `${scheme} at ${width}px`;
      const result = await page.js(`(${geometry})(${JSON.stringify(cardSelectors)},${JSON.stringify(textSelectors)},${JSON.stringify(controlSelectors)})`);
      assert.ok(result.count > 0,label+' has surfaces');
      assert.equal(result.horizontal,false,label+' fits the viewport');
      assert.deepEqual(result.overflow,[],label+' fits the content');
      assert.deepEqual(result.clipped,[],label+' has no clipped labels');
      assert.deepEqual(result.pairs,[],label+' has no overlapping surfaces');
      assert.deepEqual(result.textOverlaps,[],label+' has no inputs or controls overlapping other text');
    }
  }
  await page.scheme('light');
  await page.size(1440,900);
}

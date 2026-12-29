import assert from 'node:assert/strict';
import {test} from 'node:test';
import {newHere, openEditor} from './edit-fixture.mjs';
import {openMadang} from './madang-browser.mjs';

const controls = new Set(['button','link','textbox','searchbox','combobox','checkbox','radio','listbox','option','grid','dialog','img','figure']);
const signedIn = 'document.querySelector("madang-shell")';
const contrast = `(()=>{
  const rgba = color => {
    if (color.startsWith('color(srgb ')) {
      const [r,g,b,a=1] = color.match(/-?\\d*\\.?\\d+/g).map(Number);
      return [r,g,b,a];
    }
    const [r,g,b,a=1] = color.match(/-?\\d*\\.?\\d+/g).map(Number);
    return [r/255,g/255,b/255,a];
  };
  const light = rgb => rgb.slice(0,3).reduce((total,v,i) =>
    total + [0.2126,0.7152,0.0722][i]*(v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4),0);
  const ground = e => {
    for (let p=e;p;p=p.parentElement) {
      const color=rgba(getComputedStyle(p).backgroundColor);
      if(color[3]===1) return color;
    }
    return [1,1,1,1];
  };
  return [...document.querySelectorAll('main *, .rail a, .rail-group')].flatMap(e=>{
    if(![...e.childNodes].some(n=>n.nodeType===3&&n.data.trim()) ||
       !e.checkVisibility({visibilityProperty:true,opacityProperty:true}) ||
       e.closest('.sr-only, [aria-disabled=true], :disabled') || e.namespaceURI.endsWith('svg')) return [];
    const color=getComputedStyle(e).color, bg=ground(e);
    const [hi,lo]=[light(rgba(color)),light(bg)].sort((a,b)=>b-a);
    const ratio=(hi+0.05)/(lo+0.05);
    return ratio<4.5 ? [e.textContent.trim().slice(0,80)+' '+ratio.toFixed(2)+' '+color+' '+bg+' '+e.localName] : [];
  });
})()`;

async function visit(page, location, ready) {
  await page.js(`location.hash=${JSON.stringify('#/'+location)}`);
  await page.wait(ready);
}
test('every control has a name and every id is unique', async t => {
  const screen = await openEditor(t,{location:'home'});
  const {page} = screen;
  for (const [location,ready] of [
    ['home','document.querySelector(".today-layout")'],
    ['list/sale.order','document.querySelector(".table-scroll tr[data-id]")'],
    ['form/sale.order/12','document.querySelector(".doc-amount")'],
    [newHere,'document.querySelector(".doc-actions")'],
  ]) {
    await visit(page,location,ready);
    for (const width of [1440,390]) {
      await page.size(width,900);
      const {nodes} = await page.send('Accessibility.getFullAXTree');
      const unnamed = nodes.filter(n => !n.ignored && controls.has(n.role?.value) && !n.name?.value?.trim());
      assert.deepEqual(unnamed.map(n=>[n.role?.value,n.backendDOMNodeId]),[],location+' '+width);
      const faults = await page.js(`(()=>{
        const ids=[...document.querySelectorAll('[id]')].map(e=>e.id);
        return [
          ...ids.filter((id,i)=>ids.indexOf(id)!==i),
          ...[...document.querySelectorAll('[aria-labelledby],[aria-controls]')].flatMap(e=>
            ['aria-labelledby','aria-controls'].flatMap(key=>(e.getAttribute(key)??'').split(' ')).filter(id=>id&&!document.getElementById(id))),
          ...[...document.querySelectorAll('button button,a button,button a,a a')].map(e=>e.outerHTML),
        ];
      })()`);
      assert.deepEqual(faults,[],location+' '+width);
    }
  }
  await screen.clean();
});
test('text keeps a contrast of 4.5 in both themes', async t => {
  const screen = await openMadang(t,{location:'list/sale.order'});
  const {page} = screen;
  await page.wait('document.querySelector(".table-scroll tr[data-id]")');
  for (const scheme of ['light','dark']) {
    await page.scheme(scheme);
    for (const width of [1440,390]) {
      await page.size(width,900);
      await page.js('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
      await page.js('Promise.all(document.getAnimations().filter(a => a instanceof CSSTransition).map(a => a.finished.catch(() => {}))).then(() => 0)'); // the colours of the rows pass over slowly
      assert.deepEqual(await page.js(contrast),[],scheme+' '+width);
    }
  }
  await screen.clean();
});
test('the theme can be fixed and is kept for the next visit', async t => {
  const {page} = await openMadang(t);
  await page.scheme('light');
  const ground = () => page.js('getComputedStyle(document.body).backgroundColor');
  const before = await ground();
  await page.click('.account summary');
  await page.js(`const select=document.querySelector('.account select');select.value='dark';select.dispatchEvent(new Event('change',{bubbles:true}));`);
  const dark = await ground();
  assert.notEqual(dark,before);
  const address = await page.js('location.origin');
  await page.open(address+'/?strict#/list/sale.order');
  await page.wait(signedIn);
  assert.equal(await ground(),dark);
});
test('the menu under the name leads to the own account and closes', async t => {
  const screen = await openMadang(t);
  await screen.page.click('.account summary');
  await screen.page.click('.account .account-link');
  await screen.page.wait('location.hash==="#/form/res.users/3"');
  assert.equal(screen.actions('nav.open').at(-1).context.location,'form/res.users/3');
  assert.equal(await screen.page.js('document.querySelector(".account").open'),false);
  await screen.clean();
});
test('on a phone the rail is a drawer: it takes the focus, closes with Escape and after a choice', async t => {
  const screen = await openMadang(t);
  const {page} = screen;
  await page.size(390,900);
  await page.click('.menu-toggle');
  assert.equal(await page.js("document.activeElement.closest('dialog').className"),'mobile-menu');
  await page.key('Escape');
  assert.equal(await page.js("document.activeElement.className"),'menu-toggle');
  await page.click('.menu-toggle');
  await page.click('dialog[open] a[href="#/list/crm.lead"]');
  await page.wait('location.hash==="#/list/crm.lead"');
  assert.equal(await page.js("document.querySelector('.mobile-menu').open"),false);
  await screen.clean();
});
test('the skip button leads to the heading of the screen', async t => {
  const {page} = await openMadang(t);
  await page.wait('document.querySelector("main h1")');
  await page.js('document.querySelector(".skip").focus()');
  await page.key('Enter');
  assert.equal(await page.js('document.activeElement.matches("main h1")'),true);
});

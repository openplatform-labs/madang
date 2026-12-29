import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { Catalog, DataContext, MessageProcessor, STRICT_VALIDATION } from '@a2ui/web_core';
import { basicCatalog } from '@a2ui/web_core/catalogs/basic/v1';
import { MockApp } from '../mock/app.mjs';
import { Transport } from '../../src/host/transport.js';
import { moveRow, nextPage, nextSort, selectRows, toggleFacet, toggleRows } from '../../src/list-state.ts';

test('row ranges work in both directions and keep selections on other pages', () => {
  const ids = ['1','2','3','4'];
  assert.deepEqual(toggleRows(['other','4'], ids,'1','4'), ['other','4','1','2','3']);
  assert.deepEqual(toggleRows(['other',...ids],ids,'3','1'), ['other','4']);
  assert.deepEqual(selectRows(['other',...ids],ids,false), ['other']);
  assert.equal(moveRow('ArrowDown',ids,'2'),'3');
  assert.equal(moveRow('End',ids,'2'),'4');
  assert.equal(moveRow('ArrowUp',ids,'1'),undefined);
});

test('facets, sort direction and paging respect the current result', () => {
  assert.deepEqual(toggleFacet(['a','b','c'],['c'],'a'),['a','c']);
  assert.deepEqual(toggleFacet(['a','b','c'],['a','b'],'a'),['b']);
  assert.equal(nextSort('total desc','total'),'total asc');
  assert.equal(nextSort('total asc','total'),'total desc');
  assert.equal(nextSort('total desc','partner'),'partner asc');
  assert.equal(nextPage(20,20,57,1),40);
  assert.equal(nextPage(40,20,57,1),undefined);
  assert.equal(nextPage(0,20,57,-1),undefined);
});

test('A2UI 1.0 validates login and order list, including bound action context', async () => {
  const definition = JSON.parse(readFileSync(new URL('../../src/catalog.json', import.meta.url)));
  const schema = Catalog.fromJson(definition);
  const catalog = schema.withEntries([...schema.components.values()],
    [...schema.functions.values()].map(fn => basicCatalog.functions.get(fn.name) ?? fn));
  const outbound = [];
  const processor = new MessageProcessor([catalog], undefined, {
    version: '1.0', unifiedOutbound: true, validationConfig: STRICT_VALIDATION, outboundListener: message => outbound.push(message),
  });
  const mock = new MockApp();
  let rid = 0;
  const send = (messages = []) => {
    const metadata = {rid: (++rid).toString(16).padStart(32,'0')};
    const replies = mock.handle({messages,metadata});
    for (const reply of replies) processor.processMessages([reply]);
  };
  try {
    send();
    assert.equal(processor.model.getSurface('main').componentsModel.get('root').type,'LoginCard');
    send([{version:'1.0',action:{name:'auth.login',surfaceId:'main',sourceComponentId:'root',context:{login:'admin',password:'madang'}}}]);
    send([{version:'1.0',action:{name:'nav.open',surfaceId:'shell',sourceComponentId:'root',context:{location:'list/sale.order'}}}]);
    const screen = processor.model.getSurface('main');
    const table = screen.componentsModel.get('table');
    assert.equal(table.type,'DataTable');
    const raw = table.properties.onQuery;
    const resolved = await new DataContext(screen,'/').resolveAction(raw,{userActivation:true});
    assert.equal(resolved.event.context.list,'sale.order');
    await screen.dispatchAction(resolved,table.id);
    assert.ok(!outbound.some(message => message.error), JSON.stringify(outbound));
    assert.equal(outbound.at(-1).action.name,'list.query');
    assert.equal(outbound.at(-1).version,'1.0');
  } finally { processor.dispose(); }
});

test('held list query retries with the same request id', async () => {
  const requests = [];
  const transport = new Transport({
    url:'/a2ui', timeout:1000, delays:[], metadata: () => ({}),
    applyReply: () => {},
    fetch: async (_url, options) => {
      requests.push(JSON.parse(options.body));
      return requests.length === 1 ? new Response(null, {status:500}) : Response.json({messages:[]});
    },
  });
  transport.send({version:'1.0',action:{name:'list.query',surfaceId:'main',sourceComponentId:'table',context:{q:'연필'}}});
  while (!transport.status?.waiting) await new Promise(resolve => setImmediate(resolve));
  await transport.retry();
  assert.equal(requests.length,2);
  assert.equal(requests[0].metadata.rid,requests[1].metadata.rid);
  assert.deepEqual(requests[0].messages,requests[1].messages);
});

test('deployable assets use external local styles and scripts, without renderer host style attributes', () => {
  const dist = new URL('../../../assets/',import.meta.url);
  for (const page of ['index.html','admin.html']) {
    const html = readFileSync(new URL(page,dist),'utf8');
    assert.doesNotMatch(html,/<style|style=|<script\b(?![^>]*\bsrc=)|https?:\/\//i);
    assert.match(html,/href="\/app\.css"/);
    assert.match(html,/src="\/app\.js"/);
  }
  const css = readFileSync(new URL('app.css',dist),'utf8');
  assert.doesNotMatch(css,/@font-face|(?:url\(\s*['"]?|@import\s*['"])(?:https?:)?\/\//i);
  assert.match(css,/a2ui-surface[^{}]*\{display:contents/);
  const js = readdirSync(dist).filter(file => file.endsWith('.js')).map(file => readFileSync(new URL(file,dist),'utf8')).join('');
  assert.doesNotMatch(js,/hostAttrs:\[2,"display","contents"\]|1\.www\.s81c\.com/);
});

test('compiled text and button colors meet AA contrast', () => {
  const css = readFileSync(new URL('../../../assets/app.css', import.meta.url), 'utf8');
  const hex = name => [...new Set([...css.matchAll(new RegExp(`--${name}:\\s*(#[\\da-f]{6})(?=\\s*[;}])`, 'gi'))]
    .map(match => match[1]))];
  const lightness = hexColor => {
    const [r,g,b] = hexColor.slice(1).match(/../g).map(pair => {
      const channel = parseInt(pair,16) / 255;
      return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126*r + 0.7152*g + 0.0722*b;
  };
  const check = (text, background) => {
    const [low,high] = [lightness(text),lightness(background)].sort((a,b) => a-b);
    assert.ok((high + 0.05) / (low + 0.05) >= 4.5, `${text} on ${background}`);
  };
  const quiet = hex('quiet-text');
  const field = hex('search-surface');
  const table = hex('cds-layer-01');
  const tableHover = hex('cds-layer-selected-hover-01');
  const links = hex('work-link');
  assert.equal(quiet.length,2);
  quiet.forEach((text,index) => {
    check(text,field[index]);
    check(text,table[index]);
    check(text,tableHover[index]);
    check(links[index],tableHover[index]);
  });
  check(hex('shell-quiet-text')[0],hex('shell-search-surface')[0]);
  const menuHover = hex('cds-layer-hover-01');
  hex('danger-text').forEach((text,index) => {
    check(text,table[index]);
    check(text,menuHover[index]);
    check(text,hex('cds-layer-accent-01')[index]);
    check(text,hex('cds-layer-selected-01')[index]);
  });
  for (const token of ['cds-button-primary','cds-button-primary-hover']) {
    const backgrounds = hex(token);
    assert.ok(backgrounds.length,token);
    backgrounds.forEach(background => check(hex('cds-text-on-color')[0],background));
  }
});

test('only the module offer list uses cards', async () => {
  const {listPresentation} = await import('../../src/presentation.ts');
  assert.equal(listPresentation('list/ir.module.offer?view=table'),'cards');
  assert.equal(listPresentation('list/ir.module'),'table');
  assert.equal(listPresentation('list/ir.module.store'),'table');
  assert.equal(listPresentation('list/project.project'),'table');
});

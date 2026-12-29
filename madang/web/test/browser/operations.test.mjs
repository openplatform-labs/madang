import assert from 'node:assert/strict';
import {test} from 'node:test';
import {at, create, event, put} from '../fixtures/messages.mjs';
import {openMadang} from './madang-browser.mjs';

const stock = 'list/stock.quant';
const purchase = 'form/purchase.order/26';
const partner = 'form/res.partner/4';
const account = 'list/account.move.line';
const facet = ['free'];
const quant = {
  columns: [
    {field:'product_id.full_name',label:'상품',sortable:true},
    {field:'product_id.code',label:'상품 코드',hideNarrow:true},
    {field:'location_id',label:'위치'},
    {field:'quantity',label:'보유',type:'number'},
    {field:'free',label:'가용',type:'number',sortable:true},
    {field:'unit_id',label:'단위',unitOf:'free'},
  ],
  rows: [
    {id:'1',cells:{'product_id.full_name':'감열 라벨 100×150mm 500매','product_id.code':'PCK-LBL',
      location_id:'본사 창고/보관/B 포장재',quantity:'26',free:'22',unit_id:'롤'}},
    {id:'2',cells:{'product_id.full_name':'라벨 프린터','product_id.code':'DEV-LM',
      location_id:'본사 창고/보관/C 사무기기',quantity:'1',free:'',unit_id:'개'}},
  ],
};
const ledger = {
  columns: [
    {field:'date',label:'전표일',type:'date',sortable:true},
    {field:'move_id',label:'전표 번호'},
    {field:'partner_id',label:'거래처'},
    {field:'debit',label:'차변',type:'money'},
    {field:'credit',label:'대변',type:'money'},
    {field:'residual',label:'남은 금액',type:'money',sortable:true},
  ],
  rows: [
    {id:'3',cells:{date:'2026-12-27',move_id:'SI/2026/00013',partner_id:'세모네모가상건축사사무소',debit:'₩900,900',credit:'',residual:'₩900,900'}},
    {id:'4',cells:{date:'2026-12-26',move_id:'PB/2026/00022',partner_id:'주식회사 쇠똥구리모의포장',debit:'',credit:'₩933,350',residual:'-₩933,350'}},
  ],
};

function table(location,title,data) {
  const [path,search] = location.split('?');
  const list = path.slice(5);
  const context = {here:location,list:at('/list')};
  const params = new URLSearchParams(search);
  const grouped = params.has('group');
  const totals = list === 'stock.quant' ? {quantity:'27',free:'22'} : {debit:'₩900,900',credit:'₩933,350',residual:'-₩32,450'};
  const rows = list === 'stock.quant'
    ? [...data.rows,...Array.from({length:18},(_,i)=>({...data.rows[1],id:String(i+5)}))]
    : data.rows;
  return create('main',[
    {id:'root',component:'Column',children:['head','filter','table']},
    {id:'head',component:'PageHeader',title},
    {id:'filter',component:'FilterBar',query:at('/list/words'),selected:at('/list/facets'),groupBy:at('/list/group'),
      placeholder:'찾기',groupOptions:[{value:'location_id',label:'위치'}],facets:[{id:'free',label:'가용 있음'}],
      view:'table',views:['table','board','chart'],offset:at('/list/offset'),onQuery:event('list.query',context)},
    {id:'table',component:'DataTable',rows:at('/rows'),...(grouped&&{groups:at('/groups')}),totals:at('/totals'),selection:at('/list/selection'),
      selectable:true,columns:data.columns,sort:at('/list/sort'),openGroups:at('/list/open'),
      onOpen:event('list.open',context),onQuery:event('list.query',context)},
  ],{rows,...(grouped&&{groups:[{key:'warehouse',label:'본사 창고',count:rows.length,rows,totals}]}),totals,
    list:{words:params.get('q')??'',facets:params.has('facets')?facet:[],sort:params.get('sort')?.replace(/\.(asc|desc)$/, ' $1')??'',
      group:params.get('group')??'',offset:0,open:params.has('open')?['warehouse']:[],selection:[]}});
}
const action = (id,label,variant) => ({id,component:'ActionButton',label,variant,action:event('record.action',{here:purchase,action:id})});
const lines = {
  id:'items',component:'LineItems',titleField:'account_id',readonly:true,lines:at('/rows'),
  columns:[
    {field:'account_id',label:'계정과목'}, {field:'debit',label:'차변',kind:'money'},
    {field:'credit',label:'대변',kind:'money'}, {field:'currency_id',label:'통화'},
    {field:'amount_currency',label:'외화 금액',kind:'money',digits:2},
    {field:'state',label:'상태',kind:'select',options:[{value:'done',label:'완료',tone:'good'}]},
  ],
};
const rows = [
  {id:'1',cells:{account_id:'상품',debit:'',credit:'500',currency_id:'USD',amount_currency:'-500',state:'done'}},
  {id:'2',cells:{account_id:'매출원가',debit:'500',credit:'',currency_id:'USD',amount_currency:'500'}},
];
const modelName = { [stock]:'재고 현황', [account]:'거래 내역' };
function setup(app) {
  const screens = app.screen.bind(app);
  const go = app.go.bind(app);
  app.screen = location => {
    const path = location.split('?')[0];
    if (modelName[path]) return table(location,modelName[path],path===stock?quant:ledger);
    if (path === purchase) return create('main',[
      {id:'root',component:'Column',children:['head','stage','flow','items','total']},
      {id:'head',component:'PageHeader',title:'PO2612-00026',kind:'발주',
        crumbs:[{location:stock,label:'재고 현황'}],actions:['reject','cancel','copy'],primary:'approve'},
      action('reject','반려','danger'),action('cancel','취소','danger'),action('copy','복사','default'),
      action('approve','승인','primary'),
      {id:'stage',component:'StageTrack',stages:[{value:'draft',label:'작성 중'},{value:'approval',label:'승인 대기'},{value:'done',label:'발주함'}],value:'approval'},
      {id:'flow',component:'FlowStrip',steps:[{id:'purchase',label:'발주',status:'done',docs:[]},
        {id:'receipt',label:'입고',status:'active',docs:[]},{id:'invoice',label:'청구',status:'todo',docs:[]}]},
      lines,{id:'total',component:'Totals',rows:[{label:'합계',value:'-₩500',kind:'total'}]},
    ],{rows});
    if (path === partner) return create('main',[
      {id:'root',component:'Column',children:['head']},{id:'head',component:'PageHeader',kind:'회사',title:'모의 거래처',
        crumbs:[{location:stock,label:'재고 현황'}],facts:[{label:'발주',value:'PO2612-00026',location:purchase}]},
    ],{});
    return screens(location);
  };
  app.go = location => [...go(location),put('shell','/active',location===account?'ledger-entries':location===partner?'partners':'quant'),
    put('shell','/rail',[
      {id:'today',label:'오늘',icon:'today',location:'home'},
      {id:'stock',label:'창고',icon:'stock',location:stock,children:[
        {id:'quant',label:'재고 현황',location:stock},
        {id:'configuration',label:'창고 설정',children:[{id:'warehouse',label:'창고 설정 목록',location:'list/stock.warehouse'}]},
      ]},
      {id:'ledger',label:'장부',icon:'ledger',location:account,children:[
        {id:'ledger-entries',label:'거래 내역',location:account},
        {id:'reports',label:'보고서',children:[{id:'sales-report',label:'매출 보고서',location:'report/sales'}]},
      ]},
      {id:'base',label:'기준 정보',icon:'base',location:partner,children:[
        {id:'contacts',label:'거래처와 태그',children:[{id:'partners',label:'거래처',location:partner}]},
        {id:'products',label:'상품과 단위',children:[{id:'products-list',label:'상품',location:'list/product.product'}]},
      ]},
    ])];
  app.list_open = ({here}) => app.go(here.split('?')[0] === stock ? partner : purchase);
  app.list_query = ({here,list:c}) => {
    const params = new URLSearchParams();
    if(c.words) params.set('q',c.words);
    if(c.facets?.length) params.set('facets',c.facets.join(','));
    if(c.sort) params.set('sort',c.sort.replace(' ','.'));
    if(c.group) params.set('group',c.group);
    if(c.open?.length) params.set('open',c.open.join(','));
    const location = here.split('?')[0] + (params.size ? '?'+params : '');
    return app.go(location);
  };
  app.record_action = ({here,action}) => {
    assert.equal(here,purchase);
    assert.equal(action,'approve');
    return [create('dialog',[
      {id:'root',component:'Dialog',title:'분개',child:'items',actions:[],onClose:event('dialog.close')},lines,
    ],{rows})];
  };
}

test('table: on a telephone the unit stands behind its number, and not where there is none',async t=>{
  const s=await openMadang(t,{location:stock,setup});
  const {page}=s;
  await page.wait('document.querySelector(".row-number")');
  assert.deepEqual(await page.js(`[...document.querySelectorAll('tr[data-id]')].slice(0,2).map(row=>
    [row.querySelector('[data-field=free]').innerText.trim(),row.querySelector('[data-field=unit_id]').innerText.trim()])`),
    [['22','롤'],['','개']]);
  await page.size(390,900);
  assert.deepEqual(await page.js(`[...document.querySelectorAll('tr[data-id]')].slice(0,2).map(row=>[
    row.querySelector('[data-field=free]').innerText.trim().replace(/\\s+/g,' '),
    row.querySelector('[data-field=unit_id]').getClientRects().length,
    row.querySelector('[data-field="product_id.code"]').getClientRects().length,
    row.closest('.table-scroll').scrollWidth<=row.closest('.table-scroll').clientWidth])`),
    [['가용 22 롤',0,0,true],['',0,0,true]]);
  assert.match(await page.js("document.querySelector('tr[data-id]').innerText"),/보유 26/);
  assert.equal(await page.js("getComputedStyle(document.querySelector('[data-clear]')).visibility"),'hidden');
  const initial=await page.js("document.querySelector('[data-clear]').getBoundingClientRect().toJSON()");
  assert.equal(await page.js(`[...document.querySelectorAll('[data-view]')].filter(e=>e.shadowRoot.querySelector('button').disabled).length`),0);
  await page.click('[data-facet=free]');
  await page.wait("!document.querySelector('[data-clear]').hasAttribute('data-idle')");
  assert.deepEqual(await page.js("document.querySelector('[data-clear]').getBoundingClientRect().toJSON()"),initial);
  await page.js(`const order=document.querySelector('.record-tools select');order.value='free desc';order.dispatchEvent(new Event('change',{bubbles:true}));`);
  await page.wait("location.hash.includes('sort=')");
  assert.equal(s.actions('list.query').at(-1).context.list.sort,'free desc');
  await s.clean();
});

test('table: a sum stays under its column where others are hidden for want of room',async t=>{
  const {page,clean}=await openMadang(t,{location:stock,setup});
  await page.wait('document.querySelector(".totals-row")');
  for (const width of [1440,1024]) {
    await page.size(width,900);
    if(width===1024) assert.ok(await page.js("[...document.querySelectorAll('.column-hide-narrow')].every(e=>!e.offsetParent)"));
    assert.ok(await page.js(`Math.abs(document.querySelector('.totals-row [data-sum=free]').getBoundingClientRect().right-
      document.querySelector('tr[data-id] [data-field=free]').getBoundingClientRect().right)<1`));
  }
  await clean();
});
test('table: on a telephone the total does not look like one more group',async t=>{
  const {page,clean}=await openMadang(t,{location:stock+'?group=location_id',setup});
  await page.wait('document.querySelector(".group-row")');
  await page.size(390,900);
  const [group,total]=await page.js(`['.group-row','.totals-row'].map(sel=>getComputedStyle(document.querySelector(sel)).backgroundColor)`);
  assert.notEqual(group,total);
  assert.equal(await page.js("getComputedStyle(document.querySelector('.totals-row')).borderTopWidth"),'2px');
  assert.match(await page.js("document.querySelector('.totals-row').innerText"),/보유\s+27/);
  await page.click('.group-row button');
  await page.wait('document.querySelector(".group-row button").ariaExpanded === "true"');
  await clean();
});
test('table: phone debit and credit, negative amounts, and navigation back to the same rows',async t=>{
  const s=await openMadang(t,{location:account,setup});
  const {page}=s;
  await page.wait('document.querySelector("tr[data-id]")');
  await page.size(390,900);
  assert.deepEqual(await page.js(`[...document.querySelectorAll('tr[data-id]')].map(row=>{
    const amount=row.querySelector('.record-lead-money'), title=row.querySelector('.record-title');
    return [amount.dataset.field,Math.abs(amount.getBoundingClientRect().top-title.getBoundingClientRect().top)<5,amount.querySelector('.record-label').textContent.trim()];
  })`),[['debit',true,'차변'],['credit',true,'대변']]);
  assert.equal(await page.js(`document.querySelector('tr[data-id="4"] [data-minus]').innerText.trim().replace(/\\s+/g,' ')`),'남은 금액 -₩933,350');
  await page.js(`location.hash='#/list/stock.quant?facets=free'`);
  await page.wait(`document.querySelector('h1')?.textContent==='재고 현황' && document.querySelector('[data-facet=free]').ariaPressed==='true'`);
  await page.js(`document.querySelector('tr[data-id="18"]').scrollIntoView({block:'center'});document.querySelector('tr[data-id="18"]').focus({preventScroll:true});`);
  const y=await page.js('scrollY');
  assert.ok(y>0);
  await page.key('Enter');
  await page.wait("document.querySelector('h1')?.textContent.includes('모의 거래처')");
  await page.click('.doc-facts a');
  await page.wait("document.querySelector('h1')?.textContent.includes('PO2612-00026')");
  await page.js('history.back()');
  await page.wait("document.querySelector('h1')?.textContent.includes('모의 거래처')");
  await page.click('.doc-crumbs a');
  await page.wait("document.activeElement?.dataset.id === '18'");
  assert.equal(await page.js('scrollY'),y);
  assert.equal(await page.js("document.querySelector('[data-facet=free]').ariaPressed"),'true');
  await s.clean();
});
test('lines: on a telephone debit and credit stand on the first line and say which they are',async t=>{
  const s=await openMadang(t,{location:purchase,setup});
  const {page}=s;
  await page.wait('document.querySelector(".stage-track")');
  assert.deepEqual(await page.js(`[...document.querySelectorAll('[data-header-action=secondary] madang-action > button')].map(b=>[b.textContent.trim(),b.dataset.kind])`),
    [['반려','danger'],['취소','danger'],['복사','tertiary']]);
  assert.match(await page.js("document.querySelector('[data-stage-state=past] .sr-only').textContent"),/지남/);
  assert.match(await page.js("document.querySelector('.flow-panel [data-state=done]').textContent"),/끝남/);
  assert.match(await page.js("document.querySelector('.flow-panel [data-state=todo]').textContent"),/시작 전/);
  assert.equal(await page.js("document.querySelector('.doc-totals [data-minus]').textContent"),'-₩500');
  await page.click('.page-actions button[data-primary]');
  await page.wait('document.querySelector(".server-dialog[open] tr[data-row]")');
  for (const width of [1024,390]) {
    await page.size(width,900);
    assert.ok(await page.js(`[...document.querySelectorAll('dialog[open] .line-scroll')].every(box=>box.scrollWidth<=box.clientWidth)`));
  }
  assert.deepEqual(await page.js(`[...document.querySelectorAll('dialog[open] tr[data-row]')].map(row=>{
    const amount=row.querySelector('.line-lead-money'), title=row.querySelector('.line-read-title');
    return [amount.dataset.field,Math.abs(amount.getBoundingClientRect().top-title.getBoundingClientRect().top)<5,amount.querySelector('.line-mobile-label').textContent.trim()];
  })`),[['credit',true,'대변'],['debit',true,'차변']]);
  const ends=await page.js("[...document.querySelectorAll('dialog[open] .line-lead-money')].map(e=>Math.round(e.getBoundingClientRect().right))");
  assert.equal(ends[0],ends[1]);
  assert.equal(await page.js("document.querySelector('dialog[open] [data-minus] .line-value').textContent.trim()"),'-500.00');
  await s.clean();
});
test('rail groups stay collapsible on desktop and in the drawer',async t=>{
  const s=await openMadang(t,{location:partner,setup});
  const {page}=s;
  await page.wait('document.querySelector(".rail .rail-group")');
  assert.deepEqual(await page.js(`[...document.querySelectorAll('.rail .rail-group')].map(b=>[b.textContent.trim(),b.ariaExpanded])`),
    [['거래처와 태그','true'],['상품과 단위','false']]);
  await page.size(390,900);
  await page.click('.menu-toggle');
  await page.click('dialog[open] .rail-group[aria-expanded=false]');
  await page.wait(`document.querySelector('dialog[open] a[href="#/list/product.product"]')`);
  assert.equal(await page.js(`document.querySelector('dialog[open] a[href="#/list/product.product"]')?.checkVisibility()`),true);
  await page.key('Escape');
  assert.equal(await page.js('document.querySelector(".mobile-menu").open'),false);
  await s.clean();
});

test('lines: a state in a table to read has the mark of the lists',async t=>{
  const s=await openMadang(t,{location:purchase,setup});
  const {page}=s;
  await page.wait('document.querySelector(".item-table cds-ng-shape-indicator")?.shadowRoot?.querySelector("svg")');
  assert.deepEqual(await page.js(`[...document.querySelectorAll('.item-table cds-ng-shape-indicator')].map(el=>[
    el.dataset.tone,el.shadowRoot.querySelector('svg').getClientRects().length>0,
    el.shadowRoot.textContent.trim().endsWith('완료')])`),[['good',true,true]]);
  await s.clean();
});


test('the third secondary action stays out of the menu when there is room',async t=>{
  const screen=await openMadang(t,{location:purchase,setup(app) {
    setup(app);
    const render=app.screen.bind(app);
    app.screen=location=>{
      const result=render(location);
      if (location===purchase) {
        const copy=result.createSurface.components.find(item=>item.id==='copy');
        copy.label='삭제';
        copy.variant='danger';
      }
      return result;
    };
  }});
  const {page}=screen;
  const actions="[data-header-action=secondary] madang-action > button";
  await page.wait(`document.querySelectorAll('${actions}').length===3`);
  assert.equal(await page.js("document.querySelector('.more-actions')"),null);
  assert.equal(await page.js(`[...document.querySelectorAll('${actions}')].at(-1).dataset.kind`),'danger');
  await page.size(390,900);
  await page.wait(`!document.querySelector('${actions}') && document.querySelector('.more-actions > button')`);
  await page.click('.more-actions > button');
  await page.wait(`[...document.querySelectorAll('.more-menu [role=menuitem]')].some(button=>button.textContent.trim()==='삭제')`);
  await screen.clean();
});

test('a quantity dialog fits a two-column table and keeps completion visible above a long body',async t=>{
  let extraColumns=false;
  const screen=await openMadang(t,{location:purchase,setup(app) {
    setup(app);
    app.record_action=()=>[create('dialog',[
      {id:'root',component:'Dialog',size:'large',title:'보낸 수량을 적으십시오',child:'section',
        actions:['back','done'],onClose:event('dialog.close')},
      {id:'section',component:'Section',columns:1,children:['moves']},
      {id:'moves',component:'LineItems',lines:at('/input/moves'),titleField:'product',canAdd:false,canRemove:false,canReorder:false,
        columns:[{field:'product',label:'상품',kind:'text',readonly:true},
          ...(extraColumns?[{field:'lots',label:'번호',kind:'text'},{field:'there',label:'있는 수량',kind:'number',readonly:true},
            {field:'note',label:'설명',kind:'text',width:'wide'}]:[]),
          {field:'quantity',label:'수량',kind:'number',digits:6}]},
      {id:'back',component:'ActionButton',label:'돌아가기',action:event('dialog.close')},
      {id:'done',component:'ActionButton',label:'완료',variant:'primary',
        action:event('dialog.submit',{dialog:'fixture',action:'complete',input:at('/input')})},
    ],{input:{moves:Array.from({length:20},(_,i)=>({id:String(i+1),cells:{
      product:`[PCK-BX-S] 택배 상자 소 22×19×9cm (${i+1} 개)`,quantity:String(i+1)}}))}},{sendDataModel:true})];
  }});
  const {page}=screen;
  await page.wait("document.querySelector('.page-actions button[data-primary]')");
  await page.size(1440,768);
  await page.click('.page-actions button[data-primary]');
  await page.wait("document.querySelector('dialog[open] .editable-lines[data-fit=table]')");
  const metrics=()=>page.js(`(()=>{
    const dialog=document.querySelector('dialog[open]');
    const body=dialog.querySelector('.dialog-body');
    const table=dialog.querySelector('.line-scroll');
    const done=dialog.querySelector('footer button[data-primary]').getBoundingClientRect();
    const rect=dialog.getBoundingClientRect();
    const rows=[...dialog.querySelectorAll('tbody tr[data-row]')];
    return {last:rows.length,lastVisible:rows.at(-1).getBoundingClientRect().bottom<=body.getBoundingClientRect().bottom+1,
      rowHeight:rows[0].getBoundingClientRect().height,mode:getComputedStyle(rows[0]).display,
      fits:rect.top>=0&&rect.bottom<=innerHeight&&table.scrollWidth<=table.clientWidth,
      scrollable:body.scrollHeight>body.clientHeight,done:done.top,footerVisible:done.bottom<=rect.bottom};
  })()`);
  const wide=await metrics();
  assert.equal(wide.last,20);
  assert.equal(wide.mode,'table-row');
  assert.ok(wide.rowHeight>=34&&wide.rowHeight<=40,JSON.stringify(wide));
  assert.ok(wide.fits&&wide.scrollable&&wide.footerVisible&&!wide.lastVisible,JSON.stringify(wide));
  await page.js("const body=document.querySelector('dialog[open] .dialog-body');body.scrollTop=body.scrollHeight");
  const end=await metrics();
  assert.ok(end.lastVisible);
  assert.equal(end.done,wide.done);
  await page.size(390,844);
  await page.wait("document.querySelector('dialog[open] .editable-lines[data-fit=stacked]')");
  const narrow=await metrics();
  assert.equal(narrow.mode,'grid');
  assert.ok(narrow.fits&&narrow.footerVisible,JSON.stringify(narrow));
  await page.key('Escape');
  await page.wait("!document.querySelector('.server-dialog[open]')");
  await page.size(1440,900);
  extraColumns=true;
  await page.click('.page-actions button[data-primary]');
  await page.wait("document.querySelector('dialog[open] .editable-lines[data-fit=stacked]')");
  assert.equal((await metrics()).mode,'grid');
  await screen.clean();
});

import assert from 'node:assert/strict';
import {test} from 'node:test';
import {EXAMPLE_NAMES} from '../fixtures/variants.mjs';
import {OVERFLOW} from '../overflow.mjs';
import {at,create,event,put} from '../fixtures/messages.mjs';
import {leads,months,report} from '../mock/screens.mjs';
import {frames as settle,openMadang,settled} from './madang-browser.mjs';

const lead='list/crm.lead';
const reportPath='report/account.income';
const chartPath='report/sale.sales';
const context={here:lead,list:at('/list')};
const monthOf=location=>Number(location.split('?month=')[1]??1);
const rowId=number=>number+'-'+number.toString(16).padStart(16,'0');

function setup(app) {
  const screen=app.screen.bind(app);
  const query=app.list_query.bind(app);
  const open=app.list_open.bind(app);
  app.screen=location=>{
    if(location===lead) {
      const view=leads(app.data);
      const {components,dataModel}=view.createSurface;
      const first=dataModel.columns.flatMap(lane=>lane.cards).find(card=>card.id==='34');
      first.badges=[{text:'오늘',tone:'warn'},{text:'정기 납품',tone:'neutral'}];
      first.note='전화하기 · 윤상담';
      dataModel.list={words:'',facets:[],group:'',sort:'',offset:0,open:[],selection:[]};
      const board=components.find(item=>item.component==='Board');
      board.onMove=event('board.move',context);
      board.onOpen=event('list.open',context);
      const filter=components.find(item=>item.component==='FilterBar');
      filter.query=at('/list/words');
      filter.selected=at('/list/facets');
      filter.onQuery=event('list.query',context);
      filter.onView=event('list.view',context);
      return view;
    }
    if(location.startsWith(reportPath)) {
      const {createSurface:surface}=months(monthOf(location));
      surface.dataModel.answers={};
      surface.dataModel.choices=['이번 달','지난달','이번 분기','지난 분기','올해','지난해']
        .map((label,i)=>({label,value:'month='+[1,6,12,20,30,40][i]}));
      surface.dataModel.rows=surface.dataModel.rows.map((row,i)=>({...row,id:rowId(i+1),
        cells:{...row.cells,...(i===0&&{name:'\u20035030 재고자산감모손실'}),
          ...(i===2&&{name:'\u20034010 상품매출'}),extra:'1,010.50',other:'900',more:'2,010',end:'4'}}));
      const table=surface.components.find(item=>item.component==='DataTable');
      table.onOpen=event('list.open',{here:reportPath,answers:at('/answers')});
      table.columns.push(...['extra','other','more','end'].map((field,i)=>({field,label:'합계 '+(i+1),type:'money'})));
      surface.components.find(item=>item.component==='PeriodBar').onSelect=event('list.query',{here:reportPath,answers:at('/answers')});
      return {version:'1.0',createSurface:surface};
    }
    if(location===chartPath) {
      const view=report();
      for(const item of view.createSurface.components.filter(item=>item.onSelect))
        item.onSelect=event('list.query',{here:'list/sale.order?view=chart',list:at('/list'),pick:true});
      view.createSurface.dataModel.list={words:'',facets:[],offset:0};
      return view;
    }
    return screen(location);
  };
  app.list_query=c=>{
    if(c.pick) return [app.notice('good','차트 항목을 골랐습니다.')];
    if(c.here===reportPath && c.set) return app.go(reportPath+'?'+c.set);
    return query(c);
  };
  app.list_open=c=>{
    if(c.here===lead) return app.go('form/crm.lead/'+c.id);
    if(c.here===reportPath) return app.go(reportPath+'?month='+Number(c.id.split('-')[0]));
    return open(c);
  };
}
const boardScreen=t=>openMadang(t,{location:lead,setup});
const reportScreen=t=>openMadang(t,{location:reportPath,setup});
const cards=(page,column)=>page.js(`[...document.querySelectorAll('[data-column="${column}"] .board-card')].map(card=>card.dataset.id)`);
async function waitBoard(page) {await page.wait("document.querySelector('.board-card[data-id=\"34\"]')");}
async function startDrag(page) {
  const from=await page.center('.board-card[data-id="34"]');
  await page.mouse('mousePressed',from);
  await page.mouse('mouseMoved',[from[0]+20,from[1]+5]);
  await page.wait("document.querySelector('.m-ghost')");
  return from;
}

test('board: a card is dragged to a place between two others',async t=>{
  const s=await boardScreen(t);
  const {page}=s;
  await waitBoard(page);
  await page.wait("document.querySelector('.board-badge cds-ng-shape-indicator')?.shadowRoot?.querySelector('svg')");
  const baseline=await page.js(`(()=>{
    const card=document.querySelector('.board-card[data-id="34"]');
    const badge=card.querySelector('.board-badge > span'),note=card.querySelector('.board-meta > span');
    const box=el=>el.getBoundingClientRect();
    return {delta:Math.abs(box(badge).bottom-box(note).bottom),
      gap:box(badge).left-box(badge.previousElementSibling).right,
      neutralIcon:!!card.querySelector('.board-badge[data-tone=neutral] cds-ng-shape-indicator')};
  })()`);
  assert.ok(baseline.delta<=1 && baseline.gap<=4 && !baseline.neutralIcon,JSON.stringify(baseline));
  const to=await page.js(`(()=>{const r=document.querySelector('.board-card[data-id="37"]').getBoundingClientRect();return [r.left+30,r.top+5];})()`);
  await startDrag(page);
  await page.wait("document.querySelector('.m-ghost .board-badge cds-ng-shape-indicator')?.shadowRoot?.querySelector('svg')");
  assert.equal(await page.js(`document.querySelector('.m-ghost .board-meta').textContent.trim()`),
    await page.js(`document.querySelector('.board-card[data-id="34"] .board-meta').textContent.trim()`));
  await page.mouse('mouseMoved',to);
  await page.wait("document.querySelector('[data-before] .board-card[data-id=\"37\"]')");
  await page.mouse('mouseReleased',to);
  await page.wait("document.querySelector('[data-column=qualified] .board-card[data-id=\"34\"]')");
  assert.deepEqual(await cards(page,'qualified'),['33','34','37']);
  assert.deepEqual(s.actions('board.move').map(a=>a.context),[{here:lead,list:{words:'',facets:[],group:'',sort:'',offset:0,open:[],selection:[]},id:'34',from:'new',to:'qualified',after:'33'}]);
  assert.equal(s.actions('list.open').length,0);
  await s.clean();
});

for(const [width,secondWidth] of [[1280,1440],[1000,1024]]) test(`board: every column has room at ${width} and a folded one takes a card too`,async t=>{
  const s=await openMadang(t,{location:lead,setup(app){
    setup(app);
    const send=app.screen.bind(app);
    app.screen=location=>{
      const response=send(location);
      if(location===lead){
        const data=response.createSurface.dataModel;
        data.columns=[...data.columns.slice(0,-2),{id:'talks',label:'협상',count:0,cards:[]},
          {...data.columns.at(-2),folded:true},data.columns.at(-1)];
      }
      return response;
    };
    const move=app.board_move.bind(app);
    app.board_move=args=>move(args).map(item=>{
      const data=item.updateDataModel;
      if(data?.surfaceId==='main'&&data.path==='/columns'){
        data.value=[...data.value.slice(0,-2),{id:'talks',label:'협상',count:0,cards:[]},
          {...data.value.at(-2),folded:true},data.value.at(-1)];
      }
      return item;
    });
  }});
  const {page}=s;
  await waitBoard(page);
  for(const viewport of [secondWidth,width]){
    await page.size(viewport,900);
    await page.wait("document.querySelectorAll('.board-folded').length===2");
    assert.ok(await page.js(`(b=>b.scrollWidth<=b.clientWidth)(document.querySelector('.board-lanes'))`),String(viewport));
  }
  const to=await page.center('.board-folded[data-column=lost]');
  await startDrag(page);
  await page.mouse('mouseMoved',to);
  await page.wait("document.querySelector('.board-folded[data-target]')");
  await page.mouse('mouseReleased',to);
  await page.wait("document.querySelector('.board-folded[data-column=lost]').textContent.includes('1건')");
  assert.equal(s.actions('board.move').length,1);
  const {id,from,to:destination,after}=s.actions('board.move')[0].context;
  assert.deepEqual([id,from,destination,after],['34','new','lost','']);
  assert.ok(await page.js("document.querySelector('.board-folded[data-column=lost]')"));
  await s.clean();
});

test('board: Escape cancels a drag and a phone leaves a peek of the next column',async t=>{
  const s=await boardScreen(t);
  const {page}=s;
  await waitBoard(page);
  const from=await startDrag(page);
  await page.key('Escape');
  await page.mouse('mouseReleased',from);
  assert.equal(s.actions('board.move').length,0);
  await page.wait("!document.querySelector('.m-ghost,.board-drop-end,[data-before]')");
  await page.size(390,900);
  await page.js("document.querySelector('.board-lanes').scrollLeft=0");
  await settle(page);
  const bounds=await page.js(`(()=>{
    const board=document.querySelector('.board-lanes'),[first,second]=board.querySelectorAll('.board-lane');
    const scope=board.getBoundingClientRect(),a=first.getBoundingClientRect(),b=second.getBoundingClientRect();
    return {board:scope.width,first:a.width,second:[b.left,b.right],right:scope.right,page:[document.documentElement.scrollWidth,innerWidth]};
  })()`);
  assert.ok(bounds.first>bounds.board*.75&&bounds.second[0]<bounds.right&&bounds.second[1]>bounds.right,JSON.stringify(bounds));
  assert.equal(bounds.page[0],bounds.page[1]);
  await s.clean();
});

test('board: lanes contain every card and their headers stay at the top of the scrollport',async t=>{
  const location='list/sale.order?view=board';
  const many=Array.from({length:18},(_,i)=>({id:String(i+1),title:'도토리숲 가상유치원',
    amount:'₩125,840',sub:'S2612-00043',badges:[{text:'출고 전',tone:'neutral'}],note:'2026-12-29 · 김영업'}));
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    app.screen=route=>route!==location?screen(route):create('main',[
      {id:'root',component:'Column',children:['head','board']},
      {id:'head',component:'PageHeader',title:'주문'},
      {id:'board',component:'Board',columns:at('/columns'),onOpen:event('list.open',{here:location,list:at('/list')})},
    ],{list:{},columns:[
      {id:'todo',label:'청구 전',count:many.length,total:'₩2,265,120',cards:many},
      {id:'ready',label:'청구할 것',count:1,cards:[{...many[0],id:'100'}]},
      ...['환불할 것','청구 완료','청구 마감'].map((label,i)=>({id:'status'+i,label,count:0,cards:[]})),
    ]});
  }});
  await page.wait("document.querySelectorAll('.board-card').length===19");
  for(const width of [1440,1024,768,390]){
    await page.size(width,900);
    const layouts=await page.js(`(()=>{
      const board=document.querySelector('.board-lanes');
      const lanes=[...board.querySelectorAll('.board-lane')];
      const bounds=lanes.map(lane=>lane.getBoundingClientRect());
      const contained=lanes.every((lane,i)=>[...lane.querySelectorAll('.board-card')].every(card=>card.getBoundingClientRect().bottom<=bounds[i].bottom));
      board.scrollTop=board.scrollHeight;
      const area=board.getBoundingClientRect(), header=lanes[0].querySelector('header').getBoundingClientRect();
      const last=lanes[0].querySelector('li:last-child .board-card').getBoundingClientRect();
      const short=lanes[1].getBoundingClientRect();
      const emptySpace=innerWidth!==1440 ||
        document.elementFromPoint(short.left+20,area.bottom-40)?.closest('[data-column]')===lanes[1];
      return {contained, equal:bounds.every(box=>box.height===bounds[0].height), scrolled:board.scrollTop>0,
        pinned:Math.abs(area.top-header.top)<=1, reachesEnd:last.bottom<=area.bottom && last.top>=header.bottom,emptySpace};
    })()`);
    assert.ok(Object.values(layouts).every(Boolean),`${width} ${JSON.stringify(layouts)}`);
  }
  await clean();
});

test('board: a card is moved with the keyboard and announced',async t=>{
  const s=await boardScreen(t);
  const {page}=s;
  await waitBoard(page);
  await page.js("document.querySelector('.board-card[data-id=\"34\"]').focus()");
  await page.key(' ');
  await page.wait("document.querySelector('madang-board [aria-live]').textContent.includes('집음')");
  await page.key('ArrowRight');
  await page.wait("document.activeElement?.closest('[data-column]')?.dataset.column==='qualified'");
  await page.key('ArrowDown');
  await page.wait("document.querySelector('madang-board [aria-live]').textContent.includes('2번째')");
  await settle(page);
  await page.key(' ');
  await page.wait("document.querySelector('.board-lanes').ariaBusy==='false' && document.querySelector('[data-column=qualified] [data-id=\"34\"]')");
  assert.deepEqual(await cards(page,'qualified'),['33','34','37']);
  const {id,from,to,after}=s.actions('board.move').at(-1).context;
  assert.deepEqual([id,from,to,after],['34','new','qualified','33']);
  await page.wait(`document.activeElement?.dataset.id==='34' &&
    document.activeElement.closest('.board-slot')?.querySelector('.board-move')`);
  await settled(page,s.mock);
  await page.key(' ');
  await page.wait("document.querySelector('madang-board [aria-live]').textContent.includes('집음')");
  await page.key('ArrowLeft');
  await page.wait("document.activeElement?.dataset.id==='34' && document.activeElement.closest('[data-column]')?.dataset.column==='new'");
  await page.key('Escape');
  await page.wait("document.querySelector('madang-board [aria-live]').textContent.includes('취소했습니다')");
  await page.wait("document.activeElement?.closest('[data-column]')?.dataset.column==='qualified'");
  assert.deepEqual(await cards(page,'qualified'),['33','34','37']);
  assert.equal(s.actions('board.move').length,1);
  await page.key('Enter');
  await page.wait("location.hash.endsWith('form/crm.lead/34')");
  await s.clean();
});

test('board: the menu moves without dragging, a refused move goes back',async t=>{
  const s=await boardScreen(t);
  const {page}=s;
  await waitBoard(page);
  await page.click('.board-slot:has([data-id="36"]) .board-move');
  await page.click('.board-move-menu:popover-open [data-to=won]');
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('팀장이 수주로 옮깁니다')");
  await page.wait("document.querySelector('madang-board [aria-live]').textContent.includes('돌렸습니다')");
  assert.deepEqual(await cards(page,'new'),['34','35','36']);
  await s.clean();
});

test('chart: arrow keys read the values, Enter selects, a table shows all',async t=>{
  const s=await openMadang(t,{location:chartPath,setup});
  const {page}=s;
  const hit='[data-a2ui-id=c2] .chart-interaction';
  await page.wait(`document.querySelector('${hit}')`);
  await page.js(`document.querySelector('${hit}').focus()`);
  await page.key('ArrowRight'); await page.key('ArrowRight');
  await page.wait("document.querySelector('[data-a2ui-id=c2] .chart-reading').textContent.includes('8월')");
  assert.match(await page.js("document.querySelector('[data-a2ui-id=c2] .chart-reading').textContent"),/8월.*김서연.*₩6,700,000/);
  await page.key('Enter');
  await page.wait("document.querySelector('.shell-notice')");
  assert.equal(s.actions('list.query').at(-1).context.category,'8월');
  assert.equal(s.actions('list.query').at(-1).context.series,'');
  await page.click('[data-a2ui-id=c1] [data-as-table]');
  await page.wait("document.querySelector('[data-a2ui-id=c1] .chart-data-active')");
  assert.equal(await page.js("document.querySelectorAll('[data-a2ui-id=c1] .chart-data-active tbody tr').length"),6);
  await s.clean();
});

test('chart: long names fit horizontally and a lone bar has a bounded plot',async t=>{
  const screen=await openMadang(t,{location:chartPath,setup(app) {
    setup(app);
    const render=app.screen.bind(app);
    app.screen=location=>{
      const answer=render(location);
      if(location===chartPath){
        const labels=['주식회사 바람개비 가상몰 한국 영업 지사','매우 긴 가상 거래처 이름이 들어간 항목','도토리숲 가상유치원 매입 담당 부서'];
        answer.createSurface.dataModel.bar={categories:labels.map((label,i)=>({id:String(i),label})),
          series:[{id:'one',label:'금액',points:['0','-2','6'],texts:['0','-2','6']}]};
      }
      return answer;
    };
    app.list_query=()=>[put('main','/bar',{categories:[{id:'one',label:'2026년 12월'}],
      series:[{id:'s',label:'매출',points:['20'],texts:['20']}]})];
  }});
  const {page,clean}=screen;
  await page.size(390,844);
  await page.wait("document.querySelectorAll('[data-a2ui-id=c2] .chart-row-name').length===3");
  assert.ok(await page.js("[...document.querySelectorAll('.chart-row-name')].every(x=>x.scrollWidth<=x.clientWidth+1)"));
  await page.click('[data-a2ui-id=c2] .chart-row-name');
  await page.size(1440,900);
  await page.wait("document.querySelector('[data-a2ui-id=c2] .chart-plot')?.width.baseVal.value>0");
  const width=await page.js("document.querySelector('[data-a2ui-id=c2] .chart-plot').width.baseVal.value");
  assert.ok(width<=440);
  await clean();
});

test('a bar chart keeps all names, however long and however narrow it is',async t=>{
  const s=await openMadang(t,{location:chartPath,setup(app){
    setup(app);
    const screen=app.screen.bind(app);
    app.screen=where=>{
      const reply=screen(where);
      if(where===chartPath){
        reply.createSurface.dataModel.bar={categories:EXAMPLE_NAMES,series:[{id:'one',label:'금액',
          points:EXAMPLE_NAMES.map((_,i)=>String(i+1)),texts:EXAMPLE_NAMES.map((_,i)=>String(i+1))}]};
      }
      return reply;
    };
  }});
  const {page}=s;
  for(const width of [360,1280]){
    await page.size(width,800);
    await page.wait(`document.querySelectorAll('[data-a2ui-id=c2] .chart-row-name').length===${EXAMPLE_NAMES.length}`);
    await settle(page);
    assert.deepEqual(await page.js("[...document.querySelectorAll('[data-a2ui-id=c2] .chart-row-name')].map(e=>e.textContent.trim())"),
      EXAMPLE_NAMES.map(name=>name.label));
    assert.ok(await page.js("[...document.querySelectorAll('[data-a2ui-id=c2] :is(.chart-row-name,.chart-row-value)')].every(e=>e.scrollWidth<=e.clientWidth+1)"));
    assert.equal(await page.js(OVERFLOW),'');
  }
  await page.click('[data-a2ui-id=c2] .chart-rows li:nth-child(2) button');
  await page.wait("document.querySelector('.shell-notice')");
  assert.equal(s.actions('list.query').at(-1).context.category,EXAMPLE_NAMES[1].id);
  await s.clean();
});

test('chart: ages use the full plot on desktop and fill the bar track on phones',async t=>{
  const location='report/account.receivable';
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    app.screen=route=>route!==location?screen(route):create('main',[
      {id:'root',component:'Column',children:['head','chart','table']},
      {id:'head',component:'PageHeader',title:'채권 연령표'},
      {id:'chart',component:'Chart',title:'거래처별 합계',kind:'bar',data:at('/chart')},
      {id:'table',component:'DataTable',columns:[{field:'name',label:'거래처'}],rows:at('/rows')},
    ],{chart:{
      categories:['주식회사 바람개비가상몰','주식회사 구름다리모의출판','달팽이언덕 카페','푸른고래섬 문구점',
        '은하철길 가상숙소','세모네모가상건축사사무소','종이배모의디자인','이손님'].map((label,i)=>({id:String(i),label})),
      series:[{id:'s',label:'합계',points:['4180016','4030455','2950920','1834250','1387980','900900','223960','21560'],
        texts:['₩4,180,016','₩4,030,455','₩2,950,920','₩1,834,250','₩1,387,980','₩900,900','₩223,960','₩21,560']}],
    },rows:[{id:'1',cells:{name:'주식회사 바람개비가상몰'}}]});
  }});
  await page.size(1440,900);
  await page.wait("document.querySelector('.chart-plot')?.width.baseVal.value>1056");
  assert.ok(await page.js(`document.querySelector('.table-scroll thead th').getBoundingClientRect().top<634 &&
    [...document.querySelectorAll('.chart-plot text')].some(t=>t.textContent==='200만')`));
  await page.size(390,844);
  await page.wait("document.querySelector('.chart-strip rect')?.getBoundingClientRect().width>0");
  assert.ok(await page.js(`(()=>{
    const bar=document.querySelector('.chart-strip rect');
    return bar.getBoundingClientRect().width>=bar.ownerSVGElement.getBoundingClientRect().width*.95;
  })()`));
  await clean();
});

test('report self-links make separate history entries and restore table position',async t=>{
  const s=await reportScreen(t);
  const {page}=s;
  const row='tr[data-id="'+rowId(30)+'"]';
  await page.wait(`document.querySelector('${row}')`);
  await page.js(`document.querySelector('${row}').scrollIntoView({block:'center'})`);
  const before=await page.js("document.querySelector('.table-scroll').scrollTop");
  assert.ok(before>0);
  await page.click(row+' [data-field=name] button');
  await page.wait("location.hash.endsWith('month=30')");
  assert.equal(s.actions('list.open').at(-1).context.field,'name');
  assert.equal(await page.js("document.querySelector('.table-scroll').scrollTop"),0);
  await page.js('history.back()');
  await page.wait(`document.activeElement?.dataset.id===${JSON.stringify(rowId(30))}`);
  assert.equal(await page.js("document.querySelector('.table-scroll').scrollTop"),before);
  await s.clean();
});

test('report periods keep focus and update the current history entry',async t=>{
  const s=await reportScreen(t);
  const {page}=s;
  await page.wait("document.querySelector('[data-step=right]')");
  const length=await page.js('history.length');
  assert.equal(await page.js("document.querySelector('[data-step=left]').ariaDisabled"),'true');
  await page.click('[data-step=left]');
  assert.equal(s.actions('list.query').length,0);
  assert.equal(await page.js("document.querySelector('[data-choice][aria-pressed=true]').textContent.trim()"),'이번 달');
  await page.js("document.querySelector('[data-step=right]').focus()");
  for(const month of [2,3]){
    await page.key('Enter');
    await page.wait(`location.hash.endsWith('month=${month}') && document.activeElement?.dataset.step==='right'`);
  }
  assert.deepEqual(s.actions('list.query').map(({context})=>context),[2,3].map(n=>({here:reportPath,answers:{},set:'month='+n})));
  assert.equal(await page.js('history.length'),length);
  await page.click('[data-choice="month=40"]');
  await page.wait("document.querySelector('[data-step=right]').ariaDisabled==='true'");
  await page.size(390,844);
  assert.ok(await page.js(`(()=>{
    const left=document.querySelector('[data-step=left]'), right=document.querySelector('[data-step=right]');
    const choices=document.querySelectorAll('.period [data-choice]');
    return [...choices].every(e=>e.getBoundingClientRect().right<=innerWidth) && choices[0].getBoundingClientRect().top<choices[5].getBoundingClientRect().top &&
      left.getBoundingClientRect().top===right.getBoundingClientRect().top &&
      getComputedStyle(left).backgroundColor!==getComputedStyle(right).backgroundColor;
  })()`));
  await s.clean();
});

test('report figures align decimals and retain a pinned name on a phone',async t=>{
  const s=await reportScreen(t);
  const {page}=s;
  await page.wait("document.querySelector('[data-shape=figures] tbody td[data-field=usd]')");
  const dots=await page.js(`[...[...document.querySelectorAll('td[data-field=usd] button')].slice(0,3),
    ...document.querySelectorAll('.totals-row [data-sum=usd] .record-sum')].map(node=>{
    const r=document.createRange(),text=[...node.childNodes].find(n=>n.nodeType===3 && n.data.trim())??node.firstChild;
    const i=text.data.indexOf('.');r.setStart(text,i<0?text.length:i);r.collapse(true);return Math.round(r.getBoundingClientRect().left);
  })`);
  assert.equal(dots.length,5);
  assert.ok(Math.max(...dots)-Math.min(...dots)<=1,JSON.stringify(dots));
  await page.size(390,844);
  await page.wait("document.querySelector('.figure-hint')");
  const indent=await page.js(`(()=>{
    const [top,child]=[...document.querySelectorAll('.row-number .figure-link')].slice(0,2).reverse();
    const range=document.createRange();
    range.selectNodeContents(child);
    const lines=[...range.getClientRects()].map(box=>box.left);
    range.selectNodeContents(document.querySelectorAll('.row-number .figure-link')[2]);
    return {start:top.getBoundingClientRect().left,lines,short:[...range.getClientRects()].length};
  })()`);
  assert.ok(indent.lines.length>=2 && indent.lines.every(x=>x===indent.lines[0] && x>=indent.start+10),JSON.stringify(indent));
  assert.equal(indent.short,1);
  const nameEdges=`(()=>{const {left,right}=document.querySelector('[data-shape=figures] tbody tr:nth-child(3) td').getBoundingClientRect(); return [left,right];})()`;
  const name=await page.js(nameEdges);
  await page.js("const t=document.querySelector('.table-scroll');t.scrollLeft=t.scrollWidth");
  assert.deepEqual(await page.js(nameEdges),name);
  assert.ok(await page.js("document.querySelector('[data-shape=figures] thead th:last-child').getBoundingClientRect().right<=innerWidth"));
  assert.ok(await page.js("document.documentElement.scrollWidth===innerWidth"));
  assert.ok(await page.js("document.querySelector('thead').getClientRects().length>0 && document.querySelector('tbody tr td:last-child').getBoundingClientRect().right<=innerWidth"));
  await page.size(1440,900);
  const won=n=>`tr[data-id="${rowId(n)}"] [data-field=won] button`;
  assert.notEqual(await page.js(`getComputedStyle(document.querySelector('${won(1)}')).color`),
    await page.js(`getComputedStyle(document.querySelector('${won(2)}')).color`));
  await page.click(won(2));
  await page.wait("document.querySelector('main').dataset.location.endsWith('month=2')");
  assert.deepEqual(s.actions('list.open').at(-1).context,{here:reportPath,answers:{},id:rowId(2),field:'won'});
  await s.clean();
});

test('report: five small figure columns fit on a phone and need no scroll hint',async t=>{
  const {page,clean}=await openMadang(t,{location:reportPath,setup(app){
    setup(app);
    const screen=app.screen.bind(app);
    app.screen=location=>{
      const answer=screen(location);
      if(location===reportPath) {
        const {components,dataModel}=answer.createSurface;
        components.find(item=>item.component==='DataTable').columns=[
          {field:'name',label:'구분'}, {field:'won',label:'수주',type:'number'},
          {field:'usd',label:'수주 금액',type:'money'}, {field:'extra',label:'실주',type:'number'},
          {field:'other',label:'수주율(%)',type:'number'},
        ];
        dataModel.rows=[{id:'1',cells:{name:'2026년 12월',won:'5',usd:'23,070,000',extra:'4',other:'55.6'}}];
      }
      return answer;
    };
  }});
  await page.size(390,844);
  await page.wait("document.querySelector('thead th:last-child')?.textContent.includes('수주율')");
  await settle(page);
  assert.ok(await page.js(`(()=>{
    const scroll=document.querySelector('.table-scroll');
    return scroll.scrollWidth<=scroll.clientWidth && !document.querySelector('.figure-hint');
  })()`));
  await clean();
});

for(const {location,columns,values,text,tight} of [
  {location:'report/account.ledger',columns:[['일자','date'],['전표','text'],['거래처','text'],['내용','text'],
    ['차변','money'],['대변','money'],['잔액','money']],
    values:['2026-11-09','BK/2026/00009','너른마당모의빌딩','R-10','','990,000','41,010,000'],text:2,tight:[0,1,5,6]},
  {location:'report/purchase.products',columns:[['상품','text'],['수량','number'],['단위','text'],['평균 단가','number'],
    ['구매 금액','money'],['비중(%)','number']],
    values:['[PAP-A3-75] 복사지 A3 75g','1,000','권(500장)','14,250.50','14,250,500','28.1'],text:0,tight:[1,2,3,4,5]},
]) test(`report: ${location} keeps text readable and whole values on a phone`,async t=>{
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    app.screen=route=>route!==location?screen(route):create('main',[
      {id:'root',component:'Column',children:['head','table']},
      {id:'head',component:'PageHeader',title:'보고서'},
      {id:'table',component:'DataTable',columns:columns.map(([label,type],i)=>({field:'c'+i,label,type})),rows:at('/rows')},
    ],{rows:[{id:'0',cells:Object.fromEntries(values.map((value,i)=>['c'+i,value]))}]});
  }});
  await page.size(390,844);
  await page.wait("document.querySelector('.figure-hint')");
  const stats=await page.js(`(()=>{
    const area=document.querySelector('.table-scroll');
    const cells=[...area.querySelectorAll('tbody td')], cell=cells[${text}];
    const first=cells[0].getBoundingClientRect(), {width,height}=cell.getBoundingClientRect();
    const singleLine=${JSON.stringify(tight)}.every(i=>{
      const range=document.createRange();range.selectNodeContents(cells[i]);
      const lines=[...range.getClientRects()].filter(box=>box.width>0 && box.height>0);
      return getComputedStyle(cells[i]).whiteSpace==='nowrap' && lines.every(line=>line.top===lines[0].top);
    });
    area.scrollLeft=area.scrollWidth;
    const tail=cells.at(-1).getBoundingClientRect(), box=area.getBoundingClientRect();
    return {width,height,singleLine,pinned:cells[0].getBoundingClientRect().left===first.left,
      reachesEnd:area.scrollLeft>0 && tail.right<=box.right && tail.left>=first.right};
  })()`);
  assert.ok(stats.width>=94 && stats.height<=54 && stats.singleLine && stats.pinned && stats.reachesEnd,JSON.stringify(stats));
  await clean();
});

test('document: current stage is centered with the actionable stages',async t=>{
  const location='form/crm.lead/34';
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    app.screen=route=>route!==location?screen(route):create('main',[
      {id:'root',component:'Column',children:['head','stage']},
      {id:'head',component:'PageHeader',title:'기회'},
      {id:'stage',component:'StageTrack',value:'proposal',
        stages:[{value:'new',label:'접수'},{value:'proposal',label:'제안'},{value:'talks',label:'협상'}],
        onSelect:event('record.action',{here:location,action:'stage'})},
    ],{});
  }});
  await page.wait("document.querySelector('.stage-label')");
  for(const width of [1440,390]){
    await page.size(width,900);
    assert.ok(await page.js(`(()=>{
      const centers=[...document.querySelectorAll('.stage-label')].map(label=>{
        const box=label.getBoundingClientRect();
        return box.top+box.height/2;
      });
      return centers.length===3 && Math.max(...centers)-Math.min(...centers)<=1;
    })()`));
  }
  await clean();
});

test('print retains the report heading and full table after a dark, narrow screen',async t=>{
  const s=await reportScreen(t);
  const {page}=s;
  await page.wait("document.querySelector('[data-shape=figures]')");
  await page.scheme('dark'); await page.size(390,844);
  await page.send('Emulation.setEmulatedMedia',{media:'print',features:[{name:'prefers-color-scheme',value:'dark'}]});
  await page.size(700,844);
  assert.ok(await page.js(`document.querySelector('h1').checkVisibility() && !document.querySelector('.period').checkVisibility()
    && document.querySelector('thead th:last-child').getBoundingClientRect().right<=innerWidth`));
  assert.deepEqual(await page.js(`['thead','tbody tr','tbody td'].map((q,i)=>{
    const style=getComputedStyle(document.querySelector(q)); return i===2?style.position:style.display;
  })`),['table-header-group','table-row','static']);
  assert.deepEqual(await page.js(`[...document.querySelectorAll('main button')].filter(e=>e.checkVisibility()).length`),0);
  await page.wait(`[...document.querySelector('tbody tr').cells].every(cell=>getComputedStyle(cell).backgroundColor==='rgb(255, 255, 255)')`);
  assert.equal(await page.js('getComputedStyle(document.body).colorScheme'),'light');
  assert.equal(await page.js('getComputedStyle(document.body).backgroundColor'),'rgb(255, 255, 255)');
  await s.clean();
});


test('report parameters recalculate while the typed text and focus stay in place',async t=>{
  const s=await openMadang(t,{location:reportPath,setup(app) {
    setup(app); const show=app.screen.bind(app);
    app.screen=where=>{
      const response=show(where);
      if(where.startsWith(reportPath)){
        const surface=response.createSurface;
        surface.components[0].children.splice(1,0,'answers');
        surface.components.push({id:'answers',component:'Section',columns:4,children:['search']},
          {id:'search',component:'InputField',label:'계정과목 찾기',value:at('/answers/search'),
            onChange:event('list.query',{here:reportPath,answers:at('/answers')})});
        surface.dataModel.answers.search='';
      }
      return response;
    };
    app.list_query=({answers})=>[put('main','/chosen',answers.search),app.notice('good',answers.search)];
  }});
  const {page}=s;
  await page.wait("document.querySelector('#main-search-input')");
  await page.click('#main-search-input');
  await page.type('보통예금');
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('보통예금')");
  assert.equal(s.actions('list.query').at(-1).context.answers.search,'보통예금');
  assert.equal(await page.js("document.activeElement.id"),'main-search-input');
  assert.equal(await page.js("document.activeElement.value"),'보통예금');
  await s.clean();
});

test('a printed document keeps its letterhead, facts, lines and sums',async t=>{
  const s=await openMadang(t,{location:'form/sale.order/12'});
  const {page}=s;
  await page.wait("document.querySelector('.item-table tbody tr')");
  assert.ok(await page.js("!document.querySelector('.print-letterhead').checkVisibility() && document.querySelector('[data-screen-only]').checkVisibility()"));
  await page.send('Emulation.setEmulatedMedia',{media:'print'});
  const parts=await page.js(`{
    const vis=s=>!!document.querySelector(s)?.checkVisibility();
    ['.print-letterhead','.doc-facts','.item-table tbody tr','.doc-totals','h1','.item-table thead',
      '.top','.rail','.timeline','.page-actions','[data-screen-only]','.doc-crumbs','.stage-track','.flow-panel','.doc-amount'].map(vis)
  }`);
  assert.deepEqual(parts,[true,true,true,true,true,true,false,false,false,false,false,false,false,false,false]);
  assert.match(await page.js("document.querySelector('.print-letterhead').innerText"),/다온무역\s+사업자등록번호 000-00-00000/);
  assert.ok(await page.js(`document.querySelector('.doc-facts').getBoundingClientRect().left===
    document.querySelector('.print-letterhead').getBoundingClientRect().left &&
    document.querySelector('.doc-totals').getBoundingClientRect().top>=document.querySelector('.item-table').getBoundingClientRect().bottom`));
  await s.clean();
});

test('a printed list leaves out selection and prints the record name',async t=>{
  const s=await openMadang(t,{location:'list/sale.order'});
  const {page}=s;
  await page.wait("document.querySelector('tr[data-id] .record-link')");
  const name=await page.js("document.querySelector('tr[data-id] .record-link').textContent");
  assert.ok(await page.js("document.querySelector('tr[data-id] label').checkVisibility()"));
  await page.send('Emulation.setEmulatedMedia',{media:'print'});
  const state=await page.js(`{
    const vis=s=>!!document.querySelector(s)?.checkVisibility();
    [vis('madang-filter'),vis('.pager'),vis('tr[data-id] input'),vis('tr[data-id] .record-link'),
      document.querySelector('tr[data-id] .figure-print').innerText]
  }`);
  assert.deepEqual(state,[false,false,false,false,name]);
  const edges=await page.js(`['.print-letterhead','thead th:last-child','tr[data-id] td:last-child']
    .map(q=>document.querySelector(q).getBoundingClientRect().right)`);
  assert.ok(Math.max(...edges)-Math.min(...edges)<=1,JSON.stringify(edges));
  await s.clean();
});

test('the browser and document breadcrumb return to the opened list row',async t=>{
  const s=await openMadang(t,{location:'list/sale.order'});
  const {page}=s;
  await page.wait("document.querySelector('tr[data-id] [data-field=date]')");
  await page.size(1280,500);
  const id=await page.js("[...document.querySelectorAll('tr[data-id]')].at(-2).dataset.id");
  for(const back of [()=>page.js('history.back()'),()=>page.click('.doc-crumbs a')]){
    const row=`tr[data-id="${id}"]`;
    await page.js(`document.querySelector('${row}').scrollIntoView({block:'center'})`);
    const place=await page.js('Math.round(scrollY)');
    assert.ok(place>100);
    await page.click(row+' [data-field=date]');
    await page.wait("document.querySelector('.doc-crumbs a') && document.activeElement?.localName==='h1' && scrollY===0");
    await back();
    await page.wait(`document.activeElement?.dataset.id===${JSON.stringify(id)}`);
    assert.equal(await page.js('Math.round(scrollY)'),place);
  }
  await page.js('history.forward()');
  await page.wait(`document.querySelector('main').dataset.location==='form/sale.order/${id}'`);
  await s.clean();
});

test('the breadcrumb returns to the filtered list and the menu opens its base address',async t=>{
  const list='list/sale.order';
  const s=await openMadang(t,{location:list+'?facets=quote'});
  const {page}=s;
  await page.wait("document.querySelector('[data-facet=quote]')?.ariaPressed==='true'");
  await page.click('tr[data-id] [data-field=date]');
  await page.wait("document.querySelector('.doc-crumbs a')");
  await page.click('.doc-crumbs a');
  await page.wait("location.hash.endsWith('?facets=quote') && document.querySelector('[data-facet=quote]')?.ariaPressed==='true'");
  await page.click('.rail a[href="#/'+list+'"]');
  await page.wait("location.hash.endsWith('list/sale.order') && document.querySelector('[data-facet=quote]')?.ariaPressed==='false'");
  await s.clean();
});

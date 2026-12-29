import assert from 'node:assert/strict';
import {test} from 'node:test';
import {answer,at,create,event,put,remove} from '../fixtures/messages.mjs';
import {openMadang} from './madang-browser.mjs';

const project='form/project.project/1';
const user='form/res.users/new';
const groups=Array.from({length:9},(_,i)=>({id:String(i+1),label:'사용 권한 그룹 '+(i+1),detail:'문서를 보고 관리하는 그룹입니다.'}));
const heading=title=>({id:'head',component:'PageHeader',title});
const column=children=>({id:'root',component:'Column',children});
const field=(id,label,value)=>({id,component:'Field',label,value});
const launchAction=(id,label,action)=>({id,component:'ActionButton',label,action:event('record.action',{here:user,action})});
const secretField={id:'secret',component:'InputField',kind:'password',label:'새 비밀번호',value:at('/answers/password')};
const noAccess='form/project.project/88';

function setup(app) {
  const original=app.screen.bind(app);
  app.screen=location=>{
    if(location===project) return create('main',[
      column(['head','info','warn','bad','fields','extra','timeline','extension']),
      heading('프로젝트 보관함'),
      {id:'info',component:'Notice',text:'설정 안내',tone:'info',actions:['action']},
      {id:'warn',component:'Notice',text:'승인이 필요합니다.',tone:'warn'},
      {id:'bad',component:'Notice',text:'저장할 수 없습니다.',tone:'bad'},
      launchAction('action','다음','next'),
      {id:'fields',component:'Section',title:'상품',columns:2,children:['type','unit','cost','stock']},
      field('type','종류','물품'),field('unit','단위','롤'),field('cost','원가','6,480.36'),field('stock','가용','22'),
      {id:'extra',component:'Section',screenOnly:true,children:['empty']},
      {id:'empty',component:'Text',variant:'caption',text:'비어 있는 항목: 주소, 설명, 연락처'},
      {id:'timeline',component:'Timeline',title:'이력',entries:[{id:'1',kind:'change',at:'2026-12-29',author:'시스템',changes:[{label:'승인 한도',from:'0',to:'2,000,000'}]}]},
      {id:'extension',component:'ProjectGantt',vendorData:true},
    ],{});
    if(location===noAccess) return create('main',[heading('찾을 수 없습니다'),column(['head'])],{});
    if(location===user) return create('main',[
      column(['head','section','password','token']),
      heading('새 사용자'),
      {id:'section',component:'Section',title:'권한',children:['name','date','count','select','groups']},
      {id:'name',component:'InputField',kind:'text',label:'이름',value:at('/draft/name')},
      {id:'date',component:'InputField',kind:'date',label:'입사일',value:at('/draft/date')},
      {id:'count',component:'InputField',kind:'number',label:'안전 한도',suffix:'명',value:at('/draft/count')},
      {id:'select',component:'InputField',kind:'select',label:'종류',options:[{label:'AD',value:'ad'}],value:at('/draft/select')},
      {id:'groups',component:'RecordPicker',label:'그룹',source:'res.groups',multiple:true,wide:true,value:at('/draft/groups')},
      launchAction('password','비밀번호 새로 정하기','reset_password'),launchAction('token','토큰 만들기','new_token'),
    ],{draft:{name:'',date:'',count:'5',select:'ad',groups:groups.slice(0,8).map(({id,label})=>({id,label}))}},{sendDataModel:true});
    if(location==='list/product.product') return create('main',[
      heading('상품'),column(['head','table']),
      {id:'table',component:'DataTable',columns:[{field:'name',label:'상품',type:'text'},{field:'cost',label:'원가',type:'number'}],
        rows:[{id:'1',cells:{name:'라벨',cost:'6,480.36'}},{id:'2',cells:{name:'클립',cost:'1,050'}}]},
    ],{});
    return original(location);
  };
  app.record_action=({action})=>[create('dialog',[
    {id:'root',component:'Dialog',title:action==='new_token'?'새 토큰':'비밀번호 새로 정하기',child:'secret',actions:['cancel'],onClose:event('dialog.close')},
    action==='new_token'?{...secretField,kind:'multiline',label:'토큰',value:at('/answers/token')}:secretField,
    {id:'cancel',component:'ActionButton',label:'돌아가기',action:event('dialog.close')},
  ],{answers:action==='new_token'?{token:'demo-once-only'}:{password:''}},{sendDataModel:true})];
  app.dialog_close=()=>[remove('dialog')];
  app.replyForTest=(action,body)=>{
    const call=body.messages[0]?.callAgentFunction;
    if(call?.callFunction?.['@call']==='recordSearch') return [answer(call.functionCallId,groups)];
  };
}

test('server screens can use an unknown route name and unknown widgets are reported in place',async t=>{
  const {page,clean}=await openMadang(t,{location:project,setup});
  await page.wait("document.querySelector('main h1')?.textContent==='프로젝트 보관함'");
  await page.wait("document.querySelector('[data-a2ui-id=extension]')?.textContent.includes('ProjectGantt')");
  assert.ok(await page.js(`(()=>{
    const f=[...document.querySelectorAll('.read-field dt')].map(e=>e.getBoundingClientRect().top);
    const notices=[...document.querySelectorAll('.document-notice')];
    const action=notices[0].querySelector('button').getBoundingClientRect();
    return f.length===4 && f.every(y=>y===f[0]) &&
      notices.map(n=>n.querySelector('use').getAttribute('href')).join(',').includes('#icon-information,#icon-warning,#icon-error') &&
      notices.every(n=>n.querySelector('.sr-only').textContent.trim()) &&
      notices[0].getBoundingClientRect().right-action.right<=10 &&
      document.querySelector('.timeline dd .sr-only').textContent.includes('에서');
  })()`));
  await page.size(390,900);
  assert.ok(await page.js(`(()=>{
    const section=document.querySelector('.doc-section[data-screen-only]');
    const t=section.querySelector('p');
    const fields=[...document.querySelectorAll('.read-field dt')].map(e=>e.getBoundingClientRect().top);
    return t.clientWidth/section.clientWidth>.9 && fields[0]===fields[1] && fields[2]>fields[0];
  })()`));
  await page.js(`location.hash='#/${noAccess}'`);
  await page.wait("document.querySelector('main h1')?.textContent==='찾을 수 없습니다'");
  // This test deliberately sends an uncatalogued component.
  await clean(/^$/,['answer: message 5: component "extension": unknown type ProjectGantt']);
});

test('compact form controls and eight selected groups use the available width',async t=>{
  const {page,clean}=await openMadang(t,{admin:true,location:user,setup});
  await page.wait("document.querySelectorAll('.chosen-records li').length===8");
  for(const width of [1440,390]) {
    await page.size(width,900);
    assert.ok(await page.js(`(()=>{
      const pick=s=>document.querySelector(s);
      const label=pick('[data-kind=text] input').getBoundingClientRect();
      const date=pick('[data-kind=date] input').getBoundingClientRect();
      const num=pick('[data-kind=number] input'), amount=num.getBoundingClientRect();
      const unit=pick('.input-suffix').getBoundingClientRect();
      const box=pick('.record-many').getBoundingClientRect();
      const chips=[...document.querySelectorAll('.chosen-records li')].map(li=>li.getBoundingClientRect());
      return date.width<=210 && amount.width<label.width && getComputedStyle(num).textAlign==='end' &&
        unit.left-amount.right<=8 && unit.left>=amount.right &&
        chips.every(c=>c.left>=box.left && c.right<=box.right && c.bottom<=box.bottom) &&
        (innerWidth>390 || box.height>40 && chips.at(-1).top>chips[0].top);
    })()`));
  }
  await page.click('.record-many input');
  await page.wait("document.querySelector('.record-hits [role=option] small')?.textContent.includes('관리하는')");
  await clean();
});

test('multi-select has one border, fits the search beside six chips, and preserves error and read-only states',async t=>{
  const location='form/product.product/new';
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    const picker=(id,label,extra)=>({id,component:'RecordPicker',source:'account.tax',label,multiple:true,value:at('/draft/'+id),...extra});
    app.screen=route=>route!==location?screen(route):create('main',[
      column(['head','fields']),heading('새 상품'),
      {id:'fields',component:'Section',title:'상품과 세금',children:['name','sales','purchase','locked']},
      {id:'name',component:'InputField',kind:'text',label:'이름',value:at('/draft/name')},
      picker('sales','매출 세금',{}),
      picker('purchase','매입 세금',{error:'세금을 확인하십시오.'}),
      picker('locked','읽기 전용 세금',{readonly:true}),
    ],{draft:{name:'',sales:[],purchase:['회계 관리','장부 조회','회계','원가와 매입 단가 조회','거래처 관리','내부 사용자']
      .map((label,i)=>({id:String(i+1),label})),
      locked:[{id:'1',label:'기본 매입 세금'}]}},{sendDataModel:true});
  }});
  await page.wait("document.querySelector('[data-a2ui-id=locked] .record-many input')");
  const purchase='[data-a2ui-id=purchase] .record-many input';
  for(const width of [1440,390]) for(const theme of ['light','dark']){
    await page.size(width,900);
    await page.scheme(theme);
    await page.js(`document.querySelector('${purchase}').focus()`);
    const metrics=await page.js(`(()=>{
      const pick=id=>document.querySelector('[data-a2ui-id='+id+'] .record-many');
      const sales=pick('sales'), purchase=pick('purchase'), locked=pick('locked');
      const all=[sales,purchase,locked];
      const style=getComputedStyle(purchase), input=purchase.querySelector('input');
      const emptyHeight=sales.getBoundingClientRect().height;
      const otherHeight=document.querySelector('[data-a2ui-id=name] input').getBoundingClientRect().height;
      const error=document.getElementById(input.getAttribute('aria-describedby'));
      const chip=purchase.querySelector('li:last-child').getBoundingClientRect();
      const search=input.getBoundingClientRect();
      const placeholder=getComputedStyle(input,'::placeholder');
      return {
        single:all.every(box=>{const s=getComputedStyle(box.querySelector('input'));return s.borderTopWidth==='0px' && s.backgroundColor==='rgba(0, 0, 0, 0)' && s.outlineStyle==='none';}),
        sameHeight:Math.abs(emptyHeight-otherHeight)<=1,
        inline:innerWidth<1440 || (search.left>=chip.right && search.top<chip.bottom && search.bottom>chip.top),
        focus:style.outlineStyle==='solid' && style.outlineWidth==='2px',
        placeholder:placeholder.opacity==='1' && placeholder.color!==style.backgroundColor,
        invalid:input.getAttribute('aria-invalid')==='true' && error?.textContent.includes('세금을 확인') &&
          style.borderTopColor!==getComputedStyle(sales).borderTopColor,
        readonly:locked.querySelector('input').readOnly && !locked.querySelector('button'),
      };
    })()`);
    assert.ok(Object.values(metrics).every(Boolean),`${width} ${theme} ${JSON.stringify(metrics)}`);
  }
  await page.click('[data-a2ui-id=locked] input');
  assert.equal(await page.js("document.querySelector('[data-a2ui-id=locked] input').getAttribute('aria-expanded')"),'false');
  await clean();
});

test('price check shows only its prompt until a product is picked and keeps the last column reachable',async t=>{
  const location='report/base.price_check';
  const product={id:'42',label:'복사지 A4 75g'};
  const fields=[['가격표','text'],['단가','money'],['금액','money'],['적용한 규칙','text'],['방식','text'],
    ['견적서의 단가','money'],['견적서의 할인(%)','number']];
  const {page,clean}=await openMadang(t,{location,setup(app){
    const screen=app.screen.bind(app);
    app.screen=route=>route!==location?screen(route):create('main',[
      column(['head','answers','table']),heading('가격 확인'),
      {id:'answers',component:'Section',columns:4,children:['product']},
      {id:'product',component:'RecordPicker',source:'report/base.price_check/product',label:'상품',required:true,
        value:at('/answers/product'),onChange:event('list.query',{here:location,answers:at('/answers')})},
      {id:'table',component:'DataTable',columns:fields.map(([label,type],i)=>({field:'c'+i,label,type})),
        rows:at('/rows'),emptyText:"위에서 '상품'부터 정해 주십시오."},
    ],{answers:{product:{id:'',label:''}},rows:[]});
    app.replyForTest=(action,body)=>{
      const call=body.messages[0]?.callAgentFunction;
      if(call?.callFunction?.['@call']==='recordSearch') return [answer(call.functionCallId,[product])];
      if(action?.name==='list.query'){
        const row={id:'0',cells:{c0:'기본 가격표',c1:'₩5,200',c2:'₩5,200',c3:'규칙 없음',c4:'판매가',c5:'₩5,200',c6:'0.00'}};
        return [put('main','/rows',action.context.answers.product.id?[row]:[])];
      }
    };
  }});
  await page.size(390,900);
  const empty="document.querySelector('madang-table [role=status]')?.textContent.includes('상품')";
  await page.wait(empty);
  assert.ok(await page.js("!document.querySelector('madang-table thead, madang-table .figure-hint')"));
  await page.click('madang-record input');
  await page.wait("document.querySelector('.record-hits [role=option]')");
  await page.click('.record-hits [role=option]');
  await page.wait("document.querySelector('td[data-field=c6]')?.textContent.trim()==='0.00'");
  await page.wait("document.querySelector('.figure-hint')");
  const layout=await page.js(`(()=>{
    const table=document.querySelector('.table-scroll'), first=table.querySelector('td:first-child'), last=table.querySelector('td:last-child');
    const firstLeft=first.getBoundingClientRect().left;
    const headers=[...table.querySelectorAll('th')].map(th=>{
      const range=document.createRange();range.selectNodeContents(th);
      const lines=[...range.getClientRects()].filter(rect=>rect.width>0).map(rect=>Math.round(rect.top));
      return new Set(lines).size;
    });
    table.scrollLeft=table.scrollWidth;
    return {headers,scrolls:table.scrollLeft>0,fixed:first.getBoundingClientRect().left===firstLeft,
      lastVisible:last.getBoundingClientRect().right<=table.getBoundingClientRect().right};
  })()`);
  assert.ok(layout.headers.every(lines=>lines>0 && lines<=2) && layout.scrolls && layout.fixed && layout.lastVisible,JSON.stringify(layout));
  await page.click('madang-record .record-clear');
  await page.wait(empty);
  assert.ok(await page.js("!document.querySelector('madang-table thead, madang-table .figure-hint')"));
  await clean();
});

test('password and one-time token disappear from the screen and the close request',async t=>{
  const {page,clean,requests}=await openMadang(t,{admin:true,location:user,setup});
  const passwordButton='[data-a2ui-id=password] button', tokenButton='[data-a2ui-id=token] button';
  await page.wait(`document.querySelector('${passwordButton}')`);
  await page.click(passwordButton);
  const password='dialog[open] input[type=password][autocomplete=new-password]';
  await page.wait(`document.querySelector('${password}')`);
  await page.click(password);
  await page.type('Round12-synthetic');
  assert.equal(await page.js(`document.querySelector('${password}').value`),'Round12-synthetic');
  await page.key('Escape');
  await page.wait("!document.querySelector('madang-dialog')");
  assert.ok(!JSON.stringify(requests.at(-1).metadata).includes('Round12-synthetic'));
  await page.click(tokenButton);
  await page.wait("document.querySelector('dialog[open] textarea')?.value==='demo-once-only'");
  await page.click('dialog[open] footer button');
  await page.wait("!document.querySelector('madang-dialog')");
  assert.ok(!JSON.stringify(requests.at(-1).metadata).includes('demo-once-only'));
  await page.click(tokenButton);
  await page.wait("document.querySelector('dialog[open] textarea')?.value==='demo-once-only'");
  await page.js(`location.hash='#/${noAccess}'`);
  await page.wait("!document.querySelector('madang-dialog') && document.querySelector('main h1')?.textContent==='찾을 수 없습니다'");
  assert.ok(!JSON.stringify(requests.at(-1).metadata).includes('demo-once-only'));
  await clean();
});

test('list decimals share the same position with or without fractional digits',async t=>{
  const {page,clean}=await openMadang(t,{location:'list/product.product',setup});
  await page.wait("document.querySelector('td[data-field=cost]')");
  const dots=await page.js(`[...document.querySelectorAll('td[data-field=cost]')].map(td=>{
    const content=td.querySelector('.decimal-cell').firstChild;
    const i=content.textContent.indexOf('.');
    const at=i<0?content.textContent.trimEnd().length:i;
    const r=document.createRange();r.setStart(content,at);r.collapse(true);
    return r.getBoundingClientRect().left;
  })`);
  assert.ok(Math.abs(dots[0]-dots[1])<=1,JSON.stringify(dots));
  await clean();
});

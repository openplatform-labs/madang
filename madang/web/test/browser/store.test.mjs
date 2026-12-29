import assert from 'node:assert/strict';
import { test } from 'node:test';
import { at, create, event, listContext, remove } from '../fixtures/messages.mjs';
import { openMadang, checkResponsive } from './madang-browser.mjs';

const raw = {url:'https://raw.githubusercontent.com/example/modules/main/index.json',text:'{"name":"시험 스토어"}\n'};
const dependency = {url:'https://raw.githubusercontent.com/example/modules/main/dependency.json',text:'{"name":"시험 의존 모듈"}\n'};
const label = '제조';
const primary = '.page-actions button[data-primary]';
const submit = '.server-dialog footer button[data-primary]';
const retry = '.server-dialog .dialog-field button';
const downloadForm = (source,title='받는 파일') => create('dialog',[
  {id:'root',component:'Dialog',title,child:'download',actions:['send'],onClose:event('dialog.close')},
  {id:'download',component:'InputField',kind:'download',label:'받는 파일',source,value:at('/text'),required:true},
  {id:'send',component:'ActionButton',variant:'primary',label:'마당에 넘기기',action:event('dialog.submit',{text:at('/text')})},
],{text:''},{sendDataModel:true});
const listing = (model, data) => create('main',[
  {id:'root',component:'Column',children:['head','table']},
  {id:'head',component:'PageHeader',title:model === 'ir.module.offer' ? '스토어의 모듈' : '스토어'},
  {id:'table',component:'DataTable',columns:Object.keys(data[0]?.cells ?? {label:''}).map(field=>({
    field,label:field,type:field === 'state' ? 'badge' : 'text',
  })),rows:at('/rows'),emptyText:"아직 없습니다. '스토어'를 열어 '목록 읽기'를 누르십시오.",
  onOpen:event('list.open',{list:model}),onQuery:event('list.query',listContext(model))},
],{rows:data,query:{q:'',facets:[],group:'',sort:'',offset:0,open:[],view:'table'}});

const detail = (title, model, action, cta) => create('main',[
  {id:'root',component:'Column',children:['head','info']},
  {id:'head',component:'PageHeader',title,primary:'action'},
  {id:'action',component:'ActionButton',label:cta,variant:'primary',action:event('record.action',{here:`form/${model}/1?from=${model}`,action})},
  {id:'info',component:'Section',title:'권한과 필요한 모듈',children:['field','card']},
  {id:'field',component:'Field',label:'필요한 모듈',value:'재고, 회계'},
  {id:'card',component:'Card',child:'description'},
  {id:'description',component:'Text',text:'원재료를 소비하고 완제품을 관리합니다.'},
],{});

test('admin module cards, empty state, details, and user-initiated download', {timeout:65000}, async t => {
  let filled = true;
  let readSource = 'https://example.invalid/incorrect.json';
  let readStore = false;
  let releaseBlank;
  const blank = new Promise(resolve => { releaseBlank = resolve; });
  const files = {
    urls:[raw.url,dependency.url],
    reply: (url,requestNumber) => requestNumber === 3 ? blank : url === dependency.url ? dependency.text : raw.text,
  };
  const screen = await openMadang(t,{admin:true,location:'list/ir.module.offer',raw:files,setup(app) {
    const fallback = app.screen.bind(app);
    app.screen = location => {
      const path = location.split('?')[0];
      if (path === 'list/ir.module.offer') return listing('ir.module.offer',filled ? [{id:'1',cells:{
        label,state:{text:'넣을 수 있음',tone:'info'},version:'1.0.0',maker:'시험 제작자',summary:'원재료와 완제품을 관리합니다.',store_id:'시험 스토어',
      }}] : []);
      if (path === 'form/ir.module.offer/1') return detail(label,'ir.module.offer','fetch','받아서 살펴보기');
      if (path === 'list/ir.module.store') return listing('ir.module.store',[{id:'1',cells:{label:'시험 스토어'}}]);
      if (path === 'form/ir.module.store/1') return detail('시험 스토어','ir.module.store','read','목록 읽기');
      return fallback(location);
    };
    app.record_action = ({here}) => {
      readStore = here.startsWith('form/ir.module.store/');
      return [downloadForm(readStore ? readSource : raw.url)];
    };
    app.dialog_submit = ({text}) => {
      if (!readStore && text === raw.text) return [remove('dialog'),downloadForm(dependency.url,'필요한 모듈을 받습니다')];
      if (!readStore && text === dependency.text) return [remove('dialog'),app.notice('good','모듈과 필요한 파일을 받았습니다.')];
      if (readStore && text === raw.text) return [app.notice('good','스토어의 목록을 받았습니다.')];
      return [app.notice('bad','내용이 다릅니다.')];
    };
  }});
  const {page} = screen;
  await page.wait("document.querySelector('.module-card')");
  assert.equal(screen.downloads.length,0);
  await checkResponsive(page,'.page-head, .module-card','.module-card-head strong, .module-summary, .module-meta span');
  await page.js("document.querySelector('.module-card').focus()");
  await page.key('Enter');
  await page.wait("document.querySelector('.content-card')");
  assert.equal(screen.actions('list.open').at(-1).context.id,'1');
  assert.match(await page.js("document.querySelector('.doc-section').textContent"),/재고, 회계/);
  await page.js(`document.querySelector('${primary}').click()`);
  await page.wait("document.querySelector('.server-dialog[open] .field-error')?.textContent.includes('관리 창구에서 받기 동작')");
  assert.equal(screen.downloads.length,0);
  assert.equal(await page.js(`document.querySelector('${retry}').getAttribute('aria-disabled')`),'true');
  await page.click(submit);
  await page.key('Escape');
  await page.wait("!document.querySelector('madang-dialog')");
  assert.equal(screen.actions('dialog.submit').length,0);
  await page.click(primary);
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('모듈과 필요한 파일을 받았습니다.')");
  assert.deepEqual(screen.downloads.map(request => request.url),[raw.url,dependency.url]);
  assert.deepEqual(screen.actions('dialog.submit').map(action => action.context.text),[raw.text,dependency.text]);
  assert.ok(screen.downloads.every(request => !Object.keys(request.headers).some(key=>/^(cookie|referer)$/i.test(key))));

  filled = false;
  await page.js("location.hash='#/list/ir.module.offer'");
  await page.wait("document.querySelector('.empty-action')");
  await page.click('.empty-action');
  await page.wait("document.querySelector('.record-link')");
  assert.equal(await page.js("document.querySelectorAll('.module-card').length"),0);
  await page.click('.record-link');
  await page.wait("document.querySelector('.page-actions')?.textContent.includes('목록 읽기')");
  await page.click(primary);
  await page.wait("document.querySelector('.server-dialog[open] .field-error')?.textContent.includes('받을 수 없는 주소')");
  assert.deepEqual(screen.actions('record.action').at(-1).context,{here:'form/ir.module.store/1?from=ir.module.store',action:'read'});
  assert.equal(screen.downloads.length,2);
  assert.equal(await page.js(`document.querySelector('${submit}').getAttribute('aria-disabled')`),'true');
  await page.key('Escape');
  await page.wait("!document.querySelector('madang-dialog')");
  readSource = raw.url;
  await page.click(primary);
  await page.wait("document.querySelector('.server-dialog[open] .download-status')?.textContent.includes('받는 중')");
  assert.equal(await page.js(`document.querySelector('${submit}').getAttribute('aria-disabled')`),'true');
  await page.click(submit);
  releaseBlank('');
  await page.wait("document.querySelector('.server-dialog[open] .download-status')?.textContent.includes('받지 못했습니다')");
  assert.match(await page.js("document.querySelector('.server-dialog .field-error').textContent"),/내용이 없습니다/);
  assert.equal(screen.actions('dialog.submit').length,2);
  await page.wait(`document.querySelector('${retry}').getAttribute('aria-disabled') === 'false'`);
  await page.click(retry);
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('스토어의 목록을 받았습니다.')");
  assert.equal(await page.js("document.querySelector('.server-dialog[open] .download-status').textContent"),'받았습니다. 마당이 검사합니다.');
  assert.equal(screen.downloads.length,4);
  assert.equal(screen.actions('dialog.submit').at(-1).context.text,raw.text);
  await page.key('Escape');
  await page.wait("!document.querySelector('madang-dialog')");
  await screen.clean();
});

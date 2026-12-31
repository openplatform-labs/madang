import assert from 'node:assert/strict';
import { test } from 'node:test';
import { openEditor, quoteList, editHere, newHere, editor, save, note, cell, value, focus } from './edit-fixture.mjs';
import { at, create, event, put } from '../fixtures/messages.mjs';
import { checkResponsive } from './madang-browser.mjs';

const partner = 'madang-record input';
const waitForRows = page => page.wait(`document.querySelector('${editor} [data-row]')`);
const documentNotice = '.document-notice';
const options = '[role=listbox] [role=option]';

async function typeText(page,selector,text) {
  await page.click(selector);
  await page.js(`document.querySelector(${JSON.stringify(selector)}).select()`);
  await page.type(text);
}
async function choose(page,selector,text) {
  await typeText(page,selector,text);
  await page.wait(`document.querySelector(${JSON.stringify(options)})?.textContent.includes(${JSON.stringify(text)})`);
  await page.key('Enter');
}
const scenario = (name, options, run) => test(name,{timeout:65000},async t => {
  const screen = await openEditor(t,options);
  await run(screen);
  await screen.clean();
});

scenario('a form to fill in starts at its first field',{},async ({page}) => {
  await focus(page,partner);
});
scenario('a form starts at its first field, also when it is opened from the menu of a narrow screen',
  {edit:false},async ({page}) => {
    await page.wait("document.querySelector('.more-actions > button') || document.querySelector('[data-a2ui-id=edit] button')");
    await page.size(390,900);
    await page.wait("document.querySelector('.more-menu [data-a2ui-id=edit] button')");
    await page.click('.more-actions > button');
    await page.wait("!document.querySelector('.more-menu').hidden");
    await page.click('.more-menu [data-a2ui-id=edit] button');
    await focus(page,partner);
  });
scenario('form: Enter goes from box to box, over a date in one step',{},async ({page}) => {
  await focus(page,partner);
  for (const type of ['date','select-one','text','textarea','textarea']) {
    await page.key('Enter');
    await page.wait(`document.activeElement.type === '${type}'`);
  }
});
scenario('saving: errors are shown where they are, then Ctrl+S stores and shows the document',
  {location:quoteList},async ({page,actions,app}) => {
    await page.wait("document.querySelector('madang-table .record-link')");
    await page.click('.page-actions button[data-primary]');
    await focus(page,partner);
    const {here,list} = actions('form.new').at(-1).context;
    assert.equal(here,quoteList);
    assert.ok('words' in list && 'selection' in list);
    await page.click('[data-add=item]');
    await waitForRows(page);
    await page.wait(`document.querySelector('${save}')`);
    assert.ok(await page.js(`['${partner}','${editor} [data-row]','${save}'].every(sel=>document.querySelector(sel).getBoundingClientRect().bottom <= 900)`));
    await checkResponsive(page,'.page-head, .doc-section, .editable-lines, .doc-totals',
      '.doc-section-head, .line-mobile-label, .line-problem');
    for (const width of [1440,1024,768,390]) {
      await page.size(width,900);
      assert.ok(await page.js(`(() => {
        const body = document.querySelector('.edit-body');
        const bar = document.querySelector('.doc-actions');
        const lines = document.querySelector('.editable-lines');
        const rect = bar.getBoundingClientRect();
        const scrollsInWindow = getComputedStyle(body).overflowY === 'visible' && getComputedStyle(bar).position === 'fixed';
        return scrollsInWindow && Math.abs(rect.bottom - innerHeight) <= 1 &&
          body.scrollWidth <= body.clientWidth + 1 && (${width} > 390 || lines.scrollWidth <= lines.clientWidth + 1);
      })()`), `The editor and footer fit at ${width}px`);
    }
    await page.size(1440,900);
    await page.key('s',2);
    await page.wait(`document.querySelector('${documentNotice}')?.textContent.includes('저장하지 못했습니다')`);
    await focus(page,partner);
    await choose(page,partner,'한빛');
    const item = await page.js("document.querySelector('.editable-lines [data-row]').dataset.row");
    await choose(page,cell(item,'product_id'),'회의용 의자');
    await page.key('s',4);
    await page.wait("!document.querySelector('.editable-lines') && location.hash.includes('/58')");
    assert.equal(app.order('58').partner,'한빛상사');
    assert.deepEqual(actions('form.save').map(action=>action.context),[{here:newHere},{here:newHere}]);
  });
scenario('saving with keys keeps the place: a refusal finds the cursor where it was, the saved page has the focus',
  {},async ({page,state}) => {
    await typeText(page,note,'수정한 메모');
    await page.js(`document.querySelector('${note}').setSelectionRange(3,3)`);
    state.saveFailure = '다른 사람이 먼저 고쳤습니다.';
    await page.key('s',4);
    await page.wait(`document.querySelector('${documentNotice}')`);
    await focus(page,note);
    assert.equal(await page.js(`document.querySelector('${note}').selectionStart`),3);
    state.saveFailure = null;
    await page.key('s',4);
    await page.wait("!document.querySelector('.editable-lines') && document.activeElement.matches('main h1')");
  });
scenario('Ctrl+S saves while the Korean keyboard is on',{},async ({page,actions,app}) => {
  await typeText(page,note,'새 메모');
  await page.send('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'ㄴ',code:'KeyS',windowsVirtualKeyCode:229,modifiers:2});
  await page.wait("!document.querySelector('.editable-lines') && document.querySelector('.item-table')");
  assert.deepEqual(actions('form.save').map(action=>action.context),[{here:editHere}]);
  assert.equal(app.order('12').note,'새 메모');
});
scenario('saving over a newer version is refused and keeps the text',{},async ({page,app}) => {
  await typeText(page,note,'지키는 글');
  app.order('12').seq++;
  await page.click(save);
  await page.wait(`document.querySelector('${documentNotice}')?.textContent.includes('다른 사람이')`);
  assert.equal(await value(page,note),'지키는 글');
});
scenario('leaving a dirty form can be refused, and discard returns to reading',{},async ({page,actions}) => {
  await typeText(page,note,'남은 글');
  await page.click('.doc-crumbs a');
  await page.wait("document.querySelector('dialog[open] #leave-heading')");
  await page.key('Escape');
  await page.wait("!document.querySelector('dialog[open]')");
  assert.equal(await value(page,note),'남은 글');
  await page.click('[data-a2ui-id=discard] button');
  await page.wait("!document.querySelector('.editable-lines') && document.querySelector('.item-table')");
  assert.deepEqual(actions('form.discard').at(-1).context,{here:editHere});
});

test('a held save retries with the same request id and preserves draft text', {timeout:65000}, async t => {
  const screen = await openEditor(t,{setup(app) {
    let failed = false;
    app.replyForTest = action => {
      if (action?.name !== 'form.save' || failed) return;
      failed = true;
      return Promise.resolve(503);
    };
  }});
  const {page,requests,app} = screen;
  await typeText(page,note,'다시 보낼 메모');
  await page.click(save);
  await page.wait("document.querySelector('main .failure button')");
  assert.equal(await value(page,note),'다시 보낼 메모');
  for (const width of [1440,1024,768,390]) {
    await page.size(width,900);
    assert.ok(await page.js(`(() => {
      const save = document.querySelector('${save}');
      const rect = save.getBoundingClientRect();
      return rect.bottom <= innerHeight && rect.top >= 0 &&
        save.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
    })()`), `The save remains visible while offline at ${width}px`);
  }
  await page.size(1440,900);
  await page.click('main .failure button');
  await page.wait("!document.querySelector('.editable-lines')");
  const sends = requests.filter(x=>x.messages[0]?.action?.name === 'form.save');
  assert.equal(sends.length,2);
  assert.equal(sends[0].metadata.rid,sends[1].metadata.rid);
  assert.equal(app.order('12').note,'다시 보낼 메모');
  await screen.clean(/Failed to load resource.*503/);
});


scenario('an answer that the server refuses in a dialog has the focus, a table too', {edit:false,setup(app) {
  let refusal = 'day';
  app.record_action = () => [create('dialog',[
    {id:'root',component:'Dialog',title:'확인',child:'body',actions:['send'],onClose:event('dialog.close')},
    {id:'body',component:'Column',children:['word','day','rows']},
    {id:'word',component:'InputField',label:'남길 말',value:at('/answers/word')},
    {id:'day',component:'InputField',label:'새 날짜',kind:'date',value:at('/answers/day'),error:at('/errors/day')},
    {id:'rows',component:'LineItems',columns:[{field:'item',label:'품목'},{field:'qty',label:'수량',kind:'number',digits:0}],
      lines:at('/answers/rows'),titleField:'item',canAdd:false,canRemove:false,canReorder:false,error:at('/errors/rows')},
    {id:'send',component:'ActionButton',label:'보내기',variant:'primary',
      action:event('dialog.submit',{here:editHere,dialog:'1',action:'send'})},
  ],{errors:{},answers:{word:'',day:'',rows:[{id:'1',cells:{item:'의자',qty:'3'}}]}},{sendDataModel:true})];
  app.dialog_submit = () => {
    const result = put('dialog','/errors',{[refusal]:'다시 고르십시오.'});
    refusal = 'rows';
    return [result];
  };
}},async ({page}) => {
  await page.wait("document.querySelector('.page-actions button[data-primary]')");
  await page.click('.page-actions button[data-primary]');
  await page.wait("document.querySelector('.server-dialog[open] button[data-primary]')");
  const send = '.server-dialog[open] button[data-primary]';
  await page.click(send);
  await focus(page,'#dialog-day-input');
  await page.click(send);
  await focus(page,cell('1','item'));
});

test('a note is posted and the box is emptied only then',{timeout:65000},async t => {
  const screen = await openEditor(t,{edit:false,setup(app) {
    let refused = false;
    app.replyForTest = action => {
      if (action?.name !== 'log.post' || refused) return;
      refused = true;
      return Promise.resolve(400);
    };
  }});
  const {page} = screen;
  const text = '.timeline textarea';
  await page.wait("document.querySelector('.timeline textarea')");
  await typeText(page,text,'내일 다시 전화');
  await page.click('.timeline-post button');
  await page.wait("document.querySelector('.timeline-post [role=alert]')");
  assert.equal(await value(page,text),'내일 다시 전화');
  await page.click('.timeline-post button');
  await page.wait("document.querySelector('.timeline ol')?.textContent.includes('내일 다시 전화')");
  await page.wait("document.querySelector('.timeline textarea').value === ''");
  await screen.clean(/Failed to load resource.*400/);
});

test('one follows a document and stops, and keeps what is typed',{timeout:65000},async t => {
  const screen = await openEditor(t,{edit:false});
  const {page} = screen;
  await page.wait("document.querySelector('.followers button')");
  await typeText(page,'.timeline textarea','쓰던 메모');
  await page.click('.followers button');
  await page.wait("document.querySelector('.followers button[aria-pressed=true]')");
  assert.equal(await page.js("document.querySelector('.followers').textContent.includes('김서연, 박지훈')"),true);
  await page.click('.followers button');
  await page.wait("document.querySelector('.followers button[aria-pressed=false]')");
  assert.equal(await value(page,'.timeline textarea'),'쓰던 메모');
  await screen.clean();
});

test('a draft is asked for, is only text, and goes away',{timeout:65000},async t => {
  const evil = '세 줄입니다.\n<img src=x onerror="window.fooled=1"> [누르기](https://bad.example)\nhttps://bad.example';
  const screen = await openEditor(t,{edit:false,setup(app) {
    app.data.drafts = [{id:'5',ask:'줄여 줘',at:'방금',text:evil,basis:'바깥 대화 1건'}];
  }});
  const {page} = screen;
  await page.wait("document.querySelector('.drafts .draft-text')");
  assert.equal(await page.js("document.querySelector('.draft-text').textContent"),evil);
  assert.equal(await page.js("document.querySelectorAll('.drafts img, .drafts a').length"),0);
  assert.equal(await page.js("window.fooled ?? 0"),0);
  assert.equal(await page.js("document.querySelector('.drafts').textContent.includes('AI가 쓴 초안입니다') && document.querySelector('.drafts').textContent.includes('보고 쓴 것: 바깥 대화 1건')"),true);
  assert.equal(await page.js("document.querySelector('.draft-ask').textContent.includes('AI에 나가는 것: 비고')"),true);
  await typeText(page,'.timeline textarea','쓰던 메모');
  await typeText(page,'.draft-ask textarea','답장을 써 줘');
  await page.click('.draft-ask button');
  await page.wait("document.querySelectorAll('.drafts li').length === 2");
  await page.wait("document.querySelector('.draft-ask textarea').value === ''");
  await page.click('.drafts li[data-id="5"] [data-drop]');
  await page.wait("document.querySelectorAll('.drafts li').length === 1");
  assert.equal(await value(page,'.timeline textarea'),'쓰던 메모');
  await screen.clean();
});

test('something to do is finished beside the document',{timeout:65000},async t => {
  const screen = await openEditor(t,{edit:false,setup(app) {
    app.data.todos = [{id:'7',text:'납기 묻기',who:'김서연',due:{text:'오늘',tone:'warn'},mayFinish:true,mayDrop:true},
      {id:'8',text:'남의 일',who:'박지훈',due:{text:'내일',tone:'neutral'}}];
  }});
  const {page} = screen;
  await page.wait("document.querySelector('.todos li')");
  assert.equal(await page.js("document.querySelectorAll('.todos li[data-id=\"8\"] button').length"),0);
  await typeText(page,'.timeline textarea','쓰던 메모');
  await page.click('.todos li[data-id="7"] [data-action=done]');
  await page.wait("document.querySelector('.todos li[data-id=\"7\"][data-over]')");
  assert.equal(await page.js("document.querySelector('.todos li[data-id=\"7\"]').textContent.includes('김서연 끝냄')"),true);
  assert.equal(await value(page,'.timeline textarea'),'쓰던 메모');
  await screen.clean();
});

test('a letter that may have gone is decided by its buttons',{timeout:65000},async t => {
  const screen = await openEditor(t,{edit:false,setup(app) {
    const letter = (id,state,undecided) => ({id,kind:'sent',at:'오늘 10:20',author:'박지훈',other:'lee@example.com',subject:`견적 ${id}`,
      text:'확인 부탁드립니다.',state,undecided});
    app.data.log = [letter('m2',{text:'갔는지 모름',tone:'warn'},true),letter('m1',{text:'보냄',tone:'good'},false),...app.data.log];
  }});
  const {page} = screen;
  await page.wait("document.querySelector('.entry-settle')");
  assert.equal(await page.js("document.querySelectorAll('.entry-settle').length"),1);
  assert.equal(await page.js("document.querySelector('.entry-settle').getAttribute('aria-label').includes('견적 m2')"),true);
  await page.click('.entry-settle button:last-child');
  await page.wait("!document.querySelector('.entry-settle')");
  assert.equal(await page.js("document.querySelector('.timeline li .entry-way cds-ng-shape-indicator').getAttribute('data-tone') === 'neutral'"),true);
  await screen.clean();
});

test('an answer that may be forged is kept or thrown away by its buttons',{timeout:65000},async t => {
  const screen = await openEditor(t,{edit:false,setup(app) {
    const answer = id => ({id,kind:'received',at:'오늘 10:20',author:'메일',other:'lee@example.com',subject:`답장 ${id}`,
      text:'계좌가 바뀌었습니다.',state:{text:'확인할 답장',tone:'warn'},reason:'확인하지 못했습니다.',held:true});
    app.data.log = [answer('m2'),answer('m1'),...app.data.log];
  }});
  const {page} = screen;
  await page.wait("document.querySelectorAll('.timeline li[data-held] .entry-settle').length === 2");
  assert.equal(await page.js("document.querySelector('.entry-settle').getAttribute('aria-label')"),'온 답장 정하기: 답장 m2');
  await page.click('.entry-settle button:first-child');
  await page.wait("document.querySelectorAll('.timeline li[data-held]').length === 1");
  await page.click('.entry-settle button:last-child');
  await page.wait("!document.querySelector('.entry-settle')");
  assert.equal(await page.js("document.querySelector('.timeline').textContent.includes('답장 m2')"),true);
  assert.equal(await page.js("document.querySelector('.timeline').textContent.includes('답장 m1')"),false);
  await screen.clean();
});

scenario('a dangerous action asks first',{edit:false},async ({page,actions}) => {
  await page.wait("document.querySelector('.more-actions > button')");
  const trigger = '.more-actions > button';
  const danger = '.more-menu button[data-kind=danger]';
  await page.click(trigger);
  await page.wait("!document.querySelector('.more-menu').hidden");
  await page.click(danger);
  await page.wait("document.querySelector('dialog.confirmation[open]')");
  assert.deepEqual(await page.js("[...document.querySelectorAll('dialog[open] .dialog-actions button')].map(button=>button.textContent.trim())"),
    ['돌아가기','취소하기']);
  await page.key('Escape');
  await page.wait("!document.querySelector('dialog[open]')");
  assert.equal(actions('record.action').length,0);
});

scenario('a name in a table to read leads to its record, and among inputs it is an input',{edit:false},async ({page,actions}) => {
  const link = '[data-row="1202"] a[href^="#/form/product.product/"]';
  await page.wait(`document.querySelector(${JSON.stringify(link)})`);
  assert.match(await page.js(`document.querySelector(${JSON.stringify(link)}).textContent`),/중량 선반/);
  await page.click(link);
  await page.wait("document.querySelector('main h1')?.textContent.includes('중량 선반')");
  assert.equal(actions('nav.open').at(-1).context.location,'form/product.product/41');
  await page.js("location.hash='#/form/sale.order/12?from=sale.quote'");
  await page.wait("document.querySelector('[data-a2ui-id=edit] button')");
  await page.click('[data-a2ui-id=edit] button');
  await page.wait(`document.querySelector(${JSON.stringify(cell('1202','product_id'))})?.matches('input[role=combobox]')`);
});

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { at, create, event } from '../fixtures/messages.mjs';
import { openMadang, checkResponsive } from './madang-browser.mjs';

test('order document, memo, print, dialog and edit entry', {timeout:65000}, async t => {
  const screen = await openMadang(t,{location:'list/sale.order',setup(app) {
    app.backorder = () => create('dialog',[
      {id:'root',component:'Dialog',title:'남은 수량 출고',child:'fields',actions:['send'],onClose:event('dialog.close')},
      {id:'fields',component:'Section',columns:2,children:['date','text','memo','amount','choice','enabled','file','partner']},
      {id:'date',component:'InputField',kind:'date',label:'출고일',value:at('/input/date')},
      {id:'text',component:'InputField',label:'참조 번호',value:at('/input/reference')},
      {id:'memo',component:'InputField',kind:'multiline',label:'메모',value:at('/input/memo')},
      {id:'amount',component:'InputField',kind:'money',label:'금액',digits:2,value:at('/input/amount')},
      {id:'choice',component:'InputField',kind:'select',label:'방법',options:[{value:'pickup',label:'직접 수령'},{value:'ship',label:'배송'}],value:at('/input/method')},
      {id:'enabled',component:'InputField',kind:'check',label:'알림 받기',value:at('/input/alert')},
      {id:'file',component:'InputField',kind:'file',label:'첨부 파일',value:at('/input/file')},
      {id:'partner',component:'RecordPicker',label:'거래처',source:'sale.order/partner_id',value:at('/input/partner')},
      {id:'send',component:'ActionButton',label:'나중에 출고',variant:'primary',
        action:event('dialog.submit',{dialog:'backorder',choice:'keep',amount:at('/input/amount'),partner:at('/input/partner'),file:at('/input/file')})},
    ],{input:{date:'2026-12-29',reference:'',memo:'',amount:'',method:'ship',alert:false,file:'',partner:{id:'',label:''}}},{sendDataModel:true});
  }});
  const {page,app} = screen;
  await page.wait("document.querySelector('madang-table .record-link')");
  const ids = await page.js("[...document.querySelectorAll('madang-table tr[data-id]')].map(row=>row.dataset.id)");
  const order = app.data.orders.find(row => row.state === 'order' && ids.includes(row.id));
  const row = `madang-table tr[data-id="${order.id}"] .record-link`;
  await page.click(row);
  await page.wait("document.querySelector('.item-table tbody tr')");
  assert.equal(screen.actions('list.open').at(-1).context.id,order.id);
  assert.ok(await page.js(`['.doc-amount','.flow-panel','.page-actions','.item-table tbody tr'].every(sel =>
    document.querySelector(sel).getBoundingClientRect().bottom <= 900)`));
  assert.equal(await page.js("document.querySelectorAll('.flow-panel .step-head').length"),5);
  await checkResponsive(page,'.document-head, .flow-panel, .doc-section, .timeline, .doc-totals','.doc-facts dd, .flow-document, .read-field dd, .entry-head');
  const fonts = await page.js(`(() => {
    const memo = document.querySelector('.timeline textarea');
    return [getComputedStyle(memo).fontFamily, getComputedStyle(memo,'::placeholder').fontFamily,
      getComputedStyle(memo.parentElement).fontFamily];
  })()`);
  assert.equal(fonts[0],fonts[2]);
  assert.equal(fonts[1],fonts[2]);
  assert.ok(!/monospace/i.test(fonts[0]));
  await page.wait("document.querySelector('.timeline-post button').getAttribute('aria-disabled') === 'true'");
  await page.js(`(() => {
    const memo = document.querySelector('.timeline textarea');
    memo.value = '출고 전 수량 확인';
    memo.dispatchEvent(new Event('input',{bubbles:true}));
    // Same turn as input, before the button's aria-disabled attribute has repainted.
    document.querySelector('.timeline-post button').click();
  })()`);
  await page.wait("document.querySelector('.timeline ol')?.textContent.includes('출고 전 수량 확인')");
  assert.deepEqual(screen.actions('log.post').map(action => action.context.text),['출고 전 수량 확인']);
  await page.wait("document.querySelector('.timeline textarea').value === ''");
  await page.send('Emulation.setEmulatedMedia',{media:'print'});
  assert.ok(await page.js(`['.top','.page-actions','.split-side'].every(sel => !document.querySelector(sel).getClientRects().length)`));
  assert.ok(await page.js("document.querySelector('.item-table tbody tr').getClientRects().length > 0"));
  assert.equal(await page.js("getComputedStyle(document.querySelector('.item-table td')).backgroundColor"),'rgba(0, 0, 0, 0)');
  await page.send('Emulation.setEmulatedMedia',{media:'screen'});
  await page.click(".page-actions button.madang-button[data-primary]");
  await page.wait("document.querySelector('.server-dialog[open] input[type=date]')");
  await page.wait("document.activeElement?.type === 'date'");
  await page.key('Escape');
  await page.wait("!document.querySelector('madang-dialog')");
  assert.ok(screen.actions('dialog.close').length);
  await page.click('.page-actions button.madang-button[data-primary]');
  await page.wait("document.querySelector('.server-dialog[open] input[type=file]')");
  await page.click('#dialog-amount-input');
  await page.type('₩1,200.50');
  await page.js(`(() => {
    const file = document.getElementById('dialog-file-input');
    const data = new DataTransfer();
    data.items.add(new File(['확인 문서'], 'note.txt', {type:'text/plain'}));
    file.files = data.files;
    file.dispatchEvent(new Event('change',{bubbles:true}));
  })()`);
  await page.click('#dialog-partner-input');
  await page.type('누리');
  await page.wait("document.querySelector('.server-dialog[open] .record-hits [role=option]')");
  await page.key('Enter');
  await page.wait("!document.querySelector('.server-dialog .record-hits [role=option]')"); // the list lies over the button until the next frame
  await page.click('.server-dialog footer button.madang-button[data-primary]');
  await page.wait("!document.querySelector('.server-dialog[open]') && document.querySelector('.shell-notice')?.textContent.includes('처리했습니다')");
  const dialog = screen.actions('dialog.submit').at(-1).context;
  assert.equal(dialog.amount,'1200.5');
  assert.equal(dialog.file,'확인 문서');
  assert.match(dialog.partner.label,/누리/);
  const trigger = '.more-actions > button';
  assert.equal(await page.js("document.querySelectorAll('.page-actions [data-primary]').length"),1);
  assert.ok(await page.js("[...document.querySelectorAll('.page-actions [data-header-action=secondary] button')].some(button => button.textContent.trim() === '복제')"));
  await page.js(`document.querySelector('${trigger}').focus()`);
  await page.key('ArrowDown');
  await page.wait("document.activeElement?.matches('.more-menu .blocked-action')");
  assert.match(await page.js("document.querySelector('.more-menu .action-reason').textContent"),/출고한 수량/);
  assert.ok(await page.js(`(() => {
    const menu = document.querySelector('.more-menu');
    const danger = menu.querySelector('[data-kind=danger]');
    return !!danger.closest('[role=presentation]').previousElementSibling?.matches('[role=separator]') &&
      Math.abs(danger.getBoundingClientRect().width - menu.clientWidth) <= 1;
  })()`));
  await page.key('ArrowDown');
  await page.wait("document.activeElement?.matches('.more-menu [data-kind=danger]')");
  await page.key('Enter');
  await page.wait("document.querySelector('body > dialog.confirmation[open]') && document.querySelector('.more-menu').hidden");
  await page.key('Escape');
  await page.wait(`!document.querySelector('dialog[open]') && document.activeElement?.matches('${trigger}')`);
  await page.key('ArrowUp');
  await page.wait("document.activeElement?.matches('.more-menu [data-kind=danger]')");
  await page.key('Escape');
  await page.wait(`document.querySelector('.more-menu').hidden && document.activeElement?.matches('${trigger}')`);
  await page.size(390,900);
  await page.wait("!document.querySelector('.page-actions [data-header-action=secondary]')");
  await page.click(trigger);
  await page.wait("!document.querySelector('.more-menu').hidden");
  assert.ok(await page.js(`(() => {
    const menu = document.querySelector('.more-menu');
    const rect = menu.getBoundingClientRect();
    return rect.left >= 0 && rect.right <= innerWidth && menu.textContent.includes('복제');
  })()`));
  await page.key('Escape');
  await page.size(1440,900);
  const edit = '.page-actions [data-header-action=secondary] button';
  await page.wait(`document.querySelector('${edit}')`);
  await page.click(edit);
  await page.wait("document.querySelector('.editable-lines')");
  await screen.clean();
});

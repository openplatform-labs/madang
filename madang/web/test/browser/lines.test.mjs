import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkResponsive } from './madang-browser.mjs';
import { put } from '../fixtures/messages.mjs';
import { openEditor, newHere, editHere, cell, value, focus } from './edit-fixture.mjs';

const qty = cell('1202','qty');
const price = cell('1202','price');
const picker = 'madang-record input';
const hits = '[role=listbox] [role=option]';
const rows = page => page.js("[...document.querySelectorAll('.editable-lines [data-row]')].map(row=>row.dataset.row)");
const context = (field, row='1202',op='set') => ({here:editHere,lines:'line_ids',row,field,op});
const scenario = (name, options, run) => test(name,{timeout:65000},async t => {
  const screen = await openEditor(t,options);
  await run(screen);
  await screen.clean();
});

function pauseQuantityReply() {
  const posted = Promise.withResolvers();
  const release = Promise.withResolvers();
  return {
    posted, release,
    setup(app) {
      app.replyForTest = (action, body) => {
        if (action?.name !== 'form.change' || action.context.field !== 'qty') return;
        const reply = app.handle(body);
        posted.resolve(body.metadata.a2uiRendererDataModel.surfaces.main.draft.line_ids[1].cells);
        return release.promise.then(() => reply);
      };
    },
  };
}

const recalculation = pauseQuantityReply();
scenario('lines: a new quantity is recalculated by the server while typing goes on in the next cell',
  {setup:recalculation.setup},async ({page,actions}) => {
    await page.click(qty); await page.type('20'); await page.key('Tab'); await focus(page,price);
    const sent = await recalculation.posted.promise;
    assert.equal(sent.qty,'20');
    assert.equal(sent.price,'250000');
    await page.type('1000');
    await page.js(`document.querySelector('${price}').setSelectionRange(2,2)`);
    recalculation.release.resolve();
    await page.wait("document.querySelector('[data-row=\"1202\"] [data-field=subtotal]').textContent.includes('5,000,000')");
    assert.equal(await value(page,price),'1000');
    assert.equal(await page.js(`document.querySelector('${price}').selectionStart`),2);
    await focus(page,price);
    await page.key('Tab');
    await page.wait("document.querySelector('[data-row=\"1202\"] [data-field=subtotal]').textContent.includes('20,000')");
    assert.deepEqual(actions('form.change').map(action=>action.context),[context('qty'),context('price')]);
  });

scenario('lines: the server may send single cells and a form error instead of all lines',
  {setup(_app,state) {
    state.changeReply = () => [put('main','/draft/line_ids/1/cells/subtotal','777'),put('main','/errors/line_ids','한도를 넘었습니다.')];
  }},async ({page}) => {
    await page.click(qty); await page.type('5'); await page.key('Tab'); await focus(page,price); await page.type('90');
    await page.wait("document.querySelector('.editable-lines [role=alert]')?.textContent.includes('한도')");
    assert.ok(await page.js("document.querySelector('[data-field=subtotal]').textContent.includes('777')"));
    assert.equal(await value(page,price),'90');
  });

scenario('lines: add with Enter, pick a product, reorder and remove with the keyboard',{},async ({page,actions}) => {
  await page.click(cell('1203','qty')); await page.key('Enter'); await focus(page,cell('1204','name'));
  await page.key('Enter');
  await page.wait("document.querySelectorAll('.editable-lines [data-row]').length === 5");
  const id = (await rows(page)).at(-1);
  const product = cell(id,'product_id');
  await focus(page,product);
  await page.type('접이식');
  await page.wait(`document.querySelector('${hits}')?.textContent.includes('접이식')`);
  await page.key('Enter');
  await page.wait(`document.querySelector('${cell(id,"price")}').value === '224,000'`);
  await page.key('ArrowUp',1);
  await page.wait(`document.querySelector('.editable-lines [data-row]:nth-last-child(2)').dataset.row === '${id}'`);
  await page.js(`document.querySelector('[data-row="${id}"] [data-remove]').focus()`);
  await page.key('Enter');
  await page.wait("document.querySelectorAll('.editable-lines [data-row]').length === 4");
  // The row goes before the server is asked.
  for (let tries = 0; tries < 50 && actions('form.change').length < 4; tries++) await page.sleep(20);
  assert.deepEqual(actions('form.change').map(action=>action.context.op),['add','set','move','remove']);
});

scenario('lines: drag by the handle, section and note rows',{},async ({page}) => {
  await page.click('[data-add=section]');
  await page.wait("document.activeElement.getAttribute('placeholder') === '구역 이름'");
  await page.type('2층'); await page.key('Tab');
  await page.click('[data-add=note]');
  await page.wait("document.activeElement.getAttribute('placeholder') === '메모'");
  await page.type('전화 확인'); await page.key('Tab');
  const from = await page.center('[data-row="1204"] .line-handle');
  const to = await page.js(`(() => { const b = document.querySelector('[data-row="1202"]').getBoundingClientRect(); return [b.x+20,b.y+4]; })()`);
  await page.mouse('mousePressed',from); await page.mouse('mouseMoved',to); await page.mouse('mouseReleased',to);
  await page.wait("document.querySelectorAll('.editable-lines [data-row]')[1].dataset.row === '1204'");
  assert.deepEqual((await rows(page)).slice(0,3),['1201','1204','1202']);
});

scenario('lines: a finger drags a line by its handle on a phone',{},async ({page}) => {
  await page.size(390,900);
  await page.send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:1});
  await page.js("document.querySelector('[data-row=\"1204\"]').scrollIntoView({block:'end'})");
  const from = await page.center('[data-row="1204"] .line-handle');
  const to = [from[0],from[1]-180];
  const touch = (type, points) => page.send('Input.dispatchTouchEvent',{type,touchPoints:points.map(([x,y])=>({x,y}))});
  await touch('touchStart',[from]); await touch('touchMove',[to]); await touch('touchEnd',[]);
  await page.wait("document.querySelector('.editable-lines [data-row]:last-child').dataset.row !== '1204'");
});

scenario('numbers: grouped when resting, raw while editing, nonsense is kept and explained',{},async ({page}) => {
  assert.equal(await value(page,price),'250,000');
  await page.click(price);
  assert.equal(await value(page,price),'250000');
  await page.type('12a'); await page.key('Tab');
  await page.wait(`document.querySelector('${price}').getAttribute('aria-invalid') === 'true'`);
  assert.equal(await value(page,price),'12a');
  assert.equal(await page.js(`document.querySelector('${price}').inputMode`),'decimal');
});

scenario('record picker: says that there is more than it shows, and takes a whole name at once',
  {location:newHere,setup(app){app.data.manyPartners = true;}},async ({page}) => {
    await focus(page,picker); await page.type('지점');
    await page.wait("document.querySelector('.record-field .field-help')?.textContent.includes('결과가 더')");
    assert.equal(await page.js(`document.querySelectorAll('${hits}').length`),12);
    await page.js(`document.querySelector('${picker}').select()`);
    await page.type('지점 1'); await page.key('Enter');
    await page.wait(`document.querySelector('${picker}').value === '지점 1' && !document.querySelector('${hits}')`);
  });

scenario('record picker: arrows, Tab takes the hit, Escape restores, clearing empties',
  {location:newHere},async ({page}) => {
    await focus(page,picker); await page.click(picker);
    await page.wait(`document.querySelectorAll('${hits}').length > 2`);
    await page.key('ArrowDown');
    assert.ok(await page.js("document.activeElement.getAttribute('aria-activedescendant')"));
    await page.type('누리'); await page.wait(`document.querySelectorAll('${hits}').length === 2`);
    await page.key('Tab'); await page.wait(`document.querySelector('${picker}').value === '누리테크'`);
    await page.click(picker); await page.type('아무개'); await page.key('Escape'); await page.key('Tab');
    assert.equal(await value(page,picker),'누리테크');
    await page.click(picker); await page.key('Backspace'); await page.key('Tab');
    assert.equal(await value(page,picker),'');
  });

scenario('record picker: many records become chips that Backspace removes',{},async ({page,actions}) => {
  const taxes = cell('1202','tax_ids');
  await page.click(taxes);
  const before = await page.js("document.querySelector('[data-row=\"1202\"] [data-field=tax_ids] .chosen-records').textContent");
  await page.key('Backspace');
  await page.wait("!document.querySelector('[data-row=\"1202\"] [data-field=tax_ids] .chosen-records')");
  assert.match(before,/부가세/);
  assert.deepEqual(actions('form.change').at(-1).context,context('tax_ids'));
});

scenario('a scan leads to its line; a split row alone can be removed',
  {setup(_app,state){state.lineCodes = true;}},async ({page,actions}) => {
    await page.click(qty);
    await page.type('PCK-8802'); await page.key('Enter');
    await focus(page,cell('1203','price'));
    assert.equal(await value(page,qty),'12');
    await page.click('[data-row="1202"] [data-split]');
    await page.wait("document.querySelectorAll('.editable-lines [data-row]').length === 5");
    assert.ok(await page.js("document.querySelector('[data-row^=new_] [data-remove]')"));
    assert.equal(actions('form.change').at(-1).context.op,'split');
  });

const compositionReply = pauseQuantityReply();
scenario('a Korean composition survives recalculation of the previous cell',
  {setup:compositionReply.setup},async ({page}) => {
    await page.click(qty);
    await page.type('20');
    const description = cell('1203','name');
    await page.click(description);
    assert.equal((await compositionReply.posted.promise).qty,'20');
    await page.js(`window.composingCell = document.querySelector(${JSON.stringify(description)}); composingCell.select()`);
    await page.send('Input.imeSetComposition',{text:'한',selectionStart:1,selectionEnd:1});
    compositionReply.release.resolve();
    await page.wait(`document.querySelector('[data-row="1202"] [data-field=subtotal]').textContent.includes('5,000,000')`);
    assert.ok(await page.js("document.activeElement === composingCell && composingCell.value === '한'"));
    await page.type('한글');
    await page.wait("composingCell.value === '한글'");
  });


scenario('editable rows have room for their contents, and card actions follow the last cell',{},async ({page}) => {
  const labels = '.dialog-field > label, .line-mobile-label, .record-value, .chosen-records li > span, .line-adds button';
  const controls = '.editing input:not([type=hidden]), .editing textarea, .editing select, .record-clear';
  await checkResponsive(page,'.page-head, .doc-section, .editable-lines, .doc-totals',labels,controls);
  await page.js("document.activeElement.blur()");
  assert.ok(await page.js(`(() => {
    const table = document.querySelector('.editable-lines table');
    const row = table.querySelector('[data-row="1202"]');
    const box = element => element.getBoundingClientRect();
    const label = row.querySelector('.line-product .record-value');
    const clear = row.querySelector('.line-product .record-clear');
    const product = box(table.querySelector('th:nth-child(2)')).width;
    const price = box(row.querySelector('[data-field=price]')).width;
    const resize = getComputedStyle(row.querySelector('textarea')).resize;
    const chip = box(row.querySelector('.chosen-records li'));
    const middle = r => r.y + r.height / 2;
    return product > price * 2 && label.textContent.includes('중량 선반 1800') &&
      box(label).height <= 36 && box(row).height <= 44 && resize === 'none' &&
      Math.abs(middle(chip) - middle(box(row))) <= 4 && getComputedStyle(clear).opacity === '0';
  })()`));
  const desc = `document.querySelector('[data-row="1202"] [data-cell=name]')`;
  const original = await page.js(`${desc}.value`);
  const singleHeight = await page.js(`${desc}.getBoundingClientRect().height`);
  const typeDescription = text => page.js(`(() => {
    const input = ${desc};
    input.focus();
    input.value = ${JSON.stringify(text)};
    input.dispatchEvent(new Event('input',{bubbles:true}));
  })()`);
  await typeDescription('길게 적은 품목 설명 '.repeat(32));
  await page.wait(`${desc}.getBoundingClientRect().height > ${singleHeight} + 12`);
  await typeDescription(original);
  await page.js(`${desc}.blur()`);
  await page.wait(`${desc}.getBoundingClientRect().height <= ${singleHeight} + 1`);
  await page.js(`document.querySelector('[data-row="1202"] [data-cell=product_id]').focus()`);
  assert.equal(await page.js(`getComputedStyle(document.querySelector('[data-row="1202"] .line-product .record-clear')).opacity`),'1');
  await page.size(390,900);
  assert.ok(await page.js(`(() => {
    const table = document.querySelector('.editable-lines');
    const row = table.querySelector('[data-row="1202"]');
    const box = element => element.getBoundingClientRect();
    return ['product_id','qty','price','subtotal'].every(field => {
      const rect = box(row.querySelector('[data-field="' + field + '"]'));
      return rect.height > 20 && rect.top >= box(row).top && rect.bottom <= box(row).bottom + 1;
    }) && box(table.querySelector('.line-adds')).top >= box(table.querySelector('[data-row]:last-child')).bottom;
  })()`));
  const last = '.editable-lines [data-row]:last-child textarea';
  await page.js(`document.querySelector('${last}').focus()`);
  await page.wait(`document.querySelector('${last}').getBoundingClientRect().bottom <= document.querySelector('.doc-actions').getBoundingClientRect().top &&
    document.querySelector('${last}').getBoundingClientRect().top >= document.querySelector('.top').getBoundingClientRect().bottom &&
    window.scrollY > 0`);
  const product = cell('1202','product_id');
  const originalWidth = await page.js(`document.querySelector(${JSON.stringify(product)}).getBoundingClientRect().width`);
  await page.js(`document.querySelector(${JSON.stringify(product)}).focus()`);
  await page.click('[data-row="1202"] .line-product .record-clear');
  await page.wait(`document.querySelector(${JSON.stringify(product)}).value === ''`);
  assert.equal(await page.js(`document.querySelector(${JSON.stringify(product)}).getBoundingClientRect().width`),originalWidth);
});

scenario('lines: what is typed right after Enter on the last line belongs to the new line',{},async ({page}) => {
  const before = await rows(page);
  const note = cell(before.at(-1),'name');
  const kept = await page.js(`document.querySelector('${note}').value`);
  await page.click(note);
  await page.key('Enter');
  await page.type('작업');
  const after = await rows(page);
  assert.equal(after.length,before.length+1);
  assert.equal(await page.js(`document.querySelector('${note}').value`),kept);
  assert.equal(await page.js(`document.querySelector('[data-row="${after.at(-1)}"] input').value`),'작업');
});

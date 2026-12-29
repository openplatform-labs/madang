import assert from 'node:assert/strict';
import { at, create, event, put } from '../fixtures/messages.mjs';
import { orders, order, orderForm, draftOf, NEW_DRAFT } from '../mock/screens.mjs';
import { compute, PRODUCTS } from '../mock/data.mjs';
import { lineCell, openMadang } from './madang-browser.mjs';

export const quoteList = 'list/sale.quote';
export const editHere = 'form/sale.order/12?from=sale.quote';
export const newHere = 'form/sale.order/new?from=sale.quote';
export const editor = '.editable-lines';
export const note = 'madang-input textarea';
export const save = '.edit-buttons button[data-primary]';
export {lineCell as cell};
export const value = (page, selector) => page.js(`document.querySelector(${JSON.stringify(selector)}).value`);
export const focus = (page, selector) => page.wait(`document.activeElement.matches(${JSON.stringify(selector)})`);
const recordId = here => here.split('?')[0].split('/').at(-1);

export async function openEditor(t, {location=editHere, edit=location === editHere, setup}={}) {
  const state = {saveFailure:null,lineCodes:false};
  const screen = await openMadang(t,{location,setup(app) {
    const show = app.screen.bind(app);
    const openedVersions = new Map();
    const draft = here => {
      const id = recordId(here);
      const saved = id === 'new' ? undefined : app.order(id);
      openedVersions.set(here,saved?.seq ?? 0);
      const message = orderForm(saved,saved ? draftOf(saved) : NEW_DRAFT);
      const surface = message.createSurface;
      surface.dataModel.notice = '';
      surface.dataModel.form = {state:'fixture-token',seal:'00'};
      for (const component of surface.components) {
        if (component.id === 'notice') component.text = at('/notice');
        if (component.id === 'bar') {
          delete component.visible;
          component.text = '저장해야 반영됩니다.';
        }
        if (component.id === 'discard' && id === 'new') component.label = '취소';
        if (component.component === 'LineItems') {
          component.onChange = event('form.change',{here,lines:'line_ids'});
          if (state.lineCodes) {
            component.canAdd = false;
            component.canRemove = false;
            component.canSplit = true;
            surface.dataModel.draft.line_ids[1].codes = ['PCK-8801'];
            surface.dataModel.draft.line_ids[2].codes = ['PCK-8802'];
          }
        } else if (component.onChange) {
          component.onChange = event('form.change',{here,field:component.onChange.event.context.field});
        } else if (['save','discard'].includes(component.id)) component.action = event(`form.${component.id}`,{here});
      }
      return message;
    };
    app.screen = here => {
      if (here === 'form/product.product/41') return create('main',[
        {id:'root',component:'Column',children:['head','product']},
        {id:'head',component:'PageHeader',title:'중량 선반',kind:'상품'},
        {id:'product',component:'Section',title:'상품',children:['name']},
        {id:'name',component:'Field',label:'이름',value:'중량 선반'},
      ],{});
      if (here.split('?')[0] === quoteList) {
        const message = orders(app.data);
        const {query,selection} = message.createSurface.dataModel;
        const {q,facets,group,sort,offset,open} = query;
        message.createSurface.dataModel.list = {words:q,facets,group,sort,offset,open,selection};
        for (const component of message.createSurface.components) {
          if (component.id === 'head') component.title = '견적';
          if (['new','new2'].includes(component.id)) component.action = event('form.new',{here:quoteList,list:at('/list')});
          if (component.id === 'table') component.onOpen = event('list.open',{here:quoteList,list:at('/list')});
        }
        return message;
      }
      if (here === newHere) return draft(here);
      if (here.startsWith('form/sale.order/') && here.endsWith('?from=sale.quote')) {
        const message = order(app.data,app.order(recordId(here)));
        for (const component of message.createSurface.components) {
          if (component.id === 'edit') component.action = event('form.edit',{here});
          if (component.action?.event.name === 'record.action') {
            component.action = event('record.action',{here,action:component.action.event.context.action});
          }
          if (component.id === 'log') component.onPost = event('log.post',{here});
        }
        return message;
      }
      return show(here);
    };
    app.list_open = ({here,id}) => app.go(`form/sale.order/${id}?from=${here.split('/')[1]}`);
    app.form_new = ({here}) => {
      assert.equal(here,quoteList);
      return app.go(newHere);
    };
    app.form_edit = ({here}) => {
      assert.match(here,/^form\/sale\.order\/\d+\?from=sale\.quote$/);
      return app.main(draft(here));
    };
    app.form_discard = ({here}) => app.go(here === newHere ? quoteList : here);
    app.form_change = context => {
      const {here, lines, field, row, op} = context;
      assert.match(here,/^form\/sale\.order\/(?:new|\d+)\?from=sale\.quote$/);
      if (lines) assert.equal(lines,'line_ids');
      if (state.changeReply) return state.changeReply(context);
      const current = structuredClone(app.model.main.draft);
      if (lines && op === 'set' && field === 'product_id') {
        const item = current.line_ids.find(item => item.id === row);
        const product = PRODUCTS.find(product => product.id === item?.cells.product_id?.id);
        if (item && product) item.cells.price = String(product.price);
      }
      const result = compute(current);
      const rows = result.lines.map(line => {
        const {of,readonly,codes,fixed,single} = current.line_ids.find(row => row.id === line.id) ?? {};
        return {...line,of,readonly,codes,fixed,single};
      });
      const next = [put('main','/draft/line_ids',JSON.parse(JSON.stringify(rows))),
        put('main','/totals',result.totals), put('main','/ui/dirty',true),put('main','/errors',{})];
      return next;
    };
    const actionRecord = app.record_action.bind(app);
    const postLog = app.log_post.bind(app);
    app.record_action = context => context.here
      ? actionRecord({model:'sale.order', id:recordId(context.here), action:context.action})
      : actionRecord(context);
    app.log_post = context => context.here ? postLog({...context,id:recordId(context.here)}) : postLog(context);
    app.form_save = ({here}) => {
      assert.ok(here && openedVersions.has(here));
      const id = recordId(here);
      const saved = id === 'new' ? undefined : app.order(id);
      if (state.saveFailure || (saved && saved.seq !== openedVersions.get(here))) {
        return [put('main','/notice',state.saveFailure || '다른 사람이 먼저 고쳤습니다.')];
      }
      const current = app.model.main.draft;
      const result = compute(current);
      if (!result.valid) return [put('main','/errors',result.errors),
        put('main','/draft/line_ids',JSON.parse(JSON.stringify(result.lines))),
        put('main','/notice','저장하지 못했습니다. 표시한 곳을 고쳐 주십시오.')];
      const target = saved ?? {id:'58',name:'S00058',state:'quote',owner:'김서연',seq:0};
      Object.assign(target,{partner:current.partner_id.label,date:current.date_order,discount:current.discount,note:current.note,lines:result.lines,seq:target.seq+1});
      if (!saved) app.data.orders.push(target);
      return app.go(`form/sale.order/${target.id}?from=sale.quote`);
    };
    setup?.(app,state);
  }});
  if (edit) {
    await screen.page.wait("document.querySelector('[data-a2ui-id=edit] button')");
    await screen.page.click('[data-a2ui-id=edit] button');
    await screen.page.wait("document.querySelector('.editable-lines')");
    await focus(screen.page,'madang-record input');
  }
  return Object.assign(screen,{state});
}

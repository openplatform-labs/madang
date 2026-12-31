// One signed-in user of the mock server: turns client messages into A2UI messages.
import {EXAMPLES} from '../fixtures/examples.mjs';
import {VARIANTS} from '../fixtures/variants.mjs';
import {answer, put, remove} from '../fixtures/messages.mjs';
import {PARTNERS, PRODUCTS, TAXES, compute, freshData, won} from './data.mjs';
import * as screens from './screens.mjs';

const BRANCHES = Array.from({length: 14}, (_, i) => `지점 ${14 - i}`);

const TITLES = {'home': '오늘', 'list/sale.order': '견적과 주문', 'list/crm.lead': '기회', 'report': '매출 분석'};

export class MockApp {
  constructor() {
    this.data = freshData();
    this.signedIn = false;
    this.location = 'home';
    this.notices = 0;
    /** Set by a test: the session has ended while a screen is open. */
    this.expired = false;
    /** Results of requests by rid: the same request answers the same way and acts once. */
    this.answers = new Map();
  }

  handle(body) {
    const {rid} = body.metadata;
    if (!this.answers.has(rid)) {
      const before = this.data;
      this.answers.set(rid, this.run(body, before));
    }
    return this.answers.get(rid);
  }

  run({messages, metadata}) {
    if (!messages.length) return this.signedIn ? this.start() : [screens.login('')];
    const [message] = messages;
    if (message.error) return [];
    if (message.callAgentFunction) return [this.search(message.callAgentFunction)];
    const {name, context} = message.action;
    if (name !== 'auth.login' && name !== 'dialog.close' && this.expired) return [screens.loginDialog()];
    if (name !== 'auth.login' && !this.signedIn) return [remove('shell'), remove('main'), screens.login('다시 로그인하십시오.')];
    this.model = metadata.a2uiRendererDataModel?.surfaces ?? {};
    return this[name.replace('.', '_')]?.(context) ?? [this.notice('bad', `모의 서버에 없는 행동입니다: ${name}`)];
  }

  // ---- places

  notice(tone, text) { return put('shell', '/notice', {id: `n${++this.notices}`, tone, text}); }

  place(location) {
    this.location = location;
    const list = location.split('?')[0].split('/').slice(0, 2).join('/').replace('form/', 'list/');
    return {location, active: list === 'home' ? 'today' : list === 'report' ? 'report' : list === 'list/sale.order' ? 'sale_orders' : list === 'list/crm.lead' ? 'lead' : list.split('/')[1] ?? '',
      title: TITLES[location.split('?')[0]] ?? location.split('/').pop()};
  }

  start() { return [screens.shell(this.data, this.place('home')), screens.home(this.data)]; }

  screen(location) {
    const [kind, model, id] = location.split('?')[0].split('/');
    if (kind === 'gallery') return (VARIANTS[model] ?? EXAMPLES[model]);
    if (kind === 'home') return screens.home(this.data);
    if (kind === 'report' && model === 'months') return screens.months(Number(location.split('month=')[1] ?? 1));
    if (kind === 'report') return screens.report();
    if (location === 'list/sale.order?facets=quote') return screens.orders(this.data, {q: '', facets: ['quote'], group: '', sort: 'date desc', offset: 0, open: [], view: 'table'});
    if (kind === 'list' && model === 'sale.order') return screens.orders(this.data);
    if (kind === 'list' && model === 'crm.lead') return screens.leads(this.data);
    if (kind === 'form' && model === 'sale.order' && id === 'new') return screens.orderForm(undefined, screens.NEW_DRAFT);
    if (kind === 'form' && model === 'sale.order') return screens.order(this.data, this.order(id));
    return screens.nothingHere(location);
  }
  order(id) { return this.data.orders.find(o => o.id === id); }

  go(location) {
    if (location === 'gallery/AppShell') {
      const {location: _, ...model} = EXAMPLES.AppShell.createSurface.dataModel;
      return [...Object.entries({...model, location}).map(([k, v]) => put('shell', `/${k}`, v)), ...this.main(screens.nothingHere('바탕 화면'))];
    }
    const place = this.place(location);
    const screen = this.screen(location);
    const extra = screen.createSurface.surfaceId === 'main' ? [remove('main'), screen] : [remove('main'), screens.nothingHere('바탕 화면'), screen];
    return [...Object.entries(place).map(([k, v]) => put('shell', `/${k}`, v)), put('shell', '/rail', screens.rail(this.data)), ...extra];
  }
  main(message) { return [remove('main'), message]; }

  // ---- actions, named after the message

  auth_login({login, password}) {
    if (login !== 'admin' || password !== 'madang') return [put(this.expired ? 'dialog' : 'main', '/error', '계정이나 비밀번호가 맞지 않습니다.')];
    if (this.expired) {
      this.expired = false;
      return [remove('dialog')];
    }
    this.signedIn = true;
    return [remove('main'), ...this.start()];
  }
  auth_logout() {
    this.signedIn = false;
    return [remove('shell'), remove('main'), screens.login('')];
  }
  nav_open({location}) { return this.go(location); }
  list_open({list, id}) { return this.go(list === 'months' ? `report/months?month=${id}` : `form/${list}/${id}`); }
  list_query(c) {
    if (c.set) return this.go(`report/months?${c.set}`);
    if (c.list !== 'sale.order' || c.sort === undefined) return [this.notice('info', `${c.category ?? ''} 자료를 골랐습니다.`)];
    const next = screens.listData(this.data, {q: c.q, facets: c.facets, group: c.group, sort: c.sort, offset: c.offset, open: c.open, view: c.view});
    return Object.entries(next).map(([k, v]) => put('main', `/${k}`, v));
  }
  list_view({view}) { return view === 'chart' ? this.go('report') : [this.notice('info', '모의 서버에는 이 보기가 없습니다.')]; }
  command_run({id}) { return this.go(id); }
  form_new({model}) { return this.go(`form/${model}/new`); }
  form_edit({id}) { return this.main(screens.orderForm(this.order(id), screens.draftOf(this.order(id)))); }
  form_discard({id}) { return id ? this.main(screens.order(this.data, this.order(id))) : this.go('list/sale.order'); }

  form_change({field, row, op}) {
    const {draft} = this.model.main;
    if (field === 'product_id' && op === 'set') {
      const line = draft.line_ids.find(l => l.id === row);
      const product = PRODUCTS.find(p => p.id === line.cells.product_id.id);
      if (product) line.cells.price = String(product.price);
    }
    const {lines, totals, errors} = compute(draft);
    const shown = lines.map(l => (l.errors && l.errors.product_id && l.cells.product_id?.id === '' ? {...l, errors: undefined} : l)).map(l => JSON.parse(JSON.stringify(l)));
    return [put('main', '/draft/line_ids', shown), put('main', '/totals', totals), put('main', '/errors', {_form: '', ...(errors.discount && {discount: errors.discount})})];
  }

  form_save({id, write_seq: seq}) {
    const {draft} = this.model.main;
    const {lines, totals, errors, valid} = compute(draft);
    const record = id ? this.order(id) : undefined;
    if (record && String(record.seq) !== seq) return [put('main', '/errors', {_form: '다른 사람이 먼저 저장했습니다. 되돌리기를 누르면 새 내용을 볼 수 있습니다.'})];
    if (!valid) return [put('main', '/draft/line_ids', lines), put('main', '/totals', totals), put('main', '/errors', {_form: '표시된 항목을 고친 뒤 저장하십시오.', ...errors})];
    const values = {partner: draft.partner_id.label, date: draft.date_order, discount: draft.discount, note: draft.note, lines};
    const saved = record ?? {id: String(this.data.orders.length + 1), name: `S${String(this.data.orders.length + 1).padStart(5, '0')}`, owner: '김서연', state: 'quote', seq: 0};
    Object.assign(saved, values, {seq: saved.seq + 1});
    if (!record) this.data.orders.push(saved);
    return [...(record ? this.main(screens.order(this.data, saved)) : this.go(`form/sale.order/${saved.id}`)), this.notice('good', `${saved.name}을 저장했습니다.`)];
  }

  record_action({model, id, ids, action}) {
    if (model !== 'sale.order') return [this.notice('good', '처리했습니다.')];
    if (action === 'deliver') return [...this.main(this.screen(this.location)), this.backorder()];
    const targets = (ids ?? [id]).map(x => this.order(x));
    if (action === 'confirm') {
      this.confirmed = (this.confirmed ?? 0) + 1;
      for (const o of targets) o.state = 'order';
    } else if (action === 'cancel') for (const o of targets) o.state = 'cancel';
    else return [this.notice('bad', '이 문서에서는 할 수 없습니다.')];
    return [...this.main(this.screen(this.location)), this.notice('good', targets.length > 1 ? `${targets.length}건을 처리했습니다.` : `${targets[0].name}을 처리했습니다.`)];
  }
  backorder() { return EXAMPLES.Dialog; }
  dialog_close() { return [remove('dialog')]; }
  dialog_submit({choice}) {
    if (choice === 'keep' && !this.model.dialog.input.date) return [this.notice('bad', '날짜를 넣으십시오.')];
    return [remove('dialog'), ...this.main(this.screen(this.location)), this.notice('good', `${choice === 'keep' ? this.model.dialog.input.date : '남은 수량 취소'}로 처리했습니다.`)];
  }

  board_move({id, to, after}) {
    const {leads} = this.data;
    const lead = leads.find(l => l.id === id);
    if (to === 'won' && lead.amount > 5e7) return [this.notice('bad', '5천만 원이 넘는 기회는 팀장이 수주로 옮깁니다.'), put('main', '/columns', screens.board(this.data))];
    lead.stage = to;
    leads.splice(leads.indexOf(lead), 1);
    leads.splice(after ? leads.findIndex(l => l.id === after) + 1 : 0, 0, lead);
    return [put('main', '/columns', screens.board(this.data))];
  }

  log_post({text}) {
    this.data.log = [{id: `p${this.data.log.length}`, kind: 'note', author: '김서연', at: '방금', text}, ...this.data.log];
    return [put('main', '/log', this.data.log)];
  }

  follow_set({on}) {
    return [put('main', '/follow', {on, names: on ? '김서연, 박지훈' : '박지훈'})];
  }

  draft_ask({text}) {
    this.data.drafts = [{id: String(Date.now()), ask: text, at: '방금', state: {text: '기다리는 중', tone: 'info'}}, ...this.data.drafts ?? []];
    return [put('main', '/drafts', this.data.drafts)];
  }

  draft_drop({id}) {
    this.data.drafts = (this.data.drafts ?? []).filter(draft => draft.id !== id);
    return [put('main', '/drafts', this.data.drafts)];
  }

  todo_close({id, action}) {
    this.data.todos = this.data.todos.map(todo => todo.id !== id ? todo
      : {id, text: todo.text, who: todo.who, over: `방금 김서연 ${action === 'done' ? '끝냄' : '그만둠'}`});
    return [put('main', '/todos', this.data.todos)];
  }

  message_settle({id, how}) {
    if (how === 'drop') this.data.log = this.data.log.filter(entry => entry.id !== id);
    else if (how === 'keep') this.data.log = this.data.log.map(({state, held, ...entry}) => entry.id !== id ? {state, held, ...entry} : entry);
    else this.data.log = this.data.log.map(entry => entry.id !== id ? entry
      : {...entry, undecided: false, reason: '', state: how === 'sent' ? {text: '보냄', tone: 'good'} : {text: '보낼 차례를 기다림', tone: 'neutral'}});
    return [put('main', '/log', this.data.log)];
  }

  // ---- searches

  search({functionCallId, callFunction: {'@call': name, args}}) {
    const has = text => text.toLowerCase().includes(args.query.toLowerCase());
    if (name === 'commandSearch') {
      const all = [
        ...this.data.orders.filter(o => has(`${o.name} ${o.partner}`)).slice(0, 5).map(o => ({id: `form/sale.order/${o.id}`, kind: 'record', label: o.name, detail: `${o.partner}, ${won(screens.totalOf(o))}`})),
        ...Object.entries(TITLES).filter(([, t]) => has(t)).map(([id, label]) => ({id, kind: 'go', label})),
        ...(has('새 견적') ? [{id: 'form/sale.order/new', kind: 'new', label: '새 견적'}] : []),
      ];
      return answer(functionCallId, args.query ? all.slice(0, args.limit) : all.slice(-5));
    }
    const from = args.source.endsWith('product_id') ? PRODUCTS.map(({id, label, detail}) => ({id, label, detail}))
      : args.source.endsWith('tax_ids') ? TAXES.map(({id, label}) => ({id, label}))
        : args.source.endsWith('tag_ids') ? [{id: '2', label: '우수 고객'}, {id: '3', label: '세금계산서'}, {id: '4', label: '선입금'}]
          : (this.data.manyPartners ? BRANCHES : PARTNERS).map((label, i) => ({id: String(i + 9), label, detail: `120-81-0${i}482`}));
    return answer(functionCallId, from.filter(r => has(`${r.label} ${r.detail ?? ''}`)).slice(0, args.limit));
  }
}

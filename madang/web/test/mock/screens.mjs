// Screens of the mock server: the same component vocabulary a real screen uses, over invented records.
import {at, create, event, listContext} from '../fixtures/messages.mjs';
import {STATES, compute, won} from './data.mjs';

const LIMIT = 20;
export const LINE_COLUMNS = [
  {field: 'product_id', label: '상품', kind: 'record', source: 'sale.order.line/product_id', width: 'wide', required: true, opens: 'form/product.product'},
  {field: 'name', label: '설명', width: 'wide'}, {field: 'qty', label: '수량', kind: 'number', digits: 2, width: 'narrow'},
  {field: 'price', label: '단가', kind: 'money', digits: 0}, {field: 'tax_ids', label: '세금', kind: 'records', source: 'sale.order.line/tax_ids'},
  {field: 'subtotal', label: '공급가액', kind: 'money', readonly: true},
];
const record = (model, id, action) => event('record.action', {model, id, action});
const button = (id, label, action, more = {}) => ({id, component: 'ActionButton', label, action, ...more});
export const totalOf = o => compute({line_ids: o.lines, partner_id: {id: '1'}, discount: o.discount}).total;

export function rail(data) {
  const quotes = data.orders.filter(o => o.state === 'quote').length;
  return [
    {id: 'today', label: '오늘', icon: 'today', location: 'home', count: 14},
    {id: 'lead', label: '기회', icon: 'lead', location: 'list/crm.lead', count: data.leads.length},
    {id: 'sale', label: '판매', icon: 'sale', location: 'list/sale.order', count: quotes, children: [
      {id: 'sale_orders', label: '견적과 주문', location: 'list/sale.order', count: quotes}, {id: 'report', label: '매출 분석', location: 'report'},
    ]},
    {id: 'purchase', label: '구매', icon: 'purchase', location: 'list/purchase', count: 1},
    {id: 'stock', label: '창고', icon: 'stock', location: 'list/stock', count: 5},
    {id: 'ledger', label: '장부', icon: 'ledger', location: 'list/ledger'},
    {id: 'base', label: '기준 정보', icon: 'base', location: 'list/base'},
  ];
}

export const shell = (data, place) => create('shell', [{
  id: 'root', component: 'AppShell', company: '다온무역', user: '김서연', account: 'form/res.users/3', letterhead: '사업자등록번호 000-00-00000\n전화 02-0000-0000', rail: at('/rail'), active: at('/active'), location: at('/location'),
  title: at('/title'), notice: at('/notice'), onCommand: event('command.run'), onLogout: event('auth.logout'),
}], {rail: rail(data), ...place, notice: {id: '', text: '', tone: 'info'}});

export const login = error => create('main', [
  {id: 'root', component: 'LoginCard', company: '다온무역', error: at('/error'), onLogin: event('auth.login')},
], {error});

/** Signing in again without losing the screen below. */
export const loginDialog = () => create('dialog', [
  {id: 'root', component: 'Dialog', size: 'small', title: '다시 로그인하십시오', note: '로그인이 끝났습니다. 쓰던 내용은 그대로 있습니다.', child: 'card', actions: [], onClose: event('dialog.close')},
  {id: 'card', component: 'LoginCard', company: '다온무역', error: at('/error'), onLogin: event('auth.login')},
], {error: ''});

const queue = (id, title, location, onAction) => ({id, component: 'WorkQueue', title, count: at(`/${id}/count`), items: at(`/${id}/items`), location, emptyText: `${title}: 지금은 없습니다.`, onAction});

export function home(data) {
  const quotes = data.orders.filter(o => o.state === 'quote');
  const item = (o, due, action) => ({id: o.id, title: o.name, sub: o.partner, amount: won(totalOf(o)), due, location: `form/sale.order/${o.id}`, action});
  const months = ['7월', '8월', '9월', '10월', '11월', '12월'];
  const sales = [18400000, 15200000, 22100000, 24800000, 21300000, 27550000];
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'stats', 'work', 'chart']},
    {id: 'head', component: 'PageHeader', title: '오늘', note: '12월 24일 목요일. 처리할 일이 14건 있습니다.'},
    {id: 'stats', component: 'Section', columns: 4, children: ['s1', 's2', 's3', 's4']},
    {id: 's1', component: 'StatTile', label: '이번 달 매출', value: '₩27,550,000', note: '지난달보다 29% 많음', tone: 'good', trend: sales.map(String), location: 'report'},
    {id: 's2', component: 'StatTile', label: '지난 미수금', value: '₩4,120,000', note: '3건, 가장 오래된 것 41일', tone: 'bad', location: 'list/ledger'},
    {id: 's3', component: 'StatTile', label: '진행 중인 기회', value: won(data.leads.reduce((s, l) => s + l.amount, 0)), note: `${data.leads.length}건`, location: 'list/crm.lead'},
    {id: 's4', component: 'StatTile', label: '재고 금액', value: '₩61,240,000', note: '모자란 상품 2종', tone: 'warn', location: 'list/stock'},
    {id: 'work', component: 'Section', columns: 2, children: ['quotes', 'ship', 'receive', 'overdue']},
    queue('quotes', '확정할 견적', 'list/sale.order?facets=quote', event('record.action', {model: 'sale.order'})),
    queue('ship', '출고할 물건', 'list/stock', event('record.action', {model: 'stock.picking'})),
    queue('receive', '받을 물건', 'list/purchase', event('record.action', {model: 'stock.picking'})),
    queue('overdue', '지난 미수금', 'list/ledger', event('record.action', {model: 'account.move'})),
    {id: 'chart', component: 'Chart', kind: 'bar', title: '월별 매출', note: '최근 6개월, 공급가액 기준', data: at('/chart')},
  ], {
    quotes: {count: quotes.length, items: quotes.slice(0, 4).map((o, i) => item(o, i ? {text: `${i * 4}일 남음`} : {text: '내일 만료', tone: 'warn'}, {id: 'confirm', label: '확정'}))},
    ship: {count: 5, items: [
      {id: '71', title: 'WH/OUT/00071', sub: '누리테크', amount: '8개', due: {text: '오늘', tone: 'warn'}, location: 'form/stock/71', action: {id: 'done', label: '출고'}},
      {id: '72', title: 'WH/OUT/00072', sub: '주식회사 대한민국산업용자동화설비종합유통 부산지점', amount: '120개', due: {text: '2일 지남', tone: 'bad'}, location: 'form/stock/72', action: {id: 'done', label: '출고'}},
      {id: '73', title: 'WH/OUT/00073', sub: '온누리병원', amount: '3개', due: {text: '12월 29일'}, location: 'form/stock/73', action: {id: 'done', label: '출고'}},
    ]},
    receive: {count: 0, items: []},
    overdue: {count: 3, items: [
      {id: '91', title: 'INV/2026/00031', sub: '가온건설', amount: '₩2,117,500', due: {text: '41일 지남', tone: 'bad'}, location: 'form/ledger/91', action: {id: 'pay', label: '수금 등록'}},
      {id: '92', title: 'INV/2026/00038', sub: '바른식품', amount: '₩1,210,000', due: {text: '12일 지남', tone: 'bad'}, location: 'form/ledger/92', action: {id: 'pay', label: '수금 등록'}},
    ]},
    chart: {categories: months.map(label => ({id: label, label})), series: [{id: 'sale', label: '매출', points: sales.map(String), texts: sales.map(won)}]},
  });
}

const EMPTY_QUERY = {q: '', facets: [], group: '', sort: 'date desc', offset: 0, open: [], view: 'table'};

/** The part of a list that changes with the query. */
export function listData(data, query) {
  const match = o => (!query.q || `${o.name} ${o.partner}`.includes(query.q))
    && (!query.facets.includes('mine') || o.owner === '김서연')
    && (!['quote', 'order'].some(s => query.facets.includes(s)) || query.facets.includes(o.state));
  const [field, direction] = query.sort.split(' ');
  const key = o => (field === 'total' ? totalOf(o) : o[field]);
  const found = data.orders.filter(match).sort((a, b) => {
    const [x, y] = [key(a), key(b)];
    return (typeof x === 'number' ? x - y : String(x).localeCompare(String(y), 'ko')) * (direction === 'desc' ? -1 : 1);
  });
  const row = o => ({id: o.id, ...(o.state === 'late' && {tone: 'bad'}), ...(o.state === 'cancel' && {tone: 'neutral'}),
    cells: {name: o.name, partner: o.partner, owner: o.owner, date: o.date, state: STATES[o.state], total: won(totalOf(o))}});
  const sum = list => ({total: won(list.reduce((s, o) => s + totalOf(o), 0))});
  const groups = query.group ? [...Map.groupBy(found, o => o[query.group])].map(([k, list]) => ({
    key: String(k), label: String(k), count: list.length, totals: sum(list), ...(query.open.includes(String(k)) && {rows: list.map(row)}),
  })) : null;
  const offset = query.offset >= found.length ? 0 : query.offset;
  return {
    query: {...query, offset}, total: found.length, totals: sum(found), groups, rows: groups ? [] : found.slice(offset, offset + LIMIT).map(row),
    facets: [
      {id: 'mine', label: '내 문서', group: 'owner', count: data.orders.filter(o => o.owner === '김서연').length},
      {id: 'quote', label: '견적', group: 'state', count: data.orders.filter(o => o.state === 'quote').length},
      {id: 'order', label: '주문', group: 'state', count: data.orders.filter(o => o.state === 'order').length},
    ],
  };
}

export function orders(data, query = EMPTY_QUERY) {
  const {groups, ...model} = listData(data, query);
  if (groups) model.groups = groups; // null only makes sense in an update, where it removes the value
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'filter', 'table']},
    {id: 'head', component: 'PageHeader', title: '견적과 주문', primary: 'new'},
    button('new', '새 견적', event('form.new', {model: 'sale.order'}), {icon: 'plus', variant: 'primary'}),
    {id: 'filter', component: 'FilterBar', query: at('/query/q'), placeholder: '번호, 고객으로 찾기', facets: at('/facets'), selected: at('/query/facets'),
      groupOptions: [{value: 'partner', label: '고객'}, {value: 'owner', label: '담당'}], groupBy: at('/query/group'), offset: at('/query/offset'),
      views: ['table', 'chart'], view: 'table', onQuery: event('list.query', listContext('sale.order')), onView: event('list.view', listContext('sale.order'))},
    {id: 'table', component: 'DataTable', '@accessibility': {label: '견적과 주문'}, columns: [
      {field: 'name', label: '번호', sortable: true}, {field: 'partner', label: '고객', sortable: true}, {field: 'owner', label: '담당', hideNarrow: true},
      {field: 'date', label: '주문일', type: 'date', sortable: true}, {field: 'state', label: '상태', type: 'badge'},
      {field: 'total', label: '총액', type: 'money', sortable: true},
    ], rows: at('/rows'), groups: at('/groups'), openGroups: at('/query/open'), totals: at('/totals'), selectable: true, selection: at('/selection'),
    bulkActions: ['bulk'], sort: at('/query/sort'), offset: at('/query/offset'), limit: LIMIT, total: at('/total'),
    emptyText: '조건에 맞는 문서가 없습니다. 조건을 줄이거나 새 견적을 만드십시오.', emptyAction: 'new2',
    onOpen: event('list.open', {list: 'sale.order'}), onQuery: event('list.query', listContext('sale.order'))},
    button('bulk', '주문 확정', event('record.action', {model: 'sale.order', action: 'confirm', ids: at('/selection')}), {icon: 'check', variant: 'primary'}),
    button('new2', '새 견적', event('form.new', {model: 'sale.order'}), {icon: 'plus'}),
  ], {selection: [], ...model});
}

function flow(o) {
  const confirmed = o.state === 'order';
  return [
    {id: 'lead', label: '기회', status: 'done', docs: [{id: 'l31', title: '물류센터 선반 교체', state: {text: '수주', tone: 'good'}, amount: '₩3,600,000', date: '12월 15일', location: 'form/crm.lead/31'}]},
    {id: 'order', label: confirmed ? '판매' : '견적', status: confirmed ? 'done' : 'active', docs: [{id: o.id, title: o.name, state: STATES[o.state], amount: won(totalOf(o)), date: '12월 22일', current: true}]},
    {id: 'delivery', label: '출고', status: confirmed ? 'active' : 'todo', hint: '확정하면 만들어집니다', docs: confirmed ? [
      {id: '71', title: 'WH/OUT/00071', state: {text: '준비됨', tone: 'info'}, date: '12월 29일', location: 'form/stock/71'}] : []},
    {id: 'invoice', label: '청구', status: 'todo', hint: '출고 후 청구', docs: []},
    {id: 'payment', label: '수금', status: 'todo', hint: '청구 후 30일', docs: []},
  ];
}

export function order(data, o) {
  const quote = o.state === 'quote' || o.state === 'late';
  const sums = compute({line_ids: o.lines, partner_id: {id: '1'}, discount: o.discount});
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'track', 'flow', 'split']},
    {id: 'head', component: 'PageHeader', kind: quote ? '견적' : '판매 주문', title: o.name, badge: STATES[o.state], amount: won(sums.total), amountLabel: '총액',
      facts: [{label: '고객', value: o.partner, location: 'form/base/9'}, {label: '주문일', value: o.date}, {label: '납기', value: '2026-12-29'}, {label: '담당', value: o.owner}],
      crumbs: [{label: '견적과 주문', location: 'list/sale.order'}], primary: quote ? 'confirm' : 'deliver', actions: ['edit', 'copy', 'bill', 'cancel']},
    button('confirm', '주문 확정', record('sale.order', o.id, 'confirm'), {icon: 'check', variant: 'primary'}),
    button('deliver', '출고 처리', record('sale.order', o.id, 'deliver'), {icon: 'truck', variant: 'primary'}),
    button('edit', '수정', event('form.edit', {model: 'sale.order', id: o.id}), {icon: 'edit'}),
    button('copy', '복제', record('sale.order', o.id, 'copy'), {icon: 'copy'}),
    button('bill', '청구서 만들기', record('sale.order', o.id, 'invoice'), {icon: 'money', disabled: true, reason: '출고한 수량이 없습니다.'}),
    button('cancel', '취소', record('sale.order', o.id, 'cancel'), {variant: 'danger', confirm: `${o.name}을 취소합니다.`}),
    {id: 'track', component: 'StageTrack', stages: [{value: 'quote', label: '견적'}, {value: 'order', label: '주문 확정'}, {value: 'done', label: '완료'}, {value: 'cancel', label: '취소', off: true}], value: o.state === 'late' ? 'quote' : o.state},
    {id: 'flow', component: 'FlowStrip', '@accessibility': {label: '문서 흐름'}, steps: at('/flow')},
    {id: 'split', component: 'Split', main: 'body', side: 'side'},
    {id: 'side', component: 'Column', children: ['todos', 'followers', 'drafts', 'log']},
    {id: 'followers', component: 'Followers', following: at('/follow/on'), names: at('/follow/names'), onToggle: event('follow.set', {model: 'sale.order', id: o.id})},
    {id: 'drafts', component: 'Drafts', entries: at('/drafts'), goes: '비고, 바깥 대화의 글 5건까지', onAsk: event('draft.ask', {model: 'sale.order', id: o.id}), onDrop: event('draft.drop', {model: 'sale.order', id: o.id})},
    {id: 'todos', component: 'Todos', entries: at('/todos'), onNew: event('todo.new', {model: 'sale.order', id: o.id}), onClose: event('todo.close', {model: 'sale.order', id: o.id})},
    {id: 'body', component: 'Column', children: ['terms', 'lines', 'sums']},
    {id: 'terms', component: 'Section', title: '거래 조건', columns: 3, children: ['f1', 'f2', 'f3', 'f4']},
    {id: 'f1', component: 'Field', label: '지급 조건', value: '30일 이내'}, {id: 'f2', component: 'Field', label: '가격표', value: '도매가 (KRW)', screenOnly: true},
    {id: 'f3', component: 'Field', label: '출고 창고', value: '본사 창고'}, {id: 'f4', component: 'Field', label: '메모', value: o.note, kind: 'multiline', wide: true},
    {id: 'lines', component: 'Section', title: '품목', children: ['items']},
    {id: 'items', component: 'LineItems', '@accessibility': {label: '품목'}, columns: LINE_COLUMNS, lines: at('/lines'), titleField: 'name', readonly: true},
    {id: 'sums', component: 'Totals', rows: at('/totals')},
    {id: 'log', component: 'Timeline', entries: at('/log'), onPost: event('log.post', {model: 'sale.order', id: o.id}), onSettle: event('message.settle', {model: 'sale.order', id: o.id})},
  // the unused one of the two primary buttons is not sent: every component must be reachable
  ].filter(c => c.id !== (quote ? 'deliver' : 'confirm')), {flow: flow(o), lines: sums.lines, totals: sums.totals, log: data.log, todos: data.todos ?? [], drafts: data.drafts ?? [], follow: {on: false, names: '박지훈'}});
}

export const draftOf = o => ({partner_id: {id: '9', label: o.partner}, date_order: o.date, payment_term_id: '2', discount: o.discount, note: o.note, line_ids: o.lines});
export const NEW_DRAFT = {partner_id: {id: '', label: ''}, date_order: '2026-12-24', payment_term_id: '2', discount: '', note: '', line_ids: []};

export function orderForm(o, draft) {
  const context = {model: 'sale.order', id: o?.id ?? ''};
  const change = field => event('form.change', {...context, field});
  const {lines, totals} = compute(draft);
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'notice', 'terms', 'lines', 'sums', 'bar']},
    {id: 'head', component: 'PageHeader', ...(o && {kind: '견적'}), title: o ? `${o.name} 수정` : '새 견적', crumbs: [{label: '견적과 주문', location: 'list/sale.order'}]},
    {id: 'notice', component: 'Notice', tone: 'bad', text: at('/errors/_form')},
    {id: 'terms', component: 'Section', title: '거래 조건', columns: 3, children: ['partner', 'date', 'term', 'discount', 'note']},
    {id: 'partner', component: 'RecordPicker', label: '고객', source: 'sale.order/partner_id', value: at('/draft/partner_id'), required: true, placeholder: '이름으로 찾기',
      error: at('/errors/partner_id'), onChange: change('partner_id')},
    {id: 'date', component: 'InputField', label: '주문일', kind: 'date', value: at('/draft/date_order'), required: true, onChange: change('date_order')},
    {id: 'term', component: 'InputField', label: '지급 조건', kind: 'select', value: at('/draft/payment_term_id'), required: true, options: [{value: '1', label: '즉시'}, {value: '2', label: '30일 이내'}], onChange: change('payment_term_id')},
    {id: 'discount', component: 'InputField', label: '전체 할인율', kind: 'number', digits: 2, suffix: '%', value: at('/draft/discount'), error: at('/errors/discount'), onChange: change('discount')},
    {id: 'note', component: 'InputField', label: '메모', kind: 'multiline', value: at('/draft/note'), wide: true, placeholder: '배송 기사에게 전할 말'},
    {id: 'lines', component: 'Section', title: '품목', children: ['items']},
    {id: 'items', component: 'LineItems', '@accessibility': {label: '품목'}, columns: LINE_COLUMNS, lines: at('/draft/line_ids'), titleField: 'name', sections: true,
      emptyText: '품목이 없습니다. 상품을 추가하십시오.', error: at('/errors/line_ids'),
      newLine: {product_id: {id: '', label: ''}, name: '', qty: '1', price: '0', tax_ids: [{id: '1', label: '부가세 10%'}], subtotal: '0'}, onChange: change('line_ids')},
    {id: 'sums', component: 'Totals', rows: at('/totals')},
    {id: 'bar', component: 'ActionBar', text: '저장하지 않은 변경이 있습니다.', visible: at('/ui/dirty'), children: ['discard', 'save']},
    button('discard', '되돌리기', event('form.discard', context)),
    button('save', '저장', event('form.save', {...context, write_seq: String(o?.seq ?? 0)}), {variant: 'primary'}),
  ], {draft: {...draft, line_ids: lines.map(({errors: _, ...l}) => l)}, totals, errors: {_form: ''}, ui: {dirty: false}}, {sendDataModel: true});
}

const STAGES = [['new', '신규'], ['qualified', '검토'], ['proposal', '제안'], ['won', '수주'], ['lost', '실주']];
export const board = data => STAGES.map(([id, label]) => {
  const cards = data.leads.filter(l => l.stage === id);
  return {id, label, count: cards.length, ...(id === 'lost' && {folded: true}), ...(cards.length && {total: won(cards.reduce((s, l) => s + l.amount, 0))}), cards: cards.map(l => ({
    id: l.id, title: l.title, sub: l.partner, amount: won(l.amount), note: [l.owner, l.due].filter(Boolean).join(', '), ...(l.amount > 5e7 && {badges: [{text: '높음', tone: 'warn'}]}),
  }))};
});

export const leads = data => create('main', [
  {id: 'root', component: 'Column', children: ['head', 'filter', 'board']},
  {id: 'head', component: 'PageHeader', title: '기회', primary: 'new'},
  button('new', '새 기회', event('form.new', {model: 'crm.lead'}), {icon: 'plus', variant: 'primary'}),
  {id: 'filter', component: 'FilterBar', query: at('/query/q'), placeholder: '제목, 고객으로 찾기', facets: [{id: 'mine', label: '내 기회', count: 3}, {id: 'closing', label: '이번 달 마감', count: 1}],
    selected: at('/query/facets'), views: ['table', 'board', 'chart'], view: 'board', onQuery: event('list.query', listContext('crm.lead')), onView: event('list.view', listContext('crm.lead'))},
  {id: 'board', component: 'Board', '@accessibility': {label: '기회 단계'}, columns: at('/columns'), canMove: true, emptyText: '기회 없음', onOpen: event('list.open', {list: 'crm.lead'}), onMove: event('board.move', {list: 'crm.lead'})},
], {query: {...EMPTY_QUERY, view: 'board'}, columns: board(data)});

export function report() {
  const owners = [['김서연', 41200000], ['박지훈', 28900000], ['이도윤', 17400000]];
  const months = ['7월', '8월', '9월', '10월', '11월', '12월'];
  const line = (id, label, points) => ({id, label, points: points.map(String), texts: points.map(won)});
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'charts']}, {id: 'head', component: 'PageHeader', title: '매출 분석'},
    {id: 'charts', component: 'Section', columns: 2, children: ['c1', 'c2', 'c3']},
    {id: 'c1', component: 'Chart', kind: 'line', title: '매출과 매입', data: at('/line')},
    {id: 'c2', component: 'Chart', kind: 'bar', stacked: true, title: '담당별 매출', data: at('/bar'), onSelect: event('list.query', {list: 'sale.order'})},
    {id: 'c3', component: 'Chart', kind: 'donut', title: '담당별 비중', data: at('/donut'), onSelect: event('list.query', {list: 'sale.order'})},
  ], {
    line: {categories: months.map(label => ({id: label, label})), series: [line('s', '매출', [184e5, 152e5, 221e5, 248e5, 213e5, 2755e4]), line('p', '매입', [121e5, 98e5, 160e5, 149e5, 171e5, 1430e4])]},
    bar: {categories: months.map(label => ({id: label, label})), series: owners.map(([name], i) => line(String(i), name, months.map((_, m) => (3 - i) * 2e6 + m * 7e5)))},
    donut: {categories: owners.map(([label], i) => ({id: String(i), label})), series: [line('s', '매출', owners.map(o => o[1]))]},
  });
}

/** A report over months: each row leads to the same report for its month. */
export function months(month) {
  const list = Array.from({length: 40}, (_, i) => String(i + 1));
  const column = (field, label) => ({field, label, type: 'money'});
  const step = n => (n >= 1 && n <= 40 ? {value: `month=${n}`, label: `${n}째 달`} : {value: '', label: ''});
  return create('main', [
    {id: 'root', component: 'Column', children: ['head', 'period', 'table']}, {id: 'head', component: 'PageHeader', title: '달별 합계', note: '단위: 원'},
    {id: 'period', component: 'PeriodBar', choices: at('/choices'), value: at('/chosen'), before: at('/before'), after: at('/after'), onSelect: event('list.query', {here: 'report/months'})},
    {id: 'table', component: 'DataTable', '@accessibility': {label: '달별 합계'}, rows: at('/rows'), columns: [{field: 'name', label: '달'}, column('won', '금액'), column('usd', '외화')],
      totals: {usd: '1,010.5 · 20'}, onOpen: event('list.open', {list: 'months'})},
  ], {
    choices: [1, 20, 40].map(step), chosen: `month=${month}`, before: step(month - 1), after: step(month + 1),
    rows: list.map(id => ({id, cells: {name: `${id}째 달`, won: id % 2 ? `${id},000` : `-${id},000`, usd: id === '1' ? '1,000' : id === '2' ? '10.25' : '0.5'}})),
  });
}
export const nothingHere = title => create('main', [
  {id: 'root', component: 'Column', children: ['head', 'note']}, {id: 'head', component: 'PageHeader', title},
  {id: 'note', component: 'Notice', text: '이 화면은 모의 서버에 없습니다.'},
], {});

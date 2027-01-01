// One complete, valid message per component. CATALOG.md prints them and the gallery page renders them.
import {at, create, event, listContext} from './messages.mjs';

const main = (components, dataModel, extra) => create('main', components, dataModel, extra);

export const EXAMPLES = {
  AppShell: create('shell', [{
    id: 'root', component: 'AppShell', company: '다온무역', user: '김서연', account: 'form/res.users/3', elsewhere: 'http://localhost:8901/', elsewhereLabel: '관리 창구로',
    rail: at('/rail'), active: at('/active'), location: at('/location'), title: at('/title'), notice: at('/notice'),
    onCommand: event('command.run'), onLogout: event('auth.logout'),
  }], {
    active: 'sale_orders', location: 'list/sale.order', title: '판매 주문',
    notice: {id: 'r-1024', tone: 'good', text: 'S00012를 확정했습니다.'},
    rail: [
      {id: 'today', label: '오늘', icon: 'today', location: 'home', count: 14},
      {id: 'lead', label: '기회', icon: 'lead', location: 'list/crm.lead', count: 3},
      {id: 'sale', label: '판매', icon: 'sale', location: 'list/sale.order', count: 6, children: [
        {id: 'sale_quotes', label: '견적', location: 'list/sale.quote', count: 4},
        {id: 'sale_orders', label: '주문', location: 'list/sale.order', count: 2},
      ]},
      {id: 'purchase', label: '구매', icon: 'purchase', location: 'list/purchase.order', count: 1},
      {id: 'stock', label: '창고', icon: 'stock', location: 'list/stock.picking', count: 5},
      {id: 'ledger', label: '장부', icon: 'ledger', location: 'list/account.move'},
      {id: 'base', label: '기준 정보', icon: 'base', location: 'list/res.partner'},
    ],
  }),

  LoginCard: main([{
    id: 'root', component: 'LoginCard', company: '다온무역', error: at('/error'), onLogin: event('auth.login'),
  }], {error: ''}),

  PageHeader: main([
    {id: 'root', component: 'PageHeader', kind: '판매 주문', title: at('/doc/name'), badge: at('/doc/state'),
      amount: at('/doc/total'), amountLabel: '총액', facts: at('/doc/facts'), crumbs: at('/crumbs'),
      primary: 'deliver', actions: ['invoice', 'edit', 'cancel']},
    {id: 'deliver', component: 'ActionButton', label: '출고 처리', icon: 'truck', variant: 'primary',
      action: event('record.action', {model: 'sale.order', id: '12', action: 'deliver'})},
    {id: 'invoice', component: 'ActionButton', label: '청구서 만들기', icon: 'money',
      action: event('record.action', {model: 'sale.order', id: '12', action: 'create_invoice'})},
    {id: 'edit', component: 'ActionButton', label: '수정', icon: 'edit', action: event('form.edit', {model: 'sale.order', id: '12'})},
    {id: 'cancel', component: 'ActionButton', label: '주문 취소', variant: 'danger', confirm: 'S00012를 취소합니다. 예약한 재고가 풀립니다.',
      action: event('record.action', {model: 'sale.order', id: '12', action: 'cancel'})},
  ], {
    crumbs: [{label: '판매 주문', location: 'list/sale.order'}],
    doc: {name: 'S00012', state: {text: '주문 확정', tone: 'good'}, total: '₩3,630,000', facts: [
      {label: '고객', value: '누리테크', location: 'form/res.partner/9'},
      {label: '주문일', value: '2026-12-22'}, {label: '납기', value: '2026-12-29'}, {label: '담당', value: '김서연'},
    ]},
  }),

  StageTrack: main([{
    id: 'root', component: 'StageTrack', stages: at('/stages'), value: at('/state'),
    onSelect: event('record.action', {model: 'crm.lead', id: '31', action: 'set_stage'}),
  }], {
    state: 'proposal',
    stages: [
      {value: 'new', label: '신규'}, {value: 'qualified', label: '검토'}, {value: 'proposal', label: '제안'},
      {value: 'won', label: '수주'}, {value: 'lost', label: '실주', off: true},
    ],
  }),

  RelatedLine: main([{id: 'root', component: 'RelatedLine', items: at('/related'), onOpen: {event: {name: 'related.open', context: {here: 'form/res.partner/1'}}}}], {
    related: [{id: 'orders', label: '주문', count: 12}, {id: 'purchases', label: '발주', count: 3}, {id: 'sale_invoices', label: '매출 송장', count: 1204}],
  }),
  FlowStrip: main([{id: 'root', component: 'FlowStrip', '@accessibility': {label: '문서 흐름'}, steps: at('/flow')}], {
    flow: [
      {id: 'lead', label: '기회', status: 'done', docs: [
        {id: 'l31', title: '물류센터 선반 교체', state: {text: '수주', tone: 'good'}, amount: '₩3,600,000', date: '12월 15일', location: 'form/crm.lead/31'},
      ]},
      {id: 'order', label: '판매', status: 'done', docs: [
        {id: 's12', title: 'S00012', state: {text: '주문 확정', tone: 'good'}, amount: '₩3,630,000', date: '12월 22일', current: true},
      ]},
      {id: 'delivery', label: '출고', status: 'active', docs: [
        {id: 'w71', title: 'WH/OUT/00071', state: {text: '완료', tone: 'good'}, date: '12월 23일', location: 'form/stock.picking/71'},
        {id: 'w72', title: 'WH/OUT/00072', state: {text: '재고 대기', tone: 'warn'}, date: '12월 29일', location: 'form/stock.picking/72'},
      ]},
      {id: 'invoice', label: '청구', status: 'todo', hint: '출고 후 청구', docs: []},
      {id: 'payment', label: '수금', status: 'todo', hint: '청구 후 30일', docs: []},
    ],
  }),

  FilterBar: main([{
    id: 'root', component: 'FilterBar', query: at('/query/q'), placeholder: '번호, 고객으로 찾기',
    facets: at('/facets'), selected: at('/query/facets'), groupOptions: at('/groupOptions'), groupBy: at('/query/group'),
    offset: at('/query/offset'), views: ['table', 'board', 'chart'], view: 'table',
    onQuery: event('list.query', listContext('sale.order')), onView: event('list.view', listContext('sale.order')),
  }], {
    facets: [
      {id: 'mine', label: '내 문서', group: 'owner', count: 8},
      {id: 'quote', label: '견적', group: 'state', count: 4}, {id: 'order', label: '주문', group: 'state', count: 12},
      {id: 'to_invoice', label: '청구할 것', group: 'invoice', count: 5},
    ],
    groupOptions: [{value: 'partner', label: '고객'}, {value: 'month', label: '주문 월'}],
    query: {q: '', facets: ['order'], group: '', sort: 'date desc', offset: 0, open: [], view: 'table'},
  }),

  PeriodBar: main([{
    id: 'root', component: 'PeriodBar', '@accessibility': {label: '기간'}, choices: at('/periods/choices'), value: at('/periods/chosen'),
    before: at('/periods/before'), after: at('/periods/after'), onSelect: event('list.query', {here: 'report/account.trial'}),
  }], {
    periods: {
      choices: [
        {value: 'since=2026-12-01&until=2026-12-31', label: '이번 달'}, {value: 'since=2026-11-01&until=2026-11-30', label: '지난달'},
        {value: 'since=2026-01-01&until=2026-12-31', label: '올해'},
      ],
      chosen: 'since=2026-12-01&until=2026-12-31',
      before: {value: 'since=2026-11-01&until=2026-11-30', label: '2026년 11월'}, after: {value: '', label: ''},
    },
  }),

  DataTable: main([
    {id: 'root', component: 'DataTable', '@accessibility': {label: '판매 주문'},
      columns: [
        {field: 'name', label: '번호', sortable: true}, {field: 'partner', label: '고객', sortable: true},
        {field: 'date', label: '주문일', type: 'date', sortable: true, hideNarrow: true},
        {field: 'state', label: '상태', type: 'badge'}, {field: 'total', label: '총액', type: 'money', sortable: true},
      ],
      rows: at('/rows'), groups: at('/groups'), openGroups: at('/query/open'), totals: at('/totals'),
      selectable: true, selection: at('/selection'), bulkActions: ['bulk_confirm'],
      sort: at('/query/sort'), offset: at('/query/offset'), limit: 40, total: at('/total'),
      emptyText: '조건에 맞는 주문이 없습니다. 조건을 줄이거나 새 견적을 만드십시오.', emptyAction: 'create',
      onOpen: event('list.open', {list: 'sale.order'}), onQuery: event('list.query', listContext('sale.order'))},
    {id: 'bulk_confirm', component: 'ActionButton', label: '주문 확정', icon: 'check', variant: 'primary',
      action: event('record.action', {model: 'sale.order', action: 'confirm', ids: at('/selection')})},
    {id: 'create', component: 'ActionButton', label: '새 견적', icon: 'plus', action: event('form.new', {model: 'sale.order'})},
  ], {
    total: 3, totals: {total: '₩7,535,000'}, selection: [],
    query: {q: '', facets: [], group: '', sort: 'date desc', offset: 0, open: [], view: 'table'},
    rows: [
      {id: '12', cells: {name: 'S00012', partner: '누리테크', date: '2026-12-22', state: {text: '주문', tone: 'good'}, total: '₩3,630,000'}},
      {id: '11', cells: {name: 'S00011', partner: '한빛상사', date: '2026-12-19', state: {text: '견적', tone: 'neutral'}, total: '₩1,980,000'}},
      {id: '9', cells: {name: 'S00009', partner: '가온건설', date: '2026-12-11', state: {text: '기한 지남', tone: 'bad'}, total: '₩1,925,000'}, tone: 'bad'},
    ],
  }),

  Board: main([{
    id: 'root', component: 'Board', '@accessibility': {label: '기회 단계'}, columns: at('/columns'), canMove: true, emptyText: '기회 없음',
    onOpen: event('list.open', {list: 'crm.lead'}), onMove: event('board.move', {list: 'crm.lead'}),
  }], {
    columns: [
      {id: '1', label: '신규', count: 2, total: '₩5,400,000', cards: [
        {id: '34', title: '사무 가구 일괄 교체', sub: '한빛상사', amount: '₩4,200,000', note: '김서연, 1월 10일 마감', badges: [{text: '높음', tone: 'warn'}]},
        {id: '35', title: '회의실 의자 문의', sub: '바른식품', amount: '₩1,200,000', note: '박지훈'},
      ]},
      {id: '2', label: '검토', count: 1, total: '₩9,800,000', cards: [
        {id: '33', title: '연구동 실험대', sub: '가온건설', amount: '₩9,800,000', note: '김서연'},
      ]},
      {id: '3', label: '수주', count: 0, cards: []},
    ],
  }),

  Section: main([
    {id: 'root', component: 'Section', title: '거래 조건', columns: 3, children: ['f_terms', 'f_list', 'f_tax']},
    {id: 'f_terms', component: 'Field', label: '지급 조건', value: '30일 이내'},
    {id: 'f_list', component: 'Field', label: '가격표', value: '도매가 (KRW)'},
    {id: 'f_tax', component: 'Field', label: '과세 구분', value: '일반 과세'},
  ], {}),

  Split: main([
    {id: 'root', component: 'Split', main: 'body', side: 'log'},
    {id: 'body', component: 'Section', title: '배송', columns: 2, children: ['f_addr', 'f_wh']},
    {id: 'f_addr', component: 'Field', label: '배송지', value: '경기도 성남시 분당구 판교로 256, 3층', wide: true},
    {id: 'f_wh', component: 'Field', label: '출고 창고', value: '본사 창고'},
    {id: 'log', component: 'Timeline', entries: at('/log')},
  ], {log: [{id: '1', kind: 'system', at: '12월 22일 10:02', text: '문서를 만들었습니다.'}]}),

  Field: main([
    {id: 'root', component: 'Section', columns: 2, children: ['partner', 'amount', 'tags', 'orders', 'memo']},
    {id: 'partner', component: 'Field', label: '고객', value: at('/doc/partner'), location: 'form/res.partner/9'},
    {id: 'amount', component: 'Field', label: '미수금', value: at('/doc/due'), kind: 'number'},
    {id: 'tags', component: 'Field', label: '상태', tags: at('/doc/tags')},
    {id: 'orders', component: 'Field', label: '주문', records: at('/doc/orders')},
    {id: 'memo', component: 'Field', label: '메모', value: at('/doc/memo'), kind: 'multiline', wide: true},
  ], {doc: {
    partner: '누리테크', due: '₩1,210,000', tags: [{text: '거래 중', tone: 'info'}],
    orders: [{label: 'S00012', location: 'form/sale.order/12'}, {label: 'S00009', location: ''}],
    memo: '하차 지점은 후문입니다.\n도착 30분 전에 전화해 주십시오.',
  }}),

  InputField: main([
    {id: 'root', component: 'Section', columns: 2, children: ['date', 'terms', 'discount', 'memo']},
    {id: 'date', component: 'InputField', label: '주문일', kind: 'date', value: at('/draft/date_order'), required: true, error: at('/errors/date_order'),
      onChange: event('form.change', {model: 'sale.order', id: '12', field: 'date_order'})},
    {id: 'terms', component: 'InputField', label: '지급 조건', kind: 'select', value: at('/draft/payment_term_id'), options: at('/options/payment_term_id')},
    {id: 'discount', component: 'InputField', label: '할인율', kind: 'number', digits: 2, suffix: '%', value: at('/draft/discount'), error: at('/errors/discount'),
      onChange: event('form.change', {model: 'sale.order', id: '12', field: 'discount'})},
    {id: 'memo', component: 'InputField', label: '메모', kind: 'multiline', value: at('/draft/note'), wide: true, placeholder: '배송 기사에게 전할 말'},
  ], {
    draft: {date_order: '2026-12-22', payment_term_id: '2', discount: '120', note: ''},
    errors: {discount: '할인율은 0에서 100 사이여야 합니다.'},
    options: {payment_term_id: [{value: '1', label: '즉시'}, {value: '2', label: '30일 이내'}]},
    ui: {dirty: false},
  }, {sendDataModel: true}),

  RecordPicker: main([
    {id: 'root', component: 'Section', columns: 2, children: ['partner', 'tags']},
    {id: 'partner', component: 'RecordPicker', label: '고객', source: 'sale.order/partner_id', value: at('/draft/partner_id'), required: true,
      error: at('/errors/partner_id'), placeholder: '이름이나 사업자번호', onChange: event('form.change', {model: 'sale.order', id: '12', field: 'partner_id'})},
    {id: 'tags', component: 'RecordPicker', label: '태그', source: 'sale.order/tag_ids', multiple: true, value: at('/draft/tag_ids')},
  ], {
    draft: {partner_id: {id: '9', label: '누리테크'}, tag_ids: [{id: '2', label: '우수 고객'}]}, errors: {}, ui: {dirty: false},
  }, {sendDataModel: true}),

  LineItems: main([{
    id: 'root', component: 'LineItems', '@accessibility': {label: '품목'},
    columns: [
      {field: 'product_id', label: '상품', kind: 'record', source: 'sale.order.line/product_id', width: 'wide', required: true},
      {field: 'name', label: '설명', width: 'wide'}, {field: 'qty', label: '수량', kind: 'number', digits: 2, width: 'narrow'},
      {field: 'price', label: '단가', kind: 'money', digits: 0}, {field: 'tax_ids', label: '세금', kind: 'records', source: 'sale.order.line/tax_ids'},
      {field: 'subtotal', label: '공급가액', kind: 'money', readonly: true},
    ],
    lines: at('/draft/line_ids'), titleField: 'name', sections: true, emptyText: '품목이 없습니다. 상품을 추가하십시오.', error: at('/errors/line_ids'),
    newLine: {product_id: {id: '', label: ''}, name: '', qty: '1', price: '0', tax_ids: [{id: '1', label: '부가세 10%'}], subtotal: '0'},
    onChange: event('form.change', {model: 'sale.order', id: '12'}),
  }], {
    errors: {}, ui: {dirty: false},
    draft: {line_ids: [
      {id: '101', kind: 'section', cells: {name: '1층 물류 구역'}},
      {id: '102', kind: 'item', cells: {product_id: {id: '41', label: '중량 선반 1800'}, name: '4단, 단당 300kg', qty: '12', price: '250000', tax_ids: [{id: '1', label: '부가세 10%'}], subtotal: '3000000'}},
      {id: '103', kind: 'item', cells: {product_id: {id: '44', label: '설치 작업'}, name: '야간 작업 포함', qty: '1', price: '300000', tax_ids: [{id: '1', label: '부가세 10%'}], subtotal: '300000'}},
      {id: '104', kind: 'note', cells: {name: '기존 선반은 고객이 직접 치웁니다.'}},
    ]},
  }, {sendDataModel: true}),

  Totals: main([{id: 'root', component: 'Totals', rows: at('/totals')}], {totals: [
    {label: '공급가액', value: '₩3,300,000'}, {label: '부가세 10%', value: '₩330,000'},
    {label: '총액', value: '₩3,630,000', kind: 'total'}, {label: '남은 금액', value: '₩3,630,000', kind: 'due'},
  ]}),

  Chart: main([{
    id: 'root', component: 'Chart', kind: 'bar', title: '월별 매출', note: '최근 6개월, 공급가액 기준', data: at('/chart'),
    onSelect: event('list.query', {list: 'sale.order', by: 'month'}),
  }], {chart: {
    categories: [{id: '2026-07', label: '7월'}, {id: '2026-08', label: '8월'}, {id: '2026-09', label: '9월'}, {id: '2026-10', label: '10월'}, {id: '2026-11', label: '11월'}, {id: '2026-12', label: '12월'}],
    series: [{id: 'sale', label: '매출', points: ['18400000', '15200000', '22100000', '24800000', '21300000', '27550000'],
      texts: ['₩18,400,000', '₩15,200,000', '₩22,100,000', '₩24,800,000', '₩21,300,000', '₩27,550,000']}],
  }}),

  Gantt: main([{
    id: 'root', component: 'Gantt', data: at('/gantt'), emptyText: '일정이 없습니다.', onOpen: event('list.open', {list: 'job.element'}),
  }], {gantt: {
    from: '2026-11-30', until: '2027-02-14', today: '2026-12-24',
    rows: [
      {id: '1', label: '설계', group: '포장 설비 납품', start: '2026-12-01', end: '2026-12-11', percent: '100', text: '12월 1일 ~ 12월 11일 · 11일 · 100%'},
      {id: '2', label: '제작', group: '포장 설비 납품', start: '2026-12-12', end: '2027-01-15', percent: '35', sum: true, text: '12월 12일 ~ 1월 15일 · 35일 · 35%'},
      {id: '3', label: '자재', group: '포장 설비 납품', depth: 1, start: '2026-12-12', end: '2026-12-22', percent: '60', tone: 'bad', badge: '늦음', after: ['1'], text: '12월 12일 ~ 12월 22일 · 11일 · 60%'},
      {id: '4', label: '제작 외주', group: '포장 설비 납품', depth: 1, start: '2026-12-25', end: '2027-01-15', percent: '0', after: ['3'], text: '12월 25일 ~ 1월 15일 · 22일 · 0%'},
      {id: '5', label: '설치', group: '포장 설비 납품', start: '2027-01-20', end: '2027-02-05', percent: '0', fixed: true, after: ['4'], text: '1월 20일 ~ 2월 5일 · 17일 · 0%'},
      {id: '6', label: '경비', group: '포장 설비 납품', text: '날짜 없음'},
    ],
  }}),

  Calendar: main([{
    id: 'root', component: 'Calendar', data: at('/calendar'), emptyText: '작업이 없습니다.', canMove: true,
    onOpen: event('list.open', {list: 'project.task'}), onMove: event('days.move', {list: 'project.task'}),
  }], {calendar: {
    today: '2026-12-24', label: '마감일',
    rows: [
      {id: '1', label: '도면 검토', day: '2026-12-22', note: '김서연', badges: [{text: '완료', tone: 'neutral'}], locked: true},
      {id: '2', label: '자재 발주', day: '2026-12-24', note: '박지훈', badges: [{text: '진행 중', tone: 'neutral'}]},
      {id: '3', label: '용접 지그 제작', day: '2026-12-24', note: '이도윤', badges: [{text: '예정', tone: 'neutral'}], tone: 'bad'},
      {id: '4', label: '시운전 준비', day: '2026-12-31', note: '김서연', badges: [{text: '예정', tone: 'neutral'}]},
      {id: '5', label: '설치', day: '2027-01-20', note: '박지훈', badges: [{text: '예정', tone: 'neutral'}]},
      {id: '6', label: '교육 자료', note: '이도윤', badges: [{text: '예정', tone: 'neutral'}]},
    ],
  }}),

  WorkQueue: main([{
    id: 'root', component: 'WorkQueue', title: '확정할 견적', count: at('/quotes/count'), items: at('/quotes/items'), location: 'list/sale.quote',
    emptyText: '확정할 견적이 없습니다.', onAction: event('record.action', {model: 'sale.order'}),
  }], {quotes: {count: 4, items: [
    {id: '11', title: 'S00011', sub: '한빛상사', amount: '₩1,980,000', due: {text: '내일 만료', tone: 'warn'}, location: 'form/sale.order/11', action: {id: 'confirm', label: '확정'}},
    {id: '13', title: 'S00013', sub: '바른식품', amount: '₩640,000', due: {text: '12일 남음'}, location: 'form/sale.order/13', action: {id: 'confirm', label: '확정'}},
  ]}}),

  StatTile: main([
    {id: 'root', component: 'Section', columns: 2, children: ['sales', 'due']},
    {id: 'sales', component: 'StatTile', label: '이번 달 매출', value: at('/sales'), note: '지난달보다 29% 많음', tone: 'good', trend: at('/trend'), location: 'report/sales'},
    {id: 'due', component: 'StatTile', label: '지난 미수금', value: at('/due'), note: '3건, 가장 오래된 것 41일', tone: 'bad', location: 'list/account.move?facets=overdue'},
  ], {sales: '₩27,550,000', due: '₩4,120,000', trend: ['184', '152', '221', '248', '213', '275.5']}),

  Timeline: main([{id: 'root', component: 'Timeline', entries: at('/log'), onPost: event('log.post', {model: 'sale.order', id: '12'}), onSettle: event('message.settle', {here: 'form/sale.order/12'})}], {log: [
    {id: 'm2', kind: 'sent', author: '박지훈', at: '오늘 10:20', other: 'lee@example.com', subject: '견적을 드립니다', text: '납기를 하루 당겼습니다.\n확인 부탁드립니다.', state: {text: '갔는지 모름', tone: 'warn'}, reason: '연결이 끊겼습니다.', undecided: true},
    {id: 'm3', kind: 'received', author: '메일', at: '오늘 10:31', other: 'lee@example.com', subject: 'Re: 견적을 드립니다', text: '계좌가 바뀌었습니다. 새 계좌로 보내 주십시오.', state: {text: '확인할 답장', tone: 'warn'}, reason: '보낸 사람이 정말 이 주소인지 메일 서버가 확인하지 못했습니다.', held: true},
    {id: 'm1', kind: 'received', author: '메일', at: '오늘 09:55', other: 'lee@example.com', subject: '납기 문의', text: '하루 일찍 받을 수 있습니까?'},
    {id: '3', kind: 'note', author: '박지훈', at: '오늘 09:40', text: '고객이 납기를 하루 당겨 달라고 합니다.'},
    {id: '2', kind: 'change', author: '김서연', at: '12월 22일 14:05', changes: [{label: '상태', from: '견적', to: '주문'}, {label: '총액', from: '₩3,300,000', to: '₩3,630,000'}]},
    {id: '1', kind: 'system', at: '12월 22일 10:02', text: '기회 "물류센터 선반 교체"에서 만들었습니다.'},
  ]}),

  Followers: main([{id: 'root', component: 'Followers', following: at('/follow/on'), names: at('/follow/names'), onToggle: event('follow.set', {here: 'form/sale.order/12'})}], {follow: {on: true, names: '김서연, 박지훈'}}),

  Drafts: main([{id: 'root', component: 'Drafts', entries: at('/drafts'), goes: '비고, 바깥 대화의 글 5건까지', onAsk: event('draft.ask', {here: 'form/sale.order/12'}), onDrop: event('draft.drop', {here: 'form/sale.order/12'})}], {drafts: [
    {id: '3', ask: '답장을 써 줘', at: '12월 23일 09:10', state: {text: '기다리는 중', tone: 'info'}},
    {id: '2', ask: '마지막 메일을 세 줄로 줄여 줘', at: '12월 23일 09:02', text: '납기를 하루 당겨 달라고 합니다.\n수량은 그대로입니다.\n금요일까지 답을 바랍니다.', basis: '비고, 바깥 대화 2건'},
    {id: '1', ask: '영어로 옮겨 줘', at: '12월 22일 17:40', state: {text: '못 씀', tone: 'bad'}, reason: 'AI가 쓰지 않겠다고 했습니다.'},
  ]}),

  Todos: main([{id: 'root', component: 'Todos', entries: at('/todos'), onNew: event('todo.new', {here: 'form/sale.order/12'}), onClose: event('todo.close', {here: 'form/sale.order/12'})}], {todos: [
    {id: '4', text: '납기를 하루 당길 수 있는지 창고에 묻기', who: '박지훈 · 맡긴 사람 김서연', due: {text: '1일 지남', tone: 'bad'}, mayFinish: true, mayDrop: true},
    {id: '5', text: '계약서 원본 받기', who: '김서연', due: {text: '3일 남음', tone: 'neutral'}, mayFinish: true},
    {id: '6', text: '신용 한도 확인', who: '이도윤 · 맡긴 사람 김서연', due: {text: '내일', tone: 'neutral'}},
    {id: '2', text: '견적 조건 정리', who: '김서연', over: '2026년 12월 22일 14:05 김서연 끝냄'},
  ]}),

  Badge: main([
    {id: 'root', component: 'Row', align: 'center', children: ['b1', 'b2', 'b3', 'b4', 'b5']},
    {id: 'b1', component: 'Badge', text: '견적', tone: 'neutral'}, {id: 'b2', component: 'Badge', text: '진행 중', tone: 'info'},
    {id: 'b3', component: 'Badge', text: '완료', tone: 'good'}, {id: 'b4', component: 'Badge', text: '대기', tone: 'warn'},
    {id: 'b5', component: 'Badge', text: '기한 지남', tone: 'bad'},
  ], {}),

  Notice: main([
    {id: 'root', component: 'Notice', tone: at('/notice/tone'), title: at('/notice/title'), text: at('/notice/text'), actions: ['renew']},
    {id: 'renew', component: 'ActionButton', label: '유효기간 늘리기', action: event('record.action', {model: 'sale.order', id: '11', action: 'extend'})},
  ], {notice: {tone: 'warn', title: '유효기간이 지난 견적입니다', text: '12월 20일에 만료되었습니다. 확정하기 전에 고객에게 가격을 다시 확인하십시오.'}}),

  ActionBar: main([
    {id: 'root', component: 'Column', children: ['note', 'bar']},
    {id: 'note', component: 'InputField', label: '메모', value: at('/draft/note')},
    {id: 'bar', component: 'ActionBar', text: '저장하지 않은 변경이 있습니다.', visible: at('/ui/dirty'), children: ['discard', 'save']},
    {id: 'discard', component: 'ActionButton', label: '되돌리기', action: event('form.discard', {model: 'sale.order', id: '12'})},
    {id: 'save', component: 'ActionButton', label: '저장', variant: 'primary', action: event('form.save', {model: 'sale.order', id: '12', write_seq: '88'})},
  ], {draft: {note: '후문 하차'}, ui: {dirty: true}}, {sendDataModel: true}),

  ActionButton: main([
    {id: 'root', component: 'Row', align: 'center', children: ['confirm', 'print', 'invoice', 'cancel', 'more']},
    {id: 'confirm', component: 'ActionButton', label: '주문 확정', icon: 'check', variant: 'primary', action: event('record.action', {model: 'sale.order', id: '11', action: 'confirm'})},
    {id: 'print', component: 'ActionButton', label: '복제', icon: 'copy', action: event('record.action', {model: 'sale.order', id: '11', action: 'duplicate'})},
    {id: 'invoice', component: 'ActionButton', label: '청구서 만들기', disabled: true, reason: '출고한 수량이 없습니다.', action: event('record.action', {model: 'sale.order', id: '11', action: 'create_invoice'})},
    {id: 'cancel', component: 'ActionButton', label: '취소', variant: 'danger', confirm: '견적 S00011을 취소합니다.', action: event('record.action', {model: 'sale.order', id: '11', action: 'cancel'})},
    {id: 'more', component: 'ActionButton', label: '보관', variant: 'quiet', action: event('record.action', {model: 'sale.order', id: '11', action: 'archive'})},
  ], {}),

  Dialog: create('dialog', [
    {id: 'root', component: 'Dialog', title: '모자란 수량을 어떻게 할까요?', note: '12개 중 8개만 출고했습니다.', child: 'body', actions: ['drop', 'keep'], onClose: event('dialog.close')},
    {id: 'body', component: 'InputField', label: '남은 4개의 출고 예정일', kind: 'date', value: at('/input/date')},
    {id: 'drop', component: 'ActionButton', label: '남은 수량 취소', action: event('dialog.submit', {dialog: 'backorder', choice: 'drop'})},
    {id: 'keep', component: 'ActionButton', label: '나중에 출고', variant: 'primary', action: event('dialog.submit', {dialog: 'backorder', choice: 'keep'})},
  ], {input: {date: '2026-12-29'}}, {sendDataModel: true}),
};

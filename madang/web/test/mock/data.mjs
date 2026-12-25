// Invented records for the mock server. Whole won amounts, so plain numbers are exact here.
export const won = n => `₩${Math.round(n).toLocaleString('en-US')}`;
export const PARTNERS = ['누리테크', '한빛상사', '가온건설', '바른식품', '새솔디자인', '주식회사 대한민국산업용자동화설비종합유통 부산지점', '온누리병원', '푸른숲학교'];
const OWNERS = ['김서연', '박지훈', '이도윤'];
export const PRODUCTS = [
  {id: '41', label: '중량 선반 1800', detail: 'SH-1800', price: 250000}, {id: '42', label: '중량 선반 2400', detail: 'SH-2400', price: 310000},
  {id: '43', label: '작업대 1500', detail: 'WB-1500', price: 180000}, {id: '44', label: '설치 작업', detail: 'SV-01', price: 300000},
  {id: '45', label: '알루미늄 경량 접이식 이동 작업대 1500 (바퀴 잠금장치 포함)', detail: 'WB-1500F', price: 224000},
  {id: '46', label: '회의용 의자', detail: 'CH-20', price: 64000}, {id: '47', label: '회의용 탁자', detail: 'TB-18', price: 240000},
];
export const TAXES = [{id: '1', label: '부가세 10%', rate: 10}, {id: '2', label: '영세율', rate: 0}];
export const STATES = {
  quote: {text: '견적', tone: 'neutral'}, order: {text: '주문 확정', tone: 'good'}, late: {text: '기한 지남', tone: 'bad'}, cancel: {text: '취소', tone: 'neutral'},
};
const ref = r => ({id: r.id, label: r.label});
const line = (id, product, qty, name = '') => {
  const p = PRODUCTS.find(x => x.id === product);
  return {id, kind: 'item', cells: {product_id: ref(p), name, qty: String(qty), price: String(p.price), tax_ids: [ref(TAXES[0])], subtotal: String(qty * p.price)}};
};

export function freshData() {
  const orders = Array.from({length: 57}, (_, i) => {
    const id = i + 1;
    const state = id === 9 ? 'late' : id % 3 === 0 ? 'quote' : id % 17 === 0 ? 'cancel' : 'order';
    return {
      id: String(id), name: `S${String(id).padStart(5, '0')}`, partner: PARTNERS[(id * 5) % PARTNERS.length], owner: OWNERS[id % 3], state,
      date: `2026-${id < 20 ? '10' : id < 40 ? '11' : '12'}-${String((id % 20) + 1).padStart(2, '0')}`, seq: 1, discount: '', note: '',
      lines: [line(`${id}01`, PRODUCTS[id % 7].id, (id % 9) + 1), line(`${id}02`, PRODUCTS[(id + 3) % 7].id, (id % 4) + 1)],
    };
  });
  Object.assign(orders[11], {
    partner: '누리테크', owner: '김서연', state: 'quote', date: '2026-12-22', note: '하차 지점은 후문입니다.\n도착 30분 전에 전화해 주십시오.',
    lines: [
      {id: '1201', kind: 'section', cells: {name: '1층 물류 구역'}}, line('1202', '41', 12, '4단, 단당 300kg'), line('1203', '44', 1, '야간 작업 포함'),
      {id: '1204', kind: 'note', cells: {name: '기존 선반은 고객이 직접 치웁니다.'}},
    ],
  });
  const leads = [
    ['31', '물류센터 선반 교체', '누리테크', 3600000, 'proposal', '12월 30일 마감'], ['32', '사무실 이전 가구', '한빛상사', 12400000, 'proposal', '1월 8일 마감'],
    ['33', '연구동 실험대', '가온건설', 9800000, 'qualified', '1월 15일 마감'], ['34', '사무 가구 일괄 교체', '바른식품', 4200000, 'new', '1월 10일 마감'],
    ['35', '회의실 의자 문의', '새솔디자인', 1200000, 'new', ''], ['36', '전국 지점 창고 표준화 1차 사업 제안 요청서 검토', PARTNERS[5], 86000000, 'new', '2월 2일 마감'],
    ['37', '도서관 서가', '푸른숲학교', 7300000, 'qualified', ''], ['38', '진료실 수납장', '온누리병원', 2900000, 'won', ''],
  ].map(([id, title, partner, amount, stage, due]) => ({id, title, partner, amount, stage, due, owner: OWNERS[Number(id) % 3]}));
  return {orders, leads, log: [
    {id: '3', kind: 'note', author: '박지훈', at: '오늘 09:40', text: '고객이 납기를 하루 당겨 달라고 합니다.'},
    {id: '2', kind: 'change', author: '김서연', at: '12월 22일 14:05', changes: [{label: '담당', from: '', to: '김서연'}, {label: '총액', from: '₩3,300,000', to: '₩3,630,000'}]},
    {id: '1', kind: 'system', at: '12월 22일 10:02', text: '기회 “물류센터 선반 교체”에서 만들었습니다.'},
  ]};
}

const DECIMAL = /^-?\d+(\.\d+)?$/;
/** Recomputes a draft as the real server would, and lists what is wrong with it. */
export function compute(draft) {
  const errors = {};
  let net = 0;
  let tax = 0;
  const lines = draft.line_ids.map(l => {
    if (l.kind !== 'item') return {id: l.id, kind: l.kind, cells: {name: l.cells.name ?? ''}};
    const cells = {...l.cells};
    const wrong = {};
    const product = PRODUCTS.find(p => p.id === cells.product_id?.id);
    if (!product) wrong.product_id = '상품을 고르십시오.';
    for (const f of ['qty', 'price']) if (!DECIMAL.test(cells[f] ?? '')) wrong[f] = '숫자를 입력하십시오.';
    const amount = wrong.qty || wrong.price ? 0 : Number(cells.qty) * Number(cells.price);
    cells.subtotal = String(Math.round(amount));
    net += amount;
    tax += amount * (cells.tax_ids ?? []).reduce((r, t) => r + (TAXES.find(x => x.id === t.id)?.rate ?? 0), 0) / 100;
    return {id: l.id, kind: 'item', cells, ...(Object.keys(wrong).length && {errors: wrong})};
  });
  if (!draft.partner_id?.id) errors.partner_id = '고객을 고르십시오.';
  if (draft.discount && !DECIMAL.test(draft.discount)) errors.discount = '숫자를 입력하십시오.';
  else if (Number(draft.discount) > 100) errors.discount = '할인율은 0에서 100 사이여야 합니다.';
  const factor = errors.discount ? 1 : 1 - Number(draft.discount || 0) / 100;
  const totals = [
    {label: '공급가액', value: won(net * factor)}, {label: '부가세', value: won(tax * factor)}, {label: '총액', value: won((net + tax) * factor), kind: 'total'},
  ];
  const valid = !Object.keys(errors).length && lines.every(l => !l.errors);
  return {lines, totals, errors, valid, total: (net + tax) * factor};
}

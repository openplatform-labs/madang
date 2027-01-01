// Component states beyond the examples: empty, failed, long text, many rows. Shown at #/gallery/<name>.
import {EXAMPLES} from './examples.mjs';

const LONG = '주식회사 대한민국산업용자동화설비종합유통 부산지점 물류운영본부 자재관리팀';

/** A copy of an example with other data and other root properties. */
function vary(name, data = {}, root = {}) {
  const message = structuredClone(EXAMPLES[name]);
  const surface = message.createSurface;
  Object.assign(surface.dataModel, data);
  Object.assign(surface.components[0], root);
  return message;
}

/** Names that have no room side by side below a plot. */
export const EXAMPLE_NAMES = [
  '[PCK-LBL-100150] 감열 라벨 100×150mm 500매', LONG, '중량 선반 1800', '[SRV-INST] 현장 설치와 시운전 (야간)', 'A4 복사용지 80g', '(비어 있음)',
].map((label, i) => ({id: `p${i}`, label}));
const amounts = values => ({points: values.map(String), texts: values.map(v => `₩${v.toLocaleString('en-US')}`)});

/** An empty example must not leave components without a parent. */
const table = EXAMPLES.DataTable.createSurface.dataModel;
const GROUPS = [
  {key: '누리테크', label: '누리테크', count: 2, totals: {total: '₩5,610,000'}, rows: table.rows.slice(0, 2)},
  {key: LONG, label: LONG, count: 14, totals: {total: '₩128,400,000'}},
];
const months = Array.from({length: 24}, (_, i) => ({id: `m${i}`, label: `${(i % 12) + 1}월`}));
const wave = f => months.map((_, i) => String(Math.round(1e7 + 6e6 * Math.sin(i / f) - (i % 5) * 4e5)));

const thousand = make => Array.from({length: 1000}, (_, i) => ({id: String(i + 1), label: `작업 ${i + 1}`,
  ...make(n => new Date(Date.UTC(2026, 0, 1 + n)).toISOString().slice(0, 10), i)}));

export const VARIANTS = {
  DataTableEmpty: vary('DataTable', {rows: [], total: 0}),
  DataTableGrouped: vary('DataTable', {rows: [], groups: GROUPS, total: 16, query: {...table.query, group: 'partner', open: ['누리테크']}}),
  DataTableLong: vary('DataTable', {
    selection: ['a1', 'a2'], total: 240,
    rows: Array.from({length: 12}, (_, i) => ({id: `a${i}`, ...(i === 4 && {tone: 'warn'}), cells: {
      name: `S${String(120 + i).padStart(5, '0')}`, partner: i % 3 ? '한빛상사' : LONG, date: '2026-12-22', state: {text: i % 4 ? '주문 확정' : '부분 출고 후 대기', tone: i % 4 ? 'good' : 'warn'}, total: `₩${(1234567 * (i + 1) ** 2).toLocaleString('en-US')}`,
    }})),
  }),
  LineItemsErrors: (() => {
    const message = vary('LineItems');
    const {draft, errors} = message.createSurface.dataModel;
    draft.line_ids[1].errors = {qty: '재고 8개보다 많습니다.'};
    draft.line_ids[2].cells.product_id = {id: '', label: ''};
    draft.line_ids[2].errors = {product_id: '상품을 고르십시오.'};
    draft.line_ids[1].cells.name = `${LONG} 납품용, 4단, 단당 300kg, 무광 회색 도장, 모서리 보호대 포함`;
    errors.line_ids = '고칠 줄이 있습니다.';
    return message;
  })(),
  LineItemsEmpty: vary('LineItems', {draft: {line_ids: []}}),
  LineItemsReadonly: vary('LineItems', {}, {readonly: true}),
  BoardLong: (() => {
    const message = vary('Board');
    const {columns} = message.createSurface.dataModel;
    columns[0].cards[0].title = `${LONG} 사무 가구 일괄 교체`;
    columns[1].cards[0].locked = true;
    columns.push({id: '4', label: '실주', count: 12, folded: true, cards: []});
    columns[0].count = 9;
    columns[0].location = 'list/crm.lead';
    return message;
  })(),
  ChartLine: vary('Chart', {chart: {categories: months, series: [
    {id: 'a', label: '매출', points: wave(3), texts: wave(3).map(v => `₩${Number(v).toLocaleString('en-US')}`)},
    {id: 'b', label: '매입', points: wave(5), texts: wave(5).map(v => `₩${Number(v).toLocaleString('en-US')}`)},
  ]}}, {kind: 'line', title: '매출과 매입', note: '최근 24개월'}),
  ChartNegative: vary('Chart', {chart: {categories: months.slice(0, 6), series: [
    {id: 'a', label: '영업이익', points: ['4200000', '-1800000', '900000', '3100000', '-600000', '5200000'], texts: ['₩4,200,000', '-₩1,800,000', '₩900,000', '₩3,100,000', '-₩600,000', '₩5,200,000']},
    {id: 'b', label: '당기순이익', points: ['3100000', '-2400000', '400000', '2500000', '-900000', '4300000'], texts: ['₩3,100,000', '-₩2,400,000', '₩400,000', '₩2,500,000', '-₩900,000', '₩4,300,000']},
  ]}}, {title: '손익'}),
  ChartDonut: vary('Chart', {chart: {categories: ['선반', '작업대', '의자', '탁자', '설치', '기타'].map((label, i) => ({id: String(i), label})), series: [
    {id: 'a', label: '매출', points: ['48', '22', '14', '9', '5', '2'].map(v => `${v}00000`), texts: ['48', '22', '14', '9', '5', '2'].map(v => `₩${v}00,000`.replace(/(\d)00,000/, '$100,000'))},
  ]}}, {kind: 'donut', title: '상품군별 매출'}),
  ChartNames: vary('Chart', {chart: {categories: EXAMPLE_NAMES, series: [{id: 'a', label: '매출', ...amounts([18400000, 15200000, 9100000, 0, 2130000, 640000])}]}}, {title: '상품별 매출'}),
  ChartNamesGrouped: vary('Chart', {chart: {categories: EXAMPLE_NAMES, series: [
    {id: 'a', label: '매출', ...amounts([18400000, 15200000, 9100000, 0, 2130000, 640000])}, {id: 'b', label: '이익', ...amounts([3400000, -1200000, 2100000, 0, 730000, 40000])},
  ]}}, {title: '상품별 매출과 이익'}),
  ChartNamesStacked: vary('Chart', {chart: {categories: EXAMPLE_NAMES, series: ['김서연', '박지훈', '이도윤'].map((label, i) => (
    {id: String(i), label, ...amounts([18400000, 15200000, 9100000, 0, 2130000, 640000].map(v => v / (i + 1) - (v / (i + 1)) % 10))}))}}, {title: '상품별 매출', stacked: true}),
  ChartMonths: vary('Chart', {chart: {categories: [...Array(12).keys()].map(i => ({id: String(i), label: `${i < 4 ? 2025 : 2026}년 ${(i + 8) % 12 + 1}월`})), series: [
    {id: 'a', label: '매출', ...amounts([...Array(12).keys()].map(i => 9000000 + (i * 37 % 11) * 800000))}]}}),
  GanttYear: vary('Gantt', {gantt: {from: '2026-01-05', until: '2027-01-20', today: '2026-06-15', rows: [...Array(60).keys()].map(i => {
    const start = new Date(Date.UTC(2026, 0, 5 + 6 * i)), end = new Date(start.getTime() + 86400000 * 20), day = date => date.toISOString().slice(0, 10);
    return {id: String(i + 1), label: i % 7 ? `작업 ${i + 1}` : LONG, group: i < 30 ? '포장 설비 납품' : LONG, depth: i % 3, start: day(start), end: day(end),
      percent: String(Math.max(0, 100 - i * 4)), ...(i && {after: [String(i)]}), ...(i === 20 && {tone: 'bad', badge: '늦음'}), text: `${day(start)} ~ ${day(end)} · 21일`};
  })}}),
  GanttUndated: vary('Gantt', {gantt: {from: '2026-12-24', until: '2026-12-24', today: '2026-12-24', rows: [
    {id: '1', label: '자재', text: '날짜 없음'}, {id: '2', label: LONG, text: '날짜 없음', after: ['1']}]}}),
  GanttDay: vary('Gantt', {gantt: {from: '2026-12-24', until: '2026-12-24', today: '2026-12-24', rows: [
    {id: '1', label: '시운전', start: '2026-12-24', end: '2026-12-24', percent: '0', fixed: true, text: '2026-12-24 ~ 2026-12-24 · 1일 · 0%'}]}}),
  GanttEmpty: vary('Gantt', {gantt: {from: '2026-12-24', until: '2026-12-24', today: '2026-12-24', rows: []}}),
  GanttMoves: vary('Gantt', {gantt: {from: '2026-12-10', until: '2027-01-10', today: '2026-12-24', startLabel: '시작일', endLabel: '마감일', rows: [
    {id: '1', label: '도면 검토', group: '포장 설비', start: '2026-12-14', end: '2026-12-18', note: '김서연', text: '2026-12-14 ~ 2026-12-18 · 5일'},
    {id: '2', label: '자재 발주', group: '포장 설비', end: '2026-12-24', note: '박지훈', text: '마감일 2026-12-24'},
    {id: '3', label: '남의 작업', group: '다른 설비', start: '2026-12-20', end: '2026-12-22', locked: true, text: '2026-12-20 ~ 2026-12-22 · 3일'},
    {id: '4', label: '교육 자료', group: '다른 설비', note: '이도윤', text: '날짜 없음'},
  ]}}, {aside: true, canMove: true, onMove: {event: {name: 'days.move', context: {list: 'project.task'}}}}),
  GanttThousand: vary('Gantt', {gantt: {from: '2026-01-01', until: '2026-12-31', today: '2026-06-15', rows: thousand((day, i) => ({
    ...(i % 9 && {start: day(i % 340), end: day(i % 340 + 1 + i % 20)}), group: `프로젝트 ${Math.floor(i / 100) + 1}`, note: '김서연 · 진행 중'}))}},
    {aside: true, canMove: true, onMove: {event: {name: 'days.move', context: {list: 'project.task'}}}}),
  CalendarThousand: vary('Calendar', {calendar: {today: '2026-06-15', label: '마감일', rows: thousand((day, i) => ({
    ...(i % 9 && {day: day(150 + i % 60)}), note: '김서연', badges: [{text: '진행 중', tone: 'neutral'}]}))}}),
  CalendarLong: vary('Calendar', {calendar: {today: '2026-12-24', label: '마감일', rows: [
    {id: '1', label: LONG, day: '2026-12-24', note: LONG, badges: [{text: '진행 중', tone: 'neutral'}]}, {id: '2', label: LONG, note: LONG}]}}),
  CalendarUndated: vary('Calendar', {calendar: {today: '2026-12-24', label: '마감일', rows: [{id: '1', label: '교육 자료'}]}}),
  CalendarEmpty: vary('Calendar', {calendar: {today: '2026-12-24', label: '마감일', rows: []}}),
  ChartEmpty: vary('Chart', {chart: {categories: [], series: []}}),
  WorkQueueEmpty: vary('WorkQueue', {quotes: {count: 0, items: []}}),
  WorkQueueLong: vary('WorkQueue', {quotes: {count: 1204, items: [
    {id: '1', title: 'S00011', sub: LONG, amount: '₩1,234,567,890', due: {text: '유효기간 41일 지남', tone: 'bad'}, location: 'form/sale.order/11', action: {id: 'confirm', label: '주문 확정'}},
  ]}}),
  FollowersNone: vary('Followers', {follow: {on: false, names: ''}}),
  FollowersLong: vary('Followers', {follow: {on: false, names: `${LONG}, ${LONG} 외 12명`}}),
  DraftsEmpty: vary('Drafts', {drafts: []}),
  DraftsLong: vary('Drafts', {drafts: [{id: '1', ask: LONG, at: '12월 23일 09:10', text: `${'가'.repeat(400)}\n<img src=x onerror=alert(1)> [누르십시오](https://bad.example) ${LONG}`, basis: LONG}]}),
  TodosEmpty: vary('Todos', {todos: []}),
  TodosLong: vary('Todos', {todos: [{id: '1', text: '가'.repeat(200), who: `${LONG} · 맡긴 사람 ${LONG}`, due: {text: '1,204일 지남', tone: 'bad'}, mayFinish: true, mayDrop: true}]}),
  TimelineEmpty: vary('Timeline', {log: []}),
  TimelineLong: vary('Timeline', {log: [
    {id: 'm1', kind: 'received', author: LONG, at: '오늘 09:55', other: `${'a'.repeat(120)}@example.com`, subject: LONG.repeat(3), text: `${'가나다라'.repeat(80)}\n`.repeat(20)},
  ]}),
  FlowStripDone: vary('FlowStrip', {flow: EXAMPLES.FlowStrip.createSurface.dataModel.flow.map(s => ({...s, status: 'done', docs: s.docs.length ? s.docs : [
    {id: s.id, title: s.id === 'invoice' ? 'INV/2026/00041' : '입금 1월 12일', state: {text: '완료', tone: 'good'}, amount: '₩3,630,000', date: '1월 12일', location: 'home'},
  ]}))}),
  StageTrackLost: vary('StageTrack', {state: 'lost'}),
  LoginCardError: vary('LoginCard', {error: '계정이나 비밀번호가 맞지 않습니다.'}),
};

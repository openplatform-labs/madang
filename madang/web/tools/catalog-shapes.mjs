// Data shapes: JSON Schema for the values the server puts in the data model.
// They become `$defs` of catalog.json, so the wire validator can check bound data as well.
const str = {type: 'string'};
const bool = {type: 'boolean'};
const count = {type: 'integer', minimum: 0};
const list = items => ({type: 'array', items});
const ref = name => ({$ref: `#/$defs/${name}`});
const text = description => ({...str, description});
const obj = (description, properties, required = []) => ({
  type: 'object', description, properties, required, additionalProperties: false,
});

export const STAGE_ICONS = ['today', 'lead', 'sale', 'purchase', 'stock', 'ledger', 'base', 'users', 'sync', 'company', 'module'];
export const ACTION_ICONS = [
  'plus', 'edit', 'copy', 'trash', 'check', 'close', 'refresh', 'lock', 'send', 'archive', 'link', 'truck', 'money', 'undo',
];

export const SHAPES = {
  Tone: {
    type: 'string', enum: ['neutral', 'info', 'good', 'warn', 'bad'],
    description: '상태 색. neutral=흑, info=청, good=녹, warn=황, bad=적. 색만으로 뜻을 전하지 않도록 항상 글자와 함께 쓴다.',
  },
  Decimal: {
    type: 'string', pattern: '^(-?[0-9]+([.][0-9]+)?)?$',
    description: '십진 문자열. 자릿수 구분 쉼표와 통화 기호를 넣지 않는다. 빈 값은 "".',
  },
  Ref: obj('다른 레코드를 가리키는 값. 비어 있으면 {"id":"","label":""}.', {id: str, label: str}, ['id', 'label']),
  Option: obj('선택지.', {
    value: str, label: str,
    tone: {...ref('Tone'), description: '상태인 선택지의 색. 있으면 읽는 표에서 상태 표식으로 보인다.'},
  }, ['value', 'label']),
  BadgeValue: obj('상태 표시.', {text: str, tone: ref('Tone')}, ['text']),
  RailLeaf: obj('레일 단계 아래의 목록 하나.', {
    id: str, label: str, location: text('열 화면의 location.'), count,
  }, ['id', 'label', 'location']),
  RailGroup: obj('레일 단계 아래의 목록 여럿을 접어 두는 묶음. 지금 화면이 든 묶음은 펼쳐져 있고, 나머지는 누르면 펼쳐진다.', {
    id: str, label: str, count: {...count, description: '안에 든 목록의 건수를 더한 것.'}, children: list(ref('RailLeaf')),
  }, ['id', 'label', 'children']),
  RailItem: obj('레일의 업무 단계 하나.', {
    id: str, label: str, icon: {type: 'string', enum: STAGE_ICONS},
    location: text('열 화면의 location.'),
    count: {...count, description: '처리할 건수. 0이거나 없으면 표시하지 않는다.'},
    children: {...list({anyOf: [ref('RailLeaf'), ref('RailGroup')]}), description: '현재 단계일 때만 펼쳐진다.'},
  }, ['id', 'label', 'icon', 'location']),
  ShellNotice: obj('잠깐 떴다 사라지는 알림. id가 바뀔 때마다 새로 표시한다.', {
    id: str, tone: ref('Tone'), text: str,
  }, ['id', 'text']),
  Fact: obj('머리말의 이름과 값.', {
    label: str, value: str, location: text('있으면 링크가 된다.'),
  }, ['label', 'value']),
  Crumb: obj('상위 화면.', {label: str, location: str}, ['label', 'location']),
  Stage: obj('상태 한 단계.', {
    value: str, label: str,
    off: {...bool, description: '정상 흐름 밖의 상태(취소 등). 현재 값일 때만 보인다.'},
  }, ['value', 'label']),
  RelatedItem: obj('문서에 딸린 것 한 종류.', {
    id: str, label: str, count,
  }, ['id', 'label', 'count']),
  FlowDoc: obj('흐름에 놓인 문서 하나.', {
    id: str, title: str, state: ref('BadgeValue'),
    amount: text('표시용 금액.'), date: text('표시용 날짜.'),
    location: text('있으면 링크가 된다.'),
    current: {...bool, description: '지금 보고 있는 문서.'},
  }, ['id', 'title', 'state']),
  FlowStep: obj('흐름의 한 단계. 문서가 없으면 hint를 보여 준다.', {
    id: str, label: str,
    status: {type: 'string', enum: ['done', 'active', 'todo'], description: 'done=끝남, active=진행 중, todo=아직 시작 안 함.'},
    hint: text('문서가 없을 때 보일 말. 예: "출고 후 청구".'),
    docs: list(ref('FlowDoc')),
  }, ['id', 'label', 'status', 'docs']),
  Facet: obj('서버가 정한 조건 하나. 도메인이 아니라 id만 오간다.', {
    id: str, label: str,
    group: text('같은 group의 칩은 가까이 묶여 보인다. OR/AND 해석은 서버가 한다.'),
    count,
  }, ['id', 'label']),
  Column: obj('표의 열.', {
    field: text('row.cells의 key.'), label: str,
    type: {type: 'string', enum: ['text', 'number', 'money', 'date', 'badge', 'check'], default: 'text',
      description: 'number와 money는 오른쪽 정렬과 고정폭 숫자를 쓴다. 값은 모두 서버가 만든 표시용 문자열이다.'},
    sortable: bool,
    hideNarrow: {...bool, description: '좁은 화면에서 숨긴다.'},
    unitOf: text('이 열이 단위인 숫자 열. 휴대전화에서는 그 숫자 바로 뒤에 붙는다.'),
  }, ['field', 'label']),
  Cell: {
    description: 'text/number/money/date 열은 표시용 문자열, check 열은 boolean, badge 열은 BadgeValue 또는 그 배열, 강조할 것이 없으면 문자열.',
    anyOf: [str, bool, ref('BadgeValue'), list(ref('BadgeValue'))],
  },
  TableRow: obj('표의 행.', {
    id: str, cells: {type: 'object', additionalProperties: ref('Cell')},
    tone: {...ref('Tone'), description: '행 전체를 강조할 때만 쓴다. warn, bad는 왼쪽에 표식이 붙고 neutral은 흐려진다.'},
  }, ['id', 'cells']),
  TableGroup: obj('묶음 하나. 펼친 묶음(key가 openGroups에 있음)만 rows를 채운다.', {
    key: str, label: str, count,
    totals: {type: 'object', additionalProperties: str, description: '열 field별 표시용 합계.'},
    rows: list(ref('TableRow')),
  }, ['key', 'label', 'count']),
  TableTotals: {type: 'object', additionalProperties: str, description: '열 field별 표시용 합계. 전체 조건 기준으로 서버가 구한다.'},
  BoardCard: obj('보드의 카드.', {
    id: str, title: str,
    sub: text('둘째 줄. 예: 거래처.'), amount: text('표시용 금액.'), note: text('아래쪽 작은 글자. 예: 담당자, 날짜.'),
    badges: list(ref('BadgeValue')),
    locked: {...bool, description: '이 카드는 옮길 수 없다.'},
  }, ['id', 'title']),
  BoardColumn: obj('보드의 열.', {
    id: str, label: str,
    count: {...count, description: '조건에 맞는 전체 건수. cards 길이보다 클 수 있다.'},
    total: text('표시용 합계.'),
    locked: {...bool, description: '이 열로는 카드를 옮길 수 없다.'},
    folded: {...bool, description: '처음에 접어서 보인다. 펼침은 화면에만 남는 상태다.'},
    location: text('이 열의 전체 목록. count가 cards보다 크면 링크로 보인다.'),
    cards: list(ref('BoardCard')),
  }, ['id', 'label', 'count', 'cards']),
  LineColumn: obj('품목 표의 열.', {
    field: text('line.cells의 key.'), label: str,
    kind: {type: 'string', enum: ['text', 'number', 'money', 'select', 'record', 'records', 'check'], default: 'text',
      description: '값의 모양: text/select=문자열, number/money=Decimal, record=Ref, records=Ref 배열, check=boolean.'},
    width: {type: 'string', enum: ['narrow', 'normal', 'wide'], default: 'normal', description: 'normal은 kind에 맞는 보통 너비.'},
    readonly: bool, required: bool,
    source: text('record, records 열이 recordSearch에 보낼 검색 출처 id.'),
    digits: {type: 'integer', minimum: 0, maximum: 6, description: '입력을 받아들일 최대 소수 자릿수.'},
    options: list(ref('Option')),
    placeholder: text('빈 칸에 흐리게 보일 예.'),
    help: text('열의 설명. 표 아래에 열의 이름과 함께 보인다.'),
    opens: text('읽는 표에서 record의 이름이 여는 form. 예: "form/res.partner". 뒤에 레코드의 id가 붙는다.'),
    screenOnly: bool,
  }, ['field', 'label']),
  LineCell: {
    description: '열 kind에 맞는 값.',
    anyOf: [str, bool, ref('Ref'), list(ref('Ref'))],
  },
  Line: obj('품목 표의 행.', {
    id: text('저장된 행은 서버 id, 화면에서 추가한 행은 "new_"로 시작하는 임시 id.'),
    kind: {type: 'string', enum: ['item', 'section', 'note'], default: 'item'},
    cells: {type: 'object', additionalProperties: ref('LineCell')},
    readonly: {...list(str), description: '이 행에서만 읽기 전용인 field.'},
    fixed: {...bool, description: '지우거나 나눌 수 없는 행.'},
    errors: {type: 'object', additionalProperties: str, description: 'field별 오류 문구.'},
    codes: {...list(str), description: '이 행을 가리키는 바코드와 번호. 표의 아무 칸에서나 찍으면(글자와 Enter) 이 행으로 간다.'},
    single: {...bool, description: '하나뿐인 것(일련번호). codes로 찍으면 빈 수량이 1이 된다.'},
    of: text('나누어서 생긴 행이면 원래 행의 id.'),
  }, ['id', 'cells']),
  TotalRow: obj('합계 한 줄.', {
    label: str, value: text('표시용 금액.'),
    kind: {type: 'string', enum: ['plain', 'total', 'due'], default: 'plain', description: 'total=총액(크게), due=남은 금액(강조).'},
  }, ['label', 'value']),
  ChartData: obj('차트 자료. 모든 series의 points는 categories와 길이가 같다.', {
    categories: list(obj('가로축 항목 또는 도넛 조각.', {id: str, label: str}, ['id', 'label'])),
    series: list(obj('계열.', {
      id: str, label: str,
      points: {...list(ref('Decimal')), description: '도형의 크기를 정하는 값.'},
      texts: {...list(str), description: '사람에게 보일 표시용 값. points와 길이가 같다.'},
    }, ['id', 'label', 'points', 'texts'])),
  }, ['categories', 'series']),
  GanttData: obj('일정표의 자료. 날짜는 YYYY-MM-DD이고, 시작과 끝의 날을 모두 포함한다.', {
    from: text('그릴 첫날.'), until: text('그릴 마지막 날.'), today: text('오늘. 범위 밖이면 선을 그리지 않는다.'),
    rows: list(obj('줄 하나. 보일 차례대로 온다.', {
      id: str, label: str,
      group: text('묶음의 이름. 앞줄과 다르면 제목 줄을 하나 둔다.'),
      depth: {type: 'integer', minimum: 0, description: '들여 쓰는 깊이. 맨 위가 0이다.'},
      start: text('첫날. start와 end 가운데 하나만 있으면 그날 하루이고, 둘 다 없으면 날짜가 없는 줄이다.'), end: text('마지막 날.'),
      percent: {...ref('Decimal'), description: '0부터 100까지의 진척. 없으면 그리지 않는다.'},
      text: text('날짜, 기간, 진척을 사람에게 보일 말로. 예: "12월 1일 ~ 12월 10일 · 10일 · 40%".'),
      tone: {...ref('Tone'), description: 'bad이면 늦었다.'},
      badge: text('막대와 함께 보일 짧은 말. 예: "늦음".'),
      sum: {...bool, description: '아래 줄을 모두 덮는 상위 줄이다.'},
      fixed: {...bool, description: '사람이 정한 날이라 앞의 일이 늦어도 움직이지 않는다.'},
      after: {...list(str), description: '먼저 끝나야 하는 줄의 id. 보이는 rows에 없는 것은 오지 않는다.'},
      note: text('막대 뒤의 짧은 글. 예: 담당자.'),
      locked: {...bool, description: '이 줄은 옮길 수 없다.'},
    }, ['id', 'label'])),
    startLabel: text('첫날의 이름. 예: "시작일".'), endLabel: text('마지막 날의 이름.'),
  }, ['from', 'until', 'today', 'rows']),
  CalendarData: obj('달력의 자료. 날짜는 YYYY-MM-DD다.', {
    today: text('오늘.'), label: text('날짜의 이름. 예: "마감일".'),
    rows: list(ref('CalendarItem')),
  }, ['today', 'label', 'rows']),
  CalendarItem: obj('달력의 항목. 같은 날에서는 온 차례대로 보인다.', {
    id: str, label: str,
    day: text('놓일 날. 없으면 옆에 모은다.'),
    note: text('아래쪽 작은 글자.'),
    badges: list(ref('BadgeValue')),
    tone: {...ref('Tone'), description: '줄의 색. 글로도 알 수 있어야 한다.'},
    locked: {...bool, description: '이 항목은 옮길 수 없다.'},
  }, ['id', 'label']),
  WorkItem: obj('할 일 한 건.', {
    id: str, title: str, sub: str, amount: text('표시용 금액.'),
    due: {...ref('BadgeValue'), description: '기한이나 경과. 예: {"text":"3일 지남","tone":"bad"}.'},
    location: text('제목을 누르면 열 화면.'),
    action: {...obj('바로 실행할 행동.', {id: str, label: str}, ['id', 'label'])},
  }, ['id', 'title', 'location']),
  TimelineEntry: obj('이력 한 건. 최신 것부터 보낸다.', {
    id: str,
    kind: {type: 'string', enum: ['change', 'note', 'system', 'received', 'sent'], description: 'change=값 변경, note=사람이 남긴 내부 메모, system=자동 기록, received=바깥에서 받은 말, sent=바깥으로 보낸 말.'},
    author: str, at: text('표시용 시각.'), text: str,
    changes: list(obj('바뀐 값.', {label: str, from: str, to: str}, ['label', 'from', 'to'])),
    other: text('received, sent일 때 바깥의 상대.'), subject: text('바깥과 나눈 말의 제목.'),
    state: {...ref('BadgeValue'), description: '보낸 말이 어떻게 되었는지.'}, reason: text('그렇게 된 까닭.'),
    undecided: {...bool, description: '갔는지를 이 사람이 정해야 한다. onSettle이 있으면 단추를 보인다.'},
    held: {...bool, description: '정말 상대가 보낸 답장인지를 이 사람이 정해야 한다. onSettle이 있으면 단추를 보인다.'},
  }, ['id', 'kind', 'at']),
  TodoEntry: obj('문서에 붙은 할 일 한 건. 급한 것부터, 끝난 것은 뒤에 온다.', {
    id: str, text: text('할 일.'), who: text('맡은 사람과 맡긴 사람.'),
    due: {...ref('BadgeValue'), description: '기한. 열린 것에만 있다.'},
    over: text('끝난 때와 사람. 비어 있으면 아직 열려 있다.'),
    mayFinish: {...bool, description: '이 사람이 끝낼 수 있다.'}, mayDrop: {...bool, description: '이 사람이 그만둘 수 있다.'},
  }, ['id', 'text', 'who']),
  DraftEntry: obj('AI에 부탁한 초안 한 건. 최신 것부터 보낸다. 부탁한 사람에게만 간다.', {
    id: str, ask: text('부탁한 말.'), at: text('부탁한 때.'),
    text: text('AI가 쓴 글. 글로만 보이고, 안의 주소나 표시를 링크나 그림으로 만들지 않는다. 아직 오지 않았으면 없다.'),
    basis: text('무엇을 보고 썼는지.'),
    state: {...ref('BadgeValue'), description: '글이 없을 때 어디까지 왔는지.'}, reason: text('쓰지 못한 까닭.'),
  }, ['id', 'ask', 'at']),
  RecordHit: obj('recordSearch 결과. detail은 이름만으로 모자랄 때 옆에 보일 말이다.', {id: str, label: str, detail: str}, ['id', 'label']),
  CommandHit: obj('commandSearch 결과.', {
    id: text('command.run에 그대로 돌아올 id.'), label: str, detail: str,
    kind: {type: 'string', enum: ['record', 'go', 'new'], description: 'record=레코드 열기, go=화면 이동, new=새 문서.'},
  }, ['id', 'label', 'kind']),
};

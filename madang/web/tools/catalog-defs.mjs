// Our components, described once. gen-catalog.mjs turns this into src/catalog.json and gen-docs.mjs into docs/CATALOG.md.
import {ACTION_ICONS} from './catalog-shapes.mjs';

const dyn = kind => (doc, opts = {}) => ({kind, doc, ...opts});
const S = dyn('DynamicString');
const N = dyn('DynamicNumber');
const B = dyn('DynamicBoolean');
const L = dyn('DynamicStringList');
const V = (shape, doc, opts = {}) => ({kind: 'DynamicValue', shape, doc, ...opts});
const child = dyn('Child');
const children = dyn('ChildList');
const flag = dyn('static boolean');
const fixed = dyn('static string');
const pick = (values, doc, opts = {}) => ({kind: 'enum', values, doc, ...opts});
const items = (shape, doc, opts = {}) => ({kind: 'static list', shape, doc, ...opts});
/** `event` is the usual action name; `adds` are the context keys the component itself adds. */
const action = (event, doc, adds = {}, opts = {}) => ({kind: 'Action', event, adds, doc, ...opts});

const must = {required: true};
const both = {twoWay: true};
const bothMust = {required: true, twoWay: true};

const wide = flag('Section 안에서 한 줄을 모두 차지한다.');
const screenOnly = flag('화면에만 보이고 종이에는 찍지 않는다. 손님이나 공급처에게 보일 일이 아닌 것에 쓴다.');
const error = S('서버가 보낸 오류 문구. 비어 있거나 path가 없으면 오류가 아니다. `/errors/<field>`에 묶는다.');

export const COMPONENTS = {
  AppShell: {
    doc: '앱의 틀. `shell` surface의 root로만 쓴다. 왼쪽 레일, 명령줄, 사용자 메뉴, 알림을 그린다. 본문은 child가 아니라 `main` surface다.',
    allowedParents: ['Surface'],
    props: {
      company: S('회사 이름.', must),
      user: S('사용자 이름.', must),
      account: S('사용자가 자기 계정을 고치는 화면의 location. 있으면 사용자 메뉴에 나온다.'),
      elsewhere: S('다른 창구의 주소. `http://`나 `https://`로 시작한다. 있으면 사용자 메뉴에 나온다.'),
      elsewhereLabel: S('다른 창구로 가는 링크의 글자. 예: "관리 창구로".'),
      letterhead: S('인쇄한 종이의 머리에 회사 이름과 함께 찍히는 줄들. 예: 사업자등록번호, 주소.'),
      rail: V('RailItem[]', '업무 흐름 순서의 단계 목록.', must),
      active: S('현재 단계 또는 그 아래 목록의 id.'),
      location: S('지금 화면의 location. host가 URL hash와 방문 기록에 반영한다.', must),
      title: S('브라우저 탭 제목.'),
      notice: V('ShellNotice', '잠깐 보일 알림. `Outcome::Notice`를 여기로 보낸다.'),
      onCommand: action('command.run', '명령줄에서 결과를 골랐다. 결과는 `commandSearch` 함수로 받는다.', {id: '고른 CommandHit의 id'}, must),
      onLogout: action('auth.logout', '사용자 메뉴의 로그아웃.', {}, must),
    },
  },
  LoginCard: {
    doc: '로그인 화면. 로그인 전에는 `shell`을 만들지 않고 `main`의 root로 쓴다. 비밀번호는 데이터 모델에 쓰지 않으며 보낸 뒤 지운다.',
    props: {
      company: S('회사 이름.'),
      error: S('로그인 실패 문구.'),
      onLogin: action('auth.login', '로그인 요청.', {login: '입력한 계정', password: '입력한 비밀번호'}, must),
    },
  },
  PageHeader: {
    doc: '화면 머리말. 문서에서는 번호, 상대, 금액, 다음 행동 하나를 강조한다. 목록에서는 제목과 새로 만들기 버튼만 쓴다.',
    props: {
      title: S('제목. 문서 번호나 목록 이름.', must),
      kind: S('문서 종류. 예: "견적".'),
      note: S('제목 아래 한 줄 설명.'),
      badge: V('BadgeValue', '제목 옆 상태.'),
      amount: S('크게 보일 표시용 금액.'),
      amountLabel: S('금액의 이름. 예: "총액".'),
      facts: V('Fact[]', '이름과 값의 나열. 예: 고객, 납기.'),
      crumbs: V('Crumb[]', '상위 화면 링크.'),
      primary: child('다음 행동 하나. ActionButton variant "primary".'),
      actions: children('그 밖의 행동. 좁은 화면에서는 "더 보기" 안에 접힌다.'),
    },
  },
  StageTrack: {
    doc: '문서의 상태 선. 지나온 단계, 현재 단계, 남은 단계를 구분한다.',
    props: {
      stages: V('Stage[]', '순서대로의 상태.', must),
      value: S('현재 상태의 value.', must),
      onSelect: action('record.action', '있으면 단계를 눌러 옮길 수 있다. 기회의 단계 변경에 쓴다.', {value: '누른 단계의 value'}),
    },
  },
  RelatedLine: {
    doc: '문서 머리 아래의 한 줄. 이 문서에 딸린 것이 종류마다 몇 건인지 보이고, 누르면 그것만 든 목록이 열린다. 0건인 것과 볼 수 없는 것은 서버가 뺀다.',
    props: {
      items: V('RelatedItem[]', '종류와 건수.', must),
      onOpen: action('related.open', '하나를 눌렀다.', {id: '누른 RelatedItem의 id'}, must),
    },
  },
  FlowStrip: {
    doc: '문서 흐름. 기회에서 수금까지의 문서를 한 줄로 잇는다. 진행할수록 위쪽 띠의 쪽빛이 짙어진다.',
    props: {
      steps: V('FlowStep[]', '왼쪽부터의 단계. 2~7개.', must),
    },
  },
  FilterBar: {
    doc: '목록 위의 검색, 조건 칩, 묶기, 보기 전환. 바뀐 값을 묶인 path에 쓰고 offset을 0으로 되돌린 다음 onQuery를 보낸다.',
    props: {
      query: S('검색어.', bothMust),
      placeholder: S('검색 입력의 안내 문구.'),
      facets: V('Facet[]', '고를 수 있는 조건.'),
      selected: L('켜진 조건의 id 목록.', both),
      groupOptions: V('Option[]', '묶기 기준.'),
      groupBy: S('현재 묶기 기준. 없으면 "".', both),
      offset: N('조건이 바뀌면 0으로 쓴다. DataTable의 offset과 같은 path에 묶는다.', both),
      views: {kind: 'static enum list', values: ['table', 'board', 'chart', 'gantt', 'calendar'], doc: '전환할 수 있는 보기. 둘 이상일 때만 보인다.'},
      view: pick(['table', 'board', 'chart', 'gantt', 'calendar'], '현재 보기.'),
      onQuery: action('list.query', '조건이 바뀌었다.', {}, must),
      onView: action('list.view', '보기를 바꿨다.', {view: 'views 중 하나'}),
    },
  },
  PeriodBar: {
    doc: '보고서의 답 여럿을 한 번에 바꾸는 버튼. 한 달 앞뒤로 넘기는 화살표와 "이번 달", "올해" 같은 기간이 있다. Option의 value는 바꿀 답이며 서버가 정한다.',
    props: {
      choices: V('Option[]', '기간.', must),
      value: S('지금 답과 같은 기간의 value. 없으면 "".'),
      before: V('Option', '한 걸음 앞. label은 화면낭독기와 도움말에 쓴다. value가 비어 있으면 누를 수 없다.'),
      after: V('Option', '한 걸음 뒤.'),
      onSelect: action('list.query', '기간을 골랐다.', {set: '고른 것의 value'}, must),
    },
  },
  DataTable: {
    doc: '레코드 목록. 정렬, 다중 선택, 일괄 행동, 쪽 넘김, 묶기, 합계 행을 지원한다. 정렬과 쪽은 path에 쓴 다음 onQuery를 보낸다.',
    props: {
      columns: items('Column[]', '열. 첫 열이 행의 제목이다.', must),
      rows: V('TableRow[]', '현재 쪽의 행. groups가 있으면 무시한다.'),
      groups: V('TableGroup[]', '묶은 목록. 배열이 아니면 묶지 않은 것으로 본다.'),
      openGroups: L('펼친 묶음의 key 목록.', both),
      totals: V('TableTotals', '합계 행. 없거나 비어 있으면 그리지 않는다.'),
      selectable: flag('행을 여러 개 고를 수 있다.'),
      selection: L('고른 행의 id 목록.', both),
      bulkActions: children('고른 행이 있을 때 아래쪽 막대에 보일 버튼. context에 selection path를 묶는다.'),
      sort: S('"field asc" 또는 "field desc". 없으면 "".', both),
      offset: N('첫 행의 위치(0부터).', both),
      limit: N('한 쪽의 행 수.'),
      total: N('조건에 맞는 전체 건수.'),
      emptyText: S('행이 없을 때의 문구. 다음에 할 일을 적는다.'),
      emptyAction: child('행이 없을 때 보일 버튼.'),
      onOpen: action('list.open', '행을 열었다.', {id: '행의 id', field: '누른 칸의 field. 글쇠로 열었으면 ""'}),
      onQuery: action('list.query', '정렬, 쪽, 펼친 묶음이 바뀌었다.'),
    },
  },
  Board: {
    doc: '단계별 카드. 끌어 놓거나 키보드로 옮긴다. 옮기면 화면에 먼저 반영하고, 응답이 오면 서버가 보낸 columns로 맞춘다. 서버가 거부하면 원래 자리로 돌아간다.',
    props: {
      columns: V('BoardColumn[]', '왼쪽부터의 열.', must),
      canMove: B('카드를 옮길 수 있다. 없으면 false.'),
      emptyText: S('빈 열의 문구.'),
      onOpen: action('list.open', '카드를 열었다.', {id: '카드 id'}),
      onMove: action('board.move', '카드를 옮겼다. 끝나면 columns 전체를 다시 보낸다.', {
        id: '카드 id', from: '원래 열 id', to: '새 열 id', after: '새 자리에서 바로 앞 카드의 id. 맨 앞이면 ""',
      }),
    },
  },
  Section: {
    doc: '제목이 있는 반응형 격자. 필드, StatTile, WorkQueue를 담는다. 좁아지면 열 수가 자동으로 준다.',
    props: {
      title: S('구역 제목.'),
      note: S('제목 옆 설명.'),
      columns: {kind: 'integer', min: 1, max: 4, doc: '넓은 화면에서의 열 수. 기본 2.'},
      shownBy: S('다른 입력 칸의 값. 있으면 그 값이 `shownFor`와 같을 때만 구역이 보인다.'),
      shownFor: fixed('구역이 보일 `shownBy`의 값.'),
      screenOnly,
      children: children('담을 것.', must),
    },
  },
  Split: {
    doc: '본문과 옆 칸. 넓으면 옆 칸이 오른쪽에 붙고 좁으면 본문 아래로 내려간다. 문서 화면에서 옆 칸에 Todos, Followers, Drafts, Timeline을 둔다.',
    props: {main: child('본문.', must), side: child('옆 칸.', must)},
  },
  Field: {
    doc: '읽기 값 하나. 편집할 수 없는 값은 모두 이것으로 보낸다.',
    props: {
      label: S('이름.', must),
      value: S('표시용 값. 비어 있으면 "-"로 보인다.'),
      kind: pick(['text', 'number', 'multiline'], '기본 text. number는 고정폭 숫자, multiline은 줄바꿈을 살린다.'),
      tags: V('BadgeValue[]', '있으면 value 대신 상태를 보인다.'),
      records: V('Crumb[]', '있으면 value 대신 레코드의 이름을 나열한다. location이 비어 있지 않으면 링크가 된다.'),
      location: S('있으면 값이 링크가 된다.'),
      help: S('이름 옆 설명.'),
      wide,
      screenOnly,
    },
  },
  InputField: {
    doc: '편집하는 값 하나. 글자를 칠 때마다 path에 쓰고, 입력을 마치면(칸을 벗어나거나 Enter) onChange를 한 번 보낸다.',
    checkable: true,
    props: {
      label: S('이름.', must),
      kind: pick(['text', 'multiline', 'number', 'money', 'date', 'datetime', 'select', 'check', 'email', 'tel', 'password', 'currentPassword', 'file', 'download'],
        '기본 text. number와 money의 값은 Decimal, date는 "2026-12-24", datetime은 회사 시간대의 "2026-12-24T14:30", check는 boolean, 나머지는 문자열. password는 새로 정하는 비밀번호, currentPassword는 확인을 위해 묻는 지금 비밀번호. file은 고른 파일의 글, download는 브라우저가 `source`에서 스스로 받은 글이고, 받으면 대화상자의 기본 버튼을 누른다.'),
      source: fixed('download가 받을 주소. `https://raw.githubusercontent.com/`로 시작하는 것만 받는다.'),
      value: V('string | boolean', '값.', bothMust),
      options: V('Option[]', 'select의 선택지.'),
      suffix: S('값 뒤의 단위. 예: "원", "%".'),
      digits: {kind: 'integer', min: 0, max: 6, doc: 'number, money에서 받아들일 최대 소수 자릿수.'},
      placeholder: S('빈 칸의 안내 문구.'),
      help: S('칸 아래 설명.'),
      required: B('필수 표시. 판정은 서버가 한다.'),
      readonly: B('편집할 수 없다.'),
      error,
      wide,
      onChange: action('form.change', '값이 확정되었다. 서버가 다시 계산할 것이 있을 때만 넣는다. context에 `field`를 적는다.'),
    },
  },
  RecordPicker: {
    doc: '다른 레코드를 고르는 칸. 글자를 치면 `recordSearch` 함수로 서버에 묻는다. 고르면 path에 쓰고 onChange를 보낸다.',
    checkable: true,
    props: {
      label: S('이름.', must),
      source: fixed('검색 출처 id. 서버가 정한다. 예: "sale.order/partner_id".', must),
      value: V('Ref | Ref[]', '고른 레코드. multiple이면 배열.', bothMust),
      multiple: flag('여러 개를 고른다.'),
      placeholder: S('빈 칸의 안내 문구.'),
      help: S('칸 아래 설명.'),
      required: B('필수 표시.'),
      readonly: B('편집할 수 없다.'),
      error,
      wide,
      onChange: action('form.change', '고른 값이 바뀌었다. context에 `field`를 적는다.'),
    },
  },
  LineItems: {
    doc: '문서의 품목 표. 셀 편집, 행 추가·삭제·순서 변경, 구역과 메모 행을 지원한다. 서버가 다시 계산한 lines를 보내도 입력 중인 칸은 그대로 둔다. 행에 codes가 있으면 바코드 스캐너로 찍은 행으로 간다.',
    checkable: true,
    props: {
      columns: items('LineColumn[]', '열.', must),
      lines: V('Line[]', '행 전체.', bothMust),
      titleField: fixed('구역과 메모 행의 글자가 들어갈 field.', must),
      newLine: {kind: 'static object', doc: '새 품목 행의 cells 기본값.'},
      readonly: B('표 전체를 읽기 전용으로 보인다.'),
      canAdd: B('행을 추가할 수 있다. 기본 true.'),
      canRemove: B('행을 지울 수 있다. 기본 true.'),
      canReorder: B('순서를 바꿀 수 있다. 기본 true.'),
      canSplit: flag('행을 나눌 수 있다. 바로 아래에 `of`가 그 행의 id인 새 행이 생긴다. 고칠 수 없는 칸만 옮겨 적힌다. fixed인 행은 나누지 못한다.'),
      sections: flag('구역과 메모 행을 추가할 수 있다.'),
      emptyText: S('행이 없을 때의 문구.'),
      error,
      onChange: action('form.change', '행이 바뀌었다. 전체 lines는 데이터 모델로 함께 간다.', {
        row: '바뀐 행의 id', field: '바뀐 field. 행 단위 변경이면 ""', op: 'set, add, split, remove, move 중 하나',
      }),
    },
  },
  Totals: {
    doc: '문서 오른쪽 아래의 합계.',
    props: {rows: V('TotalRow[]', '위에서부터의 줄.', must), note: S('합계 아래 설명. 예: 적용 환율.')},
  },
  Chart: {
    doc: '막대, 선, 도넛 차트. 같은 자료의 표를 함께 제공한다. 도넛은 첫 계열만 쓴다. 계열은 5개까지.',
    props: {
      kind: pick(['bar', 'line', 'donut'], '모양.', must),
      title: S('제목.', must),
      note: S('기간, 단위 같은 설명.'),
      data: V('ChartData', '자료.', must),
      stacked: flag('막대를 쌓는다.'),
      emptyText: S('자료가 없을 때의 문구.'),
      onSelect: action('list.query', '항목을 골랐다. 해당 레코드 목록을 열 때 쓴다.', {category: '항목 id', series: '계열 id. 계열이 여럿이면 비어 있고, 항목 전체를 뜻한다'}),
    },
  },
  Gantt: {
    doc: '일정표. 줄마다 날짜의 막대 하나이고, 앞의 일과 이어진다. 하루만 있는 줄은 그날의 막대다. canMove이면 막대나 그 끝을 끌거나, 키보드와 날짜 칸으로 옮긴다. 옮기면 화면에 먼저 반영하고, 응답이 오면 서버가 보낸 자료로 맞춘다.',
    props: {
      data: V('GanttData', '자료.', must),
      emptyText: S('자료가 없을 때의 문구.'),
      aside: flag('날짜가 없는 줄을 옆에 따로 모은다. 없으면 제자리에 막대 없이 둔다.'),
      canMove: B('날짜를 옮길 수 있다. 없으면 false. 줄마다의 locked가 먼저다.'),
      onOpen: action('list.open', '줄을 골랐다.', {id: '줄 id'}),
      onMove: action('days.move', '날짜를 옮겼다. 끝나면 data 전체를 다시 보낸다. 날짜가 없으면 "".', {
        id: '줄 id', fromStart: '전의 첫날', fromEnd: '전의 마지막 날', start: '새 첫날', end: '새 마지막 날',
      }),
    },
  },
  Calendar: {
    doc: '한 달씩 보는 달력. 달은 화면에서 넘기므로 서버는 모든 달의 것을 한 번에 보낸다. 날짜가 없는 것은 옆에 모은다. 좁은 화면에서는 날마다 한 묶음으로 내려 쓴다. 옮기는 것은 Gantt와 같다.',
    props: {
      data: V('CalendarData', '자료.', must),
      emptyText: S('자료가 없을 때의 문구.'),
      canMove: B('다른 날로 옮길 수 있다. 없으면 false. 항목마다의 locked가 먼저다.'),
      onOpen: action('list.open', '항목을 골랐다.', {id: '항목 id'}),
      onMove: action('days.move', '다른 날로 옮겼다. 끝나면 data 전체를 다시 보낸다.', {
        id: '항목 id', fromStart: '늘 ""', fromEnd: '전의 날', start: '늘 ""', end: '새 날. 날짜를 없애면 ""',
      }),
    },
  },
  WorkQueue: {
    doc: '홈의 할 일 묶음 하나. 줄마다 다음 행동을 바로 실행한다.',
    props: {
      title: S('묶음 이름. 예: "확정할 견적".', must),
      count: N('전체 건수.', must),
      items: V('WorkItem[]', '먼저 처리할 것부터 몇 건.', must),
      location: S('전체 목록의 location.'),
      emptyText: S('할 일이 없을 때의 문구. 그때는 이 글이 목록으로 가는 한 줄로만 보인다.'),
      onAction: action('record.action', '줄의 버튼을 눌렀다. 끝나면 items와 count를 다시 보낸다. 맡은 할 일의 묶음은 todo.close를, 알림의 묶음은 news.seen을 쓴다.', {id: '항목 id', action: '행동 id'}),
    },
  },
  StatTile: {
    doc: '지표 하나.',
    props: {
      label: S('이름.', must),
      value: S('표시용 값.', must),
      note: S('비교나 기간. 예: "지난달보다 12% 많음".'),
      tone: S('note의 Tone.'),
      trend: V('Decimal[]', '최근 추이. 두 개 이상이면 작은 선을 그린다.'),
      location: S('누르면 열 화면.'),
    },
  },
  Timeline: {
    doc: '문서의 이력과 메모, 그리고 바깥 사람과 나눈 말. 안의 메모와 바깥의 말은 다르게 보인다.',
    props: {
      title: S('제목. 기본 "이력".'),
      entries: V('TimelineEntry[]', '최신 것부터.', must),
      onPost: action('log.post', '메모를 남겼다. 없으면 입력 칸을 보이지 않는다.', {text: '메모 내용'}),
      onSettle: action('message.settle', '보낸 말이 갔는지, 온 답장을 받아들일지 정했다.', {id: '이력의 id', how: 'sent=간 것으로 둔다, again=다시 보낸다, keep=대화에 붙인다, drop=버린다'}),
    },
  },
  Followers: {
    doc: '문서를 따르는 사람. 따르면 남이 한 일을 알림으로 받는다.',
    props: {
      following: B('보는 사람이 따르고 있다.', must),
      names: S('따르는 사람들의 이름. 비어 있으면 아무도 없다.', must),
      onToggle: action('follow.set', '따르기 시작하거나 그만둔다.', {on: '따를지. true나 false'}),
    },
  },
  Todos: {
    doc: '문서에 붙은 할 일. 맡기고, 끝내고, 그만둔다.',
    props: {
      entries: V('TodoEntry[]', '급한 것부터, 끝난 것은 뒤에.', must),
      onNew: action('todo.new', '할 일을 맡기려 한다. 대화상자로 답한다.', {}),
      onClose: action('todo.close', '할 일을 끝내거나 그만두었다.', {id: '할 일의 id', action: 'done=끝냄, dropped=그만둠'}),
    },
  },
  Drafts: {
    doc: 'AI에 부탁한 초안. 언제나 "AI가 쓴 초안"이라고 밝히고, 글은 글로만 보인다. 쓰는 것은 사람이 한다.',
    props: {
      entries: V('DraftEntry[]', '최신 것부터.', must),
      goes: S('부탁하면 바깥으로 나가는 것의 이름. 부탁하는 칸 옆에 보인다.'),
      onAsk: action('draft.ask', '초안을 부탁했다. 없으면 부탁하는 칸을 보이지 않는다.', {text: '부탁한 말'}),
      onDrop: action('draft.drop', '초안을 지웠다.', {id: '초안의 id'}),
    },
  },
  Badge: {
    doc: '상태 표시 하나.',
    props: {text: S('글자.', must), tone: S('Tone. 기본 neutral.')},
  },
  Notice: {
    doc: '화면 안에 남아 있는 알림. 저장 오류, 만료된 견적처럼 읽고 처리해야 하는 것에 쓴다. 잠깐 보일 알림은 AppShell의 notice를 쓴다.',
    props: {
      text: S('내용. 비어 있으면 보이지 않는다.', must),
      title: S('제목.'),
      tone: S('Tone. warn, bad는 화면낭독기가 바로 읽는다.'),
      actions: children('버튼.'),
    },
  },
  ActionBar: {
    doc: '편집 화면 아래에 붙는 막대. 저장과 되돌리기를 둔다. Ctrl+S(⌘S)는 첫 번째 primary 버튼을 누른다.',
    props: {
      children: children('버튼.', must),
      text: S('왼쪽의 상태 문구.'),
      visible: B('false이면 숨긴다. `/ui/dirty`에 묶으면 바뀐 것이 있을 때만 보인다. 기본 true.'),
    },
  },
  ActionButton: {
    doc: '버튼 하나. 기본 Button과 달리 글자, 아이콘, 확인 문구를 한 component에 적는다.',
    checkable: true,
    props: {
      label: S('글자. 눌렀을 때 일어날 일을 적는다.', must),
      icon: pick(ACTION_ICONS, '글자 앞 아이콘.'),
      variant: pick(['default', 'primary', 'danger', 'quiet'], '기본 default. primary는 한 화면에 하나만 쓴다.'),
      disabled: B('누를 수 없다.'),
      reason: S('누를 수 없는 이유. disabled일 때 보인다.'),
      confirm: S('있으면 누른 뒤 이 문구로 한 번 더 묻는다.'),
      action: action('record.action', '눌렀다. `record.action`이면 context에 `model`, `id`, `action`을 적는다.', {}, must),
    },
  },
  Dialog: {
    doc: '대화상자. `dialog` surface의 root로만 쓴다. surface를 만들면 열리고 지우면 닫힌다. Esc와 닫기 버튼은 화면에서 먼저 닫고 onClose를 보낸다.',
    allowedParents: ['Surface'],
    props: {
      title: S('제목. 묻는 말이나 할 일.', must),
      note: S('제목 아래 설명.'),
      size: pick(['small', 'medium', 'large'], '기본 medium.'),
      child: child('내용.'),
      actions: children('버튼. 마지막 것이 가장 오른쪽에 온다.', must),
      onClose: action('dialog.close', '닫았다. 서버는 `dialog` surface를 지운다.', {}, must),
    },
  },
};

export const FUNCTIONS = {
  recordSearch: {
    doc: 'RecordPicker와 LineItems의 record 열이 후보를 묻는다. 권한과 조건은 서버가 source로 정한다. 이름이 검색어와 똑같은 것이 맨 앞이다. 폼이면 요청의 데이터 모델에 현재 입력이 함께 온다.',
    returns: 'RecordHit[]',
    args: {
      source: {schema: {type: 'string'}, doc: '검색 출처 id.', required: true},
      query: {schema: {type: 'string'}, doc: '검색어. 빈 문자열이면 그 모델의 순서대로 처음부터.', required: true},
      limit: {schema: {type: 'integer', minimum: 1, maximum: 50}, doc: '최대 개수.', required: true},
      row: {schema: {type: 'string'}, doc: 'LineItems에서 편집 중인 행의 id.'},
    },
  },
  commandSearch: {
    doc: '명령줄의 후보를 묻는다. 레코드, 화면 이동, 새 문서를 섞어 돌려준다.',
    returns: 'CommandHit[]',
    args: {
      query: {schema: {type: 'string'}, doc: '검색어. 빈 문자열이면 추천.', required: true},
      limit: {schema: {type: 'integer', minimum: 1, maximum: 50}, doc: '최대 개수.', required: true},
    },
  },
};

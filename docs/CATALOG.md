# Madang catalog

`web/tools/gen-docs.mjs`가 만든 문서다. 고칠 것은 `web/tools/catalog-defs.mjs`, `catalog-shapes.mjs`, `catalog-intro.md`에서 고친다. 예시는 모두 공식 A2UI v1.0 schema와 이 catalog로 검증했다(`node test/validate.mjs`).

- catalog id: `urn:madang:catalog:1` (모든 `createSurface.catalogId`에 이 값을 쓴다)
- schema: `web/src/catalog.json`. 기본 18종 + 우리 31종
- 서버 메시지 검증: `node web/tools/check-messages.mjs 응답.json`. 파일 하나가 세션 하나다. schema뿐 아니라 빠진 child, 도달할 수 없는 component, 묶인 자료의 모양, 행동 이름까지 확인한다.

## 1. 요청과 응답

```
POST /a2ui
Content-Type: application/json
X-Madang: 1

{"messages":[...], "metadata":{"rid":"f3a1...", "a2uiRendererCapabilities":{...}, "a2uiRendererDataModel":{...}}}
```

- 빈 `messages`는 앱 시작이다. 로그인 전이면 `main`에 `LoginCard`를, 로그인 뒤면 `shell`과 `main`을 만든다.
- 요청은 한 번에 하나씩 순서대로 간다. 보통 `messages`에는 하나만 들어 있다.
- `rid`는 요청마다 새로 만드는 32자리 16진수다. 응답을 받지 못해 다시 보낼 때는 **같은 rid**를 쓴다. 서버는 이미 처리한 rid면 저장해 둔 응답을 돌려준다. 5xx로 끝난 요청은 처리하지 않은 것으로 본다.
- `a2uiRendererDataModel`은 `sendDataModel: true`인 surface가 있을 때만 온다. 보내는 순간의 값이다.

| 상태 | 뜻 | host의 동작 |
|---|---|---|
| 200 `{"messages":[...]}` | 처리함. 입력 오류와 충돌도 200으로 보내고 메시지로 알린다 | 메시지를 적용한다 |
| 401 | 로그인이 끝났다 | 본문에 `messages`가 있으면 적용하고, 없으면 새 탭에서 로그인하도록 안내한다. 입력은 남는다 |
| 그 밖의 4xx | 요청을 받아들일 수 없다 | `messages`가 있으면 적용하고 없으면 오류 막대를 보인다. 다시 보내지 않는다 |
| 5xx, 연결 실패, 30초 초과 | 결과를 모른다 | 입력을 그대로 두고 오류 막대에 "다시 시도"를 보인다. 연결 실패는 몇 초 동안 자동으로도 다시 보낸다 |

401을 받는 요청이 행동(`action`)이었다면 `main`을 지우지 말고 `dialog` surface에 `Dialog` + `LoginCard`를 만든다. 로그인에 성공하면 `dialog`를 지운다. 이렇게 하면 쓰던 폼이 남는다. 막힌 행동은 자동으로 다시 보내지 않으므로 사용자가 다시 누른다. 사용자가 로그인하지 않고 닫을 수 있으므로 `dialog.close`는 로그인 없이도 받는다.

```json
{"version":"1.0","createSurface":{"surfaceId":"dialog","catalogId":"urn:madang:catalog:1","dataModel":{"error":""},"components":[
  {"id":"root","component":"Dialog","size":"small","title":"다시 로그인하십시오","note":"로그인이 끝났습니다. 쓰던 내용은 그대로 있습니다.","child":"card","actions":[],"onClose":{"event":{"name":"dialog.close"}}},
  {"id":"card","component":"LoginCard","company":"다온무역","error":{"@path":"/error"},"onLogin":{"event":{"name":"auth.login"}}}]}}
```

## 2. 값을 묶는 규칙

1. **상태는 path, 한 번 쓰는 값은 context.** 정렬이나 선택처럼 남는 값은 `[양방향]` property다. component가 먼저 path에 쓰고 행동을 보내므로, 행동의 context에 같은 path를 묶어 두면 새 값이 온다. 누른 행의 id처럼 한 번 쓰는 값은 component가 context에 **직접 더한다**. 아래 표의 "더하는 key"가 그것이다. 서버는 이 key를 정의에 적지 않는다.
2. 양방향 property는 반드시 `{"@path": ...}`로 묶는다.
3. 금액, 수량은 두 가지로 나눈다. **읽기 값은 서버가 만든 표시용 문자열**(`"₩3,630,000"`)이고, **편집 값과 차트 값은 Decimal**(`"3630000"`)이다. 화면은 계산하지 않고 자릿수 구분만 넣는다.
4. 사용자 글자는 데이터 모델에만 넣는다. 예시에서 짧은 문구를 정의에 바로 적은 것은 고정 문구라서다.
5. 묶인 path에 값이 없으면 없는 것으로 다룬다. `updateDataModel`의 `value: null`은 key를 지운다.

## 3. host와의 약속

### 이동

`location`은 서버가 정하는 불투명한 문자열이다. 권장 모양은 `home`, `list/sale.order`, `list/sale.order?facets=mine&sort=date.desc`, `form/sale.order/12`, `form/sale.order/new`, `report/trial_balance`다. `#`과 공백은 쓰지 않는다.

- `location`이 있는 요소는 `#/<location>`을 가리키는 진짜 링크다. 누르면 host가 `nav.open`을 context `{"location": "..."}`로 보낸다. 새 탭으로 열기도 된다. 그래서 어떤 component에도 이동용 Action이 없다.
- 서버는 화면을 바꿀 때마다 `shell`의 `/location`도 새 값으로 보낸다. host가 이 값을 주소와 방문 기록에 넣는다. `?` 앞이 같으면 기록을 늘리지 않고 바꿔 쓴다. 행이나 링크를 눌러 간 곳은 `?` 앞이 같아도 새 기록이 된다.
- 뒤로 가기, 앞으로 가기, 주소 직접 입력도 `nav.open`이다. 주소를 가지고 처음 열면 host는 `shell`이 생긴 뒤 `nav.open`을 한 번 보낸다.
- 화면 전환은 한 응답에 `deleteSurface main` + `createSurface main`을 담는다. 같은 location으로 다시 만들거나 `list.query`에 답하면 host가 스크롤과 초점을 되돌린다. 뒤로 가기로 돌아온 화면도 떠날 때의 자리에서 시작한다.

### 폼

- 편집 화면만 `sendDataModel: true`로 만든다. 편집 값은 `/draft/...`, 오류 문구는 `/errors/<field>`에 둔다.
- **`/ui/dirty`(boolean)는 host와 서버가 함께 쓴다.** `sendDataModel` surface를 만들 때 `false`로 넣어 두면, 사용자가 처음 고칠 때 host가 `true`로 바꾼다. 저장이나 되돌리기를 마친 서버는 `false`로 되돌리거나 surface를 새로 만든다.
- `/ui/dirty`가 `true`이면 `nav.open`, `list.open`, `list.view`, `command.run`, `form.new`, `auth.logout`을 보내기 전에 host가 버릴지 묻는다. `record.action`은 묻지 않는다. 데이터 모델이 함께 가므로 서버가 먼저 저장하고 실행한다.
- 저장이 실패하면 surface를 다시 만들지 말고 `/errors`와 `/notice`만 보낸다. host가 첫 오류 칸으로 초점을 옮긴다. 성공하면 `/errors`를 `{}`로 보낸다.
- 응답을 기다리는 동안 사용자가 더 고친 값은 응답을 적용한 뒤 host가 다시 덮어쓴다. 행은 `id`로 맞춘다. 그래서 `lines` 전체를 보내도 입력이 사라지지 않는다. 대신 **`form.change` 응답에서 행 id를 바꾸면 안 된다.**

### 중복과 순서

- 응답을 기다리는 동안 같은 component가 같은 context로 보내는 행동은 버린다.
- `form.change`, `list.query`, 검색 함수는 기다리는 것 중 마지막만 보낸다.
- 두 번 누르기의 두 번째 누름은 `form.save`, `form.new`, `form.discard`, `form.edit`, `record.action`, `dialog.submit`, `log.post`, `message.settle`, `todo.*`, `follow.set`, `news.seen`, `draft.*`, `auth.*`를 보내지 않는다.
- 응답 때문에 사라진 화면이 보내려던 행동은 버린다.

### 행동 결과를 화면으로

| `Outcome` | 보낼 메시지 |
|---|---|
| `Done` | `main`을 새로 만들거나 바뀐 path만 갱신, 필요하면 `shell` `/notice` |
| `Open`, `OpenList` | `main`을 새로 만들고 `shell`의 `/location`, `/active`, `/title` 갱신 |
| `Dialog` | `dialog` surface 생성 |
| `Notice(text)` | `shell` `/notice`에 `{"id": rid, "tone": "good", "text": text}` |
| `Invalid`, `Conflict` | 폼이면 `/errors`와 `Notice` component, 아니면 `shell` `/notice`에 tone `bad` |

### 행동 목록

| 행동 | 보내는 곳 | component나 host가 더하는 key |
|---|---|---|
| `nav.open` | 링크, 뒤로 가기, 주소 | `location` |
| `command.run` | AppShell | `id` |
| `auth.logout` | AppShell | - |
| `auth.login` | LoginCard | `login`, `password` |
| `record.action` | StageTrack, WorkQueue, ActionButton | `value`, `id`, `action` |
| `related.open` | RelatedLine | `id` |
| `list.query` | FilterBar, PeriodBar, DataTable, Chart | `set`, `category`, `series` |
| `list.view` | FilterBar | `view` |
| `list.open` | DataTable, Board, Gantt, Calendar | `id`, `field` |
| `board.move` | Board | `id`, `from`, `to`, `after` |
| `form.change` | InputField, RecordPicker, LineItems | `row`, `field`, `op` |
| `days.move` | Gantt, Calendar | `id`, `fromStart`, `fromEnd`, `start`, `end` |
| `log.post` | Timeline | `text` |
| `message.settle` | Timeline | `id`, `how` |
| `follow.set` | Followers | `on` |
| `todo.new` | Todos | - |
| `todo.close` | Todos | `id`, `action` |
| `draft.ask` | Drafts | `text` |
| `draft.drop` | Drafts | `id` |
| `dialog.close` | Dialog | - |
| `form.edit` | ActionButton | - |
| `form.save` | ActionButton | - |
| `form.discard` | ActionButton | - |
| `form.new` | ActionButton | - |
| `dialog.submit` | ActionButton | - |

## 4. 화면 조립 예

- 홈: `Column` > `PageHeader`, `Section`(columns 4) > `StatTile`…, `Section`(columns 2) > `WorkQueue`…
- 보고서: `Column` > `PageHeader`, `Section`(columns 4) > `InputField`…, `PeriodBar`, (`Chart`), `DataTable`
- 목록: `Column` > `PageHeader`, `FilterBar`, 그리고 `DataTable`, `Board`, `Chart` 중 하나
- 문서 읽기: `Column` > `PageHeader`, `RelatedLine`, (`Notice`), `StageTrack`, `FlowStrip`, `Split`. `Split.main`은 `Column` > `Section`…, `LineItems`(readonly), `Totals`. `Split.side`는 `Timeline`
- 문서 편집: 위와 같고 `Section`에 `InputField`와 `RecordPicker`, 맨 아래에 `ActionBar`

기본 component 중 화면에 쓰는 것은 `Column`, `Row`, `Text`, `Tabs`, `Divider` 정도다. `List`의 `align`과 `Text`의 `weight`는 CSP가 막는 inline style을 쓰므로 보내지 않는다. `Icon`은 외부 글꼴이 필요하므로 보내지 않는다. 입력은 기본 `TextField` 대신 `InputField`를 쓴다. 그쪽에는 필수, 읽기 전용, 서버 오류, `form.change`가 없다.

기본 것과 비슷한 우리 component가 있는 까닭: `InputField`와 `ActionButton`은 기본 `TextField`와 `Button`이 표현하지 못하는 것 때문이고, `Split`은 본문 옆 이력 배치 때문이다.

## 5. 공통 자료 모양

**Tone** = `"neutral" \| "info" \| "good" \| "warn" \| "bad"`. 상태 색. neutral=흑, info=청, good=녹, warn=황, bad=적. 색만으로 뜻을 전하지 않도록 항상 글자와 함께 쓴다.

**Decimal** = `string`. 십진 문자열. 자릿수 구분 쉼표와 통화 기호를 넣지 않는다. 빈 값은 "".

**Ref**: 다른 레코드를 가리키는 값. 비어 있으면 {"id":"","label":""}.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |

**Option**: 선택지.

| key | 값 | | 설명 |
|---|---|---|---|
| `value` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `tone` | `Tone` |  | 상태인 선택지의 색. 있으면 읽는 표에서 상태 표식으로 보인다. |

**BadgeValue**: 상태 표시.

| key | 값 | | 설명 |
|---|---|---|---|
| `text` | `string` | 필수 |  |
| `tone` | `Tone` |  |  |

## 6. Component

### AppShell

앱의 틀. `shell` surface의 root로만 쓴다. 왼쪽 레일, 명령줄, 사용자 메뉴, 알림을 그린다. 본문은 child가 아니라 `main` surface다.

| property | 값 | | 설명 |
|---|---|---|---|
| `company` | 문자열 | 필수 | 회사 이름. |
| `user` | 문자열 | 필수 | 사용자 이름. |
| `account` | 문자열 |  | 사용자가 자기 계정을 고치는 화면의 location. 있으면 사용자 메뉴에 나온다. |
| `elsewhere` | 문자열 |  | 다른 창구의 주소. `http://`나 `https://`로 시작한다. 있으면 사용자 메뉴에 나온다. |
| `elsewhereLabel` | 문자열 |  | 다른 창구로 가는 링크의 글자. 예: "관리 창구로". |
| `letterhead` | 문자열 |  | 인쇄한 종이의 머리에 회사 이름과 함께 찍히는 줄들. 예: 사업자등록번호, 주소. |
| `rail` | `RailItem[]` | 필수 | 업무 흐름 순서의 단계 목록. |
| `active` | 문자열 |  | 현재 단계 또는 그 아래 목록의 id. |
| `location` | 문자열 | 필수 | 지금 화면의 location. host가 URL hash와 방문 기록에 반영한다. |
| `title` | 문자열 |  | 브라우저 탭 제목. |
| `notice` | `ShellNotice` |  | 잠깐 보일 알림. `Outcome::Notice`를 여기로 보낸다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onCommand` | `command.run` | `id`: 고른 CommandHit의 id | 필수. 명령줄에서 결과를 골랐다. 결과는 `commandSearch` 함수로 받는다. |
| `onLogout` | `auth.logout` | - | 필수. 사용자 메뉴의 로그아웃. |

**RailItem**: 레일의 업무 단계 하나.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `icon` | `"today" \| "lead" \| "sale" \| "purchase" \| "stock" \| "ledger" \| "base" \| "users" \| "sync" \| "company" \| "module"` | 필수 |  |
| `location` | `string` | 필수 | 열 화면의 location. |
| `count` | `integer` |  | 처리할 건수. 0이거나 없으면 표시하지 않는다. |
| `children` | `(RailLeaf \| RailGroup)[]` |  | 현재 단계일 때만 펼쳐진다. |

**RailLeaf**: 레일 단계 아래의 목록 하나.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `location` | `string` | 필수 | 열 화면의 location. |
| `count` | `integer` |  |  |

**RailGroup**: 레일 단계 아래의 목록 여럿을 접어 두는 묶음. 지금 화면이 든 묶음은 펼쳐져 있고, 나머지는 누르면 펼쳐진다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `count` | `integer` |  | 안에 든 목록의 건수를 더한 것. |
| `children` | `RailLeaf[]` | 필수 |  |

**ShellNotice**: 잠깐 떴다 사라지는 알림. id가 바뀔 때마다 새로 표시한다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `tone` | `Tone` |  |  |
| `text` | `string` | 필수 |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "shell",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"AppShell","company":"다온무역","user":"김서연","account":"form/res.users/3","elsewhere":"http://localhost:8901/","elsewhereLabel":"관리 창구로","rail":{"@path":"/rail"},"active":{"@path":"/active"},"location":{"@path":"/location"},"title":{"@path":"/title"},"notice":{"@path":"/notice"},"onCommand":{"event":{"name":"command.run"}},"onLogout":{"event":{"name":"auth.logout"}}}
    ],
    "dataModel": {
      "active": "sale_orders",
      "location": "list/sale.order",
      "title": "판매 주문",
      "notice": {"id":"r-1024","tone":"good","text":"S00012를 확정했습니다."},
      "rail": [{"id":"today","label":"오늘","icon":"today","location":"home","count":14},{"id":"lead","label":"기회","icon":"lead","location":"list/crm.lead","count":3},{"id":"sale","label":"판매","icon":"sale","location":"list/sale.order","count":6,"children":[{"id":"sale_quotes","label":"견적","location":"list/sale.quote","count":4},{"id":"sale_orders","label":"주문","location":"list/sale.order","count":2}]},{"id":"purchase","label":"구매","icon":"purchase","location":"list/purchase.order","count":1},{"id":"stock","label":"창고","icon":"stock","location":"list/stock.picking","count":5},{"id":"ledger","label":"장부","icon":"ledger","location":"list/account.move"},{"id":"base","label":"기준 정보","icon":"base","location":"list/res.partner"}]
    }
  }
}
```

### LoginCard

로그인 화면. 로그인 전에는 `shell`을 만들지 않고 `main`의 root로 쓴다. 비밀번호는 데이터 모델에 쓰지 않으며 보낸 뒤 지운다.

| property | 값 | | 설명 |
|---|---|---|---|
| `company` | 문자열 |  | 회사 이름. |
| `error` | 문자열 |  | 로그인 실패 문구. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onLogin` | `auth.login` | `login`: 입력한 계정<br>`password`: 입력한 비밀번호 | 필수. 로그인 요청. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"LoginCard","company":"다온무역","error":{"@path":"/error"},"onLogin":{"event":{"name":"auth.login"}}}
    ],
    "dataModel": {
      "error": ""
    }
  }
}
```

### PageHeader

화면 머리말. 문서에서는 번호, 상대, 금액, 다음 행동 하나를 강조한다. 목록에서는 제목과 새로 만들기 버튼만 쓴다.

| property | 값 | | 설명 |
|---|---|---|---|
| `title` | 문자열 | 필수 | 제목. 문서 번호나 목록 이름. |
| `kind` | 문자열 |  | 문서 종류. 예: "견적". |
| `note` | 문자열 |  | 제목 아래 한 줄 설명. |
| `badge` | `BadgeValue` |  | 제목 옆 상태. |
| `amount` | 문자열 |  | 크게 보일 표시용 금액. |
| `amountLabel` | 문자열 |  | 금액의 이름. 예: "총액". |
| `facts` | `Fact[]` |  | 이름과 값의 나열. 예: 고객, 납기. |
| `crumbs` | `Crumb[]` |  | 상위 화면 링크. |
| `primary` | component id |  | 다음 행동 하나. ActionButton variant "primary". |
| `actions` | component id 배열 |  | 그 밖의 행동. 좁은 화면에서는 "더 보기" 안에 접힌다. |

**Fact**: 머리말의 이름과 값.

| key | 값 | | 설명 |
|---|---|---|---|
| `label` | `string` | 필수 |  |
| `value` | `string` | 필수 |  |
| `location` | `string` |  | 있으면 링크가 된다. |

**Crumb**: 상위 화면.

| key | 값 | | 설명 |
|---|---|---|---|
| `label` | `string` | 필수 |  |
| `location` | `string` | 필수 |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"PageHeader","kind":"판매 주문","title":{"@path":"/doc/name"},"badge":{"@path":"/doc/state"},"amount":{"@path":"/doc/total"},"amountLabel":"총액","facts":{"@path":"/doc/facts"},"crumbs":{"@path":"/crumbs"},"primary":"deliver","actions":["invoice","edit","cancel"]},
      {"id":"deliver","component":"ActionButton","label":"출고 처리","icon":"truck","variant":"primary","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"12","action":"deliver"}}}},
      {"id":"invoice","component":"ActionButton","label":"청구서 만들기","icon":"money","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"12","action":"create_invoice"}}}},
      {"id":"edit","component":"ActionButton","label":"수정","icon":"edit","action":{"event":{"name":"form.edit","context":{"model":"sale.order","id":"12"}}}},
      {"id":"cancel","component":"ActionButton","label":"주문 취소","variant":"danger","confirm":"S00012를 취소합니다. 예약한 재고가 풀립니다.","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"12","action":"cancel"}}}}
    ],
    "dataModel": {
      "crumbs": [{"label":"판매 주문","location":"list/sale.order"}],
      "doc": {"name":"S00012","state":{"text":"주문 확정","tone":"good"},"total":"₩3,630,000","facts":[{"label":"고객","value":"누리테크","location":"form/res.partner/9"},{"label":"주문일","value":"2026-12-22"},{"label":"납기","value":"2026-12-29"},{"label":"담당","value":"김서연"}]}
    }
  }
}
```

### StageTrack

문서의 상태 선. 지나온 단계, 현재 단계, 남은 단계를 구분한다.

| property | 값 | | 설명 |
|---|---|---|---|
| `stages` | `Stage[]` | 필수 | 순서대로의 상태. |
| `value` | 문자열 | 필수 | 현재 상태의 value. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onSelect` | `record.action` | `value`: 누른 단계의 value | 있으면 단계를 눌러 옮길 수 있다. 기회의 단계 변경에 쓴다. |

**Stage**: 상태 한 단계.

| key | 값 | | 설명 |
|---|---|---|---|
| `value` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `off` | `boolean` |  | 정상 흐름 밖의 상태(취소 등). 현재 값일 때만 보인다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"StageTrack","stages":{"@path":"/stages"},"value":{"@path":"/state"},"onSelect":{"event":{"name":"record.action","context":{"model":"crm.lead","id":"31","action":"set_stage"}}}}
    ],
    "dataModel": {
      "state": "proposal",
      "stages": [{"value":"new","label":"신규"},{"value":"qualified","label":"검토"},{"value":"proposal","label":"제안"},{"value":"won","label":"수주"},{"value":"lost","label":"실주","off":true}]
    }
  }
}
```

### RelatedLine

문서 머리 아래의 한 줄. 이 문서에 딸린 것이 종류마다 몇 건인지 보이고, 누르면 그것만 든 목록이 열린다. 0건인 것과 볼 수 없는 것은 서버가 뺀다.

| property | 값 | | 설명 |
|---|---|---|---|
| `items` | `RelatedItem[]` | 필수 | 종류와 건수. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onOpen` | `related.open` | `id`: 누른 RelatedItem의 id | 필수. 하나를 눌렀다. |

**RelatedItem**: 문서에 딸린 것 한 종류.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `count` | `integer` | 필수 |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"RelatedLine","items":{"@path":"/related"},"onOpen":{"event":{"name":"related.open","context":{"here":"form/res.partner/1"}}}}
    ],
    "dataModel": {
      "related": [{"id":"orders","label":"주문","count":12},{"id":"purchases","label":"발주","count":3},{"id":"sale_invoices","label":"매출 송장","count":1204}]
    }
  }
}
```

### FlowStrip

문서 흐름. 기회에서 수금까지의 문서를 한 줄로 잇는다. 진행할수록 위쪽 띠의 쪽빛이 짙어진다.

| property | 값 | | 설명 |
|---|---|---|---|
| `steps` | `FlowStep[]` | 필수 | 왼쪽부터의 단계. 2~7개. |

**FlowStep**: 흐름의 한 단계. 문서가 없으면 hint를 보여 준다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `status` | `"done" \| "active" \| "todo"` | 필수 | done=끝남, active=진행 중, todo=아직 시작 안 함. |
| `hint` | `string` |  | 문서가 없을 때 보일 말. 예: "출고 후 청구". |
| `docs` | `FlowDoc[]` | 필수 |  |

**FlowDoc**: 흐름에 놓인 문서 하나.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `title` | `string` | 필수 |  |
| `state` | `BadgeValue` | 필수 |  |
| `amount` | `string` |  | 표시용 금액. |
| `date` | `string` |  | 표시용 날짜. |
| `location` | `string` |  | 있으면 링크가 된다. |
| `current` | `boolean` |  | 지금 보고 있는 문서. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"FlowStrip","@accessibility":{"label":"문서 흐름"},"steps":{"@path":"/flow"}}
    ],
    "dataModel": {
      "flow": [{"id":"lead","label":"기회","status":"done","docs":[{"id":"l31","title":"물류센터 선반 교체","state":{"text":"수주","tone":"good"},"amount":"₩3,600,000","date":"12월 15일","location":"form/crm.lead/31"}]},{"id":"order","label":"판매","status":"done","docs":[{"id":"s12","title":"S00012","state":{"text":"주문 확정","tone":"good"},"amount":"₩3,630,000","date":"12월 22일","current":true}]},{"id":"delivery","label":"출고","status":"active","docs":[{"id":"w71","title":"WH/OUT/00071","state":{"text":"완료","tone":"good"},"date":"12월 23일","location":"form/stock.picking/71"},{"id":"w72","title":"WH/OUT/00072","state":{"text":"재고 대기","tone":"warn"},"date":"12월 29일","location":"form/stock.picking/72"}]},{"id":"invoice","label":"청구","status":"todo","hint":"출고 후 청구","docs":[]},{"id":"payment","label":"수금","status":"todo","hint":"청구 후 30일","docs":[]}]
    }
  }
}
```

### FilterBar

목록 위의 검색, 조건 칩, 묶기, 보기 전환. 바뀐 값을 묶인 path에 쓰고 offset을 0으로 되돌린 다음 onQuery를 보낸다.

| property | 값 | | 설명 |
|---|---|---|---|
| `query` | 문자열 | 필수, 양방향 | 검색어. |
| `placeholder` | 문자열 |  | 검색 입력의 안내 문구. |
| `facets` | `Facet[]` |  | 고를 수 있는 조건. |
| `selected` | 문자열 배열 | 양방향 | 켜진 조건의 id 목록. |
| `groupOptions` | `Option[]` |  | 묶기 기준. |
| `groupBy` | 문자열 | 양방향 | 현재 묶기 기준. 없으면 "". |
| `offset` | 숫자 | 양방향 | 조건이 바뀌면 0으로 쓴다. DataTable의 offset과 같은 path에 묶는다. |
| `views` | `table`, `board`, `chart`, `gantt`, `calendar`의 배열 (고정) |  | 전환할 수 있는 보기. 둘 이상일 때만 보인다. |
| `view` | `table`, `board`, `chart`, `gantt`, `calendar` |  | 현재 보기. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onQuery` | `list.query` | - | 필수. 조건이 바뀌었다. |
| `onView` | `list.view` | `view`: views 중 하나 | 보기를 바꿨다. |

**Facet**: 서버가 정한 조건 하나. 도메인이 아니라 id만 오간다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `group` | `string` |  | 같은 group의 칩은 가까이 묶여 보인다. OR/AND 해석은 서버가 한다. |
| `count` | `integer` |  |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"FilterBar","query":{"@path":"/query/q"},"placeholder":"번호, 고객으로 찾기","facets":{"@path":"/facets"},"selected":{"@path":"/query/facets"},"groupOptions":{"@path":"/groupOptions"},"groupBy":{"@path":"/query/group"},"offset":{"@path":"/query/offset"},"views":["table","board","chart"],"view":"table","onQuery":{"event":{"name":"list.query","context":{"list":"sale.order","q":{"@path":"/query/q"},"facets":{"@path":"/query/facets"},"group":{"@path":"/query/group"},"sort":{"@path":"/query/sort"},"offset":{"@path":"/query/offset"},"open":{"@path":"/query/open"},"view":{"@path":"/query/view"}}}},"onView":{"event":{"name":"list.view","context":{"list":"sale.order","q":{"@path":"/query/q"},"facets":{"@path":"/query/facets"},"group":{"@path":"/query/group"},"sort":{"@path":"/query/sort"},"offset":{"@path":"/query/offset"},"open":{"@path":"/query/open"},"view":{"@path":"/query/view"}}}}}
    ],
    "dataModel": {
      "facets": [{"id":"mine","label":"내 문서","group":"owner","count":8},{"id":"quote","label":"견적","group":"state","count":4},{"id":"order","label":"주문","group":"state","count":12},{"id":"to_invoice","label":"청구할 것","group":"invoice","count":5}],
      "groupOptions": [{"value":"partner","label":"고객"},{"value":"month","label":"주문 월"}],
      "query": {"q":"","facets":["order"],"group":"","sort":"date desc","offset":0,"open":[],"view":"table"}
    }
  }
}
```

### PeriodBar

보고서의 답 여럿을 한 번에 바꾸는 버튼. 한 달 앞뒤로 넘기는 화살표와 "이번 달", "올해" 같은 기간이 있다. Option의 value는 바꿀 답이며 서버가 정한다.

| property | 값 | | 설명 |
|---|---|---|---|
| `choices` | `Option[]` | 필수 | 기간. |
| `value` | 문자열 |  | 지금 답과 같은 기간의 value. 없으면 "". |
| `before` | `Option` |  | 한 걸음 앞. label은 화면낭독기와 도움말에 쓴다. value가 비어 있으면 누를 수 없다. |
| `after` | `Option` |  | 한 걸음 뒤. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onSelect` | `list.query` | `set`: 고른 것의 value | 필수. 기간을 골랐다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"PeriodBar","@accessibility":{"label":"기간"},"choices":{"@path":"/periods/choices"},"value":{"@path":"/periods/chosen"},"before":{"@path":"/periods/before"},"after":{"@path":"/periods/after"},"onSelect":{"event":{"name":"list.query","context":{"here":"report/account.trial"}}}}
    ],
    "dataModel": {
      "periods": {"choices":[{"value":"since=2026-12-01&until=2026-12-31","label":"이번 달"},{"value":"since=2026-11-01&until=2026-11-30","label":"지난달"},{"value":"since=2026-01-01&until=2026-12-31","label":"올해"}],"chosen":"since=2026-12-01&until=2026-12-31","before":{"value":"since=2026-11-01&until=2026-11-30","label":"2026년 11월"},"after":{"value":"","label":""}}
    }
  }
}
```

### DataTable

레코드 목록. 정렬, 다중 선택, 일괄 행동, 쪽 넘김, 묶기, 합계 행을 지원한다. 정렬과 쪽은 path에 쓴 다음 onQuery를 보낸다.

| property | 값 | | 설명 |
|---|---|---|---|
| `columns` | `Column[]` (고정) | 필수 | 열. 첫 열이 행의 제목이다. |
| `rows` | `TableRow[]` |  | 현재 쪽의 행. groups가 있으면 무시한다. |
| `groups` | `TableGroup[]` |  | 묶은 목록. 배열이 아니면 묶지 않은 것으로 본다. |
| `openGroups` | 문자열 배열 | 양방향 | 펼친 묶음의 key 목록. |
| `totals` | `TableTotals` |  | 합계 행. 없거나 비어 있으면 그리지 않는다. |
| `selectable` | boolean (고정) |  | 행을 여러 개 고를 수 있다. |
| `selection` | 문자열 배열 | 양방향 | 고른 행의 id 목록. |
| `bulkActions` | component id 배열 |  | 고른 행이 있을 때 아래쪽 막대에 보일 버튼. context에 selection path를 묶는다. |
| `sort` | 문자열 | 양방향 | "field asc" 또는 "field desc". 없으면 "". |
| `offset` | 숫자 | 양방향 | 첫 행의 위치(0부터). |
| `limit` | 숫자 |  | 한 쪽의 행 수. |
| `total` | 숫자 |  | 조건에 맞는 전체 건수. |
| `emptyText` | 문자열 |  | 행이 없을 때의 문구. 다음에 할 일을 적는다. |
| `emptyAction` | component id |  | 행이 없을 때 보일 버튼. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onOpen` | `list.open` | `id`: 행의 id<br>`field`: 누른 칸의 field. 글쇠로 열었으면 "" | 행을 열었다. |
| `onQuery` | `list.query` | - | 정렬, 쪽, 펼친 묶음이 바뀌었다. |

**Column**: 표의 열.

| key | 값 | | 설명 |
|---|---|---|---|
| `field` | `string` | 필수 | row.cells의 key. |
| `label` | `string` | 필수 |  |
| `type` | `"text" \| "number" \| "money" \| "date" \| "badge" \| "check"` |  | number와 money는 오른쪽 정렬과 고정폭 숫자를 쓴다. 값은 모두 서버가 만든 표시용 문자열이다. |
| `sortable` | `boolean` |  |  |
| `hideNarrow` | `boolean` |  | 좁은 화면에서 숨긴다. |
| `unitOf` | `string` |  | 이 열이 단위인 숫자 열. 휴대전화에서는 그 숫자 바로 뒤에 붙는다. |

**TableRow**: 표의 행.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `cells` | `{[field]: Cell}` | 필수 |  |
| `tone` | `Tone` |  | 행 전체를 강조할 때만 쓴다. warn, bad는 왼쪽에 표식이 붙고 neutral은 흐려진다. |

**Cell** = `string \| boolean \| BadgeValue \| BadgeValue[]`. text/number/money/date 열은 표시용 문자열, check 열은 boolean, badge 열은 BadgeValue 또는 그 배열, 강조할 것이 없으면 문자열.

**TableGroup**: 묶음 하나. 펼친 묶음(key가 openGroups에 있음)만 rows를 채운다.

| key | 값 | | 설명 |
|---|---|---|---|
| `key` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `count` | `integer` | 필수 |  |
| `totals` | `{[field]: string}` |  | 열 field별 표시용 합계. |
| `rows` | `TableRow[]` |  |  |

**TableTotals** = `{[field]: string}`. 열 field별 표시용 합계. 전체 조건 기준으로 서버가 구한다.

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"DataTable","@accessibility":{"label":"판매 주문"},"columns":[{"field":"name","label":"번호","sortable":true},{"field":"partner","label":"고객","sortable":true},{"field":"date","label":"주문일","type":"date","sortable":true,"hideNarrow":true},{"field":"state","label":"상태","type":"badge"},{"field":"total","label":"총액","type":"money","sortable":true}],"rows":{"@path":"/rows"},"groups":{"@path":"/groups"},"openGroups":{"@path":"/query/open"},"totals":{"@path":"/totals"},"selectable":true,"selection":{"@path":"/selection"},"bulkActions":["bulk_confirm"],"sort":{"@path":"/query/sort"},"offset":{"@path":"/query/offset"},"limit":40,"total":{"@path":"/total"},"emptyText":"조건에 맞는 주문이 없습니다. 조건을 줄이거나 새 견적을 만드십시오.","emptyAction":"create","onOpen":{"event":{"name":"list.open","context":{"list":"sale.order"}}},"onQuery":{"event":{"name":"list.query","context":{"list":"sale.order","q":{"@path":"/query/q"},"facets":{"@path":"/query/facets"},"group":{"@path":"/query/group"},"sort":{"@path":"/query/sort"},"offset":{"@path":"/query/offset"},"open":{"@path":"/query/open"},"view":{"@path":"/query/view"}}}}},
      {"id":"bulk_confirm","component":"ActionButton","label":"주문 확정","icon":"check","variant":"primary","action":{"event":{"name":"record.action","context":{"model":"sale.order","action":"confirm","ids":{"@path":"/selection"}}}}},
      {"id":"create","component":"ActionButton","label":"새 견적","icon":"plus","action":{"event":{"name":"form.new","context":{"model":"sale.order"}}}}
    ],
    "dataModel": {
      "total": 3,
      "totals": {"total":"₩7,535,000"},
      "selection": [],
      "query": {"q":"","facets":[],"group":"","sort":"date desc","offset":0,"open":[],"view":"table"},
      "rows": [{"id":"12","cells":{"name":"S00012","partner":"누리테크","date":"2026-12-22","state":{"text":"주문","tone":"good"},"total":"₩3,630,000"}},{"id":"11","cells":{"name":"S00011","partner":"한빛상사","date":"2026-12-19","state":{"text":"견적","tone":"neutral"},"total":"₩1,980,000"}},{"id":"9","cells":{"name":"S00009","partner":"가온건설","date":"2026-12-11","state":{"text":"기한 지남","tone":"bad"},"total":"₩1,925,000"},"tone":"bad"}]
    }
  }
}
```

### Board

단계별 카드. 끌어 놓거나 키보드로 옮긴다. 옮기면 화면에 먼저 반영하고, 응답이 오면 서버가 보낸 columns로 맞춘다. 서버가 거부하면 원래 자리로 돌아간다.

| property | 값 | | 설명 |
|---|---|---|---|
| `columns` | `BoardColumn[]` | 필수 | 왼쪽부터의 열. |
| `canMove` | boolean |  | 카드를 옮길 수 있다. 없으면 false. |
| `emptyText` | 문자열 |  | 빈 열의 문구. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onOpen` | `list.open` | `id`: 카드 id | 카드를 열었다. |
| `onMove` | `board.move` | `id`: 카드 id<br>`from`: 원래 열 id<br>`to`: 새 열 id<br>`after`: 새 자리에서 바로 앞 카드의 id. 맨 앞이면 "" | 카드를 옮겼다. 끝나면 columns 전체를 다시 보낸다. |

**BoardColumn**: 보드의 열.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `count` | `integer` | 필수 | 조건에 맞는 전체 건수. cards 길이보다 클 수 있다. |
| `total` | `string` |  | 표시용 합계. |
| `locked` | `boolean` |  | 이 열로는 카드를 옮길 수 없다. |
| `folded` | `boolean` |  | 처음에 접어서 보인다. 펼침은 화면에만 남는 상태다. |
| `location` | `string` |  | 이 열의 전체 목록. count가 cards보다 크면 링크로 보인다. |
| `cards` | `BoardCard[]` | 필수 |  |

**BoardCard**: 보드의 카드.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `title` | `string` | 필수 |  |
| `sub` | `string` |  | 둘째 줄. 예: 거래처. |
| `amount` | `string` |  | 표시용 금액. |
| `note` | `string` |  | 아래쪽 작은 글자. 예: 담당자, 날짜. |
| `badges` | `BadgeValue[]` |  |  |
| `locked` | `boolean` |  | 이 카드는 옮길 수 없다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Board","@accessibility":{"label":"기회 단계"},"columns":{"@path":"/columns"},"canMove":true,"emptyText":"기회 없음","onOpen":{"event":{"name":"list.open","context":{"list":"crm.lead"}}},"onMove":{"event":{"name":"board.move","context":{"list":"crm.lead"}}}}
    ],
    "dataModel": {
      "columns": [{"id":"1","label":"신규","count":2,"total":"₩5,400,000","cards":[{"id":"34","title":"사무 가구 일괄 교체","sub":"한빛상사","amount":"₩4,200,000","note":"김서연, 1월 10일 마감","badges":[{"text":"높음","tone":"warn"}]},{"id":"35","title":"회의실 의자 문의","sub":"바른식품","amount":"₩1,200,000","note":"박지훈"}]},{"id":"2","label":"검토","count":1,"total":"₩9,800,000","cards":[{"id":"33","title":"연구동 실험대","sub":"가온건설","amount":"₩9,800,000","note":"김서연"}]},{"id":"3","label":"수주","count":0,"cards":[]}]
    }
  }
}
```

### Section

제목이 있는 반응형 격자. 필드, StatTile, WorkQueue를 담는다. 좁아지면 열 수가 자동으로 준다.

| property | 값 | | 설명 |
|---|---|---|---|
| `title` | 문자열 |  | 구역 제목. |
| `note` | 문자열 |  | 제목 옆 설명. |
| `columns` | 정수 1~4 (고정) |  | 넓은 화면에서의 열 수. 기본 2. |
| `shownBy` | 문자열 |  | 다른 입력 칸의 값. 있으면 그 값이 `shownFor`와 같을 때만 구역이 보인다. |
| `shownFor` | 문자열 (고정) |  | 구역이 보일 `shownBy`의 값. |
| `screenOnly` | boolean (고정) |  | 화면에만 보이고 종이에는 찍지 않는다. 손님이나 공급처에게 보일 일이 아닌 것에 쓴다. |
| `children` | component id 배열 | 필수 | 담을 것. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Section","title":"거래 조건","columns":3,"children":["f_terms","f_list","f_tax"]},
      {"id":"f_terms","component":"Field","label":"지급 조건","value":"30일 이내"},
      {"id":"f_list","component":"Field","label":"가격표","value":"도매가 (KRW)"},
      {"id":"f_tax","component":"Field","label":"과세 구분","value":"일반 과세"}
    ],
    "dataModel": {
    }
  }
}
```

### Split

본문과 옆 칸. 넓으면 옆 칸이 오른쪽에 붙고 좁으면 본문 아래로 내려간다. 문서 화면에서 옆 칸에 Todos, Followers, Drafts, Timeline을 둔다.

| property | 값 | | 설명 |
|---|---|---|---|
| `main` | component id | 필수 | 본문. |
| `side` | component id | 필수 | 옆 칸. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Split","main":"body","side":"log"},
      {"id":"body","component":"Section","title":"배송","columns":2,"children":["f_addr","f_wh"]},
      {"id":"f_addr","component":"Field","label":"배송지","value":"경기도 성남시 분당구 판교로 256, 3층","wide":true},
      {"id":"f_wh","component":"Field","label":"출고 창고","value":"본사 창고"},
      {"id":"log","component":"Timeline","entries":{"@path":"/log"}}
    ],
    "dataModel": {
      "log": [{"id":"1","kind":"system","at":"12월 22일 10:02","text":"문서를 만들었습니다."}]
    }
  }
}
```

### Field

읽기 값 하나. 편집할 수 없는 값은 모두 이것으로 보낸다.

| property | 값 | | 설명 |
|---|---|---|---|
| `label` | 문자열 | 필수 | 이름. |
| `value` | 문자열 |  | 표시용 값. 비어 있으면 "-"로 보인다. |
| `kind` | `text`, `number`, `multiline` |  | 기본 text. number는 고정폭 숫자, multiline은 줄바꿈을 살린다. |
| `tags` | `BadgeValue[]` |  | 있으면 value 대신 상태를 보인다. |
| `records` | `Crumb[]` |  | 있으면 value 대신 레코드의 이름을 나열한다. location이 비어 있지 않으면 링크가 된다. |
| `location` | 문자열 |  | 있으면 값이 링크가 된다. |
| `help` | 문자열 |  | 이름 옆 설명. |
| `wide` | boolean (고정) |  | Section 안에서 한 줄을 모두 차지한다. |
| `screenOnly` | boolean (고정) |  | 화면에만 보이고 종이에는 찍지 않는다. 손님이나 공급처에게 보일 일이 아닌 것에 쓴다. |

**Crumb**: 상위 화면.

| key | 값 | | 설명 |
|---|---|---|---|
| `label` | `string` | 필수 |  |
| `location` | `string` | 필수 |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Section","columns":2,"children":["partner","amount","tags","orders","memo"]},
      {"id":"partner","component":"Field","label":"고객","value":{"@path":"/doc/partner"},"location":"form/res.partner/9"},
      {"id":"amount","component":"Field","label":"미수금","value":{"@path":"/doc/due"},"kind":"number"},
      {"id":"tags","component":"Field","label":"상태","tags":{"@path":"/doc/tags"}},
      {"id":"orders","component":"Field","label":"주문","records":{"@path":"/doc/orders"}},
      {"id":"memo","component":"Field","label":"메모","value":{"@path":"/doc/memo"},"kind":"multiline","wide":true}
    ],
    "dataModel": {
      "doc": {"partner":"누리테크","due":"₩1,210,000","tags":[{"text":"거래 중","tone":"info"}],"orders":[{"label":"S00012","location":"form/sale.order/12"},{"label":"S00009","location":""}],"memo":"하차 지점은 후문입니다.\n도착 30분 전에 전화해 주십시오."}
    }
  }
}
```

### InputField

편집하는 값 하나. 글자를 칠 때마다 path에 쓰고, 입력을 마치면(칸을 벗어나거나 Enter) onChange를 한 번 보낸다.

`@checks`를 쓸 수 있다.

| property | 값 | | 설명 |
|---|---|---|---|
| `label` | 문자열 | 필수 | 이름. |
| `kind` | `text`, `multiline`, `number`, `money`, `date`, `datetime`, `select`, `check`, `email`, `tel`, `password`, `currentPassword`, `file`, `download` |  | 기본 text. number와 money의 값은 Decimal, date는 "2026-12-24", datetime은 회사 시간대의 "2026-12-24T14:30", check는 boolean, 나머지는 문자열. password는 새로 정하는 비밀번호, currentPassword는 확인을 위해 묻는 지금 비밀번호. file은 고른 파일의 글, download는 브라우저가 `source`에서 스스로 받은 글이고, 받으면 대화상자의 기본 버튼을 누른다. |
| `source` | 문자열 (고정) |  | download가 받을 주소. `https://raw.githubusercontent.com/`로 시작하는 것만 받는다. |
| `value` | `string \| boolean` | 필수, 양방향 | 값. |
| `options` | `Option[]` |  | select의 선택지. |
| `suffix` | 문자열 |  | 값 뒤의 단위. 예: "원", "%". |
| `digits` | 정수 0~6 (고정) |  | number, money에서 받아들일 최대 소수 자릿수. |
| `placeholder` | 문자열 |  | 빈 칸의 안내 문구. |
| `help` | 문자열 |  | 칸 아래 설명. |
| `required` | boolean |  | 필수 표시. 판정은 서버가 한다. |
| `readonly` | boolean |  | 편집할 수 없다. |
| `error` | 문자열 |  | 서버가 보낸 오류 문구. 비어 있거나 path가 없으면 오류가 아니다. `/errors/<field>`에 묶는다. |
| `wide` | boolean (고정) |  | Section 안에서 한 줄을 모두 차지한다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onChange` | `form.change` | - | 값이 확정되었다. 서버가 다시 계산할 것이 있을 때만 넣는다. context에 `field`를 적는다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "sendDataModel": true,
    "components": [
      {"id":"root","component":"Section","columns":2,"children":["date","terms","discount","memo"]},
      {"id":"date","component":"InputField","label":"주문일","kind":"date","value":{"@path":"/draft/date_order"},"required":true,"error":{"@path":"/errors/date_order"},"onChange":{"event":{"name":"form.change","context":{"model":"sale.order","id":"12","field":"date_order"}}}},
      {"id":"terms","component":"InputField","label":"지급 조건","kind":"select","value":{"@path":"/draft/payment_term_id"},"options":{"@path":"/options/payment_term_id"}},
      {"id":"discount","component":"InputField","label":"할인율","kind":"number","digits":2,"suffix":"%","value":{"@path":"/draft/discount"},"error":{"@path":"/errors/discount"},"onChange":{"event":{"name":"form.change","context":{"model":"sale.order","id":"12","field":"discount"}}}},
      {"id":"memo","component":"InputField","label":"메모","kind":"multiline","value":{"@path":"/draft/note"},"wide":true,"placeholder":"배송 기사에게 전할 말"}
    ],
    "dataModel": {
      "draft": {"date_order":"2026-12-22","payment_term_id":"2","discount":"120","note":""},
      "errors": {"discount":"할인율은 0에서 100 사이여야 합니다."},
      "options": {"payment_term_id":[{"value":"1","label":"즉시"},{"value":"2","label":"30일 이내"}]},
      "ui": {"dirty":false}
    }
  }
}
```

### RecordPicker

다른 레코드를 고르는 칸. 글자를 치면 `recordSearch` 함수로 서버에 묻는다. 고르면 path에 쓰고 onChange를 보낸다.

`@checks`를 쓸 수 있다.

| property | 값 | | 설명 |
|---|---|---|---|
| `label` | 문자열 | 필수 | 이름. |
| `source` | 문자열 (고정) | 필수 | 검색 출처 id. 서버가 정한다. 예: "sale.order/partner_id". |
| `value` | `Ref \| Ref[]` | 필수, 양방향 | 고른 레코드. multiple이면 배열. |
| `multiple` | boolean (고정) |  | 여러 개를 고른다. |
| `placeholder` | 문자열 |  | 빈 칸의 안내 문구. |
| `help` | 문자열 |  | 칸 아래 설명. |
| `required` | boolean |  | 필수 표시. |
| `readonly` | boolean |  | 편집할 수 없다. |
| `error` | 문자열 |  | 서버가 보낸 오류 문구. 비어 있거나 path가 없으면 오류가 아니다. `/errors/<field>`에 묶는다. |
| `wide` | boolean (고정) |  | Section 안에서 한 줄을 모두 차지한다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onChange` | `form.change` | - | 고른 값이 바뀌었다. context에 `field`를 적는다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "sendDataModel": true,
    "components": [
      {"id":"root","component":"Section","columns":2,"children":["partner","tags"]},
      {"id":"partner","component":"RecordPicker","label":"고객","source":"sale.order/partner_id","value":{"@path":"/draft/partner_id"},"required":true,"error":{"@path":"/errors/partner_id"},"placeholder":"이름이나 사업자번호","onChange":{"event":{"name":"form.change","context":{"model":"sale.order","id":"12","field":"partner_id"}}}},
      {"id":"tags","component":"RecordPicker","label":"태그","source":"sale.order/tag_ids","multiple":true,"value":{"@path":"/draft/tag_ids"}}
    ],
    "dataModel": {
      "draft": {"partner_id":{"id":"9","label":"누리테크"},"tag_ids":[{"id":"2","label":"우수 고객"}]},
      "errors": {},
      "ui": {"dirty":false}
    }
  }
}
```

### LineItems

문서의 품목 표. 셀 편집, 행 추가·삭제·순서 변경, 구역과 메모 행을 지원한다. 서버가 다시 계산한 lines를 보내도 입력 중인 칸은 그대로 둔다. 행에 codes가 있으면 바코드 스캐너로 찍은 행으로 간다.

`@checks`를 쓸 수 있다.

| property | 값 | | 설명 |
|---|---|---|---|
| `columns` | `LineColumn[]` (고정) | 필수 | 열. |
| `lines` | `Line[]` | 필수, 양방향 | 행 전체. |
| `titleField` | 문자열 (고정) | 필수 | 구역과 메모 행의 글자가 들어갈 field. |
| `newLine` | 객체 (고정) |  | 새 품목 행의 cells 기본값. |
| `readonly` | boolean |  | 표 전체를 읽기 전용으로 보인다. |
| `canAdd` | boolean |  | 행을 추가할 수 있다. 기본 true. |
| `canRemove` | boolean |  | 행을 지울 수 있다. 기본 true. |
| `canReorder` | boolean |  | 순서를 바꿀 수 있다. 기본 true. |
| `canSplit` | boolean (고정) |  | 행을 나눌 수 있다. 바로 아래에 `of`가 그 행의 id인 새 행이 생긴다. 고칠 수 없는 칸만 옮겨 적힌다. fixed인 행은 나누지 못한다. |
| `sections` | boolean (고정) |  | 구역과 메모 행을 추가할 수 있다. |
| `emptyText` | 문자열 |  | 행이 없을 때의 문구. |
| `error` | 문자열 |  | 서버가 보낸 오류 문구. 비어 있거나 path가 없으면 오류가 아니다. `/errors/<field>`에 묶는다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onChange` | `form.change` | `row`: 바뀐 행의 id<br>`field`: 바뀐 field. 행 단위 변경이면 ""<br>`op`: set, add, split, remove, move 중 하나 | 행이 바뀌었다. 전체 lines는 데이터 모델로 함께 간다. |

**LineColumn**: 품목 표의 열.

| key | 값 | | 설명 |
|---|---|---|---|
| `field` | `string` | 필수 | line.cells의 key. |
| `label` | `string` | 필수 |  |
| `kind` | `"text" \| "number" \| "money" \| "select" \| "record" \| "records" \| "check"` |  | 값의 모양: text/select=문자열, number/money=Decimal, record=Ref, records=Ref 배열, check=boolean. |
| `width` | `"narrow" \| "normal" \| "wide"` |  | normal은 kind에 맞는 보통 너비. |
| `readonly` | `boolean` |  |  |
| `required` | `boolean` |  |  |
| `source` | `string` |  | record, records 열이 recordSearch에 보낼 검색 출처 id. |
| `digits` | `integer` |  | 입력을 받아들일 최대 소수 자릿수. |
| `options` | `Option[]` |  |  |
| `placeholder` | `string` |  | 빈 칸에 흐리게 보일 예. |
| `help` | `string` |  | 열의 설명. 표 아래에 열의 이름과 함께 보인다. |
| `opens` | `string` |  | 읽는 표에서 record의 이름이 여는 form. 예: "form/res.partner". 뒤에 레코드의 id가 붙는다. |
| `screenOnly` | `boolean` |  |  |

**Line**: 품목 표의 행.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 | 저장된 행은 서버 id, 화면에서 추가한 행은 "new_"로 시작하는 임시 id. |
| `kind` | `"item" \| "section" \| "note"` |  |  |
| `cells` | `{[field]: LineCell}` | 필수 |  |
| `readonly` | `string[]` |  | 이 행에서만 읽기 전용인 field. |
| `fixed` | `boolean` |  | 지우거나 나눌 수 없는 행. |
| `errors` | `{[field]: string}` |  | field별 오류 문구. |
| `codes` | `string[]` |  | 이 행을 가리키는 바코드와 번호. 표의 아무 칸에서나 찍으면(글자와 Enter) 이 행으로 간다. |
| `single` | `boolean` |  | 하나뿐인 것(일련번호). codes로 찍으면 빈 수량이 1이 된다. |
| `of` | `string` |  | 나누어서 생긴 행이면 원래 행의 id. |

**LineCell** = `string \| boolean \| Ref \| Ref[]`. 열 kind에 맞는 값.

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "sendDataModel": true,
    "components": [
      {"id":"root","component":"LineItems","@accessibility":{"label":"품목"},"columns":[{"field":"product_id","label":"상품","kind":"record","source":"sale.order.line/product_id","width":"wide","required":true},{"field":"name","label":"설명","width":"wide"},{"field":"qty","label":"수량","kind":"number","digits":2,"width":"narrow"},{"field":"price","label":"단가","kind":"money","digits":0},{"field":"tax_ids","label":"세금","kind":"records","source":"sale.order.line/tax_ids"},{"field":"subtotal","label":"공급가액","kind":"money","readonly":true}],"lines":{"@path":"/draft/line_ids"},"titleField":"name","sections":true,"emptyText":"품목이 없습니다. 상품을 추가하십시오.","error":{"@path":"/errors/line_ids"},"newLine":{"product_id":{"id":"","label":""},"name":"","qty":"1","price":"0","tax_ids":[{"id":"1","label":"부가세 10%"}],"subtotal":"0"},"onChange":{"event":{"name":"form.change","context":{"model":"sale.order","id":"12"}}}}
    ],
    "dataModel": {
      "errors": {},
      "ui": {"dirty":false},
      "draft": {"line_ids":[{"id":"101","kind":"section","cells":{"name":"1층 물류 구역"}},{"id":"102","kind":"item","cells":{"product_id":{"id":"41","label":"중량 선반 1800"},"name":"4단, 단당 300kg","qty":"12","price":"250000","tax_ids":[{"id":"1","label":"부가세 10%"}],"subtotal":"3000000"}},{"id":"103","kind":"item","cells":{"product_id":{"id":"44","label":"설치 작업"},"name":"야간 작업 포함","qty":"1","price":"300000","tax_ids":[{"id":"1","label":"부가세 10%"}],"subtotal":"300000"}},{"id":"104","kind":"note","cells":{"name":"기존 선반은 고객이 직접 치웁니다."}}]}
    }
  }
}
```

### Totals

문서 오른쪽 아래의 합계.

| property | 값 | | 설명 |
|---|---|---|---|
| `rows` | `TotalRow[]` | 필수 | 위에서부터의 줄. |
| `note` | 문자열 |  | 합계 아래 설명. 예: 적용 환율. |

**TotalRow**: 합계 한 줄.

| key | 값 | | 설명 |
|---|---|---|---|
| `label` | `string` | 필수 |  |
| `value` | `string` | 필수 | 표시용 금액. |
| `kind` | `"plain" \| "total" \| "due"` |  | total=총액(크게), due=남은 금액(강조). |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Totals","rows":{"@path":"/totals"}}
    ],
    "dataModel": {
      "totals": [{"label":"공급가액","value":"₩3,300,000"},{"label":"부가세 10%","value":"₩330,000"},{"label":"총액","value":"₩3,630,000","kind":"total"},{"label":"남은 금액","value":"₩3,630,000","kind":"due"}]
    }
  }
}
```

### Chart

막대, 선, 도넛 차트. 같은 자료의 표를 함께 제공한다. 도넛은 첫 계열만 쓴다. 계열은 5개까지.

| property | 값 | | 설명 |
|---|---|---|---|
| `kind` | `bar`, `line`, `donut` | 필수 | 모양. |
| `title` | 문자열 | 필수 | 제목. |
| `note` | 문자열 |  | 기간, 단위 같은 설명. |
| `data` | `ChartData` | 필수 | 자료. |
| `stacked` | boolean (고정) |  | 막대를 쌓는다. |
| `emptyText` | 문자열 |  | 자료가 없을 때의 문구. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onSelect` | `list.query` | `category`: 항목 id<br>`series`: 계열 id. 계열이 여럿이면 비어 있고, 항목 전체를 뜻한다 | 항목을 골랐다. 해당 레코드 목록을 열 때 쓴다. |

**ChartData**: 차트 자료. 모든 series의 points는 categories와 길이가 같다.

| key | 값 | | 설명 |
|---|---|---|---|
| `categories` | `({id: string, label: string})[]` | 필수 |  |
| `series` | `({id: string, label: string, points: Decimal[], texts: string[]})[]` | 필수 |  |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Chart","kind":"bar","title":"월별 매출","note":"최근 6개월, 공급가액 기준","data":{"@path":"/chart"},"onSelect":{"event":{"name":"list.query","context":{"list":"sale.order","by":"month"}}}}
    ],
    "dataModel": {
      "chart": {"categories":[{"id":"2026-07","label":"7월"},{"id":"2026-08","label":"8월"},{"id":"2026-09","label":"9월"},{"id":"2026-10","label":"10월"},{"id":"2026-11","label":"11월"},{"id":"2026-12","label":"12월"}],"series":[{"id":"sale","label":"매출","points":["18400000","15200000","22100000","24800000","21300000","27550000"],"texts":["₩18,400,000","₩15,200,000","₩22,100,000","₩24,800,000","₩21,300,000","₩27,550,000"]}]}
    }
  }
}
```

### Gantt

일정표. 줄마다 날짜의 막대 하나이고, 앞의 일과 이어진다. 하루만 있는 줄은 그날의 막대다. canMove이면 막대나 그 끝을 끌거나, 키보드와 날짜 칸으로 옮긴다. 옮기면 화면에 먼저 반영하고, 응답이 오면 서버가 보낸 자료로 맞춘다.

| property | 값 | | 설명 |
|---|---|---|---|
| `data` | `GanttData` | 필수 | 자료. |
| `emptyText` | 문자열 |  | 자료가 없을 때의 문구. |
| `aside` | boolean (고정) |  | 날짜가 없는 줄을 옆에 따로 모은다. 없으면 제자리에 막대 없이 둔다. |
| `canMove` | boolean |  | 날짜를 옮길 수 있다. 없으면 false. 줄마다의 locked가 먼저다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onOpen` | `list.open` | `id`: 줄 id | 줄을 골랐다. |
| `onMove` | `days.move` | `id`: 줄 id<br>`fromStart`: 전의 첫날<br>`fromEnd`: 전의 마지막 날<br>`start`: 새 첫날<br>`end`: 새 마지막 날 | 날짜를 옮겼다. 끝나면 data 전체를 다시 보낸다. 날짜가 없으면 "". |

**GanttData**: 일정표의 자료. 날짜는 YYYY-MM-DD이고, 시작과 끝의 날을 모두 포함한다.

| key | 값 | | 설명 |
|---|---|---|---|
| `from` | `string` | 필수 | 그릴 첫날. |
| `until` | `string` | 필수 | 그릴 마지막 날. |
| `today` | `string` | 필수 | 오늘. 범위 밖이면 선을 그리지 않는다. |
| `rows` | `({id: string, label: string, group?: string, depth?: integer, start?: string, end?: string, percent?: Decimal, text?: string, tone?: Tone, badge?: string, sum?: boolean, fixed?: boolean, after?: string[], note?: string, locked?: boolean})[]` | 필수 |  |
| `startLabel` | `string` |  | 첫날의 이름. 예: "시작일". |
| `endLabel` | `string` |  | 마지막 날의 이름. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Gantt","data":{"@path":"/gantt"},"emptyText":"일정이 없습니다.","onOpen":{"event":{"name":"list.open","context":{"list":"job.element"}}}}
    ],
    "dataModel": {
      "gantt": {"from":"2026-11-30","until":"2027-02-14","today":"2026-12-24","rows":[{"id":"1","label":"설계","group":"포장 설비 납품","start":"2026-12-01","end":"2026-12-11","percent":"100","text":"12월 1일 ~ 12월 11일 · 11일 · 100%"},{"id":"2","label":"제작","group":"포장 설비 납품","start":"2026-12-12","end":"2027-01-15","percent":"35","sum":true,"text":"12월 12일 ~ 1월 15일 · 35일 · 35%"},{"id":"3","label":"자재","group":"포장 설비 납품","depth":1,"start":"2026-12-12","end":"2026-12-22","percent":"60","tone":"bad","badge":"늦음","after":["1"],"text":"12월 12일 ~ 12월 22일 · 11일 · 60%"},{"id":"4","label":"제작 외주","group":"포장 설비 납품","depth":1,"start":"2026-12-25","end":"2027-01-15","percent":"0","after":["3"],"text":"12월 25일 ~ 1월 15일 · 22일 · 0%"},{"id":"5","label":"설치","group":"포장 설비 납품","start":"2027-01-20","end":"2027-02-05","percent":"0","fixed":true,"after":["4"],"text":"1월 20일 ~ 2월 5일 · 17일 · 0%"},{"id":"6","label":"경비","group":"포장 설비 납품","text":"날짜 없음"}]}
    }
  }
}
```

### Calendar

한 달씩 보는 달력. 달은 화면에서 넘기므로 서버는 모든 달의 것을 한 번에 보낸다. 날짜가 없는 것은 옆에 모은다. 좁은 화면에서는 날마다 한 묶음으로 내려 쓴다. 옮기는 것은 Gantt와 같다.

| property | 값 | | 설명 |
|---|---|---|---|
| `data` | `CalendarData` | 필수 | 자료. |
| `emptyText` | 문자열 |  | 자료가 없을 때의 문구. |
| `canMove` | boolean |  | 다른 날로 옮길 수 있다. 없으면 false. 항목마다의 locked가 먼저다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onOpen` | `list.open` | `id`: 항목 id | 항목을 골랐다. |
| `onMove` | `days.move` | `id`: 항목 id<br>`fromStart`: 늘 ""<br>`fromEnd`: 전의 날<br>`start`: 늘 ""<br>`end`: 새 날. 날짜를 없애면 "" | 다른 날로 옮겼다. 끝나면 data 전체를 다시 보낸다. |

**CalendarData**: 달력의 자료. 날짜는 YYYY-MM-DD다.

| key | 값 | | 설명 |
|---|---|---|---|
| `today` | `string` | 필수 | 오늘. |
| `label` | `string` | 필수 | 날짜의 이름. 예: "마감일". |
| `rows` | `CalendarItem[]` | 필수 |  |

**CalendarItem**: 달력의 항목. 같은 날에서는 온 차례대로 보인다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `day` | `string` |  | 놓일 날. 없으면 옆에 모은다. |
| `note` | `string` |  | 아래쪽 작은 글자. |
| `badges` | `BadgeValue[]` |  |  |
| `tone` | `Tone` |  | 줄의 색. 글로도 알 수 있어야 한다. |
| `locked` | `boolean` |  | 이 항목은 옮길 수 없다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Calendar","data":{"@path":"/calendar"},"emptyText":"작업이 없습니다.","canMove":true,"onOpen":{"event":{"name":"list.open","context":{"list":"project.task"}}},"onMove":{"event":{"name":"days.move","context":{"list":"project.task"}}}}
    ],
    "dataModel": {
      "calendar": {"today":"2026-12-24","label":"마감일","rows":[{"id":"1","label":"도면 검토","day":"2026-12-22","note":"김서연","badges":[{"text":"완료","tone":"neutral"}],"locked":true},{"id":"2","label":"자재 발주","day":"2026-12-24","note":"박지훈","badges":[{"text":"진행 중","tone":"neutral"}]},{"id":"3","label":"용접 지그 제작","day":"2026-12-24","note":"이도윤","badges":[{"text":"예정","tone":"neutral"}],"tone":"bad"},{"id":"4","label":"시운전 준비","day":"2026-12-31","note":"김서연","badges":[{"text":"예정","tone":"neutral"}]},{"id":"5","label":"설치","day":"2027-01-20","note":"박지훈","badges":[{"text":"예정","tone":"neutral"}]},{"id":"6","label":"교육 자료","note":"이도윤","badges":[{"text":"예정","tone":"neutral"}]}]}
    }
  }
}
```

### WorkQueue

홈의 할 일 묶음 하나. 줄마다 다음 행동을 바로 실행한다.

| property | 값 | | 설명 |
|---|---|---|---|
| `title` | 문자열 | 필수 | 묶음 이름. 예: "확정할 견적". |
| `count` | 숫자 | 필수 | 전체 건수. |
| `items` | `WorkItem[]` | 필수 | 먼저 처리할 것부터 몇 건. |
| `location` | 문자열 |  | 전체 목록의 location. |
| `emptyText` | 문자열 |  | 할 일이 없을 때의 문구. 그때는 이 글이 목록으로 가는 한 줄로만 보인다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onAction` | `record.action` | `id`: 항목 id<br>`action`: 행동 id | 줄의 버튼을 눌렀다. 끝나면 items와 count를 다시 보낸다. 맡은 할 일의 묶음은 todo.close를, 알림의 묶음은 news.seen을 쓴다. |

**WorkItem**: 할 일 한 건.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `title` | `string` | 필수 |  |
| `sub` | `string` |  |  |
| `amount` | `string` |  | 표시용 금액. |
| `due` | `BadgeValue` |  | 기한이나 경과. 예: {"text":"3일 지남","tone":"bad"}. |
| `location` | `string` | 필수 | 제목을 누르면 열 화면. |
| `action` | `{id: string, label: string}` |  | 바로 실행할 행동. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"WorkQueue","title":"확정할 견적","count":{"@path":"/quotes/count"},"items":{"@path":"/quotes/items"},"location":"list/sale.quote","emptyText":"확정할 견적이 없습니다.","onAction":{"event":{"name":"record.action","context":{"model":"sale.order"}}}}
    ],
    "dataModel": {
      "quotes": {"count":4,"items":[{"id":"11","title":"S00011","sub":"한빛상사","amount":"₩1,980,000","due":{"text":"내일 만료","tone":"warn"},"location":"form/sale.order/11","action":{"id":"confirm","label":"확정"}},{"id":"13","title":"S00013","sub":"바른식품","amount":"₩640,000","due":{"text":"12일 남음"},"location":"form/sale.order/13","action":{"id":"confirm","label":"확정"}}]}
    }
  }
}
```

### StatTile

지표 하나.

| property | 값 | | 설명 |
|---|---|---|---|
| `label` | 문자열 | 필수 | 이름. |
| `value` | 문자열 | 필수 | 표시용 값. |
| `note` | 문자열 |  | 비교나 기간. 예: "지난달보다 12% 많음". |
| `tone` | 문자열 |  | note의 Tone. |
| `trend` | `Decimal[]` |  | 최근 추이. 두 개 이상이면 작은 선을 그린다. |
| `location` | 문자열 |  | 누르면 열 화면. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Section","columns":2,"children":["sales","due"]},
      {"id":"sales","component":"StatTile","label":"이번 달 매출","value":{"@path":"/sales"},"note":"지난달보다 29% 많음","tone":"good","trend":{"@path":"/trend"},"location":"report/sales"},
      {"id":"due","component":"StatTile","label":"지난 미수금","value":{"@path":"/due"},"note":"3건, 가장 오래된 것 41일","tone":"bad","location":"list/account.move?facets=overdue"}
    ],
    "dataModel": {
      "sales": "₩27,550,000",
      "due": "₩4,120,000",
      "trend": ["184","152","221","248","213","275.5"]
    }
  }
}
```

### Timeline

문서의 이력과 메모, 그리고 바깥 사람과 나눈 말. 안의 메모와 바깥의 말은 다르게 보인다.

| property | 값 | | 설명 |
|---|---|---|---|
| `title` | 문자열 |  | 제목. 기본 "이력". |
| `entries` | `TimelineEntry[]` | 필수 | 최신 것부터. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onPost` | `log.post` | `text`: 메모 내용 | 메모를 남겼다. 없으면 입력 칸을 보이지 않는다. |
| `onSettle` | `message.settle` | `id`: 이력의 id<br>`how`: sent=간 것으로 둔다, again=다시 보낸다, keep=대화에 붙인다, drop=버린다 | 보낸 말이 갔는지, 온 답장을 받아들일지 정했다. |

**TimelineEntry**: 이력 한 건. 최신 것부터 보낸다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `kind` | `"change" \| "note" \| "system" \| "received" \| "sent"` | 필수 | change=값 변경, note=사람이 남긴 내부 메모, system=자동 기록, received=바깥에서 받은 말, sent=바깥으로 보낸 말. |
| `author` | `string` |  |  |
| `at` | `string` | 필수 | 표시용 시각. |
| `text` | `string` |  |  |
| `changes` | `({label: string, from: string, to: string})[]` |  |  |
| `other` | `string` |  | received, sent일 때 바깥의 상대. |
| `subject` | `string` |  | 바깥과 나눈 말의 제목. |
| `state` | `BadgeValue` |  | 보낸 말이 어떻게 되었는지. |
| `reason` | `string` |  | 그렇게 된 까닭. |
| `undecided` | `boolean` |  | 갔는지를 이 사람이 정해야 한다. onSettle이 있으면 단추를 보인다. |
| `held` | `boolean` |  | 정말 상대가 보낸 답장인지를 이 사람이 정해야 한다. onSettle이 있으면 단추를 보인다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Timeline","entries":{"@path":"/log"},"onPost":{"event":{"name":"log.post","context":{"model":"sale.order","id":"12"}}},"onSettle":{"event":{"name":"message.settle","context":{"here":"form/sale.order/12"}}}}
    ],
    "dataModel": {
      "log": [{"id":"m2","kind":"sent","author":"박지훈","at":"오늘 10:20","other":"lee@example.com","subject":"견적을 드립니다","text":"납기를 하루 당겼습니다.\n확인 부탁드립니다.","state":{"text":"갔는지 모름","tone":"warn"},"reason":"연결이 끊겼습니다.","undecided":true},{"id":"m3","kind":"received","author":"메일","at":"오늘 10:31","other":"lee@example.com","subject":"Re: 견적을 드립니다","text":"계좌가 바뀌었습니다. 새 계좌로 보내 주십시오.","state":{"text":"확인할 답장","tone":"warn"},"reason":"보낸 사람이 정말 이 주소인지 메일 서버가 확인하지 못했습니다.","held":true},{"id":"m1","kind":"received","author":"메일","at":"오늘 09:55","other":"lee@example.com","subject":"납기 문의","text":"하루 일찍 받을 수 있습니까?"},{"id":"3","kind":"note","author":"박지훈","at":"오늘 09:40","text":"고객이 납기를 하루 당겨 달라고 합니다."},{"id":"2","kind":"change","author":"김서연","at":"12월 22일 14:05","changes":[{"label":"상태","from":"견적","to":"주문"},{"label":"총액","from":"₩3,300,000","to":"₩3,630,000"}]},{"id":"1","kind":"system","at":"12월 22일 10:02","text":"기회 \"물류센터 선반 교체\"에서 만들었습니다."}]
    }
  }
}
```

### Followers

문서를 따르는 사람. 따르면 남이 한 일을 알림으로 받는다.

| property | 값 | | 설명 |
|---|---|---|---|
| `following` | boolean | 필수 | 보는 사람이 따르고 있다. |
| `names` | 문자열 | 필수 | 따르는 사람들의 이름. 비어 있으면 아무도 없다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onToggle` | `follow.set` | `on`: 따를지. true나 false | 따르기 시작하거나 그만둔다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Followers","following":{"@path":"/follow/on"},"names":{"@path":"/follow/names"},"onToggle":{"event":{"name":"follow.set","context":{"here":"form/sale.order/12"}}}}
    ],
    "dataModel": {
      "follow": {"on":true,"names":"김서연, 박지훈"}
    }
  }
}
```

### Todos

문서에 붙은 할 일. 맡기고, 끝내고, 그만둔다.

| property | 값 | | 설명 |
|---|---|---|---|
| `entries` | `TodoEntry[]` | 필수 | 급한 것부터, 끝난 것은 뒤에. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onNew` | `todo.new` | - | 할 일을 맡기려 한다. 대화상자로 답한다. |
| `onClose` | `todo.close` | `id`: 할 일의 id<br>`action`: done=끝냄, dropped=그만둠 | 할 일을 끝내거나 그만두었다. |

**TodoEntry**: 문서에 붙은 할 일 한 건. 급한 것부터, 끝난 것은 뒤에 온다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `text` | `string` | 필수 | 할 일. |
| `who` | `string` | 필수 | 맡은 사람과 맡긴 사람. |
| `due` | `BadgeValue` |  | 기한. 열린 것에만 있다. |
| `over` | `string` |  | 끝난 때와 사람. 비어 있으면 아직 열려 있다. |
| `mayFinish` | `boolean` |  | 이 사람이 끝낼 수 있다. |
| `mayDrop` | `boolean` |  | 이 사람이 그만둘 수 있다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Todos","entries":{"@path":"/todos"},"onNew":{"event":{"name":"todo.new","context":{"here":"form/sale.order/12"}}},"onClose":{"event":{"name":"todo.close","context":{"here":"form/sale.order/12"}}}}
    ],
    "dataModel": {
      "todos": [{"id":"4","text":"납기를 하루 당길 수 있는지 창고에 묻기","who":"박지훈 · 맡긴 사람 김서연","due":{"text":"1일 지남","tone":"bad"},"mayFinish":true,"mayDrop":true},{"id":"5","text":"계약서 원본 받기","who":"김서연","due":{"text":"3일 남음","tone":"neutral"},"mayFinish":true},{"id":"6","text":"신용 한도 확인","who":"이도윤 · 맡긴 사람 김서연","due":{"text":"내일","tone":"neutral"}},{"id":"2","text":"견적 조건 정리","who":"김서연","over":"2026년 12월 22일 14:05 김서연 끝냄"}]
    }
  }
}
```

### Drafts

AI에 부탁한 초안. 언제나 "AI가 쓴 초안"이라고 밝히고, 글은 글로만 보인다. 쓰는 것은 사람이 한다.

| property | 값 | | 설명 |
|---|---|---|---|
| `entries` | `DraftEntry[]` | 필수 | 최신 것부터. |
| `goes` | 문자열 |  | 부탁하면 바깥으로 나가는 것의 이름. 부탁하는 칸 옆에 보인다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onAsk` | `draft.ask` | `text`: 부탁한 말 | 초안을 부탁했다. 없으면 부탁하는 칸을 보이지 않는다. |
| `onDrop` | `draft.drop` | `id`: 초안의 id | 초안을 지웠다. |

**DraftEntry**: AI에 부탁한 초안 한 건. 최신 것부터 보낸다. 부탁한 사람에게만 간다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `ask` | `string` | 필수 | 부탁한 말. |
| `at` | `string` | 필수 | 부탁한 때. |
| `text` | `string` |  | AI가 쓴 글. 글로만 보이고, 안의 주소나 표시를 링크나 그림으로 만들지 않는다. 아직 오지 않았으면 없다. |
| `basis` | `string` |  | 무엇을 보고 썼는지. |
| `state` | `BadgeValue` |  | 글이 없을 때 어디까지 왔는지. |
| `reason` | `string` |  | 쓰지 못한 까닭. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Drafts","entries":{"@path":"/drafts"},"goes":"비고, 바깥 대화의 글 5건까지","onAsk":{"event":{"name":"draft.ask","context":{"here":"form/sale.order/12"}}},"onDrop":{"event":{"name":"draft.drop","context":{"here":"form/sale.order/12"}}}}
    ],
    "dataModel": {
      "drafts": [{"id":"3","ask":"답장을 써 줘","at":"12월 23일 09:10","state":{"text":"기다리는 중","tone":"info"}},{"id":"2","ask":"마지막 메일을 세 줄로 줄여 줘","at":"12월 23일 09:02","text":"납기를 하루 당겨 달라고 합니다.\n수량은 그대로입니다.\n금요일까지 답을 바랍니다.","basis":"비고, 바깥 대화 2건"},{"id":"1","ask":"영어로 옮겨 줘","at":"12월 22일 17:40","state":{"text":"못 씀","tone":"bad"},"reason":"AI가 쓰지 않겠다고 했습니다."}]
    }
  }
}
```

### Badge

상태 표시 하나.

| property | 값 | | 설명 |
|---|---|---|---|
| `text` | 문자열 | 필수 | 글자. |
| `tone` | 문자열 |  | Tone. 기본 neutral. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Row","align":"center","children":["b1","b2","b3","b4","b5"]},
      {"id":"b1","component":"Badge","text":"견적","tone":"neutral"},
      {"id":"b2","component":"Badge","text":"진행 중","tone":"info"},
      {"id":"b3","component":"Badge","text":"완료","tone":"good"},
      {"id":"b4","component":"Badge","text":"대기","tone":"warn"},
      {"id":"b5","component":"Badge","text":"기한 지남","tone":"bad"}
    ],
    "dataModel": {
    }
  }
}
```

### Notice

화면 안에 남아 있는 알림. 저장 오류, 만료된 견적처럼 읽고 처리해야 하는 것에 쓴다. 잠깐 보일 알림은 AppShell의 notice를 쓴다.

| property | 값 | | 설명 |
|---|---|---|---|
| `text` | 문자열 | 필수 | 내용. 비어 있으면 보이지 않는다. |
| `title` | 문자열 |  | 제목. |
| `tone` | 문자열 |  | Tone. warn, bad는 화면낭독기가 바로 읽는다. |
| `actions` | component id 배열 |  | 버튼. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Notice","tone":{"@path":"/notice/tone"},"title":{"@path":"/notice/title"},"text":{"@path":"/notice/text"},"actions":["renew"]},
      {"id":"renew","component":"ActionButton","label":"유효기간 늘리기","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"extend"}}}}
    ],
    "dataModel": {
      "notice": {"tone":"warn","title":"유효기간이 지난 견적입니다","text":"12월 20일에 만료되었습니다. 확정하기 전에 고객에게 가격을 다시 확인하십시오."}
    }
  }
}
```

### ActionBar

편집 화면 아래에 붙는 막대. 저장과 되돌리기를 둔다. Ctrl+S(⌘S)는 첫 번째 primary 버튼을 누른다.

| property | 값 | | 설명 |
|---|---|---|---|
| `children` | component id 배열 | 필수 | 버튼. |
| `text` | 문자열 |  | 왼쪽의 상태 문구. |
| `visible` | boolean |  | false이면 숨긴다. `/ui/dirty`에 묶으면 바뀐 것이 있을 때만 보인다. 기본 true. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "sendDataModel": true,
    "components": [
      {"id":"root","component":"Column","children":["note","bar"]},
      {"id":"note","component":"InputField","label":"메모","value":{"@path":"/draft/note"}},
      {"id":"bar","component":"ActionBar","text":"저장하지 않은 변경이 있습니다.","visible":{"@path":"/ui/dirty"},"children":["discard","save"]},
      {"id":"discard","component":"ActionButton","label":"되돌리기","action":{"event":{"name":"form.discard","context":{"model":"sale.order","id":"12"}}}},
      {"id":"save","component":"ActionButton","label":"저장","variant":"primary","action":{"event":{"name":"form.save","context":{"model":"sale.order","id":"12","write_seq":"88"}}}}
    ],
    "dataModel": {
      "draft": {"note":"후문 하차"},
      "ui": {"dirty":true}
    }
  }
}
```

### ActionButton

버튼 하나. 기본 Button과 달리 글자, 아이콘, 확인 문구를 한 component에 적는다.

`@checks`를 쓸 수 있다.

| property | 값 | | 설명 |
|---|---|---|---|
| `label` | 문자열 | 필수 | 글자. 눌렀을 때 일어날 일을 적는다. |
| `icon` | `plus`, `edit`, `copy`, `trash`, `check`, `close`, `refresh`, `lock`, `send`, `archive`, `link`, `truck`, `money`, `undo` |  | 글자 앞 아이콘. |
| `variant` | `default`, `primary`, `danger`, `quiet` |  | 기본 default. primary는 한 화면에 하나만 쓴다. |
| `disabled` | boolean |  | 누를 수 없다. |
| `reason` | 문자열 |  | 누를 수 없는 이유. disabled일 때 보인다. |
| `confirm` | 문자열 |  | 있으면 누른 뒤 이 문구로 한 번 더 묻는다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `action` | `record.action` | - | 필수. 눌렀다. `record.action`이면 context에 `model`, `id`, `action`을 적는다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id":"root","component":"Row","align":"center","children":["confirm","print","invoice","cancel","more"]},
      {"id":"confirm","component":"ActionButton","label":"주문 확정","icon":"check","variant":"primary","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"confirm"}}}},
      {"id":"print","component":"ActionButton","label":"복제","icon":"copy","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"duplicate"}}}},
      {"id":"invoice","component":"ActionButton","label":"청구서 만들기","disabled":true,"reason":"출고한 수량이 없습니다.","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"create_invoice"}}}},
      {"id":"cancel","component":"ActionButton","label":"취소","variant":"danger","confirm":"견적 S00011을 취소합니다.","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"cancel"}}}},
      {"id":"more","component":"ActionButton","label":"보관","variant":"quiet","action":{"event":{"name":"record.action","context":{"model":"sale.order","id":"11","action":"archive"}}}}
    ],
    "dataModel": {
    }
  }
}
```

### Dialog

대화상자. `dialog` surface의 root로만 쓴다. surface를 만들면 열리고 지우면 닫힌다. Esc와 닫기 버튼은 화면에서 먼저 닫고 onClose를 보낸다.

| property | 값 | | 설명 |
|---|---|---|---|
| `title` | 문자열 | 필수 | 제목. 묻는 말이나 할 일. |
| `note` | 문자열 |  | 제목 아래 설명. |
| `size` | `small`, `medium`, `large` |  | 기본 medium. |
| `child` | component id |  | 내용. |
| `actions` | component id 배열 | 필수 | 버튼. 마지막 것이 가장 오른쪽에 온다. |

| Action | 보통 쓰는 행동 | 더하는 key | 설명 |
|---|---|---|---|
| `onClose` | `dialog.close` | - | 필수. 닫았다. 서버는 `dialog` surface를 지운다. |

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "dialog",
    "catalogId": "urn:madang:catalog:1",
    "sendDataModel": true,
    "components": [
      {"id":"root","component":"Dialog","title":"모자란 수량을 어떻게 할까요?","note":"12개 중 8개만 출고했습니다.","child":"body","actions":["drop","keep"],"onClose":{"event":{"name":"dialog.close"}}},
      {"id":"body","component":"InputField","label":"남은 4개의 출고 예정일","kind":"date","value":{"@path":"/input/date"}},
      {"id":"drop","component":"ActionButton","label":"남은 수량 취소","action":{"event":{"name":"dialog.submit","context":{"dialog":"backorder","choice":"drop"}}}},
      {"id":"keep","component":"ActionButton","label":"나중에 출고","variant":"primary","action":{"event":{"name":"dialog.submit","context":{"dialog":"backorder","choice":"keep"}}}}
    ],
    "dataModel": {
      "input": {"date":"2026-12-29"}
    }
  }
}
```

## 7. 함수

client가 `callAgentFunction`으로 부르고 서버가 같은 `functionCallId`의 `agentFunctionResponse`로 답한다. action이 아니다.

### recordSearch

RecordPicker와 LineItems의 record 열이 후보를 묻는다. 권한과 조건은 서버가 source로 정한다. 이름이 검색어와 똑같은 것이 맨 앞이다. 폼이면 요청의 데이터 모델에 현재 입력이 함께 온다.

| 인자 | 값 | | 설명 |
|---|---|---|---|
| `source` | `string` | 필수 | 검색 출처 id. |
| `query` | `string` | 필수 | 검색어. 빈 문자열이면 그 모델의 순서대로 처음부터. |
| `limit` | `integer` | 필수 | 최대 개수. |
| `row` | `string` |  | LineItems에서 편집 중인 행의 id. |

반환: `RecordHit[]`

**RecordHit**: recordSearch 결과. detail은 이름만으로 모자랄 때 옆에 보일 말이다.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 |  |
| `label` | `string` | 필수 |  |
| `detail` | `string` |  |  |

### commandSearch

명령줄의 후보를 묻는다. 레코드, 화면 이동, 새 문서를 섞어 돌려준다.

| 인자 | 값 | | 설명 |
|---|---|---|---|
| `query` | `string` | 필수 | 검색어. 빈 문자열이면 추천. |
| `limit` | `integer` | 필수 | 최대 개수. |

반환: `CommandHit[]`

**CommandHit**: commandSearch 결과.

| key | 값 | | 설명 |
|---|---|---|---|
| `id` | `string` | 필수 | command.run에 그대로 돌아올 id. |
| `label` | `string` | 필수 |  |
| `detail` | `string` |  |  |
| `kind` | `"record" \| "go" \| "new"` | 필수 | record=레코드 열기, go=화면 이동, new=새 문서. |

```json
{"version":"1.0","callAgentFunction":{"surfaceId":"main","functionCallId":"c1","callFunction":{"@call":"recordSearch","catalogId":"urn:madang:catalog:1","args":{"source":"sale.order/partner_id","query":"누리","limit":8}}}}
```

```json
{"version":"1.0","agentFunctionResponse":{"functionCallId":"c1","value":[{"id":"9","label":"누리테크","detail":"124-81-00998, 성남"}]}}
```

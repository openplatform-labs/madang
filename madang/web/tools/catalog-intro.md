# Madang catalog

`web/tools/gen-docs.mjs`가 만든 문서다. 고칠 것은 `web/tools/catalog-defs.mjs`, `catalog-shapes.mjs`, `catalog-intro.md`에서 고친다. 예시는 모두 공식 A2UI v1.0 schema와 이 catalog로 검증했다(`node test/validate.mjs`).

- catalog id: `urn:madang:catalog:1` (모든 `createSurface.catalogId`에 이 값을 쓴다)
- schema: `web/src/catalog.json`. 기본 18종 + 우리 {{count}}종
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
{{actions}}

## 4. 화면 조립 예

- 홈: `Column` > `PageHeader`, `Section`(columns 4) > `StatTile`…, `Section`(columns 2) > `WorkQueue`…
- 보고서: `Column` > `PageHeader`, `Section`(columns 4) > `InputField`…, `PeriodBar`, (`Chart`), `DataTable`
- 목록: `Column` > `PageHeader`, `FilterBar`, 그리고 `DataTable`, `Board`, `Chart` 중 하나
- 문서 읽기: `Column` > `PageHeader`, `RelatedLine`, (`Notice`), `StageTrack`, `FlowStrip`, `Split`. `Split.main`은 `Column` > `Section`…, `LineItems`(readonly), `Totals`. `Split.side`는 `Timeline`
- 문서 편집: 위와 같고 `Section`에 `InputField`와 `RecordPicker`, 맨 아래에 `ActionBar`

기본 component 중 화면에 쓰는 것은 `Column`, `Row`, `Text`, `Tabs`, `Divider` 정도다. `List`의 `align`과 `Text`의 `weight`는 CSP가 막는 inline style을 쓰므로 보내지 않는다. `Icon`은 외부 글꼴이 필요하므로 보내지 않는다. 입력은 기본 `TextField` 대신 `InputField`를 쓴다. 그쪽에는 필수, 읽기 전용, 서버 오류, `form.change`가 없다.

기본 것과 비슷한 우리 component가 있는 까닭: `InputField`와 `ActionButton`은 기본 `TextField`와 `Button`이 표현하지 못하는 것 때문이고, `Split`은 본문 옆 이력 배치 때문이다.

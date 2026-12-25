# 플랫폼 분석: ORM 주변부 (모듈, base, http, web RPC, mail)

- 대상: Odoo 20.0 FINAL (`odoo/release.py`), 로컬 사본 `odoo`
- 경로 표기: 모두 `odoo/` 저장소 루트 기준. 반복되는 긴 경로는 아래 약어를 쓴다.
  - `B/` = `odoo/addons/base/models/`
  - `W/` = `addons/web/`, `WS/` = `addons/web/static/src/`
  - `M/` = `addons/mail/models/`
- 성격: 동작 설명서다. 소스, docstring, 뷰 XML, 도움말 문구는 옮기지 않았다. 식별자와 `파일:줄`만 인용한다.
- 확인 방법: 코드 정독만 했다. 서버를 실행하거나 테스트를 돌리지 않았다. 확인하지 못한 항목은 14장에 모았다.

## 0. 먼저 볼 결론

1. **접근 제어는 20.0에서 `ir.access` 한 모델로 통합됐다.** 판정식은 `OR(내 그룹의 permission 도메인) AND AND(모든 restriction 도메인)` 이고, permission이 하나도 없으면 거부다 (`odoo/orm/models.py:3607`).
2. **웹 클라이언트의 데이터 통로는 사실상 5개다.** `web_search_read`, `web_read`, `web_save`, `web_read_group`, `onchange`. 여기에 버튼 호출(`call_button`)과 액션 로드(`/web/action/load`)가 붙는다.
3. **모든 읽기는 "명세(specification) 트리"로 요청한다.** 서버는 요청받은 필드만 돌려준다. A2UI의 데이터 모델 갱신 단위로 그대로 쓸 수 있는 구조다.
4. **화면은 "뷰 정의 + 필드 메타데이터 + 레코드 값 + 조건식"의 합성이다.** `invisible`/`readonly`/`required`는 클라이언트가 레코드 값으로 평가한다. 새 구현에서는 서버가 평가해 A2UI 메시지로 내보내는 편이 단순하다.
5. **변경 이력은 트랜잭션 커밋 직전에 한 번 만들어진다.** 한 트랜잭션에서 같은 필드를 여러 번 바꿔도 처음 값과 마지막 값만 남는다 (`M/mail_track_mixin.py:76`, `:133`).

---

## 1. 모듈 시스템

### 1.1 매니페스트

`odoo/modules/module.py`

| 항목 | 규칙 | 근거 |
|---|---|---|
| 이름 | `^\w{1,256}$`에 맞아야 한다 | `odoo/modules/module.py:56`, 클래스 `Manifest`는 `:179` |
| 기본값 | `depends=[]`, `data=[]`, `demo=[]`, `auto_install=False`, `installable=True`, `sequence=100`, `version='1.0'` | `:60-98` |
| 암묵적 의존 | `base`가 아닌 모듈의 `depends`가 비어 있으면 `['base']` | `:450-505` `_load_manifest` |
| `auto_install` | `True`면 전체 의존 집합, 리스트면 그 부분집합(반드시 `depends`에 포함) | 같은 곳 |
| 버전 | 시리즈가 없으면 앞에 붙인다. `1.0` → `20.0.1.0` | `:579` `adapt_version` |
| 중복 이름 | addons 경로에서 먼저 나온 것이 이긴다 | `:369` `all_addon_manifests` |

### 1.2 의존 그래프

`odoo/modules/module_graph.py`

- `depth` = `base`까지의 최장 경로 길이 (`:175`). 순회 순서는 `(phase, depth, order_name)` (`:224`).
- 따라서 의존 대상이 항상 먼저 로드된다. `depth(m) > depth(d)`가 모든 `d ∈ depends(m)`에 대해 성립한다.
- 의존 대상이 없으면 해당 모듈과 그것에 의존하는 모듈을 경고와 함께 제외한다 (`:257`, `:311`).
- 순환은 감지해서 건너뛴다 (`:271`).

### 1.3 모듈 상태

상태: `uninstallable`, `uninstalled`, `installed`, `to install`, `to upgrade`, `to remove` (`B/ir_module.py:144`).

| 전이 | 조건과 효과 | 근거 |
|---|---|---|
| uninstalled → to install | `button_install`. 의존 모듈도 함께 표시. 이후 자동 설치 후보를 고정점까지 반복 추가 | `B/ir_module.py:415-433` |
| (자동 설치 조건) | 필수 의존이 모두 {installed, to install, to upgrade}이고 그중 하나 이상이 to install | `B/ir_module.py:417-421` |
| (거부 조건) | 상호 배제 모듈이 함께 있거나, 배타 카테고리에서 서로 의존하지 않는 모듈이 함께 설치됨 | `B/ir_module.py:438-471` |
| installed → to upgrade | `button_upgrade`. 설치된 하위 의존 모듈까지 전파 | `B/ir_module.py:713-756` |
| installed → to remove | `button_uninstall`. 이 모듈에 의존하는 모듈까지 전파 | `B/ir_module.py:677-690` |
| to * → 원상 | `button_reset_state` (중단된 작업 복구) | `B/ir_module.py:496-500` |

즉시 실행 버튼은 레지스트리 락, 모듈 테이블 락, cron 락을 잡은 뒤에만 진행한다 (`B/ir_module.py:609-648`).

### 1.4 로딩 순서 (모듈 1개)

`odoo/modules/loading.py:115-303` `load_module_graph`

1. (업그레이드) 사전 마이그레이션
2. 파이썬 import
3. (설치) `pre_init_hook`
4. 모델 등록, 스키마 생성/변경
5. 데이터 파일을 매니페스트 순서대로 로드. 파일마다 flush (`:44`)
6. 데모 데이터. 실패해도 savepoint로 격리되고 모듈 설치는 유지 (`:63`)
7. 사후 마이그레이션, 필드 그룹 반영, 번역
8. (설치) `post_init_hook` 또는 (업그레이드) 뷰 재검증
9. `state='installed'` 기록 후 커밋

전체 부팅은 `load_modules` (`:320`)다. `base` 로드 → 상태 표시 → 표시된 모듈을 더 이상 변화가 없을 때까지 로드 → 고아 외부 ID 정리 → 제거(역순, `:528`) → 후크 순서다.

### 1.5 외부 ID (`ir.model.data`)

- `(module, name)`이 유일하다 (`B/ir_model.py:2330`). `name`에 공백을 쓸 수 없다 (`:2329`).
- 대상은 `(model, res_id)` 쌍이다. `noupdate=True`면 업그레이드 때 값을 덮지 않는다 (`:2326`).
- 새 구현에서 시드 데이터의 멱등성을 보장하는 최소 장치다. `module.name` 문자열 키로 유지할 것을 권한다.

---

## 2. 접근 제어 (`ir.access`)

### 2.1 모델

`B/ir_access.py:64`

| 필드 | 타입 | 규칙 |
|---|---|---|
| `name` | char | 필수 |
| `model_id` | m2o `ir.model` | 필수 |
| `group_id` | m2o `res.groups` | 비어 있으면 `restriction`, 있으면 `permission` |
| `operation` | selection | `c`,`r`,`u`,`d`의 공집합이 아닌 부분집합 15개 (`:16-33`) |
| `domain` | char | 비어 있으면 "모든 레코드" |
| `kind` | 계산 | `group_id` 유무로 결정 (`:129`) |
| `active` | bool | 기본 True |

작업 대응: `read`=r, `write`=u, `create`=c, `unlink`=d (`:35`).

### 2.2 판정식

`odoo/orm/models.py:3607-3650` `_access_domain`

```text
P = { a.domain | a ∈ access(model, op), a.group ∈ 사용자 그룹 폐포 }
R = { a.domain | a ∈ access(model, op), a.group 없음 }
allowed(rec) = superuser  OR  ( (∃ p ∈ P. rec ∈ p)  AND  (∀ r ∈ R. rec ∈ r)
                               AND (상속 위임(_inherits) 부모의 allowed) )
```

- `P`가 비면 전부 거부한다.
- superuser 환경은 검사를 건너뛴다 (`:3473`).
- 빈 레코드셋에 대한 검사는 "모델 수준 검사"다. 도메인이 상수 거짓일 때만 거부한다 (`:3488-3499`).
- 도메인은 보관(archived) 레코드도 포함해 superuser 권한으로 평가한다 (`:3507`). 규칙 자체가 권한 때문에 실패하지 않게 하려는 것이다.
- 도메인 연산자 `access`는 다른 모델의 판정에 위임한다. 예: 주문 줄은 `order_id`의 read 가능 여부를 따른다 (`B/ir_access.py:186`).
- 평가 변수는 `user`, `time`, `company_ids`(활성화한 회사들), `company_id`뿐이다 (`B/ir_access.py:312`).

**계산 예.** 영업사원 A(그룹: 본인 문서만), 활성 회사 {1}. `sale.order` 규칙이 permission `user_id = user or False`, restriction `company_id in company_ids`일 때:

| 주문 | user_id | company_id | P | R | 결과 |
|---|---|---|---|---|---|
| S1 | A | 1 | 참 | 참 | 허용 |
| S2 | A | 2 | 참 | 거짓 | 거부 |
| S3 | B | 1 | 거짓 | 참 | 거부 |
| S4 | 없음 | 1 | 참 | 참 | 허용 |

### 2.3 필드 수준

`_has_field_access` (`odoo/orm/models.py:2724`): 필드에 `groups`가 있으면 해당 그룹만 읽고 쓸 수 있다. `.`은 모두 거부를 뜻한다. superuser는 통과한다.

### 2.4 규칙 변경 시

규칙을 만들거나 바꾸거나 지울 때는 먼저 이전 권한으로 밀린 재계산을 끝내고, 그 다음 접근 캐시를 비운다 (`B/ir_access.py:218-256`). 모듈이 제공한 규칙을 고칠 때는 사본을 만들고 원본을 비활성화하는 경로가 있다 (`:261` `customize`).

### 2.5 실제 규칙 패턴 (모듈별 `security/ir.access.csv`)

| 모듈 | 규칙 수 | restriction | 도메인 있음 |
|---|---|---|---|
| base | 141 | 9 | 28 |
| product | 44 | 7 | 8 |
| crm | 34 | 2 | 6 |
| sale | 54 | 5 | 20 |
| purchase | 35 | 4 | 9 |
| stock | 90 | 16 | 16 |
| account | 124 | 17 | 19 |

반복되는 형태는 5가지뿐이다. 새 구현은 문자열 표현식 대신 열거형으로 충분하다.

1. 회사 일치: `company_id in company_ids` (주문, 이동, 전표)
2. 회사 일치 또는 공용: `company_id in company_ids + [False]` (리드, 재고 수량, 위치)
3. 상위 회사 공유: `company_id parent_of company_ids or False` (제품, 연락처, 계정, 세금)
4. 본인 문서: `user_id = user or False`
5. 헤더 위임: `(order_id, access, read)`

---

## 3. 사용자, 그룹, 회사

### 3.1 그룹

`B/res_groups.py`

- `implied_ids`의 반사적 추이 폐포가 `all_implied_ids`다 (`:368`). 사용자의 유효 그룹은 직접 그룹들의 폐포 합집합이다 (`B/res_users.py:492`).
- 사용자 유형 그룹(internal, portal, public)은 서로 배타적이다 (`B/res_groups.py:408`, `:418`). 한 그룹이 배타적인 두 그룹을 함의할 수 없다 (`:91`). 한 사용자가 두 유형에 속할 수 없다 (`:125`, `B/res_users.py:641`).
- 관리자는 항상 1명 이상이어야 한다 (`B/res_groups.py:176`, `B/res_users.py:656`).
- `group_no_one`은 보안 그룹이 아니라 디버그 모드 표시용이다 (`B/res_users.py:1219`).

기본 계층: `group_system` → `group_erp_manager` → `group_user` (`odoo/addons/base/security/base_groups.xml:26-46`).

### 3.2 사용자

`B/res_users.py`

- `res.partner`에 위임 상속한다 (`:176`). 이름, 이메일, 언어, 시간대는 연락처 필드다.
- `login`은 유일하다 (`:276`).
- 현재 회사는 허용 회사에 포함돼야 한다: `company_id ∈ company_ids` (`:601`).
- 비밀번호는 pbkdf2_sha512, 60만 회 이상으로 저장한다 (`:89`, `:1329`).
- 일반 사용자가 자기 레코드에서 바꿀 수 있는 필드는 `user_writeable` 표시가 있는 것뿐이다 (`:664`).
- superuser는 활성화할 수 없고, 자기 자신은 비활성화할 수 없다 (`:694`).

**로그인 제한** (`:1350`, `:1418-1442`): 출발지 IP별 메모리 카운터다. 실패 횟수가 임계값 이상이고 마지막 실패 후 경과 시간이 지연 시간 미만이면 시도 자체를 거부한다. 성공하면 카운터를 지운다.

- DB 생성 시 임계값 파라미터를 **10**으로 심는다 (`B/ir_config_parameter.py:28`). 파라미터가 없을 때의 코드 기본값은 **5**다 (`B/res_users.py:1437`). 지연은 60초다.

### 3.3 회사

`B/res_company.py`

- 회사는 연락처 1개에 대응한다 (`:95`). 이름은 연락처에서 온다 (`:86`).
- 상하위 회사 트리이며 상위 회사는 생성 후 바꿀 수 없다 (`:404`).
- 지점의 통화는 루트 회사와 같아야 한다 (`:173`, `:471-477`).
- 회사를 보관하면 지점도 보관된다 (`:426`). 활성 사용자의 기본 회사는 보관할 수 없다 (`:454-468`).
- 회사를 만들면 만든 사용자의 허용 회사에 추가된다 (`:388`).

클라이언트의 회사 전환은 컨텍스트 `allowed_company_ids`로 전달되고, 첫 항목이 현재 회사다. 이 값은 접근 규칙 평가 변수가 된다 (`B/ir_access.py:308`).

---

## 4. 시퀀스 (`ir.sequence`)

`B/ir_sequence.py`

| 필드 | 기본값 | 비고 |
|---|---|---|
| `code` | - | 조회 키 |
| `implementation` | `standard` | `standard`는 결번 허용, `no_gap`은 결번 없음 |
| `prefix`, `suffix` | - | 날짜 토큰 치환 |
| `padding` | 0 | 0 채움 자릿수 |
| `number_next` | 1 | |
| `number_increment` | 1 | 0은 거부 |
| `company_id` | 현재 회사 | 비어 있으면 공용 |
| `use_date_range` | False | 기간별 하위 시퀀스 |

- 결과 = `치환(prefix) + 0채움(번호, padding) + 치환(suffix)` (`:263`).
- 토큰: `year, month, day, y, doy, woy, weekday, h24, h12, min, sec, isoyear, isoy, isoweek`. 앞에 `range_`(기간 시작 기준) 또는 `current_`(현재 시각 기준)를 붙일 수 있다 (`:241-250`).
- `next_by_code` (`:302`): 회사 전용 시퀀스를 공용보다 우선한다. 없으면 값 없이 끝난다(오류 아님).
- `no_gap` (`:57`): 행을 즉시 락으로 잡고 같은 트랜잭션에서 증가시킨다. 트랜잭션이 취소되면 번호도 되돌아간다. 락을 못 잡으면 실패한다.
- 기간별: 날짜를 포함하는 기간이 없으면 해당 연도 전체를 자동 생성하되, 이웃 기간과 겹치지 않게 자른다 (`:267`). `(sequence, from, to)`는 유일하다 (`:324`).

**예.** `prefix="S"`, `padding=5`, 다음 번호 42 → `S00042`. `prefix="INV/%(year)s/"`, `padding=4`, 다음 번호 7, 2026년 → `INV/2026/0007`. 자릿수를 넘으면 자르지 않는다: `padding=2`, 번호 123 → `123`.

**이식 메모.** 단일 프로세스에서 쓰기 트랜잭션을 직렬화하면 `standard`도 결번 없이 구현된다. 두 방식의 구분은 필요 없다.

---

## 5. 메뉴와 액션

### 5.1 메뉴 (`ir.ui.menu`)

`B/ir_ui_menu.py`

- 필드: `name`, `sequence`(기본 10), `parent_id`, `group_ids`, `action`(5종 액션 중 하나에 대한 참조, `:35`), `web_icon`.
- 표시 조건 (`:70` `_visible_menu_ids`):
  1. 메뉴에 그룹이 없거나 사용자 그룹과 교집합이 있다.
  2. 액션이 있으면 대상 모델을 읽을 수 있어야 한다.
  3. 액션이 없는 폴더는 보이는 자손이 하나 이상 있어야 보인다. 액션 대상을 읽을 수 없는 메뉴도 보이는 자손이 있으면 폴더로 보인다 (`:117-130`).
  4. 상위 메뉴가 그룹 때문에 막히면 하위 메뉴는 `_visible_menu_ids` 결과에는 남지만, `load_menus`가 최상위에서 닿지 않는 메뉴를 버린다 (`:251-253`). 화면에 나가는 메뉴 집합은 항상 조상까지 닫혀 있다.
- `load_menus` (`:230`)는 `id → {id, name, app_id, action_model, action_id, action_path, children}` 평면 사전을 준다. 최상위 메뉴가 앱이며, 앱의 액션은 첫 자손의 액션이다 (`W/models/ir_ui_menu.py:12`).

### 5.2 액션

공통 필드는 `name`, `type`, `path`(URL 조각, 전체 액션에서 유일), `help`, `binding_model_id`/`binding_type`/`binding_view_types`다 (`B/ir_actions.py:67-104`).

| 타입 | 핵심 필드 | 의미 |
|---|---|---|
| `ir.actions.act_window` | `res_model`, `views`, `domain`, `context`, `target`, `limit`(80), `search_view_id`, `res_id`, `group_ids` | 모델 화면 열기 (`:291-318`) |
| `ir.actions.act_window_close` | - | 대화상자 닫기 (`:407`) |
| `ir.actions.act_url` | `url`, `target` | 주소 열기, 다운로드 (`:424-434`) |
| `ir.actions.server` | `state`, `model_id`, `group_ids` | 서버 측 작업 (`:546`) |
| `ir.actions.client` | `tag`, `params` | 클라이언트 등록 화면 (`:1480-1497`) |
| `ir.actions.report` | - | 인쇄. 이번 분석에서 내부를 읽지 않음 |

- `target`: `current`, `new`(대화상자), `fullscreen`, `main`(기존 화면 이력 비움) (`:300`).
- `views` 계산 (`:260-281`): `view_ids`에 명시된 순서 → 남은 모드 중 `view_id`의 타입 → 나머지 `view_mode` 순서.
- 서버 액션 권한 (`:1250-1277`): 액션에 그룹이 있으면 그 그룹 소속 여부만 본다. 그룹이 없으면 대상 모델과 레코드의 write 권한을 본다.
- 바인딩된 액션은 화면의 "작업"/"인쇄" 메뉴에 나온다. 그룹과 대상 모델 read 권한으로 거른다 (`:142-166`).

---

## 6. 뷰 저장, 결합, 후처리

### 6.1 저장과 선택

`B/ir_ui_view.py`

- 타입: `list, form, graph, pivot, calendar, kanban, search, card, qweb` (`:157-165`). `activity`는 mail 모듈이 더한다. 20.0에서 `card`가 독립 타입이 됐다.
- 기본 뷰 = 같은 모델, 같은 타입, `mode=primary` 중 `priority`(기본 16)가 가장 낮은 것 (`:705-718`).
- 없으면 필드 정의로 즉석 생성한다: form은 전체 필드 2열, list/kanban/search는 대표 이름 필드 하나 (`:2849-2977`).

### 6.2 상속 결합

- `extension` 뷰는 부모에 변경 명세를 적용한다. `primary` 뷰는 결합된 부모의 복사본에서 새 뷰를 만든다.
- 적용 순서는 `priority, id` 오름차순의 깊이 우선이다. `primary` 자식은 `extension`을 모두 적용한 뒤 처리한다 (`:740-799`, `:986-1057`).
- 위치 종류: 앞, 뒤, 안, 교체, 속성 변경, 이동 (`odoo/tools/template_inheritance.py:159-333`).

### 6.3 사용자별 후처리

캐시된 결합 결과(모든 그룹용)에 사용자별 처리를 한다. 이하 줄 번호는 `B/ir_ui_view.py` 기준이다 (`B/ir_ui_view.py:3214-3252`).

1. 모델 read 권한 확인
2. 그룹이 맞지 않는 노드 제거 (`:1348-1398`)
3. 권한에 따라 `create`/`edit`/`delete`를 끔. 그룹 기준이 m2o인 칸반은 열 생성/수정/삭제도 끔 (`:1400-1419`)
4. 관계 필드에 `can_create`, `can_write` 표시 (`:1403-1407`)
5. 디버그 전용 노드 처리 (`:1450-1458`)

추가 처리:

- 뷰에 없는데 조건식이나 도메인이 참조하는 필드는 자동으로 추가된다 (`:1563` `_add_missing_fields`).
- 같은 화면의 계산 필드가 의존하는 필드에는 `on_change` 표시를 붙인다 (`:1611-1637`).
- form 안의 x2many에 하위 뷰가 없으면 기본 list/kanban 뷰를 끼워 넣는다 (`:1639-1663`, `:1699-1711`).

### 6.4 `get_views` 응답

`B/ir_ui_view.py:2981-3051`. 클라이언트가 화면을 처음 열 때 한 번 부른다 (`WS/views/view_service.js:102`).

```text
{ views:  { <type>: { arch, id, toolbar?{print[], action[]}, filters?[] } },
  models: { <model>: { fields: { <name>: {type, string, required, readonly, selection, relation, ...} } } } }
```

### 6.5 검증

저장할 때 필드 존재, 버튼 메서드 존재와 공개 여부, 도메인 필드, 그룹 이름을 검사한다 (`B/ir_ui_view.py:441`, `:1846-2180`). 밑줄로 시작하는 메서드는 버튼으로 부를 수 없다 (`:2104`).

**이식 메모.** 뷰 정의를 Rattle 타입 값으로 두면 이 검증 대부분을 컴파일 시점이나 기동 시점의 전수 검사로 옮길 수 있다. XML 상속은 필요 없다.

---

## 7. 부가 저장소

### 7.1 첨부 (`ir.attachment`)

`B/ir_attachment.py`

- 내용은 SHA-1로 주소를 정해 파일로 저장한다: `<앞 2자리>/<전체 해시>` (`:158-161`, `:470-475`). 같은 내용은 한 파일을 공유한다.
- `ir_attachment.location` 파라미터가 `db`면 DB에 저장한다. 기본은 파일이다 (`:114`).
- 권한 (`:699-759`): `res_model/res_id`가 있으면 그 레코드의 권한을 따른다. `res_field`가 있으면 필드 권한도 본다. 연결 레코드가 없으면 작성자와 시스템 관리자만 접근한다. 생성할 때 대상 레코드의 write 권한이 필요하다 (`:1018-1021`).
- `public` 또는 `access_token` 일치면 권한 검사 없이 내려받는다 (`:1228-1235`).
- HTML/XML 계열은 뷰 쓰기 권한이 없는 사용자가 올리면 `text/plain`으로 바꾼다 (`:567-575`). 스크립트 실행을 막는 장치다.
- 삭제는 DB 먼저, 파일 나중이다 (`:977-987`). 파일은 표시만 하고 나중에 수거한다 (`:250`, `:265`).

### 7.2 설정값 (`ir.config_parameter`)

`B/ir_config_parameter.py`: 문자열로 저장하고 `get_bool/int/float/str`로 읽는다 (`:100-129`). 해석에 실패하면 경고 후 기본값을 준다 (`:146-150`). `database.secret`, `database.uuid` 등 기본 키는 이름을 바꾸거나 지울 수 없다 (`:23-30`, `:163-173`).

### 7.3 기본값 (`ir.default`)

`B/ir_default.py`: `(field, user, company, condition)` 범위별 JSON 값이다. 조회 우선순위는 `사용자 지정 → 회사 지정 → 전체` 순이고 먼저 찾은 값이 이긴다 (`:181-207`). PostgreSQL 오름차순에서 NULL이 뒤로 가는 성질에 의존한 정렬이다.

### 7.4 즐겨찾기 필터 (`ir.filters`)

`B/ir_filters.py`: `name`, `user_ids`(비면 전체 공유), `domain`, `context`(그룹 기준 포함), `sort`(JSON), `model_id`, `action_id`, `is_default` (`:16-29`). 조회는 "현재 액션 또는 전역"과 "내 것 또는 공유"의 교집합이다 (`:121-141`).

### 7.5 설정 화면 (`res.config.settings`)

필드 이름 접두어로 저장 위치를 정한다: `default_*`→`ir.default`, `group_*`→그룹 함의 추가/제거, `module_*`→모듈 설치, `config_parameter` 속성→설정값 (`B/res_config.py:98-147`, `:290-345`). 관리자만 실행한다 (`:363`).

---

## 8. 예약 작업 (`ir.cron`)

`B/ir_cron.py`

**필드** (`:108-126`): `ir_actions_server_id`(위임), `user_id`, `active`, `interval_number`(1 이상), `interval_type`(minutes/hours/days/weeks/months), `nextcall`, `lastcall`, `priority`(기본 5, 작을수록 먼저), `failure_count`, `first_failure_date`. 즉시 실행 요청은 `ir.cron.trigger(cron_id, call_at)`에 쌓는다.

**실행 대상**: `active`이고 (`nextcall ≤ now` 또는 `call_at ≤ now`인 트리거 존재) (`:287-297`). 순서는 `failure_count, priority, id` (`:306`).

**한 작업의 처리** (`:402-458`, `:461-571`)

1. 행을 잠근다. 이미 잠겼으면 건너뛴다 (`:368`). 한 작업은 동시에 한 번만 실행된다.
2. 지난 트리거를 지운다.
3. 작업이 진행률 API로 남은 건수를 알리면 반복 실행한다. 10회를 채우고 120초도 지나면 멈춘다. 진행률을 알리지 않는 작업은 1회로 끝난다 (`:35-36`, `:498-501`).
4. 결과에 따라 다음 일정을 정한다.

| 결과 | 조건 | 다음 일정 |
|---|---|---|
| fully done | 성공, 남은 건수 0 | `nextcall`을 간격만큼 반복해서 더해 현재보다 뒤로 (`:656-678`) |
| partially done | 남은 건수가 있는데 처리량이 0이 됐거나, 반복 한도에 도달 | 즉시 트리거 추가 (`:681-690`) |
| failed | 예외가 났고 그 회차에 진행 없음, 또는 진행 없이 연속 3회 시간 초과 | 간격만큼 뒤로 + `failure_count` 증가 |

- **비활성화**: 연속 실패 5회 이상 **그리고** 첫 실패 후 7일 초과 (`:38-39`, `:594-600`). 성공하면 둘 다 초기화한다 (`:627-630`).
- 간격 더하기는 작업 사용자의 시간대에서 한다. 일광 절약 시간이 바뀌어도 "매일 03:00"이 유지된다 (`:663-671`).

**예.** `nextcall = 12-20 03:00`, 간격 1일, 현재 `12-24 10:00` → 한 번만 실행하고 `nextcall = 12-25 03:00`. 밀린 횟수만큼 반복하지 않는다.

---

## 9. HTTP 계층

### 9.1 요청 흐름

`odoo/http/router.py`

1. 세션과 DB 결정 (`:506`)
2. 정적 파일이면 바로 응답
3. 라우트 매칭, `readonly` 라우트는 읽기 전용 커서로 시작하고 쓰기가 필요하면 다시 실행 (`:417-430`)
4. 인증 → 사전 처리 → 메서드 실행 → 사후 처리 (`:596`)
5. 커밋. 실패하면 재시도하거나 롤백

### 9.2 디스패처

`odoo/http/dispatcher.py`

| 타입 | 입력 | 오류 표현 |
|---|---|---|
| `http` (`:226`) | 쿼리, 폼 | HTTP 상태. 안전하지 않은 메서드는 CSRF 토큰 필수 (`:246-261`) |
| `jsonrpc` (`:315`) | `{jsonrpc, id, params}` | 상태는 200. 본문 `error{code, message, data}`. 코드 0 일반, 404 없음, 100 세션 만료 (`:386-396`) |
| `json2` (`:414`) | 순수 JSON 본문 | 실제 HTTP 상태 |

인증 방식: `user`(기본), `public`, `none`, `bearer` (`odoo/http/routing_map.py:122`, `:298`, `B/ir_http.py:319-385`).

### 9.3 세션

`odoo/http/session.py`

- 수명 7일 (`:39`). 3시간마다 식별자를 부분 교체하고 이전 것은 120초 동안 더 받는다 (`:53`, `:62`).
- 쿠키 `session_id`, HttpOnly.
- **세션 토큰**: 사용자 정보(id, login, 비밀번호 해시, active)와 DB 비밀값을 키로 세션 식별자를 HMAC-SHA256한 값이다 (`B/res_users.py:972-1025`). 비밀번호를 바꾸면 기존 세션이 모두 무효가 된다.
- **CSRF 토큰**: 세션 식별자 앞부분과 만료 시각의 HMAC에 만료 시각을 붙인 형태다 (`odoo/http/requestlib.py:236-284`).

### 9.4 재시도

`odoo/http/retrying.py:27`: 직렬화 실패, 락 실패, 동시성 오류는 최대 5회 시도한다. n번째 실패 후 대기 시간은 `uniform(0, 2^n)`초다(상한 2, 4, 8, 16초). 제약 위반은 재시도하지 않고 사용자 검증 오류로 바꾼다. 재시도 전에 반드시 롤백한다.

---

## 10. 웹 클라이언트가 쓰는 RPC 계약

### 10.1 호출 규약

`/web/dataset/call_kw/<model>/<method>` (`W/controllers/dataset.py:28`), 본문 `params = {model, method, args, kwargs}`.

- 공개 메서드만 부를 수 있다. 모델 메서드가 아니면 첫 인자가 id 목록이다. `context`는 `kwargs`에서 꺼낸다 (`odoo/service/model.py:32`).
- 버튼은 `/web/dataset/call_button`이고, 액션 사전이나 `false`를 돌려준다 (`W/controllers/dataset.py:34`).

### 10.2 핵심 메서드

위치는 `W/models/models.py`다.

| 메서드 | 입력 | 출력 | 줄 |
|---|---|---|---|
| `web_search_read` | domain, spec, offset, limit, order, count_limit | `{length, records}` | `:131` |
| `web_read` | ids, spec | 레코드 목록 | `:378` |
| `web_save` | ids(0 또는 1), vals, spec, next_id? | 저장 후 spec대로 읽은 값 | `:193` |
| `web_save_multi` | ids, vals 목록 | 같음 | `:297` |
| `web_unlink` | ids | 삭제. 참조 때문에 막히면 막힌 레코드와 보관 가능 여부를 알림 | `:325` |
| `web_read_group` | domain, groupby, aggregates, 펼침 정보 | `{groups, length}` | `:630` |
| `formatted_read_group` | domain, groupby, aggregates, having | 집계 행 | `:1085` |
| `formatted_read_grouping_sets` | domain, 그룹 조합 목록 | 조합별 집계 행 | `:985` |
| `read_progress_bar` | domain, group_by, {field, colors} | `{그룹: {값: 건수}}` | `:1648` |
| `onchange` | 현재 값, 바뀐 필드들, spec | `{value, warning?}` | `:2252` |
| `web_name_search` | 검색어, spec | 후보 목록 | `:48` |
| `web_resequence` | ids, field, offset | `sequence = offset + 순번` | `:603` |

`get_views`, `action_archive`/`action_unarchive`, `copy`, `name_create`, `has_group`도 쓴다 (`WS/core/orm_plugin.js`).

### 10.3 읽기 명세

```text
{ name: {},
  partner_id: { fields: { display_name: {}, email: {} } },
  order_line: { fields: { product_id: {fields: {display_name: {}}}, price_subtotal: {} },
                limit: 40, order: "sequence, id" } }
```

- many2one은 `fields`가 없으면 id, 있으면 사전이다. x2many는 `fields`가 없으면 id 목록이다.
- x2many의 `limit`을 넘는 줄은 id만 온다.
- many2one 대상의 `display_name`은 권한이 없어도 보인다. 참조 이름은 노출한다는 정책이다.

### 10.4 개수 상한

`web_search_read`의 `length` (`W/models/models.py:167-191`): 결과가 `limit`보다 적으면 `offset + 건수`, 꽉 찼으면 `count_limit`까지만 센다. 클라이언트는 `상한+1`을 요청해 상한을 넘었는지 판별한다 (`WS/model/relational_model/relational_model.js:768-777`). 기본값은 페이지 80건, 개수 상한 10000건, 그룹 80개다 (`:124-127`).

주의할 점: 결과가 비면 `offset`과 무관하게 `length=0`이다 (`W/models/models.py:175-179`). 마지막 페이지의 레코드가 지워진 경우 전체 개수가 0으로 보인다. 새 구현에서는 빈 페이지일 때 개수를 다시 세고 `offset`을 마지막 페이지로 당긴다.

### 10.5 x2many 명령

| 코드 | 의미 |
|---|---|
| 0 | 새 줄 생성 |
| 1 | 줄 수정 |
| 2 | 줄 삭제 |
| 3 | 연결 해제 |
| 4 | 연결 추가 |
| 5 | 모두 해제 |
| 6 | 목록 교체 |

(`WS/core/orm_plugin.js:29-67`) A2UI 액션에서는 이름 있는 변형(enum)으로 두고 숫자 코드는 쓰지 않는 편이 낫다.

### 10.6 onchange 규약

`W/models/models.py:2252-2469`

1. 새 레코드는 바뀐 필드 목록을 비워 부른다. 기본값, 계산값, 전체 필드가 온다.
2. 기존 레코드는 메모리에 임시 레코드를 만들고 변경 전 스냅샷을 뜬다.
3. 값을 적용하고 계산 필드를 다시 구한다.
4. onchange 메서드를 실행한다. 그 결과로 바뀐 필드도 처리 대상에 넣는다. 각 필드는 한 번만 처리하므로 반드시 끝난다.
5. 스냅샷과의 차이만 돌려준다. x2many 차이는 명령 목록이다 (`:2526`).
6. **DB에는 아무것도 저장하지 않는다.** 그래도 write/create 권한은 검사한다 (`:2290`).

### 10.7 저장과 버튼

- 저장 (`WS/model/relational_model/record.js:1266`): 대기 중인 onchange 완료 → 빈 새 줄 제거 → 필수값 검사 → **바뀐 값만** `web_save`로 전송 → 응답으로 화면 갱신.
- 폼 버튼은 먼저 레코드를 저장한다. 저장에 실패하면 버튼을 실행하지 않는다. `special="cancel"`만 예외다 (`WS/views/form/form_controller.js:740-761`).
- 버튼 실행 순서 (`WS/views/view_button/view_button_hook.js:87-167`): 버튼 전체 비활성화 → 확인 대화상자 → 저장 → 실행 → 화면 새로 고침 → 버튼 활성화.
- 메서드가 액션을 돌려주지 않으면 "닫기"로 처리한다 (`WS/webclient/actions/action_plugin.js:1646-1649`).
- 실행한 액션에는 `active_id`, `active_ids`, `active_model`이 전달된다 (`:1725-1730`).

### 10.8 검색 조합

`WS/search/search_model.js`

- **같은 그룹 안의 필터는 OR, 그룹 사이는 AND** (`:2043-2071`). 뷰의 구분선이 그룹 경계다.
- 한 검색 필드에 여러 값을 넣으면 OR다 (`:2197` 이후 `_getFieldDomain`).
- 액션의 고정 도메인(`globalDomain`)과 왼쪽 검색 패널은 AND로 더한다.
- 검색 패널 필터: 같은 묶음 안은 `in`(OR), 묶음 사이는 AND (`_getFilterDomain`).
- 그룹 기준은 사용자가 고른 순서대로 이어 붙인다. 없으면 액션 기본값, 그 다음 뷰 기본값이다 (`_getGroupBy`).
- 날짜 그룹 기본 단위는 `month`다 (`WS/search/utils/dates.js:55`). 날짜 필터 선택지는 최근 3개월과 최근 3년, 그리고 분기다 (`:59-62`).
- 기본 즐겨찾기가 있으면 기본 필터 대신 그것을 적용한다 (`WS/search/search_model.js:1515-1524`).

예: "내 주문" + "견적" + "확정"(뒤 둘은 같은 그룹) → `mine AND (draft OR sale)`.

### 10.9 순서 바꾸기와 칸반 이동

- 칸반 카드를 다른 열로 옮기기 (`WS/model/relational_model/dynamic_group_list.js:305-376`): 화면 먼저 이동 → 그룹 필드 저장 → 실패하면 원위치 → 성공하면 대상 열 순서 재기록.
- 순서 재기록 (`WS/model/relational_model/utils.js:790-862`): 원래 값이 엄격히 증가하면 **이동 전후 사이 구간만**, 아니면 전체를 `min(기존 값)`부터 1씩 다시 매긴다.

예: 값 `[10, 20, 30, 40]`에서 첫 항목을 셋째 뒤로 → 구간 3개를 `10, 11, 12`로 매김 → 전체 `[10, 11, 12, 40]`. 원래 값이 엄격히 증가하는 정수이므로 구간 뒤의 값은 항상 `min + 구간 길이` 이상이다. 전체 순서가 유지된다는 것을 증명할 수 있다.

---

## 11. 뷰 타입별 의미 요구사항 (A2UI 재설계용)

공통 전제:

- 모든 필드 노드는 `name, 위젯, 라벨, 도움말, invisible, readonly, required, 도메인, 옵션, 강조색 규칙`을 가질 수 있다 (`WS/views/fields/field.js:222`). 세 조건식은 레코드 값에 따라 바뀐다.
- 화면에서 할 수 있는 일(생성, 수정, 삭제, 복제, 내보내기)은 뷰 속성과 사용자 권한의 AND다.
- 아래 "A2UI 매핑"은 **설계 제안**이다. A2UI v1.0 표준 컴포넌트 이름과 속성은 이 분석에서 확인하지 않았다.

### 11.1 list

근거: `WS/views/list/list_arch_parser.js`

| 의미 | 내용 |
|---|---|
| 필요 데이터 | 열 정의, 레코드 페이지, 전체 개수(상한 표시), 열 합계 |
| 상태 | 정렬(여러 열), 페이지 offset/limit(기본 80), 그룹 펼침, 선택(페이지 또는 전체 도메인), 선택 열 표시 여부 |
| 동작 | 행 열기, 정렬, 페이지 이동, 그룹 펼치기, 다중 선택 작업, 행 버튼, 상단 버튼, 순서 끌기(handle) |
| 편집 | `editable=top/bottom`이면 행 단위 편집, `multi_edit`이면 선택한 행 전체에 같은 값 적용 |
| 표현 | 행/셀 강조 규칙(success, warning, danger, muted, bold 등) |

A2UI 매핑: `DataTable`(열, 행 템플릿, 정렬/페이지 액션), `SelectionBar`, `Pager`. 행 데이터는 데이터 모델 목록 경로에 바인딩한다.

### 11.2 form

근거: `WS/views/form/form_arch_parser.js`, `WS/views/form/form_compiler.js`

| 의미 | 내용 |
|---|---|
| 구조 | 상단(상태 버튼, 상태 막대), 요약 버튼 모음, 제목 영역, 다단 그룹, 탭, 하단(대화상자), 대화 이력 |
| 상태 | 보기/편집 구분 없음. 변경 여부, 오류 필드, 저장 중, 현재 탭 |
| 동작 | 저장, 되돌리기, 새로 만들기, 복제, 보관, 삭제, 이전/다음 레코드, 상태 버튼, 하위 줄 추가/수정/삭제 |
| 서버 왕복 | 표시된 필드가 바뀔 때 onchange |
| 나가기 | 저장하지 않은 변경은 떠나기 전에 저장을 시도 (`WS/views/form/form_controller.js:590`) |

A2UI 매핑: `RecordHeader`(상태 막대 + 버튼), `FieldGroup`, `Tabs`, `LineTable`(x2many), `Chatter`. 상태 막대는 `선택지 목록, 현재 값, 클릭 가능 여부`면 충분하다.

### 11.3 kanban

근거: `WS/views/kanban/kanban_arch_parser.js`, `WS/views/card/card_arch_parser.js`

| 의미 | 내용 |
|---|---|
| 필요 데이터 | 열(그룹 값, 이름, 접힘, 건수, 합계), 열별 카드 페이지, 진행 막대(값별 건수) |
| 동작 | 카드 이동(그룹 필드 변경), 열 순서 변경, 열 추가/이름 변경/접기/삭제, 빠른 추가, 카드 열기 |
| 제약 | 카드 템플릿 필수. 이동 가능 여부는 뷰 속성과 그룹 필드의 readonly에 따름 |
| 빈 열 | 단계 모델처럼 전체 열을 보여야 하는 필드는 레코드가 없어도 열을 만든다 (`W/models/models.py:1177` 부근 `group_expand`) |

A2UI 매핑: `Board` → `BoardColumn` → `Card`. 이동 액션 하나에 `(record, 대상 열, 앞 레코드)`를 담아 서버가 한 트랜잭션으로 처리한다. Odoo처럼 저장과 순서 변경을 두 번 호출하지 않는다.

### 11.4 search

근거: `WS/search/search_arch_parser.js`

| 의미 | 내용 |
|---|---|
| 요소 | 검색 필드(자동 완성), 필터(정적 도메인, 날짜 기간), 그룹 기준, 즐겨찾기, 왼쪽 패널(단일 선택 트리, 다중 선택 + 건수) |
| 상태 | 활성 조건 칩 목록 |
| 결과 | `domain`, `groupBy`, `orderBy`, `context`. 다른 뷰의 입력이 된다 |
| 규칙 | 10.8의 OR/AND 조합 |

A2UI 매핑: `SearchBar`(칩 목록 + 입력 + 메뉴), `FacetPanel`. 도메인은 서버가 보관하고 클라이언트는 조건 id만 보낸다. 임의 도메인을 클라이언트에서 받지 않으면 공격 면이 준다.

### 11.5 graph

근거: `WS/views/graph/graph_arch_parser.js`, `WS/views/graph/graph_model.js`

| 의미 | 내용 |
|---|---|
| 형태 | bar, line, pie. 누적, 누계 |
| 데이터 | 측정값 1개(기본 건수), 그룹 기준 1개 이상, 날짜 빈 구간 채움 |
| 동작 | 측정값/형태/정렬 변경, 조각 클릭 → 해당 도메인의 list |

A2UI 매핑: `Chart{kind, series[], categories[]}`와 같은 데이터의 표 대체 표시(접근성).

### 11.6 pivot

근거: `WS/views/pivot/pivot_arch_parser.js`, `WS/views/pivot/pivot_model.js:938`

| 의미 | 내용 |
|---|---|
| 데이터 | 행 그룹 n개, 열 그룹 m개, 측정값 여러 개, 행/열/전체 합계 |
| 계산 | 행 접두 조합 (n+1) × 열 접두 조합 (m+1)의 집계. 합계는 화면에서 더하지 않고 서버 집계로 구한다(평균 등이 틀리지 않도록) |
| 동작 | 행/열 펼치기, 축 바꾸기, 정렬, 셀 클릭 → list |

A2UI 매핑: `PivotTable`. 첫 버전은 1행 × 1열 그룹으로 제한해도 업무 보고에 쓸 수 있다.

### 11.7 calendar

근거: `WS/views/calendar/calendar_arch_parser.js`

| 의미 | 내용 |
|---|---|
| 필수 | `date_start`. `date_stop`이 없으면 시작과 같다 |
| 선택 | 종일 여부, 색 기준 필드, 요약 필드, 참석자/담당자 필터 |
| 상태 | day/week/month/year (기본 week), 기준 날짜 |
| 동작 | 빈 칸 클릭 생성, 끌어서 일정 변경, 길이 조절, 열기 |

A2UI 매핑: `Calendar{scale, anchor, events[]}`. 이번 범위에서는 뒤로 미룰 수 있다.

### 11.8 activity

근거: `M/mail_activity.py:885-1010`, `addons/mail/static/src/views/web/activity/activity_arch_parser.js`

| 의미 | 내용 |
|---|---|
| 형태 | 행 = 레코드, 열 = 활동 유형, 칸 = 집계 |
| 칸 데이터 | 상태(overdue/today/planned/done), 상태별 건수, 대표 날짜, 담당자들, 요약 |
| 대표 날짜 | 진행 중이면 가장 이른 마감일, 모두 끝났으면 가장 최근 완료일 |
| 동작 | 칸 클릭 → 활동 예약/완료, 레코드 열기 |

A2UI 매핑: `ActivityMatrix`. 폼의 활동 목록과 칸반의 상태 점만으로 첫 버전은 충분하다.

### 11.9 필드 위젯 최소 집합

등록된 위젯은 100개가 넘는다. 영업/구매/재고/회계 화면에 필요한 것으로 줄이면 다음과 같다.

| 값 타입 | 기본 표시 | 추가 표시 |
|---|---|---|
| char, text | 한 줄, 여러 줄 | email, phone, url |
| integer, float | 숫자 | percentage, progressbar |
| monetary | 통화 기호와 자릿수 | - |
| boolean | 체크 | toggle, 즐겨찾기 |
| date, datetime | 선택기 | 남은 일수 |
| selection | 선택 | badge, radio, statusbar, 우선순위 별 |
| many2one | 자동 완성 | 아바타 |
| many2many | 태그 | 체크 목록 |
| one2many | 줄 표 | - |
| binary | 업로드 | 이미지 |

---

## 12. mail: 대화 이력, 추적, 활동

### 12.1 메시지 (`mail.message`)

`M/mail_message.py:176-312`

- 핵심 필드: `model`, `res_id`, `body`, `message_type`, `subtype_id`, `author_id`, `date`, `parent_id`, `is_internal`, `partner_ids`, `attachment_ids`.
- `message_type`: `email, comment, email_outgoing, notification, auto_comment, out_of_office, user_notification, tracking` (`:228-238`).
- 하위 유형 3종: 메시지(기본 구독), 노트(내부 전용), 활동(내부 전용) (`addons/mail/data/mail_message_subtype_data.xml:5-22`). 하위 유형을 정하지 않으면 노트다 (`M/mail_thread.py:2404-2405`).
- 읽기 허용 (`M/mail_message.py:584-613`): 작성자, 생성자, 수신자, 알림 대상, 또는 연결 문서의 read 권한. 내부 사용자가 아니면 내부 메시지를 못 본다.
- 쓰기: 기본적으로 문서 write 권한이 있어야 게시한다. 모델이 `_mail_post_access`로 낮출 수 있다 (`M/models.py:95-105`).
- `model`, `res_id`, `message_type`은 시스템 관리자만 바꾼다 (`M/mail_message.py:890-892`).

### 12.2 게시 흐름 (`message_post`, `M/mail_thread.py:2284-2477`)

1. 레코드 1건과 인자 검사
2. 작성자 결정(기본은 현재 사용자의 연락처)
3. 일반 문자열 본문은 이스케이프한다. 마크업으로 표시된 값만 HTML로 남는다 (`:2432`)
4. 메시지 생성
5. 직접 쓴 공개 메시지이면 작성자를 구독자로 추가 (`:2464-2473`)
6. 구독자와 지정 수신자에게 알림. 작성자 본인은 제외 (`:4380-4400`)

### 12.3 추적

- 필드에 `tracking` 표시가 있으면 추적한다. 정수면 표시 순서, `True`면 100이다 (`M/mail_track_mixin.py:437-451`).
- 쓰기 직전에 초기값을 기억하고(이미 있으면 유지), 커밋 직전에 최종값과 비교한다 (`:76-97`, `:133-202`).
- 초기값과 최종값이 같거나 둘 다 빈 값이면 기록하지 않는다 (`:385`).
- 생성 시점의 값은 추적 대상이 아니다. "생성됨" 메시지 하나만 남긴다 (`M/mail_thread.py:383-404`).
- 상태 변경에 하위 유형을 연결하면 로그가 아니라 구독자 알림이 된다 (`M/mail_thread.py:666-692`).
- **20.0 변경점**: 추적 결과를 메시지 본문 HTML로 만들어 저장한다 (`M/mail_thread.py:2456-2457`, `:3172`). 구조화된 `mail.tracking.value` 테이블은 별도 모듈 `addons/mail_tracking`으로 분리됐다.
- 줄(line)의 변경을 헤더에 기록하는 경로가 있다 (`M/mail_track_mixin.py:298`).

**예.** 한 트랜잭션에서 `state`가 `draft → sent → sale`로 바뀌면 기록은 `draft → sale` 한 줄이다. `draft → sent → draft`면 기록이 없다.

### 12.4 구독자 (`mail.followers`)

- `(res_model, res_id, partner_id)`가 유일하다 (`M/mail_followers.py:39`).
- 레코드를 만든 내부 사용자는 자동 구독된다 (`M/mail_thread.py:365-371`). 담당자 필드가 바뀌면 새 담당자를 구독시키고 알린다 (`:5039-5106`).

### 12.5 활동 (`mail.activity`)

- 필드 (`M/mail_activity.py:99-150`): `activity_type_id`, `summary`, `note`, `date_deadline`(필수), `user_id`, `res_model`/`res_id`, `active`, `date_done`, `feedback`.
- 상태 (`:238-250`): 담당자 시간대의 오늘과 비교해 `overdue`, `today`, `planned`. 보관되면 `done`.
- 레코드의 활동 상태는 가장 급한 것이다: overdue > today > planned (`M/mail_activity_mixin.py:167-175`).
- 완료 (`M/mail_activity.py:741-818`): 문서에 메시지를 남기고 첨부를 그 메시지로 옮긴 뒤 활동을 **보관**한다. 이미 완료된 활동은 다시 게시하지 않는다 (`:750`).
- 기본 마감일 = 기준일 + 유형의 지연(일/주/월). 기준일은 오늘 또는 이전 활동의 마감일이다 (`M/mail_activity_type.py:153-160`).
- 문서에 연결된 활동은 `res_id`가 있어야 하고, 문서가 없으면 담당자가 있어야 한다 (`M/mail_activity.py:153-166`).

### 12.6 단계 체류 시간

단계가 바뀔 때 이전 단계에 머문 시간을 분 단위로 누적한다 (`M/mail_tracking_duration_mixin.py:27-58`). 단계별 기준 일수를 넘으면 "방치됨"으로 표시한다 (`:101-127`).

---

## 13. 이식 권고

### 13.1 넣을 것

1. 정적 모듈 목록 + 위상 정렬 + 시드 데이터(외부 ID, noupdate)
2. `ir.access` 판정식 그대로. 도메인은 2.5의 5가지 형태와 일반 도메인 타입으로 표현
3. 그룹 함의 폐포, 사용자, 회사(단일 통화 트리), 회사 전환
4. 시퀀스(접두어 토큰은 연/월/일만, 기간별 초기화)
5. 메뉴 가시성 계산, 액션 3종(창 열기, 닫기, 서버 메서드)
6. 타입 있는 뷰 정의(list, form, kanban, search, graph, pivot), 기동 시 전수 검증
7. 읽기 명세, 저장, onchange, 그룹 읽기를 서버 내부 API로 두고 A2UI 액션이 호출
8. 세션 쿠키, 비밀번호 해시, CSRF 토큰, 로그인 제한
9. 메시지, 추적, 활동의 최소 버전
10. 단일 스레드 cron(간격, 실패 계수, 즉시 트리거)

### 13.2 뺄 것

XML 뷰 상속과 xpath, QWeb와 자산 번들, 번역, 웹사이트/포털, Studio 사용자 정의 뷰, 오프라인 저장, 속성(properties) 필드, 이메일 수발신 게이트웨이와 웹 푸시, 채팅, 웹훅과 코드 실행 서버 액션, 다중 DB, 읽기 복제본, PDF 보고서, 다중 인증, 라이트/정규 사용자 구분, 임베디드 액션.

### 13.3 std-only 때문에 직접 만들어야 하는 것

- SHA-256, HMAC, PBKDF2(또는 동급). 표준 라이브러리에 없다.
- 안전한 난수: `/dev/urandom` 읽기로 해결 가능하다.
- JSON 파서와 직렬화기, HTTP/1.1 파서, 날짜 연산과 시간대. 시간대는 고정 오프셋으로 제한할 것을 권한다.
- 암호 직접 구현은 위험하다. 공개 테스트 벡터로 검증하고, 로컬 전용 바인딩을 기본으로 둔다.

### 13.4 계약으로 쓸 불변식

Rattle의 사전/사후 조건이나 속성 테스트로 옮길 후보다.

1. permission이 없으면 거부한다. restriction을 추가해도 허용 집합은 커지지 않는다.
2. 그룹 폐포는 반사적이고 추이적이며, 두 번 적용해도 결과가 같다.
3. 사용자 유형 그룹은 사용자당 하나다. 활성 관리자는 1명 이상이다.
4. 활성 사용자의 현재 회사는 허용 회사에 있다.
5. 모듈은 의존 대상보다 먼저 로드되지 않는다.
6. 클라이언트에 나가는 메뉴 집합은 조상까지 닫혀 있다.
7. onchange는 저장소를 바꾸지 않고 유한 번에 끝난다.
8. 커밋된 `no_gap` 번호는 증가분만큼 연속이고 중복이 없다.
9. 순서 재기록 후 전체 순서는 화면 순서와 같고 엄격히 증가한다(원래 값이 엄격히 증가하는 정수였을 때).
10. 추적 기록의 이전 값과 새 값은 항상 다르다. 트랜잭션당 필드당 최대 한 줄이다.
11. 재시도는 최대 5회이고, 각 재시도 전 상태는 시작 상태와 같다.
12. cron의 다음 실행 시각은 정상 종료 후 항상 현재보다 뒤다.

---

## 14. 검증하지 못한 것

1. 서버를 실행하지 않았다. 동작은 모두 코드 정독으로 판단했다.
2. A2UI v1.0 표준 컴포넌트 이름과 메시지 형식. 11장 매핑은 제안이다.
3. Rattle 표준 라이브러리 범위. 13.3은 "외부 크레이트 없음" 조건과 Rust 표준 라이브러리 기준으로 쓴 추정이다.
4. `ir.actions.report`와 PDF 생성 내부, 내보내기(`export`)와 바이너리 컨트롤러.
5. 다른 모듈이 덮어쓰는 동작. 예를 들어 `sale`이 `_track_log_get_default_subtype`를 바꾸는 부분은 각 업무 분석에서 확인해야 한다.
6. `ir.access` 규칙 수는 CSV 행만 센 값이다. XML이나 코드로 만드는 규칙은 포함하지 않는다.
7. 이메일 발송 계층(`_notify_thread_by_email`)과 알림 테이블(`mail.notification`)의 세부.
8. PostgreSQL 전용 동작(직렬화 격리, `SKIP LOCKED`, 부분 인덱스)이 내장 저장소에서 어떻게 대응되는지는 설계 단계에서 정해야 한다.

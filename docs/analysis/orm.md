# ORM 코어 분석 (Odoo 20.0) 과 최소 커널 설계

- 대상: `odoo/orm/*.py`, `odoo/api`, `odoo/sql_db.py`, 그리고 여기에 바로 물리는 `ir.access`, `web` onchange, `float_utils`, `http/retrying.py`
- 버전: 20.0 final (`odoo/release.py`)
- 경로 기준: `odoo/`. 아래의 `models.py`, `fields.py` 등은 모두 `odoo/orm/` 안의 파일이다.
- 근거 표시: 표시가 없으면 **소스를 읽고** 확인한 것이다. `[실행]`은 원본 모듈(`domains.py`, `registry.py`, `float_utils.py`)을 스텁 환경에서 직접 돌려 본 것이다. `[미확인]`은 확인하지 못한 것이다.
- PostgreSQL과 전체 Odoo 서버는 띄우지 않았다. DB가 필요한 동작은 모두 코드 독해 결과다.

## 0. 결론 (커널에 남길 9가지)

1. **정적 registry**: 모듈 순서대로 `define`/`extend`를 적용하고 부팅 후 고정한다.
2. **필드 디스크립터**: type, store, required, readonly, copy, default, compute, inverse, depends, related, ondelete, check_company, groups.
3. **트리거 그래프**: `depends` 경로를 뒤집어 한 번만 만든다.
4. **`modified(before/after)` + `tocompute` + `protected`**: 재계산의 정확성은 이 세 개가 결정한다.
5. **CRUD 순서**: 접근검사, 기본값, precompute, 저장, 트리거, 제약, inverse, 회사검사.
6. **Domain 하나로 통일**: 검색, 접근규칙, 제약, 필드 domain이 같은 평가기를 쓴다.
7. **접근 도메인**: `OR(permissions) AND AND(restrictions)`, 기본 거부.
8. **트랜잭션/세이브포인트**: 실패하면 값과 `tocompute`를 함께 되돌린다.
9. **Draft 레코드**: onchange는 저장하지 않고 변경분만 돌려준다.

인메모리 저장소를 쓰면 dirty cache와 SQL flush 계층은 필요 없다. 남겨야 할 규칙은 하나다. **필드를 읽거나 검색하거나 정렬하거나 커밋하기 전에, 그 필드의 밀린 계산을 끝낸다.**

## 1. 모델 클래스와 registry

### 1.1 정의와 registry 클래스는 다르다

- 소스의 클래스는 "정의"일 뿐이다. 실제로 쓰이는 클래스는 모델 이름마다 하나씩 동적으로 조립된다: `add_to_registry` `model_classes.py:165`.
- `base`를 뺀 모든 모델은 자동으로 `base`를 상속한다.

| 선언 | 의미 |
|---|---|
| `_name='a'` | 새 모델 |
| `_inherit='a'` (`_name` 없음 또는 같음) | `a`를 제자리에서 확장한다. 나중 모듈의 정의가 먼저 적용된다 |
| `_name='b'`, `_inherit='a'` | `a`의 필드와 메서드를 물려받은 새 모델이며 테이블은 별도다. 이후 `a`를 확장하면 `b`에도 보인다 |
| `_inherit=['x.mixin', ...]` | 추상 mixin 합성 |
| `_inherits={'p':'p_id'}` | 위임이다. 부모 레코드를 따로 두고 부모 필드를 related로 노출한다 |

- 확장으로 바꿀 수 없는 것: `_table`, 추상에서 실체로의 전환, transient 여부 (`model_classes.py:248`, `:273`).
- `_inherits`의 링크 필드는 `delegate`, `required`, `ondelete in {cascade, restrict}`인 many2one이어야 한다 (`:497`).
- 부모 필드는 `related="<link>.<name>"`으로 추가된다 (`:512`). 로컬 필드가 우선이고, 부모끼리 이름이 겹치면 마지막 항목이 이긴다.

### 1.2 셋업 단계 (`setup_model_classes` `:321`)

1. 베이스 준비 `_prepare_setup` `:353`
2. 필드 수집과 덮어쓰기 병합, `_inherits` 부모 먼저, 상속 필드 추가, `_rec_name`/`_active_name` 결정: `_setup` `:373`
3. 필드별 셋업과 갱신 순서 `(write_sequence, index)` 계산: `_setup_fields` `:543`

- **필드 덮어쓰기는 속성 단위로 합쳐진다** (`fields.py:440`). `amount = Float(readonly=True)`로 다시 선언하면 `readonly`만 바뀐다. 타입이 호환되지 않으면 앞선 속성은 버린다.
- `_rec_name`의 기본은 `name`, `_active_name`은 `active`(또는 `x_active`)다.

### 1.3 자동 필드

`id`, `display_name`, 그리고 `_log_access` 모델의 `create_uid`, `create_date`, `write_uid`, `write_date` (`models.py:280`). 사용자가 넘긴 값은 create/write에서 버려진다.

## 2. 필드

### 2.1 타입별 규칙

| 타입 | falsy 값 | 저장과 변환 |
|---|---|---|
| boolean | `False` | null은 False와 같다 (`fields_misc.py:21`) |
| integer | `0` | 읽을 때 null은 0 (`fields_numeric.py:17`) |
| float | `0.0` | `digits`가 있으면 대입 시 반올림하고, 없으면 반올림하지 않는다 (`:60`, `:169`) |
| monetary | `0.0` | 통화의 `rounding`으로 반올림한다. 통화가 없으면 반올림하지 않고, 통화가 둘 이상이면 오류다 (`:188`, `:271`) |
| char/text/html | `''` | null과 `''`는 비교할 때 같다 (`fields_textual.py:28`) |
| date/datetime | 없음 | datetime은 UTC, 마이크로초 없음 (`fields_temporal.py:127`, `:206`) |
| selection | 없음 | 쓸 때 허용값을 검사한다 (`fields_selection.py:229`) |
| many2one | 없음 | FK. 기본 `ondelete`: required면 restrict, 아니면 set null (`fields_relational.py:208`, `:262`) |
| one2many | 빈 집합 | 컬럼이 없다. comodel의 many2one이 실체다 (`:902`) |
| many2many | 빈 집합 | 쌍 테이블이며 PK는 (a, b)다 (`:1245`) |

### 2.2 속성 기본값 (`fields.py:440`)

| 종류 | store | compute_sudo | copy | readonly |
|---|---|---|---|---|
| 일반 | True | - | True (단 이름이 `state`면 False) | False |
| `compute=` | False | `store`와 같음 | False. 단 `store=True, readonly=False`이면 True | `inverse`가 없으면 True |
| `related=` | False | True | False | True |

- `precompute`는 stored이면서 computed일 때만 의미가 있다.
- one2many는 기본적으로 복사되지 않는다 (`fields_relational.py:928`). `sale.order.order_line`은 `copy=True`를 명시한다 (`addons/sale/models/sale_order.py:343`).

### 2.3 related (`fields.py:642`)

- 읽기는 경로를 따라가고, 중간이 비면 null이다 (`:731`). 쓰기는 경로 끝의 레코드에 쓴다 (`:799`). 검색은 경로를 중첩 `any`로 바꾼다 (`:815`).
- 타입은 대상 필드와 같아야 한다. `string`, `help`, `groups` 등은 대상에서 물려받는다.

### 2.4 기본값 우선순위 (`default_get` `models.py:1319`)

호출자가 준 값 > context의 `default_<f>` > `ir.default` > 필드 `default` > `_inherits` 부모의 기본값.

## 3. x2many 명령 (`commands.py:11`)

| 코드 | 이름 | one2many (`fields_relational.py:1036`) | many2many (`:1464`) |
|---|---|---|---|
| 0 | CREATE | 라인을 만들고 inverse를 채운다 | 만들고 연결한다 |
| 1 | UPDATE | 라인에 write한다 | 대상에 write한다 |
| 2 | DELETE | 라인을 삭제한다 | 대상 레코드를 삭제한다 |
| 3 | UNLINK | inverse가 `cascade`면 삭제, 아니면 null | 쌍만 제거한다 |
| 4 | LINK | 라인의 inverse를 이 레코드로 바꾼다 (옮겨 온다) | 쌍을 추가한다 |
| 5 | CLEAR | 전부 UNLINK | 쌍을 전부 제거한다 |
| 6 | SET | 목록에 없는 라인은 UNLINK, 나머지는 LINK | 목록과 같아지도록 차이만 반영한다 |

- one2many에서 여러 레코드에 같은 명령을 주면 LINK와 SET은 **마지막 레코드**에만 적용된다. 라인은 부모를 하나만 가질 수 있기 때문이다.
- 필드에 `domain`이 있으면 새 라인과 연결 라인은 그 조건을 만족해야 하며, 아니면 `ValueError`다.
- many2many에서 사용자가 볼 수 없는 기존 연결은 지워지지 않고 보존된다. 새로 연결하는 대상에는 read 권한이 필요하다.

## 4. Domain

### 4.1 문법 (`domains.py:193`)

- 전위 표기 리스트다: `&`, `|`(2항), `!`(1항), 조건 `(field, op, value)`. 연산자 없이 나열하면 AND다. `[]`는 TRUE, `(1,'=',1)`은 TRUE, `(0,'=',1)`은 FALSE다.
- 피연산자가 모자라면 `ValueError`다 [실행].
- 표준 연산자(`:80`): `in`, `not in`, `any`, `not any`, `<`, `>`, `<=`, `>=`, `like`, `ilike`, `=like`, `=ilike`, 그리고 like 계열의 부정형.
- 설탕 문법: `=`, `!=`, `=?`, `child_of`, `parent_of`, `access`.
- `any!`, `not any!`는 권한검사를 건너뛰는 내부용이다. 외부 입력이면 거부한다 [실행].

### 4.2 정규화 (`optimize` `:433`, `optimize_full` `:461`)

단계는 `NONE < BASIC < DYNAMIC_VALUES < FULL` (`:173`)이고, 각 단계를 고정점까지 반복한다(최대 1000회, `:186`).

`[실행]`으로 확인한 입력과 결과:

| 입력 | 결과 |
|---|---|
| `name = a`, `name in [b, a]` | `name in [a]` |
| `name = a` OR `name = b` | `name in [a, b]` |
| `qty in [1,2]`, `qty not in [2,5]` | `qty in [1]` |
| `qty = 1`, `qty = 2` | FALSE |
| `qty = 1` OR `qty = 2` OR `qty != 1` | TRUE |
| `name in []` / `name not in []` | FALSE / TRUE |
| `name =? False` | TRUE |
| `name ilike ''` | TRUE |
| `date < False` | FALSE |
| NOT `qty > 3` | `qty <= 3` (integer는 null이 0이므로 null 조건이 붙지 않는다) |
| NOT `date > d` | `date in [False]` OR `date <= d` (falsy 값이 없는 타입은 null을 더한다) |
| `dt <= '2026-01-02'` | `dt < 2026-01-03 00:00:00` |
| `dt > '... 10:00:00'` | `dt >= ... 10:00:01` (초 단위 정밀도) |
| `dt = '... 10:00:00'` | `>= 10:00:00` AND `< 10:00:01` |
| `country.code = KR`, `country.name ilike ko` | `country any (code in [KR] AND name ilike ko)` |
| `lines.qty > 1`, `lines.qty < 5` | `any` **두 개**의 AND (서로 다른 라인이어도 된다) |
| `lines.qty > 1` OR `lines.qty < 5` | `any (... OR ...)` 하나 |
| NOT `lines.qty = 1` | `lines not any (qty in [1])` |
| `country = 'Korea'` | `country any (display_name in ['Korea'])` |
| `state not in [done]` (DYNAMIC) | `state in [draft, sent, False]` |
| `active in [True, False]` (FULL) | TRUE |
| `country any (id in [1,2])` (FULL, su) | `country in [1, 2]` |

핵심 의미 두 가지:

- **many2one의 `any`는 AND로 합칠 수 있지만 x2many는 합칠 수 없다** (`:2118`). 합치면 "같은 라인이 두 조건을 모두 만족"으로 뜻이 바뀐다.
- `not in`에 null이 없으면 null 행도 포함된다. 예: `country not in [3]`은 국가가 없는 행도 돌려준다.

### 4.3 계층과 권한 연산자

- `child_of` / `parent_of` (`:1802`): 자기 자신을 포함한다. `_parent_store`면 `parent_path` 접두어로, 아니면 부모 링크를 따라가며 계산한다. 값은 id, id 목록, 이름이 모두 가능하고, 값이 비면 FALSE다.
- `access` (`:1929`): `('order_id','access','read')`는 "order_id의 대상에 read 권한이 있는 행"이다. 라인 모델이 부모의 권한을 따르게 할 때 쓴다 (`addons/sale/security/ir.access.csv:12`, `:36`).

### 4.4 검색 (`_search` `models.py:4865`)

1. su 또는 `bypass_access`가 아니면 접근 도메인을 구한다. FALSE면 `AccessError`다.
2. `active` 필드가 있고 `active_test`가 켜져 있고 도메인에 `active` 조건이 없으면 `active = True`를 더한다 (`:4903`-`:4910`). `iter_conditions`는 `any` 안까지 내려가지 않는다.
3. 접근 도메인은 사용자 도메인과 별도로, sudo와 `active_test=False`로 평가한다 (`:4922`).
4. 정렬, offset, limit을 적용한다.

- 정렬: 기본은 `_order`(없으면 `id`)다. many2one은 comodel의 `_order`를 따르고, selection은 선언 순서를 따른다 (`:4745`, `:4788`).
- 메모리 정렬의 null 위치: ASC는 마지막, DESC는 처음 (`:5748`).

## 5. 계산 필드와 트리거 그래프

### 5.1 의존성 해석 (`resolve_depends` `fields.py:927`)

- `@depends('lines.price')`는 `lines`와 `lines.price` 둘 다에 의존한다. 즉 경로의 모든 접두어가 의존 대상이다.
- one2many를 지나면 그 inverse many2one도 의존 대상이 된다. 라인이 다른 주문으로 옮겨 가면 합계가 바뀌기 때문이다.
- `id`에는 의존할 수 없다. 자기 자신에 의존하는 필드는 `recursive=True`를 선언해야 한다.

### 5.2 트리거 트리 (`registry.py:690`, `:741`)

원본 `get_field_trigger_tree`로 만든 예 [실행]. 모델은 line(qty, price, subtotal, order), order(lines, total, partner), partner(orders, spent)다.

```
line.qty 변경
 ├─ 같은 라인: line.subtotal, line.share
 └─ order.lines를 거꾸로: order.total
     ├─ partner.orders를 거꾸로: partner.spent
     └─ line.order를 거꾸로: line.share   (같은 주문의 모든 라인)
```

- `line.order`가 바뀌어도 같은 트리로 `order.total`에 도달한다.
- `order.fiscal`에서 `line.tax`를 거쳐 다시 `order.total`로 돌아오는 경로는 자동으로 "그 주문 자신"으로 줄어든다 [실행] (`concat` `:713`). many2one 직후에 그 inverse one2many를 타면 상쇄된다.

### 5.3 `modified` (`models.py:6280`)

1. 바뀐 필드의 트리를 따라 영향받는 (필드, 레코드)를 모은다. 순회는 sudo와 `active_test=False`로 한다.
2. `protected`인 레코드는 뺀다.
3. stored computed면 `tocompute`에 넣는다. non-stored computed면 캐시만 비운다.
4. `recursive` 필드는 새로 표시된 레코드에서 다시 출발한다. 이미 표시된 id는 다시 돌지 않으므로 끝난다.
5. `create=True`면 many2one 간선을 건너뛴다. 방금 만든 레코드를 가리키는 레코드는 아직 없다.

**관계 필드를 쓸 때는 두 번 호출한다** (`write` `:3934`, `:3954`). 라인을 주문 A에서 B로 옮기면 쓰기 전 호출이 A를, 쓰기 후 호출이 B를 표시한다. 한 번만 부르면 A의 합계가 틀린 채로 남는다.

### 5.4 재계산

- `compute_value` (`fields.py:2084`): 먼저 `tocompute`에서 빼고, 같은 compute를 쓰는 필드를 전부 `protected`로 묶은 뒤 계산한다. 예외가 나면 `tocompute`에 되돌린다.
- 같은 compute 메서드를 쓰는 필드는 한 그룹이다 (`registry.py:612`). 한 번 호출로 모두 채워진다.
- 읽는 필드가 `tocompute`에 있으면 읽기 전에 계산한다 (`__get__` `:1816`). 그래서 위상 정렬이 필요 없다. 의존 필드를 읽는 순간 먼저 계산된다.
- 전체 재계산과 flush는 각각 최대 10회 반복하고, 넘으면 **경고만 남긴다** (`environments.py:41`, `:400`, `:412`).
- stored computed의 결과에도 `@constrains`가 실행된다 (`models.py:4456`).

### 5.5 편집 가능한 계산 필드 (`store=True, readonly=False`)

- 사용자가 값을 주면 그 값이 이긴다. 그 write 동안 해당 필드는 `protected`다.
- 이후 의존 필드가 바뀌면 compute가 다시 불린다. compute가 새 값을 넣으면 사용자의 값은 덮인다. 커널은 "사용자가 고친 값"이라는 표시를 따로 갖지 않는다.
- 값을 지키려면 compute 함수가 직접 판단해야 한다. `sale.order.line.price_unit`이 그 예다. 마지막 자동 가격을 `technical_price_unit`에 따로 두고, 두 값이 다르면 수동 가격으로 보고 건너뛴다. 이미 청구된 라인도 건너뛴다 (`addons/sale/models/sale_order_line.py:767`-`:804`).
- 따라서 커널의 compute는 "이전 값을 그대로 둔다"를 표현할 수 있어야 한다.

### 5.6 precompute (`models.py:4307`)

INSERT 전에 draft 레코드로 계산해서 함께 넣는다. required인 계산 필드에 필요하다. 같은 compute를 쓰는 필드 중 하나를 호출자가 주면 나머지는 계산되지 않고 비어 있게 된다.

## 6. CRUD 순서

### 6.1 `create` (`models.py:4092`, `_create` `:4351`)

1. 모델 수준 create 권한 (`:4121`)과 필드별 쓰기 권한
2. 기본값 채우기, 금지 필드(`id`, `parent_path`, 로그 필드) 제거, precompute (`:4262`)
3. `_inherits` 부모를 먼저 만들거나 갱신 (`:4178`)
4. INSERT, `parent_path` 계산 (`:4430`)
5. 준 필드를 보호한 상태에서 `modified(all, create=True)` (`:4434`-`:4436`)
6. x2many 쓰기, 그 필드들에 `modified` (`:4449`)
7. 제약 검사 (`:4452`)
8. **레코드 수준 create 권한** (`:4453`). 결과가 접근 도메인 밖이면 전체가 실패한다.
9. inverse 메서드 (`:4206`-`:4222`), inverse 필드의 제약 (`:4234`)
10. 회사 일관성 (`:4236`)

### 6.2 `write` (`models.py:3809`)

1. `check_access('write')`: **쓰기 전 값** 기준 (`:3853`). 쓴 뒤에는 다시 검사하지 않는다. 그래서 사용자는 자기 권한 밖으로 레코드를 넘길 수 있다.
2. 금지 필드 제거, `write_uid`/`write_date` 설정
3. `(write_sequence, index)` 순으로 정렬 (`:3873`). many2one 등 0, monetary 10, x2many 20
4. 보호 대상 결정, 함께 계산되는 형제 필드 중 밀린 것을 먼저 계산 (`:3912`)
5. `modified(관계 필드, before=True)`, 필드별 쓰기, `modified(vals)` (`:3934`-`:3954`)
6. 제약, inverse, inverse 필드의 제약 (`:3961`-`:3991`)
7. 회사 일관성 (`:3993`)

값이 바뀌지 않은 레코드는 건너뛴다 (`fields.py:1675`). `modified(vals)`는 그래도 호출된다.

### 6.3 `unlink` (`models.py:3662`)

1. 접근 검사, `@ondelete` 가드 (`:3671`-`:3674`)
2. flush 후 `modified(all, before=True)` (`:3691`-`:3703`). 의존 레코드는 삭제 **전** 관계로 찾아야 한다.
3. DELETE. FK 동작(cascade, set null, restrict)은 DB가 한다.
4. 캐시 전체 무효화 (`:3796`). ORM은 DB cascade로 지워진 레코드를 모른다. 따라서 **cascade로 지워진 라인의 `@ondelete` 가드와 트리거는 실행되지 않는다.**

### 6.4 `copy` (`models.py:4967`, `:5038`)

- `copy=True`인 필드만 복사한다. callable이면 그 함수가 값을 정한다.
- one2many 라인은 재귀적으로 CREATE로, many2many는 SET으로 바뀐다.

### 6.5 계층 (`parent_path`, `models.py:2425`, `:4464`-`:4523`)

- 형식은 `"1/5/12/"`이고 끝의 `/`가 필요하다. 없으면 `1/5`가 `1/50`의 접두어로 잘못 잡힌다.
- 부모를 바꾸면 하위 전체의 접두어를 고친다. 순환이면 `UserError`다.

## 7. 제약과 onchange

| 종류 | 실행 시점 | 위치 |
|---|---|---|
| SQL CHECK/UNIQUE/FK | DB 문장 실행 시 | `table_objects.py:88`, `:221` |
| `required` | NOT NULL 컬럼 | `registry.py:880` |
| `@constrains('a','b')` | 이름이 create/write 값에 **있을 때만** | `decorators.py:53`, `models.py:1301` |
| `@ondelete` | unlink 직전 | `decorators.py:91` |

- `@constrains`는 점 경로를 받지 않는다. 다른 모델이 바뀌어 조건이 깨지는 경우는 잡지 못한다. 여러 모델에 걸친 불변식은 stored computed 필드나 업무 메서드에서 지켜야 한다.
- `onchange` (`addons/web/models/models.py:2252`)는 draft를 만들고, 바뀐 필드를 적용하고, `@onchange` 메서드를 돌리고, 새로 바뀐 필드가 없을 때까지 반복한 뒤 스냅샷 차이를 돌려준다 (`:2526`). DB에는 쓰지 않는다.
- 최신 모듈은 onchange보다 편집 가능한 계산 필드를 많이 쓴다. `models/` 폴더에서 센 `@api.depends` 대 `@api.onchange` 개수는 sale 96 대 13, purchase 55 대 12, stock 151 대 32, account 285 대 45다.

## 8. 환경, 접근 규칙, 트랜잭션

### 8.1 Environment (`environments.py:45`)

- `(cr, uid, context, su)`는 바뀌지 않는다. `sudo()`는 `uid`를 유지하고 검사만 끈다. uid 1은 항상 su다.
- 현재 회사는 `allowed_company_ids`의 첫 번째다. 사용자의 회사가 아니면 거부한다 (`:238`, `:268`).

### 8.2 `ir.access` (`odoo/addons/base/models/ir_access.py`, `_access_domain` `models.py:3607`)

Odoo 20은 기존의 모델 권한과 레코드 규칙을 `ir.access` 하나로 합쳤다. 열은 `model_id`, `group_id`, `operation`(`crud`의 부분집합), `domain`이다.

```
access(op) = OR(그룹이 있고 사용자가 속한 행의 domain)      -- permission
         AND AND(그룹이 없는 행의 domain)                  -- restriction
         AND (각 _inherits 부모에 대해) link any access_parent(op)
```

- permission이 하나도 없으면 `OR([])`는 FALSE이므로 **기본 거부**다 [실행: `Domain.OR([])`은 FALSE, `Domain.AND([])`은 TRUE].
- 평가 문맥: `user`, `time`, `company_id`, `company_ids` (`ir_access.py:312`).
- 필드의 `groups`는 필드 단위 읽기와 쓰기를 막는다 (`models.py:2739`).

### 8.3 회사 일관성 (`_check_company` `models.py:3355`)

`check_company=True`인 관계 필드의 대상은 `company_id`가 비어 있거나 이 레코드의 회사와 같아야 한다. 모델에 `_check_company_auto`가 켜져 있을 때 자동으로 실행된다.

### 8.4 트랜잭션 (`sql_db.py`)

- 격리 수준은 REPEATABLE READ다 (`:818`). 직렬화 실패, 데드락, 락 실패(`:87`)는 요청 전체를 최대 5회 다시 실행한다. 대기 시간은 `uniform(0, 2^n)`초다 (`odoo/http/retrying.py:23`, `:27`). `IntegrityError`는 재시도하지 않고 사용자용 `ValidationError`로 바꾼다.
- 커밋: flush, precommit 훅, DB commit, postcommit 훅 순이다 (`:554`). 메일이나 외부 호출은 postcommit에 두어야 롤백된 거래의 부작용이 나가지 않는다.
- 세이브포인트: 진입할 때 flush하고 상태를 쌓는다. 롤백하면 값, dirty, `tocompute`를 함께 되돌린다 (`:158`, `environments.py:1024`-`:1052`).
- `now()`는 트랜잭션 안에서 고정이다 (`:339`).

## 9. 숫자 규칙

- 기본 반올림은 HALF-UP이며 0에서 먼 쪽으로 간다 (`odoo/tools/float_utils.py:72`). [실행] `2.675 → 2.68`, `-2.675 → -2.68`, `1.005 → 1.01`, 단위 0.05에서 `12.325 → 12.35`, `12.324 → 12.30`.
- 비교는 **각각 반올림한 뒤** 비교하고, `is_zero`는 **차이를** 반올림한다. 그래서 2자리에서 `compare(0.006, 0.002) = 1`인데 `is_zero(0.006 - 0.002) = True`다 [실행].
- 라인별 반올림과 전체 반올림은 다르다. 10/3을 세 라인으로 나누면 `3.33 × 3 = 9.99`, 합친 뒤 반올림하면 `10.00`이다 [실행].

**정수 구현이 안전하다는 근거** [실행]: 값을 정수로 두고 "0에서 먼 쪽 half"로 반올림한 결과를 원본 `float_round`와 비교했다. 6가지 설정(0.01, 0.05, 1 단위, 정확한 중간값 포함, 최대 10^10)에서 각 20만 건, 모두 120만 건 중 불일치는 0건이다. 입력은 소수 3~6자리의 십진수로 한정했다.

```
round_step(n, den) = sign(n) * ((2*|n| + den) / (2*den))     -- 정수 나눗셈
```

## 10. 최소 커널 설계 (Rattle)

아래 코드는 **구조를 보이는 스케치이며 컴파일하지 않았다**. Rattle에 관한 말은 로컬 사본 `rattle-reference.md`를 읽은 것이다.

### 10.1 언어 특성에서 오는 결정

- **panic은 unwind 없이 프로세스를 끝낸다.** 검증 오류를 panic으로 처리하면 서버가 죽는다. 모든 업무 오류는 `Result<_, KernelError>`로 돌려주고, 롤백은 호출자가 명시적으로 한다.
- 보통 Rattle에서는 정수 연산마다 오버플로 증명이 필요하고, `#![dialect(Rust)]`에서는 증명 없이 넘치면 panic이다. 금액 연산은 작은 순수 함수로 모아 계약을 붙이고, 나머지 모듈은 dialect로 시작하는 것이 현실적이다.
- `f64`는 NaN 증명 부담이 있고 돈에도 맞지 않는다. 정수 스케일을 쓴다.
- 매우 큰 crate는 증명이 한계에 걸릴 수 있다고 문서에 적혀 있다. 커널을 `value`, `money`, `domain`, `registry`, `store`, `access`, `txn` 같은 작은 crate로 나눈다.

### 10.2 자료 구조

```
enum Value { Null, Bool(bool), Int(i64), Dec{units: i64, scale: u8}, Text(String),
             Date(i32 일수), DateTime(i64 UTC 초), Ref(RecId), Refs(Vec<RecId>) }

struct FieldDef { name, kind, store, required, readonly, copy, default,
                  compute: Option<ComputeId>, inverse: Option<InverseId>,
                  depends: Vec<Path>, related: Option<Path>, recursive, precompute,
                  ondelete, inverse_field, check_company, groups, write_seq }

struct ModelDef { name, fields, order, rec_name, active_field, parent_field,
                  delegates: Vec<(ModelId, FieldId)>, constraints, uniques,
                  delete_guards, check_company_auto }

struct Registry { models, triggers: Map<FieldId, Vec<Trigger>> }   // 부팅 후 불변
struct Trigger  { path_back: Vec<FieldId>, targets: Vec<FieldId> }

struct Txn { base: &Store, overlay: Map<(ModelId, RecId), Row or Deleted>,
             tocompute: Map<FieldId, Set<RecId>>, protected: Stack,
             undo: Vec<UndoMark>, post_commit: Vec<Event>, now: i64 }

struct Env  { uid, su, company, companies, lang }   // 불변, 값으로 전달
```

- 키가 있는 컬렉션은 `BTreeMap`을 쓴다. 순회 순서가 고정되어 재계산과 테스트 결과가 매번 같다.
- compute는 `fn(&ReadCtx, RecId) -> Result<Vec<(FieldId, Output)>>` 형태로 등록하고, `Output`은 `Set(Value)` 또는 `Keep`이다. 선언한 출력 필드를 모두 돌려줘야 하므로 값을 빠뜨린 compute가 생기지 않는다. `Keep`은 stored 필드에만 허용한다 (5.5의 수동 가격).
- one2many는 저장하지 않는다. many2one의 역색인 `(field, target) → Set<RecId>`에서 읽는다. inverse 캐시 불일치가 원천적으로 없어진다.

### 10.3 알고리즘

```
write(env, ids, vals):
  check_access(env, write, ids)                      // 이전 값
  vals = 금지 필드 제거 + write_uid/write_date, write_seq 순 정렬
  marks = affected(관계 필드, 이전 상태)
  protect(vals의 필드와 같은 compute의 형제):
     overlay에 쓰기, 역색인 갱신
     marks += affected(vals의 필드, 이후 상태)
     tocompute += marks - protected
  constraints(vals) ; inverses ; constraints(inverse 필드)
  check_company
  check_access(env, write, ids)                      // [의도한 차이] 이후 값

read(f, id):  tocompute에 (f, id)가 있으면 계산한 뒤 반환
search(m, D): D와 order에 나오는 필드의 밀린 계산을 끝내고, eval(D AND access AND active)

commit:  모든 tocompute를 비운다(상한 초과는 오류) → WAL append + fsync → base에 병합 → post_commit
```

- 검색은 전체 스캔에 `Ref`, unique, `active`, `parent_path` 색인만 더해도 이 규모에서는 충분할 것으로 본다 [미확인: 성능은 재지 않았다].
- 단일 writer이므로 직렬화 재시도가 필요 없다. 읽기는 마지막으로 커밋된 스냅샷을 본다.

### 10.4 Odoo와 일부러 다르게 할 것

| # | 차이 | 이유 |
|---|---|---|
| D1 | write 후에도 접근 도메인을 다시 검사 | 권한 밖으로 레코드를 넘기는 구멍을 막는다 |
| D2 | cascade/set null을 커널이 수행 | 연쇄 삭제된 레코드에도 가드, 트리거, 제약이 적용된다 |
| D3 | 돈과 수량은 정수 스케일 | epsilon 보정이 필요 없다. 9절에서 결과가 같음을 확인했다 |
| D4 | 재계산 상한 초과는 경고가 아니라 오류 | 틀린 합계를 커밋하지 않는다 |
| D5 | 의존성 순환은 부팅 시 거부 (`recursive` 선언 필드 제외) | 실행 중에 발견하지 않는다 |
| D6 | 필드별 `null`과 falsy를 타입에서 구분 | `False`가 null, 0, 빈 문자열을 겸하는 모호함을 없앤다. domain 의미는 4.2의 규칙을 따른다 |

D1은 업무 흐름을 막을 수 있다. 예: 영업 담당자가 자기 건을 다른 사람에게 넘기는 동작. 그런 동작은 명시적인 sudo 메서드로 만들어야 한다.

### 10.5 세로 슬라이스가 실제로 쓰는 기능

| 기능 | 쓰는 곳 | 판단 |
|---|---|---|
| `_inherits` | `product.product`→`product.template` (`addons/product/models/product_product.py:19`), `res.users`→`res.partner` (`odoo/addons/base/models/res_users.py:176`) | 유지 |
| `_parent_store` | product.category, stock.location, account.account, uom.uom, res.partner, res.company | 유지 |
| `recursive` | uom `factor`, category/location의 `complete_name` | 유지 |
| `check_company` | account 99, stock 82, sale 18, product 10, purchase 7, crm 3곳 | 유지 |
| `company_dependent` | account 27, purchase 5, stock 5, product 3, sale 3곳 | 1차에서 제외. 단일 회사면 일반 필드로 충분 |
| `Properties` | stock 7, crm 2, product 2곳 | 제외 |

개수는 각 모듈의 `models/` 폴더를 grep한 근삿값이다.

### 10.6 제외

번역 저장(jsonb), company_dependent, properties, binary/json/reference 필드, 수동(Studio) 모델과 필드, ormcache와 프로세스 간 신호, 읽기 복제본, `compute_sql`과 SQL view, `Domain.custom`, 스키마 마이그레이션, prefetch, transient vacuum(대신 draft 사용), 모듈 제거. `_read_group`은 "그룹 + count/sum"만 남긴다.

## 11. 반드시 지킬 불변식 (테스트 목록)

1. 커밋 시점에 `tocompute`는 비어 있다.
2. 커밋된 readonly stored computed 값은 지금 다시 계산한 값과 같다. 편집 가능한 계산 필드(5.5)는 예외다.
3. 라인을 A에서 B로 옮기면 A와 B의 합계가 모두 맞다.
4. `l ∈ o.lines` ⇔ `l.order_id = o`.
5. 저장된 모든 `Ref`의 대상은 존재한다.
6. `parent_path(x) = parent_path(parent(x)) + id(x) + "/"`이고 순환이 없다.
7. 정규화는 의미를 바꾸지 않는다: `eval(optimize(D), r) = eval(D, r)`. 두 번 적용해도 결과가 같다.
8. `eval(NOT D, r) = not eval(D, r)` (null 포함).
9. permission이 없으면 어떤 레코드도 보이지 않는다.
10. 실패한 요청과 롤백된 세이브포인트는 값과 `tocompute`를 바꾸지 않는다.
11. onchange는 저장소를 바꾸지 않는다.
12. `round(round(x)) = round(x)`, `round(-x) = -round(x)`, `|round(x) - x| <= step/2`.

## 12. 확인하지 못한 것

- PostgreSQL 위의 실제 동작(격리, FK 오류 문구, flush 시점)은 실행해 보지 않았다.
- `_read_group`은 본체만 읽었다. 날짜 단위 묶기, 시간대, `having` 변환은 읽지 않았다.
- `query.py`와 `cache.py`는 구조만 봤다. properties, 번역 필드, binary의 세부 규칙은 보지 않았다.
- 10절의 스케치는 Rattle로 컴파일하거나 증명하지 않았다. `Txn` 규모의 불변식을 Rattle 계약으로 증명할 수 있는지도 모른다. 순수 함수(반올림, domain 정규화, 접근 결합)부터 계약을 붙이고 나머지는 속성 테스트로 확인하는 순서를 권한다.
- 5.2와 5.3의 트리거 예시는 의존성 표를 손으로 만들어 원본 `get_field_trigger_tree`에 넣은 결과다. `resolve_depends` 자체는 실행하지 않았다.
- `sequence`(번호 발급)는 이 문서의 범위 밖이다.

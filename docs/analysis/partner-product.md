# 연락처 · 회사 · 통화 · 단위 · 상품 · 가격표 분석

- 대상: Odoo 20.0 (`odoo/` 체크아웃, HEAD `4170fd70b28b`). 아래 경로는 모두 `odoo/` 기준 상대 경로다.
- 목적: Rattle 로 새로 작성할 ERP 의 동작 명세. 소스·도움말 문구는 옮기지 않았고, 동작을 새로 서술했다.
- 표기: **[실행]** 직접 계산해 확인, **[테스트]** Odoo 테스트 파일의 기대값을 읽음(테스트는 실행하지 않음), **[설계]** Odoo 동작이 아니라 새 구현에 대한 제안. 표기가 없으면 코드를 읽고 확인한 내용이다.

## 0. 먼저 알아야 할 것 (기존 지식과 다른 v20 동작)

1. `uom.category` 가 없다. 단위는 `relative_uom_id` 트리 하나로 표현하고, **환산 시 같은 계열인지 검사하지 않는다** (`addons/uom/models/uom_uom.py:142-172`). kg → 시간도 오류 없이 계산된다.
2. 환율 조회는 `rate.name < date` (**당일 미포함**). D 일자 환율은 D+1 부터 적용된다 (`odoo/addons/base/models/res_currency.py:174-216`, 조건 L189).
3. `is_company` 는 입력값이 아니라 계산값이다: 자신이 commercial partner 이고 유효한 `vat` 가 있을 때만 참 (`odoo/addons/base/models/res_partner.py:971-981`).
4. 가격표 규칙의 계산 방식은 `discount` / `markup` / `fixed` 3 종이다. `discount` 가 과거의 percentage 와 formula 를 모두 담당한다 (`addons/product/models/product_pricelist_item.py:546-606`).
5. 변형 상품의 `lst_price` 는 저장 필드이고 수동으로 덮어쓸 수 있다. `list_price` 나 `price_extra` 가 바뀌면 다시 계산된다 (`addons/product/models/product_product.py:466-476`).
6. 단가 필드는 저장할 때 반올림하지 않는다. "Product Price" 자릿수는 최소 **표시** 자릿수일 뿐이다 (`odoo/orm/fields_numeric.py:124-125`).

## 1. 반올림과 숫자 (`odoo/tools/float_utils.py`)

### 1.1 `float_round` (L72-154)

`step` = `precision_rounding` 또는 `10^-precision_digits`. 둘 중 정확히 하나만 줘야 한다 (L40-56).

1. `n = value / step`
2. `eps = |n| * 2^-50` (상대 오차 허용치)
3. 방식별로 정수화한 뒤 `step` 을 다시 곱한다.

| 방식 | 정의 | 0.5 / 1.5 / 2.5 / -2.5 / 1.2 / -1.2 **[실행]** |
|---|---|---|
| `HALF-UP` (기본) | 절반은 0 에서 먼 쪽 | 1 / 2 / 3 / -3 / 1 / -1 |
| `HALF-DOWN` | 절반은 0 쪽 | 0 / 1 / 2 / -2 / 1 / -1 |
| `HALF-EVEN` | 절반은 짝수 쪽 | 0 / 2 / 2 / -2 / 1 / -1 |
| `UP` | 항상 0 에서 먼 쪽 | 1 / 2 / 3 / -3 / 2 / -2 |
| `DOWN` | 항상 0 쪽 (절사) | 0 / 1 / 2 / -2 / 1 / -1 |

`UP`/`DOWN` 은 ceil/floor 가 아니라 **크기 기준**이다. -1.2 를 `UP` 하면 -2.

예시 **[실행]**: 2.675 @2 → 2.68, -2.675 @2 → -2.68, 6.6×0.175 @2 → 1.16, 12.345 @step 0.05 → 12.35, 1.3 @step 0.5 → 1.5, 457.5 @step 5 → 460, 8.175 @3 `UP` → 8.175, 1.2000001 @2 `UP` → 1.21.

### 1.2 비교

- `float_is_zero(v)`: `|round(v)| < step`.
- `float_compare(a, b)`: **각각 반올림한 뒤** 비교. `is_zero(a - b)` 와 다르다. a=0.006, b=0.002, 2 자리이면 compare = 1, is_zero(a-b) = 참 **[실행]**.
- `float_div(a, b)`: 두 값을 격자에 반올림한 뒤 정수 floor divmod. (50.4, 16.8) → (3, 0.0), (-50.5, 16.8) → (-4, 16.7) **[실행]**.

### 1.3 필드별 자릿수

| 이름 | 기본 | 쓰임 |
|---|---|---|
| Product Unit | 2 | 수량. 저장 시 반올림 (`addons/uom/data/uom_data.xml`) |
| Product Price, Discount | 2 | 표시용 최소 자릿수. 저장값은 그대로 |
| Stock Weight, Volume | 2 | 무게, 부피 (`addons/product/data/product_data.xml`) |

이름이 없으면 2 (`odoo/addons/base/models/decimal_precision.py`). Monetary 필드는 해당 통화의 `rounding` 으로 저장 시 반올림 (`odoo/orm/fields_numeric.py:247-290`).

### 1.4 새 구현 권장 [설계]

- **f64 대신 정확한 유리수/고정소수로 계산하고 마지막에 정수 반올림한다.** 같은 결과가 나오는지 `float_utils.py` 사본과 정확 유리수 구현을 비교했다 **[실행]**.

| 비교 | 표본 | 불일치 |
|---|---|---|
| 5 방식 × 6 종 step, 소수 4 자리 입력 | 200,000 | 0 |
| 시드 단위 간 환산, `UP`/`HALF-UP`/`DOWN` | 131,400 | 0 |
| 통화 환산(금액 2 자리, 환율 6 자리) | 200,000 | 1 |

  불일치 1 건은 -624568.00 × 1410.686472 / 20.301699 @0.001. 정확값 -43398812.50549996 이 절반 경계 바로 아래인데 Odoo 의 eps 가 올려 버린다. 정확 계산(-43398812.505)이 옳으므로 맞출 필요는 없다.
- 단위 계수는 `num/den` 유리수로 저장. 시드 계수는 소수 최대 7 자리(minute 0.0166667)이므로 1e-6 고정소수로는 부족하다.
- 곱셈 중간값은 i128. 금액 1e15(1e-6 단위) × 환율 1e12 = 1e27 로 여유가 있다. 입력 상한을 계약(precondition)으로 명시한다.

## 2. 단위 `uom.uom` (`addons/uom/models/uom_uom.py`)

| 필드 | 규칙 |
|---|---|
| `name` | 필수 |
| `relative_factor` | 기본 1.0, 0 금지 (L51-54). 음수는 막지 않는다 |
| `relative_uom_id` | 부모 단위, 삭제 시 cascade |
| `factor` | 저장 계산값 = `relative_factor × parent.factor`, 부모 없으면 `relative_factor` (L67-73) |
| `sequence` | 생성 시 `min(int(relative_factor×100), 1000)` (L58-65) |
| `active`, `parent_path` | 보관 여부, 트리 경로 |

- 부모가 없으면 `relative_factor` 는 1 이어야 한다 (L95-99).
- 시드로 보호된 단위는 삭제 불가(hour, dozen, pack of 6 예외), 대신 보관 (L30-38, L103-110).

**수량 환산** `_compute_quantity(qty, to, round=True, rounding_method='UP')` (L142-172)

```
qty = 0                → qty
same uom               → amount = qty
otherwise              → amount = qty × self.factor / to.factor
round (기본)           → round(amount, Product Unit 자릿수, 'UP')   # 같은 단위여도 반올림
```

`raise_if_failure` 인자는 받기만 하고 쓰지 않는다.

**단가 환산** `_compute_price(price, to)` (L192-199): `price × to.factor / self.factor`, 반올림 없음.

**포장 단위 맞춤** `_check_qty(qty, uom, method='HALF-UP')` (L174-190): 포장 1 개를 `uom` 으로 환산한 값의 정수배로 맞춘다. 같은 단위면 그대로 반환.

예시:

| 입력 | 결과 | 근거 |
|---|---|---|
| 1,020,000 g → t | 1.02 | [테스트][실행] |
| 1,234 g → kg (`UP`) | 1.24 | [테스트][실행] |
| 1,234 g → kg (`HALF-UP`) | 1.23 | [실행] |
| 7 Units → Dozen (`UP`) | 0.59 (되돌리면 7.08) | [실행] |
| -7 Units → Dozen (`UP`) | -0.59 | [실행] |
| 90 min → h (`UP`) | **1.51** (계수 0.0166667 오차가 올림됨) | [실행] |
| 2/g → 1 t 당 단가 | 2,000,000 | [테스트][실행] |
| 10.0/Unit → 1 Dozen 당 단가 | 120.0 | [실행] |
| 20 Units 를 Pack of 6 에 맞춤 | `HALF-UP` 18, `UP` 24, `DOWN` 18 | [실행] |

**[설계]** (1) 뿌리 단위가 다르면 오류로 거절한다. (2) minute 는 1/60 유리수로 둔다(90 min = 1.50 h). (3) 기본 `UP` 은 구매/재고 수요에는 안전하지만 왕복 환산이 원래 값으로 돌아오지 않으므로, 호출부에서 반올림 방식을 항상 명시한다. (4) `relative_factor > 0` 을 강제한다.

시드(활성): Units, Pack of 6, Hours, Days(8 h), Minutes, mm, m, km, m², ml, L, g, kg, t, KWH. 나머지는 비활성 (Dozens, cm, 영미 단위 등) (`addons/uom/data/uom_data.xml`). 총 30 개, 뿌리 7 개.

권한: `base.group_user` 읽기, `base.group_system` 과 `product.group_product_manager` 편집.

## 3. 통화 (`odoo/addons/base/models/res_currency.py`)

### 3.1 `res.currency`

- `name`(ISO 3 자, 유일), `symbol`, `rounding`(기본 0.01, > 0), `position`(before/after, 기본 after), `active`, `full_name`, `iso_numeric`, 단위 라벨.
- `decimal_places` = `0 < rounding < 1` 이면 `ceil(log10(1/rounding))`, 아니면 0 (L242-248). 0.05 → 2, 0.25 → 1, 1 → 0 **[실행]**.
- 회사가 쓰는 통화는 비활성화 불가 (L138-148).
- 활성 통화가 2 개 이상이면 다중 통화 그룹이 자동으로 켜지고, 1 개 이하면 꺼진다 (L113-136).

### 3.2 `res.currency.rate`

- `rate` = 기준 통화 1 단위당 이 통화의 수량. > 0. `(currency, company, date)` 유일, 회사 null 도 같은 값으로 취급. 뿌리 회사에만 등록 가능 (L537-541).
- 입력 보조값: `company_rate`, `inverse_company_rate`(= 1/company_rate). 함께 들어오면 `rate` > `company_rate` > `inverse_company_rate` 순으로 채택 (L446-451).
- 직전 환율과 20 % 넘게 차이 나면 경고만 표시 (L521-535).

### 3.3 환율 선택 `_get_rates(company, date)` (L174-216)

1. 회사를 뿌리 회사로 바꾼다.
2. `rate.name < date` 이고 회사가 뿌리 회사 또는 null 인 것 중에서 **회사 전용 환율을 먼저**, 그 안에서 최신 날짜를 고른다. 따라서 오래된 전용 환율이 최신 공용 환율을 이긴다.
3. 없으면 가장 이른 환율(전용 먼저). 그것도 없으면 1.0.

`_select_companies_rates` (L380-396)는 시작일을 포함하므로 위와 어긋난다. `addons/product_margin` 만 쓰므로 무시한다.

### 3.4 환산 `_convert(amount, to, company, date, round=True)` (L359-378)

`amount × rate(to) / rate(from)`, 이후 **대상 통화** `rounding` 으로 `HALF-UP`. `round=False` 면 반올림 없음. 같은 통화면 비율 1 이고, 이때도 반올림은 한다. 금액 0 은 0. 환율은 날짜를 안 주면 오늘 날짜 기준이다.

| 환율 (기준 1.0) | 입력 | 결과 [실행] |
|---|---|---|
| X = 1.3388 (0.01) | 100 기준 → X | 133.88 |
| X = 1.3388 | 100 X → 기준 (0.01) | 74.69 (원값 74.693756) |
| J = 133.62 (rounding 1) | 19.99 기준 → J | 2,671 (원값 2,671.0638) |
| X → J 교차 | 100 X → J | 9,981 (원값 9,980.5796) |

시드: 170 개 중 대부분 비활성. `rounding` 분포 0.01(142), 1(18, KRW·JPY 포함), 0.001(7), 0.0001(3). KRW 는 앞에 붙는 ₩ 와 rounding 1, USD 는 앞, EUR 는 뒤. 금액 표시는 기호와 금액 사이에 줄바꿈 없는 공백 (`odoo/tools/misc.py:1608-1624`).

## 4. 국가 (`odoo/addons/base/models/res_country.py`)

- `res.country`: `name`(유일), `code`(2 자, 대문자로 저장, 유일), `phone_code`, `currency_id`, `address_format`, `state_required`, `zip_applicability`(required/optional/not_applicable), `vat_label`, `name_position`.
- `address_format` 은 `%(street)s` 식 키를 가진 여러 줄 서식이며 저장 시 키를 검사한다 (L177-185).
- `res.country.state`: `(country, code)` 유일, 표시 "이름 (국가코드)".
- `res.country.group`: 국가 묶음. 가격표 자동 선택에 쓰인다.
- 2 자 검색어는 `code` 를 먼저 찾는다.

## 5. 연락처 `res.partner` (`odoo/addons/base/models/res_partner.py`)

### 5.1 필드 (L305-405)

| 묶음 | 필드 |
|---|---|
| 식별 | `name`, `complete_name`(저장 계산), `ref`, `vat`, `barcode`, `active` |
| 구조 | `parent_id`, `child_ids`, `type`(contact 기본 / invoice / delivery / other), `commercial_partner_id`(저장 계산), `is_company`(저장 계산) |
| 주소 | `street`, `street2`, `zip`, `city`, `state_id`, `country_id` |
| 연락 | `email`, `phone`, `website`, `function`, `lang` |
| 분류 | `category_id`(태그 m2m), `industry_id`, `user_id`(영업 담당), `company_id`, `color`, `comment` |

- `commercial_partner_id` = 부모가 없으면 자신, 있으면 부모의 commercial (즉 항상 최상위까지 올라감) (L606-612).
- `complete_name` = 부모가 있고 `is_company` 가 아니면 `"{commercial_company_name 또는 부모 이름}, {이름}"`. 이름 없는 invoice/delivery/other 는 유형 라벨을 이름 자리에 쓴다 (L477-489).
- 정렬 `complete_name ASC, id DESC`. 검색 대상 `complete_name, email, ref, vat`.

### 5.2 제약

- `type = 'contact'` 이면 `name` 필수 (L426-429).
- 부모 순환 금지 (L614-617).
- `barcode` 중복 금지 (L695-712).
- 회사를 대표하는 연락처(`is_company` 인 경우만 검사)의 `company_id` 는 비어 있거나 그 회사여야 한다 (L619-630).
- 사용자와 연결된 연락처: 활성 사용자가 있으면 보관 불가 (L990-1011), 삭제도 불가 (L1101-1115).
- `company_id` 변경은 모든 자식에게 전파 (L1035-1045).
- 같은 `vat` 를 가진 다른 연락처는 **경고만** 한다(`same_vat_partner_id`).

### 5.3 부모-자식 동기화 `_fields_sync` (L876-937)

변경된 값만 가지고 아래 순서로 실행한다.

1. **부모에서 내려받기** (`parent_id` 가 설정됐거나 `type` 이 contact 로 바뀜)
   - 자기 주소와 부모 주소가 둘 다 있고 서로 다르면 `type` 을 `other` 로 바꿔 자기 주소를 지킨다.
   - commercial partner 의 `vat`, `additional_identifiers`, `industry_id`, 지정 가격표 중 **값이 있는 것만** 복사.
   - `type = contact` 이고 부모 주소가 있으면 주소를 복사.
2. **부모로 올리기**
   - `type = contact` 이고 주소가 바뀌었으면 부모에 주소 6 필드를 모두 쓴다(부모에서 다시 동기화가 일어난다). 자기 주소가 완전히 비었으면 쓰지 않는다. 주소 없는 부모에 첫 연락처를 주소와 함께 만들면 부모 주소가 채워지는 것도 이 경로다 [테스트].
   - `vat` 와 지정 가격표가 바뀌었으면 부모로 올린다. 빈 값은 올리지 않는다. `industry_id` 는 올리지 않는다.
   - 그 결과 자식에서 `vat` 를 지우면 **자식만 비고 부모는 그대로**여서 둘이 어긋난다 [테스트] (`odoo/addons/base/tests/test_res_partner.py:1069-1083`).
3. **자식으로 내리기**
   - 자신이 commercial entity 이면 바뀐 commercial 필드를 `is_company` 가 아닌 모든 후손에게 쓴다. 이때는 빈 값도 내려간다.
   - 주소가 바뀌었으면 `type = contact` 인 직계 자식에게만 쓴다.

부모를 바꾸면 새 commercial entity 에 없는 이전 값은 지운다 (L1050-1060). 개인 식별자를 가진 연락처에는 `vat` 를 쓰지 않는다 (`_write_commercial_sync`).

`base` 만 놓고 보면 부모가 있는 연락처는 commercial partner 가 항상 최상위이므로 `is_company` 가 참이 될 수 없다. "회사 경계에서 멈춤" 조건은 현지화 모듈이 `is_company` 를 재정의할 때만 의미가 있다.

**[설계]** `vat`·`industry_id`·지정 가격표는 commercial partner 에만 저장하고 자식은 읽기만 한다. 주소는 `type = contact` 인 자식이 부모 주소를 따른다는 규칙을 순수 함수 하나로 만든다. 재귀 `write` 는 쓰지 않는다. 불변식은 §10 참고.

### 5.4 문서용 주소 선택 `address_get(types)` (L1281-1318)

`contact` 를 항상 포함한다. 자신부터 후손을 깊이 우선으로 훑고(`is_company` 인 후손은 넘지 않음), 못 찾으면 부모로 올라가 반복한다. `is_company` 이거나 부모가 없으면 멈춘다. 못 찾은 유형은 찾은 `contact`, 그것도 없으면 자신으로 채운다. 유형마다 먼저 찾은 것이 이긴다.

### 5.5 기타

- 주소 표시: 국가 서식(없으면 기본 서식)으로 만들고 빈 줄과 연속 공백을 제거 (L1329-1368).
- `find_or_create(email)`, `"이름 <메일>"` 빠른 생성 (L1255-).
- 화면에서 국가를 바꾸면 맞지 않는 `state_id` 를 비우고, `state_id` 를 고르면 국가를 채운다.
- `vat` 검증은 외부 `python-stdnum` 과 국가별 검사기 약 45 개에 의존 (L1448-1533). KR 은 전용 검사기가 이 파일에 없고, `odoo/tools/partner_identifiers.py:276` 에 자리 표시 형식(10 자리)만 있다.
- `res.partner.category`(태그: 이름, 색 1-11, 부모), `res.partner.industry`(이름, 전체 이름).

권한: 내부 사용자 읽기, `base.group_partner_manager` 생성·수정·삭제, 본인 연락처는 수정 가능. 회사 규칙: `company_id` 가 비었거나 활성 회사의 상위(자신 포함). 포털은 자기 commercial 트리만 (`odoo/addons/base/security/ir.access.csv:37-67`).

## 6. 회사 `res.company` (`odoo/addons/base/models/res_company.py`)

- `name`(유일), `partner_id`(필수, 없으면 자동 생성 L349-377), `currency_id`(필수), `parent_id`, `sequence`, `active`, `color`, `logo`. 주소·메일·전화·`vat` 는 연락처 값을 그대로 읽고 쓴다.
- 상위 회사는 생성 뒤 바꿀 수 없다 (L404-405). 지점의 통화는 뿌리 회사와 같아야 하며, 뿌리에서 바꾸면 내려간다 (L429-441, L470-477).
- 회사 통화는 자동으로 활성화된다 (L394, L407-410).
- 활성 사용자의 기본 회사이면 보관 불가 (L453-468). 보관은 지점에도 적용된다. 복제 불가 (L72-73).
- 국가를 고르면 통화를 제안한다. 시드: 회사 1 개, 통화 USD.

## 7. 상품

### 7.1 모델

| 모델 | 핵심 |
|---|---|
| `product.category` | `name`, `parent_id`, `parent_path`, `complete_name` "A / B", `company_id`. 정렬 `parent_path` (`product_category.py:17`) |
| `product.template` | `name`, `type`(consu 기본 / service / combo), `is_storable`(consu 만), `categ_id`, `list_price`(기본 1.0), `uom_id`, `sale_ok`·`purchase_ok`(기본 참), `company_id`, `active`, 설명 |
| `product.product` | 템플릿 1 : N 변형. `default_code`, `barcode`, `active`, `lst_price`, `standard_price`(회사별), `weight`, `volume`, 속성값 조합 |
| `product.attribute` / `.value` | `create_variant`: always(기본) / dynamic / no_variant. 값에 `default_extra_price` |
| `product.template.attribute.line` | 템플릿 × 속성 × 값 목록(1 개 이상) |
| `product.template.attribute.value` | 템플릿별 값. `price_extra`, 제외 목록, `ptav_active` |
| `product.supplierinfo` | 공급처별 가격 (§8) |
| `product.uom` | 상품 + 단위별 포장 바코드, 바코드 전역 유일 |

- 변형이 하나면 `default_code`, `barcode`, `standard_price`, `weight`, `volume` 을 템플릿에서 바로 편집한다. 여러 개면 템플릿의 `standard_price` 는 0 (`product_template.py:427-482`).
- 음수 원가는 화면 입력 단계에서 거절 (`product_template.py:639`, `product_product.py:593`). 저장 계층 제약은 없다.
- 바코드는 회사 범위 안에서 템플릿·변형·포장을 통틀어 유일 (`product_product.py:430`). `default_code` 중복은 경고만.
- 표시 이름 `"[코드] 이름 (속성값, …)"`. 값이 하나뿐인 속성과 no_variant 속성은 뺀다.
- `uom_id` 를 바꿔도 기존 수량을 환산하지 않고 이름만 바뀐다(경고 표시).

### 7.2 변형 생성 `_create_variant_ids` (`product_template.py:1104-1235`)

1. no_variant 를 뺀 속성 줄만 대상.
2. 값이 하나인 줄은 기존 변형에 덧붙인다(수동 `lst_price` 는 보존).
3. dynamic 속성이 없으면 활성 값의 곱집합에서 제외 조합을 뺀다. 이미 있으면 활성화, 없으면 생성. 한 번에 1,000 개를 넘으면 오류(설정 `product.dynamic_variant_limit`).
4. dynamic 속성이 있으면 기존 유효 변형만 유지하고, 새 조합은 주문 때 만든다.
5. 남은 변형은 삭제를 시도하고, 참조 때문에 안 되면 보관한다.
6. 속성이 없으면 변형은 정확히 1 개. 결과가 0 개면 전체를 되돌리고 오류.

예 [테스트]: SSD 2 × RAM 3 × HDD 3 = 18. RAM16 이 HDD1 을 제외하면 16 (`addons/product/tests/test_product_attribute_value_config.py:327-347`).

보관 연동: 마지막 활성 변형을 보관하면 템플릿도 보관, 변형을 되살리면 템플릿도 활성. 다른 변형은 자동으로 되살리지 않는다 [테스트].

활성 변형의 `(product_tmpl_id, combination_indices)` 는 유일 (`product_product.py:164`). `combination_indices` = 정렬한 속성값 id 목록.

### 7.3 가격과 원가

- `price_extra` = 속성값 `price_extra` 합, `lst_price` = `list_price + price_extra` (또는 수동값).
- `_price_compute(type, uom, currency)` (`product_product.py:1359-1389`): `list_price` 이면 `list_price + (lst_price - list_price) + no_variant 추가금`, 이어서 단위 환산, 마지막에 통화 환산(통화를 넘길 때만, 반올림 있음).
- 이동평균 `_update_standard_price` (`product_product.py:536-548`): 추가 수량 0 이면 무시. 기존 수량 ≤ 0 이면 `추가금액/추가수량`. 아니면 `(기존수량×기존원가 + 추가금액) / 새 수량`. 예: 10 개 @5.00 에 8 개 72.00 입고 → 122/18 = 6.7777… **[실행]**, 반올림 없음.

권한: 내부 사용자 읽기, `product.group_product_manager` 편집 (`addons/product/security/ir.access.csv`).

## 8. 공급처 가격 `product.supplierinfo`

필드: `partner_id`(필수), `product_tmpl_id`(필수), `product_id`(선택), `uom_id`(기본 상품 단위), `min_qty`(기본 1.0), `price`, `discount`, `currency_id`, `company_id`, `date_start`/`date_end`(시작 ≤ 끝), `delay`(기본 1 일), `sequence`(기본 1). 정렬 `sequence, min_qty DESC, price, id` (`product_supplierinfo.py:11`).

`price_discounted` = 상품 단위로 환산한 단가 × (1 - discount/100) (L71-75). 예: 60 / Dozen, 할인 10 % → 4.50 / Unit **[실행]**.

**선택** `_select_seller` (`product_product.py:1274-1329`)

1. 회사·활성 조건으로 거른 뒤 `(sequence, -min_qty, price, id)` 로 정렬.
2. 요청 수량을 공급처 단위로 환산(기본 `UP`)하고 다음을 모두 만족하는 것만 남긴다: 날짜 범위 안(양끝 포함), 공급처가 요청한 연락처 또는 그 부모, 수량 ≥ `min_qty`(Product Unit 자릿수 비교), 변형 지정이 없거나 일치.
3. **첫 번째 줄의 공급처만** 남긴다.
4. 그 안에서 `(회사 통화로 환산한 price_discounted, sequence, id)` 가 가장 작은 것.

공급처를 지정하지 않으면 가장 싼 곳이 아니라 `sequence` 가 앞선 공급처가 뽑힌다. `addons/purchase` 는 해당 공급처 가격이 없을 때 마지막 확정 구매 단가를 대신 쓴다 (`addons/purchase/models/product.py:264-275`).

## 9. 가격표

### 9.1 `product.pricelist`

`name`, `currency_id`(필수), `company_id`, `sequence`(16), `active`, `country_group_ids`, `item_ids`. 정렬 `sequence, id, name`. 다른 가격표의 기준으로 쓰이면 삭제 불가 (`product_pricelist.py:479-490`).

**연락처의 가격표** (`product_pricelist.py:375-460`): 기능 꺼짐 → 없음. 지정 가격표(활성) → 국가 그룹에 연락처 국가가 포함된 첫 가격표 → 국가 그룹이 없는 첫 가격표 → 설정 파라미터 → 아무 첫 가격표.

### 9.2 `product.pricelist.item`

| 필드 | 규칙 |
|---|---|
| `applied_on` | 계산값: 카테고리 있으면 `2_product_category`, 변형 있으면 `0_product_variant`, 템플릿 있으면 `1_product`, 아니면 `3_global` (L197-205) |
| `compute_price` | `fixed`(기본) / `discount` / `markup` |
| `base` | `list_price`(기본) / `standard_price` / `pricelist` + `base_pricelist_id` |
| `fixed_price`, `price_discount` | `price_markup` = -`price_discount` |
| `price_round`, `price_surcharge`, `price_min_margin`, `price_max_margin` | discount/markup 에서만 적용 |
| `min_quantity`, `uom_id`, `date_start`, `date_end` | 적용 조건 |

제약: 기준 가격표 순환 금지 (L349-380), `date_start < date_end`(같아도 안 됨, L383), `min_margin ≤ max_margin`(L395), 범위에 맞는 대상 필수(L400), 기준이 가격표면 `base_pricelist_id` 필수(L345).

### 9.3 규칙 선택

후보 조건 (`product_pricelist.py:295-351`): 같은 가격표, 카테고리가 상품 카테고리의 상위(자신 포함)거나 없음, 템플릿·변형 일치 또는 없음, 날짜 양끝 포함, `uom_id` 없음 또는 요청 단위와 같음.

후보를 다음 순서로 정렬하고 **처음 적용 가능한 규칙 하나만** 쓴다 (`product_pricelist_item.py:12`).

1. 범위: 변형 < 템플릿 < 카테고리 < 전체
2. `min_quantity` 큰 순
3. 카테고리 `parent_path` 역순 (`categ_id desc` 는 대상 모델 정렬을 뒤집어 적용, `odoo/orm/models.py:4843-4848`). 하위가 상위보다 앞선다.
4. id 큰 순

`min_quantity` 가 카테고리 깊이보다 먼저다. 상위 카테고리의 10 개 이상 규칙이 하위 카테고리의 0 개 규칙을 이긴다 [테스트].

최소 수량 비교 (`product_pricelist_item.py:509-516`): 요청 단위가 상품 단위나 규칙 단위와 같으면 수량 그대로, 아니면 상품 단위로 환산(`UP`)해서 `수량 < min_quantity` 이면 탈락. 즉 `uom_id = Dozen` 인 규칙의 `min_quantity` 는 Dozen 개수다.

### 9.4 가격 계산 `_compute_price` (`product_pricelist_item.py:546-606`)

`k(x)` = 상품 단위 금액을 요청 단위로 환산 (`x × uom.factor / product.uom.factor`).

```
규칙 없음      price = 기준가(list_price 계열)를 대상 통화로 환산
fixed          price = k(fixed_price) + conv(k(extra))
                 extra = 변형 규칙이면 no_variant 추가금만,
                         그 외에는 (lst_price - list_price) + no_variant 추가금
discount/markup
  base  = conv(기준가[요청 단위], round=False)
  p     = base - base × price_discount / 100
  p     = round(p, step=price_round, HALF-UP)      if price_round
  p     = p + k(price_surcharge)                   if price_surcharge
  p     = max(p, base + k(price_min_margin))       if price_min_margin
  p     = min(p, base + k(price_max_margin))       if price_max_margin
```

- 결과를 통화로 반올림하지 않는다. 줄 합계를 만드는 쪽의 책임이다.
- `fixed_price`, `price_round`, `price_surcharge`, 마진은 **통화 환산하지 않는다** (가격표 통화 금액으로 간주).
- 반올림은 요청 단위 단가에 적용된다. 그래서 낱개와 묶음의 결과가 비례하지 않는다.
- 0 은 "미설정" 과 같다. `price_min_margin = 0` 은 하한을 만들지 않는다.
- 기준이 다른 가격표면 같은 수량·단위·날짜로 그 가격표를 먼저 계산한다.

| 사례 | 계산 | 결과 |
|---|---|---|
| 할인 | 1000, 5 % | 950 [실행] |
| 할인 + 최소 마진 10 | max(950, 1010) | 1010 [테스트][실행] |
| 추가금 100, 최대 마진 90, 기준 10,000 | min(10100, 10090) | 10090 [테스트][실행] |
| 원가 80, markup 25 % | 80 + 20 | 100 [실행] |
| 끝자리 9.99 | 99.99, 10 %, round 10, 추가금 -0.01: 89.991 → 90 → 89.99 | 89.99 [실행] |
| 단위 차이 | 13/Unit, 10 %, round 10: 낱개 11.7 → 10, Dozen 140.4 → 140 | 10 / 140 [실행] |
| 환산 후 원 단위 정리 | 19.99 × 1385.5 = 27,696.145, 10 %, round 100, 추가금 -10 | 24,890 [실행] |
| 연쇄 | 200 에 10 % 할인한 가격표를 기준으로 markup 5 % | 180 → 189 [실행] |
| 고정가 + 추가금 | 템플릿 규칙 100, 변형 list 100 / lst 120 | 120 [테스트] |
| 고정가 변형 규칙 | 125 | 125 [테스트] |
| 톤 단위 규칙 | 100/t, 추가금 -10/t, 최소 3 t: 3,500 kg | 0.09/kg [테스트] |

[실행] 은 위 식을 옮긴 스크립트로 계산한 값이다. Odoo 서버를 실행한 결과가 아니다.

### 9.5 할인율 표시 (판매에서 사용)

할인 규칙이 `discount` 방식이고 할인율 > 0 이며 반올림·추가금·마진이 없으면 "단순 할인"(`is_plain_discount`, L313)이다. 기준 가격표가 연쇄될 때는 단순 할인이 이어지는 동안만 거슬러 올라가 할인 전 가격을 구한다 (L654-677). `addons/sale` 은 표시 단가로 `max(할인 전, 할인 후)` 를 쓰므로, 음수 할인(가산)은 할인율이 아니라 단가에 들어간다 (`addons/sale/models/sale_order_line.py:870-887`).

## 10. 불변식 (테스트 또는 Rattle 계약 후보)

1. `round(round(x, s, m), s, m) == round(x, s, m)`, 결과는 `s` 의 정수배.
2. `HALF-*`: `|round(x) - x| ≤ s/2`. `UP`/`DOWN`: `< s`. `|DOWN(x)| ≤ |x| ≤ |UP(x)|`. 모든 방식에서 `round(-x) == -round(x)`.
3. `uom.factor > 0`, `factor == relative_factor × parent.factor`, 트리에 순환 없음.
4. 다른 뿌리끼리의 수량·단가 환산은 `Err` [설계].
5. 반올림 전에는 `qty_a × price_a == qty_b × price_b` (수량과 단가를 함께 환산).
6. `currency.rounding > 0`, `rate > 0`, `(currency, company, date)` 유일. 회사가 쓰는 통화는 항상 활성.
7. 환산 결과는 대상 통화 `rounding` 의 정수배. 같은 통화면 `round(amount)` 와 같다.
8. 선택된 환율의 날짜 `< date`, 없을 때만 가장 이른 환율.
9. `partner.parent` 그래프에 순환 없음. `commercial(p)` 는 부모가 없고 `commercial(commercial(p)) == commercial(p)`.
10. 모든 후손의 `vat` == commercial partner 의 `vat` [설계]. Odoo 는 §5.3 의 경우에 이를 지키지 않는다. 새 구현은 자식의 `vat` 를 저장하지 않고 commercial partner 에서 읽어 불변식을 구조로 보장한다.
11. `type = contact` ⇒ `name` 이 비어 있지 않음.
12. `address_get` 은 요청한 모든 유형에 값을 준다. 결과는 같은 commercial 트리 안에 있다.
13. 지점 통화 == 뿌리 회사 통화.
14. 활성 변형의 `(template, 조합)` 은 유일. 활성 템플릿은 dynamic 이 아니면 활성 변형 ≥ 1.
15. 변형은 no_variant 가 아닌 속성 줄마다 값을 정확히 하나 가진다. 제외 쌍을 함께 가진 활성 변형은 없다.
16. 바코드는 회사 범위 안에서 변형과 포장을 통틀어 유일.
17. 가격표 기준 그래프에 순환 없음 ⇒ 가격 계산이 끝난다(감소 척도: 위상 순서).
18. 규칙 선택은 결정적이다. 정렬 키가 전순서이므로 후보를 넣는 순서와 무관하다.
19. 최소·최대 마진이 모두 있고 `min ≤ max` 이면 결과는 `[base + k(min), base + k(max)]` 안에 있다.
20. 공급처 선택 결과는 요청 수량 ≥ `min_qty` 이고 날짜가 유효하다.

## 11. 화면 구성에 필요한 정보 (A2UI 새 설계용)

Odoo 화면을 옮기지 않는다. 화면이 답해야 하는 데이터 요구만 정리했다.

| 화면 | 목록 열 | 상세 구성 | 동작 |
|---|---|---|---|
| 연락처 | 이름, 사업자번호, 메일, 전화, 도시, 국가, 태그 | 신원 / 주소 / 하위 연락처 / 판매·구매 설정 / 메모 | 하위 연락처 추가, 보관, 중복 `vat` 경고 |
| 상품 | 코드, 이름, 카테고리, 판매가, 원가, 단위, 재고 | 일반 / 속성·변형 / 판매 / 구매(공급처) / 재고 | 변형 생성 미리보기, 보관 |
| 가격표 | 이름, 통화, 국가 그룹 | 설정 / 규칙 목록 / **가격 시험기**(상품·수량·단위·날짜 → 적용 규칙과 단계별 금액) | 규칙 추가 |
| 단위 | 이름, 계수, 기준 단위 | 트리와 환산 시험기 | 보관 |
| 통화 | 코드, 기호, 최신 환율, 활성 | 환율 이력 | 환율 추가 |
| 회사 | 이름, 통화 | 신원 / 주소 / 통화 | 편집 |

가격 시험기와 변형 미리보기는 Odoo 에 같은 형태가 없는 새 제안이다 [설계].

## 12. 권장 범위와 제외

**1 차에 구현**
- 숫자 핵심: 유리수/고정소수 반올림 5 방식, 통화·단위 타입.
- 단위 트리, 통화와 환율, 국가·주(KR, US, EU 일부 시드).
- 회사 1 개(뿌리)와 통화. `company_id` 필드는 남겨 둔다.
- 연락처: 부모·유형·태그·commercial partner·동기화(§5.3)·`address_get`.
- 상품: 카테고리, 템플릿/변형, always·no_variant 속성, 제외 조합, `price_extra`.
- 가격표: 3 방식, 4 범위, 연쇄, 최소 수량, 날짜, 단위. 연락처별 선택.
- 공급처 가격과 선택.

**제외**
- 국가별 `vat` 검증과 VIES, `additional_identifiers`. KR 은 숫자 10 자리 형식 확인만.
- combo 상품, dynamic 속성과 사용자 입력 값, 상품 문서·이미지, 기준 단위 가격 표시, 라벨 인쇄, 가져오기.
- 연락처 병합, 지도 좌표, 활동·메일, 계층 보기, 은행 계좌, 포털.
- 지점 회사, 회사별 원가, 문서 자동 다국어.

## 13. 확인하지 못한 것

- Odoo 서버와 테스트를 실행하지 않았다. [테스트] 값은 테스트 파일을 읽은 것이다.
- `python-stdnum` 이 KR 사업자번호의 검증 숫자를 확인하는지.
- `sale`, `purchase`, `stock`, `account`, `mrp` 가 이 모델들에 더하는 재정의 전체. 확인한 것은 §8 의 구매 단가 대체와 §9.5 의 판매 표시 단가뿐이다.
- `base_address_extended`, 가격표를 확장하는 판매·POS 계열 모듈.
- `parent_path` 는 문자열로 비교되므로(`"1/10/" < "1/2/"`) 같은 깊이의 카테고리 순서가 숫자 순서와 다를 수 있다. 한 상품에 걸리는 후보는 한 조상 사슬 위에 있어 결과에는 영향이 없다고 판단했으나 실행으로 확인하지 않았다.
- Odoo 테스트의 KR 관련 시나리오와 시드 데이터의 실제 설치 결과(파일만 읽었다).

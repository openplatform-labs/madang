# CRM · 판매 서브시스템 분석

- 대상: Odoo 20.0 체크아웃의 `sales_team`, `crm`, `sale`, `sale_management`, `sale_stock`, `sale_crm`
- 방법: 정적 코드 읽기만 했다. Odoo를 실행하거나 테스트를 돌리지 않았다.
- 경로 표기: `odoo/addons/` 기준 상대 경로 `파일:줄`. 같은 절에서 파일명은 아래 약칭을 쓴다.
- 표시: **[O]** = Odoo 코드에서 확인한 동작, **[P]** = 새 구현을 위한 내 제안(Odoo와 다를 수 있음)

| 약칭 | 파일 |
|---|---|
| `so` | `sale/models/sale_order.py` |
| `sol` | `sale/models/sale_order_line.py` |
| `adv` | `sale/wizard/sale_make_invoice_advance.py` |
| `ss.so` / `ss.sol` / `ss.st` | `sale_stock/models/sale_order.py` / `sale_order_line.py` / `stock.py` |
| `lead` | `crm/models/crm_lead.py` |
| `team` / `mem` | `sales_team/models/crm_team.py` / `crm_team_member.py` |
| `tax` | `account/models/account_tax.py` |

## 1. 한눈에 보는 흐름

```
crm.lead(lead) -> convert -> crm.lead(opportunity) -> 견적 생성(sale_crm)
   sale.order draft -> sent -> sale(확정)
        |- sale_stock: 라인별 조달 -> stock.picking -> done 이동 -> qty_delivered
        |- 청구 정책(order/delivery) -> qty_to_invoice -> account.move(out_invoice)
        `- opportunity.expected_revenue 상향(조건부)
```

핵심 설계 사실 다섯 가지.

1. 주문 상태는 `draft/sent/sale/cancel` 네 개뿐이고, 잠금은 상태가 아니라 별도 bool `locked`다 (`so:25-30`, `so:95`).
2. 배송 수량과 청구 수량은 저장된 사실이 아니라 **재고 이동과 송장 라인에서 계산**된다 (`ss.sol:185-210`, `sol:1277-1326`).
3. 청구 가능 여부는 라인의 `qty_to_invoice` 하나에서 파생된다 (`sol:1364-1392`).
4. 문서 합계는 라인 합계의 단순 합이 아니다. 기본값 `round_globally`에서는 문서 단위로 다시 반올림한다 (`account/models/company.py:132-135`, `so:728-743`).
5. `won/lost`는 저장 상태가 아니라 `active`, `probability`, `stage.is_won`의 조합이다 (`lead:564`).

## 2. 모델

### 2.1 sales_team

**`crm.team`** — `name`, `active`, `company_id`(선택), `user_id`(팀장), `member_ids`(멤버십 경유 계산/역산 `team:146-164`), `color`, `sequence`. crm이 `use_leads`, `use_opportunities`(기본 True)를 추가한다 (`crm/models/crm_team.py:24-25`).
- 기본 팀 선택 우선순위 (`team:19-82`): 내가 속한 팀 중 domain 일치 -> 내가 속한 팀 -> context 기본값 -> 회사 팀 중 domain 일치 -> 아무 팀.
- 멤버는 팀의 회사에 접근할 수 있어야 한다 (`team:128`). 기본 데이터 팀은 삭제 불가 (`team:242`).
- 취소되지 않은 주문이 5건 이상인 팀은 삭제 불가 (`sale/models/crm_team.py:36`).

**`crm.team.member`** — `(crm_team_id, user_id)` 활성 조합은 유일 (`mem:43`). 기본은 단일 소속이고, 새 소속을 만들거나 활성화하면 나머지 소속이 보관된다 (`mem:154-213`).

**`crm.tag`** — `name` 유일, `color`.

### 2.2 crm

**`crm.stage`** — `name`, `sequence`, `is_won`, `fold`, `team_ids`(비면 전 팀 공용). 정렬 `sequence, name, id`. `is_won`을 바꾸면 그 단계의 리드도 갱신된다 (`crm/models/crm_stage.py:70`).

**`crm.lost.reason`** — `name`, `active`.

**`crm.lead`** — 한 테이블에 `type`으로 리드와 기회를 함께 담는다 (`lead:126`). 정렬 `priority desc, id desc` (`lead:88`).
- 제약: `0 <= probability <= 100` (`lead:250`), 수주 단계이면 확률 100 (`lead:259`).
- `prorated_revenue` = `expected_revenue × probability / 100`을 소수 2자리로 (`lead:520`).
- 기본 단계 = 팀에 맞고 접히지 않은(`fold` 거짓) 첫 번째 단계 (`lead:341`, `_stage_find` `lead:1002`).
- 날짜 자동 관리 (`lead:761-823`)
  - `date_open`: 담당자가 바뀌면 지금, 비우면 null
  - `date_last_stage_update`: 단계가 바뀌면 지금
  - `date_closed`: 확률 100 이상 또는 보관이면 지금. 확률이 0보다 크게 쓰이거나 비수주 단계로 옮기면 null. 수주 단계끼리 이동하면 유지

### 2.3 sale

**`sale.order`** — 필드 정의 `so:62-500`. 정렬 `date_order desc, id desc` (`so:47`).
- `name`은 생성 시 `ir.sequence` 코드 `sale.order`에서 발급. 기본 형식 `S` + 5자리 (`so:1459-1473`, `sale/data/ir_sequence_data.xml`).
- 확정 주문은 `date_order` 필수 (`so:51`). 확정 시 `date_order`는 확정 시각으로 덮어쓴다 (`so:1681-1689`).
- 거래처 파생 기본값: 청구/배송 주소(`so:595-608`), 재정 위치(`so:611`), 결제 조건(`so:629`), 가격표(초안에서만, `so:643`), 담당자(`so:679`), 팀(`so:692`). 모두 사용자가 덮어쓸 수 있다.
- 통화 = 가격표 통화, 없으면 회사 통화 (`so:654`).
- `validity_date` = 오늘 + `company.quotation_validity_days`(기본 30, 0이면 비움) (`so:553`). `is_expired`는 `draft/sent`에서만 참이 된다 (`so:1116`). **만료가 확정을 막는 코드는 `_confirmation_error_message`에 없다** (`so:1673-1679`).

**`sale.order.line`** — 정렬 `order_id, sequence, id` (`sol:22`).
- `display_type`이 있으면(섹션/하위 섹션/메모) 상품·단위 null, 단가·수량·리드타임 0 (`sol:29-32`).
- 회계 라인은 선급금 라인이 아니면 단위 필수 (`sol:25-28`). 상품 없는 라인도 가능하다.
- `display_type`은 생성 후 변경 불가. 예외는 하위 섹션 -> 섹션 (`sol:1898-1915`).

### 2.4 sale_management / sale_stock / sale_crm

- **`sale.order.template`** — `number_of_days`, `require_signature`, `prepayment_percent`, `note`, `journal_id`, `mail_template_id`, 라인. 견적에서 템플릿을 고르면 라인 전체가 교체되고 서명/선결제/유효일/저널이 덮어써진다 (`sale_management/models/sale_order.py:68-90`).
- **`sale_stock`** — 주문에 `warehouse_id`, `picking_policy`(`direct` | `one`), `picking_ids`, `effective_date`, `delivery_status`를 더한다. `stock.move.sale_line_id`가 연결 고리다.
- **`sale_crm`** — `sale.order.opportunity_id`(같은 회사 또는 회사 없는 기회만, `sale_crm/models/sale_order.py:10-12`), 리드의 `quotation_count`, `sale_order_count`, `sale_amount_total` (`sale_crm/models/crm_lead.py:10-27`).

## 3. 상태 기계

### 3.1 리드와 기회 [O]

| 전이 | 트리거 | 조건 | 효과 |
|---|---|---|---|
| lead -> opportunity | `convert_opportunity` (`lead:1815-1843`) | 활성이고 수주 아님. 아니면 조용히 건너뜀 | `type`, `date_conversion` 기록, 단계 없으면 기본 단계, 거래처 연결/생성, 담당자 순환 배정 |
| pending -> won | `action_set_won` (`lead:1058`) 또는 수주 단계로 이동 | 수주 단계가 있어야 함 | 활성화, 확률 100, `date_closed` |
| pending -> lost | `action_set_lost` (`lead:1052`) | 수주 단계이면 제약 위반으로 실패 | 보관, 확률 0, 실주 사유, `date_closed` |
| lost -> pending | `action_restore` (`lead:1043`) | 보관 상태 | 활성화, 실주 사유 삭제, 확률 재계산 |
| won -> pending | 비수주 단계로 이동 | - | `date_closed` 삭제. 확률은 자동 모드일 때 재계산 |

수주 단계 선택: 현재 단계보다 `sequence`가 큰 첫 수주 단계, 없으면 현재 이하 중 마지막 수주 단계 (`lead:1069-1077`).

"보관"과 "실주"는 다르다. 보관만 하면 확률이 유지되어 `won_status`는 `pending`이지만 `date_closed`는 찍힌다 (`lead:788-789`, `lead:564`).

병합 (`lead:1522-1576`)
1. 2건 이상 5건 이하 (시스템 사용자는 상한 없음)
2. 신뢰도 순 정렬: (기회이거나 활성) > 기회 > 단계 sequence > 확률 > **작은 id** (`lead:1924-1947`). 같은 함수의 설명 주석은 큰 id가 우선이라고 적어 코드와 어긋난다
3. 머리 레코드에 첫 번째 비어 있지 않은 값을 모으고, 설명은 이어 붙이고, 태그·주문은 합집합, 우선순위는 최대
4. 팀에 맞지 않는 단계이면 팀의 첫 단계로 교체
5. 나머지 레코드 삭제

### 3.2 판매 주문 [O]

| 전이 | 트리거 | 조건 | 효과 |
|---|---|---|---|
| draft -> sent | `action_quotation_sent` (`so:1615`) | 모두 `draft`, 아니면 오류 | 상태만 변경 |
| draft/sent -> sale | `action_confirm` (`so:1625-1655`) | 모두 `draft/sent` (`so:1676`), 창고 필요(`ss.so:132`) | `date_order`=지금, 조달 실행(`ss.so:207`), 설정 시 자동 잠금(`so:1668`), 기회 매출 상향 |
| any -> cancel | `action_cancel` (`so:1813`) | `locked`이면 오류. **그 외 상태 검사는 없다** | 초안 송장 취소, 미완료 피킹 취소(`ss.so:253`). 게시된 송장과 완료된 피킹은 남는다 |
| cancel/sent -> draft | `action_draft` (`so:1522`) | 다른 상태는 조용히 무시 | 서명 정보 삭제 |
| 잠금/해제 | `action_lock` / `action_unlock` (`so:1807-1811`) | 상태 검사 없음 | `locked`만 변경 |
| 청구 마감/재개 | `action_close_invoicing` / `action_reopen_order` (`so:1782-1805`) | 마감은 `sale`만 | `invoicing_closed` 변경 -> 주문 `invoice_status`=`invoiced` |

- 삭제는 `draft/cancel`만 (`so:1493`).
- 확정 후 가격표 변경 불가 (`so:1503`).
- 복제 시 선급금 라인 제외 (`so:1475-1491`).

확정 이후 라인 편집 규칙

| 동작 | 결과 | 근거 |
|---|---|---|
| 라인 추가 | 허용. 물품이면 즉시 조달 | `ss.sol:240` |
| 수량 증가 | 차이만큼 추가 조달 | `ss.sol:247`, `ss.sol:379-418` |
| 수량 감소 | 배송 수량 미만이면 오류. 이상이면 음수 조달을 시도하고 미완료 문서에 알림 | `ss.sol:420-425`, `ss.so:155` |
| 상품 변경 | 청구·배송·재고 이동이 있으면 불가 | `sol:1702`, `ss.sol:259` |
| 라인 삭제 | 불가(수량 0으로 대신). 예외는 표시용 라인과 청구 이력 없는 선급금 라인 | `sol:2010-2045` |
| 잠긴 주문 | 상품·이름·단가·단위·수량·세금·할인·분석·주문 변경 불가 | `sol:1967-1983` |

### 3.3 배송 상태 [O] (`ss.so:77-98`)

위에서부터 먼저 맞는 것을 쓴다.

1. 피킹 없음 -> null
2. 모두 취소 -> `cancel`
3. 모두 완료/취소인데 배송 수량이 전부 0 -> null
4. 모두 완료/취소 -> `full`
5. 하나라도 완료이고 배송된 라인이 있음 -> `partial`
6. 하나라도 완료 -> `started`
7. 나머지 -> `pending`

`full`은 "주문 수량을 다 보냈다"가 아니라 "남은 피킹이 없다"는 뜻이다. 재고 모듈이 없는 기본 계산은 수량을 비교한다 (`so:1017-1034`).

### 3.4 라인 청구 상태 [O] (`sol:1395-1433`, `ss.sol:212-237`)

`qty_to_invoice` (`sol:1364-1392`)
- 확정 주문의 일반 라인만 계산하고 나머지는 0
- 정책 `order`: 주문 수량 − 청구 수량
- 정책 `delivery`: 배송 수량 − 청구 수량

`invoice_status` 결정 순서 (첫 번째 일치)

| 순서 | 조건 | 결과 |
|---|---|---|
| 1 | 주문이 `sale`이 아님 | `no` |
| 2 | 선급금 라인이고 남은 미청구 금액 0 | `invoiced` |
| 3 | `qty_to_invoice`가 0이 아님 (소수 2자리 비교, **음수 포함**) | `to invoice` |
| 4 | 정책 `order`, 주문 수량 >= 0, 배송 > 주문 | `upselling` |
| 5 | 청구 >= 주문 | `invoiced` |
| 6 | 정책 `delivery`, 재고 이동이 모두 완료/취소, 완료 1건 이상, 배송 수량 0 아님 | `invoiced` |
| 7 | 나머지 | `no` |

주문 단위 (`so:868-919`): `sale` 아님 -> `no`. 마감 -> `invoiced`. 선급금과 표시용 라인을 뺀 나머지 중 하나라도 `to invoice` -> `to invoice`(단, `no`인 라인이 있고 청구 가능한 것이 할인 상품뿐이면 `no`). 모두 `invoiced` -> `invoiced`. 모두 `invoiced/upselling` -> `upselling`. 나머지 `no`.

## 4. 금액 계산

### 4.1 가격과 할인 [O]

1. 가격표 가격을 구한다. 상품이나 단위가 없으면 0 (`sol:768-804`).
2. 할인 표시 기능이 켜져 있고 규칙이 "정률 할인"형일 때만 `discount`에 분리한다 (`sale/models/product_pricelist_item.py:8-16`). `discount = (기준가 − 가격표가) / 기준가 × 100`, 소수 2자리 (`sol:1012-1043`).
3. 할증은 할인으로 표시하지 않고 단가에 넣는다: 표시 단가 = max(기준가, 가격표가) (`sol:870-887`).
4. 세금 포함/제외 방식과 재정 위치에 맞춰 단가를 변환한다 (`account/models/product.py:426-482`).
5. 다음 라인은 자동 가격 갱신에서 제외된다: 이미 청구된 라인, 선급금 라인, 사용자가 단가를 직접 바꾼 라인(`technical_price_unit`과 다름) (`sol:768-804`).

### 4.2 세금과 반올림 [O]

- 라인 원시 금액 = `price_unit × (1 − discount/100) × quantity`. **할인된 단가를 먼저 반올림하지 않는다** (`tax:1774`).
- `round_globally`(기본): 라인은 원시값을 유지하고, 문서에서 세금별로 원시값 합을 반올림한 뒤 차이를 라인에 1센트 단위로 나눠 준다 (`tax:1941-2039`, `tax:2223-2332`).
- `round_per_line`: 라인 기준액을 반올림하고(`tax:1236`) 세금도 라인마다 반올림한다(`tax:1188`).
- 차이 분배: 비율로 먼저 배분하고 남은 센트는 큰 금액부터 하나씩 (`tax:1873-1938`).
- 전부 세금 포함 가격인 문서는 "기준액+세금"을 반올림한 뒤 세금을 빼서 기준액을 정한다. 그래서 표시 총액이 보존된다 (`tax:2039-2142`).
- 정률 세금: 제외형은 `기준 × 율`, 포함형은 `총액 / (1 + Σ율) × 율` (`tax:1102-1140`).
- 반올림 방식은 HALF-UP(0에서 멀어지는 쪽), 부동소수 보정용 epsilon 포함 (`odoo/tools/float_utils.py`의 `float_round`).

검산한 예 (Fraction 기반 별도 스크립트로 계산)

| 예 | 방식 | 기준액 | 세금 | 합계 |
|---|---|---|---|---|
| 12.12 × 12.12, 23% 제외형, 2줄 | `round_globally` | 293.79 | 67.57 | 361.36 |
| 같은 문서 | `round_per_line` | 293.78 | 67.56 | 361.34 |
| 21.53 × 1, 21% 포함형, 2줄 | `round_globally` | 35.59 | 7.47 | 43.06 |
| 같은 문서 | `round_per_line` | 35.58 | 7.48 | 43.06 |

- 할인 예: 10.05, 15%, 10개 -> 85.425 -> **85.43**. 단가를 먼저 반올림하면 85.40이 되어 틀린다.

### 4.3 단위 환산 [O] (`uom/models/uom_uom.py:142`)

- `결과 = qty × from.factor / to.factor`, 소수 2자리.
- 함수 기본 반올림은 **UP**이지만 배송 수량은 HALF-UP을 명시한다 (`ss.sol:197,207`). 청구 수량은 반올림하지 않는다 (`sol:1320`). `qty_invoiced_posted`는 인자를 주지 않아 기본값 UP이 적용된다 (`sol:1329-1348`).
- 예: 10개를 12개들이 단위로 -> HALF-UP 0.83, UP 0.84.

## 5. 청구

### 5.1 일반 송장 (`so:1986-2203`) [O]

1. 청구 대상 라인 선택: `qty_to_invoice > 0`, 최종 청구(`final`)이면 음수도 포함. 섹션은 청구할 라인이 있을 때만 따라간다. 선급금 라인은 맨 뒤.
2. 표시용 라인만 있는 주문은 건너뛴다. 전체가 비면 오류.
3. `grouped=False`이면 회사, 거래처, 배송지, 통화, 재정 위치, 인코텀즈, 세금 표시 방식이 같은 주문을 한 송장으로 합친다 (`so:1956-1966`).
4. 송장 라인에는 `sale_line_ids`가 남는다. `qty_invoiced`가 이 연결로 계산된다.
5. `final`이고 합계가 음수이면 환불 전표로 바꾼다.
6. 영업 사원은 청구 권한이 없어도 이 경로로는 송장을 만들 수 있다(`sudo`). 결과는 초안이다.

`qty_invoiced`는 **취소되지 않은 모든 송장(초안 포함)**을 센다 (`sol:1303-1326`). 초안을 두 번 만들어 이중 청구하는 일을 막는 장치다. 반대로 금액 필드 `untaxed_amount_invoiced`, `amount_invoiced`는 게시된 송장만 센다 (`sol:1451`, `sol:1486`).

환불: 송장 역분개로 만든 환불은 `sale_line_ids`를 이어받아 청구 수량을 줄인다. 직접 만든 환불은 연결이 없어 줄이지 않는다 (`sale/models/account_move_line.py:41`).

### 5.2 선급금 (`adv:135-300`) [O]

1. 한 번에 주문 하나만. 금액은 양수.
2. 세금 구성별로 나눠 목표 총액에 정확히 맞춘다 (`tax:3577-3806`).
3. 주문에 **수량 0, 단가 = 선급금**인 라인을 추가하고, 송장 라인은 수량 1로 만든다.
4. 그 라인의 `qty_invoiced`가 1이 되므로 `qty_to_invoice` = 0 − 1 = −1. 최종 청구 때 자동으로 차감 라인이 된다.
5. 비율 선급금은 매번 주문 전체 총액 기준이다. 기존 선급금 라인은 수량 0이라 계산에 영향을 주지 않는다 (`adv:172-185`).
6. 선급금 송장을 지우면 그 송장에만 연결된 선급금 라인도 지워진다 (`sale/models/account_move.py:36-43`).

예: 위 361.36 문서의 30% -> 선급금 108.41 (세금 20.27, 기준 88.14). 최종 송장 252.95 (기준 205.65, 세금 47.30). 두 송장의 합은 361.36.

### 5.3 선결제와 서명 [O]

- 필요 선결제액 = `round(amount_total × prepayment_percent)` (`so:2632`).
- 서명만 필요하면 서명 시 확정, 결제도 필요하면 결제 후 확정 (`sale/controllers/portal.py:348-377`).
- 결제 거래에 주문이 정확히 하나일 때만 자동 확정한다 (`sale/models/payment_transaction.py:119-140`).

## 6. 재고 연동 [O]

- 조달 필요량 = 주문 수량 − (이미 나간/예정된 이동 − 환불 대상 반품) (`ss.sol:306-316`, `ss.sol:379-418`). 매번 전체를 다시 계산하므로 같은 주문을 여러 번 처리해도 중복 조달되지 않는다.
- 건너뛰는 경우: `sale` 아님, `locked`, 물품(`consu`) 아님.
- 기한 = `commitment_date` 또는 라인 예상일(`date_order + customer_lead`일). 계획일 = 기한 − `company.security_lead`일 (`ss.sol:271-299`).
- `picking_policy`: `direct`는 가장 이른 날짜, `one`은 가장 늦은 날짜로 한 번에 (`ss.so:126`).
- 배송 수량 = 완료된 출고 − 완료된 입고 중 `to_refund`인 반품 (`ss.sol:185-210`). `to_refund`가 꺼진 반품은 배송 수량을 줄이지 않는다.
- 주문에 없던 상품을 피킹에서 출고 완료하면 주문에 수량 0짜리 라인이 생긴다 (`ss.st:310-355`).

## 7. 접근 권한 [O] (`*/security/ir.access.csv`)

세 역할은 누적이다: 본인 문서 영업 ⊂ 전체 문서 영업 ⊂ 관리자.

| 모델 | 본인 문서 | 전체 문서 | 관리자 |
|---|---|---|---|
| `sale.order` | 생성·읽기·수정, 담당자가 나이거나 비어 있음 | 생성·읽기·수정 | + 삭제 |
| `crm.lead` | 생성·읽기·수정, 같은 조건 | 생성·읽기·수정 | + 삭제 |
| `crm.stage`, `crm.lost.reason` | 읽기 | 읽기 | 전체 |
| `crm.tag` | 생성·읽기·수정 | 생성·읽기·수정 | + 삭제 |

- 그룹 없는 행은 모두에게 적용되는 회사 제한이다. 주문은 접근 가능한 회사만, 리드는 회사가 비어 있어도 허용.
- 주문 라인은 본인 문서 영업도 삭제 권한이 있다(확정 후 삭제는 3.2의 규칙이 막는다).
- 회계 담당과 창고 담당은 주문 읽기·수정이 가능하다.

## 8. 새 구현 제안 [P]

### 8.1 Odoo와 다르게 할 점

1. 금액은 통화 최소 단위 정수, 수량·단가·할인율은 고정 소수 정수. 곱셈은 `i128`로 하고 **마지막에 한 번만** 반올림한다.
2. 단위 환산 반올림은 한 가지(HALF-UP)로 통일한다. Odoo는 같은 흐름에서 세 방식을 섞는다(4.3).
3. `won/lost`를 명시적 enum으로 저장하고 확률은 거기에서 파생한다.
4. 조용히 무시하는 전이(`action_draft`, `convert`)를 오류로 바꾼다.
5. 게시된 송장이나 완료된 출고가 있는 주문은 취소를 막고, 환불·반품을 먼저 요구한다. Odoo는 막지 않는다.
6. `locked`는 `sale` 상태에서만 참이 될 수 있게 한다.
7. 만료된 견적 확정은 막지 않되 확인을 받는다.

### 8.2 범위

- 1차: 팀/멤버, 단계, 태그, 실주 사유, 리드(전환·수주·실주·복원·병합), 주문/라인/섹션/메모, 확정·잠금·취소, 두 청구 정책, 배송 연동, 일반 송장, 세 가지 역할
- 2차: 선급금, 견적 템플릿, 여러 주문 통합 송장, 문서 할인
- 제외: 나이브 베이즈 예측 점수(대신 단계별 기본 확률), 리드 자동 배정, 콤보 상품, 포털·서명·온라인 결제, 비용 재청구·분석 배분, 조기 결제 할인, 반복 매출, 메일·활동, 회사 간 거래·직송, EDI

### 8.3 화면(A2UI) 단위

- 파이프라인 보드(단계별 열, 합계는 예상 매출), 리드 상세
- 견적/주문 목록(청구 상태·배송 상태 필터), 주문 상세(라인 표, 합계, 상태별 동작)
- 청구 대기 목록, 선급금 입력

상태별 동작 노출은 3.1과 3.2 표를 그대로 쓰면 된다. 서버가 "지금 가능한 동작" 목록을 계산해 화면에 내려 주는 구조를 권한다.

## 9. 확인하지 못한 것

- 실행으로 검증한 동작은 없다. 4.2, 4.3, 5.2의 숫자는 코드에서 읽은 공식을 내가 따로 계산한 값이다.
- Rattle 언어의 계약 문법과 표준 라이브러리는 확인하지 않았다. 불변식은 자연어로만 적었다.
- 가격표 규칙 계산(`product` 모듈), 조달 규칙 실행(`stock.rule`), 송장 게시 분개(`account`)는 이 문서의 범위가 아니다.
- 리드 자동 배정(`crm/models/crm_team.py`)은 대상 선정 부분까지만 읽었다.
- 수량 감소 시 음수 조달이 기존 이동을 줄이는 방식은 `stock` 쪽 코드라 추적하지 않았다.

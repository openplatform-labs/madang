# 구매·재고 분석 (purchase, stock, purchase_stock, stock_account)

대상: Odoo 20.0 (`odoo/release.py`). 코드를 직접 읽어 동작만 우리말로 정리했다. 테스트는 실행하지 않았고, 수치 예시는 테스트 파일의 기대값을 읽거나 손으로 다시 계산한 것이다.
표시: **[사실]** 코드에서 확인, **[제안]** 새 시스템 설계 의견, **[미검증]** 읽지 않았거나 확정하지 못한 것. 표시가 없으면 [사실]이다.

경로 약칭 (모두 `odoo/addons/` 기준)

| 약칭 | 파일 |
|---|---|
| SQ | stock/models/stock_quant.py |
| SM | stock/models/stock_move.py |
| ML | stock/models/stock_move_line.py |
| SP | stock/models/stock_picking.py |
| PT | stock/models/stock_picking_type.py |
| LOC / WH / RU / OP / LOT | stock/models/stock_location.py / stock_warehouse.py / stock_rule.py / stock_orderpoint.py / stock_lot.py |
| SPR | stock/models/product.py |
| UOM | uom/models/uom_uom.py |
| PO / POL | purchase/models/purchase_order.py / purchase_order_line.py |
| PSO / PSL / PSR / PSM / PSS | purchase_stock/models/purchase_order.py / purchase_order_line.py / stock_rule.py / stock_move.py / stock.py |
| VM / VP | stock_account/models/stock_move.py / product.py |
| AM / AC | account/models/account_move.py / company.py |

---

## 0. 먼저 알아야 할 다섯 가지

1. **수량은 quant 하나가 진실이다.** quant = (product, location, lot, package, owner)별 `quantity`와 `reserved_quantity` (SQ:62-118). 재고 이동은 출발지에서 빼고 도착지에 더하는 복식부기다. 거래처·고객·재고손실·생산도 "가상 위치"라서 전체 합은 항상 0이다.
2. **예약량과 완료량이 같은 필드다.** `stock.move.line.quantity`는 완료 전에는 예약량, 완료 후에는 이동량이다. "실제로 집었다"는 별도 플래그 `picked`가 나타낸다 (ML:39-45, SM:121, SM:171).
3. **`reserved ≤ quantity`는 Odoo의 불변식이 아니다.** 자동 예약은 이를 지키지만 수동 편집은 지키지 않고, 음수 재고도 허용한다 (§3.4).
4. **영수·출고는 기본적으로 분개를 만들지 않는다.** 평가액은 `stock.move.value`에 저장되고, 분개는 청구서 전기 시점(perpetual) 또는 마감 시점(periodic)에 생긴다 (§8).
5. **예전 버전과 다른 점**: `procurement.group` 대신 `stock.reference`, `location_final_id` 대신 `forecasted_location_id`, 스크랩은 별도 모델이 아니라 `stock.move.is_scrap`, PO에 `done` 상태 없음(대신 `locked`), UoM 카테고리 없음, 평가 레이어(SVL) 모델 없음(`stock.move.value` + `product.value`).

---

## 1. 모델 요약

### 1.1 위치·창고

`stock.location` (LOC:13)
- `usage`: supplier / view / internal / customer / inventory / production / transit, 기본 internal (LOC:33-41). `location_id` 부모, `parent_path`, `complete_name`(계산), `company_id`(없으면 공유), `removal_strategy_id`, `replenish_location`, `warehouse_id`(계산).
- **예약 우회 위치** = supplier, customer, inventory, production (LOC:406-408). transit·internal·view는 우회가 아니다.
- 보호: 회사 변경 금지, quant가 있으면 view로 변경 금지, 양수 재고가 있으면 usage 변경 금지, 창고가 쓰거나 재고/예약이 남은 위치는 보관 처리 금지 (LOC:225-264).

`stock.warehouse` (WH:23)
- `name`, `code`가 회사별 유일 (WH:91, 95). 생성 시 view 위치 + Stock 위치, 단계 설정에 따라 Input/Quality Control/Output/Packing Zone, 그리고 picking type과 시퀀스(`<CODE>/IN/` 등)를 만든다.
- `reception_steps` one_step/two_steps/three_steps, `delivery_steps` ship_only/pick_ship/pick_pack_ship (WH:56-65).

단계별 경로 (WH:769-794)

| 설정 | 규칙 순서 |
|---|---|
| one_step | Supplier→Stock pull(in) |
| two_steps | Supplier→(Input) pull(in), Input→Stock push(store) |
| three_steps | Supplier→(Input) pull(in), Input→QC push, QC→Stock push |
| ship_only | Stock→Customer pull(out) |
| pick_ship | Stock→(Output) pull(pick), Output→Customer push(out) |
| pick_pack_ship | Stock→(Pack) pull(pick), Pack→Output push, Output→Customer push(out) |

괄호는 picking type의 기본 도착지에서 실제로 멈추는 위치다. 최종 목적지는 `forecasted_location_id`에 남고, 다음 단계는 앞 단계가 **완료될 때** push 규칙이 만든다.

`stock.picking.type` (PT)
- `code` incoming/outgoing/internal (PT:73), `reservation_method` at_confirm/manual/by_date (PT:98), `use_create_lots`/`use_existing_lots` (PT:87-91), `create_backorder` ask/always/never, 기본 ask (PT:193-199), `return_picking_type_id`, 기본 출발·도착 위치, `sequence_id`.

### 1.2 이동 문서

`stock.picking` (SP:17): 이동 묶음. `name`(타입별 시퀀스, 회사별 유일 SP:194), `picking_type_id`, `partner_id`, `location_id`/`location_dest_id`, `move_type`(direct=가능한 만큼, one=한 번에), `state`(계산), `scheduled_date`(계산), `date_done`, `backorder_id`, `return_id`, `move_ids`, `move_line_ids`.

`stock.move` (SM:25-206): 한 제품의 수요 한 줄. `product_uom_qty`=수요(이동 UoM), `product_qty`=수요(제품 UoM, 계산 HALF-UP, SM:405), `quantity`=라인 합(이동 UoM, 반올림 없음, SM:436), `picked`, `state`, `move_orig_ids`/`move_dest_ids`(사슬), `procure_method` make_to_stock/make_to_order, `rule_id`, `propagate_cancel`(기본 True), `origin_returned_move_id`, `is_scrap`, `is_inventory`, `reservation_date`, `price_unit`, `purchase_line_id`(purchase_stock), `value`(stock_account).

`stock.move.line` (ML:21-93): 실제 옮기는 단위. `quantity`(라인 UoM), `quantity_product_uom`(제품 UoM HALF-UP, ML:172), `lot_id`/`lot_name`, `package_id`→`result_package_id`, `owner_id`, `location_id`→`location_dest_id`, `picked`.

`stock.lot` (LOT): (product, name)이 회사 안에서 유일하고, 회사 없는 lot과도 겹칠 수 없다 (LOT:117-139).

`stock.quant` (SQ:62-118): `quantity`, `reserved_quantity`, `available_quantity`=quantity−reserved (SQ:122), `in_date`(FIFO 기준), 실사용 `inventory_quantity`/`inventory_diff_quantity`(SQ:219)/`inventory_quantity_set`/`user_id`.

### 1.3 조달

`stock.route` + `stock.rule` (RU:42): `action` pull/push/pull_push/(buy), `procure_method` make_to_stock/make_to_order/mts_else_mto, `location_src_id`, `location_dest_id`, `picking_type_id`, `delay`, `auto` manual/transparent, `propagate_cancel`, `sequence`(기본 20).
`stock.warehouse.orderpoint` (OP:22): 최소/최대 재주문 규칙. (product, location, company) 유일 (OP:127), min ≤ max (OP:293). `trigger` auto/manual, `replenishment_uom_id`(배수), `route_id`, `supplier_id`(PSS).

### 1.4 구매

`purchase.order` (PO:80-201): `name`(접두 `P`), `partner_id`, `currency_id`, `currency_rate`, `state` draft/sent/to approve/purchase/cancel (PO:108), `locked` (PO:115), `date_order`(마감), `date_approve`, `date_planned`(라인 최소), `amount_untaxed/tax/total`, `amount_total_cc`(회사 통화), `invoice_status` no/to invoice/invoiced, `receipt_status` pending/partial/full, `picking_type_id`(purchase_stock).
`purchase.order.line` (POL): `product_id`, `product_qty`, `uom_id`, `product_uom_qty`(제품 UoM), `price_unit`, `discount`, `tax_ids`, `date_planned`, `qty_received`, `qty_invoiced`, `qty_to_invoice`, `move_ids`, `move_dest_ids`, `orderpoint_id`, `propagate_cancel`, `display_type`(섹션/노트). SQL 제약: 일반 라인은 제품·UoM·예정일 필수, 섹션/노트는 비어 있어야 함 (POL:132-136).

---

## 2. 상태 흐름

### 2.1 stock.move

상태: draft, waiting(다른 이동 대기), confirmed(재고 대기), partially_available, assigned, done, cancel (SM:107).

| 전이 | 조건·부수효과 |
|---|---|
| draft → waiting | 확인 시 `move_orig_ids`가 있거나 `make_to_order`. MTO면 조달 실행 (SM:1789-1794, 1806-1816) |
| draft → confirmed | 그 밖의 경우. 규칙이 `mts_else_mto`면 **부족분만** 조달: max(수요 − max(free_qty − 같은 배치에서 이미 쓴 양, 0), 0) (SM:1795, 1875-1907) |
| confirmed/waiting/partial → partial/assigned | `_action_assign` (§3.3). 확인 직후 자동 예약 조건: 반품, 우회, at_confirm, 또는 `reservation_date ≤ 오늘` (SM:2058-2062) |
| assigned/partial → confirmed/waiting | 예약 해제. picked 라인은 유지 (SM:1082-1107) |
| * → done | `_action_done` (§4). 취소 불가, 삭제 불가. 되돌리려면 반품 (SM:2281, ML:549) |
| * → cancel | 예약 해제 후 취소, 사슬 전파 (아래) |

상태 재계산 규칙 (SM:2539-2558): done/cancel과 수량 없는 draft는 건너뜀(수량이 있는 draft는 아래 규칙으로 바로 올라감) → `quantity ≥ 수요`면 assigned → `0 < quantity < 수요`면 partially_available → (원천 없는 MTO) 또는 (수요가 양수인 원천 이동 중 미완료가 있음)이면 waiting → 나머지 confirmed.

확인 시 병합 (SM:1350-1362, 1397): 같은 picking의 확인된 이동 중 product, price_unit, procure_method, 출발/도착/forecast 위치, UoM, 제한 소유자, 반품 원본, propagate_cancel, 설명, date_deadline이 같으면 수요를 합친다. 음수 수요 이동은 같은 키의 양수 이동에 흡수되고, 남으면 방향을 뒤집어 반품 이동이 된다 (SM:1446-1466, 1834-1860). PO 수량 감소가 이 경로로 처리된다.

취소 전파 (SM:2280-2320)
- `propagate_cancel` 참이고 형제 원천이 **모두 cancel**이면, 이 이동의 도착지에서 출발하는 다음 이동을 함께 취소. 위치가 이어지지 않는 다음 이동은 MTS로 바꾸고 링크만 끊는다.
- 거짓이고 형제 원천이 모두 done/cancel이면, 다음 이동을 MTS로 바꾸고 링크를 끊는다.
- done 이동은 취소 오류(재고손실행 이동은 예외적으로 조용히 건너뜀).

### 2.2 stock.picking

상태는 저장된 계산값이며 이동 상태의 순수 함수다 (SP:330-376).

1. 이동이 없거나 하나라도 draft → draft
2. 전부 cancel → cancel
3. 전부 done/cancel → done (단, 완료된 것이 스크랩뿐이고 스크랩 아닌 취소가 있으면 cancel)
4. 출발지가 예약 우회 위치이고 모든 이동이 MTS → assigned (입고는 바로 "준비됨")
5. 그 밖에는 대표 이동 상태(SM:1480-1520). `partially_available`은 assigned로 올린다.
   - `move_type=one`: 가장 뒤처진 이동 기준. 부분 예약이면 confirmed.
   - `direct`: 하나라도 assigned/partial이면 준비됨.

예정일 = 미완료 이동 날짜의 최소(direct) 또는 최대(one) (SP:379-387).

### 2.3 purchase.order

| 전이 | 트리거·조건 | 부수효과 |
|---|---|---|
| draft → sent | RFQ 발송 표시 (PO:701) | 없음 |
| draft/sent → purchase | `button_confirm`(PO:714), 모든 일반 라인에 제품이 있음(PO:757), 승인 허용 | `date_approve`=지금, `po_lock='lock'`이면 `locked`(PO:704-707). 입고 picking 생성·확인·예약(PSO:211-215, 392-415) |
| draft/sent → to approve | 승인 허용이 아님 (PO:723-726) | 없음 |
| to approve → purchase | 관리자가 `button_approve` | 위와 같음 |
| draft/sent/to approve/purchase → cancel | `button_cancel`(PO:729). locked가 아니고, draft/cancel이 아닌 청구서가 없어야 함 | 미완료 입고 이동·picking 취소. 완료 입고는 그대로 두고 메모만 (PSO:221-268) |
| cancel → draft | `button_draft`(PO:710). **Python 쪽 상태 가드 없음** | 없음 |

승인 허용 (PO:1339-1348): `one_step`(기본) **또는** `two_step`이고 `amount_total < 한도`(기본 5000 회사 통화를 PO 통화로 환산, **엄격한 미만**) **또는** 사용자가 `group_purchase_manager`. `create`/`write`로 상태를 직접 purchase로 두어도 다시 검사한다 (PO:467, 471, 1350).
삭제는 cancel 상태에서만 (PO:476). 확정 PO의 일반 라인은 삭제 불가 (POL:477).

### 2.4 청구·입고 상태

- `invoice_status` (PO:50-71): purchase 상태가 아니면 no / 라인 중 `qty_to_invoice ≠ 0`이 있으면 to invoice(음수 포함) / 모두 0이고 청구서가 있으면 invoiced / 아니면 no.
- `receipt_status` (PSO:62-71): 입고가 없거나 모두 취소면 비어 있음 / 모두 done·cancel이면 full(잔량을 취소해도 full) / 하나라도 done이면 partial / 아니면 pending. **수량이 아니라 picking 상태로 판정**한다.

---

## 3. quant와 예약 (정확한 규칙)

### 3.1 키와 검색

키 K = (product, location, lot, package, owner). 병합 기준은 여기에 company를 더한다 (SQ:1243).

`_gather` (SQ:790-831)
- **strict**: location·package·owner 정확히 일치(없음은 없음끼리), lot은 "요청 lot 또는 없음".
- **비 strict**: location은 하위 포함, lot을 주면 "그 lot 또는 없음", package/owner는 준 경우에만 일치.
- 정렬: 출고 전략 순서 후 **lot 있는 quant 먼저**(안정 정렬). 전략 결정: 제품 카테고리 → 위치 부모 방향 → fifo (SQ:658).
  - fifo: `in_date` 오름차순, id / lifo: `in_date` 내림차순, id 내림차순 / closest: 위치 `complete_name`, id 내림차순 (SQ:781, 829).

### 3.2 가용량

`_get_available_quantity` (SQ:833-872)
- 추적 없음: `max(0, Σquantity − Σreserved)`. 하위 위치의 음수 quant도 합산되어 전체 가용량을 줄인다.
- lot/serial: lot별(그리고 "무lot"별) 소계를 구해 **양수 소계만** 더한다. strict이고 lot을 지정하면 무lot quant는 제외.
- `allow_negative`면 0으로 자르지 않는다.

`_get_reserve_quantity(need)` (SQ:874-954)
1. `q = min(need, available)`.
2. 비 strict이고 이동 UoM ≠ 제품 UoM: 이동 UoM으로 **DOWN**, 다시 제품 UoM으로 **HALF-UP** (SQ:905-907).
3. serial인데 q가 정수가 아니면 0 (SQ:909-911).
4. quant를 순서대로 돌며 `free = quantity − reserved`가 양수인 것만 사용. 같은 (location, lot, package, owner)의 음수 free가 있으면 먼저 상쇄한 뒤 나머지를 가져간다 (SQ:926-945).
5. need가 음수(해제)면 총 예약량을 넘는 해제는 오류 (SQ:918-922).

### 3.3 `_action_assign` (SM:2141-2278)

대상: `picked`가 아니고 confirmed/waiting/partially_available. 부족분 = 수요 − 현재 quantity, 제품 UoM으로 HALF-UP.

| 경우 | 동작 |
|---|---|
| 우회(출발지가 가상 위치 또는 비재고 제품) | quant를 건드리지 않고 라인을 만들어 **항상 assigned**. serial이면 1개짜리 라인 N개 (SM:2173-2211) |
| 원천 이동 없음 + MTO | 건너뜀 (SM:2216) |
| 원천 이동 없음 + MTS | 비 strict로 quant 예약. 전부면 assigned, 일부면 partial, 0이면 변화 없음 (SM:2218-2231) |
| 원천 이동 있음 | **원천이 실제로 가져온 것만**: 완료된 원천 라인을 (도착지, lot, 결과 package, owner)로 묶고, 형제 이동이 완료·예약한 양과 자기 예약분을 뺀 뒤, 각 묶음을 strict로 예약 (SM:2086-2139, 2232-2266) |

### 3.4 예약량이 바뀌는 지점 전체

| 지점 | reserved 변화 | 가용량 검사 |
|---|---|---|
| 라인 생성(미완료) ML:390-404 | +`quantity_product_uom` | **없음** |
| 라인 수정 ML:467-493 | 옛 키 −옛값, 새 키 +새값 | **없음**(주석은 "가능한 최대"라 하지만 코드는 전량 예약). 음수만 오류 |
| 라인 삭제 ML:558-563 | −값 | 해당 없음 |
| 라인 완료 ML:709 | −값 | 해당 없음 |
| 이동 quantity 증가 SM:2599-2678 | 같은 키 quant → 다른 quant → **근거 없는 라인** 순서로 생성 | 마지막 단계는 없음 |
| 이동 quantity 감소 SM:467-485 | 마지막에 만든 라인부터 역순 해제 | 해당 없음 |

예약 해제(ML:558-563)와 완료 시 해제(ML:709, 774)는 출발지가 예약 우회면 아무것도 하지 않는다.

`_update_available_quantity` (SQ:1078-1145): 첫 번째 잠글 수 있는 quant를 갱신한다. `quantity += Δ`, `reserved = max(0, reserved + Δ)`. 잠글 quant가 없으면(없거나 다른 트랜잭션이 잠금) **새 quant를 만들며, 이때는 0으로 자르지 않는다**(SQ:1131-1144). 그래서 동시성 상황에서 같은 키의 중복 quant나 음수 reserved 행이 잠시 생길 수 있고, `_merge_quants`가 합치며 `greatest(0, Σreserved)`로 보정한다 (SQ:1218-1256).

### 3.5 불변식

R1. **예약 대응**: 우회 위치가 아닌 K마다 `Σ quant.reserved(K) = Σ line.quantity_product_uom(K)`, 라인은 storable 제품이고 상태가 waiting/confirmed/partially_available/assigned인 것. `_clean_reservations`(SQ:1182-1215)가 이 등식을 기준으로 quant 쪽을 고친다. 즉 이것이 설계 의도이며, 스케줄러가 돌 때마다 복구된다(RU:713).
R2. **예약 하한**: 병합·정리 후 `reserved(K) ≥ 0`. 우회 위치는 0.
R3. **`reserved(K) ≤ quantity(K)`는 보장되지 않는다.** 자동 예약 경로는 넘기지 않지만 §3.4의 수동 경로는 넘길 수 있다. 완료 시 `quantity − reserved < 0`이 되면 `_free_reservation`이 같은 K의 다른 미집기 예약을 회수한다 (ML:712-718, 858-904).
R4. **보존**: 완료 라인마다 출발 K에서 q를 빼고 도착 K'에 같은 q를 더한다 (ML:709-711). 따라서 storable 제품·lot마다 모든 위치(가상 포함) `Σ quantity = 0`. 실사도 손실 위치를 상대로 하는 이동이라 예외가 아니다(SQ:1036-1068). 직접 입력된 데이터나 lot↔무lot 보정(ML:776-783, lot별 합은 바뀌고 제품 합은 유지)은 예외.
R5. 병합 후 (K, company)마다 quant 최대 1개. view 위치에는 quant 불가(SQ:646), 제품은 storable(SQ:623), lot.product = quant.product(SQ:652).
R6. serial: (product, 재고손실 아닌 위치, lot)마다 `|Σ quantity| ≤ 1`. 완료·라인 수정 후 검사(SQ:627, SM:2350, 2436). 회사 전체 중복은 경고만(SQ:1529).
R7. 이동 라인 quantity ≥ 0 (ML:187). lot.product = line.product (ML:177).
R8. 사슬: 원천이 있는 이동은 "완료된 원천 라인이 가져온 양 − 형제가 가져간 양"보다 많이 자동 예약할 수 없다.

`_free_reservation` 회수 순서 (ML:850-856): 같은 picking 먼저 → 예정일이 **늦은** 것 먼저 → id 큰 것 먼저. picked 라인과 이번에 처리 중인 라인은 제외. 영향받은 이동은 MTS로 바뀌고 원천 링크를 잃은 뒤 다시 예약을 시도한다.

예: K 재고 10. A 예약 6, B 예약 4. A를 8로 늘려 완료 → 예약 8 해제, 재고 2, 남은 예약 4 → 가용 −2 → B 예약 4→2, B는 partially_available. 최종 재고 2, 예약 2.

### 3.6 [제안] 새 시스템에서 강화할 규칙

- 단일 기록자 + WAL이면 중복 quant와 음수 reserved를 아예 없앨 수 있다. 모든 커밋 상태에서 R1·R2·R5를 계약으로 둔다.
- internal/transit에서 `0 ≤ reserved(K) ≤ max(quantity(K), 0)`를 불변식으로 두고, 초과는 명시적 명령 `force_pick`으로만 허용한다. 이 명령은 같은 트랜잭션에서 남의 예약을 회수해 불변식을 다시 맞춘다.
- 음수 재고는 회사 설정으로 허용/금지. 금지면 완료 시 `quantity(K) ≥ q`를 사전조건으로 요구한다.
- 수량은 **제품 UoM의 고정소수점 정수**로만 저장한다. 이동 UoM은 표시·입력용.

---

## 4. 완료 처리 (`_action_done`)

picking 검증 `button_validate` (SP:1211-1280)
1. draft면 확인하고, quantity가 0인 이동은 수요로 채운다.
2. 점검 (SP:1164): 빈 이동, 모두 0인 수량, lot 누락 → 오류.
3. 수량은 있는데 picked가 하나도 없으면 전체를 picked로 (SP:1307-1321).
4. picking type `create_backorder`가 ask이고 (picked 아닌 수요가 있음 또는 picked 수량 < 수요)이면 질문 (SP:1388-1401). never는 잔량 취소, always는 항상 백오더.

이동 완료 (SM:2357-2439)
1. draft 이동 확인. picked 이동의 미집기 라인 삭제.
2. 수량이 0이거나 picked가 아닌 이동은 (수요 0) 또는 (백오더 안 함)이면 취소, 아니면 남겨 둔다.
3. 백오더 하기: 수요 − quantity > 0이면 분할 (SM:2444-2531). 새 이동은 원천·대상 링크를 물려받고 병합·조달 없이 확인된다. 원 이동의 수요는 줄어든다. **초과 입고(quantity > 수요)는 그대로 받아들인다.**
4. 백오더 안 하기: 분할하지 않는다. 이동은 수요 > quantity인 채 done이 된다.
5. 라인 완료: 음수 오류, 0은 삭제, lot 필수 검사. `use_create_lots`면 이름으로 찾아 쓰거나 새 lot 생성 (ML:589-673). 라인마다 예약 해제 → 출발 −q → 도착 +q. 도착 quant의 `in_date`는 출발 quant의 것을 이어받는다(FIFO 순서 유지).
6. 상태 done, date=지금.
7. push 규칙으로 다음 이동 생성 (SM:1274-1333). 다음 이동이 이미 이어져 있거나 실사 이동이면 건너뜀(SM:2342).
8. 이어진 다음 이동을 예약. 위치가 이어지지 않으면 링크를 끊고 MTS로.
9. 남은 이동을 새 picking(`backorder_id`)으로 옮기고 picked 해제, at_confirm이면 바로 예약 (SP:1432-1469).
10. serial 중복 검사.

입고·내부 이동 완료 후에는 그 도착 위치에서 기다리던 MTS 이동을 우선순위 높은 순, 날짜, id 순으로 다시 예약한다. 같은 `stock.reference`를 가진 이동이 먼저다 (SP:1072-1074, SM:2768-2789).

분할 불변식: `완료 이동 수요 + 백오더 수요 ≈ 원래 수요`. 이동 UoM이 다르면 2자리 반올림 오차가 난다(§9 예시).

반품 (SP:941-1026): 출발·도착을 뒤집은 새 picking, 반품 타입, `origin_returned_move_id` 연결, MTS, 수량 기본 0(교환이면 원 수량). `action_return_all`은 이미 반품한 양을 뺀 수량을 채운다(SP:853).
실사 (SQ:1036-1075): 차이 > 0이면 손실 위치→재고, 아니면 반대로 완료 이동 하나를 만든다. 이동 시작 후 재고가 바뀌었으면 `is_outdated`로 표시(SQ:231).
스크랩 (SM:2994-3035): 수량 > 0, 추적 제품은 lot 필요, 재고손실 위치로 `is_scrap` 이동을 완료하고 필요하면 재조달.

---

## 5. 조달과 규칙

조달 요청 = (product, qty, uom, location, name, origin, company, values) (RU:31).

- `run` (RU:428): consu가 아니거나 수량 0이면 건너뜀. 위치에서 부모 방향으로 규칙 검색. 없으면 오류.
- 규칙 우선순위 (RU:548-625): 요청에 명시된 route → 포장 route → 제품·카테고리 route → 창고 route. 같은 급에서는 route sequence, 그다음 rule sequence.
- pull (RU:262-300): 규칙의 출발지에서 요청 위치로 이동을 만든다. 날짜 = 필요일 − delay. MTO면 그 이동이 확인될 때 다시 조달하므로 사슬이 위로 이어진다.
- buy (PSR:59-163)
  1. 거래처 가격 선택: 수량·날짜·UoM 조건을 단계적으로 풀어 간다 (PSR:394-411). 정렬은 할인가(회사 통화) → sequence → id (product/models/product_product.py:1307-1329).
  2. 가격이 없음: 재주문 규칙에서 왔으면 오류(활동 기록), 그 밖에는 downstream 이동을 취소하거나 MTS로 바꾸고 담당자에게 알림.
  3. 합칠 RFQ 검색: **draft** 상태이고 partner, picking type, company, buyer, currency가 같음. 거래처의 `group_rfq`에 따라 같은 reference / 같은 날 / 같은 주로 제한 (PSR:326-360).
  4. 같은 라인이면 수량을 더하고 합친 수량으로 가격을 다시 고른다 (PSR:267-292). 아니면 라인 추가. 필요하면 `date_order`를 앞당긴다.

재주문 규칙 (OP:415-517, 828-836)
- `qty_forecast` = 리드타임+horizon 시점의 `virtual_available` + 진행 중 RFQ 수량(PSS:360).
- `qty_forecast < min`일 때만 `qty_to_order = max(min, max) − forecast`, 배수 UoM이 있으면 **UP**으로 올림. 수동 값이 있으면 그것이 우선.
- 실행 (OP:733): 배치 안에서 savepoint, 실패한 규칙만 빼고 재시도, 실패는 제품에 활동으로 남긴다.
- 자동 규칙은 출고 확인 시에도 즉시 실행된다 (SM:2744, SP:810).

스케줄러 (RU:684-716): 재주문 → 예약(예약일, 우선순위, 날짜, id 순) → quant 정리.

재고 수량 (SPR:143-344): `qty_available`=Σquantity, `free_qty`=−reserved 반영, `incoming`/`outgoing`=미완료 이동의 `product_qty` 합, `virtual_available`=available+incoming−outgoing. 도착지 판단에는 `forecasted_location_id`를 쓴다(없으면 `location_dest_id`). 과거 시점은 완료 라인을 거꾸로 되돌려 계산.

---

## 6. 구매 라인 계산

- `qty_received` (PSL:61-86): 완료 이동 합 − 공급처로의 반품(원본 없음 또는 `to_refund`). 반품의 반품이면서 `to_refund`가 아닌 것은 무시. 서비스 등 재고 이동이 없는 라인은 수동 입력.
- `qty_invoiced` (POL:261-271): 취소되지 않은 모든 청구서(**draft 포함**)의 in_invoice − in_refund.
- `qty_to_invoice` (POL:210-223): purchase 상태에서만. 제품 `purchase_method`가 `purchase`면 `product_qty − qty_invoiced`, `receive`면 `qty_received − qty_invoiced`. 기본값은 서비스=purchase, 그 외=receive (purchase/models/product.py:29).
- 확정 후 수량 변경 (PSL:109-133, 187-225): 차이만큼 이동을 추가하고, 음수 차이는 병합으로 흡수된다. 단가·할인·세금·수량 변경은 완료된 입고의 평가액도 다시 계산한다.
- 이동 단가 (PSL:265-288): 할인가 → 세금 중 원가에 포함되는 몫(`total_void`)/수량 → 제품 UoM 단가 → 회사 통화(반올림 없음).
- 가격 자동 계산 (POL:558-613): 거래처 가격 → 없으면 `standard_price`. 사용자가 고친 단가이거나 이미 청구된 라인이면 건너뜀.

---

## 7. 청구서

생성 (PO:826-899): PO마다 라인 수량 = `qty_to_invoice`(0인 라인도 포함), (company, partner, currency)로 묶어 한 장. 총액이 음수면 환불로 전환. 입고 수량 없이 만들면 0 수량 라인이 생긴다.

연결 (`account.move.line.purchase_line_id`)
- 자동 매칭 순서 (purchase/models/account_invoice.py:476-575): PO 번호 또는 거래처 참조 + 총액 일치 → (OCR) 라인 부분집합 합 일치 → (전자문서) 단가 같고 수량이 남은 라인, 이름 유사도로 선택 → 거래처와 총액이 같은 PO가 정확히 하나. 총액 허용오차는 0.02 (account_invoice.py:14).
- 수동 매칭: 같은 제품 라인 중 남은 수량 차이가 가장 작은 것, 같으면 단가 차이가 작은 것 (account_invoice.py:289-323).
- 경고 (account_invoice.py:707-734): 할인 단가가 다르거나 청구 합계가 기준 수량(주문 또는 입고)과 다르면 라인에 표시. **막지는 않는다.** 3-way match 차단은 없다.

---

## 8. 평가 (상위 수준)

설정: `cost_method` standard(기본)/average/fifo, `inventory_valuation` periodic(기본)/real_time. 카테고리에서 재정의, 없으면 회사 값 (account/models/company.py:344-376, account/models/product.py:30-62).

평가 대상 (VM:751-808): 위치가 회사 소유이고 usage가 internal/transit이면 "평가 위치". 비평가→평가 라인이 있으면 `is_in`, 반대면 `is_out`. 다른 소유자 재고(위탁)는 제외. 내부 이동은 value 0.

입고 이동 value (VM:570-661)의 우선순위: 수동 조정(`product.value`) → **전기된 청구서** → 생산 → **PO 단가** → 반품 원본 → 다른 회사 이동 → `standard_price`. 앞 단계가 채운 수량을 뺀 나머지에 다음 단계를 적용한다.
청구서 몫 (PSM:187-239): PO 라인의 전기 청구 총액을 청구 총수량으로 나눈 평균을, 입고 날짜 순으로 배분한다. 즉 같은 PO 라인 안에서는 FIFO가 아니라 평균이다.
- 관찰: 이전 이동 수량을 셀 때 반품(out) 이동도 **빼지 않고 더한다**(PSM:217-220, 이중 부호). 의도인지 버그인지 [미검증]. 그대로 따라 하지 말 것.

출고 value (VM:507-557): 음수로 저장.
- standard: `standard_price × qty`. average: 현재 평균 × qty. fifo: 남은 입고 이동을 오래된 순으로 소비(VP:632-669). 재고보다 많이 나가면 마지막 단가로 채운다.
- average 재계산 (VP:378-514): 기존 수량 > 0이면 `(기존 가치 + 입고 가치) / 총수량`, 기존 수량 ≤ 0이면 입고 단가로 초기화.
- 과거 날짜·수량·청구가 바뀌면 그 시점부터 출고 가치를 재생하고, 이미 전기된 분개는 잠금 기간이면 정정 분개로 처리한다 (VM:429-565, 343-394).

분개
- real_time: 청구서 전기 시 상품 라인이 재고평가 계정으로 간다(account/models/account_move_line.py:790). standard 원가는 청구가와의 차이를 가격차이 계정으로 보낸다(AM:6174). 고객 청구 시 COGS(차 비용, 대 재고평가)를 만든다(AM:6110-6171). **입고만으로는 분개가 없다.** 상대 위치에 `valuation_account_id`가 있을 때만 이동 분개를 만든다 (VM:884-892).
- periodic: 마감 버튼 또는 일/월 배치가 `재고 실제가치 − 재고평가 계정 잔액`을 재고변동 계정과의 분개로 맞춘다 (AC:1293-1335, 1520-1560). 같은 날짜 이후 마감이 있으면 과거 마감 불가.

### [제안] 새 시스템의 최소 평가
이동 평균(average)과 standard만, 입고 value = PO 순단가 × 수량, 출고 value = 평균 × 수량(수량이 0이 되면 남은 가치 전부를 내보내 잔돈을 없앤다). 입고 완료 시 `차) 재고 / 대) 미청구입고(GRNI)`, 청구 전기 시 `차) GRNI, 차이 / 대) 매입채무`. Odoo와 다르지만 흐름이 단순하고 시산표로 검증하기 쉽다.

---

## 9. 수치 규칙과 예시

| 규칙 | 근거 | 예시 |
|---|---|---|
| 수량 자릿수는 전역 "Product Unit" 정밀도 하나, 기본 2자리. UoM별 반올림 없음 | uom/data/uom_data.xml:5-8, UOM:114-132 | 비교·0 판정도 이 자릿수 |
| 변환 = qty × from.factor ÷ to.factor. **기본 반올림은 UP**, 재고 코드는 대개 HALF-UP을 명시 | UOM:142-172 | 10 Units → Dozen: HALF-UP 0.83, UP 0.84 |
| 호환 안 되는 UoM 변환을 막지 않음(`raise_if_failure` 미사용) | UOM:142-172 | 새 시스템은 거부해야 함 [제안] |
| 예약은 이동 UoM으로 DOWN 후 제품 UoM으로 되돌림 | SQ:905-907 | 1 Dozen 필요, 7 Units 가용 → 0.58 Dozen → 6.96 Units 예약 |
| 백오더: 제품 UoM 잔량 → 이동 UoM 왕복이 안 맞으면 제품 UoM 이동으로 | SM:2504-2530 | 수요 1 Dozen, 완료 7 Units → 잔량 5.00 Units → 0.42 Dozen(=5.04) 불일치 → 백오더는 5 Units, 원 수요 0.58 Dozen |
| PO `product_uom_qty` 변환은 기본값(UP) | POL:663 | 위와 같은 차이 주의 |
| 재주문 배수 UP | OP:828-836 | min 5, max 20, forecast 3 → 17, 6개입이면 18 |
| PO 단가 → 재고 단가 | PSL:265-288 | 100/Dozen, 할인 10%, 환율 1 → 7.5/Unit |
| 청구가 배분 | purchase_stock/tests/test_stock_valuation.py:11-36 | PO 5@12. 2개 입고(24.00). 청구 2@12 + 1@8 = 32/3개 → 입고1 = 21.33. 다음 2개 입고 = 32/3 + 12 = 22.67 |
| AVCO | stock_account/tests/test_stockvaluation.py:988-1113 | 60@15 + 140@15.5 → 평균 15.35. 190 출고 = −2916.50. +70@16 → 평균 15.91875. 30 출고 = −477.56, 50 출고 = −795.94 → 재고 0, 가치 0.00 |
| FIFO | 같은 파일:143-187 | 10@10, 10@8 입고, 3 출고 = −30. 첫 입고를 12로 수정, 9 출고 = −90. 20 출고 = 10@8 + 부족 10@8 = −160 |
| FIFO 음수 후 입고 | 같은 파일:419-509 | 재고 0에서 50 출고(원가 8) = −400. 40@15 입고 → 40개를 15로 재평가, 재고가치 −150. 20@25 입고 → 재고 10, 가치 250 |
| 평가액은 통화 반올림(Monetary), 평균단가는 반올림하지 않은 float | VM:32, VP:483-488 | 위 AVCO 15.91875 |
| 마감 차액 = 실제가치 − 계정잔액 | AC:1520-1560 | 실제 −80, 잔액 0 → 재고평가 대변 80 |

---

## 10. 권한 (요약)

- `group_stock_user`: picking crud, move cru(삭제 불가), quant cru, orderpoint **읽기만**. `group_stock_manager`: 창고·위치·picking type·규칙·orderpoint crud, move 삭제 (stock/security/ir.access.csv:2-33).
- move line은 `base.group_user` 전체가 crud (같은 파일:43). 새 시스템은 stock user로 좁히는 편이 안전하다 [제안].
- `group_purchase_user`: PO·라인 crud, 매입 분개 crud. 승인은 `group_purchase_manager`. 청구 담당은 PO 읽기·쓰기만 (purchase/security/ir.access.csv:2-27).
- 거의 모든 모델에 회사 단위 규칙이 있다.

---

## 11. 화면이 필요로 하는 동작 [제안: A2UI 화면용]

| 대상 | 버튼 | 활성 조건 |
|---|---|---|
| PO | 발송 / 확정 | draft·sent (확정은 라인에 제품 필요) |
| PO | 승인 | to approve이고 관리자 |
| PO | 입고 보기 / 청구서 생성 | purchase이고 각각 입고 있음 / `qty_to_invoice ≠ 0` |
| PO | 취소 | locked 아님, 전기 청구서 없음 |
| Picking | 확인 | draft |
| Picking | 가용 확인 / 예약 해제 | 미완료 이동이 있음 / 미집기 예약이 있음 |
| Picking | 검증 → 백오더 대화상자 | 미완료, 수량 > 0. 부족하면 ask일 때 "백오더 생성 / 잔량 취소" |
| Picking | 반품 | done |
| 재고 | 실사 적용 | `inventory_quantity_set`. `is_outdated`면 다시 확인 |

목록 화면: 입고 대기, 출고 대기(준비/대기), 재고 현황(제품×위치, 보유/예약/가용), 재주문 제안, RFQ·PO, 이동 이력.

---

## 12. 권장 범위와 제외

포함: 위치 트리, 창고 1단계(선택: 2·3단계 push), 입고/출고/내부 picking type, picking·move·move line, quant + FIFO 예약, lot/serial, 백오더 ask/always/never, 반품, 실사, 스크랩, 재주문 규칙, pull/push/buy 규칙과 MTS/MTO, PO 전 주기(승인 한도·잠금), 입고 수량·청구 수량 계산, 청구서 생성, standard·average 평가.
제외: package·putaway 용량, batch/wave, least_packages/closest/lifo, 소유자·위탁, dropship, 다회사 이동, 창고 간 보충, 바코드·라벨, 분석 분배, 발생주의 마법사, 포털·메일, OCR/EDI 매칭, 제품 카탈로그·수요 제안, 생산(MRP), lot별 평가, FIFO 평가와 과거 재생(2차).

---

## 13. 미검증

- 테스트를 실행하지 않았다. 예시 수치는 테스트 기대값 또는 손 계산(재계산 스크립트로 산술만 확인).
- `RU:664-668` push_domain 제외 목록은 조건을 만든 뒤에 채워지는 가변 리스트다. `DomainCondition`이 값을 참조로 보관하므로(odoo/orm/domains.py:844-857) 제외가 반영되는 것으로 보이지만 실행해 확인하지는 않았다.
- PSM:217-220의 반품 부호 처리 의도.
- 매입 청구 전기의 세금·미지급 라인 세부(회계 분석 문서 소관).
- batch/wave, package 이력, storage category, mrp·dropship·sale_stock 확장, lot 평가의 다회사 동작은 훑어보기만 했거나 읽지 않음.
- LOT 이름 자동 증가, LOC putaway, WH 생성 시 위치 만들기는 읽었지만 세부 줄 번호를 붙이지 않았다.

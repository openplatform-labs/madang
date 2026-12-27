# app_stock API

창고, 위치, 재고, 입출고, 로트와 일련번호, 실사, 보충 규칙, 재고 금액이다. 판매와 구매는 여기에 입출고를 계획하고, 회계는 재고
금액 내역을 받아 분개한다.

```rust
use app_stock::{MODULE, USER, MANAGER, demo};
use app_stock::{complete, count, levels, location, lot, moves, plan, quant, reorder, returns, shift, steps, transfer, value, warehouse};
```

`MODULE`은 `app_base::MODULE` 뒤에 둔다. 아래 함수는 모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해 적음). 다른 모듈의 문서를
확정하는 사람은 창고 권한이 없을 수 있으므로, **함수는 모두 안에서 `sudo`로 일한다. 부르기 전에 자기 문서의 권한을 확인한다.**

함수 하나는 `tx.together`로 묶은 한 가지 일이다. 그래서 `stock.move`나 `stock.value`에 건 `on_create`, `on_change`는 함수가 끝난 뒤의
모습을 본다. 행동 안에서 부르면 행동이 끝날 때 한꺼번에 돈다.

## 권한

| 그룹 | 하는 일 |
|---|---|
| `USER` `stock.user` | 입출고를 만들고 확정하고 완료한다. 옮기기, 폐기, 반품, 실사 입력, 재고와 내역 보기 |
| `MANAGER` `stock.manager` | `USER`와 `PRODUCT_MANAGER`를 포함한다. 창고, 위치, 보충 규칙, 실사 확정, 원가 조정, 재고 금액 |

- 창고 그룹이 아니면 입출고를 볼 수 없다. 자기 문서의 입출고를 보여야 하면 자기 그룹에 허용을 더한다. 줄도 같이 더한다.

```rust
b.extend(transfer::MODEL).permit("sale.user", "r", field("sale_id").is_set()).done()?;
b.extend(moves::MODEL).permit("sale.user", "r", field("transfer_id").allows(Access::Read)).done()?;
```

- 단가 `stock.move.unit_cost`는 `MANAGER`만 본다. 구매가 보게 하려면 `.change("unit_cost", |f| f.groups(&[MANAGER, "purchase.user"]))`.

## 늘 지키는 것

`check::invariants(tx) -> Res<()>`가 데이터베이스 전체에서 확인한다. 입출고를 건드리는 모듈은 시험의 걸음마다 부른다.

1. 있는 수량은 완료한 내역의 들어온 것에서 나간 것을 뺀 것이다.
2. `0 ≤ 예약 ≤ max(보유, 0)`. 예약은 끝나지 않은 줄의 예약을 더한 것이다.
3. 가용 재고가 있는데 기다리는 줄은 없다. 재고가 생기거나 예약이 풀리면 예정일, id 순서로 저절로 배정한다.
4. 마이너스 재고는 회사가 허용했을 때만 있다(`res.company.allows_negative`, 기본은 금지).
5. 우리 재고와 바깥 사이의 줄마다 재고 금액 내역이 하나 있고, 그 합이 남은 재고의 금액이다. 수량이 0이면 금액도 0이다.
6. 일련번호 하나는 한 곳에 하나뿐이다.

품목의 수량(재고 단위로), 원가, 실사의 `counted`, 보충의 `min`, `max`, `multiple`, 재고 금액 내역 한 줄의 금액은 1조보다 작다
(`app_base::limit`). 넘으면 저장이나 완료가 거절된다. 반품(`return_of_id`)은 보지 않는다. 이미 오간 물건은 언제나 되돌릴 수 있어야 한다.

## 모델

수량은 모두 상품의 단위(`product_id.unit_id`)로 센다. `stock.move`의 `quantity`와 `unit_id`만 적은 그대로이고, 상품 단위로 바꾼
것이 `needed`다.

### 창고 `warehouse::MODEL` = `stock.warehouse`

`name`, `code`, `company_id`, `partner_id`(주소), `view_id`(전체 위치), `stock_id`(보관 위치), `active`. 회사마다 하나씩 저절로 생긴다.

- `of_company(company) -> Res<i64>`: 따로 정하지 않았을 때 쓸 창고.
- `default_warehouse`: 창고 필드의 기본값. `.default_with(warehouse::default_warehouse)`
- `stock(warehouse) -> Res<i64>`: 보관 위치.

### 위치 `location::MODEL` = `stock.location`

`name`, `full_name`, `kind`, `parent_id`, `company_id`, `warehouse_id`(계산), `is_counted`(우리 재고로 셈), `active`.
`kind`는 `internal` 보관, `view` 묶음, `supplier` 공급처, `customer` 고객, `loss` 재고 차이, `transit` 운송 중이다. 바깥 위치는 모든
회사가 함께 쓴다: `supplier()`, `customer()`, `loss()`(실사 차이), `scrap()`(폐기). 모두 `Res<i64>`이고 `&Tx`를 받는다.

### 재고 `quant::MODEL` = `stock.quant`

`product_id`, `location_id`, `lot_id`, `quantity`, `reserved`, `free`, `since`(들어온 날. 먼저 온 것부터 나간다), `warehouse_id`,
`company_id`. **이 크레이트만 쓴다.** 우리 위치에만 있고, 바깥 위치에는 줄이 없다.

### 입출고 `transfer::MODEL` = `stock.transfer`

| 필드 | 뜻 |
|---|---|
| `name` | `IN2612-00001` 입고, `OUT…` 출고, `MV…` 이동, `SC…` 폐기 |
| `kind` | `in`, `out`, `internal`, `scrap`. 코드에서는 `transfer::Kind::{In, Out, Internal, Scrap}` |
| `state` | `draft` → `waiting` 재고 대기, `partial` 일부 준비, `ready` 준비됨 → `done`. 또는 `cancelled` |
| `partner_id`, `warehouse_id`, `company_id` | |
| `source_id`, `target_id` | 출발, 도착 위치. 종류와 창고에서 정해지고 고칠 수 있다 |
| `date`, `done_date` | 예정일, 완료일 |
| `origin` | 근거 문서의 번호(글). 문서와의 연결은 자기 필드로 한다 |
| `move_ids`, `line_ids` | 품목, 위치와 로트 |
| `is_converted` | 상품의 단위가 아닌 단위로 적은 품목이 있다. 그때만 품목 표에 "재고 단위" 열이 나온다. 저장되지 않는다 |
| `summary`, `brief` | "A4 용지 외 2건", "달팽이언덕 카페 · A4 용지 외 2건" |
| `backorder_of_id`, `backorder_ids` | 일부만 처리하고 나머지로 남긴 것 |
| `return_of_id`, `return_ids` | 반품 |

행동: `confirm`, `complete`, `enter`, `claim`(다른 입출고의 예약을 가져온다), `cancel`, `return`. 모두 준비되었고 적을 번호가 없으면
`complete`가 바로 끝낸다. 아니면 대화상자를 연다. 수량만 물으면 `stock.complete`, 있는 로트에서 꺼내면 `stock.complete_lots`(그 위치에
있는 로트마다 한 줄), 새 번호를 받으면 `stock.receive_lots`(일련번호는 하나마다 한 줄, 로트는 사용자가 줄을 나눈다). 어느 줄이든 상품
코드, 바코드, 로트를 찍으면 커서가 그 줄로 간다. 완료에 끼어들려면 `before("complete", f)`가
아니라 `stock.move`의 `state`나 재고 금액 내역의 `on_create`를 쓴다. 프로그램이 완료할 때는 행동을 거치지 않는다.

### 품목 `moves::MODEL` = `stock.move`

`transfer_id`(실사 조정에는 없다), `product_id`, `quantity`, `unit_id`, `needed`, `reserved`, `done`, `state`, `source_id`,
`target_id`, `unit_cost`, `return_of_id`, `return_ids`, `line_ids`, `date`, `done_date`, `kind`, `partner_id`, `company_id`.

- **모듈의 연결은 여기에 필드로 더한다.** 나머지와 반품으로 나뉠 때 필드가 그대로 따라간다. `.no_copy()`를 붙이면 끊긴다.
  문서와의 연결에는 `.carried()`를 붙인다. 그래야 사람이 복사한 입출고가 그 문서의 것으로 세어지지 않는다.

```rust
b.extend(moves::MODEL)
    .field("sale_line_id", many2one("판매 품목", "sale.order.line").on_delete_restrict().carried())
    .done()?;
```

- `unit_cost`는 상품 단위 하나의 값, 회사 통화다. 비워 두면 그때의 원가다. 공급처에서 온 것만 이 값으로 셈한다.
- `is_amount_given`, `given_amount`는 들어온 물건 모두의 값이다. 직접 쓰지 말고 `value::give`를 쓴다(아래).
- `product_unit_id`는 상품의 단위다. `needed`, `reserved`, `done`이 이 단위다.

### 내역 `stock.move.line`

`move_id`, `product_id`, `lot_id`, `source_id`, `target_id`, `reserved`, `done`, `date`, `transfer_id`, `partner_id`. 끝나기 전에는
예약이고, 끝나면 실제로 움직인 것이다. `place`는 화면에 보일 위치다. 공급처나 고객 쪽은 빼고 우리 위치만, 안에서 옮긴 것은 둘 다 적는다.

### 로트 `lot::MODEL` = `stock.lot`

`name`, `product_id`, `company_id`, `quantity`(남은 수량), `quant_ids`, `line_ids`. 상품 공통 정보의 `tracking`이 `none`, `lot`,
`serial` 가운데 하나다. `lot::tracking(product) -> Res<Tracking>`, `lot::find(product, company, name)`,
`lot::find_or_create(product, company, name)`.

## 계획하기 `plan`

```rust
let mut set = vals! { "sale_line_id" => line };
let want = Want { product, quantity, unit, set };
let plan = Plan { kind: Kind::Out, warehouse, partner: Some(partner), date, origin: name, set: vals! { "sale_id" => order }, wants };
plan::cover(tx, &plan, "sale_line_id")?;
```

| 함수 | 뜻 |
|---|---|
| `create(&Plan) -> Res<Option<i64>>` | 새 입출고를 만들고 확정한다. 서비스는 뺀다. 물품이 없으면 `None` |
| `cover(&Plan, by) -> Res<Option<i64>>` | 문서의 줄마다 **모두 합해** 원하는 만큼 되게 한다. 몇 번을 불러도 같다. 더 부르면 열린 입출고에 더하고, 줄면 열린 것에서 뺀다. 이미 나간 것(반품을 뺀)보다 적으면 거절한다. 새 줄이 들어간 입출고를 준다 |
| `cancel_open(by, &[줄])` | 그 줄들의 끝나지 않은 품목을 취소한다. 빈 입출고도 취소된다. 끝난 것은 남는다 |
| `done_for(by, 줄) -> Res<Dec>` | 처리한 수량에서 돌아온 것을 뺀 것. 상품 단위 |
| `Trips::of(&[move]) -> Res<Trips>` | 한 줄의 이동을 모두 센 것: `sent` 처음 나간 것, `back` 그 가운데 돌아와 남은 것, `planned` 처음 나갈 것, `again` 돌아왔다가 다시 나갈 것. 반품의 반품은 `back`에서 빼므로 직접 세지 말고 이것을 쓴다 |

- `Want::set`은 `stock.move`의, `Plan::set`은 `stock.transfer`의 필드다. `cover`의 `by`는 `Want::set`에 있어야 한다.
- 문서에서 사라진 줄은 `cover`에 나오지 않으므로 `cancel_open`으로 취소한다. 문서를 취소할 때도 이것을 부른다.
- 줄의 상품을 바꾸려면 먼저 `cancel_open`을 부른다.
- 처리한 수량을 자기 줄에 저장된 계산으로 두려면 `Trips::of`를 쓰고 `move_ids.done`, `move_ids.needed`, `move_ids.state`,
  `move_ids.return_of_id`에 의존한다.

## 완료, 반품, 취소

| 함수 | 뜻 |
|---|---|
| `steps::confirm(transfer)`, `steps::cancel(transfer)` | |
| `complete::complete(transfer, date)` | 계획한 대로 모두. 모자라면 무엇이 얼마나 모자란지 알리고 거절한다 |
| `complete::complete_with(transfer, &[Entry], Rest, date) -> Res<Option<i64>>` | 실제로 처리한 것. 나머지 입출고를 준다. `Rest::Later`는 남기고 `Rest::Drop`은 버린다 |
| `complete::planned(transfer) -> Res<Vec<Entry>>` | 계획한 대로 채운 `Entry` |
| `returns::create(transfer, &[(move, quantity)]) -> Res<i64>` | 확정된 반품 입출고. 물건이 오면 완료한다 |
| `returns::create_for(transfer, &[(move, quantity)], date)` | 예정일이 오늘이 아닌 반품 |
| `returns::returnable(move) -> Res<Dec>` | 아직 돌려보낼 수 있는 수량. 여러 번에 나누어도, 로트마다도 나간 것보다 많이 돌아올 수 없다 |
| `shift::shift(quant, target, quantity, date, note) -> Res<i64>` | 재고 한 줄을 그 자리에서 바로 옮기거나 폐기한다. 그 줄에 있는 것보다 많으면 거절한다. 폐기는 `target`이 `location::scrap`인 것이다 |
| `count::plan(location)`, `count::enter(count, counted)`, `count::post(count, date)` | 실사 |

`Entry { move_id, quantity, lots: Vec<(String, Dec)> }`. 나가는 것은 `lots`를 비우면 예약한 것이 먼저 온 순서로 나간다. 손에 있는
물건은 남이 예약했어도 보낼 수 있다. 그 예약은 풀리고 다시 배정된다. 날짜는 오늘까지다.

**로트나 일련번호로 추적하는 상품을 공급처에서 받을 때는 `lots`를 채워야 한다.** `complete::complete`는 번호를 모르므로 거절한다. 같은
번호가 이미 있으면 로트는 더해지고 일련번호는 거절된다.

## 수량 `levels`

`of(product, Option<warehouse>) -> Res<Levels>`, `of_all(&[product], Option<warehouse>) -> Res<BTreeMap<i64, Levels>>`. 창고를 비우면
지금 회사의 모든 창고다.

`Levels { on_hand, reserved, free, coming, going }`, `Levels::forecast() -> Res<Dec>`는 보유 + 입고 예정 − 출고 예정이다. 예정은 확정한 입출고만
센다. 상품 모델에도 같은 이름의 계산 필드가 있다: `on_hand`, `free`, `coming`, `going`, `forecast`, `stock_value`(`MANAGER`만).
저장하지 않으므로 정렬할 수 없다.

## 보충 `reorder::MODEL` = `stock.reorder`

`product_id`, `warehouse_id`, `min`, `max`, `multiple`, `forecast`, `planned`, `suggested`(주문할 수량. 저장된다). 예상 재고와 `planned`의
합이 `min`보다 적으면 `max`까지 `multiple`의 배수로 채운다.

- `reorder::needs(Option<warehouse>) -> Res<Vec<Need>>`, `Need { rule, product, warehouse, quantity }`.
- **구매는 아직 확정하지 않은 요청의 수량을 `planned`에 채운다.** 그래야 같은 것을 두 번 권하지 않는다.

```rust
b.extend(reorder::MODEL)
    .change("planned", |f| f.compute(planned, &["product_id.purchase_line_ids.quantity", ..]).stored())
    .action(Action::new("order", "주문", order).visible_when(field("suggested").gt(0)))
```

## 재고 금액 `value::MODEL` = `stock.value`

이동평균이다(`mcalc::cost`). 상품과 회사마다 id 순서로 이어진다. 위치만 옮긴 것은 내역이 없다.

| 필드 | 뜻 |
|---|---|
| `kind` | 바깥이 어디인가: `supplier` 매입, `customer` 매출, `loss` 실사와 폐기, `revalue` 원가 조정 |
| `quantity`, `amount` | 들어오면 양수, 나가면 음수 |
| `correction` | 재고에 넣지 않고 바로 비용이 되는 금액. 음수면 이익이다 |
| `total` | `amount − correction`. 재고 금액이 이만큼 바뀌었다 |
| `quantity_after`, `value_after`, `cost` | 이 내역 뒤에 남은 수량, 금액, 평균 원가 |
| `move_id`, `transfer_id`, `partner_id`, `product_id`, `category_id`, `date`, `company_id`, `currency_id`, `note` | 원가 조정에는 `move_id`가 없다 |

- **회계는 `b.extend(value::MODEL).on_create(f)`로 같은 거래 안에서 전표를 만든다.** 매입은 재고/미착대금, 매출은 매출원가/재고, `loss`는
  재고 차이다. 음수면 반대다(반품). `correction`은 매출원가/재고다.
- 고객 반품은 나갔을 때의 원가로, 공급처 반품은 샀을 때의 값으로 셈한다. 평균과의 차이는 `correction`이다. 모두 돌려보내면 0이 된다.
- 마이너스 재고를 허용하면 나갈 때 추정한 원가와 실제 매입가의 차이가 다음 입고의 `correction`이 된다.
- `value::stock_of(product, company) -> Res<cost::Stock>`, `value::value_at(date) -> Res<Dec>`(지금 회사),
  `value::revalue(product, cost, date, note)`.
- `product.cost`는 마지막 평균 원가다. 재고가 있으면 손으로 바꿀 수 없다. 회사가 여럿이면 마지막에 움직인 회사의 값이다. 회사별 원가는
  `stock_of`로 읽는다.

### 물건을 쓰고 만드는 업무를 더하기

매입, 매출, 재고 차이가 아닌 흐름은 **바깥 위치의 종류를 하나 더해** 만든다. 이 크레이트는 그 업무를 모른다.

```rust
for model in [location::MODEL, value::MODEL] {
    b.extend(model).change("kind", |kind| kind.add_options(&[("workshop", "작업장")])).done()?;
}
// seed에서. 바깥 위치라서 회사가 없다.
tx.seed("내모듈.workshop", location::MODEL, vals! { "name" => "작업장", "kind" => "workshop", "company_id" => Value::Null })?;
```

- 종류는 위치와 재고 금액 두 모델에 **같이** 더한다. 금액 내역의 `kind`는 바깥 위치의 종류다.
- 쓰기: `Plan { kind: Kind::Out, set: vals! { "target_id" => 작업장 }, .. }`를 `plan::create`하고 `complete::complete`한다. 평균 원가로 나간다.
  나간 금액은 완료하면 곧바로 그 품목의 `value_ids.amount`에 음수로 있다.
- 만들기: `Kind::In`에 `"source_id" => 작업장`. 값은 `Want::set`에 `value::give(&mut set, 금액)`으로 정한다. 회사 통화의 **모두 합한 금액**이고,
  단가로 바꾸지 않으므로 1원도 달라지지 않는다. 정하지 않으면 그때의 평균 원가다. 0도 정한 것이다.
- 정한 금액은 그 품목을 계획한 수량 그대로 완료할 때만 쓴다. 나누어 완료하거나, 나가는 품목이거나, 재고로 세지 않는 상품이면 거절된다.
- 반품은 정한 금액에서 자기 몫만큼이다. 업무에서 반품을 받지 않으려면 `stock.move`의 `on_create`에서 `return_of_id`를 보고 막는다.
- 장부를 쓰면 상대 계정도 정해야 한다: [app_valuation](../app_valuation/API.md)의 `COUNTER`.
- 쓰기와 만들기를 한 행동이나 한 `tx.together` 안에서 한다. 하나가 거절되면 모두 없던 일이 된다.

## 상품

공통 정보에 `tracking`을 더한다. 입출고가 있는 상품의 `unit_id`, `type`, `is_stocked`는 바꿀 수 없고, 재고나 끝나지 않은 입출고가 있으면
`tracking`도 바꿀 수 없다. `is_stocked`가 꺼진 물품은 입출고는 하지만 재고와 금액이 없고, 언제나 준비된 것으로 본다.

## 화면

| 폼 | 이름 |
|---|---|
| `transfer::MODEL` | `main`, `move_ids`, `line_ids`, `places`, `more` |
| `product::MODEL`에 더한 것 | `stock` |
| `reorder::MODEL` | `main`, `now` |
| `count::MODEL`, `quant::MODEL`, `lot::MODEL`, `warehouse::MODEL`, `location::MODEL` | `main` |

목록: `stock.out` 출고, `stock.in` 입고, `stock.transfer` 모든 입출고, `stock.quant` 재고 현황, `stock.reorder` 보충, `stock.count` 실사,
`stock.lot`, `stock.move.line` 입출고 내역, `stock.value` 재고 금액 내역, `stock.warehouse`, `stock.location`. 보고서: `stock.ledger`
재고수불부, `stock.forecast` 예상 재고. 입출고의 흐름에 자기 문서를 보이려면 `s.change_form(transfer::MODEL, |form| form.flow_of("sale_id"))`.

첫 화면의 칸: `stock.out` 오늘 보낼 것, `stock.in` 오늘 받을 것, `stock.short` 모자란 상품(셋 다 `USER`). 숫자: `stock.tally` 셀 것(`USER`),
`stock.count` 확정할 실사, `stock.value` 재고 금액(둘 다 `MANAGER`).

출고의 종이에는 우리 위치가 나오지 않고 로트와 일련번호만 나온다. 로트가 없으면 "위치와 로트" 표도 빠진다. 입고와 이동의 종이에는 위치가 있다.

목록은 매일 볼 것만 켜진 채로 열린다: 입출고는 끝나지 않은 것, 보충은 모자란 것, 실사는 끝나지 않은 것, 로트는 재고가 있는 것.

## 써 보기용 자료 `demo`

`demo::load(tx)`는 `app_base::demo::load`를 먼저 부르고, 지난 여덟 주의 입출고와 앞으로 할 일을 넣는다. 여러 번 불러도 한 번만 들어간다.

- 거래처는 `DC01`~`DC10`, `DV01`~`DV06`, 상품은 `app_base`의 것이다. `DEV-LM`은 일련번호, `PCK-LBL`은 로트로 추적한다. 이 둘을 받는
  시험이나 자료는 `Entry::lots`가 있어야 한다.
- 근거(`origin`)는 "전화 주문" 같은 글이다. 판매와 구매의 써 보기용 자료는 자기 문서로 입출고를 새로 만든다.
- 보충 규칙 열둘 가운데 다섯이 모자란 상태다.

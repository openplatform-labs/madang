# app_purchase API

견적 요청, 승인, 발주, 받을 물건, 공급처 청구서, 매입 가격 차이다. `app_stock`에 입고를 계획하고 `app_account`에 청구서 초안을 만든다.

```rust
use app_purchase::{MODULE, USER, MANAGER, demo};
use app_purchase::{bill, company, gap, line, order, receipt, reorder};
use app_purchase::order::steps;
```

`MODULE`은 `app_base`, `app_stock`, `app_account` 뒤에 둔다. `app_valuation`은 몰라도 되고, 함께 쓸 때의 앞뒤도 상관없다. 아래 함수는
모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해 적음). **안에서 `sudo`로 일하므로 부르기 전에 사용자의 권한을 확인한다.** 함수 하나는
`tx.together`로 묶은 한 가지 일이다.

## 권한

| 그룹 | 하는 일 |
|---|---|
| `USER` `purchase.user` 구매 | 거래처 관리를 포함한다. 요청과 발주, 청구서 초안, 보충 제안을 발주로 바꾸기. 자기 회사의 발주는 모두 본다. 발주에서 나온 입고와 청구서, 보충 규칙, 창고를 읽는다 |
| `MANAGER` `purchase.manager` 구매 관리 | `USER`와 상품 관리를 포함한다. 한도를 넘는 발주의 승인과 반려 |

- 장부를 읽는 사람(`account.reader`)은 발주를 읽는다. 청구서와 견주어야 하기 때문이다. 창고 사람은 발주와 단가를 보지 못한다.
- 발주에서 나온 입고의 단가 `stock.move.unit_cost`를 구매도 본다.

## 모델

### 발주 `order::MODEL` = `purchase.order`

| 필드 | 뜻 |
|---|---|
| `name` | `PO2612-00001` |
| `state` | `draft` 작성 중 → `sent` 견적 요청함 → (`to_approve` 승인 대기) → `confirmed` 발주함, 또는 `cancelled` 취소 |
| `partner_id`, `vendor_ref`, `term_id`, `user_id` | 공급처, 그쪽 문서 번호, 지급 조건, 담당자 |
| `date`, `ordered_date` | 요청일(가격의 날), 발주일(확정한 날) |
| `due`, `expected` | 납기(적은 것), 입고 예정일(납기. 비었으면 공급처 가격의 납기 가운데 가장 늦은 것) |
| `awaited` | 아직 받을 것이 있을 때의 입고 예정일. 다 받았거나 취소했으면 비어 있다. 늦었는지는 이것으로 본다 |
| `warehouse_id`, `company_id` | 받을 창고, 회사 |
| `currency_id`, `rate` | 통화, 외화 하나가 회사 통화로 얼마인지. 발주하는 날에 정해지고 그 뒤에는 바뀌지 않는다 |
| `untaxed`, `tax`, `total` | 발주 통화 |
| `book_untaxed`, `book_total`, `approved_total` | 회사 통화. 승인 한도는 `book_total`로 본다 |
| `receipt_state` | 비어 있음(받을 물건 없음), `pending`, `partial`, `full`. 남은 입고를 취소했어도 온 것이 있으면 `full` |
| `invoice_state` | 비어 있음(청구할 것 없음), `to_bill` 청구서 대기, `refund` 환불 대기(돌려받을 것이 더 많음), `billed` 청구 완료 |
| `to_bill` | 청구받을 금액. 세금을 포함하므로 지금 적을 청구서의 합계와 같다. 더 청구받았으면 음수다 |
| `line_ids`, `transfer_ids` | 품목, 입고와 반품 |
| `origin`, `note`, `summary`, `brief` | 근거, 전달 사항, "도화지 외 2건", "가온지업 · 도화지 외 2건" |

행동: `send`, `confirm`, `approve`, `reject`, `receive`(입고 열기), `bill`(돌려받을 때는 버튼이 "환불 적기"), `stop`(남은 입고 취소),
`cancel`, `reopen`.

- 확정한 뒤에도 수량, 단가, 할인, 납기를 고치고 줄을 더할 수 있다. 열린 입고가 따라간다. 받은 것보다 적게는 못 하고, 공급처, 창고, 통화, 줄의
  상품과 단위는 못 바꾼다. 승인받은 금액보다 커지고 한도를 넘으면 관리자만 할 수 있다.
- 받은 물건이 남아 있거나 전기한 청구서가 있으면 취소할 수 없다. 반품이나 환불이 먼저다. 청구서 초안에 있던 품목은 함께 빠진다.
- 발주한 것은 지울 수 없다. 취소한 뒤에 지운다.
- 승인을 기다리거나 발주한 뒤, 취소한 뒤에는 `date`를, 발주한 뒤에는 `ordered_date`를 어떤 코드도 바꿀 수 없다. `reopen`이 `ordered_date`를 비운다.
- 공급처나 품목의 상품이 보관되어 있으면 `confirm`과 `approve`가 거절하고 그 이름을 말한다. 발주한 것은 그 뒤에 공급처나 상품을 보관해도(세금, 계정과목, 분개장은 아니다) 받고 청구받고
  지급한다.
- 발주와 품목의 금액(발주 통화와 회사 통화), 수량(재고 단위로도), 단가는 1조보다 작다(`app_base::limit`). 초안을 저장할 때 본다.

### 발주 품목 `line::MODEL` = `purchase.order.line`

- 적는 것: `order_id`, `sequence`, `kind`(`item`, `section`, `note`), `product_id`, `name`, `quantity`, `unit_id`, `unit_price`, `discount`, `tax_ids`
- 계산: `untaxed`, `tax`, `total`, `book_untaxed`(회사 통화), `needed`(상품 단위 수량), `basis`(청구 기준 `received`, `ordered`, `amount`. 줄을 만들 때 상품에서 오고 고칠 수 있다),
  `list_price`, `list_discount`, `delay_days`(공급처가 말한 값)
- 진행: `received`(받은 것에서 반품을 뺀 것), `to_receive`, `billed`(취소하지 않은 청구서에서 환불을 뺀 것, 초안도 센다. 0보다 작아질 수 없다), `to_bill`. 모두 줄의
  단위다. 발주의 `to_bill`은 금액이고 품목의 `to_bill`은 수량이다. `owed`는 `to_bill`을 상품 단위로 적은 것이고 나머지가 없어서 0인지 볼 때 쓴다. `awaited`는 이 품목이 아직 덜 왔을 때의 입고 예정일이다.
- **금액으로 청구받기**(`basis`가 `amount`): 외주처럼 나누어 청구받는 서비스에 쓴다. `billed_amount`와 `open_amount`가 청구받은 금액과 남은 금액이고(단가처럼 세금을 더하기
  전, 발주 통화), 둘의 합은 언제나 줄의 금액이다. 청구서 줄의 수량은 보지 않는다. 이 줄의 `billed`, `to_bill`, `owed`는 0이고, 다른 줄에서는 금액 둘이 0이다. 물품과 개수마다 붙는
  세금에는 쓰지 못하고, 청구서의 통화는 발주와 같아야 한다. 발주한 뒤나 청구서가 생긴 뒤에도 `amount`로 바꿀 수 있다. 거꾸로는 청구서가 없을 때만 된다.
  행동 `bill`의 창은 이 줄마다 이번 금액을 묻고(`parts`: 줄과 `amount`), 이런 발주를 다른 발주와 함께 적는 것은 거절한다. `bill::create`는 묻지 않고 남은 금액을 모두 적는다.
- 발주에서 저장해 둔 것: `state`, `partner_id`, `ordered_date`, `expected`, `warehouse_id`, `company_id`. 품목으로 바로 찾고 묶을 수 있다.
- 단가는 공급처 가격이 달라질 때만 다시 채운다. 사람이 고친 단가는 수량을 바꿔도 같은 가격 구간이면 남는다. 마지막으로 채운 가격은
  `taken_terms`에 적어 둔다.

### 다른 모델에 더한 것

| 모델 | 필드 |
|---|---|
| `res.company` | `purchase_limit` 발주 승인 한도. 이 금액을 넘으면 승인이 필요하고 0이면 필요 없다 |
| `product.template` | `purchase_basis` 매입 청구 기준: `received`(기본), `ordered`, `amount`(서비스만). 서비스는 `amount`가 아니면 언제나 주문한 만큼이다 |
| `product.product` | `purchase_line_ids`, 관련 문서 줄의 `purchases` |
| `res.partner` | `purchase_currency_id` 매입 통화, `purchase_ids`, `open_purchases`(진행 중인 금액), 관련 문서 줄의 `purchases`. 발주하면 `is_vendor`가 켜진다 |
| `stock.transfer`, `stock.move` | `purchase_id`, `purchase_line_id`(`receipt::LINK`) |
| `stock.reorder` | `planned`를 채운다. `vendor_id`, 행동 `order`(규칙을 읽을 수 있는 구매 담당이면 된다) |
| `account.move` | `purchase_id`(첫 발주), `purchase_gaps`(발주와 다른 점, 글), `gap_bill_id`, `gap_entry_ids`, 행동 `take_orders` |
| `account.move.line` | `purchase_line_id`(`bill::LINK`). 환불로 따라가고, 발주에서 만든 환불도 `refund_of`로 청구서의 품목을 가리킨다(금액으로 청구받는 줄은 빼고). `gap_line_id`와 `gap_cost_line_id`(가격 차이, [아래](#매입-가격-차이-gap)), `clears_receipt`(계정이 미착 정산인가. 계정과 함께 정해진다) |
| `stock.value` | `transit_id` 입고가 적힌 미착 정산 계정 |

## 함수

| 함수 | 뜻 |
|---|---|
| `steps::confirm(order, date) -> Res<bool>` | 발주한다. 사용자가 그 금액을 발주할 수 없으면 승인 대기로 두고 `false` |
| `steps::approve(order, date)` | 승인 대기를 발주한다 |
| `steps::stop(order)` | 더 받지 않는다. 물품의 수량이 받은 만큼이 된다 |
| `steps::cancel(order)`, `steps::reopen(order)` | |
| `company::may_order(company, total) -> Res<bool>` | 지금 사용자가 이만큼(회사 통화) 승인 없이 발주할 수 있는가 |
| `receipt::unit_cost(line) -> Res<Dec>` | 할인 뒤, 세금 없이, 상품 단위 하나의 값(회사 통화) |
| `line::net_price(line) -> Res<Dec>` | 같은 값을 발주 통화로 |
| `line::promised(line) -> Res<Dec>` | 아직 갚기로 한 채 남은 금액(세금 없이, 회사 통화). 재고로 두는 물품은 받지 않은 것, 나머지는 전기한 청구서가 없는 것. 초안은 세지 않는다. 사용자의 권리를 보지 않는다 |
| `line::promised_on(line, Option<Date>) -> Res<Dec>` | 그날 끝에 남아 있던 같은 금액. 그날까지의 발주, 입고, 전표만 센다. 발주의 수량과 단가는 지금 것이다 |
| `bill::create(&[order], What, Option<Date>, ref) -> Res<Vec<i64>>` | 청구서 초안. 회사, 공급처, 통화마다 한 장. 합계가 음수면 환불. `What::Owed`는 지금 청구받을 만큼, `What::Ordered`는 물건보다 먼저 온 청구서 |
| `reorder::ask(&[app_stock::reorder::Need]) -> Res<Asked>` | 부족분을 초안에 담는다. 공급처, 통화, 창고가 같은 초안이 있으면 거기에 더하고 단가를 다시 고른다. `Asked { orders, without_vendor }` |

발주를 만들 때는 `partner_id`와 `line_ids`(`product_id`, `quantity`)만 있으면 된다. 나머지는 따라온다.

```rust
let line = vals! { "product_id" => paper, "quantity" => 40 };
let order = tx.create(order::MODEL, vals! { "partner_id" => vendor, "line_ids" => vec![Cmd::Create(line)] })?;
let today = tx.today();
steps::confirm(tx, order, today)?;
```

## 매입 가격 차이 `gap`

받은 물건은 발주한 값으로 미착 정산에 서고, 청구서는 자기 값으로 그것을 지운다. 발주 품목마다 **받은 것과 청구받은 것이 겹치는 만큼**의 차이를
매입 가격 차이 계정으로 옮기는 전표를 전기한다. 청구서를 전기하거나 되돌릴 때, 물건을 받거나 돌려보낼 때마다 처음부터 다시 셈해서 모자란
만큼만 적는다. 그래서 어느 쪽이 먼저 와도 되고, 다 받고 다 청구된 품목의 미착 정산은 언제나 0이다. 외화 발주의 환율 차이도 여기에 들어간다.

- 이 전표는 손으로 되돌리거나 취소할 수 없다. 청구서를 고치면 따라서 정리된다. 미착 정산 줄의 `gap_line_id`와 비용 줄의
  `gap_cost_line_id`(`gap::COST`)가 발주 품목이다. 둘을 한 필드로 두면 정산된 금액이 두 번 세어진다. 이 필드가 생기기 전의 전표에는 비용 줄의 것이 비어 있다.
- 청구서 품목의 계정을 사람이 미착 정산이 아닌 것으로 바꾸면, 받은 금액 전부가 차이로 간다.
- 반품, 환불, 되돌린 청구서를 따라 생긴 전표는 `takes_back`이라서 그 사이에 보관한 계정에도 적는다.
- 입고 쪽 분개(재고 / 미착 정산)는 `app_valuation`이 적는다.
- 미착 정산과 차이의 줄에 공급처(`partner_id`)가 있어서 거래처별로도 0인지 볼 수 있다.

## 화면

| 종류 | 이름 |
|---|---|
| 레일 | 단계 `purchase` 구매. 건수는 늦은 입고 |
| 목록 | `purchase.order`(처음에 "진행 중"만, 보드와 차트), `purchase.order.line`(처음에 "받을 것"만) |
| 발주 폼 | 섹션 `main`, 표 `line_ids`, 합계, 섹션 `more`. 문서 흐름 `order` → `receipt` → `bill` → `payment` |
| 묻는 창 | `purchase.bill` 청구서 적기, `purchase.reject` 반려(사유가 있어야 한다), `purchase.take` 청구서로 발주 품목 가져오기(없으면 열리지 않고 알린다) |
| 보고서 | `purchase.vendors` 공급처별 구매(납기 준수), `purchase.products` 상품별 구매. 조건은 `since`, `until` |
| 홈 | 할 일 `purchase.approve`(`MANAGER`), `purchase.late`, `purchase.bill`(환불을 기다리는 발주는 빼고). 숫자 `purchase.month`, `purchase.refund` 받을 환불(없으면 안 보인다). 창고의 `stock.short`에 "발주 초안에 담기"를 더한다 |

뒤 모듈은 `s.change_form(order::MODEL, ..)`과 `s.change_list(..)`로 더한다. 이 모듈이 더한 것: 거래처의 `terms`에 매입 통화와 진행 중인 발주, 상품의
`main`에 청구 기준, 회사에 섹션 `purchase`, 입출고의 `main`에 발주와 흐름, 보충 목록에 공급처와 "발주 초안에 담기", 청구서에 섹션 `purchase`와 표
`gap_entry_ids`, 매입 청구서 목록에 조건 "발주에서"(`from_order`).

## 써 보기용 자료

`demo::load(tx)`는 `app_stock`과 `app_account`의 것을 먼저 부르고, 여덟 주 동안의 발주 열한 건을 넣는다. 다 받고 지급한 것, 외화(CNY, JPY, USD), 나누어
받고 비싸게 청구된 것, 청구된 뒤 돌려보낸 것, 늦은 것, 청구서를 기다리는 것, 승인을 기다리는 것, 견적을 요청한 것, 초안이 하나씩은 있다. 승인 한도는
200만 원이고 구매 담당은 `app_base::demo`의 `purchase`다.

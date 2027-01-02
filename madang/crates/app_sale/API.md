# app_sale API

견적, 주문, 그 출고와 청구, 선급금이다. 물건은 `app_stock`이 움직이고 장부는 `app_account`가 적는다. 여기서는 무엇을 원하는지만
말하고, 얼마나 나갔고 얼마나 청구했는지는 언제나 그쪽 문서에서 센다.

```rust
use app_sale::{MODULE, billing, check, demo, deposit, line, order};
```

`MODULE`은 `app_base`, `app_crm`, `app_stock`, `app_account` 뒤에 둔다. 아래 함수는 모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해
적음).

## 권한

그룹은 `app_crm`의 것을 쓴다. 새 그룹은 없다.

| 그룹 | 하는 일 |
|---|---|
| `app_crm::OWN` | 담당자가 자신이거나 비어 있는 견적과 주문을 만들고 고친다. 거기서 나온 출고와 송장을 본다 |
| `app_crm::ALL` | 위에 더해 모두의 견적과 주문, 상품과 거래처의 판매 숫자 |
| `app_crm::MANAGER` | 위에 더해 삭제, 잠금 풀기, 원가와 이익 |
| `app_account::READER` | 주문을 본다. 송장이 어디서 왔는지 알기 위해서다 |

- 출고와 송장을 만드는 행동은 그 안에서만 `sudo`로 일한다. 만든 문서를 볼 수 있는지는 주문을 볼 수 있는지로 정한다
  (`stock.transfer.sale_id`, `account.move.sale_order_ids`).
- 본인 영업은 남의 주문이 있다는 것도 알면 안 된다. 그런 숫자에는 `.groups(&[ALL])`을 붙인다.

## 주문 `order::MODEL` = `sale.order`

견적과 주문은 한 문서이고 번호(`S2612-00001`)도 하나다.

| 필드 | 뜻 |
|---|---|
| `state` | `draft` 견적 작성, `sent` 견적 보냄, `confirmed` 주문, `cancelled` 취소. `mcalc::ledger::Document::Sale` |
| `kind` | `quotation` 견적, `order` 주문. 확정한 적이 있으면 주문이다. 목록과 제목이 이것을 따른다. 저장되지 않는다 |
| `partner_id`, `commercial_id` | 고객, 그 대표 거래처(저장) |
| `invoice_partner_id`, `delivery_partner_id` | 청구지, 배송지. 고객의 주소에서 채운다 |
| `pricelist_id`, `currency_id` | 가격표, 그 통화. 가격표가 없으면 회사의 통화 |
| `term_id` | 결제 조건. 송장에 그대로 간다 |
| `date`, `valid_until`, `confirmed_on`, `ship_date` | 견적일, 유효 기한(회사의 `quotation_days`), 주문일, 출고 예정일 |
| `user_id`, `team_id`, `tag_ids`, `lead_id`, `company_id`, `warehouse_id`, `customer_ref`, `note` | |
| `line_ids` | 품목, 제목, 메모. `progress_ids`는 그 가운데 품목만 모은 것(계산)이고, 얼마나 나가고 청구했는지 보여 주는 표에 쓴다 |
| `untaxed`, `tax`, `total` | 주문의 통화. 세금은 `app_account`의 반올림 설정을 따른다 |
| `book_untaxed`, `book_margin` | 회사 통화, 견적일의 환율. 통계에 쓴다 |
| `margin`, `margin_percent` | 이익. `MANAGER`만 본다 |
| `transfer_ids`, `delivery_state`, `has_missing` | 출고. `none` 보낼 것 없음, `waiting` 출고 전, `partial` 일부, `full` 완료. 계획에서 빠진 것이 있음 |
| `item_ids`, `invoice_state` | 송장 품목. `waiting` 아직 청구할 것이 없음, `due` 청구할 것, `claims` 기성으로 청구(주문에서 청구할 것은 없고 기성으로 청구할 것이 남음), `refund` 환불할 것, `done` 청구 완료(더 나갈 것도 없음), `closed` 마감 |
| `invoiced_total`, `to_invoice_total` | 취소하지 않은 송장의 합(환불은 뺀다), 지금 청구할 금액 |
| `deposit_ids`, `deposit_open` | 선급금, 아직 빼지 않은 금액 |
| `is_locked`, `is_closed` | 품목 잠금, 청구 마감 |

| 함수 | 뜻 |
|---|---|
| `order::send(id)`, `order::confirm(id)`, `order::cancel(id)`, `order::reset(id)` | 상태를 바꾼다. `confirm`은 묻지 않는다. 기한이 지났어도 확정하고, 기회는 그대로 둔다 |
| `order::lock(id)`, `order::unlock(id)` | |
| `order::value_of(id, &BTreeMap<줄, 수량>) -> Res<Dec>` | 그 수량이면 주문이 얼마인지. 세금 포함. 금액으로 청구하는 줄은 수량 대신 금액을 준다 |
| `order::goal(id) -> Res<Dec>` | 끝까지 갔을 때 송장이 모두 얼마가 될지. 합계에서 돌아온 물건을 뺀 것 |

함수는 주문에 대해서는 부른 사람의 권한으로, 그 뒤의 출고와 송장에 대해서는 `sudo`로 돈다.

행동의 이름: `send` 보냄으로 표시, `mail` 메일로 보내기(창에서 글을 확인한 뒤 발신함에 적는다. 견적 작성이면 견적 보냄이 된다. 바깥 대화는 `OWN` 그룹이 읽고 쓴다), `confirm`, `reprice` 가격 다시 계산, `invoice` 송장 만들기(여러 주문을 한 번에. 돌려줄 것뿐이면 버튼이 "환불
만들기"가 된다. 금액으로 청구할 것이 남은 주문은 얼마인지 `invoice_some`의 창으로 묻고, 여러 주문과 함께는 거절한다), `invoice_some`, `deposit`,
`replan` 출고 다시 계획, `serve` 마친 수량 적기, `lock`, `unlock`, `finish` 청구 마감, `reopen`, `cancel`, `reset`.

- 확정하면 물품의 출고를 계획한다. 재고를 세지 않는 물품(`is_stocked`가 꺼진 것)도 나간다. 서비스만 빠진다.
- 확정한 뒤에는 고객, 가격표, 창고, 배송지를 바꿀 수 없다. 품목은 바꿀 수 있고, 수량을 올리면 모자란 만큼 더 계획하고 줄이면 아직
  나가지 않은 것에서 뺀다. 나간 것보다 적게는 안 된다. 품목을 지우는 대신 수량을 0으로 한다. 새 품목은 열려 있는 출고에 더한다.
- 돌아온 물건은 다시 보낼 것으로 세지 않는다. 다시 보내려면 수량을 올리거나 새 주문을 만든다.
- 잠근 주문은 취소할 수 없다. 관리자가 잠금을 풀어야 한다. 나간 물건이나 전기한 송장이 있어도 취소할 수 없다. 반품과 환불이 먼저다. 준비 중인 출고와 초안 송장은 같이 취소된다.
- 주문을 확정할 때 끼어들려면 `.on_change(&["state"], f)`를 쓴다. 프로그램이 확정할 때는 행동을 거치지 않는다.

## 품목 `line::MODEL` = `sale.order.line`

| 필드 | 뜻 |
|---|---|
| `order_id`, `sequence`, `kind` | `item` 품목, `section` 제목, `note` 메모. 종류는 바꿀 수 없다 |
| `product_id`, `option_ids`, `name` | 상품, 주문할 때 고르는 옵션, 설명. 설명에는 옆에 보이는 상품과 옵션의 이름을 다시 적지 않는다. 옵션 칸이 없는 송장에는 `옵션 · 설명`으로 적는다 |
| `quantity`, `unit_id`, `unit_price`, `discount`, `tax_ids` | 수량은 0 이상. 가격표와 상품에서 채우고 사람이 고칠 수 있다 |
| `priced_for` | 가격을 정한 상품과 단위. 비어 있으면 가격표를 따른다. 사람이 고쳤거나 확정한 가격은 여기 적혀 있어 그대로 남는다 |
| `untaxed`, `tax`, `total`, `book_untaxed` | |
| `unit_cost`, `margin`, `book_margin` | 단위 하나의 원가, 이익. `MANAGER`만 본다 |
| `is_goods`, `invoice_rule` | 물품인지, `ordered`(주문한 수량), `delivered`(출고한 수량), `amount`(금액으로). 상품에서 오고 줄에서 고칠 수 있다. `amount`는 서비스에만 쓰고, 송장이 생긴 뒤에는 다른 것으로 바꿀 수 없다 |
| `delivered`, `returned`, `planned`, `missing` | 나가서 남은 것, 돌아온 것, 준비 중인 것, 계획에 없는 것. `move_ids`에서 센다 |
| `served` | 서비스에서 마친 수량. 행동 `serve`로 적고, 서비스의 `delivered`가 된다 |
| `invoiced`, `to_invoice` | 취소하지 않은 송장의 수량(초안도 센다, 0보다 작아질 수 없다), 청구할 수량(0보다 작으면 환불할 것). `item_ids`에서 센다 |
| `invoiced_amount`, `open_amount` | `amount`인 줄의 청구한 금액과 청구할 금액. 단가처럼 세금을 더하기 전이다. 이 줄의 `invoiced`와 `to_invoice`는 언제나 0이다. 다른 줄에서는 이 둘이 0이다 |
| `is_claimed` | 기성으로 청구하는 줄인지. 여기서는 언제나 거짓이고, 자기 문서로 얼마를 청구할지 정하는 뒤 모듈이 `.compute(&["is_claimed"], ..)`로 셈을 바꾼다(`app_job`) |
| `expected` | 끝까지 갔을 때 청구하게 될 수량. 돌아온 물건은 다시 보내지 않으므로 뺀다 |
| `state`, `date`, `confirmed_on`, `ship_date`, `partner_id`(대표 거래처), `user_id`, `team_id`, `category_id`, `company_id` | 주문과 상품의 값(저장). 통계에 쓴다 |

수량은 모두 줄의 단위(`unit_id`)로 센다. `quantity`는 그 단위의 `step`에 맞아야 한다(1.5 개는 거절). 나간 수량과 같으면 맞지 않아도
된다. `delivered`와 `invoiced`는 소수 넷째 자리까지 센다(12개짜리 박스에서 9개면 0.75). `line::fix_price(id)`는 지금 가격을 그대로 두게 한다.

## 청구 `billing`

| 함수 | 뜻 |
|---|---|
| `billing::due(order) -> Res<Bill>` | 지금 청구할 것과 환불할 것 모두 |
| `billing::create(&[Bill]) -> Res<Vec<i64>>` | 초안을 만든다. 고객의 청구지, 통화, 결제 조건, 담당자가 같은 주문은 송장 하나에 모은다. 합이 0보다 작으면 환불이 된다 |
| `billing::preview(&Bill) -> Res<Preview>` | 아무것도 적지 않고 `create`가 만들 송장의 `untaxed`, `tax`, `total`, `deducted`(뺀 선급금)를 준다. `create`가 거절할 것은 같은 말로 거절한다 |
| `billing::charge(order, amount, name) -> Res<i64>` | 세금을 포함한 `amount`만큼 선급금 송장을 만든다. 세금이 다른 품목은 몫을 나눈다 |
| `billing::most(order) -> Res<Dec>` | 선급금으로 청구할 수 있는 최대 금액 |

`Bill { order, wants: Vec<(줄, 수량)>, deposits, is_claim }`. 금액으로 청구하는 줄(`line::is_by_amount`)은 수량 자리에 세금을 더하기 전의 금액을 적는다. 모두 `sudo`로 돈다. **부르기 전에 주문을 고칠 권한을 확인한다.**

- **한 주문의 송장을 모두 더하면 언제나 `청구한 수량의 값 + 남은 선급금`이고, 다 청구하면 주문의 합계다(돌아온 물건은 뺀다).** 나누어 청구해서 생기는
  끝수는 세금 없는 줄 "끝수 조정"으로 맞춘다. 사람이 송장의 금액을 크게 고쳤으면 그대로 둔다.
- **금액으로 청구하기**(`invoice_rule`이 `amount`): 송장 줄의 수량은 보지 않고 `수량 × 단가 − 할인`만 센다. 나누어 청구하는 줄은 수량 1에 그 금액이다. 사람이 초안의
  금액을 고쳐도 남은 금액이 그만큼 달라진다. 이 줄은 송장이 있어도 단가를 고칠 수 있다(변경 계약). 줄어서 더 청구한 것이 되면 환불할 것이 되고, 그 환불은 `refund_of`를
  가리키지 않는다. 개수마다 붙는 세금과는 함께 쓰지 못한다.
- **기성으로 청구하는 줄**(`is_claimed`)은 주문이 스스로 청구하지 않는다. `due`에 없고, `to_invoice_total`과 `오늘`의 "청구할 주문"에도 들지 않으며, `is_claim`이 아닌 `Bill`에 있으면
  거절한다. 줄의 `open_amount`는 그대로 남은 금액이다. 기성은 환불이 될 수 없으므로, 그런 줄의 남은 금액을 모두 더해 0보다 작으면 주문이 환불한다. 선급금은 주문에서 청구한다.
- 선급금은 송장이 `order::goal`을 넘게 될 때부터 뺀다. 마지막 송장에서 모두 빠진다. 이것이 `Deposits::AtLast`이고, `AtOnce`(행동의 `takes_deposits`)는 이번 송장에서 되도록 많이 뺀다. `InStep`은 주문에서 청구한 비율만큼씩 뺀다.
- 선급금 줄은 나누어 환불할 수 없다. 모두 환불하거나 그대로 둔다. 선급금 송장을 취소하거나 환불하면 저절로 줄어든다. 이미 뺀 뒤에 취소했으면 다음 송장에서 다시 청구한다.

송장 쪽에 더한 필드:

| 모델 | 필드 |
|---|---|
| `account.move.line` | `sale_line_id`, `sale_order_id`(모든 줄), `sale_deposit_id`, `sale_deposit_amount`, `is_deduction`. 환불에도 따라간다. 주문에서 만든 환불도 `refund_of`로 송장의 품목을 가리킨다. 사람이 복사한 송장은 주문과 이어지지 않는다 |
| `account.move` | `sale_order_ids`, `sale_order_id`(하나일 때만). 둘 다 계산 |
| `account.settings` | `deposit_account_id` 선수금 계정. 없으면 매출 계정에 적는다 |

## 여신 한도 `credit`

거래처의 `has_credit_limit`, `credit_limit`(회사 통화), `credit_used`(계산. 영업과 회계의 관리자만 본다), 주문의 `is_over_credit`(계산).

| 함수 | 뜻 |
|---|---|
| `credit::used(고객, 회사) -> Res<Dec>` | 받지 못한 돈 + 확정했지만 아직 청구하지 않은 주문 + 초안 송장 |
| `credit::total(주문) -> Res<Dec>` | 그 주문의 합계를 회사 통화로 |
| `credit::would_exceed(주문) -> Res<bool>` | 확정하면 한도를 넘는가. 한도가 없으면 거짓, 환율이 없으면 참 |

막지 않는다. 화면에서 확정하면 먼저 묻고, 어떻게 확정하든 넘었으면 이력에 남는다. 저절로 확정하는 코드는 `would_exceed`를 먼저 본다.

## 선급금 `deposit::MODEL` = `sale.deposit`

`order_id`, `name`, `date`, `tax_ids`, `total`(세금 포함), `charged`, `deducted`, `open`, `state`(`open` `used` `void`), `item_ids`.
`billing::charge`만 만든다. 세금이 같은 품목의 몫마다 한 건이다.

## 다른 화면에 더한 것

- 기회: `order_ids`, 행동 `quote` 견적 만들기, 문서 흐름의 "주문", "출고", "청구", "수금", 표 `order_ids`. 기회를 합치면 견적도 옮긴다.
- 거래처: `order_ids`(대표 거래처에 모인다), `bought` 최근 1년 판매, 행동 `quote` 견적 만들기.
- 상품: 공통 정보에 `invoice_rule`, 상품에 `sold` 최근 1년 판매, 관련 문서 줄의 `sales` 판매 내역.
- 입출고와 송장: 문서 흐름이 기회에서, 기회가 없거나 볼 수 없으면 주문에서 시작한다. `stock.move.sale_line_id`,
  `stock.transfer.sale_id`. `stock.transfer.sale_wording`은 주문에서 고른 옵션과 설명이다(계산, 저장). 창고는 주문을 볼 수 없으므로
  포장할 때 이것을 본다.
- 회사: `quotation_days` 견적 유효 기간.

- 홈(`OWN`에게만): 할 일 `sale.waiting` 답을 기다리는 견적(보낸 지 7일이 지났거나 기한이 3일 안), `sale.due` 청구할 주문(환불할 주문과 기성으로만 청구하는 주문은 빼고). 숫자 `sale.refund` 돌려줄 환불(없으면 안 보인다), `sale.month` 이번 달 주문,
  `sale.open` 진행 중인 견적. 명령 `sale.mine`, `sale.invoice`, `sale.shipping`.

목록: `sale.quote` 견적(처음에 "진행 중"만), `sale.order` 주문(처음에 "진행 중", 곧 더 나갈 것이나 청구할 것이 있는 것만), `sale.order.line` 주문 품목. 보고서: `sale.sales` 판매 분석(기간의 주문을 월, 고객, 상품,
분류, 담당자, 팀으로), `sale.invoicing` 주문과 청구(주문한 금액, 청구한 금액, 남은 금액을 통화마다). 주문 폼의 부분은 `main`, `line_ids`, 합계, `progress_ids`,
`deposit_ids`, `invoice`, `delivery`, `more`이고 단계는 `sale`, `delivery`, `invoice`, `payment`다. 기회의
단계는 `quote`, `delivery`, `invoice`, `payment`다. 새 문서를 흐름에 더하는 모듈은 두 폼에 모두 단계를 더한다.

## 늘 지키는 것

- 확정한(또는 확정했다가 취소한) 주문의 `date`와 `confirmed_on`은 어떤 코드도 바꿀 수 없다. `confirmed_on`은 확정이 적고 '다시 작성'이 지운다.
- 고객, 대표 거래처, 품목의 상품이 보관되어 있으면 확정이 거절되고 그 이름을 말한다. 아무것도 묻기 전에 본다. 확정한 주문은 그 뒤에 고객이나 상품을 보관해도(세금, 계정과목, 분개장은 아니다)
  보내고 청구하고 수금한다. 확정한 주문에 보관한 상품을 새로 더하거나 그 상품으로 바꾸는 것은 거절된다.
- 주문과 품목의 금액(주문의 통화와 회사 통화, 이익도), 수량(상품 단위로도), 단가는 1조보다 작다(`app_base::limit`). 견적을 저장할 때 본다.

`check::invariants() -> Res<()>`가 데이터베이스의 모든 주문에서 확인한다. 주문, 출고, 송장을 건드리는 모듈은 시험의 걸음마다 부른다.

1. `delivered`, `invoiced`는 출고와 송장을 처음부터 센 것과 같다.
2. 나간 것과 준비 중인 것을 더해 주문한 수량을 넘게 계획하지 않는다. 모자라면 `missing`이 말한다.
3. 송장의 합은 청구한 수량의 값과 남은 선급금의 합이다. `billing::create`로 송장을 만든 직후에는
   `check::gap(order)`가 정확히 0이다. 여러 송장 가운데 하나를 취소하거나 환불하면 끝수만큼 남을 수 있고, 다음 송장이 맞춘다.

## 시연 자료

`demo::load()`는 `app_crm`, `app_stock`, `app_account`의 시연을 먼저 부르고 그 위에 지난 8주의 견적과 주문 25건을 쌓는다. 한 번만 넣는다.
기회에서 나온 견적이 있고, 일부만 나간 주문, 반품과 환불, 선급금 30%(다 뺀 것과 남은 것), 달러 주문(`DC11`), 취소, 기한이 지난 견적이 하나
이상 있다. 필요한 물건은 그 주문 앞에 입고로 넣으므로 `app_stock` 시연의 남은 재고는 크게 줄지 않는다. 새 상품은 `PAP-DIARY` 하나다.
무엇을 언제 했는지는 `src/demo/deals.rs`(원한 것)와 `src/demo/story.rs`(날마다 한 일)에 표로 있다.

주문을 찾으려면 번호 대신 `partner_id.code`와 `date`를 쓴다. 번호는 날짜에 따라 달라진다.

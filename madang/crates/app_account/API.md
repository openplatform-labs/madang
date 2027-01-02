# app_account API

계정과목, 분개장, 세금, 결제 조건, 전표와 송장, 수금과 지급, 맞춤, 보고서다. `app_base`만 알고, 판매, 구매, 재고 평가가 이 위에
짓는다.

```rust
use app_account::entry::{self, Kind};
use app_account::{account, category, demo, invoice, journal, matching, payment, settings, tax, term};
use app_account::{MANAGER, MODULE, READER, USER};
```

아래 함수는 모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해 적음). 전표를 만들고 전기하고 맞추는 함수는 안에서 `sudo`로 일한다. 부르는
행동이 그 일을 해도 되는 사람인지 먼저 본다.

## 다른 모듈이 하는 일

### 송장 초안 만들기

```rust
let items = vec![
    vals! { "product_id" => product, "quantity" => qty, "unit_id" => unit, "unit_price" => price,
            "discount" => discount, "tax_ids" => taxes, "sale_line_id" => line },
    vals! { "kind" => "note", "name" => "10월 납품분" },
];
let vals = vals! { "partner_id" => partner, "origin" => "S00012", "currency_id" => currency };
let invoice: i64 = invoice::create(tx, Kind::SaleInvoice, vals, items)?;
```

- `Kind`는 `Entry`, `SaleInvoice`, `SaleRefund`, `PurchaseBill`, `PurchaseRefund`다. `code()`, `from_code(..)`, `of(tx, id)`,
  `label()`, `is_document()`, `is_sale()`, `is_refund()`가 있다.
- `vals`에는 `partner_id`만 꼭 있으면 된다. 분개장, 통화, 결제 조건, 지급 기한, 회사는 비우면 따라온다. **판매와 구매는 통화를
  적는다.** 비우면 회사의 통화다. 날짜는 `invoice_date` 하나면 된다(매출은 비우면 전기하는 날).
- 품목에서 비운 것은 상품에서 온다: 내용, 단위, 단가, 세금, 계정. 준 값은 그대로 쓴다. 상품이 없는 품목은 `name`과 `unit_price`를 적는다.
- 자기 필드(`sale_line_id`, `purchase_line_id`)를 `entry::LINE`에 더해 두면 품목에 함께 적을 수 있다. 환불을 만들 때 따라가야
  하면 필드에 `.no_copy()`를 붙이지 않는다.
- `invoice::refundable(invoice) -> Res<Vec<(i64, Dec)>>`: 아직 환불할 수 있는 품목과 그 품목의 단위로 센 수량. 초안인 환불도 뺀다.
- `invoice::sources(by, line, quantity, unit) -> Res<Vec<(Option<i64>, Dec)>>`: 주문에서 환불을 만들 때 쓴다. `by`는 주문 줄로 가는
  필드(`sale_line_id`)다. 수량을 전기한 송장의 품목에 나누고, 그 품목을 `refund_of`에 적는다. 송장보다 많이 환불할 수 없게 된다.
- 청구한 수량을 셀 때는 `item_of.state`가 `cancelled`가 아닌 품목만 세고, 환불(`item_of.kind`가 `sale_refund`, `purchase_refund`)은 뺀다.

### 일반 전표 만들기

```rust
let lines = vec![
    vals! { "account_id" => stock, "debit" => amount, "name" => "입고" },
    vals! { "account_id" => transit, "credit" => amount, "name" => "입고" },
];
let entry = entry::create_posted(tx, vals! { "date" => date, "origin" => "WH/IN/0001" }, lines)?;
```

- `entry::create(vals, lines) -> Res<i64>`은 초안만, `entry::create_posted(vals, lines) -> Res<i64>`은 전기까지 한다. 분개장은 비우면
  회계 설정의 일반 분개장이다. 금액은 회사 통화다. 외화 줄에는 `currency_id`와 `amount_currency`(대변이면 음수)를 더 적는다.
- 채권이나 채무 계정의 줄에는 `partner_id`가 있어야 한다. 전기할 때 대표 거래처로 바뀐다.
- 날짜가 마감된 기간이면 거절된다. 저절로 만드는 전표는 `settings::open_day(company, date) -> Res<Date>`로 정한 날, 곧 그날이나 그 뒤 처음 열린 날로 적는다.
- `entry::post(&ids)`는 종류를 가리지 않고 초안을 전기한다. 앞뒤 hook도 모두 돈다.

### 전기 앞뒤에 끼어들기

`account.move`의 행동 `post`에 건다. 한 거래 안이므로 오류를 내면 전기도 없던 일이 된다.

```rust
b.extend(entry::MODEL).before("post", check).after("post", book_cost).done()?;
```

- `before`에서는 아직 초안이다. 품목을 고칠 수 있고 번호는 없다. `after`에서는 분개와 번호가 있다. 전기된 전표의 금액, 계정, 날짜는
  고칠 수 없지만 모듈이 더한 필드는 쓸 수 있다.
- 같은 방법으로 `reset`(초안으로), `cancel`(취소), `reverse`(환불·역분개), `pay`(수금·지급)에도 걸 수 있다. 다른 모듈의 코드가 전표를
  되돌려도 돌게 하려면 `on_change(&["state"], ..)`를 쓴다.
- 초안으로 되돌린 수금·지급의 전표를 `post`하면 그 수금·지급이 함께 전기된다. 분개는 수금·지급에 적힌 값으로 다시 쓴다.
- 결제가 바뀌는 것을 알려면 `on_change(&["payment_state"], ..)`를 쓴다.

### 계정 찾기

`category::account_for(product, Purpose::Stock) -> Res<i64>`은 상품 분류와 그 위 분류에서 계정을 찾는다. 없으면 어디에 정할지 알려 주는
`Invalid`다. 없어도 되면 `category::find_for(product, purpose)`, 분류에서 찾으려면 `category::find(category, purpose)`가
`Option`을 준다.

| `Purpose` | `product.category`의 필드 | 처음 값(물품 / 서비스) |
|---|---|---|
| `Revenue` | `revenue_id` 매출 | 4010 / 4030 |
| `Expense` | `expense_id` 비용 | 6150 / 6180 |
| `Stock` | `stock_id` 재고 | 1210 |
| `Transit` | `transit_id` 미착 정산 | 2090 |
| `CostOfSales` | `cost_of_sales_id` 매출원가 | 5010 |
| `CountGap` | `count_gap_id` 재고 차이 | 5030 |
| `PriceGap` | `price_gap_id` 매입 가격 차이 | 5040 |

- 매입 청구서의 품목은 `is_stocked` 상품이면 **미착 정산** 계정, 아니면 비용 계정으로 시작한다. 재고 평가는 입고 때 재고 / 미착 정산으로 적고,
  청구서와의 단가 차이를 `PriceGap`으로 정리하면 된다.
- 계산 필드에서 쓰면 `.reads(category::READS)`를 적는다.

### 세금과 결제 조건

- `tax::usual("sale" | "purchase", company, Some(product), Some(partner)) -> Res<Vec<i64>>`: 줄에 저절로 붙는 세금. 거래처의 것, 상품의 것,
  회사의 것 순서다. 거래처의 나라가 회사와 다르면 상품의 것 대신 설정의 `sale_tax_abroad_ids`(처음에 영세율),
  `purchase_tax_abroad_ids`(처음에 비어 있음)를 쓰고, 그것이 비어 있으면 세금이 없다.
- `tax::engine(&ids) -> Res<Vec<mcalc::tax::Tax>>`, `settings::rounding(company) -> Res<Rounding>`: `mcalc::tax::compute`에 줄 것. 견적과 발주도
  이것으로 계산해야 송장과 한 원도 다르지 않다. 계산 필드의 `reads`는 `tax::READS`, `settings::READS`다.
- 세금 필드: `many2many("세금", tax::MODEL).limit_to(tax::usable("sale", "order_id.company_id"))`.
- `term::installments(Some(term), total, currency, from) -> Res<Vec<Installment>>`, `term::last_due(term, from) -> Res<Date>`. 거래처의 조건은
  `payment_term_id`(수금), `vendor_term_id`(지급)이고 대표 거래처의 것을 쓴다.

### 맞춤과 결제

- `matching::pair(debit_line, credit_line, Some(amount))`, `matching::settle(&lines)`(같은 계정, 거래처, 통화끼리 기한이 이른 것부터),
  `matching::undo(&matches)`. 마감된 기간의 전표끼리 나중에 맞추면
  처음 열린 날의 맞춤이 되어 마감한 날의 미결 금액은 그대로다. 마감된 기간에 맞춘 것은 풀 수 없다. 환불이나 수금·지급을 오늘 날짜로 적는다.
- 송장의 `residual`(문서 통화, 0 이상), `payment_state`(`not_paid`, `partial`, `paid`, `reversed`, 초안과 일반 전표는 빔), `next_due`는 맞춤에서
  계산된다. 직접 쓸 수 없다.
- 유보금: 초안의 `held`에 적으면 전기할 때 기한(`due`)이 빈 결제할 줄로 따로 남는다. 결제의 금액은 이것을 빼고 시작하고, 돈은 이 줄에 마지막으로 맞춰진다.
  `entry::release(tx, &ids, date)`가 받을 날(`release_on`)을 적는다. 권한을 보지 않으므로 부르기 전에 확인한다. 장부는 바뀌지 않는다.
- 거래처의 `receivable`, `payable`은 지금 회사의 미결 금액(회사 통화)이다. 저장되지 않는다. 여신 한도는 이것을 읽는다.

### 화면에 더하기

`account.move`의 폼은 종류를 가리지 않고 하나다. 부분의 이름은 `main`, `item_ids`(품목, 송장만), `totals`, `line_ids`(분개), `debit_match_ids`와
`credit_match_ids`(맞춘 내역), `more`다. 일반 전표에는 분개 아래에 차변, 대변, 차이의 합계 `balance`가 있다.

```rust
s.change_form(entry::MODEL, |form| {
    form.change_section("more", |more| more.item(Item::new("sale_order_id").when(field("sale_order_id").is_set())))
        .flow_of("sale_order_id")
});
s.change_list("account.sale", |list| list.after("ref").column(Column::new("sale_order_id").hide_narrow()));
```

- 송장만의 것이면 `.when(field("kind").is_in(["sale_invoice", "sale_refund"]))`처럼 종류로 가른다. `side`는 `sale`, `purchase`이거나 비어 있다.
- 목록: `account.sale` 매출 송장, `account.purchase` 매입 청구서, `account.payment` 수금·지급, `account.move` 전표 전부,
  `account.move.line` 거래 내역, `account.match` 맞춤 내역. 송장과 청구서의 목록은 초안과 미결만 켜진 채로 열린다(조건 `active` "할 것"). 조건 `overdue`(기한 지남), `soon`(7일 안), `open`(미결), `paid`(완결)는 앞의 두
  목록에 있다.
- 다른 폼의 섹션: 거래처의 `terms`에 결제 조건과 채권, 상품의 `taxes`(`main` 뒤), 분류의 `accounts`.
- 대화상자: `account.pay`, `account.match`, `account.unmatch`, `account.reverse`. 수금·지급의 폼에서 푸는 것은 `account.payment.unmatch`다.
- 버튼은 할 수 있을 때만 있다. 맞춤이 남은 전표에는 `reset` 대신 `unmatch`가, 다른 일을 따라 생긴 전표에는 어디서 고치는지 알리는 글이 있다.
  전표를 더 막는 모듈은 `FormView::hide_when`으로 버튼도 뺀다.
- 알림: 환불이 있어 초안으로 되돌릴 수 없는 송장, 거래처가 있는 채권·채무 줄이 든 초안 일반 전표(송장이나 청구서로 적기를 권함).
- 일반 전표의 새 줄에 계정을 고르면 차변과 대변의 차이가 금액으로 들어간다. 사용자가 금액을 적은 줄은 바꾸지 않는다.
- 레일: 업무 목록은 `account`, 보고서는 `account.reports`, 설정은 `account.setup`(기준 정보 안).
- 홈: 목록 `account.overdue`(기한 지난 받을 돈), `account.to_pay`(7일 안에 줄 돈), `account.drafts`(전기할 초안)는 `USER`에게만. 숫자 `account.receivable`,
  `account.payable`, `account.cash`, `account.sales`(이번 달 매출). 숫자는 `READER`에게만 보인다.

### 보고서

모두 전기한 줄의 합이므로 서로 맞고, 줄마다 그 숫자의 근거인 거래 내역이나 전표를 연다. 링크는 `report/account.ledger?account=12`처럼 만든다.

| 키 | 보고서 | 받는 것 |
|---|---|---|
| `account.receivable`, `account.payable` | 채권, 채무 연령표. 지난 날짜면 그날 미결이던 금액 | `on` |
| `account.income` | 손익계산서 | `since`, `until`, `compare`(`months` 달마다, `quarters` 분기마다, `before` 바로 앞 기간과, `year` 지난해 같은 때와) |
| `account.balance` | 재무상태표 | `on`, `compare`(`month` 지난달 말과, `year` 지난해 말과, `none`) |
| `account.trial` | 합계잔액시산표 | `until` |
| `account.vat` | 부가세 집계(전표일 기준, 처음 값은 이번 분기) | `since`, `until` |
| `account.ledger` | 계정별 원장 | `account`, `since`, `until`, `partner` |
| `account.partners` | 거래처 원장 | `side`(`receivable`, `payable`), `since`, `until`, `partner` |

- 기간은 위의 단추(이번 달, 지난 분기 ..)와 앞뒤 화살표로 바꾼다. 만드는 곳은 `src/report/periods.rs`다.
- 달마다 볼 때는 첫 전표보다 앞의 달과 마지막 전표보다 뒤의 달을 빼고, 열두 칸을 넘으면 분기나 해로 묶는다.
- 원장이 990줄을 넘으면 달마다(한 달이면 날마다) 한 줄로 줄이고, 그 줄을 누르면 그 기간의 원장이 열린다. 잔액은 줄여도 같다.
- 회사의 한 부분을 보는 모듈은 `report::income::by_periods(tx, params, only)`로 그 줄만의 손익계산서를, `Split`으로 부분마다 한 열인 손익계산서를 만든다. 줄과 셈은 `account.income`의 것이다.
- 표의 과목은 원장으로, 원장의 줄은 전표로 간다. 돌아오면 있던 줄에서 이어진다.

## 권한

| 그룹 | 하는 일 |
|---|---|
| `READER` `account.reader` 장부 조회 | 자기 회사의 장부와 보고서를 읽는다 |
| `USER` `account.user` 회계 | 전표, 송장, 수금과 지급을 적고 전기한다. 거래처와 환율을 고친다 |
| `MANAGER` `account.manager` 회계 관리 | 계정과목, 분개장, 세금, 결제 조건, 회계 설정, 분류의 계정 |

세금과 결제 조건은 `base.user`면 읽는다. 주문을 적는 사람도 쓰기 때문이다. 판매나 구매의 사용자가 송장을 보아야 하면 그 모듈이
`b.extend(entry::MODEL).permit(..)`로 연다. 전표 줄은 전표를 읽을 수 있는 `READER`만 읽으므로 줄에도 함께 연다.

## 모델

### 전표 `entry::MODEL` = `account.move`

| 필드 | 뜻 |
|---|---|
| `kind`, `side`, `state` | 종류, `sale`/`purchase`, `draft`/`posted`/`cancelled` |
| `name`, `series`, `number`, `label` | 번호 `SI/2026/00001`(전기할 때), 표시 이름. 번호가 없는 초안은 "거래처 초안"이다 |
| `has_currencies` | 일반 전표에 통화를 물어야 하는가(저장되지 않음). 쓰는 통화가 하나뿐인 회사에서는 거짓이고 폼에 통화와 외화 금액 열이 없다 |
| `is_foreign`, `is_automatic` | 외화 문서인가(저장되지 않음), 다른 일을 따라 생긴 전표라서 손으로 고치거나 되돌릴 수 없는가 |
| `takes_back` | 반품이나 환불을 따라 저절로 생긴 전표인가. 만드는 쪽이 적고, 그러면 보관한 계정과목과 분개장에도 전기된다 |
| `invoice_date`, `date` | 작성일(환율, 기한, 세금의 날), 전표일(장부의 날) |
| `partner_id`, `commercial_id` | 거래처, 대표 거래처 |
| `currency_id`, `company_currency_id`, `rate_text` | 문서 통화, 장부 통화, 전기할 때의 환율 |
| `untaxed`, `tax`, `total`, `residual` | 문서 통화, 환불도 0 이상 |
| `signed_total`, `signed_residual` | 같은 금액에서 환불만 음수. 송장과 환불을 함께 더할 때 쓴다 |
| `book_total`, `credit_total`, `book_net`, `gap` | 회사 통화: 차변 합, 대변 합(저장되지 않음), 공급가액(환불은 음수), 차변 − 대변 |
| `term_id`, `due`, `next_due`, `payment_state` | 결제 조건, 마지막 기한, 가장 이른 미결 기한, 결제 |
| `held`, `held_open` | 유보금, 그중 남았고 받을 날이 없는 것 |
| `ref`, `origin`, `note` | 거래처 문서 번호, 근거 문서, 메모 |
| `item_ids`, `line_ids` | 품목, 분개(전기한 송장은 품목을 포함한다) |
| `reversed_id`, `reversal_ids`, `payment_id` | 되돌린 전표, 수금·지급 |

행동: `post`, `pay`, `match`, `unmatch`, `reverse`, `reset`, `cancel`, `release`(유보금 기한 정하기, `date`). `pay`와 `match`의 이름은 문서의 종류를 따른다(수금, 지급, "송장과
맞추기" 등). `match`는 맞출 것이 없으면 대화상자를 열지 않고 알린다. `reverse`는 `date`, `mode`(`now` 바로 전기하고 원래 송장과 맞춤, `draft` 초안),
`reason`, `rows`(송장의 품목 `id`와 환불할 `quantity`, 없으면 남은 것 전부)를 받는다. `reset`은 마감된 기간, 맞춤이 남은 전표, 되돌린 전표가 있는 전표를 거절한다. `pay`는 `date`, `journal`, `amount`, `book_amount`, `rest`(`open`, `close`), `account`, `memo`를 받는다. 모두 비울 수 있다. 그러면 오늘 첫 은행 분개장으로
기한이 없는 유보금을 뺀 남은 금액을 모두 적고(그것만 남았으면 그것을), 적요는 문서 번호다.

### 전표 줄 `entry::LINE` = `account.move.line`

송장의 품목과 장부의 줄이 한 모델이다. 품목은 `item_of`가 송장이고, 전기하면 차변이나 대변을 갖는다. 세금 줄(`kind` = `tax`)과 결제할
줄(`due`)은 전기할 때 생기고 초안으로 돌리면 사라진다.

- `what`은 상품 이름과 내용을 함께 보여 준다. 저장되지 않는다.
- 환불의 품목은 `refund_of`가 원래 송장의 품목이다. 반대쪽은 `refund_item_ids`다. 송장이 아닌 전표를 되돌린 전표의 줄은 `mirror_of_id`가 되돌리는 줄이다. `reverse`와 주문에서 만든 환불(`invoice::sources`)이 적는다.
- 품목: `item_of`, `sequence`, `kind`(`item`, `section`, `note`), `product_id`, `name`, `quantity`, `unit_id`, `unit_price`, `discount`,
  `tax_ids`, `untaxed`, `tax`, `total`
- 장부: `move_id`, `account_id`, `partner_id`, `debit`, `credit`, `balance`(차변 − 대변), `currency_id`, `amount_currency`, `due`(유보금은 빔), `release_on`(유보금을 받을 날), `tax_id`,
  `tax_base`, 그리고 저장된 `number`, `date`, `state`, `move_kind`, `journal_id`, `company_id`, `account_type`
- 미결: `residual`(회사 통화, 대변은 음수), `residual_currency`, `is_open`, `open_due`(미결일 때만 기한, 저장되지 않음)

**장부를 읽는 질의는 언제나 `field("state").eq("posted")`로 시작한다.**

### 그 밖

- `account::MODEL` = `account.account`: `code`, `name`, `label`, `type`(17가지), `group`(`asset`, `liability`, `equity`, `income`, `expense`),
  `can_match`, `currency_id`, `company_id`(비면 모든 회사). `account::of_types(company, &["cash"])`, `account::usable("company_id")`(필드의 `limit_to`).
- `journal::MODEL` = `account.journal`: `type`(`sale`, `purchase`, `bank`, `cash`, `general`), `code`, `refund_code`, `restart`(`year`, `month`),
  `account_id`, `currency_id`. `journal::first(company, "bank")`.
- `tax::MODEL` = `account.tax`: `use`(`sale`, `purchase`), `kind`(`percent`, `division`, `fixed`, `group`), `amount`, `price_included`, `vat`(`taxable`,
  `zero`, `exempt`, `none`), `account_id`. 전기한 전표에 쓰인 세금은 못 고친다.
- `term::MODEL` = `account.payment.term`과 `account.payment.term.line`.
- `settings::MODEL` = `account.settings`: 회사마다 하나. `lock_date`(풀 수 있는 마감일), `hard_lock_date`(풀 수 없는 마감일), `fiscal_month`,
  `tax_rounding`, 기본 계정과 분개장. 여기 있는 것은 `settings::link(company, "gain_id")`로 읽는다. `settings::check_open(company, date)`,
  `settings::fiscal_start(company, date)`.
- `payment::MODEL` = `account.payment`: `direction`(`in`, `out`), `role`(`customer`, `vendor`), `partner_id`, `amount`, `currency_id`, `book_amount`,
  `journal_id`, `write_off`, `document_ids`, `move_id`, `unmatched`, `state`(`draft`, `posted`, `reversed` 되돌림, `cancelled`). 행동 `post`, `settle`, `unmatch`, `reset`, `cancel`. 맞춘 것은 먼저 풀어야 `reset`할 수 있다.
- `matching::MODEL` = `account.match`: `debit_line_id`, `credit_line_id`, `amount`(회사 통화), `amount_currency`, `date`, `exchange_move_id`,
  `is_exchange`. 코드만 만든다.

## 언제나 성립하는 것

- 전기된 전표는 차변과 대변이 같고, 외화 금액의 부호가 맞는다. 전기할 때 `seal`(지문)을 남기고, 그 뒤에 금액, 계정, 날짜, 거래처, 품목, 결제 조건, 기한이 바뀌면 우리
  코드가 한 것이라도 거절된다. `Db::audit`도 이것을 다시 본다.
- 번호는 분개장과 해(달)마다 1부터 빈 곳 없이 이어진다. 번호를 받은 전표는 지울 수 없고, 초안으로 돌아가도 같은 번호를 쓴다.
- 송장의 남은 금액은 합계에서 맞춘 금액을 뺀 것이고 0보다 작아지지 않는다.
- 환율이 다른 날의 돈과 맞추면 그 자리에서 환차 전표가 전기된다. 맞춤을 풀면 되돌리는 전표가 생긴다.
- 한 송장의 환불은 품목마다, 그리고 모두 합해서 송장보다 클 수 없다. 전기할 때 본다. 나누어 환불하며 생긴 끝수는 "끝수 조정" 줄이 맞추므로
  수량을 다 환불하면 합계도 정확히 송장과 같다. 단가만 깎을 때는 품목 대신 새 줄로 적는다. 그러면 물건은 나중에 그대로 환불할 수 있다.
- 일반 전표는 한 번만 되돌린다. 수금·지급의 전표를 되돌리면 그 맞춤이 풀리고 수금·지급은 `reversed`가 된다. 그 날짜는
  수금·지급의 날짜부터 오늘까지다. 되돌리는 날이 마감된 기간이면 그 뒤
  첫날로 적는다.
- 수금·지급, 송장, 청구서, 환불은 오늘까지의 날짜(`invoice_date`와 `date`)로만 전기된다. 앞날의 것은 초안으로 둔다. 일반 전표와 저절로
  생긴 전표는 앞날의 날짜여도 된다.
- 환불의 두 날짜는 원래 문서의 그것보다 빠를 수 없다. `reversed_id`와 품목의 `refund_of`가 가리키는 문서를 모두 본다. 전기할 때 본다.
  환불 대화상자는 쓸 수 있는 날(보통 오늘)로 열린다. 예전에 앞날로 전기된 송장은 그 송장의 날짜까지 환불할 수 있다.
- 송장, 청구서, 환불의 `due`는 `invoice_date`보다 빠를 수 없다. 적을 때 거절된다. `invoice_date`가 비어 있으면 오늘보다 빠를 수 없고, 사람이
  적은 기한은 작성일이 정해지는 전기 때에도 남는다. 결제 조건이 계산한 기한은 언제나 맞다.
- 새 전표에는 보관한 계정과목, 세금(묶음에 든 것도), 분개장, 통화를 쓸 수 없고, 오류가 그 이름을 말한다. **되돌리는 전표**(환불, 역분개,
  수금·지급 되돌리기, 그에 따르는 환차)는 원래 전표에 있던 것이면 그 뒤에 보관했어도 그대로 쓴다. 환불의 채권·채무 줄은 원래 송장의 계정에
  적힌다. 보관한 거래처와 상품은 전기를 막지 않는다. 이미 맺은 주문을 끝까지 청구할 수 있어야 하기 때문이다.
- 전표와 줄의 금액(문서 통화와 회사 통화), 품목의 수량과 단가, 수금·지급의 금액은 1조보다 작다(`app_base::limit`). 초안을 저장할 때 본다.
  `is_automatic`인 전표, 취소한 전표, 이 규칙보다 먼저 있던 큰 전표를 되돌리는 전표(`reversed_id`나 품목의 `refund_of`로 가리키는 것)는
  예외다. 먼저 있던 큰 전표는 초안으로 되돌릴 수 없으므로 환불하거나 되돌린다.
- `tax::usual`은 설정에 있는 세금이 보관되었어도 그대로 준다. 빼면 세금 없는 송장이 말없이 전기되기 때문이다. 전기할 때 이름을 말하며 막는다.

## seed 이름

- 계정과목 `account.account/<코드>`: 1010 현금, 1020 보통예금, 1110 외상매출금, 1160 부가세대급금, 1210 상품, 2010 외상매입금, 2050 부가세예수금,
  2090 미착 정산, 3010 자본금, 4010 상품매출, 5010 상품매출원가, 6xxx 비용, 7020 외환차익, 8020 외환차손 등
- 세금 `account.tax/{sale,purchase}_{standard,zero,exempt,included}`: 과세 10%, 영세율, 면세, 단가 포함 10%
- 결제 조건 `account.term/{now,days_30,next_month_end,next_month_10,split}`
- 분개장은 회사마다 생기므로 seed 이름이 없다. `settings::link(company, "general_journal_id")`나 `journal::first(..)`로 찾는다.

## 체험 자료

`demo::load(tx)`는 `app_base::demo::load`에 이어 지난 여덟 주의 장부를 넣는다. 날짜는 `tx.today()`에서 센다. 사용자 `account`에게 `USER`를 준다.
매출 송장 13장(서비스만, 재고 없음), 환불, 매입 청구서 10장(달러 1장), 수금과 지급, 급여, 초안 3장이다. 두 번 불러도 한 번만 넣는다.

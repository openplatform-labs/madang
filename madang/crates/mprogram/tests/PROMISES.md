# 다음 버전에도 남는 것

밖에서 만든 모듈이 기대도 되는 이름과 뜻이다. 여기에 없는 것은 공개되어 있어도 언제든 바뀐다. **실제로 쓰는 모듈이 있는 것만 적는다.** 필요한 것이 없으면 요청한다([extensions/README.md](../../../../extensions/README.md)).

## 약속

- 아래의 이름은 없어지지 않고, 필드가 저장되는 형식도 바뀌지 않는다. 새 필드, 행동, 화면의 부분은 늘 수 있다.
- 바꾸어야 하면 먼저 이 문서에 바뀔 것과 대신 쓸 것을 적고, 그다음 버전에서 바꾼다.
- 앞 버전이 쓴 자료는 다음 버전이 연다. 새 버전이 쓴 자료를 앞 버전이 여는 것은 약속하지 않는다.
- 소스로 함께 빌드하므로, 플랫폼의 버전은 커밋 하나다. 모듈은 어느 커밋에서 시험했는지 적는다.

[promises.rs](promises.rs)가 아래 목록을 읽어 모두 있는지 확인한다. 함수는 그 시험이 직접 부른다.

## 이름

```
field res.partner.name text
field res.partner.parent_id one res.partner
field res.partner.commercial_id one res.partner
field res.partner.is_customer bool
field res.partner.company_id one res.company
field res.partner.email text
section res.partner main

field sale.order.name text
field sale.order.state text
field sale.order.partner_id one res.partner
field sale.order.commercial_id one res.partner
field sale.order.delivery_partner_id one res.partner
field sale.order.currency_id one res.currency
field sale.order.pricelist_id one product.pricelist
field sale.order.total dec
field sale.order.date date
field sale.order.confirmed_on date
field sale.order.user_id one res.users
field sale.order.company_id one res.company
field sale.order.line_ids many sale.order.line
field sale.order.transfer_ids many stock.transfer
field sale.order.line.product_id one product.product
field sale.order.line.quantity dec
field sale.order.line.unit_price dec
field sale.order.line.discount dec
field sale.order.line.tax_ids many account.tax
action sale.order send
action sale.order confirm
action sale.order cancel
action sale.order reset
section sale.order main
section sale.order more

field stock.transfer.name text
field stock.transfer.kind text
field stock.transfer.state text
field stock.transfer.partner_id one res.partner
field stock.transfer.sale_id one sale.order
field stock.transfer.move_ids many stock.move
field stock.transfer.value_ids many stock.value
field stock.move.done dec
field stock.move.return_of_id one stock.move
field stock.move.counter_account_id one account.account
field stock.location.kind text
field stock.location.company_id one res.company
field stock.value.kind text
field stock.value.amount dec
field stock.value.transfer_id one stock.transfer
field stock.value.entry_id one account.move
field stock.warehouse.company_id one res.company

field product.product.code text
field product.product.company_id one res.company
field product.product.unit_id one uom.uom
field product.product.is_stocked bool
field product.product.tracking text
field account.account.type text
field account.account.company_id one res.company

field job.job.label text
field job.job.state text
field job.job.company_id one res.company
field job.element.label text
field job.element.job_id one job.job
field job.element.is_leaf bool

field res.users.company_id one res.company
field res.users.company_ids many res.company

group base.user
group base.partner_manager
group stock.user
group stock.manager
group account.reader
group sales.own
group sales.all
group sales.manager
```

## 뜻

- `sale.order.state`는 `draft`, `sent`, `confirmed`, `cancelled`다. 확정은 화면에서 누르든 `order::confirm`을 부르든 `state`가 `confirmed`가 되는 것이고, 그때 `.on_change(&["state"], f)`가 같은 거래 안에서 돈다. `f`가 오류를 내면 확정도 출고도 없던 일이 된다.
- `f`가 도는 때 `commercial_id`, `currency_id`, `total`은 확정하려는 주문의 값이다. `total`은 주문 통화이고 세금을 포함한다.
- `cancel`과 `reset`도 `state`를 바꾸므로 같은 자리에서 알 수 있다.
- 주문의 `commercial_id`는 고객의 `commercial_id`를 따른다. 거래처가 다른 회사 아래로 옮겨지면 주문을 고치지 않아도 바뀐다.
- 화면의 행동 `confirm`은 한 건씩만 받는다. 여러 건은 한 거래에서 `order::confirm`을 차례로 부르고, 하나가 거절되면 모두 없던 일이 된다.
- **물건을 쓰고 만들기**([app_stock API](../../app_stock/API.md), [app_valuation API](../../app_valuation/API.md)). 뒤 모듈이 위치와 재고 금액의 `kind`에 더한 종류는 바깥으로 친다. 나간 금액은 `complete::complete`가 돌아오면 바로 `value_ids.amount`에 음수로 있다. `value::give`로 정한 금액은 바뀌지 않고 그대로 재고에 들어간다. `COUNTER`에 적은 계정이 재고의 반대쪽이고, 없으면 거절한다. 한 행동 안의 입출고, 재고 금액, 전표는 함께 되거나 함께 없던 일이 된다. [counter.rs](../../app_valuation/tests/valuation/counter.rs)와 [given.rs](../../app_stock/tests/stock/given.rs)가 확인한다.
- `.no_copy()`인 필드는 "복사"에 따라가지 않는다.
- `related` 필드와 `on_*`는 `sudo`로 돈다. 보이면 안 되는 값에는 `.groups(..)`를 붙인다.

## 함수

| 어디 | 무엇 |
|---|---|
| `mprogram` | `Program { name, modules, demo }`, `.main()`, `standard::MODULES`, `standard::load_demo` |
| `mkernel` | [GUIDE.md](../../mkernel/GUIDE.md)에 있는 것. 시험에서는 `tx.dump()`: 자료 전체를 글로 준다. `Ctx::system()`에서만 되고, 앞뒤가 같으면 번호와 이력까지 바뀐 것이 없다 |
| `mui` | [GUIDE.md](../../mui/GUIDE.md)에 있는 것, `testing::{open, open_in, user, Browser}` |
| `app_base::demo` | `partner(tx, 번호)`, `product(tx, 번호)` |
| `app_sale::order` | `MODEL`, `send`, `confirm`, `cancel`, `reset` |
| `app_stock` | `plan::{Plan, Want, create}`, `transfer::{MODEL, Kind}`, `complete::complete`, `moves::MODEL`, `location::MODEL`, `value::{MODEL, give, stock_of}`, `warehouse::{MODEL, default_warehouse, of_company}`, `check::invariants` |
| `app_valuation` | `COUNTER` |
| `app_sale::check` | `invariants(tx)`: 주문, 출고, 청구가 서로 맞는지. 시험의 끝에 부른다 |

# app_valuation API

재고 금액이 바뀔 때마다 같은 거래 안에서 전기된 전표를 만든다. 그래서 **재고 계정의 잔액은 언제나 `stock.value`의 합이다.** 모델은 없고
`app_stock`과 `app_account`에 더하기만 한다. `app_purchase`가 없어도 된다.

```rust
use app_valuation::{COUNTER, MODULE, OWN, balances, demo};
```

`MODULE`은 `app_stock`과 `app_account` 뒤 아무 데나 둔다. 다른 모듈이 부를 함수는 없다. `app_stock`의 함수로 물건을 움직이면 된다.

## 전표

`stock.value` 한 줄에 전표 하나다. 음수면 차변과 대변이 바뀐다(반품).

| `kind` | 차변 | 대변 | 금액 |
|---|---|---|---|
| `supplier` | 재고 | 미착 정산 | `amount` |
| `customer` | 매출원가 | 재고 | `amount` |
| `loss` | 재고 차이 | 재고 | `amount` |
| 다른 모듈이 더한 종류 | 품목의 `COUNTER` | 재고 | `amount` |
| 모두, `revalue`도 | 매출원가 | 재고 | `correction` |

- 계정은 `app_account::category::account_for`가 상품의 분류에서 찾는다. 없으면 입출고가 거절되고 어느 분류에 무엇이 없는지 말한다.
- **상대 계정을 다른 모듈이 정하기.** `stock.move`의 `COUNTER`(`counter_account_id`)에 계정을 적으면 `kind`와 상관없이 그 계정이 재고의 반대쪽이다.
  `Want::set`에 `COUNTER => 계정`으로 넣는다. 반품과 나머지에도 따라간다. 화면에서는 고칠 수 없다. 상품 분류의 재고 계정은 거절된다.
  쓰는 쪽과 만드는 쪽에 같은 계정을 적고 만든 쪽의 금액을 쓴 금액으로 정하면([app_stock](../app_stock/API.md)의 `value::give`) 그 계정에 남는 것이 없다.
- 다른 모듈이 더한 종류인데 `COUNTER`가 없으면 완료가 거절된다. 말없이 매출원가가 되지 않는다. 이 모듈을 켜기 전의 것만 매출원가로 적는다.
- 날짜는 `stock.value.date`다. 마감된 기간이면 열린 첫날이다.
- 줄의 거래처는 입출고의 거래처다. 미착 정산을 거래처별로 볼 수 있다.
- 전표에 무엇을 더 적을 모듈은 전표 줄의 `on_create`가 아니라 **`stock.value`의 `.on_change(&["entry_id"], f)`**에 건다. `on_create`는 전표가
  `stock.value`에 이어지기 전에 돌아서 어느 입출고의 것인지 아직 모른다. [app_job](../app_job/API.md)이 그렇게 한다.
- 0원이면 전표가 없다. `is_stocked`가 꺼진 물품은 `stock.value`가 없으므로 전표도 없다.
- 반품의 전표는 `takes_back`이라서 그 사이에 보관한 계정에도 적는다. 새 입고와 출고는 보관한 계정이면 거절된다.
- 저절로 생긴 전표는 초안으로 되돌리거나 역분개할 수 없다. 반품이나 실사로 재고를 고친다.
- 상품의 분류를 바꾸거나 분류의 재고 계정, 상위 분류를 바꾸면 남은 금액을 새 계정으로 옮기는 전표가 생긴다.
- **처음 켤 때** 전표가 없는 `stock.value`를 회사마다 전표 하나로 적는다. 앞선 회계연도의 비용은 이월이익잉여금으로 간다. 서버가 시작할 때마다
  보므로 이 모듈 없이 쓰던 기간도 다시 켜면 채워진다. 계정은 지금 분류에 적힌 것을 쓴다. 이 전표와 계정을 옮기는 전표는
  `is_automatic`이라서 1조가 넘어도 된다.

## 더한 필드

| 모델 | 필드 |
|---|---|
| `stock.value` | `entry_id` 전표(`account.reader`). `account.reader`도 `stock.value`를 읽는다 |
| `stock.move` | `counter_account_id`(`COUNTER`) 상대 계정(`account.reader`) |
| `account.move` | `is_stock_entry`(`OWN`), `stock_value_ids` |
| `account.move.line` | `stock_product_id` 재고 계정 줄의 상품 |
| `product.category` | `stock_worth` 하위 분류까지의 재고 금액(지금 회사) |

`balances(tx, product, company) -> Res<BTreeMap<i64, Dec>>`는 장부에 적힌 상품의 재고 금액을 계정마다 준다.

## 화면

- 입출고 폼에 `value_ids` 표 "재고 금액과 전표", 전표 폼에 `stock_value_ids` 표, 재고 금액 내역 목록에 전표 열, 분류의 `accounts` 묶음에
  재고 금액을 더한다.

## 써 보기용 자료

`demo::load(tx)`는 아래 두 모듈의 것을 먼저 부르고, 시작 재고의 재고 차이를 이월이익잉여금으로 옮기는 전표를 넣는다. 나머지 전표는 입출고에서
저절로 생긴다.

# app_base API

사용자, 회사, 통화, 국가, 거래처, 단위, 상품, 가격이다. 다른 모듈은 모두 이 크레이트 위에 짓는다.

```rust
use app_base::{company, country, currency, demo, partner, pricelist, product, unit, user, vendor};
use app_base::{MODULE, PARTNER_MANAGER, PRODUCT_MANAGER, SYSTEM, USER};
```

`MODULE`은 모듈 목록의 맨 앞에 둔다. 아래 함수는 모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해 적음). `company`를 쓰는
함수는 `tx.company()`, 곧 지금 일하는 회사를 기준으로 한다. 가격, 환율, 단위, 주소 함수는 안에서 `sudo`로 읽으므로 사용자가
규칙이나 다른 담당자의 연락처를 볼 수 없어도 답을 준다.

## 권한

| 그룹 | 하는 일 |
|---|---|
| `USER` `base.user` | 이 크레이트의 업무 모델을 읽는다. 원가와 매입 단가는 빼고. 새 사용자의 기본 그룹 |
| `COST` `base.cost` | 상품의 `cost`, 공급처 가격, 원가에서 시작하는 가격 규칙을 본다. `PRODUCT_MANAGER`, 영업 관리, 구매, 장부 조회가 포함한다 |
| `PARTNER_MANAGER` `base.partner_manager` | 거래처와 태그를 만들고 고치고 지운다 |
| `PRODUCT_MANAGER` `base.product_manager` | 상품, 분류, 속성, 단위, 가격표, 공급처 가격을 만들고 고치고 지운다 |
| `SYSTEM` `base.system` | 관리 창구에서만: 회사와 그 주소, 사용자, 통화, 환율, 국가, 번호, 권한. 거래처, 상품, 가격은 고치지 못한다 |

- 모듈의 관리자 그룹은 필요한 것을 포함하게 만든다: `b.group("sale.manager", "판매 관리", &["sale.user", PARTNER_MANAGER])`.
- 첫 관리자를 모듈의 그룹에 넣는 일은 모듈의 seed에서 한다. 이름 있는 함수를 넘긴다.

```rust
fn seed(tx: &mut Tx) -> Res<()> { tx.seed_once("sale.admin", admin) }
fn admin(tx: &mut Tx) -> Res<()> { user::give_admin(tx, &["sale.manager"]) }
```

- `user::add_groups(user, &[코드])`는 가진 그룹에 더한다. `user::members(코드) -> Res<Vec<i64>>`는 그 그룹의 사용 중인
  사람이다. 다른 그룹을 거쳐 속한 사람도 들어 있다.

## 화면의 자리

레일의 단계는 이 크레이트가 모두 정한다: `crm` 기회, `sale` 판매, `purchase` 구매, `stock` 창고, `account` 장부, `base` 기준
정보. 관리 창구의 단계는 `base.users` 사용자와 권한, `base.people` 사원 계정과 동기화, `base.company` 회사다. 다른 모듈은 `s.stage(..)`를 부르지 않고 목록에 `.stage("sale")`만 적는다. 목록이 없는 단계는 보이지 않는다.

기준 정보는 목록이 많아서 묶어 둔다: `base.partners` 거래처와 태그, `base.products` 상품과 단위, `base.prices` 가격과 환율.
어울리는 묶음이 있으면 `.stage("base.products")`처럼 적고, 없으면 자기 묶음을
만든다: `s.stage_group("base", "account.setup", "회계 설정")`. 매일 여는 목록은 `base`가 아니라 그 업무의 단계에 둔다.

화면을 고칠 때 쓰는 이름은 이렇다. 섹션과 줄 목록의 이름이다.

| 폼 | 이름 |
|---|---|
| `partner::MODEL` | `main`, `contact`, `address`, `business`(최상위만), `terms`(최상위만), `child_ids`, `more` |
| `product::MODEL` | `main`, `price`, `vendor_price_ids`, `more` |
| `product::TEMPLATE` | `main`, `option_ids`, `exclusion_ids`, `variant_ids`, `vendor_price_ids`, `more` |
| `product::CATEGORY` | `main`, `child_ids` |
| `pricelist::MODEL` | `main`, `rule_ids` |
| `vendor::MODEL` | `main`, `price` |
| `company::MODEL` | `main`, `later`(저장하기 전의 안내), `business`(저장한 뒤), `address`(저장한 뒤), `rules` 업무 기준 |
| `user::MODEL` | `main`, `rights`(관리 창구만) |

회사 폼은 관리 창구에만 있으므로 모듈의 `admin`에서 고친다. 회사의 `rules`는 견적 유효 기간, 발주 승인 한도처럼 모듈이 정하는 회사의 기준이 모이는 자리다.
거래처의 `terms`는 결제 조건, 여신 한도처럼 모듈이 거래처에 더하는 것의 자리다.

```rust
s.change_form(partner::MODEL, |form| {
    form.change_section("terms", |terms| terms.fields(&["payment_term_id"]))
});
```

첫 화면에는 할 일이 있을 때만, 그 일을 할 수 있는 사람에게만 나오는 칸이 있다: 관리 창구에
`base.company` 회사의 사업자 정보, `base.users` 함께 일할 사람. 업무 창구에 `base.partners` 첫 거래처, `base.products` 첫 상품,
`base.rates` 이레 넘게 적지 않은 환율.

## 거래처 `partner::MODEL` = `res.partner`

회사, 개인, 그 아래의 담당자와 주소가 모두 한 모델이다. 표시 이름은 `label`("구름다리출판, 한모의")이다.

| 필드 | 뜻 |
|---|---|
| `name`, `label` | 이름, 표시 이름(계산, 저장) |
| `type` | `company`, `person`은 혼자 서고 `contact`, `invoice`, `delivery`, `other`는 `parent_id`가 있어야 한다. `parent_id`를 정하면 `contact`가 된다 |
| `parent_id`, `child_ids` | 소속 |
| `commercial_id` | 거래 주체. 화면에서는 "대표 거래처". 맨 위의 거래처이고, 맨 위에서는 자기 자신이다. 저장된다 |
| `code` | `base.partner` 번호 `C…`. 맨 위의 거래처에만 붙는다 |
| `business_number` | 사업자등록번호. 한국이면 검증하고 `000-00-00000`으로 맞춘다. 아래 거래처는 소속 회사를 따른다 |
| `number_digits`, `has_same_number` | 검색용 숫자, 같은 번호가 있다는 경고 |
| `representative`, `business_type`, `business_item` | 대표자, 업태, 종목 |
| `email`, `phone`, `mobile`, `website`, `position`, `note` | |
| `country_id`, `zip`, `state_id`, `city`, `street`, `street2`, `address` | 주소. `address`는 나라의 순서로 적은 한 줄(계산). 담당자의 주소는 소속 회사를 따른다. 주소 없는 다른 회사로 옮기면 앞 회사의 주소는 사라진다(`address_from_id`) |
| `is_customer`, `is_vendor` | 고객, 공급처. 문서를 확정할 때 거래 주체에 켜 준다 |
| `user_id` | 우리 담당자 |
| `pricelist_id` | 가격표. 아래 거래처는 소속 회사를 따른다 |
| `company_id` | 비면 모든 회사가 함께 쓴다 |
| `tag_ids`, `active` | 보관하면 그 아래도 모두 보관된다. 되살릴 때는 그 거래처만 되살리고 알려 준다 |

- `partner::address_for(partner, "invoice" | "delivery" | "contact") -> Res<i64>`: 문서가 쓸 주소의 거래처. 그 거래처와
  아래에서 찾고, 없으면 한 단계씩 올라간다. 끝까지 없으면 담당자가 아니라 처음의 거래처를 그대로 쓴다. 청구지나 배송지를
  골랐는데 다른 종류를 찾으면 그 위의 회사다.
- `partner::may_buy()`, `partner::may_deliver()`: 폼의 `when`에 쓰는 조건. 공급처이기만 한 거래처에는 판매에 관한 것을, 고객이기만 한
  거래처에는 구매에 관한 것을 보이지 않는다. 둘 다 표시하지 않은 거래처에는 모두 보인다.
- `partner::number::parse(글) -> Option<String>`, `partner::number::check_digit(&[u32]) -> Option<u32>`: 사업자등록번호.
- **채권, 채무, 여신, 수금, 대금 맞춤은 `commercial_id`로 모은다.** 문서에는 고른 거래처와 거래 주체를 함께 저장한다.
- 문서가 거래처를 가리키는 필드는 필수가 아니면 `.on_delete_restrict()`를 붙인다. 필수가 아닌 연결은 기본이 비우기여서, 쓰인
  거래처가 지워지면 문서에서 사라진다. 지울 수 없는 거래처는 보관한다.
- 아래 거래처가 소속 회사와 같아야 하는 필드를 더할 때는 `pricelist_id`처럼 `parent_id`의 값을 따라가는 저장된 계산으로 한다.

## 회사 `company::MODEL` = `res.company`

`currency_id`(필수, 장부의 통화), `partner_id`(필수, 저절로 생긴다). 사업자 정보, 주소, 연락처는 그 거래처의 것이고 회사에서도
같은 이름으로 읽고 쓴다: `business_number`, `representative`, `business_type`, `business_item`, `country_id`, `zip`,
`state_id`, `city`, `street`, `street2`, `phone`, `email`, `website`, `address`.

- `company::of_partner(partner) -> Res<Option<i64>>`: 이 거래처가 우리 회사 가운데 하나이면 그 회사. 회사 사이의 거래를 알아볼 때.
- 종이에 찍히는 회사의 글(사업자등록번호, 대표자, 주소, 전화)은 `company::letterhead`가 만들고 `s.letterhead(..)`로 알린다.
- 환율이 있는 회사의 통화는 바꿀 수 없다. **회계는 전표가 있는 회사의 `currency_id`도 막는다.**

## 통화 `currency::MODEL` = `res.currency`

`name`(코드), `full_name`, `symbol`, `rounding`(반올림 단위), `quote_units`, `active`, `rate_ids`, `rate_text`. 21개 통화가
있고 처음에는 원만 켜져 있다. 회사의 통화가 되면 저절로 켜진다.

환율 `res.currency.rate`는 "100엔 = 920.55원"처럼 적는다: `currency_id`, `date`, `units`, `value`, `company_id`. 회사마다 따로다. `SYSTEM`이 고치고, 다른 모듈은 `RATES`를 `extend`해서 권한을 준다(`app_account`가 회계에게 준다). 목록은 `list/res.currency.rate`다.

| 함수 | 뜻 |
|---|---|
| `of_company() -> Res<i64>` | 장부의 통화 |
| `step(currency) -> Res<Dec>` | 반올림 단위. `mcalc`의 `step` |
| `convert(amount, from, to, date) -> Res<Dec>` | 바꾸고 `to`의 단위로 반올림 |
| `convert_all(&amounts, from, to, date) -> Res<Vec<Dec>>` | 한 문서의 금액들. 바꾼 합계와 합이 맞는다 |
| `rate(currency, date) -> Res<Rate>` | `Rate { units, value, date }`. 문서에 환율을 적어 둘 때 |
| `relative(currency, date, scale) -> Res<Dec>` | 회사 통화 `scale` 단위에 해당하는 금액. `mcalc::price`, `mcalc::vendor`의 `rate` |
| `default_currency` | 통화 필드의 기본값: `.default_with(currency::default_currency)` |

- 환율은 거래일 **그날까지의** 마지막 것이다. 그날 적은 환율은 그날부터 쓴다. 없으면 가장 이른 것이다. 하나도 없으면 1로 치지 않고 `Invalid`로 알린다.
- 금액 필드는 `money("합계", "currency_id")`로 만든다. **통화가 다른 금액은 더하지 않는다.** 더하려면 회사 통화로 바꾼 값을
  따로 저장한다.

## 숫자의 한도 `limit`

한 레코드의 숫자는 1,000,000,000,000(1조)보다 작다. 합계는 10¹⁵ 이상이 될 수 없으므로, 큰 레코드 몇 개가 모두의 화면과 보고서를 막지 않게 한다.
사람이 적는 숫자나 문서의 합계가 다른 사람의 화면에서 더해지는 모델은 `.constraint(..)`에서 이것을 부른다.

| 함수 | 뜻 |
|---|---|
| `check(model, id, &[(필드, 라벨)]) -> Res<()>` | 사람이 적은 숫자. 오류가 라벨을 말하므로 그 입력 칸에 나온다 |
| `check_sums(model, id, &[필드]) -> Res<()>` | 문서와 줄의 금액. 회사 통화로 바꾼 필드도 함께 본다 |
| `is_large(숫자) -> Res<bool>` | 다른 말로 거절할 때 |

이 크레이트에서는 상품의 판매가, 원가, 무게, 부피, 옵션의 추가 금액, 공급처 가격, 가격 규칙, 환율이 지킨다.

## 국가 `country::MODEL` = `res.country`, `country::STATES` = `res.country.state`

`country::by_code("KR") -> Res<Option<i64>>`, `country::KOREA`. 26개 국가와 한국의 17개 시·도가 있다.

## 단위 `unit::MODEL` = `uom.uom`

`name`, `root_id`(기준 단위. 비면 자신이 기준), `size`, `per`("`per` 이 단위 = `size` 기준 단위"), `step`(반올림 단위),
`active`, `summary`. 환산은 만든 뒤에 바꿀 수 없다.

| 함수 | 뜻 |
|---|---|
| `of(unit) -> Res<mcalc::unit::Unit>` | `mcalc`에 줄 단위 |
| `step(unit) -> Res<Dec>` | 반올림 단위 |
| `convert(quantity, from, to, Round) -> Res<Dec>` | 바꾸고 `to`의 단위로 반올림. 기준이 다르면 `Invalid` |
| `convert_price(price, from, to) -> Res<Dec>` | 단위 하나의 가격을 바꾼다 |
| `is_same_kind(first, second) -> Res<bool>` | 서로 바꿀 수 있는지 |
| `like("product_id.unit_id") -> Domain` | 단위 필드의 `.limit_to(..)`. 상품 단위로 바꿀 수 있는 단위만 고르게 한다 |

문서의 줄에는 고른 단위와 수량을 그대로 저장하고, 재고와 원가를 셀 때 상품 단위로 바꾼다.

## 상품 `product::MODEL` = `product.product`

**문서와 재고는 언제나 `product.product`를 가리킨다.** 공통 정보 `product::TEMPLATE` = `product.template`의 필드는 상품에서
그대로 읽고 쓴다(`delegate`). 옵션이 없는 상품은 둘이 하나씩이고, 상품만 만들면 공통 정보도 생긴다.

| 공통 정보의 필드 | 뜻 |
|---|---|
| `name`, `sale_text`, `note` | 이름, 견적서에 적을 설명, 내부 메모 |
| `type` | `goods` 물품, `service` 서비스 |
| `is_stocked` | 남은 수량을 센다. 서비스는 언제나 꺼져 있다 |
| `category_id`, `unit_id` | 분류, 재고와 원가의 단위. 둘 다 필수. 폼에서 종류를 바꾸면 손대지 않은 기본 분류도 '상품'과 '서비스' 사이에서 따라간다. 매출 계정이 분류에서 오기 때문이다 |
| `list_price` | 판매가. 회사 통화, 단위 하나, 세금 제외 |
| `can_sell`, `can_buy`, `company_id`, `active` | |
| `variant_ids`, `variant_count`, `option_ids`, `exclusion_ids`, `vendor_price_ids` | |

| 상품의 필드 | 뜻 |
|---|---|
| `template_id` | 공통 정보 |
| `label` | "[PEN-GEL-BK-05] 젤 볼펜 (검정, 0.5mm)". 저장된다. 문서 줄의 기본 설명 |
| `full_name` | 코드가 없는 이름 "젤 볼펜 (검정, 0.5mm)". 저장된다. 코드 열이 따로 있는 목록에 쓴다 |
| `code`, `barcode` | 코드는 `base.product` 번호 `P…`가 붙고 겹쳐도 된다. 바코드는 겹칠 수 없다 |
| `option_ids`, `option_text` | 이 상품의 옵션 |
| `cost` | 원가. 회사 통화, 단위 하나. **재고 평가가 이 필드에 쓴다**(`tx.sudo`). 회사별 원가는 없다 |
| `price_extra`, `price` | 옵션 추가 금액, `list_price`에 더한 값 |
| `weight`, `volume`, `active` | kg, ㎥ |

분류 `product::CATEGORY` = `product.category`: `name`, `parent_id`, `child_ids`, `full_name`. 원가 방법과 계정 과목은 여기에
필드로 더한다. `product::category_path(category) -> Res<Vec<i64>>`는 자신부터 맨 위까지다.

옵션: 속성(`product.attribute`)에 값(`product.attribute.value`)이 있고, 상품이 고른 값이 `product::OPTION` = `product.option`이다.
속성의 `choices`는 값의 이름을 한 줄로 보여 준다. `makes_variants`가 켜진 속성은 조합마다 상품을 만든다. 꺼진 속성은 주문할 때 고른다.

- `product::choices(product) -> Res<Vec<i64>>`: 주문할 때 고를 옵션. 비어 있지 않으면 주문 줄에
  `many2many("옵션", product::OPTION)`을 두고 `pricelist::Want::options`로 넘긴다.
- `product::extra_of(product, &options) -> Res<Dec>`: 그 옵션의 추가 금액. 상품에 없는 옵션이나 한 속성의 옵션 둘은 거절한다.
- `product::item(product, &options, scale) -> Res<mcalc::price::Item>`: 가격 규칙에 줄 상품. 보통은 `pricelist::price`면 된다.
- 옵션을 고치면 상품이 저절로 생기고, 필요 없어진 상품은 쓰인 적이 없으면 지워지고 있으면 보관된다. **상품을 가리키는
  필드가 필수가 아니면 `.on_delete_restrict()`를 붙인다**(필수이면 기본이다). 그래야 쓰인 상품으로 여긴다.
- hook은 저장할 때마다 돈다. 한 hook이나 seed 안에서 공통 정보와 옵션을 만들고 바로 그 상품을 쓰려면 만드는 부분을
  `tx.attempt(|tx| ..)`로 감싼다.
- **재고는 입출고가 있는 상품의 `unit_id`, `type`, `is_stocked` 변경을 막는다.** 여기서는 화면에 경고만 한다.

## 판매 가격 `pricelist::MODEL` = `product.pricelist`

`name`, `currency_id`, `country_ids`, `sequence`, `company_id`, `active`, `rule_ids`. 규칙의 뜻은 `mcalc/API.md`의 `price`에 있다.

```rust
let list = pricelist::for_partner(tx, partner)?;                // 거래처의 것, 나라의 것, 모두의 것 순서. Option<i64>
let want = pricelist::Want { product, quantity, unit, date, options: Vec::new() };
let found = pricelist::price(tx, list, &want)?;                 // mcalc::price::Price { price, full_price, discount, rule }
let currency = pricelist::currency_of(tx, list)?;               // 가격의 통화. 문서의 통화도 이것으로 한다
```

- `price`는 `unit` 하나의 가격이고 통화의 단위로 반올림하지 않는다. 반올림은 줄 금액에서 `mcalc::tax`가 한다.
- 할인을 따로 보이려면 단가에 `full_price`, 할인율에 `discount`를 쓴다. 할인율은 반올림한 값이므로 금액은 `price`로 계산한다.
- 할인은 어디서나 `할인(%)`이라고 적는다.
- 문서 줄의 단가는 `.stored().editable()` 계산으로 만들고, 다시 계산할 때를 의존 경로에, 나머지를 `reads`에 적는다.

```rust
.field("unit_price", decimal("단가")
    .compute(unit_price, &["product_id", "quantity", "unit_id", "order_id.pricelist_id"])
    .reads(pricelist::READS).stored().editable())
```

`READS`는 `currency`, `unit`, `pricelist`, `vendor`에 있다. 문서 자신의 필드는 들어 있지 않으므로 필요하면
`.reads(&["order_id.date"])`를 하나 더 적는다. 부를 때마다 더해진다. 어떤
목록이 왜 그 가격인지는 보고서 `report/base.price_check`가 보여 준다. 거기로 가는 링크에는 `?product=<id>&quantity=<수량>`을 붙인다.

가격표의 행동 `add_rule`(규칙 추가)은 `product`, `category`, `price`, `percent`, `start`, `end`, `quantity`를 받는다. 고정가와
할인율 가운데 하나만 적는다. `rules`(규칙 고치기)는 그 가격표의 규칙 목록을 연다.

## 매입 가격 `vendor::MODEL` = `product.supplierinfo`

`partner_id`, `template_id`, `product_id`(비면 모든 옵션), `vendor_code`, `vendor_name`, `unit_id`, `min_quantity`,
`currency_id`, `price`, `discount`, `start`, `end`, `delay_days`, `sequence`, `company_id`. `delay_days`는 0부터 3650까지다.

`partner_id`는 회사나 개인이다(`parent_id`가 빈 거래처). 담당자나 주소만 알 때에는 그 `commercial_id`를 적는다. 공급처가 다른 회사
아래로 들어가면 가격도 그 회사로 옮겨진다.

```rust
let want = vendor::Want { vendor: Some(partner), product, quantity, unit, date };   // vendor: None이면 살 곳을 고른다
let found: Option<vendor::VendorPrice> = vendor::choose(tx, &want)?;
// VendorPrice { id, vendor, currency, price, discount, delay_days, vendor_code, vendor_name }
```

`price`는 `want.unit` 하나의 할인 전 가격이고 통화는 `currency`다. 발주서의 통화가 다르면 `currency::convert`로 바꾼다. 맞는
가격이 없으면 `None`이다. 보충 규칙의 납기에는 `delay_days`를 쓴다.

## 사용자 `user::MODEL` = `res.users`

kernel의 필드에 `email`, `phone`이 더해진다. 비밀번호는 행동 `change_password`(본인), `reset_password`(관리자)로 바꾼다.
화면이 확인하고 해시한 값만 온다. 사용 중인 시스템 관리자가 적어도 한 명 있어야 한다.

처음 시작하면 `base.admin`(로그인 `admin`)이 **비밀번호 없이** 있고 로그인할 수 없다. 첫 비밀번호와 잊었을 때의 새 비밀번호는
실행 프로그램이 정한다(`crates/mprogram/src/first_start.rs`). 다른 곳에서는 비밀번호를 쓰지 않는다.

비밀번호를 바꾸거나, 보관하거나, 그룹을 빼면 그 사람의 다음 요청부터 곧바로 듣는다.

`has_password`는 비밀번호가 있는지만 알린다. 없으면 폼이 그렇다고 말하고 정하는 단추를 준다.

그룹 `res.groups`는 `note`(하는 일), `people`(든 사람), `access_ids`(허용하는 일)를 보여 준다. 모듈은 자기 그룹이 무엇을 하는지
seed에서 적는다. 관리자가 고친 글은 그대로 남는다. 사용자에게 그룹을 줄 때 이 글이 이름 옆에 보인다.

```rust
user::explain_groups(tx, &[(USER, "송장, 전표, 수금과 지급을 적고 전기합니다.")])?;
```

접근 권한 `ir.access`의 목록은 모델과 그룹을 말로 보여 준다: `what`은 모델의 이름, `who`는 그룹이나 "모두에게 거는 제한", `acts`는 허용하는
일이다. 번호 규칙 `ir.sequence`는 `sample`에 다음 문서의 번호를 보여 준다.

## seed 이름

`tx.xid("..")`로 찾는다. 지울 수 없다.

- `base.company`, `base.admin`, `base.pricelist`("기본 가격표", 규칙 없음)
- `base.currency/<코드>`, `base.country/<코드>`, `base.state/KR-<번호>`(KR-11 서울 …)
- `base.category/goods`, `base.category/service`
- `base.unit/` 뒤에 `piece`, `pair`, `dozen`, `set`, `box`, `roll`, `sheet`, `ream`, `kg`, `g`, `t`, `m`, `cm`, `mm`, `m2`,
  `l`, `ml`, `hour`, `minute`, `day`, `month`, `time`
- 번호: `base.partner`, `base.product`

## 체험 자료

`demo::load(tx)`는 새 설치에 한 번만 자료를 넣는다. 저절로 불리지 않는다. 실행 프로그램이 선택 사항으로 부른다. 회사는 가상의
사무용품 회사 "모의상사 주식회사"이고 사람, 회사, 번호, 주소가 모두 지어낸 것이다. 사업자등록번호는 존재하지 않는 세무서
000, 전화는 국번 0000, 메일은 `.example`이다. 모듈의 자료도 같은 규칙을 지킨다.

```rust
pub fn load(tx: &mut Tx) -> Res<()> { app_base::demo::load(tx)?; tx.seed_once("sale.demo", build) }
```

- `demo::partner(코드)`: 고객 `DC01`~`DC10`(DC10은 개인. 해외 고객 `DC11`은 `app_sale`이 더한다), 국내 공급처 `DV01`~`DV03`, 해외 공급처 `DV04` 미국, `DV05` 중국, `DV06` 일본
- `demo::product(코드)`: 복사지 `PAP-A4-75` `PAP-A4-80` `PAP-A3-75`, 젤 볼펜 `PEN-GEL-{BK,BL,RD}-{05,07}`(RD-07 없음), 쇼핑백
  `PCK-BAG-{S,M,L}`(인쇄를 주문할 때 고른다), 상자 `PCK-BX-{S,M,L}`, 기기 `DEV-LM` `DEV-LA` `DEV-PC` `DEV-CAL`, 서비스 `SVC-DLV`
  `SVC-PRT` 등 모두 37개
- `demo::user(로그인)`: `director` 나대표, `sales` 김영업, `purchase` 이구매, `stock` 박창고, `account` 최회계. 모듈이
  `user::add_groups`로 자기 그룹을 더하고, 필요하면 사람을 더한다(`app_crm`의 `sales2`, `manager`). 여기서는 비밀번호가 없다. 실행
  프로그램이 `--demo`로 처음 시작할 때 관리자의 첫 비밀번호를 모두에게 준다. 누가 무엇을 하는지는 `crates/madang/README.md`에 있다
- 환율은 USD, JPY, CNY가 60일, 30일, 7일 전에 하나씩 있다. 그보다 이른 거래에는 가장 이른 환율을 쓴다

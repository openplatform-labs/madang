# mcalc API

판매, 구매, 재고, 회계가 함께 쓰는 계산이다. 모두 순수 함수이고 입력과 출력은 평범한 구조체다. 레코드를 읽거나 쓰는 일은 부르는 쪽이 한다.

- 계산은 분수로 정확하게 하고 정해진 자리에서만 반올림한다. 따로 말이 없으면 절반은 0에서 먼 쪽으로 간다.
- `step`은 통화의 최소 단위다: 원 1, 달러 0.01. 비율은 모두 퍼센트다: 10 = 10%.
- 환율 `rate`는 회사 통화 1단위에 해당하는 그 통화의 금액이다. 회사 통화는 1이다.
- 잘못된 입력은 `Invalid`, 너무 큰 수는 `Overflow`다.

## tax

```rust
pub struct Tax { id, sequence: i64, amount: TaxAmount, price_included, affects_next, affected: bool }
pub enum TaxAmount { Percent(Dec), Division(Dec), Fixed(Dec), Group(Vec<Tax>) }
pub struct Line { unit_price, quantity, discount: Dec, taxes: Vec<Tax> }
pub enum Rounding { PerLine, PerDocument }
pub fn compute(lines: &[Line], rounding: Rounding, step: Dec) -> Res<Document>

pub struct Document { untaxed, tax, total: Dec, taxes: Vec<TaxShare>, lines: Vec<LineAmounts> }   // taxes는 id 순서
pub struct LineAmounts { untaxed, tax, total: Dec, taxes: Vec<TaxShare> }                         // taxes는 적용 순서
pub struct TaxShare { tax: i64, base, amount: Dec }
Document::of(lines: Vec<LineAmounts>) -> Res<Document>;  LineAmounts::neg(&self) -> Res<LineAmounts>

pub struct Part { taxes: Vec<Tax>, amounts: LineAmounts }
pub fn split(lines: &[Line], document: &Document, total: Dec, step: Dec) -> Res<Vec<Part>>

pub fn price_of(line: &Line, step: Dec) -> Res<Dec>
pub fn part_of(line: &Line, amount: Dec, step: Dec) -> Res<Line>
pub fn counts_pieces(taxes: &[Tax]) -> bool
```

금액으로 나누는 줄: `price_of`는 세금을 더하거나 빼기 전의 줄 금액이다. `part_of`는 그 가운데 `amount`만큼인 줄이다. 전부이면 적힌 그대로이고, 일부이면 수량 1(음수이면 −1)이다.
`counts_pieces`는 세금 가운데 `Fixed`가 있는지다. 그런 줄은 금액으로 나눌 수 없다.

세금 하나의 뜻:

- `Percent(r)`은 과세표준의 r%, `Division(r)`은 세금을 더한 금액의 r%, `Fixed(a)`는 수량 1마다 a다. 단가가 음수이면 `Fixed`도 부호가 바뀐다.
- 과세표준(`base`) = 라인의 `untaxed` + 앞선 세금 가운데 `affects_next`인 것(이 세금이 `affected`일 때). 순서는 `(sequence, id)`이고, 그룹의 세금은 그룹 자리에 펼쳐진다.
- `price_included`인 세금은 단가에 들어 있다. 그래서 `untaxed` = 할인한 금액 − 포함 세금이다.
- 원천징수처럼 빼는 세금은 음수 세율로 쓴다.

항상 성립하는 것:

- `total = untaxed + tax`이고, 문서의 모든 금액은 라인 금액의 합이다. 라인 금액을 그대로 화면에 보이고 그대로 분개에 쓴다.
- `PerDocument`에서는 세금마다 합계를 한 번 반올림하고, 라인마다 세금은 그 합계에 맞게 올리거나 내린다. 정확한 값에서 한 단위 이상 벗어나지 않고, 이미 단위에 맞는 금액은 바뀌지 않는다.
- 세금이 모두 단가에 들어 있으면 라인의 `total`(고객이 본 금액)과 그 합계를, 아니면 `untaxed`와 그 합계를 같은 방법으로 지킨다. 나머지 하나는 세금을 더하거나 빼서 나온다.
- 라인 순서를 바꿔도 문서의 `untaxed`, `tax`, `total`은 같다. 수량의 부호를 모두 바꾸면 금액의 부호만 바뀐다(환불).

세금은 언제나 위의 뜻대로 `과세표준 × 세율`이다. 그래서 다음 드문 설정에서는 `docs/analysis/account.md` 4.1의 절차와 금액이 다르다.

- 단가에 든 비율 세금 여럿이 서로의 과세표준에 다르게 들어갈 때: `affects_next`나 `affected`가 섞여 있거나 비율과 나눗셈을 함께 쓸 때다.
- 별도 세금이 그 뒤에 오는, 단가에 든 세금의 과세표준에 들어갈 때.
- `PerLine`에서 한 라인의 단가에 세금이 둘 이상 들어 있을 때. 포함 세금은 반올림하기 전 금액으로 함께 푼다. 한 단위쯤 다르다.

`Invalid`: 그룹 안의 그룹, 한 라인에 같은 세금 두 번, 포함 세금의 합이 −100%, 나란한 나눗셈 세율의 합이 100%.

문서 할인과 선급금은 `split`을 쓴다. 금액을 세금 구성별로 나누며, 부분의 합은 `total`과 정확히 같다. 결과는 확정 금액이므로 저장해 두고 쓴다. `untaxed`에서 세금을 다시 계산하면 한 단위가 달라질 수 있다.

```rust
let order = compute(&lines, rounding, step)?;
let parts = split(&lines, &order, money::percent_of(order.total, dec30, step)?, step)?;   // 30%
// 선급금 송장: Document::of(부분들의 amounts)
// 할인한 주문, 또는 최종 송장: Document::of(order.lines에 부분들의 amounts.neg()를 이은 것)
```

## money, share

```rust
pub fn money::round(amount, step: Dec) -> Res<Dec>;  percent_of(amount, percent, step) -> Res<Dec>
pub fn money::convert(amount, from_rate, to_rate, step: Dec) -> Res<Dec>      // step은 받는 통화의 것
pub fn money::convert_all(amounts: &[Dec], from_rate, to_rate, step: Dec) -> Res<Vec<Dec>>
pub fn money::digits(step: Dec) -> usize                                      // 표시할 소수 자릿수: 0.05 → 2, 1 → 0
pub fn share::allocate(total: Dec, weights: &[Dec], step: Dec) -> Res<Vec<Dec>>
```

외화 전표는 `convert_all`로 모든 라인을 한 번에 환산한다. 차변은 양수, 대변은 음수로 넣는다. 결과의 합은 합계를 환산한 금액과 같으므로 합이 0인 전표는 환산한 뒤에도 0이다. 각 금액은 자기 환산액을 올리거나 내린 값이라 부호가 바뀌지 않는다.

`allocate`는 금액 하나를 가중치에 비례해 나눈다. 결과는 `weights`와 같은 순서이고, 합이 `total`과 정확히 같으며, 어느 몫도 정확한 비율에서 한 단위 이상 벗어나지 않는다. 음수 가중치는 빼는 몫이다: 8을 100 : −20으로 나누면 10과 −2다. 가중치가 모두 0이면 똑같이 나눈다.
`Invalid`: `total`이 `step`의 배수가 아닐 때, 양수와 음수 가중치의 합이 0일 때.

## terms

```rust
pub struct Term { portion: Portion, due: Due }
pub enum Portion { Percent(Dec), Fixed(Dec) }
pub enum Due { Days(i32), MonthEnd(i32), NextMonthEnd(i32), DayOfNextMonth { days: i32, day: u32 } }
Due::date(&self, from: Date) -> Res<Date>
pub fn check(terms: &[Term]) -> Res<()>          // 저장할 때. 비율의 합은 100이어야 한다
pub fn installments(terms, total: Dec, from: Date, step: Dec) -> Res<Vec<Installment>>    // { due, amount }
```

마지막 줄이 나머지를 모두 받으므로 합은 `total`과 같다. 어느 줄도 남은 금액보다 많이 받지 않아서 금액이 0인 줄이 생길 수 있다. 환불은 `total`이 음수다.
월말 마감 뒤 익월 10일은 `DayOfNextMonth { days: 0, day: 10 }`, 익월 말일은 `NextMonthEnd(0)`이다.

## unit

```rust
pub struct Unit { id, root: i64, size, per: Dec }      // 이 단위 per개 = 뿌리 단위 size개
pub fn convert(quantity: Dec, from: &Unit, to: &Unit, step: Dec, mode: Round) -> Res<Dec>
pub fn convert_price(price: Dec, from: &Unit, to: &Unit) -> Res<Dec>              // 단위 하나의 가격. 소수 6자리
pub fn whole_packs(quantity: Dec, unit: &Unit, pack: &Unit, mode: Round) -> Res<Dec>    // 포장의 정수배. unit으로 돌려준다
```

`root`가 다르면 `Invalid`다. `unit`과 `pack`이 같은 단위이면 `whole_packs`는 수량을 그대로 돌려준다. 분은 시간을 뿌리로 `size: 1, per: 60`이라 90분이 정확히 1.5시간이다. 단위 레코드에는 부모가 아니라 뿌리에 대한 `size`와 `per`를 둔다.

## price

```rust
pub struct Pricelist { id: i64, rate: Dec, rules: Vec<Rule> }
pub struct Rule { id, scope: Scope, unit: Option<i64>, min_quantity: Dec, start, end: Option<Date>, formula: Formula }
pub enum Scope { Variant(i64), Product(i64), Category(i64), All }
pub enum Formula { Fixed(Dec), Adjusted(Adjustment) }
pub struct Adjustment { base: Base, discount: Dec, round: Option<Dec>, surcharge: Dec, min_margin, max_margin: Option<Dec> }
pub enum Base { ListPrice, Cost, Pricelist(i64) }
pub struct Item { variant, product: i64, categories: Vec<i64>, unit: Unit, list_price, extra, cost: Dec }
pub struct Order { quantity: Dec, unit: Unit, date: Date }
pub fn price(lists: &[Pricelist], id: i64, item: &Item, order: &Order) -> Res<Price>    // { price, rule, full_price, discount }
```

- 맞는 규칙 하나만 적용한다. 순서는 범위가 좁은 것, `min_quantity`가 큰 것, 상품에 가까운 분류, id가 큰 것이다. 맞는 규칙이 없으면 정가다. `min_quantity`가 0이면 수량을 보지 않으므로 음수인 반품 라인에도 맞는다.
- `Adjusted`: 기준가 − 할인 → `round`의 배수로 반올림 → + `surcharge` → 기준가 + `min_margin` 이상, 기준가 + `max_margin` 이하. 인상은 `discount`가 음수다.
- `Item`의 금액은 회사 통화, 규칙의 금액은 가격표 통화이고, 둘 다 상품 단위 하나의 가격이다. 결과는 가격표 통화이고 `order.unit` 하나의 가격이다. 소수 6자리이며 통화의 최소 단위로 반올림하지 않는다.
- `item.categories`는 상품의 분류부터 위로 올라가는 순서다. `list_price`에는 `extra`가 들어 있다.
- `lists`에는 기준이 되는 가격표도 넣는다. 없으면 `NotFound`, 서로를 기준으로 삼으면 `Invalid`다. 가격표를 저장할 때 순환을 막는 일은 부르는 쪽이 한다.
- `full_price`는 단순 할인을 하기 전 가격이다. 반올림, 추가금, 마진이 없는 할인만 센다. 원가 기준 할인은 원가가 드러나므로 세지 않는다. `discount`는 그 할인율이고 소수 2자리로 반올림한 표시용이다. 음수 가격처럼 할인해도 싸지지 않으면 `full_price`는 `price`와 같고 `discount`는 0이다.
- 금액은 `price`로 계산한다. `full_price`와 `discount`를 견적 라인에 나누어 넣으려면 할인율이 소수 2자리로 떨어질 때만 한다.

## vendor

```rust
pub struct Offer { id, vendor: i64, variant: Option<i64>, sequence: i64, min_quantity, price, discount: Dec, unit: Unit, rate: Dec, start, end: Option<Date> }
pub struct Need { vendor: Option<i64>, variant: i64, quantity: Dec, unit: Unit, date: Date }
pub fn choose(offers: &[Offer], need: &Need) -> Res<Option<&Offer>>
Offer::price_for(&self, unit: &Unit) -> Res<Dec>       // 할인 뒤, 회사 통화, unit 하나의 가격
```

`need.vendor`가 없으면 가장 싼 곳이 아니라 `sequence`가 앞선 공급처를 고르고, 그 공급처의 맞는 가격 중 가장 싼 것을 준다. `offers`에는 그 상품의 것만 넣는다.

## cost

```rust
pub struct Stock { quantity, value, cost: Dec }
pub fn receive(stock: &Stock, quantity: Dec, value: Dec, step: Dec) -> Res<Received>     // { stock, correction }. value는 입고 총액
pub fn issue(stock: &Stock, quantity: Dec, step: Dec) -> Res<Issued>                     // { stock, value }. value는 출고 총액(양수)
```

이동 평균이다. 마지막 수량이 나갈 때 남은 가치가 모두 나가므로 재고 0이면 가치도 0이다. 재고보다 많이 내보내면 마지막 평균 `cost`로 값을 매기고 수량과 가치가 음수가 된다.
그다음 입고에서 실제 단가와의 차이가 `correction`으로 나온다. 0이 아니면 그 금액을 매출원가 쪽에 분개한다(양수 = 비용 추가). 처음 재고는 `Stock { quantity: 0, value: 0, cost: 상품의 원가 }`다.

## payment, ageing

```rust
pub struct Open { id: i64, due: Date, amount: Dec };  pub struct Match { debit, credit: i64, amount: Dec }
pub fn payment::pair_up(debits: &[Open], credits: &[Open]) -> Res<Vec<Match>>    // 만기가 이른 것부터 min(차변, 대변)
pub fn payment::residual(total: Dec, matched: &[Dec]) -> Res<Dec>                // 양수로 다룬다. 넘치면 Invalid
pub fn payment::state(residual: Dec, matches: &[MatchedWith]) -> PaymentState
pub enum MatchedWith { Payment, Refund, Other };  pub enum PaymentState { NotPaid, Partial, Paid, Reversed }

pub fn ageing::bucket(due: Date, on: Date) -> Bucket                             // NotDue, UpTo30, UpTo60, UpTo90, UpTo120, Older
Ageing::default();  Ageing::add(&mut self, due: Date, amount: Dec, on: Date) -> Res<()>
pub struct Ageing { not_due, up_to_30, up_to_60, up_to_90, up_to_120, older, total: Dec }
```

`state`는 전기한 송장에만 쓴다. 초안과 취소는 `NotPaid`다. 환불만으로 끝나면 `Reversed`다. 대사 가능한 계정인지, 전기한 라인인지는 부르는 쪽이 검사한다.
과거 날짜의 연령표는 그날까지의 `Match`만 빼고 남은 금액을 넣는다. 만기일 당일은 `NotDue`다.

## ledger

`ledger_core`의 증명 대상 함수를 이 저장소의 타입으로 부른다. 앱은 `ledger_core`를 직접 부르지 않는다.

```rust
pub fn check_balanced(lines: &[(Dec, Dec)]) -> Res<()>          // (차변, 대변). 음수이거나 합이 다르면 Invalid
pub fn next_number(last: i64) -> Res<i64>                       // 처음은 last = 0
pub enum Document { Entry, Sale, Purchase, Transfer, Lead }
pub enum State { Draft, Sent, ToApprove, Confirmed, Waiting, Partial, Ready, Done, Posted, Open, Won, Lost, Cancelled }
pub fn check_move(document: Document, from: State, to: State) -> Res<()>      // 표에 없는 이동은 Invalid
pub fn code(state: State) -> &'static str;  from_code(&str) -> Option<State>  // "draft", "to_approve", .. 저장하는 값
```

| 문서 | 이동 |
|---|---|
| `Entry` | draft → posted, cancelled · posted → draft · cancelled → draft |
| `Sale` | draft → sent, confirmed, cancelled · sent → draft, confirmed, cancelled · confirmed → cancelled · cancelled → draft |
| `Purchase` | draft → sent, to_approve, confirmed, cancelled · sent → to_approve, confirmed, cancelled · to_approve → confirmed, cancelled · confirmed → cancelled · cancelled → draft |
| `Transfer` | draft → waiting, ready, cancelled · waiting, partial, ready끼리 · 그 셋 → done, cancelled |
| `Lead` | open ↔ won · open ↔ lost |

waiting → partial은 되지만 draft → partial은 안 된다. 같은 상태로의 이동은 없다. "출고가 끝난 주문은 취소하지 않는다"처럼 다른 문서를 봐야 아는 조건은 앱이 검사한다.
표를 바꾸려면 `ledger_core/src/lib.rt`와 `rustc/lib.rs`를 함께 고치고 `tools/twin_check.py`를 돌린다.

## 시험

`tests/data/make_cases.py`가 분수로 계산한 무작위 문서, 가격, 원가를 `tests/oracle.rs`가 비교한다. 더 많이 돌리려면:

```sh
python3 -I tests/data/make_cases.py 12000 40000 4000 7 > cases.jsonl
MCALC_CASES=$PWD/cases.jsonl cargo test --release -p mcalc --test oracle --test metamorphic
```

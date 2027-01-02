# app_commerce

고객사의 사람이 직접 보고 주문한다. 들어온 주문은 보통의 판매 주문이라서 출고, 청구, 손익이 지금처럼 돈다. 설계와 그 까닭은 [docs/COMMERCE.md](../../../docs/COMMERCE.md)에 있다.

판매의 뒤에 있다. 앞의 모듈은 이 모듈을 모른다. 고객이 쓰는 화면은 따로 도는 프로그램([mshop](../mshop/API.md))이 이 창구를 불러 그린다.

## 내놓는 것

| 이름 | 뜻 |
|---|---|
| `MODULE` | 모델과 화면 |
| `desk::answer(tx, channel, path, body)` | 고객이 그 채널에서 묻는 모든 것의 답. `tx`는 고객의 것이어야 한다(`member::entrance`) |
| `channel::MODEL`, `channel::CATALOG`, `site::MODEL`, `member::MODEL`, `mark::MODEL` | `commerce.channel`, `commerce.catalog`, `commerce.site`, `commerce.member`, `commerce.mark` |
| `site::opens(tx, code)` | 사이트의 표가 여는 채널. 모르는 표이거나 사이트나 채널을 껐으면 없다 |
| `member::invite(tx, id)` | 초대 글자를 만든다. 앞의 비밀번호와 초대는 끊긴다 |
| `member::{invited, set_password, by_email, entrance, seal}` | 포트가 로그인에 쓰는 것. 찾는 것은 모두 그 채널의 사람만 찾는다 |
| `member::drop_invites(tx)` | 백업을 되돌린 뒤 남은 초대를 모두 없앤다 |
| `order::{CHANNEL, MEMBER, ACCEPTED, SUM}` | `sale.order`에 더한 필드: 들어온 채널, 보낸 고객, 보낸 때, 고객이 본 합계 |
| `mark::{of, of_all, find}` | 밖에서 부르는 무작위 표 |

## 모델

- **`commerce.channel` 판매 채널.** 어떤 조건으로 파는가: 파는 우리 회사 하나, 상품 묶음, 가격표, 창고, 재고를 말로 보일지, 주문을 저절로 확정할지. 단가는 거래처의 가격표, 채널의 가격표, 기본의 차례로 찾는다. `받는 길`은 고객 사이트(`site`)나 담당자(`staff`)이고, 담당자 채널은 회사마다 하나까지다. 회사와 받는 길은 만든 뒤에 바꾸지 못한다.
- **`commerce.site` 고객 사이트.** 채널 하나의 화면. 채널에도 사이트는 하나까지다. `사이트의 표`는 앞단을 켤 때 `--code`로 준다. 사이트나 채널을 끄면 그곳의 고객은 아무도 들어오지 못한다.
- **`commerce.catalog` 상품 묶음.** 여러 채널이 함께 쓸 수 있다. 분류(그 아래까지)와 상품 화면에서 하나씩 넣은 상품. `이 고객에게만`에 거래처를 적으면 `정한 고객에게만`(`is_closed`)이 저절로 켜진다. 켜진 묶음은 적힌 거래처를 모두 지워도 다른 고객에게 열리지 않는다. 거래처가 적혀 있는 동안에는 끌 수 없다. 모든 고객에게 열려면 거래처를 먼저 비우고 이것을 끈다. 묶음이 없으면 아무것도 보이지 않는다.
- **`commerce.member` 고객 계정.** 거래처의 담당자나 개인 한 사람. 역할은 조회와 구매자다. 들어갈 수 있는 채널을 하나 이상 적는다. 저마다 `고객의 계정` 표시가 있는 `res.users`가 하나 생기고, 이력에 그 이름이 남는다.
- **`commerce.cart`, `commerce.cart.line` 장바구니.** 바꿀 때마다 판이 하나 늘어난다. 채널마다 따로다. 한 사람에게 열린 것이 10개까지이고, 넘으면 가장 오래된 것을 지운다. 둘 다 파는 회사를 맡은 사람만 읽는다.
- **`commerce.mark` 표.** 레코드의 번호 대신 밖에서 부르는 이름. 처음 보일 때 생기고, 아무에게도 열려 있지 않다.

채널, 묶음, 사이트, 고객 계정은 `sales.manager`가 정한다.

채널이 생기기 전의 매장은 처음 켤 때 채널 하나씩으로 옮긴다(`moving.rs`). 옛 항목은 화면에 보이지 않게 남아 있다.

## 고객의 물음

포트는 `POST /commerce/물음`으로 받는다. 앞단은 언제나 `X-Madang-Site`에 사이트의 표를 함께 보낸다. 표는 **좁히기만 한다**: 그 채널의 사람만 로그인되고, 로그인은 그 채널에서만 쓸 수 있다. 본문과 답은 JSON이고 금액과 수량은 글자다. 목록은 50개씩이며 `{"skip": 50}`으로 다음을 받고, 답의 `more`가 더 있는지를 말한다.

| 물음 | 본문 | 답 |
|---|---|---|
| `me` | | `name`, `company`, `seller`, `buys`, `sees_prices` |
| `products` | `text`(200자), `skip` | `rows`: `mark`, `name`, `code`, `unit`, `text` |
| `prices` | `lines`: `mark`, `quantity` (1~50줄) | `currency`, `rows`: `mark`, `price`, `stock`. 단가가 정해지지 않았으면 `null` |
| `addresses` | `skip` | `rows`: `mark`, `name`, `address` |
| `cart` | `lines`, 고칠 때는 `cart` | `cart`, `version`, `lines` |
| `cart/one` | `cart` | 같다. 이미 주문했으면 그 주문이 `order`에 있다. 답을 잃은 주문을 이것으로 찾는다 |
| `cart/total` | `cart` | `untaxed`, `tax`, `total`, `currency`, `version` |
| `orders/new` | `cart`, `version`, `total`, `reference`(100자), `address` | `order`, 또는 합계가 달라졌으면 `changed`에 새 합계만. 이때 주문은 없다 |
| `orders` | `skip` | `rows`: `mark`, `name`, `date`, `state`, `reference`, `total`, `currency` |
| `orders/one` | `mark` | `order`, `address`, `lines` |
| `shipments`, `invoices` | `skip` | 나간 출고, 전기한 송장과 환불 |

로그인은 모듈이 아니라 포트가 맡는다(`mprogram/src/commerce.rs`): `login`(`email`, `password`, `from`), `join`(`code`, `password`), `password`(`old`, `new`), `logout`. `login`과 `join`은 `token`을 주고, 나머지는 `Authorization: Bearer`로 그것을 함께 보낸다. `from`은 브라우저의 주소다. 모든 물음이 앞단 한 곳에서 오므로, 이것이 없으면 한 사람의 실패가 모두의 로그인을 늦춘다.

| 상태 | 뜻 |
|---|---|
| 401 | 로그인하지 않았거나 끊겼거나, 닫힌 사이트다. 비밀번호가 틀린 것과 없는 계정, 다른 채널의 계정은 같은 말이다 |
| 403 | 이 역할로는 할 수 없다 |
| 404 | 없거나, 숨겼거나, 남의 것이다. 셋을 가르지 않는다 |
| 409 | 장바구니가 바뀌었거나, 더 팔지 않거나, 이대로는 주문할 수 없다 |
| 422 | 요청을 읽을 수 없다 |
| 429, 503 | 잠시 뒤에 다시 보낸다. 주문도 그대로 다시 보내면 된다 |

이 물음들은 앞단을 위한 것이고 밖에 낸 약속이 아니다. 공개하는 API는 6단계에서 정한다.

## 언제나 맞는 것

- 고객의 계정은 고객 창구로만, 직원의 계정은 나머지로만 들어온다. 커널이 본다.
- 고객의 계정으로 열리는 모델은 없다. 그룹을 주어도 같다.
- 주문의 채널은 만들 때 한 번 적히고, 화면으로도 코드로도 바뀌지 않는다. 우리가 만든 주문은 담당자 채널의 것이다.
- 다른 사이트로 들어온 주문과 그 출고, 청구는 자기 것이라도 보이지 않는다. 우리가 적은 것은 어느 사이트에서나 보인다. 두 사이트의 주문을 송장 하나로 합치면 두 곳에서 다 보인다.
- 재고의 말과 나가는 창고는 언제나 그 채널의 창고다.
- 장바구니 하나에서 주문은 하나까지 나온다. 몇 번을 보내도 그 주문을 답한다.
- 고객이 본 합계와 다르면 주문을 만들지 않는다. 합계는 주문을 만들었다가 되돌려 셈하므로 주문의 것과 갈라지지 않는다.
- 우리가 쓰고 있거나 보낸 견적은 고객에게 보이지 않는다. 고객이 보낸 것과 확정한 적이 있는 것만 보인다.
- 다른 모듈의 오류는 고객에게 그대로 가지 않는다. 기록에만 남는다.
- 계정의 사람이나 그 사람의 거래처가 바뀌면 비밀번호와 초대가 끊긴다.
- 고객이 낸 주문의 담당자는 거래처의 담당자다. 없거나 더는 팔지 않으면 비운다.

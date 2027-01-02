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
| `order::{CHANNEL, MEMBER, ACCEPTED, SUM, APPROVER}` | `sale.order`에 더한 필드: 들어온 채널, 보낸 고객, 보낸 때, 고객이 본 합계, 고객사에서 승인한 사람 |
| `quote::{STATE, WORD}` | `sale.order`의 `quote_state`: `asked` 답할 것, `answered` 답함, `accepted` 수락함, `declined` 거절함. 오간 말 `commerce.word` |
| `evidence::{MODEL, TROUBLE, check, sign, watch}` | 거래 증거. `check::company(tx, 회사)`가 모두 견준다 |
| `desk::new_key(tx, channel, body)` | 고객의 공개 열쇠를 더한다. 부르는 쪽이 바로 앞에서 비밀번호를 확인해야 한다 |
| `mark::{of, of_all, find}` | 밖에서 부르는 무작위 표 |

## 모델

- **`commerce.channel` 판매 채널.** 어떤 조건으로 파는가: 파는 우리 회사 하나, 상품 묶음, 가격표, 창고, 재고를 말로 보일지, 주문을 저절로 확정할지, 견적 요청을 받을지(`takes_quotes`). 단가는 거래처의 가격표, 채널의 가격표, 기본의 차례로 찾는다. `받는 길`은 고객 사이트(`site`)나 담당자(`staff`)이고, 담당자 채널은 회사마다 하나까지다. 회사와 받는 길은 만든 뒤에 바꾸지 못한다.
- **`commerce.site` 고객 사이트.** 채널 하나의 화면. 채널에도 사이트는 하나까지다. `사이트의 표`는 앞단을 켤 때 `--code`로 준다. 사이트나 채널을 끄면 그곳의 고객은 아무도 들어오지 못한다.
- **`commerce.catalog` 상품 묶음.** 여러 채널이 함께 쓸 수 있다. 분류(그 아래까지)와 상품 화면에서 하나씩 넣은 상품. `이 고객에게만`에 거래처를 적으면 `정한 고객에게만`(`is_closed`)이 저절로 켜진다. 켜진 묶음은 적힌 거래처를 모두 지워도 다른 고객에게 열리지 않는다. 거래처가 적혀 있는 동안에는 끌 수 없다. 모든 고객에게 열려면 거래처를 먼저 비우고 이것을 끈다. 묶음이 없으면 아무것도 보이지 않는다.
- **`commerce.member` 고객 계정.** 거래처의 담당자나 개인 한 사람. 역할은 조회, 구매자, 승인자, 관리자다. 혼자 주문할 수 있는 금액(`alone`: `any` 제한 없이, `limit` `alone_limit`까지, `never` 언제나 승인)을 함께 정한다. 거래처의 `approves_own_carts`를 켜면 승인자가 자기 것도 승인한다. 들어갈 수 있는 채널을 하나 이상 적는다. 저마다 `고객의 계정` 표시가 있는 `res.users`가 하나 생기고, 이력에 그 이름이 남는다.
- **`commerce.cart`, `commerce.cart.line` 장바구니.** 바꿀 때마다 판이 하나 늘어난다. 채널마다 따로다. 한 사람에게 열린 것이 10개까지이고, 넘으면 가장 오래된 것을 지운다. 승인을 기다리는 것과 돌려보낸 것도 장바구니다(`state`: `open`, `asked`, `returned`). 이것은 저절로 지우지 않고 한 사람에 50개까지다. 둘 다 파는 회사를 맡은 사람만 읽는다.
- **`commerce.word` 견적에서 오간 말.** 고객이나 담당자의 말 한마디와, 담당자가 답할 때의 합계.
- **`commerce.watch` 거래 증거의 시작.** 회사마다 하나. `영업 관리자`가 시작하고, 시작한 뒤에는 멈추거나 지우지 못한다. 이미 확정한 주문과 전기한 청구서도 그때의 내용으로 한 번 남긴다. 시작하지 않은 회사는 아무것도 달라지지 않는다.
- **`commerce.evidence` 거래 증거.** 한 문서의 한 판. 바이트 그대로의 글과 해시. 누구도 화면이나 코드로 고치거나 지우지 못한다. `commerce.head`는 회사마다 마지막 증거의 번호와 해시다.
- **`commerce.signature`, `commerce.key` 서명과 공개 열쇠.** 비밀 열쇠는 마당에 없다.
- **`commerce.trouble` 증거와 다른 것.** 견주어 맞지 않은 것. 일을 막지 않고, 정한 사람에게 할 일을 만든다. 다시 맞으면 저절로 닫힌다.
- **`commerce.mark` 표.** 레코드의 번호 대신 밖에서 부르는 이름. 처음 보일 때 생기고, 아무에게도 열려 있지 않다.

채널, 묶음, 사이트, 고객 계정은 `sales.manager`가 정한다.

채널이 생기기 전의 매장은 처음 켤 때 채널 하나씩으로 옮긴다(`moving.rs`). 옛 항목은 화면에 보이지 않게 남아 있다.

## 고객의 물음

포트는 `POST /commerce/물음`으로 받는다. 앞단은 언제나 `X-Madang-Site`에 사이트의 표를 함께 보낸다. 표는 **좁히기만 한다**: 그 채널의 사람만 로그인되고, 로그인은 그 채널에서만 쓸 수 있다. 본문과 답은 JSON이고 금액과 수량은 글자다. 목록은 50개씩이며 `{"skip": 50}`으로 다음을 받고, 답의 `more`가 더 있는지를 말한다.

| 물음 | 본문 | 답 |
|---|---|---|
| `me` | | `name`, `company`, `seller`, `buys`, `sees_prices`, `signs`(증거를 남기는 회사인가), `approves`, `manages`, `quotes`(견적을 받는 사이트인가), `waiting`(내가 승인할 건수), `asks`(내가 올릴 수 있는 승인자가 있는가) |
| `products` | `text`(200자), `skip` | `rows`: `mark`, `name`, `code`, `unit`, `text` |
| `prices` | `lines`: `mark`, `quantity` (1~50줄) | `currency`, `rows`: `mark`, `price`, `stock`. 단가가 정해지지 않았으면 `null` |
| `addresses` | `skip` | `rows`: `mark`, `name`, `address` |
| `cart` | `lines`, 고칠 때는 `cart` | `cart`, `version`, `lines` |
| `cart/one` | `cart` | 같다. 이미 주문했으면 그 주문이 `order`에, 견적을 물었으면 `quote`에 있다. 승인을 기다리면 `waits`가 참이다. 답을 잃은 주문을 이것으로 찾는다 |
| `cart/total` | `cart` | `untaxed`, `tax`, `total`, `currency`, `version`, `alone`(승인 없이 주문할 수 있는가) |
| `orders/new` | `cart`, `version`, `total`, `reference`(100자), `address` | `order`, 또는 합계가 달라졌으면 `changed`에 새 합계만. 이때 주문은 없다 |
| `orders` | `skip` | `rows`: `mark`, `name`, `date`, `state`, `reference`, `total`, `currency` |
| `orders/one` | `mark` | `order`, `address`, `lines` |
| `orders/again` | `mark` | 다시 담을 `lines`와 지금 담을 수 없는 것의 이름 `gone`. 아무것도 만들지 않는다 |
| `approvals` | `skip` | `rows`: `cart`, `person`, `asked`, `total`, `state`, `words`, `answer`, `decider`, `may_decide`, `may_take_back` … 승인자는 회사의 것을, 나머지는 자기 것을 본다 |
| `approvals/one` | `cart` | `request`, `version`, 지금의 단가로 셈한 `lines`와 합계. 주문할 수 없으면 `problem`에 까닭. 견적이면 `quote`와 `seal` |
| `approvals/ask` | `orders/new`와 같은 것에 `words`. 견적이면 `quote`, `seal`, `words` | `asked`, 또는 합계가 달라졌으면 `changed` |
| `approvals/accept` | `cart`, `version`, `total`. 견적이면 `seal` | `order`, 또는 `changed`. 이미 승인했으면 그 주문 |
| `approvals/return`, `approvals/withdraw` | `cart`, 앞의 것은 `words`도 | 승인자가 돌려보내기, 올린 사람이 거두기 |
| `quotes`, `quotes/one` | `skip`, `mark` | 회사가 물은 견적. 답을 받기 전에는 단가가 없다. 수락할 수 있으면 `seal`이 있다 |
| `quotes/ask` | `cart`, `version`, `reference`, `address`, `words` | 장바구니가 견적 요청이 된다 |
| `quotes/accept` | `mark`, `seal` | `order`, 또는 `changed`. 승인이 필요하면 409 |
| `quotes/say`, `quotes/decline` | `mark`, `words` | 다시 묻기, 거절 |
| `people` | | 관리자만. `rows`: `mark`, `name`, `email`, `role`, `alone`, `limit`, `active`, `joined`, `keys` … 와 `own_approval`, `currency` |
| `people/save` | `role`, `sees_prices`, `alone`, `limit`과, 고칠 때는 `mark`, `active`, 더할 때는 `name`, `email` | `people`과 같다. 자기 계정은 바꾸지 못하고 한 회사에 100개까지다 |
| `people/invite`, `people/rule` | `mark`; `own_approval` | `name`과 한 번만 보이는 `code`; `people`과 같다 |
| `shipments`, `invoices` | `skip` | 나간 출고, 전기한 송장과 환불 |
| `shipments/receive` | `mark` | 받았다고 말한다. 그 납품 확인의 증거 |
| `evidence` | `order` | `rows`: `mark`, `kind`, `number`, `edition`, `is_latest`, `reason`, `made`, `agreement`, `state`, `may_sign` |
| `evidence/one` | `mark` | `evidence`, `order`, `text`(바이트 그대로), `hash`, `keys` |
| `evidence/sign` | `mark`, `hash`. 열쇠로 할 때는 `credential`, `device`, `client`, `signature`도 | `evidence/one`과 같다. 읽은 것과 해시가 다르면 409 |
| `evidence/file` | `order` | `name`, `file`: 가져갈 [증거 파일](#증거-파일) |
| `keys` | | 그 고객사 모두의 열쇠. `rows`: `mark`, `person`, `print`, `place`, `made`, `is_own`, `is_used` |
| `keys/end` | `mark` | 자기 열쇠를 그만 쓴다 |

가격을 볼 수 없는 사람에게는 증거를 주지 않는다(403). 거의 모두가 가격이기 때문이다. `keys/new`(`password`, `algorithm`, `public`, `credential`, `place`)는 포트가 비밀번호를 확인한 뒤에만 부른다.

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

## 증거의 글

`commerce.evidence`의 `text`는 이 차례의 JSON이고, `hash`는 그 UTF-8 바이트의 SHA-256이다. 금액과 수량은 글자다. 시각은 UTC다. 차례나 항목을 바꾸면 `format`의 번호를 올린다. 옛 증거는 다시 만들지 않는다.

| 항목 | 뜻 |
|---|---|
| `format` | `madang-evidence/1` |
| `kind` | `quote` 고객이 수락한 것, `order` 확정한 주문, `delivery` 납품 확인, `invoice` 청구서, `key` 서명 열쇠 |
| `no`, `edition` | 회사 전체의 번호, 이 문서의 몇째 판인가 |
| `previous`, `former`, `deal` | 해시: 회사의 바로 앞 증거, 이 문서의 앞 판, 같은 거래의 마지막 증거들 |
| `random` | 무작위 32바이트. 해시만 가진 사람이 내용을 맞혀 보지 못하게 한다 |
| `made`, `reason` | 만든 때, 새 판의 까닭 |
| `seller`, `buyer` | 두 회사의 표, 이름, 사업자번호, 주소 |
| `document` | 문서에서 뽑은 항목. 확정하지 않은 상태면 `number`와 `state`뿐이다 |

사람의 이름, 우리가 부르는 가격표와 채널의 이름은 넣지 않고 표만 넣는다. 표는 `{"mark", "name"}` 가운데 `mark`다.

**증거가 보지 않는 것:** 이익과 원가, 담당자, 태그, 메모, 그리고 거래처와 상품의 이름이 나중에 바뀐 것. 이름은 적은 때의 것이 증거에 남는다.

### 증거 파일

`{"format": "madang-evidence-file/1", "made", "evidence": [{"text", "hash", "signatures"}], "keys": [{"owner", "algorithm", "public", "print", "place"}]}`. 한 주문의 모든 증거와, 서명한 열쇠의 증거가 들어 있다. [도구](../../../connectors/evidence/README.md)가 이것만으로 확인한다.

## 증거 프로그램의 물음

`POST /api/ask/evidence/…`([부르는 법](../../../docs/CONNECTORS.md)). 문서의 내용은 주지 않는다. 시작하지 않은 회사면 언제나 `{"on": false}`다.

| 물음 | 본문 | 답 |
|---|---|---|
| `who` | | `seller`: 우리 회사의 표 |
| `take` | `after` | `here`(그 번호의 해시), `heads`: `no`, `hash`, `previous` 500개까지, `signatures`: 확인할 고객의 서명 |
| `key` | `algorithm`, `public` | `print`. 처음 보는 열쇠면 그 증거가 생긴다 |
| `done` | `print`와 `signed`(`no`, `hash`, `signature`), `checked`(`id`, `good`) | |
| `same` | `no` | 거기까지 같다. 하루가 지났으면 마당도 모두 견준다 |
| `differs` | `no` | 거기부터 다르다. `증거와 다른 것`이 생긴다 |

## 언제나 맞는 것

- 증거는 문서를 확정하는 것과 한 거래로 적힌다. 둘 다 있거나 둘 다 없다.
- 문서가 정상으로 바뀌면 새 판이 생기고 앞 판은 그대로 남는다. 고객이 확인한 것이 바뀌면 다시 확인을 기다린다.
- 켤 때, `모두 견주기`를 누를 때, 그리고 증거 프로그램이 도는 동안 하루에 한 번 견준다. 켜져 있는 동안 데이터베이스를 밖에서 고친 것은 다시 켤 때까지 모른다.

- 고객의 계정은 고객 창구로만, 직원의 계정은 나머지로만 들어온다. 커널이 본다.
- 고객의 계정으로 열리는 모델은 없다. 그룹을 주어도 같다.
- 주문의 채널은 만들 때 한 번 적히고, 화면으로도 코드로도 바뀌지 않는다. 우리가 만든 주문은 담당자 채널의 것이다.
- 다른 사이트로 들어온 주문과 그 출고, 청구는 자기 것이라도 보이지 않는다. 우리가 적은 것은 어느 사이트에서나 보인다. 두 사이트의 주문을 송장 하나로 합치면 두 곳에서 다 보인다.
- 재고의 말과 나가는 창고는 언제나 그 채널의 창고다.
- 장바구니 하나에서 주문은 하나까지 나온다. 몇 번을 보내도 그 주문을 답한다.
- 승인은 승인자가 본 판에만 걸린다. 거두거나 돌려받아 다시 올리면 판이 하나 늘어난다.
- 혼자 주문할 금액을 넘으면 다른 사람의 승인 없이 주문이 생기지 않는다. 금액은 파는 회사의 통화로 센다. 환율이 없어 셈할 수 없으면 주문도 되지 않는다.
- 고객이 물은 견적은 고객이 수락해야 확정된다. 담당자가 확정해도 거절한다. 수락은 그때 본 내용(`quote_seal`)에만 걸린다. 수락한 뒤 확정하기 전에 내용을 고치면 확정되지 않고, 다시 답해서 새로 수락받아야 한다.
- 여신 한도를 넘거나 단가가 0인 주문은 저절로 확정되지 않는다.
- 고객사의 관리자는 자기 회사의 사람만 보고 바꾼다.
- 고객이 본 합계와 다르면 주문을 만들지 않는다. 합계는 주문을 만들었다가 되돌려 셈하므로 주문의 것과 갈라지지 않는다.
- 우리가 쓰고 있거나 보낸 견적은 고객에게 보이지 않는다. 고객이 보낸 것과 확정한 적이 있는 것만 보인다.
- 다른 모듈의 오류는 고객에게 그대로 가지 않는다. 기록에만 남는다.
- 계정의 사람이나 그 사람의 거래처가 바뀌면 비밀번호와 초대가 끊긴다.
- 고객이 낸 주문의 담당자는 거래처의 담당자다. 없거나 더는 팔지 않으면 비운다.

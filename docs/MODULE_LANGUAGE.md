# 모듈 파일 쓰기

**language 1.** 이 문서만 보고 만든 두 업무가 얼린 실행 파일에서 됐다([결과](PACKAGES.md#4단계의-결과)). 이 문서의 견본 모듈은 [통째로](../madang/crates/mprogram/tests/files/samples.mod) 있고, 그 옆의 시험이 하나씩 돌려 본다.

모듈은 `이름.mod` 파일 하나다. 글자(UTF-8)이고 256 KiB까지다. 길어지면 [폴더로 나누어](#9-폴더로-나누기) 쓴다. 마당은 파일을 시작할 때 읽고, 틀린 이름, 형식, 권한을 **모두** 찾아 줄 번호와 함께 보인 뒤 시작을 거부한다. 읽을 수 없는 줄이 있으면 그것부터 보이고, 이름과 형식과 권한은 모두 읽힌 뒤에 본다.

**넣는 법:** 관리 창구의 "모듈"에서 파일을 올리고 허락한 뒤 다시 시작한다. 화면 없이 넣으려면 자료 폴더의 `modules/이름.mod`에 두고 마당을 시작한다. 허락하지 않은 파일은 쓰지 않고, 필요한 권한과 함께 `--approve-module 이름:SHA-256`을 보인다. 그것을 붙여 다시 시작하면 돈다. 파일을 고치면 SHA-256이 달라지므로 다시 허락해야 한다.

**할 수 있는 일과 없는 일.** 업무를 고르거나 시작하기 전에 먼저 본다.

| 할 수 있다 | 할 수 없다 |
|---|---|
| 자기 문서와 줄, 상태, 번호, 따라 나오는 값, 권한, 목록과 화면을 만든다 | 전표, 청구서, 결제를 만들거나 고친다. 전표는 `stock.transfer`가 옮긴 물건의 것만 마당이 적는다 |
| 버튼으로 자기 문서를 만들고 자기 필드를 적는다. 누르기 전에 확인하고 묻는다 | 마당의 문서(거래처, 상품, 주문, 가격)를 만들거나, 마당의 필드를 고치거나, 어떤 문서든 지운다 |
| 마당의 문서에 읽기만 하는 필드, 버튼, 경고, 단계를 더한다 | 마당의 버튼을 누르거나, 있던 화면과 행동을 바꾸거나 없앤다 |
| 마당의 문서가 조건에 맞지 않으면 저장과 확정을 거절한다 | 한 버튼으로 여러 문서를 처리하거나, 한 번에 32건이 넘는 목록을 다룬다 |
| 마당의 문서가 바뀌면 자기 필드를 적거나 자기 문서를 만든다 | 정한 시각에 저절로 하는 일, 메일, 파일, 다른 서버와 주고받기 |
| 물건을 바깥으로 내보내거나 바깥에서 들인다. 들인 물건의 금액을 정한다 | 창고 사이의 이동, 예약, 일부만 완료, 로트와 일련번호 고르기, 오늘이 아닌 날짜의 입출고, 완료한 입출고 되돌리기 |
| 작업자에게 보이지 않는 원가를 다른 물건으로 넘긴다 | 숨은 금액을 보이거나, 적어 두거나, 그것으로 판단한다 |
| | 보고서, 그래프, 인쇄 서식, 오늘 화면의 묶음, 묶어서 셈하기, 글을 자르고 잇기 |

파일은 네 부분이고 이 차례로 적는다.

| 부분 | 무엇 |
|---|---|
| [머리](#1-머리) | 누구의 무엇이고, 마당의 무엇을 쓰는가 |
| [선언](#2-선언) | 모델, 권한, 처음 자료, 화면 |
| [규칙](#3-규칙) | 버튼, 지키기, 반응이 하는 일 |
| [자기소개](#7-자기소개-a2ui) | 스토어와 관리 창구에 보일 화면. A2UI |

## 0. 글의 규칙

- 한 줄에 하나를 적는다. 딸린 것은 **빈칸 두 개**씩 들여 쓴다. 탭은 쓰지 않는다. `(`나 `[`가 열려 있으면 다음 줄로 이어진다.
- `#`부터 줄 끝까지는 설명이다. 글 안의 `#`은 글이다. 7절의 `about`은 이 규칙이 아니라 JSON의 규칙을 따른다.
- 글은 `"…"`이다. 안에서는 `\"`와 `\\`만 쓴다. 이름은 영문 소문자, 숫자, `_`, `.`이다.
- 식에서 뜻이 있는 말은 이름으로 쓰지 못한다: `this`, `today`, `me`, `my_company`, `my_companies`, `seed`, `ask`, `yes`, `no`, `empty`, `and`, `or`, `not`, `in`, `where`, `order`, `each`, `one`, `find`, `sum`, `all`, `any`, `count`, `first`, `min`, `max`, `round`.
- 모듈의 이름으로 마당이 쓰는 말은 쓰지 못한다: `res`, `ir`, `base`, `hr`, `crm`, `stock`, `account`, `sale`, `purchase`, `product`, `uom`, `app`, `mail`, `seed`, `app_`로 시작하는 것.
- 모듈의 이름이 `rental`이면 모델과 그룹의 이름은 `rental.`으로 시작한다. 마당의 모델에 더하는 필드의 이름은 `rental_`로 시작한다.

## 1. 머리

```
module samples "견본 나눠 주기"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "손님에게 준 견본을 재고에서 빼고 판촉비로 적습니다."
  needs app_stock, app_valuation
  reads product.product: is_stocked, unit_id
  reads stock.warehouse: company_id
  reads stock.move: return_of_id
  reads account.account: type, company_id
  extends stock.location, stock.value, stock.transfer, stock.move
  seeds stock.location, account.account
  opens account.account
  uses stock.transfer
```

- `maker`, `version`(수 셋), `language`, `platform`, `summary`는 반드시 적는다.
- `needs`: 기대는 모듈. 마당의 모듈이 적어도 하나 있어야 한다. 파일 모듈이면 `제작자/이름 1.2`처럼 가장 낮은 버전을 적는다.
- **머리의 권한은 다섯 가지이고, 관리자가 넣을 때 이 목록을 본다.** 바깥에서 받고 보내는 것([3절](#바깥에서-받고-보내기))도 함께 보인다. 적지 않은 것을 쓰면 거부된다.

| 적는 것 | 뜻 |
|---|---|
| `reads 모델: 필드, …` | 마당의 이 필드를 읽는다. 연결을 따라가는 필드도 저마다 적는다 |
| `extends 모델, …` | 마당의 모델에 필드, 선택지, 지키기, 반응, 화면을 더한다 |
| `seeds 모델, …` | 마당의 모델에 처음 자료를 심는다 |
| `opens 모델, …` | 이 모듈의 그룹에게 마당의 문서를 읽게 한다. 조건은 `extend`의 `allow`에 적는다. `read`만 된다 |
| `uses 호출, …` | 마당의 업무를 부른다: `stock.transfer`, `stock.cost` |

- 관리자나 마당만 만들 수 있는 자료(사용자, 그룹, `ir.`로 시작하는 모델, 사원 동기화, 재고 금액 내역처럼)는 심을 수 없고, 관리자만 읽는 자료는 보이게 할 수 없다. 그룹에 관리자의 권한(`base.system`)도 넣을 수 없다. 누가 무엇을 할 수 있는지는 사람이 정한다.
- 모듈의 그룹이 품는 바깥 그룹(예: `stock.user`)은 허락할 때 권한의 하나로 보인다.
- 원가처럼 아무나 볼 수 없는 필드는 적어도 지키기, 반응, `= 식`, 선언의 조건에서 읽지 못한다. 전표(`account.move`)와 그 줄, 재고 금액 내역(`stock.value`), 공급처 가격은 있는지도 묻지 못한다. 버튼에서는 사용자가 볼 수 있을 때만 읽힌다.

자기 모델은 적지 않는다. 마당의 모델과 필드의 이름은 모듈마다의 API 문서에 있고, 다음 버전에도 남는 것은 [약속의 목록](../madang/crates/mprogram/tests/PROMISES.md)에 있다.

## 2. 선언

### 권한 그룹

```
group samples.user "견본 담당" includes stock.user
group samples.manager "견본 관리자" includes samples.user
```

### 모델

```
model samples.gift "견본"
  field name text "번호" readonly no_copy number "SG{yy}-"
  field company_id link res.company "회사" required default my_company
  field partner_id link res.partner "받는 곳" required on_delete refuse
  field warehouse_id link stock.warehouse "창고" required
    default first(find stock.warehouse where company_id == my_company)
  field state choice "상태" readonly no_copy tracked default draft
    draft "초안"
    done "보냄"
    cancelled "취소"
  field done_date date "보낸 날" readonly no_copy
  field account_id link account.account "판촉비 계정" default seed.promotion
    only_for samples.manager
    limit type == "expense" and (company_id == empty or company_id == this.company_id)
  field line_ids lines samples.gift_line.gift_id "품목" copy
  field total_quantity number(6) "모두" = sum(each l in line_ids: l.quantity)
  field transfer_ids lines stock.transfer.samples_gift_id "출고"
  order "id desc"
  allow stock.user read where company_id in my_companies
  allow samples.user read, create, write, delete where company_id in my_companies
  only write, delete where state == "draft"
```

**필드의 종류**

| 적는 것 | 값 |
|---|---|
| `text`, `multiline`, `yesno`, `integer`, `date` | 글, 여러 줄 글, 예/아니오, 정수, 날짜 |
| `number(6)` | 소수 여섯 자리까지의 수 |
| `money(currency_id)` | 그 통화의 금액. 통화의 단위로 반올림한다 |
| `choice` | 아래 줄에 적은 것 가운데 하나. 값은 글과 견준다: `state == "draft"` |
| `link 모델` | 다른 문서 하나 |
| `lines 모델.필드` | 그 필드로 이 문서를 가리키는 것 모두. 모듈 자신의 줄이거나 마당의 모델에 더한 연결이다 |

**필드에 붙이는 것:** `required`, `readonly`(이 모듈의 규칙만 적는다. 다른 파일 모듈도 못 적는다), `default 식`, `= 식`(늘 따라 나오는 값. 식에 든 것이 바뀌면 다시 셈한다), `number "SG{yy}-"`(번호), `no_copy`, `copy`(줄도 복사), `carried`(반품처럼 이어 가는 문서에 따라간다), `tracked`(이력), `indexed`(자주 찾는 값), `on_delete refuse | clear | with`(가리키는 것이 지워질 때: 막기, 비우기, 함께 지우기), `limit 조건`(고를 수 있는 것. 저장할 때도 검사한다), `only_for 그룹`(이 그룹만 보고 찾는다), `help "…"`.

- `limit`과 `on_delete`는 `link`에만, `number`는 `text`에만 붙는다.
- 규칙과 조건에서 글이 `empty`인 것은 한 글자도 없을 때뿐이다. 빈칸이나 줄바꿈만 있는 글은 적은 것으로 본다. 앞뒤 빈칸을 떼는 함수는 없다.
- `= 식`에는 `default`, `number`, `required`를 함께 붙이지 못한다. 식은 문서의 값을 하나는 읽어야 하고 `today`, `me`, `my_company`, `find`는 쓰지 못한다.
- `lines`가 가리키는 필드는 이 모듈이 선언한 `link`여야 한다.
- `choice`의 `default`는 따옴표 없이 적어도 된다.

붙이는 것은 차례가 없고, 한 줄에 다 적거나 아래 줄에 들여 적는다. 연결이 화면에 보이는 이름은 가리키는 문서의 `title`이다.

**모델에 붙이는 것:** `order "…"`, `title 필드`(적지 않으면 `name`. 연결도 되지만 `crm.lead`처럼 이름을 가리는 문서로 가는 것은 안 된다), `private_names`(아래), `unique 필드, … "문구"`, `allow 그룹 할 일 where 조건`(더해진다), `only 할 일 where 조건`(모두 지켜야 한다. 화면과 API처럼 사용자의 권한으로 하는 모든 일에 걸리고, 이 모듈의 규칙이 하는 `set`에는 걸리지 않는다). 할 일은 `read`, `create`, `write`, `delete`다. `allow`가 없으면 아무도 못 본다. 줄의 모델은 `allow samples.user read, create, write, delete with gift_id`처럼 문서의 권한을 따르게 한다.

`private_names`를 붙인 모델은 **문서를 볼 수 없는 사람에게 이름도 보이지 않는다.** 다른 문서의 연결, 목록, 검색, 이력, 오류 문구에 이름과 번호 대신 `비공개`가 나온다. 붙이지 않으면 본문은 못 봐도 연결에 뜬 이름은 보인다. 이 모듈이 만든 모델에만 붙이고, 뒤에 떼면 업데이트 화면에 권한이 넓어진 것으로 나온다. 규칙이나 식으로 이름을 다른 문서의 필드에 옮겨 적으면 그 필드는 가려지지 않는다.

```
model samples.secret "비공개 견본"
  field name text "이름" required
  field owner_id link res.users "담당" required
  private_names
  allow samples.user read where owner_id == me
```

### 마당의 모델에 더하기

```
extend stock.transfer
  field samples_gift_id link samples.gift "견본" readonly carried on_delete refuse
extend stock.move
  field samples_gift_id link samples.gift "견본" readonly carried on_delete refuse
extend stock.location
  option kind samples "견본"
extend stock.value
  option kind samples "견본"
extend account.account
  allow samples.manager read where type == "expense" and (company_id == empty or company_id in my_companies)
```

마당의 모델에 더하는 필드는 `required`가 아니어야 하고 `readonly`여야 한다. 값은 규칙이 적거나 `= 식`으로 따라 나온다. 마당의 문서를 만드는 호출에 `set:`으로 함께 준다(4절). `option`의 이름은 모듈의 이름이거나 `samples_`처럼 그것으로 시작한다.

### 처음 자료

```
seed outside stock.location
  name: "견본 받는 곳"
  kind: "samples"
  company_id: empty
seed promotion account.account
  code: "SMP-EXP"
  name: "견본 판촉비"
  type: "expense"
  company_id: empty
```

처음 넣을 때 한 번 만들고, 그 뒤에 사람이 고친 것은 그대로 둔다. 규칙에서는 `seed.outside`다.

### 화면

```
menu stock samples "견본"

list samples.gift "견본" in samples
  columns name, partner_id, state, done_date
  filter open "보낼 것" where state == "draft"
  selected open
  new "새 견본"

form samples.gift
  track state except cancelled
  facts done_date
  next send
  locked where state != "draft"
  section main "견본": partner_id, company_id, warehouse_id, account_id
  table line_ids "품목": product_id, quantity
  step this "견본"
  step transfers "출고" transfer_ids

extend form stock.transfer
  step samples_gift "견본" samples_gift_id
```

- `menu 단계 이름 "제목"`: 왼쪽 메뉴의 단계 안에 묶음을 둔다. 단계는 `crm`, `sale`, `purchase`, `stock`, `account`, `base`이다.
- `list`: `columns`, `filter 이름 "제목" where 조건`, `selected`, `sort "…"`, `only where 조건`, `todo 거르기`(메뉴 옆 숫자), `new "…"`. `extend list 모델`에는 `columns`와 `filter`만 더한다.
- 새 `list`는 같은 것을 다르게 볼 수도 있다. 조건과 권한은 표와 같고, 적은 보기만 오른쪽 위에 나온다.
  - `group 필드, 날짜:month`: 표를 묶는 방법. 날짜에는 `day`, `week`, `month`, `quarter`, `year`를 붙인다.
  - `board 필드 (값: 버튼, …)`: 필드의 값마다 한 칸. 카드를 옮기면 그 버튼을 누른 것과 같다. 괄호가 없으면 필드를 고친다. 필드는 `choice`나 `link`다.
  - `gantt 시작 to 끝 by 필드`: 두 날짜 사이의 막대. `by`는 묶기이고 없어도 된다.
  - `calendar 날짜`: 한 달씩 보는 달력.
  - `card 필드, …`: 카드, 막대의 뒤, 달력의 항목에 함께 적을 것. 위 셋 가운데 하나가 있어야 한다.
  - 날짜를 고칠 권한이 있으면 막대와 달력의 항목을 옮길 수 있다. 양식이 `locked`인 것은 옮기지 못한다. 날짜가 없는 것은 옆에 모인다.
- `form`: `track 필드 except 값, …`(위의 상태 줄), `facts`, `next 버튼, …`(강조할 차례), `locked where 조건`, `section 이름 "제목": 필드, …`, `table 줄 "제목": 필드, …`, `step 이름 "제목" 경로`, `warning "…" where 조건`. 경로는 연결을 여럿 지날 수 있다: `transfer_ids.value_ids.entry_id`. `step this`는 자기 문서다.
- `related 이름 "제목" 모델 by 경로 [where 조건]`: 문서의 머리 아래에 `작업 12`처럼 건수를 보이고, 누르면 그것만 든 목록을 연다. 경로는 **그 모델에서 이 문서로** 오는 연결이다: `related times "시간 기록" project.time by task_id.project_id`. 그 모델에 목록이 있어야 한다. 마당의 모델이면 경로의 필드를 머리의 `reads`에 적는다. 건수는 보는 사람의 권한으로 세고, 0건이거나 볼 수 없으면 빠진다. `step`은 일의 앞뒤를, `related`는 딸린 것을 보인다.
- `extend form 모델`에는 `section`, `table`, `step`, `related`, `warning`을 더한다. `after 이름`을 앞에 적으면 그 뒤에 놓인다.
- 볼 권한이 없는 필드와 단계는 저절로 빠진다. 마당이 이 선언으로 A2UI 화면을 만든다.

## 3. 규칙

규칙은 세 가지이고, 바깥과 이어지는 문장 셋이 더 있다.

### 버튼

```
button send on samples.gift "보내기" for samples.user where state == "draft"
  done "견본을 보냈습니다."
  review "보낼 것을 확인하십시오" confirm "이대로 보내기"
    columns "상품", "수량", "창고"
    rows each l in this.line_ids: (l.product_id, [l.quantity, l.product_id.unit_id], this.warehouse_id)
    watch today, this.partner_id
  do
    require count(this.line_ids) > 0 else "보낼 품목을 적으십시오."
    require this.account_id != empty else "판촉비 계정을 정한 뒤 보내십시오."
    stock.transfer(out,
      warehouse: this.warehouse_id,
      place: seed.outside,
      counter: this.account_id,
      origin: this.name,
      set: (samples_gift_id: this),
      lines: each l in this.line_ids: (product: l.product_id, quantity: l.quantity, unit: l.product_id.unit_id))
    set this.state = "done"
    set this.done_date = today
```

- `for`의 그룹에 있고 `where`에 맞을 때만 보이고 눌린다. 화면을 거치지 않고 불러도 같은 검사를 받는다. 한 번에 문서 하나다.
- `review`가 있으면 누를 때 먼저 확인하는 대화상자가 열린다. **마당이 `rows`와 `watch`의 값을 보관했다가, 확인을 누를 때 `do`와 같은 거래에서 다시 셈해 하나라도 다르면** "내용이 바뀌었습니다. 다시 확인하십시오."라고 거절한다. 보관한 값은 브라우저가 바꾸지 못하고, 확인을 거치지 않고 바로 부르면 "먼저 내용을 확인하십시오."라고 거절한다. `[수량, 단위]`처럼 묶은 것은 한 칸에 이어 보인다. 연결은 이름으로 보이고 문서로 견준다. 줄의 수와 차례도 견준다. 표의 줄이 여러 곳에서 오면 `rows`를 여러 번 적고, 한 줄뿐이면 `rows one (…)`이라고 적는다.
- 검토는 그 문서의 그 버튼에만 쓸 수 있다. 다른 문서를 완료하는 데 보내면 거절된다.
- 물을 것이 있으면 `review` 안에 `ask reason text "까닭" required`처럼 적고 `ask.reason`으로 읽는다. 종류는 `text`, `multiline`, `yesno`, `integer`, `number(자릿수)`, `date`, `link 모델`이다. 표가 없어도 된다. 답은 `do`에서만 읽는다. `rows`와 `watch`는 묻기 전에 셈하기 때문이다. 이름은 `review_`로 시작하지 못한다.
- 마당의 모델에도 버튼을 더할 수 있다. 머리의 `extends`에 그 모델을 적는다. `private`은 버튼의 `do`에만 쓴다.
- `do`의 모든 것은 한 거래다. 하나가 거절되면 모두 없던 일이 된다.

### 지키기

```
guard on samples.gift_line when product_id, quantity
  require this.quantity > 0 else "'수량'은 0보다 커야 합니다."
  require this.product_id.is_stocked else "'상품'은 재고로 세는 것이어야 합니다."

guard on stock.move when return_of_id
  require this.return_of_id.samples_gift_id == empty else "보낸 견본은 반품으로 받지 않습니다."
```

`when`에는 필드나 경로를 적는다. `line_ids`는 줄이 늘거나 줄 때, `line_ids.quantity`는 줄의 값이 바뀔 때다. 그것이 바뀐 문서마다 거래를 끝내기 직전에 본다. 새 문서도 본다. 누가 어떤 길로 적었는지 가리지 않는다. 문장은 `require`, `if`, `for each`, `let`만 쓴다. 모듈을 중지해도 계속 돈다.

### 반응

```
react on sale.order when state
  if this.state == "cancelled"
    set this.samples_note = empty
```

마당의 문서가 바뀐 뒤 **자기 모듈의 필드를 적거나 자기 문서를 만든다.** 마당의 업무를 부르지 못하고 `require`로 거절하지도 못한다. `when`에는 그 모델의 필드만 적고 경로는 적지 못한다. 반응이 있는 모듈은 중지할 수 없으므로, 지키기나 `= 식`으로 되면 쓰지 않는다.

### 진척에 셈하기

```
extend job.element
  field project_task_ids lines project.task.element_id "팀의 작업" readonly

counts project_task_ids of job.element
  done where state == "done"
  out where state == "cancelled"
```

자기 문서 가운데 끝난 것을 마당의 문서마다 센다. 마당은 그 비율로 진척을 적는다. **세는 것은 마당이므로 32건의 한도가 없고**, 버튼, 양식, API 가운데 어느 길로 바뀌어도 센다. 모듈을 중지해도 계속 센다.

- 셀 수 있는 곳은 지금 `job.element`(수주 프로젝트의 작업) 하나다. 그 작업의 `진척 재는 법`이 `팀의 작업`일 때만 진척이 된다. 머리에 `needs app_job`과 `extends job.element`를 적는다.
- `counts` 뒤의 이름은 `extend`에서 선언한 `lines`다. 같은 이름에 `_done`(끝난 수)과 `_all`(모두)을 붙인 정수 필드 둘이 저절로 생긴다. 화면에 넣을 수 있고 규칙이 적지는 못한다.
- `done`은 꼭 적는다. `out`은 끝난 것으로도 남은 것으로도 세지 않을 것이고 없어도 된다.
- 두 조건에는 **세는 문서 자신의 필드와 적어 둔 값만** 쓴다. `today`, `me`, 다른 문서의 값은 바뀌어도 알 수 없으므로 거절된다.
- 세는 문서의 연결을 적는 사람이 그 작업의 프로젝트에 참여해야 한다. 버튼이 적어도 누른 사람을 보고, 아니면 거절한다. 볼 수 있는 것만으로는 되지 않는다.
- 관리자에게 "진척에 넣을 것을 셈"이라는 권한으로 보인다. 볼 수 없는 문서도 수에는 든다.

### 자동화

```
model project.automation "자동화"
  allow project.user read with scope_id
  allow project.owner create, write, delete where scope_id.owner_id == me

automates project.task by project.automation in project_id
  watch state, assignee_id
  people assignee_id, project_id.owner_id
```

자기 문서가 바뀌면 **알리거나 할 일을 맡기는** 규칙을 사람이 화면에서 적게 한다. 무엇이 바뀌면, 누구에게, 무엇을의 한 장이고, 모듈은 그 칸에 고를 수 있는 것만 정한다.

- `automates` 뒤는 지켜볼 문서, `by` 뒤는 규칙을 담을 모델, `in` 뒤는 규칙이 듣는 범위다. 범위는 지켜볼 문서의 연결이다. 비어 있는 문서에는 규칙이 없다. 둘 다 이 모듈의 모델이어야 한다.
- `watch`에는 `tracked`인 `choice`와 `link`를 적는다. `choice`는 정한 값이 될 때, `link`는 바뀔 때마다 돈다.
- `people`에는 `res.users`에 닿는 연결을 적는다. 점으로 한 단계 더 갈 수 있다.
- `only_for`를 적은 필드는 `watch`와 `people`에 쓸 수 없다. 규칙이 한 일은 문서를 읽는 모두의 이력에 남기 때문이다.
- `author_id`는 규칙을 마지막에 정한 사람이다. 할 일은 그 사람의 이름으로 맡긴다.
- **규칙의 필드와 양식은 마당이 만든다.** `name`, `scope_id`, `is_on`, `cause`, `when_…`, `does`, `to_…`, `to_followers`, `person_id`, `what`, `days`, `author_id`, `problem`, `problem_on`, `failed_id`. 모델에는 `allow` 줄을 적고, 목록(`list`)은 모듈이 적는다.
- 규칙은 바뀐 것을 저장하는 맨 끝에 한 번 돈다. 규칙이 한 일에는 다른 규칙도, 모듈의 `react`도 돌지 않는다.
- 그 문서를 볼 수 없는 사람에게는 가지 않는다. 규칙이 실패하면 `problem`에 적히고, 사람이 한 일은 저장된다.
- 모듈을 중지하면 규칙도 멈춘다. 관리자에게 "바뀌면 사람이 정한 대로 알리거나 할 일을 맡김"이라는 권한으로 보인다.

### 회사가 더하는 항목

```
extras project.task in project_id.company_id
```

회사마다 자기 문서에 항목(글자, 숫자, 날짜, 고르기)을 더할 수 있게 한다. 무엇을 더할지는 관리자가 화면에서 정하고, 다시 시작하지 않는다.

- `extras` 뒤는 이 모듈의 모델, `in` 뒤는 그 문서에서 회사(`res.company`)까지 가는 연결이다. 점으로 이 모듈의 모델을 거쳐 갈 수 있다.
- **모듈의 조건, 계산, 규칙은 더한 항목을 읽지 못한다.** 이름이 없기 때문이다. 그래서 항목을 지워도 모듈이 멈추지 않는다.
- 양식, 목록의 열과 조건과 찾기, 보드의 묶기에는 마당이 저절로 붙인다. 화면에 적을 것은 없다.
- 값을 적으려면 문서를 고칠 권한이 있어야 한다. 읽는 것은 문서를 읽는 모두다.
- 더한 항목이 남아 있으면 모듈을 지울 수 없다. 먼저 항목을 완전히 지운다.
- 관리자에게 "회사마다 항목을 더할 수 있음"이라는 권한으로 보인다.

### 바깥에서 받고 보내기

```
talks inquiry.request for inquiry.user

sends inquiry.request to partner_id "답장 쓰기" for inquiry.user where state == "new"

receives inquiry.mail "메일로 온 문의" -> inquiry.request
  sender text required
  subject text
  body multiline
  do
    require ask.subject != empty else "제목이 없습니다."
    create inquiry.request (name: ask.subject, sender: ask.sender, body: ask.body)
```

모듈은 네트워크를 쓰지 못한다. 실제로 받고 보내는 것은 [연결 프로그램](CONNECTORS.md)이고, 관리자가 `바깥 연결`에서 일마다 허락해야 움직인다. 통째로 된 예는 [inquiry.mod](../madang/crates/mprogram/tests/files/inquiry.mod)다.

**`talks 모델 for 그룹, …`** 자기 모델의 문서에 바깥 사람과의 대화를 연다. 적은 그룹이 읽는다. 문서도 볼 수 있어야 한다. 모듈의 규칙은 대화를 읽지 못한다.

**`sends 모델 to 필드 "이름" for 그룹, … where 조건`** 보내는 버튼을 만든다.

- `필드`는 거래처(`res.partner`)로 가는 `link`다. 머리에 `reads res.partner: email`을 적는다. 비어 있으면 버튼이 보이지 않는다.
- 누르면 받는 사람과 주소를 보이고 제목과 내용을 묻는다. **글은 언제나 사람이 쓰고 사람이 보낸다.** 그사이 주소가 바뀌면 거절된다. 이메일 칸에 주소가 둘이거나 이름이 섞여 있어도 거절된다.
- `for`의 그룹은 `talks`에도 있어야 한다. 마당의 모델이면 그 모델에 대화가 있어야 하는데, 지금은 판매 주문(`sale.order`)에만 있고 메일로 보내는 단추도 이미 있다.
- 다른 버튼이나 규칙에서 보내는 문장은 없다.

**`receives 이름 "설명" -> 모델`** 바깥에서 온 것으로 자기 문서를 만든다.

- 이름은 `모듈.`으로 시작한다. 받는 값은 `이름 종류`이고 꼭 있어야 하면 `required`를 붙인다. 종류는 `text`(한 줄), `multiline`, `integer`, `number(자릿수)`, `yesno`, `date`다. 적지 않은 값이 오거나 종류가 다르면 `do`를 시작하기 전에 거절된다.
- `do`에서는 `ask.이름`으로 읽는다. `this`는 없다. `let`, `if`, `for each`, `require`, `set`, `create`만 쓴다. `->` 뒤의 모델을 **맨 바깥에서 꼭 한 번** `create`한다. 그 문서가 답이 된다.
- 연결의 계정으로 돈다. `find`는 그 계정이 볼 수 있는 것만 찾고, 볼 권한이 없는 모델이면 거절된다. 관리자가 연결에 그룹을 준다. 보낸 사람이 정말 그 사람인지는 모듈이 알 수 없다.
- 같은 모델에 `talks`가 있으면 `sender text required`, `subject text`, `body multiline`을 적어야 하고, 온 글이 대화에 저절로 적힌다.
- 같은 키로 다시 오면 `do`는 돌지 않고 앞의 문서를 답한다.

중지한 모듈은 받지도 보내지도 않는다.

## 4. 문장과 호출

| 문장 | 뜻 |
|---|---|
| `let 이름 = 식` | 이름을 붙인다. 바꾸지 못하고, 그 블록에서 이미 쓰는 이름은 다시 붙이지 못한다. `for each`와 `each`의 이름도 같다. `let t = stock.transfer(…)`처럼 호출의 결과도 받는다 |
| `require 조건 else "문구"` | 아니면 거절한다. 문구에는 값을 넣지 못한다. `'필드의 제목'`으로 시작하면 그 칸에 보인다 |
| `if 조건` … `else` | 나눈다 |
| `for each x in 목록` | 차례대로 하나씩. 32건까지이고 넘으면 거절한다 |
| `set 문서.필드 = 식` | 자기 모듈의 필드를 적는다. 자기 모델이거나 마당의 모델에 더한 것 |
| `create 모델 (필드: 식, …) as 이름` | 자기 모델의 문서를 만든다. `as`는 없어도 된다 |
| 호출 | `stock.transfer(…)` |
| `private` | 보이지 않는 금액을 다루는 블록(6절) |

### `stock.transfer`

입출고 하나를 만들고 **적은 수량 그대로** 완료한다. 결과는 그 입출고다. 날짜는 오늘이다.

| 인자 | 뜻 |
|---|---|
| `out` 또는 `in` | 창고에서 나가는지, 들어오는지. 이름 없이 맨 앞에 적는다 |
| `warehouse` | 창고. 사용자가 볼 수 있어야 한다 |
| `place` | 바깥 위치. 이 모듈이 심은 것만 된다 |
| `counter` | 재고의 반대쪽 계정. 금액이 0이 아니면 있어야 한다. 창고의 회사가 쓸 수 있어야 한다. 필드로 주고 그 필드에 `limit`이 있으면 마당이 그 조건을 지금 다시 본다. 사용자가 계정을 볼 권한은 없어도 된다 |
| `origin` | 근거로 보일 글 |
| `set` | 만든 입출고와 그 품목에 적을 이 모듈의 필드. 둘 가운데 그 필드가 있는 곳에 적는다 |
| `lines` | `each x in 목록: (…)`, 한 줄이면 `one (…)`, 몇 줄이면 `[(…), (…)]`. 하나마다 `product`, `quantity`, `unit`, 들어올 때는 `amount`도 줄 수 있다 |

- `amount`는 그 줄 전체의 금액이고 회사의 통화다. 단가로 바꾸지 않으므로 1원도 달라지지 않는다. 적지 않으면 그때의 평균 원가다. 통화의 단위에 맞지 않으면 반올림하고, 음수면 거절된다. `amount`를 주는 줄의 `quantity`는 0.001 이상이어야 한다.
- 재고가 모자라거나, 로트를 골라야 하거나, 단위 때문에 적은 수량과 완료한 수량이 다르면 거절된다. 이때의 문구는 마당이 정한다.
- 전표는 `app_valuation`이 적는다. 모듈은 전표를 만들지 못한다. 그날이 잠겨 있으면 첫 열린 날의 전표가 된다. 금액이 0이면 재고의 기록만 남고 전표는 없다.
- 줄 하나가 품목 하나다. 같은 상품을 두 줄로 적어도 합치지 않는다.
- `place`의 종류는 `stock.location`과 `stock.value`의 `kind`에 **둘 다** `option`으로 더해야 한다.

### `stock.cost`

`stock.cost(입출고 또는 입출고의 목록)`은 이 모듈이 `out`으로 내보낸 물건의 금액을 모든 줄에 걸쳐 더한 것이다. 0이거나 양수다. `private` 안에서만 쓴다.

## 5. 식

- **값:** `"글"`, `12`, `0.5`, `yes`, `no`, `empty`, `today`, `me`(지금 사용자), `my_company`, `my_companies`, `seed.이름`, `ask.이름`, `this`.
- **읽기:** `this.bom_id.material_id.name`. 비어 있는 연결을 지나면 `empty`다. 마당의 필드는 버튼에서는 **사용자의 권한으로** 읽고, 볼 수 없으면 거절된다. 자기 모듈이 선언한 필드는 `only_for`가 있어도 읽는다. 지키기와 반응은 머리의 `reads`에 적은 것을 모두 읽는다.
- **견주기:** `==`, `!=`, `<`, `<=`, `>`, `>=`, `in`(목록이나 `("a", "b")`). 양쪽의 형식이 같아야 한다. `empty`와는 무엇이든 `==`, `!=`로 견준다. 수는 비어 있지 않으므로 견주지 못한다.
- **잇기:** `and`, `or`, `not`. 왼쪽부터 보고 정해지면 멈춘다.
- 목록 뒤에 `.필드`를 적지 못한다. `each`로 하나씩 읽는다. 다만 `when`과 화면의 `step` 경로는 줄을 지날 수 있다.
- **셈:** `+`, `-`, `*`, `/`와 괄호. 셈은 소수 여섯 자리까지다. 정수는 필요하면 수가 된다. 0으로 나누거나 너무 크면 거절된다. `round(값, 자릿수)`는 반올림(0.5는 0에서 먼 쪽), `round(값, this.currency_id)`는 통화의 단위다.
- **목록:** `each x in 목록: 식`은 `sum(…)`, `all(…)`, `any(…)`의 안, `rows`, `lines`에만 적는다. `count(목록)`, `first(목록)`(없으면 `empty`), `min(a, b)`, `max(a, b)`(날짜도 된다).
- **찾기:** `find 모델 where 조건 order "…"`. 조건의 이름은 찾는 모델의 필드이고, 바깥 문서는 `this.`나 `let`의 이름으로 적는다. 볼 수 있는 것만 나온다. 결과는 32건까지이고 넘으면 거절된다. 하나만 쓸 때는 `first(find …)`이며 이때는 차례의 첫 하나만 읽으므로 넘어도 된다. 호출이나 셈의 결과에는 `.필드`를 바로 붙이지 못한다. `let`으로 이름을 붙인 뒤 읽는다.
- 선언의 `where`, `limit`은 이름을 바로 적는다(`state == "draft"`). 연결은 지날 수 있지만 `sum`, `find`는 쓰지 못한다. `limit`에서 `this`는 고르는 쪽의 문서다.

없는 것: `while`, 재귀, 사용자가 만드는 함수, 글을 자르고 잇기, 시각, 파일, 네트워크, 마당의 필드 쓰기, 전표 쓰기.

## 6. 보이지 않는 금액

작업자는 원가를 볼 수 없지만 원가를 넘기는 일은 해야 할 때가 있다. 그 일은 `private` 안에서만 한다.

```
let went = stock.transfer(out, …)
private
  stock.transfer(in, …, lines: each x in …: (product: …, quantity: …, unit: …, amount: stock.cost(went) + this.labour))
```

- 안에서는 `let`, `for each`, 호출만 쓴다. 숨은 금액은 호출의 `amount`에만 넘길 수 있다.
- 숨은 금액으로 하는 셈은 **더하기, 보이는 수를 곱하기, 보이는 수로 나누기, `sum`, `round`뿐이다.** 빼기, `min`, `max`, 숨은 금액끼리 곱하기, 숨은 금액으로 나누기는 없다. 되고 안 되는 것이 금액에 달려 있으면, 되는지를 보고 금액을 알아낼 수 있기 때문이다. 보이는 수는 0보다 작을 수 없다.
- 같은 까닭으로, 넘긴 금액이 통화의 단위에 맞지 않으면 거절하지 않고 반올림한다. 1원도 잃지 않으려면 나눈 것의 합이 맞는지 모듈이 살핀다. 금액을 정하는 줄의 수량은 0.001 이상이어야 한다.
- 보이는 수만의 셈도 `private` 안에서 잘못되면 "금액을 셈하지 못했습니다."로 거절된다.
- 숨은 금액으로 `if`, `require`, `find`, `set`, `create`를 할 수 없다. 블록 밖으로 나가지 않는다.
- 마당의 업무가 거절한 문구는 그대로 나간다.

## 7. 자기소개 (A2UI)

스토어와 관리 창구가 보일 모듈의 소개는 모듈이 A2UI로 적는다. 파일의 끝에 둔다. `about` 다음은 들여 쓴 JSON이고, A2UI 1.0의 `createSurface` 메시지 하나다. 카탈로그는 마당의 것이다([CATALOG.md](CATALOG.md)).

```
about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["what", "how"]},
      {"id": "what", "component": "Text", "text": "손님에게 준 견본을 재고에서 빼고, 그 값을 판촉비로 적습니다."},
      {"id": "how", "component": "Section", "title": "쓰는 차례", "columns": 2, "children": ["one", "two"]},
      {"id": "one", "component": "Field", "label": "1. 견본을 적습니다", "value": "받는 곳, 상품, 수량"},
      {"id": "two", "component": "Field", "label": "2. 보냅니다", "value": "재고와 장부에 함께 적힙니다"}
    ]}}
```

- **쓸 수 있는 부품:** `Text`, `Icon`, `Row`, `Column`, `List`, `Card`, `Tabs`, `Divider`, `Section`, `Field`, `Badge`, `Notice`.
- **쓸 수 없는 것:** 행동(`event`), 함수, 링크, 그림과 소리의 주소, `Icon`의 `svgPath`. 하나라도 있으면 파일 전체가 거부된다. 글은 그대로 적거나, `createSurface` 안의 `"dataModel": {…}`에 두고 `{"@path": "/이름"}`으로 가리킨다.
- 부품은 100개, 글은 모두 합해 20,000자까지다.
- **이름, 제작자, 버전, 필요한 권한, 경고는 소개에 맡기지 않는다.** 마당이 머리에서 읽어 소개와 떨어진 자리에 스스로 보인다. 모듈이 "권한이 필요 없습니다"라고 적어도 진짜 목록이 옆에 있다.
- 같은 소개가 스토어의 자세히 보기, 넣기 전의 확인, 넣은 뒤의 모듈 화면에 나온다. 목록에는 머리의 `summary`가 나온다.

업무 화면은 A2UI로 바로 적지 않는다. 2절의 선언을 마당이 A2UI로 바꾼다. 그래야 볼 권한이 없는 값이 빠지고, 저장과 버튼이 늘 같은 검사를 거친다.

## 8. 한도

거래 하나에 20,000단계와 호출 128번. 읽기와 셈 하나가 한 단계다. `stock.transfer`, `stock.cost`, `find`, `set`, `create`, 대화에 적기가 저마다 호출 한 번이다. 줄의 수는 호출의 수에 들지 않는다. 마당의 업무가 일으킨 다른 규칙도 같은 한도에서 뺀다. 넘으면 거절되고 거래는 되돌아간다. `for each`와 `each` 하나, 찾기의 결과는 저마다 32건, 식과 블록은 32겹까지다. `a + b + c`나 `a and b and c`처럼 이어 적은 것도 하나마다 한 겹이다. 찾기 하나가 살펴보는 문서는 10,000건, 규칙이 읽는 값은 거래 하나에 모두 1 MiB까지다.

## 9. 폴더로 나누기

모듈이 길어지면 폴더에 나누어 쓰고, 묶음 하나로 만들어 넣는다. 할 수 있는 일은 파일 하나일 때와 같다. 까닭과 형식은 [BUNDLES.md](BUNDLES.md)에 있다.

```
samples/
  module.mod         머리(1절)와 part 줄. 다른 선언은 적지 않는다
  models/gift.mod    나머지 선언과 규칙. 몇 개로든 나눈다
  rules/gift.mod
  about.a2ui         7절의 about 아래에 적는 JSON
```

`module.mod`의 머리에 부분을 **읽을 차례대로** 적는다. 따옴표는 쓰지 않는다.

```
  part models/gift.mod
  part rules/gift.mod
```

- 경로는 영문 소문자, 숫자, `_`, `-`, `.`이고 폴더는 두 겹까지다. 부분의 이름은 `.mod`로 끝난다.
- 파일 하나는 128 KiB, 모두 64개, 묶음은 512 KiB까지다. 줄바꿈은 LF다.
- 이름은 모듈 전체에서 하나다. 다른 부분에 선언한 것을 그냥 쓴다. 모델 하나를 두 부분에 나누어 적지는 못한다.
- 문제는 `모듈 → 파일 → 규칙 → 줄`로 나온다.

```sh
madang --bundle-module samples --output samples.madang
```

넣을 때와 같은 검사를 하고, 틀리면 묶음을 만들지 않는다. 기대는 파일 모듈은 `--with-module 파일`로 준다. 만든 파일은 관리 창구의 "모듈"에서 올린다. 화면 없이 넣으려면 이름을 `이름.madang`으로 해서 자료 폴더의 `modules`에 두고 허락한다.

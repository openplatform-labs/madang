# app_job API

수주한 일을 프로젝트로 두고 작업으로 나누고, 작업마다 예산을 세우고, 진척과 일정을 적고, 한 만큼 고객에게 청구하고, 끝나면 얼마가 남을지 내다본다. 주문, 발주, 입출고, 전표의 줄이 어느 작업의 것인지 말하고, 작업마다의 약정과 실적은 그 문서들에서
셈한다. **실적은 전기된 전표 줄의 합이고 따로 적어 두지 않는다.** 왜 이렇게 했는지는 [설계](../../../docs/PROJECTS.md)에 있다.

```rust
use app_job::{MANAGER, MODULE, OF, OWNER, USER, budget, claim, control, cost, demo, element, forecast, job, outlook, overrun, progress, schedule, site, snapshot, time};
```

`MODULE`은 `app_sale`, `app_purchase`, `app_valuation` 뒤에 둔다. 앞의 모듈은 이것을 모른다.

## 모델

| 모델 | 무엇 |
|---|---|
| `job.job` 프로젝트 | `name`, `code`(`J2612-00001`), `partner_id`, `user_id` 책임자, `member_ids` 함께 하는 사람, `company_id`, `state`(`open`, `done`), `date`, `due`, `element_ids`, `cost_ids`, `total_id` 모두를 더한 `job.cost`. 셈: `ends` 끝날 것으로 보는 날, `is_late` 납기를 넘김. 행동 `finish` 준공, `reopen`, `issue` 자재 투입, `schedule` 일정, `record` 월말 손익 기록 |
| `job.element` 작업 | `job_id`, `parent_id`, `sequence`, `name`, `kind_id` 비목. 셈: `number`(`1.2.3`), `place` 나무의 차례, `is_leaf` 맨 아래인가, `level`, `is_sum`. 진척: `way`(`quantity`, `steps`, `tasks`, `direct`), `goal`, `goal_unit`, `step_ids`, 셈 `percent`, `measured_on`, `begun_on`, `finished_on`. 일정: `days` 기간, `start_set` 고정한 시작일, `before_ids`, 셈 `starts`, `ends`, `is_late`, `is_clash`. 행동 `measure` 진척 적기 |
| `job.progress` 진척 | 잰 것 하나. `element_id`, `date`, `way`, `done`, `percent`, `step_ids`, `what`, `note` 근거, `by_id`. 고치거나 지우지 않는다 |
| `job.step` 단계 | `element_id`, `name`, `share` 몫. 모두 더해 100 |
| `job.link` 작업의 앞뒤 | `after_id`, `before_id` 먼저 끝나야 하는 작업, `lag` 여유(일) |
| `job.time` 투입 시간 | `element_id`, `date`, `user_id`(비면 이름 없는 인원), `hours`, `grade_id`, `rate` 그날의 표준 단가, `cost` |
| `job.grade`, `job.rate` 직급과 표준 단가 | 사람과, 날짜부터의 단가. 개인의 임금이 아니다 |
| `job.outlook` 남은 예상 | 사람이 적은 것. `rest`, `upto` 그때 쓴 돈과 쓸 돈까지 더한 끝의 금액, `is_off` 예산에서 셈하기로 되돌림, `note` 까닭 |
| `job.snapshot` 월말 손익 기록 | `job_id`, `date` 기준일, `by_id`, `made_on`, `note`, `line_ids`, `total_id`. 봉인한다 |
| `job.snapshot.line` | 작업마다 한 줄과 모두. `job.cost`의 숫자를 그날 것으로 적어 둔다 |
| `job.kind` 비목 | 재료비, 노무비, 외주비, 경비로 시작한다. 관리자가 더한다 |
| `job.cost` 작업별 실적 | 작업마다 한 줄, 프로젝트마다 `is_total`인 한 줄. 저절로 생긴다. `promised` 약정, `kept` 확보한 자재, `spent` 실적, `labour` 투입 노무, `known` 넷의 합, `budget` 승인한 예산, `left` 남은 예산, `is_over` 이 작업이나 아래 하나라도 넘었나. `percent`, `earned` 기성고, `rest` 남은 예상, `is_said` 사람이 적었나, `final` 예상 완료 원가, `contract`, `profit`. 위 작업은 아래를 더한 것이다. **숫자는 비어 있을 수 없어 모르는 것도 0이다.** `is_weighed`(진척), `is_foreseen`(남은 예상과 그 뒤)이 아닌지를 말한다. 행동 `expect`, `reckon`. `order_line_ids`, `cost_line_ids`는 그 숫자를 이룬 줄이다 |
| `job.budget` 실행예산 | `job_id`, `reason`, `state`(`draft`, `waiting`, `approved`), `turn` 차수(0이 첫 예산), `approved_by_id`, `approved_on`, `line_ids`, `total`. 행동 `ask`, `approve`, `back` |
| `job.budget.line` 작업별 예산 | `element_id`, `amount`(변경이면 늘리거나 줄이는 만큼), `note`, `before` 앞의 예산 |
| `job.overrun` 예산을 넘는 발주 | `order_id`, `element_id`, `amount` 이번 발주, `budget`, `over` 넘는 금액, `state`(`asked`, `approved`, `rejected`, `noted`, `seen`, `dropped`). 행동 `approve`, `reject`, `see` |
| `job.claim` 기성 청구 | `job_id`, `order_id` 계약, `turn` 차수, `date`, `state`(`draft`, `asked`, `accepted`), `held_percent`, `invoice_id`, `invoice_state`, 합계 `contract`, `before`, `upto`, `claimed`, `agreed`, `percent`, 그리고 `deducted` 선급금, `held` 유보금, `receivable` 이번에 받을 돈(세금 제외), `tax`, `payable`. 행동 `ask`, `accept`, `bill`, `back` |
| `job.claim.line` 기성 청구의 품목 | 계약의 품목마다 한 줄. `contract`, `before` 앞에서 청구, `percent`와 `upto` 누계, `claimed` 이번 기성, `agreed` 인정받은 기성 |

금액은 `job.cost`, 예산, 기성, 남은 예상, 월말 기록의 모델과 `job.time`의 책임자만 보는 필드에만 있다. 작업을 볼 수 있는 사람과 금액을 볼 수 있는 사람이 다르기 때문이다. 새 금액도 `job.element`가 아니라 여기에 둔다.

## 줄의 작업 `job_element_id`

`OF`는 `purchase.order.line`, `sale.order.line`, `stock.move`, `account.move.line`에 있다. 비어 있어도 된다.

- **다른 줄에서 나온 줄은 언제나 그 줄과 같은 작업이다.** 발주 → 입고와 청구서, 주문 → 출고와 송장, 청구서 → 환불, 입출고 → 반품과 재고 전표,
  발주 → 매입 가격 차이, 전표 → 역분개. 저절로 적히고, 다르게 적으면 거절한다.
- 맨 아래 작업에만 붙는다. 문서가 있는 작업 아래에는 작업을 둘 수 없다. 회사가 다르면 거절한다.
- 주문과 발주의 품목은 입출고했거나 전기한 것이 없을 때까지 바꿀 수 있다. 그때 초안 청구서와 예정된 입출고도 함께 바뀐다.
- 전기한 전표 줄과 끝난 입출고의 작업은 바꿀 수 없다. 초안으로 되돌리면 바꿀 수 있다. 전기할 때의 작업을 따로 적어 두므로 `Db::audit`도 어긋난 것을
  찾는다.
- 준공한 프로젝트에는 새로 붙일 수 없다. 그 프로젝트의 문서에서 나온 청구서, 환불, 반품은 된다.
- 재고 계정의 줄에는 붙지 않는다. 재고는 누구의 비용도 아니다.

앞 모듈이 새 문서를 만들어 이런 줄을 낳으면, 어디에서 나왔는지를 말하는 필드를 `axis.rs`의 목록에 더한다.

## 셈

| 말 | 어디서 |
|---|---|
| 약정 | `app_purchase::line::promised`. 확정한 발주에서 재고로 두는 물품은 받지 않은 것, 나머지는 전기한 청구서가 없는 것. 초안은 아무것도 바꾸지 않는다 |
| 확보한 자재 | (받은 수량 − 창고에서 나간 수량) × 받은 금액의 평균. 0보다 작아지지 않는다 |
| 실적 | 전기한 줄에서 계정 종류가 `cost::COSTS`(매출원가, 판매비와관리비, 영업외비용)인 것의 차변 − 대변 |

| 투입 노무 | `job.time`의 시간 × 그날의 표준 단가. **장부에 없는 금액이라 실적에 넣지 않고 따로 보인다** |

`cost::figures(tx, element)`는 맨 아래 작업 하나의 넷을 준다. `figures_on(tx, element, Some(day))`는 그날까지의 날짜가 적힌 것만 센다. **사용자의 권리를 보지 않으므로** 보이기 전에 `job.cost`의 그 줄을 읽을 수 있는지 묻는다.

세금은 빼고 회사 통화로 센다. 주문한 것보다 많이 받거나, 창고의 평균 단가가 산 값과 다르거나, 청구 단가가 다르면 `known`은 발주한 금액과 다르다. 그것이 맞는
값이다.

## 실행예산

`budget::ask`, `budget::approve`가 부탁하고 승인한다. **부르는 쪽이 승인할 권한을 먼저 본다.** 화면에서는 프로젝트의 행동 `plan`이 맨 아래 작업마다 한 줄인 초안을
연다. 금액이 0인 줄은 부탁할 때 없어진다.

- **승인한 예산은 고치거나 지울 수 없다.** 프로그램의 권한으로도 같다. 승인할 때의 내용을 `seal`에 적어 두고 제약이 견주므로 `Db::audit`도 본다. 바꿀 때는 까닭을 적은 새
  `job.budget`을 승인한다. 예산은 승인한 것을 모두 더한 것이다.
- 승인을 기다리는 동안에도 고칠 수 없다. `back`으로 되돌린다.
- 맨 아래 작업에만 세운다. 금액을 적은 작업 아래에는 작업을 둘 수 없다. 작업의 예산이 0보다 작아지는 변경은 거절한다.

`budget::of(tx, element)`는 맨 아래 작업의 예산이다. 승인한 예산이 없는 프로젝트면 `None`이고, 있는데 그 작업이 빠져 있으면 0이다. `figures`처럼 사용자의 권리를 보지
않는다.

## 진척 `progress`

`progress::write(tx, element, date, &Said, note)`가 하나를 적는다. **부르는 사람의 권한으로 돈다.** `Said`는 `Done(한 수량의 누계)`, `Steps(끝난 단계 모두)`, `Direct(비율)`, `Tasks`(팀이 끝낸 만큼)이다. `standing(tx, element, day)`가 그날의 진척이다.

- 맨 아래 작업에만 적는다. 위 작업은 예산으로 무게를 둔 평균이고 예산이 없으면 모른다.
- 레코드를 바로 만들어도 같다. 작업에 정한 방법과 다르거나, 비율이 수량이나 단계에서 셈한 것과 다르거나, 적은 사람이 자기가 아니면 거절한다.
- 비율을 직접 적는 것은 그 프로젝트의 책임자와 관리자뿐이고 근거가 있어야 한다. 수량과 단계는 함께 하는 사람도 적는다.
- `tasks`는 뒤 모듈이 센다. `Builder::tally(element::MODEL, Tally { model, link, done, all })`로 세는 문서와 작업에 둔 정수 필드 둘을 알리면, 수가 바뀔 때 `app_job`이 비율을 적는다. 모듈 파일은 [`counts`](../../../docs/MODULE_LANGUAGE.md#진척에-셈하기)로 한다. 일을 작업에 이을 때 책임자, 함께 하는 사람, 관리자인지 묻는다. 끝낼 때는 묻지 않고, 적은 사람은 일을 끝낸 사람이다. 준공한 프로젝트에는 적지 않고 다시 열 때 적는다. 세는 모듈이 없으면 고를 수 없다. 이어진 일이 있는 작업은 나눌 수 없다.
- 같은 날로 다시 적으면 나중 것으로 센다. 적은 것은 남는다. 수량의 비율은 내림이라서 다 하기 전에는 100이 되지 않는다.
- **쓴 돈은 진척을 바꾸지 않는다.** 100%가 된 날이 `finished_on`이다.
- 기성 청구의 새 차례는 이 진척을 누계로 가져와 시작한다. 계약의 품목이 모두 한 작업에 적혀 있으면 그 작업이 아니라 프로젝트 전체의 진척이다(예산이 있을 때). 앞에서 청구한 것보다 작으면 앞의 것이다. 사람이 고칠 수 있다.

## 일정 `schedule`

`schedule::spans(tx, job, today)`가 모든 작업의 날짜를 셈한다. 저장하지 않으므로 날이 바뀌면 저절로 달라진다.

- 시작은 고정한 날, 없으면 앞의 작업이 모두 끝난 다음 날(+ `lag`), 앞이 없으면 프로젝트의 시작일이다. 끝은 시작 + `days` − 1이다. 쉬는 날도 센다.
- 끝날 날이 지났는데 100%가 아니면 `is_late`이고 오늘 끝나는 것으로 보아 뒤를 민다. 끝난 작업은 끝난 날에 끝난다.
- **고정한 날은 움직이지 않는다.** 앞이 더 늦게 끝나면 `is_clash`로 알리기만 한다.
- `days`가 없으면 날짜가 없다. 앞뒤가 돌고 도는 것과 다른 프로젝트의 작업은 거절한다.

## 예상 `forecast`, `outlook`

`forecast::forecast(tx, element, day, step)`가 맨 아래 작업 하나를, `together(&[..])`가 여럿을 더해 준다. **사용자의 권리를 보지 않는다.** 여기서는 모르는 것이 `None`이다.

- 남은 예상 = 예산 − (약정 + 확보 + 실적 + 투입 노무). 0보다 작아지지 않고, 진척이 100%면 0이다. 예산도 없고 사람이 적은 것도 없으면 모른다. 하나라도 모르면 합계도 모른다.
- 사람이 적으면(`outlook::say`) 그때의 `upto`를 끝의 금액으로 삼는다. 그래서 나중에 발주하면 남은 예상이 그만큼 저절로 준다. `None`을 적으면 예산으로 돌아간다.
- 예상 이익 = 계약 − 예상 완료 원가. 계약은 이 작업이 적힌 확정한 주문의 금액이고, 주문에 적힌 작업에만 붙으므로 이익은 프로젝트 전체로만 뜻이 있다.

## 월말 손익 기록 `snapshot`

`snapshot::record(tx, job, date, note)`가 끝난 날 하나의 숫자를 적고 봉인한다. **봉인한 것은 프로그램의 권한으로도 고치거나 지울 수 없고** `Db::audit`가 본다.

- 기록한 날까지는 진척, 시간, 남은 예상을 더 적거나 고치거나 지울 수 없다. 준공한 프로젝트에서는 날짜와 상관없이 그렇다. 같은 날로 다시 기록하면 나란히 남는다.
- **장부는 막지 않는다.** 기록한 뒤 그달의 전표를 전기하면 장부와 기록이 달라진다. 마감한 뒤에 기록한다.
- 누르는 것은 사람이다. 정한 시각에 저절로 만들지 않는다. 지난달 기록이 없으면 책임자의 `오늘`에 나온다.

## 예산을 넘는 발주 `control`

회사의 설정 `job_budget_rule`(`control::RULE`)이 정한다. 관리 창구의 회사 화면에 있다.

| 값 | 하는 일 |
|---|---|
| `tell` 알리기(처음) | 발주한다. `job.overrun`이 `noted`로 생겨 책임자의 `오늘`에 나온다 |
| `approve` 승인받기 | 거절한다. 발주의 행동 `ask_budget`으로 부탁하고, `job.manager`가 승인한 뒤 다시 발주한다 |
| `block` 막기 | 거절한다. 예산을 바꿔야 발주한다 |

- 발주의 상태와 줄의 `book_untaxed`, 작업이 바뀔 때 묻는다. 버튼에 걸지 않았으므로 **무엇이 확정하든 같다.** 줄에 통과한 금액(`job_passed`, 아무도 못 본다)을 적어 두고 작업마다
  그보다 커졌을 때만 묻는다.
- 견주는 것은 `figures(..).all() > budget::of(..)`이고 작업마다 본다.
- 승인은 그 발주, 그 작업에서 `over`만큼까지다. 발주를 취소하면 `dropped`가 된다.
- 발주하는 사람은 발주의 `job_budget_state`(`control::STANDING`)로 넘었는지만 안다. 거절하는 말에는 품목의 이름만 있고 작업의 이름과 금액이 없다.

## 기성 청구 `claim`

`claim::open(tx, job, order)`가 계약의 품목마다 한 줄인 차례를 만들거나 끝나지 않은 것을 준다. `ask`, `accept`, `bill`, `back`이 다음 걸음이고, **부르는 사람의 권한으로 돈다.**
송장을 만드는 일만 권한 없이 한다. `release(tx, job, date)`는 **부르기 전에 책임자인지 본다.**

- 줄이 되는 것은 확정하고 마감하지 않은 주문에서 이 프로젝트의 작업이 적힌, 금액으로 청구하는 품목이다(`app_sale::line::is_by_amount`). 그런 품목은 `is_claimed`가 되어 주문에서 송장을 만들 수 없고 `오늘`의 "청구할 주문"에도 나오지 않는다. 작업을 지우면 다시 주문에서 청구한다.
- 이번 기성은 누계 − 앞에서 청구한 것이다. 앞에서 청구한 것은 그 품목의 `invoiced_amount`라서 작업을 적기 전에 주문에서 만든 송장도 들어간다. 0과 남은 금액 사이여야 한다.
- `ask`는 계약과 송장을 다시 읽는다. 바뀌었으면 줄을 고치고 `false`를 주며 청구하지 않는다.
- `accept`는 `billing::create`에 `Deposits::InStep`을 주어 초안을 만들고 `held`를 적는다. 유보금은 누계 × 유보율에서 살아 있는 앞 송장의 유보금을 뺀 것이다.
- 청구한 뒤에는 누계를, 인정받은 뒤에는 아무것도 고칠 수 없다. 작성 중일 때만 지운다. 줄을 다른 청구로 옮길 수 없다.
- 송장이 생기기 전의 금액은 `billing::preview`가 셈한다. 생긴 뒤에는 송장의 것을 그대로 보인다.

## 자재 투입 `site`

- 위치 "프로젝트 현장"(`site::place`, 종류 `job`)과 계정 "프로젝트 원가"(`site::account`, 5050이 비어 있으면 5050)를 만든다.
- 현장으로 나가거나 거기서 돌아오는 품목에는 작업이 있어야 한다. 상대 계정은 저절로 정해진다. 누가 만든 입출고든 같다.
- 행동 `issue`는 그 프로젝트의 몫으로 받아 남은 자재를 보이고 출고를 부탁한다. 창고가 끝내야 실적이 된다. 다른 재고를 쓸 때는 창고에서 출고를 적고 도착
  위치를 "프로젝트 현장"으로 한다.
- **확보는 예약이 아니다.** 같은 물품을 기다리던 다른 출고가 먼저 가져갈 수 있다. 창고에서 "먼저 배정"을 누르면 프로젝트가 먼저 받는다.

## 그룹

| 그룹 | 하는 일 |
|---|---|
| `job.user` 수주 프로젝트 | 책임자이거나 함께 하는 프로젝트와 작업, 일정을 보고, 수량이나 단계로 재는 진척과 자기 시간을 적는다. **금액은 보지 못한다** |
| `job.owner` 수주 프로젝트 책임 | 책임자인 프로젝트를 만들고 나누고, 예산을 짜서 승인을 부탁하고, 기성을 청구하고, 진척과 남은 예상, 이름 없는 인원의 시간을 적고, 월말 손익을 기록하고, 그 약정과 실적, 예산을 넘은 발주, 그것을 이룬 발주 품목과 전표 줄, 계약한 주문을 본다 |
| `job.manager` 수주 프로젝트 관리 | 회사의 모든 프로젝트. 예산과 예산 초과의 승인. 비목, 직급과 표준 단가 |

구매, 영업, 창고, 장부 조회는 자기 문서에 고를 수 있게 회사의 프로젝트와 작업의 이름을 본다. `job.cost`는 보지 못한다. 이름은 `private_names()`라서 그 밖의
사람에게는 "비공개"다. `job.cost`, 예산의 모델 셋, 기성의 모델 둘, 시간과 단가, 남은 예상, 월말 기록은 `secret_model`이라서 파일로 온 모듈의 규칙이 읽지 못한다.

**이름에 "수주"가 붙은 까닭:** 파일 모듈 [프로젝트](../../../extensions/packages/project)에도 "프로젝트 책임"이라는 그룹이 있다. 관리자는 그룹을 이름으로 고르므로
이름이 같으면 엉뚱한 권한을 준다.

## 화면

레일의 `job` 수주 프로젝트(맨 위. `app_base`가 자리를 갖고 있다), 목록과 폼 `job.job`, `job.element`, `job.cost`, `job.budget`, `job.overrun`, `job.claim`, `job.snapshot`, `job.time`, 설정의 `job.kind`, `job.grade`. `job.element`의 목록은 간트로 열린다. 묻는 창 `job.measure`, `job.expect`, `job.record`, `job.issue`, `job.back`, `job.reject`, `job.claim`, `job.release`. `오늘`의 카드 `job.budget` 승인할 예산, `job.overrun` 예산 초과 승인, `job.over` 예산을 넘은 발주, `job.claim` 청구할 기성(작성 중이고 청구일이 된 것), `job.measure` 이번 주에 진척을 적지 않은 작업, `job.record` 지난달 손익을 기록할 프로젝트. 회사에
프로젝트가 하나라도 있으면(`res.company.has_jobs`) 주문, 발주, 입출고, 전표의 표에 "작업" 열이 나온다. 거래 내역의 "작업 없는 비용"은 아직 붙지 않은
비용이다.

## 아직 없는 것

일하는 날의 달력(쉬는 날도 기간에 든다), 간트에서 끌어 옮기기, 시간의 승인, 정한 시각에 저절로 하는 월말 기록. 지난 날짜의 약정은 발주의 **지금** 수량과 단가로 센다. 이미 받았거나 청구받은 발주에 나중에 작업을 붙이는 길도 없다. 외화를 갚을 때의 환차는 작업에 들지 않는다.

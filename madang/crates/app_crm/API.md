# app_crm API

문의, 기회, 수주와 실주, 영업팀이다. 파는 사람의 권한도 여기서 정하고 `app_sale`이 그대로 쓴다.

```rust
use app_crm::{ALL, MANAGER, MODULE, OWN, demo, lead, lost_reason, own_or_nobodys, period, sellers, stage, tag, team};
```

`MODULE`은 `app_base` 다음에 둔다. 아래 함수는 모두 첫 인자로 `tx: &mut Tx`를 받는다(생략해 적음).

## 권한

| 그룹 | 하는 일 |
|---|---|
| `OWN` `sales.own` 본인 영업 | 담당자가 자신이거나 비어 있는 문서를 만들고 보고 고친다 |
| `ALL` `sales.all` 전체 영업 | 위에 더해 모두의 문서. 지우지는 못한다 |
| `MANAGER` `sales.manager` 영업 관리 | 위에 더해 삭제, 영업팀, 단계, 실주 사유, 그리고 `PARTNER_MANAGER` |

첫 관리자는 `MANAGER`를 받는다. `app_sale`의 문서도 같은 규칙을 쓴다. `user_id`가 있는 모델이면 이렇게 적는다.

```rust
.permit(OWN, "cru", own_or_nobodys())
.permit(ALL, "cru", Domain::All)
.permit(MANAGER, "crud", Domain::All)
.restrict("crud", in_my_companies())
```

- `sellers() -> Domain`: 담당자로 고를 수 있는 사람. `many2one("담당자", "res.users").limit_to(sellers())`.
- `period::month_so_far(&mut tx, 모델, 조건, 날짜 필드, 금액 필드) -> Res<Option<MonthSoFar>>`: 이번 달의 합계, 건수, 지난달과 견준 추이. `app_sale`의 오늘 화면도 쓴다.
- `period::since()`, `period::until()`: 보고서의 시작일(지지난달 1일)과 종료일(오늘). `period::within(params, "confirmed_on") -> Res<Domain>`가 그 사이의
  레코드를 고른다.
- 본인 영업은 다른 사람의 기회가 **있다는 것도** 알면 안 된다. 계산 필드, 제약, 훅은 `sudo`로 돌므로 거기서 기회를 세거나 더하지
  않는다. 거래처, 팀, 단계에 건수나 합계 필드를 두지 않는 까닭이다. 숫자는 `tx.group`, `tx.count`로 화면을 그릴 때 구한다.

## 기회 `lead::MODEL` = `crm.lead`

거래처가 비어 있으면 문의, 있으면 기회다. 둘은 한 모델이고 목록만 다르다.

| 필드 | 뜻 |
|---|---|
| `name`, `code` | 제목, 번호 `O2612-00001` |
| `kind` | `inquiry` 문의, `chance` 기회. `partner_id`에서 계산되고 저장된다 |
| `state` | `open` 진행 중, `won` 수주, `lost` 실주. `mcalc::ledger::Document::Lead`의 상태이고 아래 함수로만 바꾼다 |
| `stage_id` | 단계. 끝난 뒤에도 끝난 때의 단계가 남는다 |
| `column_id` | 보드의 칸. 진행 중이면 `stage_id`, 끝났으면 `stage::won`이나 `stage::lost` |
| `probability` | 성공 확률(정수, %). 단계의 값에서 오고 고칠 수 있다. 수주는 100, 실주는 0 |
| `expected_revenue`, `weighted` | 예상 매출(0 이상, 1조 미만), 확률을 곱한 매출. 통화는 `currency_id`(회사의 통화) |
| `partner_id`, `commercial_id` | 거래처, 그 대표 거래처(저장). 청구지와 배송지는 고를 수 없다 |
| `company_name`, `contact_name`, `email`, `phone` | 문의한 사람. 거래처를 정하면 거래처의 것을 따르고, 거래처에 없으면 적은 대로 남는다. 거래처를 바꾸거나 비우면 앞 거래처에서 온 것은 함께 사라진다(`contact_from_id`) |
| `user_id`, `team_id` | 담당자, 영업팀. 팀은 담당자를 따라 정해지고 고칠 수 있다 |
| `next_action`, `next_date` | 다음 행동과 할 날. 둘 다 있거나 둘 다 비어 있다. 끝나면 비워진다 |
| `who`, `next_step` | 목록 `crm.step`에 보이는 거래처(없으면 회사 이름, 그것도 없으면 연락처 이름)와 다음 행동(열린 기회에 없으면 "다음 행동 없음"). 저장되지 않는다 |
| `next_state`, `next_text` | 할 일이 정해지지 않았으면 `none`, "견적 보내기 (2일 지남)". 저장되지 않는다 |
| `date`, `close_date`, `closed_on` | 접수일, 수주 예정일, 끝난 날 |
| `lost_reason_id` | 실주 사유. 되살리면 비워진다 |
| `stage_since`, `active_on` | 단계에 들어온 날, 마지막 움직임(값이 바뀌거나 메모를 남긴 날) |
| `tag_ids`, `is_important`, `note`, `company_id` | |
| `merged_into_id` | 합쳐져 곧 지워질 때만 적힌다. 아래 "합치기" |

| 함수 | 뜻 |
|---|---|
| `lead::win(&[id]) -> Res<()>` | 수주로 닫는다. 거래처가 없으면 `Invalid`. 대표 거래처에 `is_customer`를 켠다 |
| `lead::lose(&[id], reason, note) -> Res<()>` | 실주로 닫는다. `note`는 비어 있어도 된다 |
| `lead::reopen(&[id]) -> Res<()>` | 끝난 때의 단계로 되살린다. 확률은 단계의 값으로 돌아간다 |
| `lead::STALLED_AFTER` | 다음 행동 없이 이만큼(14일) 지나면 "오래 멈춤" |

셋 다 상태가 맞지 않으면 `Invalid`이고 부른 사람의 권한으로 돈다. 이미 수주한 기회에 `win`을 부르면 거절되므로, 먼저 `state`를
본다. 다른 문서 때문에 닫을 때는 `tx.may_record(lead::MODEL, id, Access::Update)`도 먼저 본다.

행동의 이름: `convert` 기회로 바꾸기, `take` 내가 맡기, `assign` 담당자 바꾸기, `finish_step` 행동 마치기, `plan_step` 다음 행동
정하기, `win`, `lose`, `reopen`, `merge` 합치기, `move` 단계 옮기기(보드와 폼의 단계 줄. `value`가 칸의 번호).

### 합치기

남는 기회의 빈칸을 다른 기회에서 채우고, 태그와 메모와 이력의 메모를 모은 뒤 다른 기회를 지운다. 기회를 가리키는 문서를 가진
모듈은 지워지기 전에 자기 문서를 옮긴다.

```rust
b.extend(app_crm::lead::MODEL).on_change(&["merged_into_id"], move_orders).done()?;

fn move_orders(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(stays) = tx.link(lead::MODEL, *id, "merged_into_id")? {
            let orders = tx.search(MODEL, field("lead_id").eq(*id))?;
            tx.write(MODEL, &orders, vals! { "lead_id" => stays })?;
        }
    }
    Ok(())
}
```

## 영업팀 `team::MODEL` = `crm.team`

`name`, `user_id`(팀장), `member_ids`, `company_id`(비면 모든 회사), `sequence`, `active`. 처음에 "영업팀" 하나가 있다.

- `team::of(user: Option<i64>, company: Option<i64>) -> Res<Option<i64>>`: 이 사람의 문서가 갈 팀. 속한 팀, 이끄는 팀, 회사에 하나뿐인
  팀의 차례로 찾는다. 계산 필드에서 쓸 때는 `.reads(team::READS)`를 붙인다.

## 단계 `stage::MODEL` = `crm.stage`

`name`, `sequence`, `probability`, `is_folded`, `team_ids`(비면 모든 팀), `active`, `result`. 처음에 접수, 상담, 제안, 협상이 있다.

**`result`가 `open`인 것만 진짜 단계다.** 보드 끝의 "수주"와 "실주" 칸도 이 모델의 기록이고, 바꿀 수 없다.

| 함수 | 뜻 |
|---|---|
| `stage::won()`, `stage::lost() -> Res<i64>` | 끝의 두 칸 |
| `stage::of_team(team: Option<i64>) -> Res<Vec<i64>>` | 이 팀이 쓰는 단계, 차례대로 |
| `stage::first(team: Option<i64>) -> Res<i64>` | 새 기회가 서는 단계 |

## 태그 `tag::MODEL` = `crm.tag`, 실주 사유 `lost_reason::MODEL` = `crm.lost_reason`

태그는 `name`, `active`이고 `OWN`도 만들 수 있다. 주문에도 쓴다. 실주 사유는 `name`, `sequence`, `active`이다.

## 화면의 자리

| 목록 | 내용 |
|---|---|
| `crm.lead` 기회 | 거래처가 있는 것. 보드로 열린다. `Outcome::OpenList`와 찾기는 여기로 온다 |
| `crm.step` 다음 행동 | 진행 중인 기회와 문의를 할 날의 차례로. 레일의 숫자는 내가 오늘까지 할 것 |
| `crm.inquiry` 문의 | 거래처가 없는 것. 레일의 숫자는 아직 손대지 않은 것 |
| `sales.setup` | 기준 정보 아래의 묶음 "영업 설정": 영업팀, 단계, 태그, 실주 사유. 파는 일의 설정은 여기에 더한다 |

기회와 문의의 목록은 진행 중인 것만 켜진 채로 열린다. 기회 폼의 섹션은 `main`, `next`, `contact`, `more`이고 문서 흐름의 첫 걸음
`lead`가 있다. 견적은 이렇게 잇는다.

```rust
s.change_form(lead::MODEL, |form| {
    form.next_when("quote", field("state").eq("open"))
        .step(Step::new("quote", "견적", "order_ids").hint("아직 견적이 없습니다."))
});
```

거래처 폼에는 `child_ids` 다음에 줄 목록 `lead_ids`(읽기만, `OWN` 이상)가 있다.

**`tx.links`는 볼 수 없는 기록의 번호까지 준다.** `lead_ids`를 세거나 보여 줄 때는 `tx.may_record`로 거르거나
`tx.search(lead::MODEL, field("commercial_id").eq(id))`를 쓴다. 폼의 줄 목록과 문서 흐름은 스스로 거른다. `crm.lead`는
`private_names()`이다. 기회를 볼 수 없는 사람에게는 `lead_id`를 가진 문서에서도 제목 대신 "비공개"가 나온다. 기회가 있다는
것까지 감추려면 그 필드에 `.groups(&[OWN])`을 붙인다.

**`on_delete_restrict`의 거절은 볼 수 없는 기록이 있다는 것을 알려 준다**("다른 문서에서 쓰고 있어"). 여기서는
`partner_id`에 이것을 쓰지 않고, `res.partner`의 `on_delete`에서 문서의 종류를 밝히지 않고 거절한다. 문구가 언제나 같아서, 볼 수
있는 기록 때문인지 없는 기록 때문인지 알 수 없다. 본인 것만 보는 문서가 거래처를 가리키면 같은 방법을 쓴다.

대화상자는 `crm.finish`, `crm.plan`, `crm.lose`, `crm.convert`, `crm.assign`, `crm.merge`이고 이름 있는 입력을 더할 수 있다.

보고서와 오늘 화면은 보는 사람의 권한으로 센다. 다른 모듈이 뒤에 더할 때 쓰는 이름은 다음과 같다.

| 이름 | 내용 |
|---|---|
| 보고서 `crm.forecast` 영업 전망 | 진행 중인 기회의 예상 매출. `by`는 `close_date:month`, `stage_id`, `user_id`, `team_id` |
| 보고서 `crm.results` 수주와 실주 | `since`, `until` 사이에 끝난 기회와 수주율. `by`는 `closed_on:month`, `user_id`, `team_id`, `commercial_id` |
| 보고서 `crm.reasons` 실주 사유 | `since`, `until` 사이의 실주를 사유별로 |
| 할 일 `crm.next`, `crm.stalled` | 오늘까지 할 내 행동(`finish_step`), 오래 멈춘 내 기회(`plan_step`) |
| 숫자 `crm.won`, `crm.expected` | 이번 달 수주와 여섯 달의 흐름, 진행 중인 예상 매출(확률 반영) |
| 명령 `crm.mine`, `crm.late` | 내 기회, 늦은 행동 |

## 보기 자료 `demo`

`demo::load(tx)`는 `app_base::demo::load`를 먼저 부르고 한 번만 채운다. 여덟 주 동안의 기회 25건과 문의 5건이 있다.
`demo::chance(tx, "택배 상자 연간 계약") -> Res<i64>`는 제목으로 찾는다. 이어지는 모듈의 보기 자료가 여기에 견적을 잇는다.

| 아이디 | 이름 | 그룹 |
|---|---|---|
| `sales` | 김영업 | `OWN`(`app_base`의 사람에게 더함) |
| `sales2` | 윤상담 | `OWN` |
| `director` | 나대표 | `ALL`(`app_base`의 사람에게 더함) |
| `manager` | 정팀장 | `MANAGER`, "영업팀"의 팀장 |

접수일, 단계에 들어온 날, 끝난 날, 메모의 날짜는 지난 날짜이다. "문서를 만들었습니다"와 값이 바뀐 이력은 자료를 넣은 날로 남는다.

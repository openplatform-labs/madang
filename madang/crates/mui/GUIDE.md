# 화면 만들기

모듈은 모델(`mkernel`) 옆에 화면을 선언하는 함수 `pub fn screens(s: &mut Screens)`를 하나 내놓는다. 선언은 자료일 뿐이다.
그리기, 검색, 저장, 권한 확인은 mui가 한다. 아래 코드는 `tests/guide/`에 있고 시험으로 컴파일된다. 고치면 두 곳을 같이
고친다(다르면 `same.rs`가 실패한다).

- 모듈을 만드는 사람: 1~5장
- mui 안쪽을 고치는 사람: 6~8장

업무 모듈에 가까운 큰 예제는 `crates/madang/examples/trade/`에 있다. 진짜 거래처, 상품, 세금 계산 위에서 주문, 납품, 청구가
이어지고, 나중 모듈(`check.rs`)이 앞 모듈의 화면과 행동을 고친다. `cargo run --release -p madang --example trade -- --data
<빈 폴더> --demo`로 띄우고, 화면은 `node web/test/e2e-trade.mjs`가 진짜 Chrome으로 시험한다.

| 보고 싶은 것 | 파일 |
|---|---|
| 줄마다의 세금과 문서의 합계, 단가 계산 | `order.rs` |
| 앞 문서가 확정되면 뒤 문서 만들기, 대화상자의 답을 받는 행동 | `delivery.rs` |
| 일부만 청구하기(`prefill`), 다 끝나면 앞 문서 끝내기 | `bill.rs` |
| 앞 모듈에 부분, 열, 흐름의 단계, 행동 전의 확인 더하기 | `check.rs` |
| 목록, 폼, 할 일, 숫자, 조건이 있는 보고서 | `screens.rs` |

## 1. 예제: 장비 대여

모델은 kernel 안내서(`crates/mkernel/GUIDE.md`)의 대여와 수리 그대로다.

```rust
//! The screens of the rental.

use mbase::Res;
use mkernel::*;
use mui::*;

pub fn screens(s: &mut Screens) {
    s.stage("rental", "대여", StageIcon::Sale);
    s.tones(
        "rental.loan",
        "state",
        &[("open", Tone::Info), ("done", Tone::Good)],
    );
    s.button("rental.loan", "hand_out", Button::new().icon(Icon::Truck));
    s.button(
        "rental.loan",
        "take_back",
        Button::new().icon(Icon::Undo).asks("rental.take_back"),
    );
    register_loans(s);
    register_items(s);
    s.queue(
        Queue::new("rental.back", "돌려받을 장비", "rental.loan")
            .facets(&["state:open"])
            .second("customer")
            .amount("total")
            .due("date")
            .action("take_back"),
    );
    s.stat(Stat::sum("rental.out", "대여 중 금액", "rental.loan", "total").facets(&["state:open"]));
    s.report(
        ReportView::new("rental.by_item", "장비별 대여", days_by_item)
            .stage("rental")
            .param(Param::date("since", "시작일")),
    );
}

fn register_loans(s: &mut Screens) {
    s.list(
        ListView::new("rental.loan", "대여")
            .stage("rental")
            .columns(&["name", "customer", "date", "state"])
            .column(Column::new("total").sum())
            .facet_each("state")
            .facet(Facet::new("today", "오늘", field("date").eq(today())).group("date"))
            .group_by(&["state", "customer", "date:month"])
            .sort("date desc")
            .todo("state:open")
            .bulk("hand_out")
            .board(
                BoardView::by("state")
                    .title("customer")
                    .second("name")
                    .amount("total")
                    .moves(Moves::each(&[("open", "hand_out"), ("done", "take_back")])),
            )
            .chart(ChartView::bar("date:month").sum("total"))
            .new_button("새 대여")
            .empty("대여가 없습니다. 첫 대여를 만드십시오."),
    );
    s.form(
        FormView::new("rental.loan")
            .track("state", &[])
            .amount("합계", "total")
            .facts(&["customer", "date"])
            .next("hand_out")
            .next("take_back")
            .locked_when(field("state").ne("draft"))
            .step(Step::this("loan", "대여"))
            .section(
                Section::new("main", "대여 정보")
                    .item(Item::new("customer").placeholder("이름이나 상호"))
                    .fields(&["date", "company_id"]),
            )
            .lines(
                Lines::new("line_ids", "품목")
                    .column(LineField::new("item_id").wide())
                    .column(LineField::new("days").narrow())
                    .columns(&["price", "amount"]),
            )
            .totals(Totals::new().total("합계", "total")),
    );
    s.dialog(
        DialogView::new("rental.take_back", "장비를 돌려받습니다", "rental.loan")
            .note("상태가 반납으로 바뀝니다.")
            .param(Param::multiline("note", "메모").placeholder("흠집이나 빠진 부품"))
            .run("take_back", "반납"),
    );
}

fn register_items(s: &mut Screens) {
    s.list(
        ListView::new("rental.item", "장비")
            .stage("rental")
            .columns(&["name", "price"]),
    );
    s.form(
        FormView::new("rental.item")
            .section(Section::new("main", "장비").fields(&["name", "price", "active"])),
    );
}

/// How long each piece of equipment was out.
fn days_by_item(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let mut lines = Domain::All;
    if let Value::Date(since) = params.value("since") {
        lines = field("loan_id.date").ge(since);
    }
    let mut report = Report::new(vec![
        ReportColumn::text("장비"),
        ReportColumn::number("일수").digits(0),
        ReportColumn::number("금액").digits(0),
    ]);
    for group in tx.group("rental.line", lines, &["item_id"], &["days", "amount"])? {
        let mut cells = vec![ReportCell::Text(group.labels.join(""))];
        cells.extend(group.sums.iter().map(|sum| ReportCell::Number(*sum)));
        let item = group.keys.iter().find_map(|key| key.as_ref_id());
        report.row(match item {
            Some(item) => ReportRow::new(cells).opens(Outcome::open("rental.item", item)),
            None => ReportRow::new(cells),
        });
    }
    Ok(report)
}
```

## 2. 남의 화면에 더하기

나중 모듈은 앞 모듈의 화면을 고칠 수 있다. 수리 모듈은 장비 목록에 열을, 장비 폼에 표를, 대여의 문서 흐름에 단계를 더한다.

```rust
//! The screens of the repairs, and what they add to those of the rental.

use mkernel::*;
use mui::*;

pub fn screens(s: &mut Screens) {
    s.list(
        ListView::new("repair.job", "수리")
            .stage("rental")
            .columns(&["item_id", "note", "is_open"])
            .facet(Facet::new("open", "진행 중", field("is_open").eq(true)))
            .todo("open"),
    );
    s.form(
        FormView::new("repair.job")
            .title("item_id")
            .section(Section::new("main", "수리").fields(&["item_id", "is_open", "note"])),
    );

    s.change_list("rental.item", |list| {
        list.after("name").column(Column::new("is_broken"))
    });
    s.change_form("rental.item", |form| {
        form.after("main").lines(
            Lines::new("job_ids", "수리 이력")
                .columns(&["note", "is_open"])
                .readonly(),
        )
    });
    s.change_form("rental.loan", |form| {
        form.after("loan")
            .step(Step::new("repair", "점검", "line_ids.item_id.job_ids").hint("반납 뒤에 점검"))
    });
}
```

- `after("이름")`은 그 뒤에 오는 것들을 놓을 자리다. 목록에서는 열이나 조건, 폼에서는 부분, 단계, 행동의 이름을 쓴다.
  `after`가 없으면 끝에 붙는다.
- 이미 있는 부분은 `change_section("main", |it| it.fields(&["email"]))`, `change_lines(..)`, `change_totals(..)`로 고친다.
- 대화상자에 물을 것을 더하려면 `change_dialog("이름", |it| it.param(..))`로 답을 더하고, 모델에 `.before("행동", f)`나
  `.after("행동", f)`를 건다. `f`는 `tx.args()`로 모든 답을 읽는다. 앞 모듈의 행동은 새 답을 그냥 지나친다.
- 버튼까지 달라야 하면 `.run("자기 행동", "완료")`을 더한다. 자기 행동이 할 일을 한 뒤 `tx.run_action(모델, "앞 행동", ids, args)`를
  부르고, 폼에 따로 나오지 않게 `hide`로 감춘다.
- 열은 `without_column`, 행동 버튼은 `hide`로 뺀다.
- 없는 이름과 두 번 넣은 이름은 시작할 때 거부된다.

## 3. 모듈로 내놓기와 시험

crate는 세 함수를 `Module` 하나로 내놓고, 프로그램은 의존하는 순서로 늘어놓는다. `screens`는 업무 창구의 화면, `admin`은 관리
창구의 화면이다. 관리 화면이 없으면 `no_screens`를 적는다. 한쪽에만 적은 목록과 폼은 다른 쪽에 없는 화면이고, 그 문서를 가리키는
글자는 링크 없이 나온다.

```rust
pub const MODULE: Module = Module {
    models: rental::register,
    screens: rental_screens::screens,
    admin: no_screens,
};

let (registry, channels) = declare(&[BASE, RENTAL, REPAIR])?;   // 잘못된 이름을 모두 모아 한 번에 알린다
let app = App::new(db, channels, Clock::system(), Rules::default());
let response = app.respond(&request);                        // POST /a2ui
let admin = app.admin();                                     // 관리 창구. 한 번만 부른다
```

`mui::testing`은 메모리 안의 프로그램(2026-12-24 09:00)과 작은 브라우저다. 브라우저는 받은 화면을 기억하고, 없는 화면을
바꾸라는 메시지는 오류로 낸다.

```rust
use crate::{RENTAL, REPAIR};
use mbase::Res;
use mkernel::*;
use mui::testing::{Browser, open, user};

#[test]
fn a_clerk_sees_what_waits() -> Res<()> {
    let app = open(&[RENTAL, REPAIR])?;
    let clerk = user(&app, "clerk", &["rental.clerk"])?;
    app.run(&Ctx::system(), |tx| {
        let drill = tx.create("rental.item", vals! { "name" => "드릴", "price" => 5000 })?;
        let line = Cmd::Create(vals! { "item_id" => drill, "days" => 2 });
        let loan = vals! { "customer" => "김가네", "line_ids" => vec![line] };
        let loan = tx.create("rental.loan", loan)?;
        tx.run_action("rental.loan", "hand_out", &[loan], &vals! {})
    })?;

    let browser = Browser::of(&app, clerk)?;
    assert_eq!(
        browser.data("shell", "/rail/1/label").as_str(),
        Some("대여")
    );
    assert_eq!(browser.data("shell", "/rail/1/count").as_int(), Some(1));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "rental")
}
```

| 하고 싶은 일 | 쓸 것 |
|---|---|
| 화면으로 가기 | `browser.go(&Place::list("rental.loan"))`, `browser.visit("form/rental.loan/1")` |
| 구성 요소 누르기 | `browser.press("main", "new", "action", &[])`. 끝 인자는 구성 요소가 스스로 붙이는 값(`id`, `row`) |
| 입력하기 | `browser.put("main", "/draft/customer", Json::from("김가네"))` |
| 결과 보기 | `browser.data(..)`, `browser.component(..)`, `browser.notice()`, `browser.location()`, `browser.status` |
| 검색 함수 | `browser.call("commandSearch", args)` |
| 보낸 메시지를 공식 schema와 catalog로 검사하기 | `browser.save(env!("CARGO_TARGET_TMPDIR"), "이름")` 뒤에 `node crates/mui/tests/validate.mjs mui app_sale` |

`validate.mjs`는 `web/node_modules`가 있어야 돈다. 다른 곳에 있으면 `MADANG_WEB`으로 알려준다.

## 4. 무엇으로 만들까

| 하고 싶은 일 | 쓸 것 |
|---|---|
| 왼쪽 업무 흐름에 단계 두기 | `s.stage(..)`, 목록과 보고서의 `.stage("이름")`. 볼 것이 없는 단계는 그 사람에게 안 보인다 |
| 한 단계에 목록이 많을 때 묶기 | `s.stage_group("base", "account.setup", "회계 설정")`을 선언하고 목록에 `.stage("account.setup")`. 묶음은 접힌 채로 나오고, 지금 화면이 든 묶음만 열려 있다. 볼 것이 하나뿐이면 묶음 없이 나온다. 묶음 안에 묶음은 없다 |
| 단계 옆 숫자 | `ListView::todo("조건 id")`. 사람이 움직여야 할 것만 센다. 그 일을 할 권한이 없는 사람에게는 숫자가 나오지 않는다 |
| 한 모델의 두 번째 목록 | `ListView::new(..).named("sale.quote").only(조건)`. 이름이 주소가 된다 |
| 고를 수 있는 조건 | `facet_each("state")`(id는 `state:draft`), `Facet::new(id, 이름, 조건)`, 날짜나 설정에 따라 달라지면 `Facet::computed` |
| 처음부터 켜진 조건 | `.selected(&["state:draft"])`. 매일 쓰는 조건으로 정한다 |
| 목록의 열 | `Column::new(..)`에 `.sum()`(아래 합계), `.hide_zero()`(0이면 빈칸), `.due_while(조건)`(그동안만 지난 날짜를 표시), `.hide_narrow()`(좁은 화면에서 뺌), `.unit_of("숫자 열")`(단위. 휴대전화에서는 그 숫자 바로 뒤에 붙음) |
| 다른 문서의 일부인 줄의 목록 | `ListView::opens("move_id")`. 줄을 누르면 그 줄이 아니라 그것이 든 문서가 열린다 |
| 묶기 | `.group_by(&["state", "date:month"])`. 날짜에는 `day`, `week`, `month`, `quarter`, `year`를 붙인다 |
| 틀린 칸에 표시하기 | 제약, `unique`, 행동의 오류를 그 필드의 이름으로 시작한다: `"'할인율'은 100까지입니다."`. 폼에서는 그 칸에, 대화상자에서는 이름이 같은 답에 표시되고 커서가 간다. 품목 표의 열이면 표에 표시되고, `"'상품'을 고르십시오."`처럼 비어 있다는 말이면 그것이 빈 줄의 칸에 표시된다. `Param::table`의 열이면 표에 표시된다. 그 이름이 두 곳에 있거나 화면에 없으면 위쪽에만 보인다 |
| 파일을 골라 그 글을 넣는 칸(UTF-8, 512 KiB까지) | `Item::new("text").input(InputKind::File)`. 필드는 여러 줄 글이다. 글자 하나 바꾸지 않고 받는다 |
| 필드에 든 A2UI 화면을 그 자리에 그리기 | `Item::new("about").page()`. 보이기만 하는 부품인지는 필드를 적는 쪽이 검사한다 |
| 저장한 뒤에는 못 고치는 칸 | `Item::new("code").once()` |
| 카드 보드 | `BoardView::by("stage_id")`. 표에서 `.due()`인 날짜는 카드의 `.badges(..)`에서도 남은 날로 보인다. 옮겼을 때 할 일은 `Moves::Write`(필드 쓰기), `Moves::action`, `Moves::each` |
| 차트 | `ChartView::bar("date:month").sum("total").series("state")`. 막대 아래에 이름이 다 들어가지 않으면 화면이 막대를 눕힌다. 기간이 아닌 것에는 `line`을 쓰지 않는다 |
| 간트 | `GanttView::between("starts", "ends")`에 `.title(..)`, `.group(..)`, `.level("깊이")`, `.percent(..)`, `.sum("묶음인가")`, `.fixed("고정한 날")`, `.badges(..)`, `.after("앞뒤 줄", "앞의 레코드")`. 하나만 있으면 그날 하루로 그린다. 둘 다 없는 줄은 제자리에 "날짜 없음"으로 남고, `.sets_aside()`이면 옆에 모인다. `.note(..)`는 막대 뒤의 글, `.sort(..)`는 간트에서만 쓰는 차례다. `.can_move()`이면 그 레코드를 고칠 수 있는 사람이 끌거나 키보드로 날짜를 옮긴다. 색은 `ListView::mark`에서 온다. 처음부터 간트로 열려면 `.opens_as(Mode::Gantt)` |
| 달력 | `CalendarView::on("due_date")`에 `.title(..)`, `.note(..)`, `.badges(..)`, `.can_move()`. 날짜가 없는 것은 옆에 모인다. 간트와 달력은 2,000건까지 그리고, 넘으면 그렇다고 적는다. 옮기기는 레코드의 쓰기 권한과 폼의 `locked_when`을 따르며, 그사이 날짜가 바뀌었으면 거절한다 |
| 여러 건에 한 번에 | `.bulk("행동")` |
| 폼 위쪽의 강조 버튼 | `FormView::next("행동")`을 일의 순서로 적는다. 지금 할 수 있는 첫 행동이 강조된다. 더 좁히려면 `next_when`. 품목이 없는 견적처럼 먼저 채울 것이 있으면 `.edit_first_when(조건)`이 '수정'을 강조한다 |
| 행동의 이름이 레코드에 따라 다를 때 | `Button::new().label_when(조건, "지급")`. 먼저 맞는 것이 쓰인다. 대화상자의 제목은 `DialogView::title_when(조건, 제목)` |
| 상태에 따라 뜻이 있는 머리글 | `.fact_when("valid_until", 조건)`. 늘 보일 것은 `facts` |
| 상태 줄 | `.track("state", &["cancel"])`. 둘째 인자는 정상 흐름에서 벗어난 상태. 거치지 않는 문서가 많은 상태(승인 대기)는 `.may_skip(&["waiting"])`에 적는다. 그 상태일 때만 제자리에 보인다. 누를 수 있게 하려면 `track_with`. 머리글의 상태와 같은 말만 하게 되면, 곧 상태가 둘뿐이거나 끝까지 왔거나 취소되었으면 줄은 보이지 않는다. 상태의 이름이 문서의 종류와 같으면(확정한 "주문") 머리글의 상태도 없다 |
| 품목 표 | `Lines::new("line_ids", "품목")`. 제목 줄은 `.sections(종류 필드, 글 필드)`, 순서 바꾸기는 `.sequence(..)`. 줄이 다른 문서에서 오면 `.no_add()`, `.no_remove()`, 조건에 따라 잠그려면 `.fixed_when(조건)`. 읽는 화면의 줄 순서는 `.sort("source_id.full_name, id")`. 새로 더한 뒤 첫 칸을 비워 둔 채 손대지 않은 줄은 저장할 때 빠진다. 문서의 종류에 따라 다른 표를 보이려면 `.when(조건)`이고 `Totals`에도 있다 |
| 품목 표의 열 | `LineField::new(..)`에 `.when(문서의 조건)`(그런 문서에만 있는 열), `.when_read(문서의 조건)`(적을 때는 늘 있고, 읽을 때는 그런 문서에만 있는 열), `.hide_zero()`(0이면 빈칸), `.linked()`(읽는 화면에서 이름이 그 레코드로, 글이면 그 줄의 폼으로 가는 링크) |
| 거절될 행동의 버튼을 빼기 | `FormView::hide_when("행동", 조건)`. 행동은 다른 길로 불려도 까닭을 말하며 거절해야 한다. 여기의 조건에는 `any`와 `none`도 쓸 수 있다. 문서가 왜 그런지는 `warning(Tone::Info, ..)`으로 말하고, 그 조건에도 `any`와 `none`을 쓸 수 있다 |
| 0이 "정하지 않음"인 숫자 | `Item::hide_zero()`. 읽는 화면에서 빈 항목으로 본다 |
| 종이에 찍을 것 | 인쇄하면 폼과 보고서가 레일과 버튼 없이 나온다. 종이는 밖으로 나가므로 우리만 볼 것에는 `Section`, `Item`, `Lines`, `LineField`의 `.internal()`을 붙인다. 문서에 따라 다르면 `Section`, `Lines`, `LineField`의 `.internal_when(조건)`(`any`와 `none`도 쓸 수 있다). 출고증의 선반 위치가 그렇다. 회사 이름 아래의 글은 `s.letterhead(..)`이고 `app_base`가 정한다 |
| 합계 아래의 남은 금액 | `Totals::due(이름, 경로)`. 아직 낼 돈이 아니면 `due_when(이름, 경로, 조건)`. 다른 표 아래에 합계를 하나 더 두려면 `Totals::named("balance")`이고, 그 이름이 `after`에서 쓰는 이름이다 |
| 문서 흐름 | `Step::this(..)`와 `Step::new(id, 이름, 경로)`. 다른 문서의 흐름을 빌리려면 `.flow_of("order_id")`. 이어진 문서가 생겨야 보인다. 앞으로 생길 단계에는 `.hint(글)`을 적고, 드문 단계(반품)에는 적지 않는다. 그러면 문서가 있을 때만 보인다 |
| 관련 문서 줄 | `FormView::related(Related::new(id, 이름, 모델, 경로))`. 경로는 그 모델에서 이 문서로 오는 연결이고 `line_ids.product_id`처럼 지날 수 있다. 더 좁히려면 `.when(조건)`, 모델에 목록이 여럿이면 `.list("키")`. 머리 아래에 `주문 12`처럼 건수가 보이고, 누르면 그것만 든 목록이 열린다. 건수는 사용자의 권한으로 센다. 0건, 볼 수 없는 목록, 숨은 필드를 쓰는 조건은 빠지고, 이름을 지어 보내도 "없는 목록"이라고만 답한다. 목록만 여는 행동은 만들지 않는다 |
| 행동 전에 묻기 | `Button::new().asks("대화상자")`와 `DialogView`. 예, 아니요만 물으면 kernel의 `Action::ask`로 충분하다 |
| 행동이 스스로 물어보기 | 행동에서 `Outcome::Dialog { name, args }`를 돌려준다. `prefill`이 `args`를 받는다. `args`는 서버가 보관했다가 단추의 행동에 그대로 준다. 브라우저는 못 바꾸고, 이름이 같은 `Param`의 답만 그 값을 덮는다. `prefill`이 준 값은 처음에 보일 뿐이고, 행동에는 사용자의 답으로 온다 |
| 값을 화면처럼 적기 | `format::text(tx, 모델, id, 필드)`: 금액이면 통화 기호와 자릿점까지. 대화상자의 글이나 알림에 쓴다 |
| 본 것에만 하기(승인) | 폼의 저장과 달리 행동의 단추는 화면을 연 뒤 남이 고쳤는지 보지 않는다. 그것이 문제가 되면 행동이 대화상자를 열어 지금의 값을 보이고 `args`에도 담는다. 단추의 행동은 `args`와 그때의 값을 견주어 다르면 거절한다 |
| 대화상자의 답 읽기 | `Param::number(.., 0)`은 `args.int(..)`, 자릿수가 있으면 `args.dec(..)`, 레코드는 `args.link(..)`. 비울 수 있는 답은 `args.value(..)`로 받아 그대로 저장하거나 `Value::Null`인지 본다 |
| 대화상자의 여러 줄 | `Param::table(이름, 제목, 열)`과 `prefill`. 답은 `Vals::rows`. 사용자는 칸만 고치고 줄을 더하거나 빼지 못하므로 `id`를 믿어도 된다. 줄이 하나도 없으면 `prefill`이 까닭을 오류로 돌려준다. 그러면 빈 표 대신 그 글이 보인다. 열에도 `.placeholder(..)`, `.help(..)`(표 아래에 보인다), `.readonly()`, `.when(..)`가 있다 |
| 대화상자의 줄을 나누기 | `Param::table(..).splits()`. 한 품목이 로트 둘로 들어왔을 때처럼 사용자가 줄을 나눈다. 나눈 줄은 원래 줄과 같은 `id`로 온다. `prefill`이 처음부터 한 `id`로 여러 줄을 줄 수도 있다. 나누면 안 되는 줄은 `AskedRow::whole` |
| 바코드로 줄 찾기 | `prefill`의 줄을 `AskedRow::new(id, vals!{..}).codes(&코드들).cmd()`으로 만든다. 스캐너가 찍은 코드(글자와 Enter)의 줄로 커서가 가고, 없는 코드면 그렇다고 말한다. 하나뿐인 물건(일련번호)은 `.single()`이면 찍을 때 빈 수량이 1이 된다. 그 줄에서만 못 고치는 칸은 `.locks(&["lot"])` |
| 바코드로 레코드 찾기 | 코드가 있는 필드를 모델의 `search_by`에 넣는다. 명령줄은 그 필드가 찍은 코드와 똑같은 레코드를 이름이 같은 것 바로 다음에 둔다. 커서가 어디에도 없을 때 찍어도 명령줄로 간다 |
| 어떤 레코드에만 묻기 | `Param::when(조건)`. 고른 레코드가 모두 맞을 때만 묻고, 묻지 않은 답은 받지 않는다. 대화상자에만 쓴다 |
| 다른 답에 따라 묻기 | `Param::only_for("rest", "close")`. `Param::choice`인 `rest`에서 `close`를 고른 동안만 칸이 보인다. 보이지 않는 칸의 답은 비어 있다 |
| 여러 건에 한 대화상자 | `.bulk(..)`의 행동이 대화상자를 열면 고른 것 모두에 묻는다. 안내가 달라야 하면 `DialogView::note_for_many(글)` |
| 비밀번호 | `Param::current_password`, `Param::new_password`. 행동은 해시만 받는다. 다른 곳에서 해시를 만들지 않는다(프로그램이 첫 비밀번호를 만들 때만 `App::hash`) |
| 계산해서 보이는 표 | `ReportView::new(key, 제목, 함수)`. 조건은 `Param`이고 주소에 남는다. 줄을 누르면 `ReportRow::opens`를, 어떤 칸만 다른 곳으로 가면 `ReportRow::cell_opens(열, ..)`를 따라간다. 다른 보고서로 가려면 `ReportRow::leads_to("report/..?..")`, 그 칸만 그러면 `cell_leads_to(열, ..)`. 돌아오면 그 줄에서 다시 시작한다. 금액이 한 통화뿐이면 화면이 단위를 한 번만 적고 칸에는 숫자만 둔다 |
| 보고서의 기간을 한 번에 고르기 | `ReportView::shortcuts(함수)`가 지금 답을 받아 `Shortcuts`(앞, 고를 것, 뒤)를 준다. `Shortcut` 하나가 답 여럿을 바꾼다("지난달"은 시작일과 종료일) |
| 다른 필드에 따라 고를 것을 좁히기 | 모델의 `limit_to`와 `this`. 품목 표에서 문서의 값과 견주려면 `this("order_id.partner_id")`. 저장하지 않은 값으로 찾는다 |
| 오늘 화면 | 할 일은 `Queue`, 숫자는 `Stat::count`, `Stat::sum`, `Stat::computed`. 숫자가 위, 할 일이 아래이고 저마다 왼쪽 단계의 순서로 놓인다. `Queue::action`을 여러 번 쓰면 지금 할 수 있는 첫 행동이 단추가 된다. 남의 일도 보는 사람에게는 `Queue::owner("user_id")`가 자기 것이 아닌 일에 담당자 이름을 붙인다. 남이 기다리는 결정(승인)은 `Queue::first()`로 맨 앞에 두고, 할 것이 없는 할 일은 저절로 맨 뒤에 한 줄씩 모인다. 그 줄은 `Queue::empty(..)`의 글이고 목록으로 간다. 다른 숫자보다 먼저 볼 숫자는 `Stat::first()`. 목록이 없는 `computed`는 `.stage("이름")`으로 자리를 알린다. 할 사람에게만 보이려면 `.groups(..)`. 문서마다 사람에게 맡긴 일은 따로 적지 않아도 `맡은 할 일`로 맨 앞에 나오고, 따르는 문서에 남이 한 일은 그다음 `알림`에 나온다 |
| 앞 모듈의 할 일에 행동 주기 | `s.change_queue("stock.short", \|queue\| queue.action("order_now"))` |
| 명령줄에 이름 더하기 | `Command::go(id, 이름, 주소)`. 목록, 보고서, 새 문서, 레코드는 저절로 나온다. 이름으로 찾을 일이 없는 레코드는 `ListView::not_searched` |
| 이름만으로 고르기 어려운 레코드 | `s.detail("res.groups", "note")`. 고르는 칸이 이름 옆에 그 필드를 보인다. 모델마다 하나이고 모든 화면이 함께 쓴다 |
| 상태의 색 | `s.tones(모델, 필드, ..)`. 모든 화면이 함께 쓴다. 기다리는 것은 `Warn`, 하는 중은 `Info`, 끝난 것은 `Good`, 잘못된 것은 `Bad`, 초안과 취소는 색이 없다. 읽기만 하는 품목 표의 상태도 목록과 같은 표시로 보인다 |

## 5. 알아둘 규칙

- 읽기 전용, 필수, 권한은 모델이 정한다. 화면의 `readonly`, `required_when`, `when`, `groups`는 더 좁힐 뿐이고 늘리지 못한다.
- 다른 레코드를 가리키는 필드는 읽는 화면에서 그 레코드로 가는 링크가 된다. 단위나 통화처럼 찾아갈 일이 없는 것은 그 폼에
  `.no_links()`를 적으면 글로만 보인다.
- 못 보는 필드는 열, 항목, 합계, 고를 수 있는 조건에서 저절로 빠진다. 화면에 따로 적지 않는다.
- 읽는 화면에서 빈 항목은 자리를 차지하지 않고, 맨 아래 한 줄("비어 있는 항목: ..")에 이름만 모인다. 켜지 않은 네모도 빈 항목이다. 다 비어 있는 묶음은 보이지 않는다. 꼭 있어야 할 것이 비었으면 `warning`으로 말한다.
- 고치는 화면에서 적을 수 없는 값은 무언가 있을 때만 보인다. 처음 저장하기 전에는 0도 없는 것으로 보고, 적을 수 없는 표는 저장한 뒤에 나온다.
- 회사(`res.company`)를 가리키는 항목은 회사가 하나뿐이면 폼에 보이지 않는다.
- 프로그램이 정한 조건은 못 보는 필드가 들어 있어도 그대로 지켜진다: `ListView::only`와 `todo`, `Queue`, `Stat`, `Param::limit_to`,
  `Outcome::OpenList`. 필드의 값은 보이지 않지만 어느 레코드가 맞는지는 드러나므로, 그것도 감출 일이면 `groups`를 붙인다.
- 읽는 화면은 머리글(제목, 금액, `facts`, 상태)에 이미 보이는 필드를 되풀이하지 않는다. 고치는 화면에는 모두 나온다.
  그래서 `facts`에 넣은 필드도 `Section`에 적는다. 다른 부분은 적은 대로 보인다.
- `Section`에 보일 항목이 없으면 부분이 사라진다. 항목을 하나도 적지 않고 `note`만 적은 부분은 안내 글로 보인다.
- 숫자는 가진 자릿수대로 보인다(`digits(2)`여도 `4,840`). 자릿수는 입력할 수 있는 한도다. 평균처럼 끝이 긴 값은 필드의
  `shown_digits(2)`로 줄여 보인다. 금액은 통화의 자릿수를 따른다. 글 속의 수량과 단가는 `Dec::shown()`으로 쓴다.
- 보고서의 `ReportColumn::hide_narrow`는 합계에 든 숫자의 열에 쓰지 않는다. 보이는 숫자를 더해 합계가 나오지 않으면 틀린 표로 읽힌다. 첫 열 말고는 모두 숫자인 표는 휴대전화에서도 표로 남아 옆으로 민다.
- 저장을 거절한 까닭은 그 칸에 한 번만 적힌다. 위쪽에는 "표시한 곳을 고쳐 주십시오."만 나온다. 칸을 알 수 없는 까닭은 위쪽에 그대로 나온다.
- 레코드를 고르는 칸은 적은 글과 이름이 똑같은 것을 맨 앞에 둔다. 적은 글이 그대로 든 필드가 없으면 낱말마다 따로 찾아, `3010 자본금`처럼 코드와 이름을 함께 적어도 나온다. 한 번에 열둘까지 보이고, 더 있으면 이름을 적으라고 알린다.
- 읽는 화면의 품목 표에서 모든 줄이 빈 열은 나오지 않는다. `hide_zero`를 붙인 열은 모두 0일 때도 빠진다.
- 폼 위쪽의 버튼이 놓이는 자리: `next`에서 지금 할 수 있는 첫 행동이 강조되고 맨 오른쪽에 온다. 나머지 행동은 `next`에 적은 것, 모델에 선언한
  순서로 왼쪽에 선다. 셋까지는 모두 보이고, 더 많으면 앞의 둘만 보이고 나머지는 "더 보기"에 들어간다. 좁은 화면에서는 강조된 것만 보인다.
  뒤 모듈이 `.after("행동").next_when(내 행동, 조건)`으로 넣으면 앞 행동이 강조되는 동안 그다음 자리에 온다.
- 폼의 "수정"은 상태 줄(`track`)이 없는 폼에서만 강조된다. 업무 문서에서 강조되는 것은 다음 행동 하나뿐이다.
- "복사"는 그 레코드를 새로 만들 권한이 있을 때만 나온다. 모델의 `restrict("c", 조건)`에 걸리는 레코드에는 단추가 없다.
- 새 레코드의 제목은 목록의 `new_button`과 같다("새 견적"). 명령줄에서도 그 이름으로 찾는다. 한 모델에 목록이 여럿이면 연 목록의 것이다.
- 폼은 왼쪽에서 자기를 담은 목록 아래에 놓인다. 온 목록의 `only`에 맞으면 그 목록이고, 아니면 맞는 첫 목록이다. 그래서 견적이
  주문이 되면 폼도 "주문"으로 옮겨 간다.
- 문서 흐름의 문서는 오래된 것부터 놓이고, 볼 권한이 없는 문서의 단계는 나오지 않는다.
- 다른 화면으로 가는 결과(`What::Go`)는 열린 대화상자를 닫는다.
- 품목 표의 열 너비는 종류에 맞게 정해진다. 이름처럼 긴 열에만 `wide`, 짧은 열에만 `narrow`를 붙인다. 열이 여덟을 넘으면 옆으로
  밀어야 보인다.
- 폼의 조건은 저장하지 않은 값으로도 계산한다. 그래서 그 레코드의 필드와 many2one 너머의 필드만 쓴다. `any`, `none`,
  `allows`, `child_of`, `parent_of`와 one2many나 many2many를 지나는 경로는 시작할 때 거부된다. 목록의 조건에는 제한이 없다.
- 목록의 조건에서 `field("line_ids.unit_id").is_set()`은 줄이 없는 문서에도 참이다. 그런 줄이 있는지 물으려면
  `field("line_ids").any(field("unit_id").is_set())`로 쓴다.
- 폼의 값이 바뀌면 모델의 `onchange`가 초안에서 돈다. 그 안에서는 `tx.set`이나 `tx.write`로 값을 채운다. 사용자가 직접 적은
  값은 `onchange`가 채운 값보다 앞선다.
- 품목 표(`Lines`)는 그 문서 자신의 one2many나 many2many만 보인다. 제목 줄에는 다음 제목까지의 합이 나온다(마지막 열이
  금액일 때).
- 조건 id는 주소에 남는다. 영문 소문자, 숫자, `_`, `:`, `.`만 쓰고 한 번 정하면 바꾸지 않는다. 같은 `group`끼리는 "또는",
  다른 `group`끼리는 "그리고"다.
- 여러 통화의 금액은 더하지 않는다. 합계는 통화마다 하나씩 `₩600 · $5.50`처럼 나란히 보인다. 보고서에서는
  `ReportCell::Money(값, 통화 id)`와 `ReportCell::Amounts`를 쓴다. 통화 모델은 `res.currency`이고 `rounding`이 있어야 한다.
- 목록의 열, 묶기, 보드, 차트, 간트의 경로는 레코드마다 값이 하나여야 한다. one2many나 many2many를 지나는 경로는 시작할 때 거부된다.
  끝이 many2many인 열은 된다. `BoardView::sequence`는 그 모델의 정수 필드다.
- 저장하지 않는 계산 필드로는 정렬할 수 없다. 정렬이 필요하면 모델에서 `stored()`로 만든다.
- 한 화면에 보이는 양에는 끝이 있다. 묶음 200개, 펼친 묶음의 행 100개, 보드 40칸에 카드 50장씩, 차트 계열 5개에 항목
  20개(기간은 60개), 간트 300줄, 보고서 1,000줄. 넘으면 화면이 그렇다고 알린다. 합계와 건수는 언제나 전체의 것이다.
- 입력에도 끝이 있다. 한 줄 글은 1,000자, 여러 줄 글과 메모는 20,000자, 품목 표는 1,000줄까지다. 이미 더 긴 문서는 고칠 수
  있지만 줄을 더하지 못한다. 줄바꿈이 한 줄 글에 들어오면 빈칸이 되고, 제어 문자와 글 방향을 바꾸는 문자는 빠진다. 프로그램이
  스스로 쓰는 글에는 이 한도가 없다.
- 검색에서는 앞의 낱말 8개, 100자까지만 본다.
- 다 더하면 숫자의 한도를 넘는 합계 자리에는 `합계가 너무 큽니다`가 나오고 나머지는 그대로 보인다. 보고서는 표 대신 그 까닭을
  알린다.
- one2many나 many2many로 이어진 레코드 가운데 사용자가 볼 수 없는 것은 이름도 나오지 않는다. 저장해도 그 연결은 남는다.
  many2one의 이름은 보인다. 다만 모델이 `private_names()`이면 볼 수 없는 사람에게 "비공개"로 나온다.
- 모델마다 폼은 하나다. `open`이나 줄이 가리키는 모델에는 폼이 있어야 한다.
- 화면 글은 한국어 존댓말로 짧게 쓴다. 행동 이름은 동사로, 빈 목록에는 다음에 할 일을 적는다.
- 선언의 잘못은 시작할 때 `목록 sale.order: total은(는) 더할 수 없습니다.`처럼 한 줄에 하나씩 모두 나온다.

## 6. 요청 하나가 지나가는 길

```
App::respond            본문 읽기(incoming), 세션, 비밀번호 해시(잠금 밖), 여기부터 DB 잠금과 거래 하나
  dispatch::act         What과 지금 화면(ask.here)을 보고 담당 함수를 고른다
    list, form, ..      fn(&Ask, &mut Tx, &mut Reply, ..) -> Res<()>
  Reply::into_messages  A2UI 메시지 순서를 맞춘다
```

- 처리 함수는 오류를 그대로 돌려준다. 거래는 취소되고 `shell::errors`가 화면에 맞는 답을 만든다. 폼의 값 오류만 스스로
  `Reply::form_errors`로 보낸다.
- 무언가를 바꾸는 요청(`What::writes`)의 답은 기억해 두고, 같은 `rid`가 다시 오면 처음 답을 그대로 준다. 처리 함수는 신경
  쓰지 않는다.
- `ask.here`의 목록, 보고서, 폼(레코드 포함)을 볼 수 있는지는 `dispatch`가 먼저 확인한다. 못 보는 화면으로 가는 링크는
  `screen::may_visit`로 거른다.
- `App` 하나가 창구 하나다. `app.admin()`은 자료, 로그인 지연, 해시 제한을 함께 쓰고 세션은 따로 가진다. 시스템 관리자가 아니면 맞는
  비밀번호로도 틀린 때와 같은 말을 듣는다. 화면은 창구를 몰라도 된다. 권한이 이미 줄어 있다.
  화면이 아닌 HTTP 경로를 더할 때는 `app.channel()`로 창구를 가리고, 비밀을 확인하기 전에 `app.guard()`로 추측을 늦춘다.
- 요청마다 비밀번호가 그대로인지, 사용자가 보관되지 않았는지 확인한다. 달라졌으면 그 세션은 끝나고 다시 로그인하게 된다.
- 브라우저가 준 레코드 id는 쓰기 전에 `screen::must_see(tx, 모델, id)`로 확인한다. kernel의 오류는 없는 것과 못 보는 것을
  구분해서 말하기 때문이다.
- 행동이 끝나면 `screen::after(ask, tx, reply, 모델, &ids, outcome)`를 부른다. 다시 그리기, 이동, 대화상자를 모두 맡는다.
  행동 뒤에 문서를 못 보게 되면(다른 담당자에게 넘긴 경우) 목록이나 오늘 화면으로 간다.
- 화면을 다시 만들지 않고 값만 바꾸려면 `reply.set(&paths::rows(), &rows)`처럼 쓴다. 입력 중인 자리가 유지된다.

## 7. 구성 요소와 주소

JSON을 손으로 쓰지 않는다. catalog의 구성 요소마다 `a2ui`에 만드는 함수가 있다. 꼭 있어야 하는 것은 `new`의 인자이고 나머지는
이어서 적는다.

```rust
let mut ui = Ui::new();
let rows = ui.put(paths::rows(), rows);                       // 자료에 넣고 그 자리를 돌려받는다
let table = DataTable::new(columns).rows(rows).on_open(act::row(&ask.here));
let table = ui.add("table", table);                           // Id. 부모에 정확히 한 번 쓴다
reply.page(Page { place, title, active, surface: ui.surface(SurfaceId::Main, Column::new(vec![header, table])) });
```

- 사용자가 쓴 글과 레코드의 값은 언제나 `ui.put`으로 자료에 넣는다. 구성 요소에 직접 적는 글은 선언의 글뿐이다.
- 입력은 `ui.put(paths::draft::<String>("name"), ..)`이 돌려준 자리(`At<T>`)만 받는다. 형이 틀리면 컴파일되지 않는다.
- 폼과 대화상자의 surface는 `.sends_data()`를 붙인다. 그래야 `ask.main`, `ask.dialog`가 온다.
- 행동은 `act`의 함수로만 만들고, `What`으로 돌아온다. 새 행동이 필요하면 `act.rs` 한 곳에 둘을 같이 넣는다.
- 레코드의 값을 글로 바꾸는 일은 `format`(`cell`, `text`, `badge`, `sums_text`, `day`, `due`), 버튼은 `button::action`,
  `Param`의 입력과 읽기는 `answers`가 한다.

| 주소 | `Place` |
|---|---|
| `home` | `Place::Home` |
| `list/sale.quote?q=김&facets=mine,state:draft&group=state&sort=date.desc&view=board` | `Place::List(ListPlace)` |
| `form/sale.order/12`, `form/sale.order/new` | `Place::Form(FormPlace)`. 목록에서 열면 `?from=sale.quote`가 붙는다. 다른 화면의 링크에는 붙이지 않는다 |
| `report/account.trial?until=2026-12-31` | `Place::Report(ReportPlace)` |

## 8. 파일과 담당

서명은 다른 담당이 이미 부르고 있으니 바꾸려면 부르는 쪽과 정한다. 자기 안에서만 쓰는 파일과 함수는 마음대로 나눈다.

| 담당 | 파일 | 하는 일 |
|---|---|---|
| 폼 | `form.rs`, `form/*.rs`, `dialog.rs`, `typed.rs` | 읽기, 고치기, 초안, 저장, 품목 표, 행동, 이력, 문서 흐름, 대화상자, 레코드 찾기, 손으로 적은 숫자와 날짜 |
| 틀, 목록, 보고서 | `a2ui`, `views`, `act`, `place`, `paths`, `answers`, `format`, `app`, `dispatch`, `screen`, `shell.rs`, `shell/*`, `list.rs`, `list/*`, `report.rs`, `report/*`, `testing` | 고칠 것이 생기면 틀 담당에게 |

폼은 서버에 남지 않는다. 브라우저가 매번 `/draft`(값)와 `/form`(`form::kept`: 지난 초안의 `edits`, `write_seq`, 화면에 보낸
값)을 함께 보낸다. `/form`은 사용자마다 다른 서명이 있어서 고치면 거부된다. 바뀐 값은 `/draft`와 보낸 값의 차이이고,
`Tx::draft`와 `Tx::save`가 다시 확인한다. 고치는 중에는 화면을 다시 만들지 않고 `reply.components`와 `reply.set`으로 그 자리만
바꾼다. 서버가 세션마다 기억하는 것은 `desk`에 있는 것뿐이다: 최근 답, `Outcome::OpenList`의 조건, 열린 대화상자, 로그인할
때의 비밀번호 표시(바뀌면 세션이 끝난다). 저장한 폼의 이름은 레코드와 같은 트랜잭션으로 `ui.saved_form`에 남는다
(`form::saved`, 최근 5,000개). 그래서 답을 잃은 뒤 다시 로그인하거나 서버가 다시 시작해도 같은 폼이 두 번 저장되지 않는다.

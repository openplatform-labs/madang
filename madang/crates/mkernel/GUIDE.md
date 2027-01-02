# 모듈 만들기

모듈은 `pub fn register(b: &mut Builder) -> Res<()>` 하나를 내놓는 crate다. 이 함수는 선언만 한다. 나머지(저장, 계산,
권한, 이력, 삭제)는 kernel이 한다. 아래 코드는 `tests/guide/`에 있고 시험으로 컴파일된다. 고치면 두 곳을 같이 고친다.

## 1. 예제 모듈: 장비 대여

```rust
//! Rental of equipment.

use mbase::{Dec, Error, Res};
use mkernel::*;

pub fn register(b: &mut Builder) -> Res<()> {
    b.group("rental.clerk", "대여 담당", &["base.user"]);
    b.group("rental.manager", "대여 관리자", &["rental.clerk"]);
    b.sequence(Sequence::new("rental.loan", "대여", "R{yy}-").yearly());

    b.model("rental.item", "장비")
        .field("name", text("이름").required())
        .field("price", decimal("하루 요금").digits(0))
        .field("active", boolean("사용").default(true))
        .order("name")
        .unique(&["name"], "같은 이름의 장비가 있습니다.")
        .permit("rental.clerk", "r", Domain::All)
        .permit("rental.manager", "crud", Domain::All)
        .done()?;

    let states = [("draft", "초안"), ("open", "대여 중"), ("done", "반납")];
    b.model("rental.loan", "대여")
        .field(
            "name",
            text("번호").readonly().no_copy().numbered("rental.loan"),
        )
        .field("customer", text("고객").required().tracked())
        .field("date", date("날짜").required().default(today()).no_copy())
        .field(
            "state",
            choice("상태", &states)
                .default("draft")
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "line_ids",
            one2many("품목", "rental.line", "loan_id").copy(),
        )
        .field(
            "total",
            decimal("합계")
                .digits(0)
                .compute(total, &["line_ids.amount"])
                .stored()
                .tracked(),
        )
        .order("date desc, id desc")
        .constraint(&["state", "line_ids"], check_lines)
        .action(Action::new("hand_out", "대여", hand_out).visible_when(field("state").eq("draft")))
        .action(
            Action::new("take_back", "반납", take_back)
                .visible_when(field("state").eq("open"))
                .groups(&["rental.manager"]),
        )
        .permit("rental.clerk", "crud", in_my_companies())
        .restrict("d", field("state").eq("draft"))
        .done()?;

    b.model("rental.line", "대여 품목")
        .field(
            "loan_id",
            many2one("대여", "rental.loan")
                .required()
                .on_delete_cascade(),
        )
        .field(
            "item_id",
            many2one("장비", "rental.item")
                .required()
                .limit_to(field("active").eq(true)),
        )
        .field("days", integer("일수").default(1))
        .field(
            "price",
            decimal("하루 요금")
                .digits(0)
                .compute(price, &["item_id"])
                .reads(&["item_id.price"])
                .stored()
                .editable(),
        )
        .field(
            "amount",
            decimal("금액")
                .digits(0)
                .compute(amount, &["days", "price"])
                .stored(),
        )
        .permit(
            "rental.clerk",
            "crud",
            field("loan_id").allows(Access::Read),
        )
        .done()
}

fn price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let price = tx.dec("rental.line", *id, "item_id.price")?;
        tx.assign("rental.line", *id, "price", price)?;
    }
    Ok(())
}

fn amount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let days = Dec::from_int(tx.int("rental.line", *id, "days")?)?;
        let amount = tx.dec("rental.line", *id, "price")?.mul(days)?;
        tx.assign("rental.line", *id, "amount", amount)?;
    }
    Ok(())
}

fn total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links("rental.loan", *id, "line_ids")?;
        let total = tx.sum("rental.line", &lines, "amount")?;
        tx.assign("rental.loan", *id, "total", total)?;
    }
    Ok(())
}

fn check_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_draft = tx.text("rental.loan", *id, "state")? == "draft";
        if !is_draft && tx.links("rental.loan", *id, "line_ids")?.is_empty() {
            return Err(Error::Invalid(
                "품목이 없는 대여는 내보낼 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn hand_out(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("rental.loan", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Done)
}

fn take_back(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    tx.write("rental.loan", ids, vals! { "state" => "done" })?;
    let note = args.text("note");
    for id in ids {
        if !note.is_empty() {
            tx.post("rental.loan", *id, &note)?;
        }
    }
    Ok(Outcome::Notice("반납했습니다.".to_string()))
}
```

## 2. 앞 모듈에 반응하는 뒤 모듈: 수리

`rental`은 `repair`를 모른다. 뒤 모듈이 필드를 더하고, 행동 앞에 검사를 끼우고, 상태 변화에 반응한다.

```rust
//! Repairs, for the rental module that knows nothing about them.

use mbase::{Error, Res};
use mkernel::*;

pub fn register(b: &mut Builder) -> Res<()> {
    b.model("repair.job", "수리")
        .field(
            "item_id",
            many2one("장비", "rental.item")
                .required()
                .on_delete_cascade(),
        )
        .field("note", multiline("내용"))
        .field("is_open", boolean("진행 중").default(true))
        .permit("rental.clerk", "cru", Domain::All)
        .done()?;
    b.extend("rental.item")
        .field("job_ids", one2many("수리", "repair.job", "item_id"))
        .field(
            "is_broken",
            boolean("고장")
                .compute(is_broken, &["job_ids.is_open"])
                .stored(),
        )
        .done()?;
    b.extend("rental.loan")
        .before("hand_out", refuse_broken)
        .on_change(&["state"], inspect_returned)
        .done()
}

fn is_broken(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut is_broken = false;
        for job in tx.links("rental.item", *id, "job_ids")? {
            is_broken |= tx.flag("repair.job", job, "is_open")?;
        }
        tx.assign("rental.item", *id, "is_broken", is_broken)?;
    }
    Ok(())
}

fn refuse_broken(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for item in tx.links("rental.loan", *id, "line_ids.item_id")? {
            if tx.flag("rental.item", item, "is_broken")? {
                let name = tx.label("rental.item", item)?;
                return Err(Error::Invalid(format!("'{name}'은(는) 수리 중입니다.")));
            }
        }
    }
    Ok(())
}

/// Whatever comes back is looked at before it goes out again.
fn inspect_returned(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text("rental.loan", *id, "state")? != "done" {
            continue;
        }
        for item in tx.links("rental.loan", *id, "line_ids.item_id")? {
            tx.create(
                "repair.job",
                vals! { "item_id" => item, "note" => "반납 점검" },
            )?;
        }
    }
    Ok(())
}
```

### 바깥 프로그램의 물음에 답하기

`b.serve(Service::new("이름", "관리자가 읽을 말", 함수))`를 적으면 바깥 연결의 허락할 일에 그 말이 나타나고, 허락받은 프로그램이 `POST /api/ask/이름/무엇`으로 묻는다. 함수는 `(tx, 회사, 무엇, 본문)`을 받아 JSON을 답한다. **권한 검사 없이 돈다.** 그래서 내놓기로 한 것만 답하고, 받은 회사의 것만 찾는다. 시험에서는 그 연결의 `Ctx`로 `tx.serve`를 부른다. 예는 `app_commerce`의 `evidence/service.rs`에 있다.

### 창구

`Ctx::user(id)`는 업무 창구의 사용자이고 `base.system`이 없다. `Ctx::admin(id)`은 관리 창구의 사용자이고 `base.system`과 `base.user`만 있다. 시스템 관리자가 아니면 거래를 열지 못한다. `Ctx::at(Channel::Customer, id)`는 고객 창구이고 그룹이 하나도 없다. `고객의 계정`(`is_outsider`) 표시가 있는 계정은 여기로만, 없는 계정은 나머지로만 거래를 연다. `permit`, `groups`, `tx.has_group`이 모두 이렇게 줄어든 그룹을 본다. 창구와 상관없이 그 사람이 관리자인지는 `tx.is_admin(id)`로 묻는다. `base.system`에만 허락한 일은 `Ctx::admin`으로 시험한다.

## 3. 시험

```rust
use crate::{rental, repair};
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;

fn open() -> Res<Db> {
    let mut b = Builder::new();
    rental::register(&mut b)?;
    repair::register(&mut b)?;
    Db::in_memory(
        b.build()?,
        Clock::fixed(DateTime::from_secs(1_798_000_000)?),
    )
}

fn user(tx: &mut Tx, login: &str, group: &str) -> Res<Ctx> {
    let groups = tx.search("res.groups", field("code").eq(group))?;
    let vals = vals! { "name" => login, "login" => login, "group_ids" => groups };
    Ok(Ctx::user(tx.create("res.users", vals)?))
}

#[test]
fn a_drill_goes_out_and_comes_back() -> Res<()> {
    let mut db = open()?;
    let (clerk, boss, drill) = db.run(&Ctx::system(), |tx| {
        let drill = tx.create("rental.item", vals! { "name" => "드릴", "price" => 5000 })?;
        let clerk = user(tx, "clerk", "rental.clerk")?;
        Ok((clerk, user(tx, "boss", "rental.manager")?, drill))
    })?;
    let loan = db.run(&clerk, |tx| {
        let line = Cmd::Create(vals! { "item_id" => drill, "days" => 3 });
        let loan = tx.create(
            "rental.loan",
            vals! { "customer" => "김가네", "line_ids" => vec![line] },
        )?;
        assert_eq!(tx.text("rental.loan", loan, "name")?, "R26-00001");
        assert_eq!(tx.dec("rental.loan", loan, "total")?, Dec::from(15_000));
        tx.run_action("rental.loan", "hand_out", &[loan], &vals! {})?;
        Ok(loan)
    })?;
    // Only a manager takes it back, and a loan that went out can't be deleted.
    let back = |tx: &mut Tx| {
        tx.run_action(
            "rental.loan",
            "take_back",
            &[loan],
            &vals! { "note" => "이상 없음" },
        )
    };
    assert!(matches!(db.run(&clerk, back), Err(Error::Access(_))));
    assert!(matches!(
        db.run(&clerk, |tx| tx.delete("rental.loan", &[loan])),
        Err(Error::Access(_))
    ));
    db.run(&boss, back)?;
    // The repair module has seen it.
    let again = db.run(&clerk, |tx| {
        assert!(tx.flag("rental.item", drill, "is_broken")?);
        let copy = tx.copy("rental.loan", loan, vals! {})?;
        tx.run_action("rental.loan", "hand_out", &[copy], &vals! {})
    });
    assert_eq!(
        again,
        Err(Error::Invalid("'드릴'은(는) 수리 중입니다.".to_string()))
    );
    db.audit()
}
```

`Db::in_memory`는 실제 실행보다 엄격하다. 계산 함수가 선언하지 않은 필드를 읽으면 오류다(파일로 열면 경고 로그).
`db.audit()`는 색인, 끊긴 링크, 저장된 계산값, 제약을 처음부터 다시 확인한다. 시험 끝에 한 번 부른다.
`db.simulate(Fault::At(n))`은 앞으로 n번 뒤의 파일 쓰기를 실패시킨다.

## 4. 무엇으로 만들까

| 하고 싶은 일 | 쓸 것 |
|---|---|
| 값의 종류 | `text`, `multiline`, `integer`, `decimal`, `money`, `boolean`, `date`, `datetime`, `choice`, `many2one`, `one2many`, `many2many`, `related`. 첫 인자는 모두 화면의 이름이다 |
| 다른 값에서 늘 따라 나오는 값 | `.compute(f, &[경로])`, 찾거나 더할 값이면 `.stored()` |
| 자동으로 채우되 사람이 고칠 수 있는 값 | `.compute(..).stored().editable()`. 의존 필드가 바뀔 때만 다시 계산 |
| 다른 레코드의 필드를 그대로 보이기 | `related("이메일", "partner_id.email")`. `.editable()`이면 그 레코드에 쓴다 |
| 통화에 맞춰 반올림하는 금액 | `money("합계", "currency_id")`. 통화 모델에 `rounding` 필드가 있어야 한다 |
| 한 함수로 여러 필드 | 필드는 그냥 선언하고 `ModelBuilder::compute(&[필드], f, &[경로])` |
| 잘못된 상태 막기 | `.constraint(&[경로], f)`. commit 직전에 돈다. 읽기만 한다 |
| 화면에서만 필요한 경고나 채우기 | `.onchange(&[필드], f)`와 `tx.notice(..)`. 초안에서만 돈다. 저장된 레코드에만 할 말은 `tx.is_new(모델, id)`로 거른다. `readonly` 필드는 저장되지 않으므로 채우지 않는다 |
| 저장된 뒤 다른 레코드 만들기 | `.on_create(f)`, `.on_change(&[필드], f)` |
| 여러 번 쓰는 함수를 남에게 내주기 | `tx.together(|tx| ..)`로 감싼다. 행동 밖이나 `on_*` 안에서 부르면 쓰기마다 hook이 돌아 반쯤 된 상태를 본다. 감싸면 다 쓴 뒤에 한 번 돈다 |
| 이력과 메모를 일부에게만 보이기 | 모델에 `.history_for(&["hr.user"])`. 적지 않으면 레코드를 볼 수 있는 사람은 모두 이력을 읽고 메모를 남긴다. 다른 사람의 화면에는 이력이 나오지 않는다 |
| 바깥 사람과 나눈 말을 문서에 두기 | 모델에 `.talks_for(&["읽는 그룹"], &["보내는 그룹"])`. `tx.messages`로 읽고 `tx.add_message`로 적는다. 문서도 볼 수 있어야 한다. 이력과 메모에는 섞이지 않고, 그 모델(`mail.message`)은 바로 읽거나 연결할 수 없다. `Way::Out`으로 적으면 발신함에도 적혀 연결 프로그램이 가져간다. 사람만 보낼 수 있고, 보낼 연결이 없으면 거절된다. 글을 묻기 전에 `tx.check_sending(모델, id)`으로 먼저 본다. 답장은 커널의 `mail.reply`가 받아 같은 문서에 붙이고, 의심스러운 것은 `Message.held`로 따로 둔다. 읽어서 쓸 때 `held`인 것을 믿지 않는다. 본보기는 `app_sale`의 `order/mail.rs`. 화면은 문서 옆에 저절로 생긴다 |
| 문서에 할 일 맡기기 | 화면은 저절로 있다. 코드로는 `tx.add_activity(모델, id, &Task { user, what, due })`이고 `tx.activities`, `tx.own_activities`, `tx.close_activity`로 읽고 끝낸다. 맡기는 사람과 맡는 사람이 모두 문서를 볼 수 있어야 한다. 모델(`mail.activity`)은 바로 읽거나 연결할 수 없다. 문서 둘을 하나로 합치는 행동은 할 일과 따르는 사람도 옮겨야 한다(`app_crm`의 `merge.rs`) |
| 문서를 따르는 사람에게 알리기 | 저절로 된다. `.logged()`인 모델의 메모와 `.tracked()` 필드의 변경, 바깥 대화가 알림이 된다. 코드로는 `tx.follow_record(모델, id, true)`(부른 사람 자신만), `tx.followers`, `tx.own_news`, `tx.see_record`. 알림의 글은 읽을 때 그 사람의 권한으로 만든다. 모델(`mail.follower`, `mail.news`)은 바로 읽을 수 없다. 관리자가 채팅 계정을 적은 사람에게는 문서의 번호와 링크가 채팅으로도 간다. 번호는 `.numbered(..)`인 필드에서 오고, 없으면 `#7`이다 |
| 문서를 보고 AI가 초안 쓰기 | 저절로 된다. 관리자가 `AI에 보낼 것`에 정한 모델과 필드만 나가고, 부탁한 사람이 볼 수 있을 때만이다. 코드로는 `tx.ask_draft(모델, id, "부탁")`, `tx.drafts`, `tx.drop_draft`. 글일 뿐이다. 이것을 읽어 문서를 바꾸는 코드를 쓰지 않는다. `.groups(&[])`인 필드는 정할 수 없다. 문서 둘을 합치는 행동은 초안과 줄을 선 알림도 옮긴다 |
| 뒤 모듈이 센 것을 내 문서가 따르게 하기 | `b.take_tallies(모델, f, admit)`. 뒤 모듈은 세는 문서와 그 연결, 자기가 셈하는 저장된 정수 필드 둘을 `b.tally(모델, Tally { model, link, done, all })`로 알린다. 연결을 적을 때마다 `admit(tx, 이어질 ids)`가 그 사용자에게 자격이 있는지 묻는다. `sudo`로 적어도 묻는다. `f`는 자격이 없는 사람이 끝낼 때도 돌기 때문이다. 둘 가운데 하나가 바뀌면 `f(tx, ids)`가 돌고, `tx.registry().tallies(모델)`이 모두를 말한다. 본보기는 `app_job`의 `progress/tally.rs`. 모듈 파일은 `counts`로 한다 |
| 사람이 정한 대로 알리거나 할 일 맡기기 | `b.automate(Automation { model, rules, scope, watches, people, is_on })`. 규칙은 `rules` 모델의 레코드이고 누가 적는지는 그 모델의 권한이 정한다. 트랜잭션의 맨 끝, 이력을 적은 뒤에 한 번 돈다. 규칙마다 따로 돌아 실패해도 사람이 한 일은 남고 `problem`에 적힌다. 받을 사람이 문서를 볼 수 있는지 그때마다 묻는다. 시스템 사용자가 바꾼 것에는 돌지 않는다. 필드의 목록은 `Automation::FIELDS`다. 지금 쓰는 것은 모듈 파일(`automates`)뿐이다 |
| 회사가 내 문서에 항목을 더하게 하기 | `b.take_extras(모델, "회사까지의 연결")`. 관리자가 글자, 숫자, 날짜, 고르기를 회사마다 20개까지 더한다. 정의와 값은 `ir.extra`, `ir.extra.value`의 자료이고 필드가 아니어서 조건, 계산, 합계, 자동화에 쓸 수 없다. 양식, 목록, 보드에는 `mui`가 저절로 붙인다. 코드로는 `tx.extras`, `tx.extra_values`, `tx.set_extras`, `tx.extra_domain`, `tx.extra_words`. 값을 적는 것도 문서를 고치는 것이라 고칠 권한을 묻고, 이력에는 항목의 이름만 남는다. 모듈 파일은 `extras`로 한다 |
| 바깥에서 온 것으로 문서 만들기 | `b.receive(Receiver::new("이름", "설명", f).required("sender", PartKind::Line))`. `f(tx, &값)`는 연결의 계정 권한으로 돌고 문서의 모델과 id를 돌려준다. 같은 키로 다시 와도 한 번만 돈다. 규칙은 [CONNECTIONS.md](../../../docs/CONNECTIONS.md#1-2의-결과). 모듈 파일은 `receives`로 한다 |
| 삭제 막기 | `.on_delete(f)`에서 오류를 돌려준다. 같이 지워지는 줄에도 돈다 |
| 남의 행동에 끼어들기 | `.before("행동", f)`, `.after("행동", f)`. 행동의 인자(대화상자의 답)는 `tx.args()`로 읽는다. 행동 밖과 `on_*`에서는 비어 있다 |
| 사람이 누르는 "복사" | 화면이 붙인다. `Registry::can_copy`가 아니라고 하면 버튼이 없다: 꼭 있어야 하는데 따라가지 않는 값이 있거나(`required().no_copy()`), 겹치면 안 되는 값이 모두 따라가는 모델이다. 원래 문서에 묶인 값(정리할 문서, 차액)에는 `.no_copy()`를 붙인다 |
| 하던 일을 이어 가는 복사(나머지, 반품, 환불) | `tx.carry_on(모델, id, vals)`. `tx.copy`와 같고, 원래 문서와의 연결처럼 `.carried()`인 필드도 따라간다. 사람이 누르는 "복사"에는 따라가지 않는다 |
| 레코드를 고를 때 찾을 필드 | 모델에 `.search_by(&["code", "name"])`. 적지 않으면 제목 필드다. 낱말마다 다른 필드에 있어도 찾는다 |
| 남의 필드 고치기 | `.change("state", |f| f.add_options(&[("lost", "잃음")]))` |
| 다른 모델에 필드를 얹은 모델 | `many2one("거래처", "res.partner").delegate().on_delete_cascade()` |
| 첫 시작에 있어야 할 레코드 | `b.seed(f)`와 그 안의 `tx.seed("모듈.이름", 모델, vals)` |

## 5. 알아둘 규칙

**계산**
- 의존 경로에는 결과를 바꾸는 것을 모두 적는다. 바뀌어도 다시 계산하지 않을 것은 `.reads(..)`에 적는다. 위 `price`가
  그 예다. 장비 요금이 올라도 지난 대여의 요금은 그대로다.
- 결과는 `tx.assign`으로만 준다. 주지 않은 레코드는 지금 값을 유지한다. 계산과 제약 함수는 쓰기를 할 수 없다.
- 읽기, 검색, 정렬은 밀린 계산을 먼저 끝낸다. 순서를 걱정하지 않는다.
- 상위 레코드의 같은 필드에 의존하면 `.recursive()`를 붙인다. 붙이지 않은 순환은 시작할 때 거부된다. `.reads(..)`로 자기
  결과를 되읽는 것도 순환이다.
- 개수는 `tx.assign(모델, id, 필드, lines.len())`처럼 그대로 준다.
- 상하 관계(`.parent(..)`)는 32단계까지다.
- 평균 단가처럼 끝이 긴 값에는 `.shown_digits(2)`를 붙인다. 저장된 값은 그대로이고 화면과 이력에서만 줄여 보인다.
- 적지 않은 필드를 읽는 계산은 시험에서 오류이고, 파일에 저장하는 프로그램에서는 기록에 경고로 남는다.

**조건(Domain)**
- `ne`, `not_in`, `negate`는 정확한 반대라서 빈 값도 포함한다.
- x2many 경로의 조건은 줄 하나라도 맞으면 참이다. 한 줄이 여러 조건을 함께 만족해야 하면
  `field("line_ids").any(a.and(b))`로 쓴다.
- `active`가 거짓인 레코드는 검색에서 빠진다. 모두 보려면 `Query::new(d).archived()`를 쓴다. `tx.links`는 언제나 모두 준다.
- 사용자가 못 보는 필드로 찾으면 오류다. 사용자가 고른 조건이 아니라 코드가 정한 조건이면 `조건.trusted()`로 감싼다. 못 보는
  레코드는 그래도 나오지 않는다.
- 경로는 16단계까지다. 조건을 반복문에서 `and`, `or`로 얼마든지 이어도 된다.
- `unique_when`에는 레코드의 값만 쓴다. `me()`, `today()`, `child_of`, `allows`처럼 저장 없이 바뀌는 것은 시작할 때 거부된다.

**권한**
- `permit`이 없으면 아무도 못 본다(superuser와 `sudo` 제외). `permit`끼리는 더하고 `restrict`는 모두 지켜야 한다.
- 줄은 `field("문서_id").allows(Access::Read)`로 문서의 권한을 따른다.
- `on_*`, `before`, `after`, 계산, 제약, `onchange`는 `sudo`로 돈다. 행동 함수는 사용자 권한으로 돈다.
- 못 보는 레코드를 지나는 경로는 빈 값으로 친다. 검색, 정렬, 묶기, 화면용 `tx.read`와 `tx.draft`가 그렇다. 코드용 `tx.get`,
  `tx.text`, `tx.links` 등은 빈 값으로 계산이 틀리지 않도록 오류를 낸다. many2one이 가리키는 레코드의 이름은 그 레코드를 못 보는 사람에게도
  보인다. 이름도 감출 모델에는 `.private_names()`를 붙인다. 그러면 못 보는 사람에게는 화면, 묶음, 검색, 이력, 오류 문구에서
  이름 자리에 "비공개"가 나온다. `sudo` 코드와 계산은 이름을 그대로 읽으므로, 그 이름을 다른 필드에 옮겨 적지 않는다.
- 링크가 가리키는 레코드의 이름은 `tx.link_label`이나 `tx.name_of(모델, id)`로 읽는다. 둘 다 위 규칙을 지킨다.
- 못 보는 레코드 때문에 삭제할 수 없으면 "다른 문서에서 쓰고 있어"라고만 알린다. 모델과 필드는 말하지 않는다.
- `related` 필드는 `sudo`로 읽는다. 원래 레코드를 못 보는 사람에게도 보이므로, 감출 값이면 `.groups(..)`를 붙인다. 원래 필드의
  `groups`는 물려받는다. 경로에 그룹이 여럿이면 직접 정해야 한다.
- 사용자가 목록을 통째로 바꿔도 그 사람이 못 보는 연결은 남는다.
- 모델 사이의 `allows`가 돌고 돌아 자기에게 오면 시작할 때 거부된다.
- `visible_when`에 맞지 않거나 `.groups(..)`에 없는 사람이 `tx.run_action`으로 바로 불러도 거절된다. 버튼을 감추는 것이 아니라
  행동을 막는 것이다. 다만 그 행동이 부르는 함수를 코드가 바로 부르면 지나친다.
- 읽기는 두고 쓰기만 막는 필드별 권한은 없다. 필드를 `readonly()`로 두고, 그룹과 상태를 정한 행동이나 대화상자로만 고치게 한다.
  화면의 `readonly_when`은 권한이 아니다.
- 행동 인자로 받은 id는 믿지 않는다. 사용자 권한으로 읽으면 kernel이 막는다. `.sudo()` 행동이면
  `tx.may_record`로 직접 확인한다.
- `.groups(&[..])` 필드는 그 그룹만 읽고, 검색하고, 이력에서 본다. 빈 목록이면 `sudo` 코드만 본다. 읽으면 오류이므로 화면은
  `tx.may_see(모델, 경로)`로 먼저 묻고 뺀다.

**쓰기와 오류**
- 오류가 나면 거래 전체가 취소된다. 실패해도 계속하려면 그 부분을 `tx.attempt(|tx| ..)`로 감싼다. 쓰기 오류를 그냥
  무시하면 commit이 거부된다. `attempt`는 행동, hook, `onchange` 안에서도 쓸 수 있고, 끝날 때 그 안에서 바뀐 것의 hook과
  제약까지 확인한다(초안에서는 확인하지 않는다).
- 비어 있는 숫자와 금액은 0이고 글자는 빈 글이다. "적은 적이 있는가"는 0으로 묻지 말고 비어 있을 수 있는 날짜나 연결로 묻는다.
- 누가 언제인지는 `tx.uid()`와 `tx.now()`로 적고, 읽을 때는 `tx.link`, `tx.datetime`을 쓴다. `sudo` 안에서도 `uid`는 그 사람이다.
- `.tracked()` 필드가 바뀐 것은 `tx.history(모델, id)`가 준다. 한 거래에 한 번, 처음 값과 마지막 값으로 적고 같으면 적지 않는다.
- 줄은 명령으로 바꾼다: `Cmd::Create`, `Update`, `Delete`, `Link`, `Unlink`, `Clear`, `Set`. id 목록을 주면 `Set`이다.
- 새 레코드는 `on_create`만 부른다. `on_change`는 이미 있던 레코드, 또는 같은 거래에서 만든 뒤 다시 쓴 레코드에 돈다.
- 여러 레코드는 `create_many`와 `write(model, &ids, ..)`로 한 번에 쓴다. hook과 계산도 한 번에 돈다.
- 번호는 거래가 확정될 때만 쓰인다. 그래서 빈 번호가 없다. 쓰지 않고 다음 번호만 보려면 `tx.coming_number(번호 규칙의 id, 날짜)`.
- 필수인 연결이 비어 있어서 권한을 알 수 없는 새 레코드는 권한이 없다고 하지 않고 그 연결이 비었다고 말한다.

**빠르기**
- 관계 필드, `choice` 필드, `.indexed()` 필드의 `eq`와 `is_in`, 날짜나 숫자처럼 순서가 있는 `.indexed()` 필드의 `lt`, `le`,
  `gt`, `ge`는 색인으로 찾는다. 그 밖의 조건과 레코드 넷 가운데 하나보다 많이 맞는 조건은 모든 레코드를 훑는다.
  20만 건에 0.01~0.04초이므로 한 번이면 괜찮고, 레코드마다 되풀이하면 안 된다.
- 앞의 몇 개만 쓸 때는 `search`로 다 가져와 자르지 말고 `Query::page(어디부터, 몇 개)`로 달라고 한다. 개수는 `count`다.
- 같은 조건으로 이어서 부르는 `count`, `page`, `group`은 한 번만 찾는다. 그 사이에 쓰기나 다른 검색이 없어야 한다.
- 저장하지 않는 계산 필드로 찾거나 정렬하거나 묶으면 남은 레코드를 모두 계산한다. 목록에서 찾을 값이면 `.stored()`로 둔다.

**화면**
- `tx.draft(model, id, edits, change, want)`를 반복하고 `tx.save(model, id, seen, edits)`로 저장한다. `edits`는 앞 초안이
  돌려준 것을 그대로 넘긴다. 새 줄은 -1, -2처럼 음수 id로 부른다.
- 한 폼의 두 표가 같은 줄을 보일 수 있다(송장의 품목과 분개). 저장하지 않은 줄은 그것을 만든 표에만 보인다.
- `seen`은 화면을 열 때 읽은 `write_seq`다. 그 사이 다른 사람이 저장했으면 `Error::Conflict`가 난다.
- `draft`와 `save`는 `readonly` 필드를 거부한다. `write`는 코드용이라 받는다.
- `edits`에는 사용자와 `onchange`가 쓴 값만 있다. 기본값은 저장할 때 다시 매기고, `onchange`가 채운 값 중 사용자가 못 보는 것은
  빠진다. 그런 값은 `on_create`나 계산으로 채운다.
- 그래서 `onchange`가 고칠 수 있는 계산 필드의 값을 지키려면(예: 적힌 단가를 그대로 두기) 읽기만 하지 말고 `tx.set`으로 다시
  써야 한다. 쓰지 않은 값은 다음 초안에서 사라진다. 시험에서는 `edits`로 만든 초안이 화면과 다르면 오류가 난다.

**선언을 바꿀 때**
- 새 필드는 다음 시작 때 기본값이나 계산값으로 채워진다. 기본값 없는 `required` 필드를 레코드가 있는 모델에 더하면
  시작을 거부한다.
- 값이 남은 필드나 레코드가 남은 모델을 빼거나 저장 형식을 바꾸면 시작을 거부하고 파일은 그대로 둔다.
- one2many가 되짚는 many2one은 저장하는 필드여야 한다.
- 선언의 잘못은 시작할 때 모두 모아 `모델.필드: 이유`로 보여준다.

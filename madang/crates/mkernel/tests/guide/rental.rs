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

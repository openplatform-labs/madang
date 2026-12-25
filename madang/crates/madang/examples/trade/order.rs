//! An order with taxes. What it leads to is in `delivery.rs` and `bill.rs`.

use crate::bill;
use app_base::{PARTNER_MANAGER, currency, partner, pricelist, product, unit};
use mbase::{Dec, Error, Res};
use mcalc::tax::{self, Rounding, TaxAmount};
use mkernel::*;
use std::collections::BTreeSet;

pub const MODEL: &str = "trade.order";
pub const LINES: &str = "trade.order.line";
pub const TAXES: &str = "trade.tax";
pub const CLERK: &str = "trade.clerk";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(CLERK, "거래 담당", &[PARTNER_MANAGER]);
    b.sequence(Sequence::new(MODEL, "주문", "T{yy}{month}-"));
    b.model(TAXES, "세금")
        .field("name", text("이름").required())
        .field("percent", decimal("세율(%)").digits(2))
        .order("name")
        .permit(CLERK, "crud", Domain::All)
        .done()?;
    register_order(b)?;
    register_line(b)
}

fn register_order(b: &mut Builder) -> Res<()> {
    let states = [
        ("draft", "초안"),
        ("open", "확정"),
        ("done", "완료"),
        ("cancel", "취소"),
    ];
    b.model(MODEL, "주문")
        .field("name", text("번호").readonly().no_copy().numbered(MODEL))
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .required()
                .tracked()
                .limit_to(field("parent_id").is_empty()),
        )
        .field("date", date("주문일").required().default(today()).no_copy())
        .field("due", date("납기").no_copy())
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .default_with(currency::default_currency),
        )
        .field(
            "state",
            choice("상태", &states)
                .default("draft")
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field("line_ids", one2many("품목", LINES, "order_id").copy())
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored().tracked())
        .compute(
            &["untaxed", "tax", "total"],
            sums,
            &["line_ids.untaxed", "line_ids.tax", "line_ids.total"],
        )
        .order("date desc, id desc")
        .constraint(&["date", "due"], check_due)
        .action(Action::new("confirm", "확정", confirm).visible_when(field("state").eq("draft")))
        .action(
            Action::new("bill", "청구", bill::from_order).visible_when(field("state").eq("open")),
        )
        .action(
            Action::new("cancel", "주문 취소", cancel)
                .visible_when(field("state").is_in(["draft", "open"]))
                .ask("이 주문을 취소할까요?"),
        )
        .permit(CLERK, "crud", in_my_companies())
        .restrict("d", field("state").eq("draft"))
        .done()
}

fn register_line(b: &mut Builder) -> Res<()> {
    let kinds = [("item", "품목"), ("section", "제목"), ("note", "메모")];
    // The taxes of a document are rounded together, so one line depends on all others.
    let amounts = [
        "order_id.currency_id.rounding",
        "order_id.line_ids.quantity",
        "order_id.line_ids.unit_price",
        "order_id.line_ids.discount",
        "order_id.line_ids.tax_ids.percent",
    ];
    let price = ["product_id", "quantity", "unit_id", "order_id.partner_id"];
    b.model(LINES, "주문 품목")
        .field(
            "order_id",
            many2one("주문", MODEL).required().on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field("kind", choice("종류", &kinds).default("item").required())
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .on_delete_restrict()
                .limit_to(field("can_sell").eq(true).and(field("active").eq(true))),
        )
        .field(
            "name",
            text("내용")
                .compute(name, &["product_id"])
                .reads(&["product_id.label"])
                .stored()
                .editable(),
        )
        .field("quantity", decimal("수량").default(1))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .on_delete_restrict()
                .compute(unit_of, &["product_id"])
                .reads(&["product_id.unit_id"])
                .stored()
                .editable()
                .limit_to(unit::like("product_id.unit_id")),
        )
        .field(
            "unit_price",
            decimal("단가")
                .compute(unit_price, &price)
                .reads(&["order_id.date"])
                .reads(pricelist::READS)
                .stored()
                .editable(),
        )
        .field("discount", decimal("할인(%)").digits(2))
        .field("tax_ids", many2many("세금", TAXES).default_with(usual_tax))
        .field("currency_id", related("통화", "order_id.currency_id"))
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored())
        .compute(&["untaxed", "tax", "total"], amounts_of, &amounts)
        .order("sequence, id")
        .constraint(&["kind", "product_id"], check_product)
        .constraint(&["discount"], check_discount)
        .permit(CLERK, "crud", field("order_id").allows(Access::Read))
        .done()
}

fn name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(product) = tx.link(LINES, *id, "product_id")? {
            let label = tx.text(product::MODEL, product, "label")?;
            tx.assign(LINES, *id, "name", label)?;
        }
    }
    Ok(())
}

fn unit_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let unit = tx.link(LINES, *id, "product_id.unit_id")?;
        tx.assign(LINES, *id, "unit_id", unit)?;
    }
    Ok(())
}

fn unit_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (Some(product), Some(unit)) = (
            tx.link(LINES, *id, "product_id")?,
            tx.link(LINES, *id, "unit_id")?,
        ) else {
            continue;
        };
        let partner = tx.link(LINES, *id, "order_id.partner_id")?;
        let list = match partner {
            Some(partner) => pricelist::for_partner(tx, partner)?,
            None => None,
        };
        let want = pricelist::Want {
            product,
            quantity: tx.dec(LINES, *id, "quantity")?,
            unit,
            date: tx.date(LINES, *id, "order_id.date")?.unwrap_or(tx.today()),
            options: Vec::new(),
        };
        let found = pricelist::price(tx, list, &want)?;
        tx.assign(LINES, *id, "unit_price", found.price)?;
    }
    Ok(())
}

fn usual_tax(tx: &mut Tx) -> Res<Value> {
    Ok(Value::from(tx.search(TAXES, field("percent").eq(10))?))
}

fn amounts_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut orders = BTreeSet::new();
    for id in ids {
        orders.extend(tx.link(LINES, *id, "order_id")?);
    }
    for order in orders {
        let lines = tx.links(MODEL, order, "line_ids")?;
        let mut asked = Vec::new();
        for line in &lines {
            asked.push(tax_line(tx, *line)?);
        }
        let step = match tx.link(MODEL, order, "currency_id")? {
            Some(currency) => currency::step(tx, currency)?,
            None => Dec::ONE,
        };
        let found = tax::compute(&asked, Rounding::PerDocument, step)?;
        for (line, amounts) in lines.iter().zip(found.lines) {
            if ids.contains(line) {
                tx.assign(LINES, *line, "untaxed", amounts.untaxed)?;
                tx.assign(LINES, *line, "tax", amounts.tax)?;
                tx.assign(LINES, *line, "total", amounts.total)?;
            }
        }
    }
    Ok(())
}

fn tax_line(tx: &mut Tx, id: i64) -> Res<tax::Line> {
    let mut taxes = Vec::new();
    for tax in tx.links(LINES, id, "tax_ids")? {
        taxes.push(tax::Tax {
            id: tax,
            sequence: 0,
            amount: TaxAmount::Percent(tx.dec(TAXES, tax, "percent")?),
            price_included: false,
            affects_next: false,
            affected: false,
        });
    }
    Ok(tax::Line {
        unit_price: tx.dec(LINES, id, "unit_price")?,
        quantity: tx.dec(LINES, id, "quantity")?,
        discount: tx.dec(LINES, id, "discount")?,
        taxes,
    })
}

fn sums(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        for name in ["untaxed", "tax", "total"] {
            let sum = tx.sum(LINES, &lines, name)?;
            tx.assign(MODEL, *id, name, sum)?;
        }
    }
    Ok(())
}

fn check_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let due = tx.date(MODEL, *id, "due")?;
        if due.is_some() && due < tx.date(MODEL, *id, "date")? {
            return refuse("'납기'가 주문일보다 빠릅니다.");
        }
    }
    Ok(())
}

fn check_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_item = tx.text(LINES, *id, "kind")? == "item";
        if is_item && tx.link(LINES, *id, "product_id")?.is_none() {
            return refuse("'상품'을 고르십시오.");
        }
    }
    Ok(())
}

fn check_discount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(LINES, *id, "discount")? > Dec::from(100) {
            return refuse("'할인(%)'은 100까지입니다.");
        }
    }
    Ok(())
}

fn confirm(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        if tx.links(MODEL, *id, "line_ids")?.is_empty() {
            return refuse("품목이 없는 주문은 확정할 수 없습니다.");
        }
    }
    tx.write(MODEL, ids, vals! { "state" => "open" })?;
    Ok(Outcome::Done)
}

fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "state" => "cancel" })?;
    Ok(Outcome::Done)
}

pub fn refuse<T>(text: &str) -> Res<T> {
    Err(Error::Invalid(text.to_string()))
}

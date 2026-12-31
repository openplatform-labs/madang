//! What selling adds to a product: when it is invoiced, and how much of it was sold.

use crate::{line, one, order};
use app_base::product::{MODEL, TEMPLATE};
use app_crm::{ALL, OWN};
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(TEMPLATE)
        .field(
            "invoice_rule",
            choice("청구 기준", &line::RULES)
                .required()
                .compute(usual_rule, &["type"])
                .stored()
                .editable()
                .help("출고한 수량은 나간 만큼, 주문한 수량은 확정하면 바로 청구할 수 있습니다. 금액으로는 여러 번에 나누어 청구하는 서비스에 씁니다."),
        )
        .constraint(&["type", "invoice_rule"], check_rule)
        .done()?;
    b.extend(MODEL)
        .field(
            "sold",
            decimal("최근 1년 판매")
                .compute(sold, &["unit_id"])
                .groups(&[ALL])
                .help("지난 열두 달에 확정한 주문의 수량입니다. 상품의 단위로 셉니다."),
        )
        .action(
            Action::new("show_sales", "판매 내역", show_sales)
                .read_only()
                .groups(&[OWN]),
        )
        .done()
}

fn usual_rule(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_service = tx.text(TEMPLATE, *id, "type")? == "service";
        let rule = if is_service { "ordered" } else { "delivered" };
        tx.assign(TEMPLATE, *id, "invoice_rule", rule)?;
    }
    Ok(())
}

fn check_rule(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(TEMPLATE, *id, "type")? == "goods"
            && tx.text(TEMPLATE, *id, "invoice_rule")? == line::BY_AMOUNT
        {
            return Err(crate::refuse(
                "물품의 '청구 기준'은 '금액으로'일 수 없습니다. 서비스에만 씁니다.",
            ));
        }
    }
    Ok(())
}

fn sold(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let since = tx.today().add_months(-12)?;
    let company = tx.company();
    let recent = field("state")
        .eq(order::CONFIRMED)
        .and(field("confirmed_on").gt(since))
        .and(field("company_id").eq(company))
        .and(field("product_id").is_in(ids.to_vec()));
    let groups = tx.group(
        line::MODEL,
        recent,
        &["product_id", "unit_id"],
        &["quantity"],
    )?;
    for id in ids {
        let mut sum = Dec::ZERO;
        let own = tx.link(MODEL, *id, "unit_id")?;
        for group in &groups {
            let mut keys = group.keys.iter().map(|key| key.as_ref_id());
            let (product, unit) = (keys.next().flatten(), keys.next().flatten());
            let quantity = group.sums.first().copied().unwrap_or(Dec::ZERO);
            if let (Some(unit), Some(own)) = (unit, own)
                && product == Some(*id)
            {
                let half_up = mbase::Round::HalfUp;
                sum = sum.add(app_base::unit::convert(tx, quantity, unit, own, half_up)?)?;
            }
        }
        tx.assign(MODEL, *id, "sold", sum)?;
    }
    Ok(())
}

fn show_sales(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    Ok(Outcome::OpenList {
        model: line::MODEL.to_string(),
        domain: field("product_id")
            .eq(id)
            .and(field("state").eq(order::CONFIRMED)),
        title: format!("{} 판매 내역", tx.label(MODEL, id)?),
    })
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.change_section("price", |section| {
            section
                .fields(&["invoice_rule"])
                .item(Item::new("sold").groups(&[ALL]))
        })
    });
    s.change_form(TEMPLATE, |form| {
        form.change_section("main", |section| section.fields(&["invoice_rule"]))
    });
}

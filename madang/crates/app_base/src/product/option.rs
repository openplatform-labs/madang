//! The values that a template offers, and which of them don't go together.

use super::{ATTRIBUTE, EXCLUSION, MODEL, OPTION, TEMPLATE, VALUE, variants};
use crate::{PRODUCT_MANAGER, SYSTEM, USER, limit, refuse};
use mbase::{Dec, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(OPTION, "상품 옵션")
        .field(
            "template_id",
            many2one("상품", TEMPLATE).required().on_delete_cascade(),
        )
        .field("value_id", many2one("옵션", VALUE).required())
        .field(
            "attribute_id",
            related("속성", "value_id.attribute_id").stored().indexed(),
        )
        .field(
            "extra",
            decimal("추가 금액")
                .compute(usual_extra, &["value_id"])
                .reads(&["value_id.extra"])
                .stored()
                .editable()
                .help("판매가에 더합니다."),
        )
        .field("active", boolean("사용").default(true))
        .field(
            "name",
            text("이름").compute(name, &["value_id.label"]).stored(),
        )
        .order("attribute_id, value_id")
        .search_by(&["name"])
        .unique(
            &["template_id", "value_id"],
            "같은 옵션이 이미 들어 있습니다.",
        )
        .constraint(&["extra"], check_extra)
        .on_change(&["template_id", "value_id"], keep_value)
        .on_delete(let_go)
        .permit(USER, "r", field("template_id").allows(Access::Read))
        .permit(
            PRODUCT_MANAGER,
            "crud",
            field("template_id").allows(Access::Read),
        )
        .permit(SYSTEM, "crud", field("template_id").allows(Access::Read))
        .done()?;
    let own_option = |label: &str| {
        many2one(label, OPTION)
            .required()
            .on_delete_cascade()
            .limit_to(field("template_id").eq(this("template_id")))
    };
    b.model(EXCLUSION, "만들지 않는 조합")
        .field(
            "template_id",
            many2one("상품", TEMPLATE).required().on_delete_cascade(),
        )
        .field("first_id", own_option("옵션"))
        .field("second_id", own_option("같이 쓰지 않는 옵션"))
        .constraint(
            &["first_id.attribute_id", "second_id.attribute_id"],
            check_pair,
        )
        .permit(USER, "r", field("template_id").allows(Access::Read))
        .permit(
            PRODUCT_MANAGER,
            "crud",
            field("template_id").allows(Access::Read),
        )
        .permit(SYSTEM, "crud", field("template_id").allows(Access::Read))
        .done()?;
    b.extend(TEMPLATE)
        .field("option_ids", one2many("옵션", OPTION, "template_id").copy())
        .field(
            "exclusion_ids",
            one2many("만들지 않는 조합", EXCLUSION, "template_id"),
        )
        .done()
}

fn check_extra(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, OPTION, *id, &[("extra", "추가 금액")])?;
    }
    Ok(())
}

/// The options that a customer chooses with the order, since they don't make variants of their own.
pub fn choices(tx: &mut Tx, product: i64) -> Res<Vec<i64>> {
    tx.sudo(|tx| {
        let template = tx.link(MODEL, product, "template_id")?;
        let open = field("template_id")
            .eq(template)
            .and(field("attribute_id.makes_variants").eq(false));
        tx.search(OPTION, open)
    })
}

/// What such options add to the price of the product.
pub fn extra_of(tx: &mut Tx, product: i64, options: &[i64]) -> Res<Dec> {
    let open = choices(tx, product)?;
    if options.iter().any(|option| !open.contains(option)) {
        return Err(refuse("이 상품에서 고를 수 없는 옵션입니다."));
    }
    tx.sudo(|tx| {
        let mut attributes = Vec::new();
        for option in options {
            attributes.push(tx.link(OPTION, *option, "attribute_id")?);
        }
        let count = attributes.len();
        attributes.sort_unstable();
        attributes.dedup();
        if attributes.len() != count {
            return Err(refuse("한 속성에서는 옵션을 하나만 고를 수 있습니다."));
        }
        tx.sum(OPTION, options, "extra")
    })
}

fn usual_extra(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(OPTION, *id, "value_id")?.is_some() {
            let extra = tx.dec(OPTION, *id, "value_id.extra")?;
            tx.assign(OPTION, *id, "extra", extra)?;
        }
    }
    Ok(())
}

fn name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(OPTION, *id, "value_id.label")?;
        tx.assign(OPTION, *id, "name", name)?;
    }
    Ok(())
}

fn check_pair(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for side in ["first_id", "second_id"] {
            let attribute = tx.link(EXCLUSION, *id, &format!("{side}.attribute_id"))?;
            if let Some(attribute) = attribute
                && !tx.flag(ATTRIBUTE, attribute, "makes_variants")?
            {
                return Err(refuse("주문할 때 고르는 옵션은 조합에서 뺄 수 없습니다."));
            }
        }
        let first = tx.link(EXCLUSION, *id, "first_id.attribute_id")?;
        if first == tx.link(EXCLUSION, *id, "second_id.attribute_id")? {
            return Err(refuse(
                "같은 속성의 옵션끼리는 원래 같이 쓰지 않습니다. 다른 속성의 옵션을 골라 주십시오.",
            ));
        }
    }
    Ok(())
}

/// Otherwise a product that was sold as a red one would turn blue.
fn keep_value(_tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    Err(refuse(
        "옵션을 다른 것으로 바꿀 수 없습니다. 지우고 새로 더해 주십시오.",
    ))
}

/// Takes the products with these options away first. Those that documents point to stay, and so do their options.
fn let_go(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.write(OPTION, ids, vals! { "active" => false })?;
    let mut templates = Vec::new();
    for id in ids {
        templates.extend(tx.link(OPTION, *id, "template_id")?);
    }
    templates.sort_unstable();
    templates.dedup();
    for template in templates {
        if tx.flag(TEMPLATE, template, "active")? {
            variants::sync(tx, template)?;
        }
    }
    let bound = Query::new(field("option_ids").is_in(ids.to_vec())).archived();
    let bound = tx.page(MODEL, &bound.page(0, 1))?;
    if let Some(product) = bound.first() {
        let label = tx.label(MODEL, *product)?;
        return Err(mbase::Error::Invalid(format!(
            "'{label}'에 쓰인 옵션이라 지울 수 없습니다. 대신 사용을 꺼 주십시오."
        )));
    }
    Ok(())
}

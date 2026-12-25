//! What products can differ in, such as a color, with its values.

use super::{ATTRIBUTE, OPTION, VALUE};
use crate::{PRODUCT_MANAGER, SYSTEM, USER, limit, refuse};
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(ATTRIBUTE, "상품 속성")
        .field("name", text("이름").required())
        .field(
            "sequence",
            integer("순서")
                .default(10)
                .help("상품 이름에 숫자가 작은 속성부터 적습니다."),
        )
        .field(
            "makes_variants",
            boolean("상품을 나눔").default(true).help(
                "켜면 값마다 따로 된 상품이 생깁니다. 끄면 주문할 때 고르고 재고는 나누지 않습니다.",
            ),
        )
        .field("value_ids", one2many("값", VALUE, "attribute_id").copy())
        .field(
            "choices",
            text("값").compute(choices, &["value_ids.name", "value_ids.sequence"]),
        )
        .order("sequence, name")
        .unique(&["name"], "'이름'이 같은 속성이 이미 있습니다.")
        .on_change(&["makes_variants"], keep_kind)
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    b.model(VALUE, "속성 값")
        .field(
            "attribute_id",
            many2one("속성", ATTRIBUTE).required().on_delete_cascade(),
        )
        .field("name", text("이름").required())
        .field("sequence", integer("순서").default(10))
        .field(
            "extra",
            decimal("추가 금액").help("상품에 더할 때 처음 채워지는 금액입니다."),
        )
        .field(
            "label",
            text("표시 이름")
                .compute(label, &["name", "attribute_id.name"])
                .stored(),
        )
        .title("label")
        .order("attribute_id, sequence, name")
        .search_by(&["label"])
        .unique(
            &["attribute_id", "name"],
            "이 속성에 같은 이름의 값이 있습니다.",
        )
        .constraint(&["extra"], check_extra)
        .on_change(&["attribute_id"], keep_attribute)
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()
}

fn check_extra(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, VALUE, *id, &[("extra", "추가 금액")])?;
    }
    Ok(())
}

/// The values without the name of the attribute before each of them.
fn choices(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut names = Vec::new();
        for value in tx.links(ATTRIBUTE, *id, "value_ids")? {
            names.push(tx.text(VALUE, value, "name")?);
        }
        tx.assign(ATTRIBUTE, *id, "choices", names.join(", "))?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let attribute = tx.text(VALUE, *id, "attribute_id.name")?;
        let name = tx.text(VALUE, *id, "name")?;
        tx.assign(VALUE, *id, "label", format!("{attribute}: {name}"))?;
    }
    Ok(())
}

fn is_used(tx: &mut Tx, options: Domain) -> Res<bool> {
    Ok(!tx
        .page(OPTION, &Query::new(options).archived().page(0, 1))?
        .is_empty())
}

fn keep_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    if is_used(tx, field("value_id.attribute_id").is_in(ids.to_vec()))? {
        return Err(refuse(
            "상품이 쓰고 있는 속성은 나누는 방식을 바꿀 수 없습니다. 새 속성을 만들어 주십시오.",
        ));
    }
    Ok(())
}

fn keep_attribute(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    if is_used(tx, field("value_id").is_in(ids.to_vec()))? {
        return Err(refuse(
            "상품이 쓰고 있는 값은 다른 속성으로 옮길 수 없습니다.",
        ));
    }
    Ok(())
}

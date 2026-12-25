use super::{MODEL, OPTION, TEMPLATE, category_path, extra_of};
use crate::{COST, PRODUCT_MANAGER, SYSTEM, USER, limit, refuse, unit};
use mbase::{Dec, Res};
use mcalc::price::Item;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new("base.product", "상품 코드", "P"));
    b.model(MODEL, "상품")
        .field(
            "template_id",
            many2one("공통 정보", TEMPLATE)
                .required()
                .delegate()
                .on_delete_cascade(),
        )
        .field(
            "code",
            text("상품 코드")
                .indexed()
                .no_copy()
                .tracked()
                .help("비워 두면 저장할 때 번호가 붙습니다."),
        )
        .field("barcode", text("바코드").indexed().no_copy())
        .field("option_ids", many2many("옵션", OPTION).readonly().no_copy())
        .field("active", boolean("사용").default(true).tracked().no_copy())
        .field(
            "cost",
            decimal("원가")
                .shown_digits(2)
                .tracked()
                .groups(&[COST, SYSTEM])
                .help("회사 통화로, 단위 하나의 값입니다."),
        )
        .field("weight", decimal("무게(kg)"))
        .field("volume", decimal("부피(㎥)"))
        .field(
            "option_text",
            text("옵션")
                .compute(
                    option_text,
                    &[
                        "option_ids.value_id.name",
                        "option_ids.attribute_id.sequence",
                        "template_id.option_ids.attribute_id",
                    ],
                )
                .stored(),
        )
        .field(
            "full_name",
            text("상품")
                .compute(full_name, &["template_id.name", "option_text"])
                .stored(),
        )
        .field(
            "label",
            text("상품").compute(label, &["code", "full_name"]).stored(),
        )
        .field(
            "price_extra",
            decimal("옵션 추가 금액")
                .compute(price_extra, &["option_ids.extra"])
                .stored(),
        )
        .field(
            "price",
            decimal("옵션을 더한 판매가")
                .compute(price, &["template_id.list_price", "price_extra"])
                .stored(),
        )
        .field(
            "has_same_code",
            boolean("같은 코드 있음").compute(has_same_code, &["code"]),
        )
        .title("label")
        .order("template_id.name, code, id")
        .search_by(&["label", "code", "barcode"])
        .unique(
            &["barcode"],
            "'바코드'가 같은 상품이 이미 있습니다. 보관한 상품도 확인해 주십시오.",
        )
        .constraint(&["cost", "weight", "volume"], check_amounts)
        .on_create(give_code)
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .logged()
        .done()
}

/// The product for `mcalc::price`, with the options that were chosen for an order. `scale` divides the amounts, see
/// `currency::relative`.
pub fn item(tx: &mut Tx, product: i64, options: &[i64], scale: Dec) -> Res<Item> {
    let chosen = extra_of(tx, product, options)?;
    tx.sudo(|tx| {
        let template = tx.link(MODEL, product, "template_id")?;
        let unit = tx.link(MODEL, product, "unit_id")?;
        let category = tx.link(MODEL, product, "category_id")?;
        let (Some(template), Some(unit), Some(category)) = (template, unit, category) else {
            return Err(refuse("상품의 단위와 분류를 먼저 정해 주십시오."));
        };
        let extra = tx.dec(MODEL, product, "price_extra")?.add(chosen)?;
        let price = tx.dec(MODEL, product, "list_price")?.add(extra)?;
        let cost = tx.dec(MODEL, product, "cost")?;
        Ok(Item {
            variant: product,
            product: template,
            categories: category_path(tx, category)?,
            unit: unit::of(tx, unit)?,
            list_price: price.mul_div(Dec::ONE, scale)?,
            extra: extra.mul_div(Dec::ONE, scale)?,
            cost: cost.mul_div(Dec::ONE, scale)?,
        })
    })
}

/// The values that tell this product from its siblings, in the order of the attributes. A value that they all have
/// doesn't.
fn option_text(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut attributes = Vec::new();
        for option in tx.links(MODEL, *id, "template_id.option_ids")? {
            attributes.push(tx.link(OPTION, option, "attribute_id")?);
        }
        let mut found = Vec::new();
        for option in tx.links(MODEL, *id, "option_ids")? {
            let own = tx.link(OPTION, option, "attribute_id")?;
            if attributes.iter().filter(|it| **it == own).count() > 1 {
                let sequence = tx.int(OPTION, option, "attribute_id.sequence")?;
                let name = tx.text(OPTION, option, "value_id.name")?;
                found.push((sequence, own, name));
            }
        }
        found.sort();
        let names: Vec<String> = found.into_iter().map(|(_, _, name)| name).collect();
        tx.assign(MODEL, *id, "option_text", names.join(", "))?;
    }
    Ok(())
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut name = tx.text(MODEL, *id, "template_id.name")?;
        let options = tx.text(MODEL, *id, "option_text")?;
        if !options.is_empty() {
            name = format!("{name} ({options})");
        }
        tx.assign(MODEL, *id, "full_name", name)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut label = tx.text(MODEL, *id, "full_name")?;
        let code = tx.text(MODEL, *id, "code")?;
        if !code.is_empty() {
            label = format!("[{code}] {label}");
        }
        tx.assign(MODEL, *id, "label", label)?;
    }
    Ok(())
}

fn price_extra(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let options = tx.links(MODEL, *id, "option_ids")?;
        let extra = tx.sum(OPTION, &options, "extra")?;
        tx.assign(MODEL, *id, "price_extra", extra)?;
    }
    Ok(())
}

fn price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let price = tx.dec(MODEL, *id, "template_id.list_price")?;
        let extra = tx.dec(MODEL, *id, "price_extra")?;
        tx.assign(MODEL, *id, "price", price.add(extra)?)?;
    }
    Ok(())
}

/// Allowed, since some companies give all variants the code of the maker. It is only pointed out.
fn has_same_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        let others = field("code").eq(code.as_str()).and(field("id").ne(*id));
        let found = !code.is_empty() && tx.find(MODEL, others)?.is_some();
        tx.assign(MODEL, *id, "has_same_code", found)?;
    }
    Ok(())
}

fn check_amounts(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let typed = [
            ("cost", "원가"),
            ("weight", "무게(kg)"),
            ("volume", "부피(㎥)"),
        ];
        limit::check(tx, MODEL, *id, &typed)?;
        for (name, text) in [
            ("cost", "'원가'는 0보다 작을 수 없습니다."),
            ("weight", "'무게(kg)'는 0보다 작을 수 없습니다."),
            ("volume", "'부피(㎥)'는 0보다 작을 수 없습니다."),
        ] {
            if tx.dec(MODEL, *id, name)?.is_negative() {
                return Err(refuse(text));
            }
        }
    }
    Ok(())
}

fn give_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "code")?.is_empty() {
            let today = tx.today();
            let code = tx.next_number("base.product", today)?;
            tx.set(MODEL, *id, "code", code)?;
        }
    }
    Ok(())
}

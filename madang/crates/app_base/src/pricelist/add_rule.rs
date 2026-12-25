//! A rule is made where its price list is read. What the dialog doesn't ask for is on the form of the rule.

use super::{MODEL, RULES};
use crate::{PRODUCT_MANAGER, SYSTEM, product, refuse};
use mbase::Res;
use mkernel::*;
use mui::{Button, DialogView, Icon, Param, Screens};

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .action(Action::new("add_rule", "규칙 추가", add_rule).groups(&[PRODUCT_MANAGER, SYSTEM]))
        .action(
            Action::new("rules", "규칙 고치기", rules)
                .visible_when(field("rule_ids").is_set())
                .groups(&[PRODUCT_MANAGER, SYSTEM])
                .read_only(),
        )
        .done()
}

pub(super) fn screens(s: &mut Screens) {
    s.button(
        MODEL,
        "add_rule",
        Button::new().icon(Icon::Plus).asks("base.add_rule"),
    );
    s.button(MODEL, "rules", Button::new().icon(Icon::Edit));
    s.dialog(
        DialogView::new("base.add_rule", "규칙 추가", MODEL)
            .note("고정가나 할인율 가운데 하나를 적으십시오.")
            .param(Param::record("product", "상품", product::MODEL).placeholder("모든 상품"))
            .param(
                Param::record("category", "분류", product::CATEGORY)
                    .placeholder("모든 분류")
                    .help("상품을 고르지 않으면 이 분류와 그 아래 분류에 적용합니다."),
            )
            .param(Param::number("price", "고정가", 6))
            .param(Param::number("percent", "할인(%)", 6).help("판매가에서 뺍니다."))
            .param(Param::date("start", "시작일"))
            .param(Param::date("end", "종료일"))
            .param(Param::number("quantity", "최소 수량", 6).help("상품 단위로 셉니다."))
            .run("add_rule", "추가"),
    );
}

fn add_rule(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let (price, percent) = (args.value("price"), args.value("percent"));
    if price.is_empty() == percent.is_empty() {
        return Err(refuse("'고정가'와 '할인(%)' 가운데 하나만 적어 주십시오."));
    }
    let (product, category) = (args.value("product"), args.value("category"));
    let scope = match (product.is_empty(), category.is_empty()) {
        (false, _) => "product",
        (true, false) => "category",
        (true, true) => "all",
    };
    for id in ids {
        let mut rule = vals! {
            "pricelist_id" => *id,
            "scope" => scope,
            "min_quantity" => args.dec("quantity").unwrap_or_default(),
            "start" => args.value("start"),
            "end" => args.value("end"),
        };
        match scope {
            "product" => rule.put("product_id", product.clone()),
            "category" => rule.put("category_id", category.clone()),
            _ => {}
        }
        if price.is_empty() {
            rule.put("method", "discount");
            rule.put("percent", percent.clone());
        } else {
            rule.put("price", price.clone());
        }
        tx.create(RULES, rule)?;
    }
    Ok(Outcome::Notice("규칙을 추가했습니다.".to_string()))
}

fn rules(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    let title = match ids.first() {
        Some(list) => tx.label(MODEL, *list)?,
        None => String::new(),
    };
    Ok(Outcome::OpenList {
        model: RULES.to_string(),
        domain: field("pricelist_id").is_in(ids.to_vec()),
        title,
    })
}

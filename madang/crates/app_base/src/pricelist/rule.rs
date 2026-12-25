use super::{MODEL, RULES};
use crate::{COST, PRODUCT_MANAGER, SYSTEM, USER, limit, product, refuse, unit};
use mbase::{Dec, Error, Res};
use mcalc::price::{Adjustment, Base, Formula, Rule, Scope};
use mkernel::*;
use std::collections::BTreeSet;

/// A scope, and the field that says which one it is.
const TARGETS: [(&str, &str); 3] = [
    ("category", "category_id"),
    ("template", "template_id"),
    ("product", "product_id"),
];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let scopes = [
        ("all", "모든 상품"),
        ("category", "분류"),
        ("template", "상품의 모든 옵션"),
        ("product", "상품 하나"),
    ];
    let methods = [
        ("fixed", "고정가"),
        ("discount", "할인"),
        ("markup", "가산"),
    ];
    let bases = [
        ("list_price", "판매가"),
        ("cost", "원가"),
        ("pricelist", "다른 가격표"),
    ];
    let amount = |label: &str, help: &str| decimal(label).help(help);
    b.model(RULES, "가격 규칙")
        .field(
            "pricelist_id",
            many2one("가격표", MODEL).required().on_delete_cascade(),
        )
        .field("scope", choice("대상", &scopes).required().default("all"))
        .field(
            "category_id",
            many2one("분류", product::CATEGORY).on_delete_cascade(),
        )
        .field(
            "template_id",
            many2one("상품", product::TEMPLATE).on_delete_cascade(),
        )
        .field(
            "product_id",
            many2one("상품", product::MODEL).on_delete_cascade(),
        )
        .field(
            "min_quantity",
            amount(
                "최소 수량",
                "상품 단위로, 이만큼부터 적용합니다. 0이면 언제나입니다.",
            ),
        )
        .field(
            "unit_id",
            many2one("적용 단위", unit::MODEL)
                .on_delete_restrict()
                .help("이 단위로 주문할 때만 적용하고, 최소 수량도 이 단위입니다."),
        )
        .field("start", date("시작일"))
        .field("end", date("종료일"))
        .field(
            "method",
            choice("방식", &methods).required().default("fixed"),
        )
        .field(
            "price",
            amount("고정가", "가격표 통화로, 상품 단위 하나의 가격입니다."),
        )
        .field(
            "base",
            choice("기준", &bases).required().default("list_price"),
        )
        .field(
            "base_pricelist_id",
            many2one("기준 가격표", MODEL).on_delete_restrict(),
        )
        .field("percent", decimal("비율(%)"))
        .field(
            "round",
            amount(
                "끝자리 맞춤",
                "10이면 10의 배수로 맞춥니다. 0이면 맞추지 않습니다.",
            ),
        )
        .field(
            "surcharge",
            amount("더할 금액", "끝자리를 맞춘 뒤에 더합니다."),
        )
        .field(
            "min_margin",
            amount(
                "최소 차액",
                "기준보다 적어도 이만큼 비쌉니다. 0이면 정하지 않습니다.",
            ),
        )
        .field(
            "max_margin",
            amount(
                "최대 차액",
                "기준보다 많아도 이만큼까지 비쌉니다. 0이면 정하지 않습니다.",
            ),
        )
        .field(
            "target",
            text("적용 대상").compute(
                target,
                &[
                    "scope",
                    "category_id.full_name",
                    "template_id.name",
                    "product_id.label",
                ],
            ),
        )
        .field(
            "summary",
            text("가격").compute(
                summary,
                &[
                    "method",
                    "price",
                    "base",
                    "base_pricelist_id.name",
                    "percent",
                    "round",
                    "surcharge",
                ],
            ),
        )
        .title("target")
        .order("scope, min_quantity desc, id desc")
        .constraint(
            &["scope", "category_id", "template_id", "product_id"],
            check_target,
        )
        .constraint(
            &[
                "method",
                "percent",
                "price",
                "round",
                "min_quantity",
                "surcharge",
            ],
            check_amounts,
        )
        .constraint(&["min_margin", "max_margin", "start", "end"], check_ranges)
        .constraint(
            &["pricelist_id", "method", "base", "base_pricelist_id"],
            check_base,
        )
        .on_create(tidy)
        .on_change(&["scope", "method", "base"], tidy)
        .permit(
            USER,
            "r",
            field("pricelist_id")
                .allows(Access::Read)
                .and(field("method").eq("fixed").or(field("base").ne("cost"))),
        )
        .permit(COST, "r", field("pricelist_id").allows(Access::Read))
        .permit(
            PRODUCT_MANAGER,
            "crud",
            field("pricelist_id").allows(Access::Read),
        )
        .permit(SYSTEM, "crud", field("pricelist_id").allows(Access::Read))
        .done()
}

/// The rule for `mcalc`.
pub(super) fn read(tx: &mut Tx, id: i64) -> Res<Rule> {
    let mut scope = Scope::All;
    for (name, link) in TARGETS {
        let Some(target) = tx.link(RULES, id, link)? else {
            continue;
        };
        scope = match name {
            "category" => Scope::Category(target),
            "template" => Scope::Product(target),
            _ => Scope::Variant(target),
        };
    }
    Ok(Rule {
        id,
        scope,
        unit: tx.link(RULES, id, "unit_id")?,
        min_quantity: tx.dec(RULES, id, "min_quantity")?,
        start: tx.date(RULES, id, "start")?,
        end: tx.date(RULES, id, "end")?,
        formula: formula(tx, id)?,
    })
}

fn formula(tx: &mut Tx, id: i64) -> Res<Formula> {
    let method = tx.text(RULES, id, "method")?;
    if method == "fixed" {
        return Ok(Formula::Fixed(tx.dec(RULES, id, "price")?));
    }
    let base = tx.text(RULES, id, "base")?;
    let base = match tx.link(RULES, id, "base_pricelist_id")? {
        Some(list) if base == "pricelist" => Base::Pricelist(list),
        _ if base == "cost" => Base::Cost,
        _ => Base::ListPrice,
    };
    let percent = tx.dec(RULES, id, "percent")?;
    Ok(Formula::Adjusted(Adjustment {
        base,
        discount: if method == "markup" {
            Dec::ZERO.sub(percent)?
        } else {
            percent
        },
        round: set(tx.dec(RULES, id, "round")?),
        surcharge: tx.dec(RULES, id, "surcharge")?,
        min_margin: set(tx.dec(RULES, id, "min_margin")?),
        max_margin: set(tx.dec(RULES, id, "max_margin")?),
    }))
}

/// Zero means that nothing was set.
fn set(amount: Dec) -> Option<Dec> {
    Some(amount).filter(|amount| !amount.is_zero())
}

/// Somebody who changes their mind on the form leaves the first choice behind.
fn tidy(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let scope = tx.text(RULES, *id, "scope")?;
        for (name, link) in TARGETS {
            if name != scope && tx.link(RULES, *id, link)?.is_some() {
                tx.set(RULES, *id, link, Value::Null)?;
            }
        }
        let uses_list = tx.text(RULES, *id, "method")? != "fixed"
            && tx.text(RULES, *id, "base")? == "pricelist";
        if !uses_list && tx.link(RULES, *id, "base_pricelist_id")?.is_some() {
            tx.set(RULES, *id, "base_pricelist_id", Value::Null)?;
        }
    }
    Ok(())
}

fn target(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let scope = tx.text(RULES, *id, "scope")?;
        let text = match scope.as_str() {
            "category" => tx.text(RULES, *id, "category_id.full_name")?,
            "template" => tx.text(RULES, *id, "template_id.name")?,
            "product" => tx.text(RULES, *id, "product_id.label")?,
            _ => "모든 상품".to_string(),
        };
        tx.assign(RULES, *id, "target", text)?;
    }
    Ok(())
}

fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let method = tx.text(RULES, *id, "method")?;
        let text = if method == "fixed" {
            format!("고정가 {}", tx.dec(RULES, *id, "price")?.shown())
        } else {
            adjusted(tx, *id, &method)?
        };
        tx.assign(RULES, *id, "summary", text)?;
    }
    Ok(())
}

/// With as many digits as it needs.
fn adjusted(tx: &mut Tx, id: i64, method: &str) -> Res<String> {
    let base = match tx.text(RULES, id, "base")?.as_str() {
        "cost" => "원가".to_string(),
        "pricelist" => tx.text(RULES, id, "base_pricelist_id.name")?,
        _ => "판매가".to_string(),
    };
    let percent = tx.dec(RULES, id, "percent")?;
    let word = if method == "markup" {
        "가산"
    } else {
        "할인"
    };
    let mut text = format!("{base}에서 {percent}% {word}");
    let round = tx.dec(RULES, id, "round")?;
    if !round.is_zero() {
        text = format!("{text}, {} 단위", round.shown());
    }
    let surcharge = tx.dec(RULES, id, "surcharge")?;
    if surcharge.is_positive() {
        text = format!("{text}, +{}", surcharge.shown());
    } else if surcharge.is_negative() {
        text = format!("{text}, {}", surcharge.shown());
    }
    Ok(text)
}

fn check_target(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let scope = tx.text(RULES, *id, "scope")?;
        for (name, link) in TARGETS {
            let is_set = tx.link(RULES, *id, link)?.is_some();
            if name == scope && !is_set {
                return Err(refuse(if name == "category" {
                    "'분류'를 골라 주십시오."
                } else {
                    "'상품'을 골라 주십시오."
                }));
            }
            if name != scope && is_set {
                return Err(refuse(
                    "'대상'에 맞지 않는 분류나 상품이 있습니다. 하나만 정해 주십시오.",
                ));
            }
        }
    }
    Ok(())
}

fn check_amounts(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for (name, label) in [
            ("price", "고정가"),
            ("percent", "비율(%)"),
            ("round", "끝자리 맞춤"),
            ("min_quantity", "최소 수량"),
        ] {
            limit::check(tx, RULES, *id, &[(name, label)])?;
            if tx.dec(RULES, *id, name)?.is_negative() {
                return Err(Error::Invalid(format!(
                    "'{label}'은(는) 0보다 작을 수 없습니다."
                )));
            }
        }
        limit::check(tx, RULES, *id, &[("surcharge", "더할 금액")])?;
        let is_discount = tx.text(RULES, *id, "method")? == "discount";
        if is_discount && tx.dec(RULES, *id, "percent")? > Dec::from(100) {
            return Err(refuse("'비율(%)'은 할인일 때 100까지입니다."));
        }
    }
    Ok(())
}

fn check_ranges(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let typed = [("min_margin", "최소 차액"), ("max_margin", "최대 차액")];
        limit::check(tx, RULES, *id, &typed)?;
        let lowest = set(tx.dec(RULES, *id, "min_margin")?);
        let highest = set(tx.dec(RULES, *id, "max_margin")?);
        if lowest.zip(highest).is_some_and(|(low, high)| high < low) {
            return Err(refuse("'최소 차액'은 최대 차액보다 클 수 없습니다."));
        }
        let (start, end) = (tx.date(RULES, *id, "start")?, tx.date(RULES, *id, "end")?);
        if start.zip(end).is_some_and(|(start, end)| end < start) {
            return Err(refuse("'종료일'은 시작일보다 빠를 수 없습니다."));
        }
    }
    Ok(())
}

fn check_base(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(RULES, *id, "method")? == "fixed" || tx.text(RULES, *id, "base")? != "pricelist"
        {
            continue;
        }
        let list = tx.link(RULES, *id, "pricelist_id")?;
        let Some(base) = tx.link(RULES, *id, "base_pricelist_id")? else {
            return Err(refuse("'기준 가격표'를 골라 주십시오."));
        };
        let bases = bases_of(tx, base)?;
        if list.is_some_and(|list| bases.contains(&list)) {
            return Err(refuse(
                "가격표가 돌고 돌아 자기 자신을 기준으로 삼을 수 없습니다.",
            ));
        }
    }
    Ok(())
}

/// The list itself and all that its rules build on.
pub(super) fn bases_of(tx: &mut Tx, list: i64) -> Res<BTreeSet<i64>> {
    let mut found = BTreeSet::new();
    let mut open = vec![list];
    while let Some(list) = open.pop() {
        if !found.insert(list) {
            continue;
        }
        let rules = field("pricelist_id")
            .eq(list)
            .and(field("base_pricelist_id").is_set());
        for rule in tx.search(RULES, rules)? {
            open.extend(tx.link(RULES, rule, "base_pricelist_id")?);
        }
    }
    Ok(found)
}

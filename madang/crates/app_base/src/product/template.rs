use super::{CATEGORY, MODEL, TEMPLATE};
use crate::{PRODUCT_MANAGER, SYSTEM, USER, limit, refuse, unit};
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let types = [("goods", "물품"), ("service", "서비스")];
    b.model(TEMPLATE, "상품 공통 정보")
        .field("name", text("이름").required().tracked())
        .field("type", choice("종류", &types).required().default("goods"))
        .field(
            "is_stocked",
            boolean("재고 관리")
                .compute(is_stocked, &["type"])
                .stored()
                .editable()
                .help("끄면 입출고는 하지만 남은 수량을 세지 않습니다."),
        )
        .field(
            "category_id",
            many2one("분류", CATEGORY)
                .required()
                .default_with(usual_category),
        )
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .required()
                .default_with(usual_unit)
                .help("재고와 원가를 이 단위로 셉니다."),
        )
        .field(
            "list_price",
            decimal("판매가")
                .tracked()
                .help("회사 통화로, 단위 하나의 세금을 뺀 가격입니다."),
        )
        .field("can_sell", boolean("판매 가능").default(true))
        .field("can_buy", boolean("구매 가능").default(true))
        .field(
            "company_id",
            many2one("우리 회사", "res.company").help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("sale_text", multiline("견적서에 적을 설명"))
        .field("note", multiline("내부 메모"))
        .field("active", boolean("사용").default(true).tracked())
        .field("variant_ids", one2many("상품", MODEL, "template_id"))
        .field(
            "variant_count",
            integer("상품 수")
                .compute(variant_count, &["variant_ids"])
                .stored(),
        )
        .order("name, id")
        .search_by(&["name", "variant_ids.code", "variant_ids.barcode"])
        .constraint(&["type", "is_stocked"], check_service)
        .constraint(&["list_price"], check_price)
        .onchange(&["unit_id"], warn_of_unit)
        .onchange(&["type"], suit_category)
        .on_change(&["variant_count"], go_with_last)
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .logged()
        .done()
}

fn usual_category(tx: &mut Tx) -> Res<Value> {
    Ok(Value::Ref(tx.xid("base.category/goods")?))
}

fn usual_unit(tx: &mut Tx) -> Res<Value> {
    Ok(Value::Ref(tx.xid("base.unit/piece")?))
}

fn is_stocked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_goods = tx.text(TEMPLATE, *id, "type")? == "goods";
        tx.assign(TEMPLATE, *id, "is_stocked", is_goods)?;
    }
    Ok(())
}

/// Income goes to the account of the category, so a service must not stay among the goods. A category that somebody chose
/// is theirs.
fn suit_category(tx: &mut Tx, id: i64) -> Res<()> {
    let goods = tx.xid("base.category/goods")?;
    let service = tx.xid("base.category/service")?;
    let is_service = tx.text(TEMPLATE, id, "type")? == "service";
    let (other, usual) = if is_service {
        (goods, service)
    } else {
        (service, goods)
    };
    if tx.link(TEMPLATE, id, "category_id")? == Some(other) {
        tx.set(TEMPLATE, id, "category_id", usual)?;
    }
    Ok(())
}

fn variant_count(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let variants = tx.links(TEMPLATE, *id, "variant_ids")?;
        tx.assign(TEMPLATE, *id, "variant_count", variants.len())?;
    }
    Ok(())
}

fn check_service(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_service = tx.text(TEMPLATE, *id, "type")? == "service";
        if is_service && tx.flag(TEMPLATE, *id, "is_stocked")? {
            return Err(refuse("'재고 관리'는 서비스에 쓸 수 없습니다."));
        }
    }
    Ok(())
}

fn check_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, TEMPLATE, *id, &[("list_price", "판매가")])?;
    }
    Ok(())
}

fn warn_of_unit(tx: &mut Tx, id: i64) -> Res<()> {
    if !tx.is_new(TEMPLATE, id)? {
        tx.notice("이미 적은 수량과 가격은 새 단위로 바뀌지 않습니다.");
    }
    Ok(())
}

/// What the variants shared goes with the last of them.
fn go_with_last(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.links(TEMPLATE, *id, "variant_ids")?.is_empty() {
            tx.delete(TEMPLATE, &[*id])?;
        }
    }
    Ok(())
}

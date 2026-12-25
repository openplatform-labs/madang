//! Counts: what somebody found at a place, against what the books say. Posting a count books the difference, so it stays
//! right even if goods have moved since they were counted.

use crate::quant::{self, Place};
use crate::{
    MANAGER, USER, complete, entry, location, lot, moves, must, pick, refuse, reserve, setting,
    warehouse,
};
use app_base::{limit, product};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use mui::AskedRow;
use std::collections::BTreeSet;

pub const MODEL: &str = "stock.count";

const STATES: [(&str, &str); 4] = [
    ("open", "셀 것"),
    ("counted", "확정 전"),
    ("done", "완료"),
    ("cancelled", "취소"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let unfinished = field("state").is_in(["open", "counted"]);
    b.model(MODEL, "실사")
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .required()
                .limit_to(field("is_stocked").eq(true)),
        )
        .field(
            "location_id",
            many2one("위치", location::MODEL)
                .required()
                .default_with(warehouse::usual_stock)
                .limit_to(field("kind").eq("internal")),
        )
        .field(
            "lot_id",
            many2one("로트·일련번호", lot::MODEL)
                .on_delete_restrict()
                .limit_to(field("product_id").eq(this("product_id"))),
        )
        .field(
            "book",
            decimal("장부 수량")
                .readonly()
                .help("실제 수량을 적을 때 장부에 있던 수량입니다."),
        )
        .field("counted", decimal("실제 수량").tracked())
        .field(
            "difference",
            decimal("차이")
                .compute(difference, &["state", "book", "counted"])
                .stored(),
        )
        .field(
            "result",
            text("실사 결과").compute(result, &["state", "counted", "difference"]),
        )
        .field("date", date("실사일").required().default(today()))
        .field(
            "user_id",
            many2one("담당자", "res.users")
                .default(me())
                .on_delete_restrict(),
        )
        .field(
            "state",
            choice("상태", &STATES)
                .default("counted")
                .readonly()
                .tracked()
                .indexed(),
        )
        .field("note", text("사유"))
        .field(
            "move_id",
            many2one("조정", moves::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field("unit_id", related("단위", "product_id.unit_id"))
        .field(
            "company_id",
            related("회사", "location_id.company_id").stored(),
        )
        .field(
            "warehouse_id",
            related("창고", "location_id.warehouse_id").stored(),
        )
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .order("date desc, location_id, product_id, id")
        .search_by(&[
            "product_id.label",
            "product_id.barcode",
            "location_id.full_name",
            "lot_id.name",
        ])
        .unique_when(
            &["product_id", "location_id", "lot_id"],
            unfinished.clone(),
            "이 상품은 같은 위치에서 이미 세고 있습니다.",
        )
        .constraint(&["counted"], check_counted)
        .constraint(
            &[
                "product_id.tracking",
                "product_id.is_stocked",
                "lot_id.product_id",
            ],
            check_lot,
        )
        .constraint(&["location_id.kind"], check_place)
        .on_create(note_book)
        .on_change(&["counted"], note_new_count)
        .action(
            Action::new("enter", "수량 입력", enter_action)
                .visible_when(unfinished.clone())
                .groups(&[USER]),
        )
        .action(
            Action::new("post", "확정", post_action)
                .visible_when(field("state").eq("counted"))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("cancel", "취소", cancel_action)
                .visible_when(unfinished.clone())
                .groups(&[USER])
                .ask("이 실사를 취소할까요?"),
        )
        .permit(USER, "r", Domain::All)
        .permit(USER, "cud", unfinished)
        .restrict("crud", in_my_companies())
        .logged()
        .done()?;
    b.extend(quant::MODEL)
        .action(
            Action::new("count", "실사", count_action)
                .groups(&[USER])
                .read_only(),
        )
        .done()?;
    b.extend(location::MODEL)
        .action(
            Action::new("count", "실사 시작", plan_action)
                .visible_when(field("kind").is_in(["internal", "view"]))
                .groups(&[USER])
                .read_only(),
        )
        .done()
}

/// Notes that somebody found this quantity at the place of the count, now.
pub fn enter(tx: &mut Tx, count: i64, counted: Dec) -> Res<()> {
    crate::work(tx, |tx| {
        let book = book_of(tx, count)?;
        let vals = vals! { "counted" => counted, "book" => book, "state" => "counted" };
        tx.write(MODEL, &[count], vals)
    })
}

/// Books the difference that a count found.
pub fn post(tx: &mut Tx, count: i64, date: Date) -> Res<()> {
    crate::work(tx, |tx| {
        if tx.text(MODEL, count, "state")? != "counted" {
            return Err(refuse("실제 수량을 적은 실사만 확정할 수 있습니다."));
        }
        let difference = tx.dec(MODEL, count, "difference")?;
        if !difference.is_zero() {
            let own = adjust(tx, count, difference, date)?;
            tx.set(MODEL, count, "move_id", own)?;
        }
        tx.set(MODEL, count, "state", "done")
    })
}

/// Plans to count everything that lies at a place and below it, and gives the counts, also those that are open already.
pub fn plan(tx: &mut Tx, location: i64) -> Res<Vec<i64>> {
    crate::work(tx, |tx| {
        let mut counts = Vec::new();
        let here = field("location_id").child_of(location);
        for quant in tx.search(
            quant::MODEL,
            here.and(field("location_id.kind").eq("internal")),
        )? {
            counts.push(count_of(tx, quant)?);
        }
        Ok(counts)
    })
}

/// The open count of what `stock.quant` record `quant` stands for, made if there is none.
fn count_of(tx: &mut Tx, quant: i64) -> Res<i64> {
    let product = tx.link(quant::MODEL, quant, "product_id")?;
    let location = tx.link(quant::MODEL, quant, "location_id")?;
    let lot = tx.link(quant::MODEL, quant, "lot_id")?;
    let same_lot = match lot {
        Some(lot) => field("lot_id").eq(lot),
        None => field("lot_id").is_empty(),
    };
    let known = field("product_id")
        .eq(product)
        .and(field("location_id").eq(location))
        .and(same_lot)
        .and(field("state").is_in(["open", "counted"]));
    if let Some(known) = tx.find(MODEL, known)? {
        return Ok(known);
    }
    let vals = vals! {
        "product_id" => product,
        "location_id" => location,
        "lot_id" => lot,
        "state" => "open",
    };
    tx.create(MODEL, vals)
}

/// Makes the line that brings the books to what was found, and does it.
fn adjust(tx: &mut Tx, count: i64, difference: Dec, date: Date) -> Res<i64> {
    let product = must(tx.link(MODEL, count, "product_id")?, "상품")?;
    let here = must(tx.link(MODEL, count, "location_id")?, "위치")?;
    let lot = tx.link(MODEL, count, "lot_id")?;
    let company = tx.link(MODEL, count, "company_id")?;
    let outside = location::loss(tx)?;
    let quantity = difference.abs()?;
    let (source, target) = if difference.is_positive() {
        (outside, here)
    } else {
        (here, outside)
    };
    let place = Place {
        product,
        location: source,
        lot,
    };
    if difference.is_negative() {
        let there = quant::row_at(tx, place)?.quantity;
        if there < quantity && !setting::allows_negative(tx, company)? {
            let name = tx.text(product::MODEL, product, "full_name")?;
            return Err(refuse(&format!(
                "'{name}'은(는) 센 뒤에 나가서 {}만 남았습니다. 다시 세어 주십시오.",
                there.shown()
            )));
        }
    }
    let vals = vals! {
        "product_id" => product,
        "quantity" => quantity,
        "source_id" => source,
        "target_id" => target,
        "company_id" => company,
    };
    let own = tx.create(moves::MODEL, vals)?;
    let mut goods = pick::Goods::new();
    goods.insert(place, quantity);
    complete::carry(tx, own, &goods, date)?;
    complete::finish(tx, own, date)?;
    reserve::settle(tx, &BTreeSet::from([product]), BTreeSet::new())?;
    Ok(own)
}

fn book_of(tx: &mut Tx, count: i64) -> Res<Dec> {
    let product = tx.link(MODEL, count, "product_id")?;
    let location = tx.link(MODEL, count, "location_id")?;
    let lot = tx.link(MODEL, count, "lot_id")?;
    let Some((product, location)) = product.zip(location) else {
        return Ok(Dec::ZERO);
    };
    let place = Place {
        product,
        location,
        lot,
    };
    Ok(quant::row_at(tx, place)?.quantity)
}

fn difference(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        let difference = if state == "open" {
            Dec::ZERO
        } else {
            tx.dec(MODEL, *id, "counted")?
                .sub(tx.dec(MODEL, *id, "book")?)?
        };
        tx.assign(MODEL, *id, "difference", difference)?;
    }
    Ok(())
}

/// For lists, where the zero of a place that nobody has counted yet would look like a finding.
fn result(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        let counted = tx.dec(MODEL, *id, "counted")?;
        let difference = tx.dec(MODEL, *id, "difference")?;
        let text = if state == "open" || state == "cancelled" {
            String::new()
        } else if difference.is_zero() {
            format!("{} (맞음)", counted.shown())
        } else if difference.is_positive() {
            format!("{} (+{})", counted.shown(), difference.shown())
        } else {
            format!("{} ({})", counted.shown(), difference.shown())
        };
        tx.assign(MODEL, *id, "result", text)?;
    }
    Ok(())
}

fn check_counted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "counted")?.is_negative() {
            return Err(refuse("'실제 수량'은 0보다 작을 수 없습니다."));
        }
        limit::check(tx, MODEL, *id, &[("counted", "실제 수량")])?;
    }
    Ok(())
}

fn check_lot(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.flag(MODEL, *id, "product_id.is_stocked")? {
            return Err(refuse("재고를 관리하는 상품만 셀 수 있습니다."));
        }
        let is_tracked = tx.text(MODEL, *id, "product_id.tracking")? != "none";
        let lot = tx.link(MODEL, *id, "lot_id")?;
        if is_tracked != lot.is_some() {
            return Err(refuse(if is_tracked {
                "'로트·일련번호'를 고르십시오. 이 상품은 번호별로 셉니다."
            } else {
                "이 상품은 로트·일련번호로 관리하지 않습니다."
            }));
        }
        if lot.is_some()
            && tx.link(MODEL, *id, "lot_id.product_id")? != tx.link(MODEL, *id, "product_id")?
        {
            return Err(refuse("'로트·일련번호'가 다른 상품의 것입니다."));
        }
    }
    Ok(())
}

fn check_place(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "location_id.kind")? != "internal" {
            return Err(refuse("'위치'는 보관 위치여야 합니다."));
        }
    }
    Ok(())
}

fn note_book(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? == "done" {
            continue;
        }
        let book = book_of(tx, *id)?;
        tx.set(MODEL, *id, "book", book)?;
    }
    Ok(())
}

fn note_new_count(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if state == "open" || state == "counted" {
            let counted = tx.dec(MODEL, *id, "counted")?;
            enter(tx, *id, counted)?;
        }
    }
    Ok(())
}

fn enter_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    if !args.has("counts") {
        return Ok(ask("stock.count.enter"));
    }
    let mut entered = 0usize;
    for (id, counted) in found(args)? {
        if ids.contains(&id) {
            enter(tx, id, counted)?;
            entered = entered.saturating_add(1);
        }
    }
    if entered == 0 {
        return Err(nothing_entered());
    }
    Ok(Outcome::Notice(format!("{entered}건을 적었습니다.")))
}

fn post_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    let today = tx.today();
    for id in ids {
        post(tx, *id, today)?;
    }
    Ok(Outcome::Notice(format!(
        "실사 {}건을 확정했습니다.",
        ids.len()
    )))
}

fn cancel_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    tx.sudo(|tx| tx.write(MODEL, ids, vals! { "state" => "cancelled" }))?;
    Ok(Outcome::Done)
}

/// From the stock on hand: what was found is written down at once, and waits for the manager.
fn count_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    if !args.has("counts") {
        return Ok(ask("stock.count.quants"));
    }
    let mut entered = Vec::new();
    for (quant, counted) in found(args)? {
        if ids.contains(&quant) {
            let count = tx.sudo(|tx| count_of(tx, quant))?;
            enter(tx, count, counted)?;
            entered.push(count);
        }
    }
    if entered.is_empty() {
        return Err(nothing_entered());
    }
    if tx.has_group(MANAGER)? {
        return Ok(Outcome::OpenList {
            model: MODEL.to_string(),
            domain: field("id").is_in(entered),
            title: "방금 센 것".to_string(),
        });
    }
    Ok(Outcome::Notice(format!(
        "{}건을 적었습니다. 창고 관리자가 확정하면 재고에 반영됩니다.",
        entered.len()
    )))
}

fn plan_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    let mut counts = Vec::new();
    for id in ids {
        counts.extend(plan(tx, *id)?);
    }
    if counts.is_empty() {
        return Err(refuse("이 위치에는 셀 재고가 없습니다."));
    }
    Ok(Outcome::OpenList {
        model: MODEL.to_string(),
        domain: field("id").is_in(counts),
        title: "셀 것".to_string(),
    })
}

fn nothing_entered() -> Error {
    refuse("'실제 수량'을 적으십시오. 없으면 0으로 적습니다.")
}

/// The answers that have a quantity. An empty one means that nobody counted there.
fn found(args: &Vals) -> Res<Vec<(i64, Dec)>> {
    let mut found = Vec::new();
    for row in args.rows("counts") {
        if !row.value("counted").is_empty() {
            found.push((row.int("id")?, row.dec("counted")?));
        }
    }
    Ok(found)
}

/// The rows of the dialog for counts.
pub(crate) fn rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    for id in ids {
        let title = title(tx, MODEL, *id)?;
        let mut row = vals! { "product" => title };
        if tx.text(MODEL, *id, "state")? == "counted" {
            row.put("counted", tx.dec(MODEL, *id, "counted")?);
        }
        let codes = codes(tx, MODEL, *id)?;
        rows.push(AskedRow::new(*id, row).codes(&codes).cmd());
    }
    Ok(vals! { "counts" => rows })
}

/// The rows of the dialog for the stock on hand.
pub(crate) fn quant_rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    for id in ids {
        let title = title(tx, quant::MODEL, *id)?;
        let codes = codes(tx, quant::MODEL, *id)?;
        let row = AskedRow::new(*id, vals! { "product" => title });
        rows.push(row.codes(&codes).cmd());
    }
    Ok(vals! { "counts" => rows })
}

fn codes(tx: &mut Tx, model: &str, id: i64) -> Res<Vec<String>> {
    let Some(product) = tx.link(model, id, "product_id")? else {
        return Ok(Vec::new());
    };
    let lot = tx.link(model, id, "lot_id")?;
    entry::codes(tx, product, lot)
}

/// Without the quantity in the books, which would invite to write just that.
fn title(tx: &mut Tx, model: &str, id: i64) -> Res<String> {
    let mut title = tx.link_label(model, id, "product_id")?;
    if tx.link(model, id, "lot_id")?.is_some() {
        title = format!("{title} · {}", tx.link_label(model, id, "lot_id")?);
    }
    Ok(format!(
        "{title} · {} ({})",
        tx.link_label(model, id, "location_id")?,
        tx.link_label(model, id, "unit_id")?
    ))
}

fn ask(name: &str) -> Outcome {
    Outcome::Dialog {
        name: name.to_string(),
        args: Vals::new(),
    }
}

//! Transfers: goods that arrive, leave, change their place or are thrown away, as one paper for the warehouse.

use crate::{USER, entry, location, refuse, returns, state, steps, warehouse};
use app_base::partner;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "stock.transfer";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    In,
    Out,
    Internal,
    Scrap,
}

impl Kind {
    pub fn code(&self) -> &'static str {
        match self {
            Kind::In => "in",
            Kind::Out => "out",
            Kind::Internal => "internal",
            Kind::Scrap => "scrap",
        }
    }
}

/// Kind, label, number sequence, prefix.
const KINDS: [(&str, &str, &str, &str); 4] = [
    ("in", "입고", "stock.in", "IN{yy}{month}-"),
    ("out", "출고", "stock.out", "OUT{yy}{month}-"),
    ("internal", "이동", "stock.internal", "MV{yy}{month}-"),
    ("scrap", "폐기", "stock.scrap", "SC{yy}{month}-"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let mut kinds = Vec::new();
    for (kind, label, code, prefix) in KINDS {
        kinds.push((kind, label));
        b.sequence(Sequence::new(code, label, prefix));
    }
    b.model(MODEL, "입출고")
        .field("name", text("번호").readonly().no_copy().indexed())
        .field("kind", choice("종류", &kinds).required().default("out"))
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .on_delete_restrict()
                .tracked(),
        )
        .field(
            "warehouse_id",
            many2one("창고", warehouse::MODEL)
                .required()
                .default_with(warehouse::default_warehouse),
        )
        .field(
            "company_id",
            related("회사", "warehouse_id.company_id").stored(),
        )
        .field("source_id", place("출발 위치"))
        .field("target_id", place("도착 위치"))
        .compute(
            &["source_id", "target_id"],
            places,
            &["kind", "warehouse_id.stock_id"],
        )
        .field(
            "date",
            date("예정일")
                .required()
                .default(today())
                .tracked()
                .indexed(),
        )
        .field("done_date", date("완료일").readonly().no_copy().indexed())
        .field(
            "origin",
            text("근거")
                .carried()
                .help("주문 번호처럼 이 입출고를 만든 문서입니다."),
        )
        .field(
            "state",
            choice("상태", &state::LABELS)
                .default("draft")
                .readonly()
                .tracked()
                .indexed(),
        )
        .field("backorder_of_id", earlier("먼저 처리한 입출고"))
        .field("return_of_id", earlier("원래 입출고"))
        .field("note", multiline("메모"))
        .order("date desc, id desc")
        .search_by(&["name", "origin", "partner_id.label"])
        .constraint(
            &[
                "kind",
                "company_id",
                "source_id.kind",
                "source_id.company_id",
                "target_id.kind",
                "target_id.company_id",
            ],
            check_places,
        )
        .on_create(give_number)
        .on_change(&["kind"], keep_kind)
        .on_change(&["warehouse_id", "source_id", "target_id"], keep_places)
        .on_delete(keep_confirmed)
        .action(
            Action::new("confirm", "확정", steps::confirm_action)
                .visible_when(field("state").eq("draft"))
                .groups(&[USER]),
        )
        .action(
            Action::new("complete", "완료", entry::complete_action)
                .visible_when(field("state").is_in(state::OPEN))
                .groups(&[USER]),
        )
        .action(
            Action::new("enter", "수량 입력", entry::enter_action)
                .visible_when(field("state").is_in(state::OPEN))
                .groups(&[USER]),
        )
        .action(
            Action::new("claim", "먼저 배정", steps::claim_action)
                .visible_when(
                    field("state")
                        .is_in(["waiting", "partial"])
                        .and(field("kind").ne("in")),
                )
                .groups(&[USER]),
        )
        .action(
            Action::new("cancel", "취소", steps::cancel_action)
                .visible_when(field("state").is_in(state::UNFINISHED))
                .groups(&[USER])
                .ask("이 입출고를 취소할까요? 예약한 재고는 풀립니다."),
        )
        .action(
            Action::new("return", "반품", returns::open_action)
                .visible_when(
                    field("state")
                        .eq("done")
                        .and(field("kind").is_in(["in", "out"])),
                )
                .groups(&[USER])
                .read_only(),
        )
        .permit(USER, "r", Domain::All)
        .permit(USER, "cu", field("state").is_in(state::UNFINISHED))
        .permit(USER, "d", field("state").eq("draft"))
        .restrict("crud", in_my_companies())
        .logged()
        .done()?;
    b.extend(MODEL)
        .field(
            "backorder_ids",
            one2many("나머지", MODEL, "backorder_of_id"),
        )
        .field("return_ids", one2many("반품", MODEL, "return_of_id"))
        .done()
}

fn place(label: &str) -> Field {
    many2one(label, location::MODEL)
        .required()
        .on_delete_restrict()
        .stored()
        .editable()
        .limit_to(field("kind").ne("view"))
}

fn earlier(label: &str) -> Field {
    many2one(label, MODEL)
        .on_delete_restrict()
        .readonly()
        .carried()
}

/// The transfer's kind.
pub fn kind(tx: &mut Tx, transfer: i64) -> Res<Kind> {
    let kind = tx.sudo(|tx| tx.text(MODEL, transfer, "kind"))?;
    Ok(match kind.as_str() {
        "in" => Kind::In,
        "internal" => Kind::Internal,
        "scrap" => Kind::Scrap,
        _ => Kind::Out,
    })
}

fn places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let stock = tx.link(MODEL, *id, "warehouse_id.stock_id")?;
        let (source, target) = match tx.text(MODEL, *id, "kind")?.as_str() {
            "in" => (Some(location::supplier(tx)?), stock),
            "out" => (stock, Some(location::customer(tx)?)),
            "scrap" => (stock, Some(location::scrap(tx)?)),
            _ => (stock, None),
        };
        tx.assign(MODEL, *id, "source_id", source)?;
        tx.assign(MODEL, *id, "target_id", target)?;
    }
    Ok(())
}

fn check_places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "company_id")?;
        for path in ["source_id.company_id", "target_id.company_id"] {
            let own = tx.link(MODEL, *id, path)?;
            if own.is_some() && own != company {
                return Err(refuse("위치와 창고의 회사가 다릅니다."));
            }
        }
        let source = tx.text(MODEL, *id, "source_id.kind")?;
        let target = tx.text(MODEL, *id, "target_id.kind")?;
        if source == "view" || target == "view" {
            return Err(refuse(
                "묶음 위치에는 물건을 둘 수 없습니다. 그 안의 위치를 고르십시오.",
            ));
        }
        let from_us = is_ours(&source);
        let to_us = is_ours(&target);
        let (is_right, text) = match tx.text(MODEL, *id, "kind")?.as_str() {
            "in" => (
                !from_us && to_us,
                "입고는 밖에서 우리 위치로 들어와야 합니다.",
            ),
            "out" => (
                from_us && !to_us,
                "출고는 우리 위치에서 밖으로 나가야 합니다.",
            ),
            "scrap" => (
                from_us && target == "loss",
                "폐기는 우리 위치에서 폐기 위치로 나가야 합니다.",
            ),
            _ => (from_us && to_us, "이동은 우리 위치끼리만 합니다."),
        };
        if !is_right {
            return Err(refuse(text));
        }
        if tx.link(MODEL, *id, "source_id")? == tx.link(MODEL, *id, "target_id")? {
            return Err(refuse("'도착 위치'가 출발 위치와 같습니다."));
        }
    }
    Ok(())
}

fn is_ours(kind: &str) -> bool {
    kind == "internal" || kind == "transit"
}

/// Makes a transfer that has its number at once. The hook alone gives it at the end of an action, too late for what the
/// action wants to say about it.
pub(crate) fn create(tx: &mut Tx, vals: Vals) -> Res<i64> {
    let id = tx.create(MODEL, vals)?;
    give_number(tx, &[id])?;
    Ok(id)
}

/// A copy of a transfer without its lines, with its number.
pub(crate) fn copy(tx: &mut Tx, transfer: i64, vals: Vals) -> Res<i64> {
    let vals = vals.set("move_ids", Vec::<Cmd>::new());
    let id = tx.carry_on(MODEL, transfer, vals)?;
    give_number(tx, &[id])?;
    Ok(id)
}

fn give_number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.text(MODEL, *id, "name")?.is_empty() {
            continue;
        }
        let kind = tx.text(MODEL, *id, "kind")?;
        let own = KINDS.iter().find(|(code, _, _, _)| *code == kind);
        let Some((_, _, sequence, _)) = own else {
            continue;
        };
        let company = tx.link(MODEL, *id, "company_id")?;
        let date = tx.date(MODEL, *id, "date")?.unwrap_or(tx.today());
        let name = tx.in_company(company, |tx| tx.next_number(sequence, date))?;
        tx.set(MODEL, *id, "name", name)?;
    }
    Ok(())
}

fn keep_kind(_tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    Err(refuse("입출고의 종류는 바꿀 수 없습니다. 새로 만드십시오."))
}

/// The goods are set aside at the source, and coming ones are expected at the target.
fn keep_places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        // Hooks run at the end of an action, when a transfer that it has made may be confirmed already.
        if tx.text(MODEL, *id, "state")? != "draft" && !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "확정한 입출고의 창고와 위치는 바꿀 수 없습니다. 취소하고 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

fn keep_confirmed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != "draft" {
            return Err(refuse("확정한 입출고는 지울 수 없습니다. 취소하십시오."));
        }
    }
    Ok(())
}

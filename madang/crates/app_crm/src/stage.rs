//! The columns of the board. A stage says how far a chance has come; whether it is open, won or lost is in its state.
//!
//! Two of the records are not stages. "수주" and "실주" stand at the end of the board so that a card can be dropped on
//! them. No chance has one of them as its `stage_id`, and nobody can change them.

mod rules;

use crate::{MANAGER, OWN, SETUP, team};
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

pub const MODEL: &str = "crm.stage";
const WON: &str = "crm.stage/won";
const LOST: &str = "crm.stage/lost";
/// Above it come "수주" and "실주".
const LAST: i64 = 9999;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let results = [("open", "진행"), ("won", "수주"), ("lost", "실주")];
    b.model(MODEL, "단계")
        .field("name", text("이름").required())
        .field("sequence", integer("순서").default(100))
        .field(
            "probability",
            integer("성공 확률(%)")
                .default(10)
                .help("이 단계에 들어온 기회의 처음 확률입니다. 기회마다 고칠 수 있습니다."),
        )
        .field("is_folded", boolean("보드에서 접어 두기"))
        .field(
            "team_ids",
            many2many("쓰는 팀", team::MODEL).help("비워 두면 모든 팀이 씁니다."),
        )
        .field(
            "result",
            choice("결과", &results)
                .default("open")
                .required()
                .readonly()
                .no_copy(),
        )
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .constraint(&["sequence", "probability", "result"], rules::check_numbers)
        .constraint(&["active", "team_ids", "result"], rules::keep_one)
        .on_change(&["active"], rules::keep_used)
        .on_delete(rules::before_delete)
        .permit(OWN, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("cud", field("result").eq("open"))
        .done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    let won = vals! {
        "name" => "수주", "result" => "won", "sequence" => LAST.saturating_add(1),
        "probability" => 100, "is_folded" => true,
    };
    tx.seed(WON, MODEL, won)?;
    let lost = vals! {
        "name" => "실주", "result" => "lost", "sequence" => LAST.saturating_add(2),
        "probability" => 0, "is_folded" => true,
    };
    tx.seed(LOST, MODEL, lost)?;
    tx.seed_once("crm.stages", make_usual)
}

fn make_usual(tx: &mut Tx) -> Res<()> {
    let usual = [
        ("접수", 10, 10),
        ("상담", 20, 30),
        ("제안", 30, 50),
        ("협상", 40, 80),
    ];
    for (name, sequence, probability) in usual {
        let vals = vals! { "name" => name, "sequence" => sequence, "probability" => probability };
        tx.create(MODEL, vals)?;
    }
    Ok(())
}

/// The column with the chances that are won.
pub fn won(tx: &Tx) -> Res<i64> {
    tx.xid(WON)
}

/// The column with the chances that are lost.
pub fn lost(tx: &Tx) -> Res<i64> {
    tx.xid(LOST)
}

/// The stages of a team in their order. Without a team, those that all teams share.
pub fn of_team(tx: &mut Tx, team: Option<i64>) -> Res<Vec<i64>> {
    let shared = field("team_ids").is_empty();
    let theirs = match team {
        Some(team) => shared.or(field("team_ids").eq(team)),
        None => shared,
    };
    let open = field("result").eq("open");
    tx.sudo(|tx| tx.search(MODEL, open.and(theirs)))
}

/// Where a chance of this team starts.
pub fn first(tx: &mut Tx, team: Option<i64>) -> Res<i64> {
    let stages = of_team(tx, team)?;
    let first = stages.first().copied();
    first.ok_or_else(|| Error::Bug("there is no stage for all teams".to_string()))
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "단계")
            .stage(SETUP)
            .groups(&[MANAGER])
            .only(field("result").eq("open"))
            .columns(&["name", "probability", "team_ids", "sequence"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 단계")
            .empty("단계가 없습니다."),
    );
    s.form(
        FormView::new(MODEL).section(
            Section::new("main", "단계")
                .note("보드의 한 칸이 됩니다. 순서가 작은 단계가 왼쪽에 섭니다.")
                .fields(&["name", "probability", "sequence", "is_folded"])
                .item(Item::new("team_ids").wide()),
        ),
    );
}

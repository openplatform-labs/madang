//! What a company decides about its segments, among the settings of its books.

use crate::{refuse, segment};
use app_account::settings::MODEL;
use mbase::Res;
use mkernel::*;

/// The segment of what belongs to all of them.
pub const COMMON: &str = "common_segment_id";
/// From this day on, the lines of the ledger get a segment.
pub const SINCE: &str = "segments_since";

/// What happens to a line of the result without a segment after that day, and the answers.
pub const MISSING: &str = "segments_missing";
pub const TELL: &str = "tell";
pub const BLOCK: &str = "block";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            COMMON,
            many2one("공통 부문", segment::MODEL)
                .on_delete_restrict()
                .check_company()
                .limit_to(segment::usable())
                .tracked()
                .help("환차손익과, 분류에 부문이 없는 실사·폐기·원가 조정이 여기로 갑니다."),
        )
        .field(
            SINCE,
            date("부문 시작일")
                .tracked()
                .help("이 날짜의 전표부터 부문을 적습니다. 그 앞의 전표는 비워 둡니다. 비우면 부문을 적지 않습니다."),
        )
        .field(
            MISSING,
            choice("부문이 빠진 줄", &[(TELL, "알리기"), (BLOCK, "막기")])
                .default(TELL)
                .required()
                .tracked()
                .help("시작일 뒤의 손익 줄에 부문이 없을 때입니다. 알리기는 전기하고 부문별 손익계산서와 거래 내역에서 보여 줍니다. 막기는 사람이 적은 송장과 전표를 전기하지 못합니다. 수금, 출고, 역분개처럼 저절로 생긴 전표는 막지 않습니다. 처음 석 달은 알리기를 권합니다."),
        )
        .constraint(&[MISSING, COMMON, SINCE], check_missing)
        .done()
}

/// Without a common segment there is nowhere to put what is of nobody, and people would write anything.
fn check_missing(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let blocks = tx.text(MODEL, *id, MISSING)? == BLOCK;
        if blocks
            && (tx.link(MODEL, *id, COMMON)?.is_none() || tx.date(MODEL, *id, SINCE)?.is_none())
        {
            return Err(refuse(
                "부문이 빠진 줄을 막으려면 '부문 시작일'과 '공통 부문'을 먼저 정하십시오.",
            ));
        }
    }
    Ok(())
}

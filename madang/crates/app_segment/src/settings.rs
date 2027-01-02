//! What a company decides about its segments, among the settings of its books.

use crate::segment;
use app_account::settings::MODEL;
use mbase::Res;
use mkernel::*;

/// The segment of what belongs to all of them.
pub const COMMON: &str = "common_segment_id";
/// From this day on, the lines of the ledger get a segment.
pub const SINCE: &str = "segments_since";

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
        .done()
}

use super::TAGS;
use crate::{PARTNER_MANAGER, SYSTEM, USER};
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(TAGS, "거래처 태그")
        .field("name", text("이름").required())
        .field("active", boolean("사용").default(true))
        .order("name")
        .unique(&["name"], "'이름'이 같은 태그가 이미 있습니다.")
        .permit(USER, "r", Domain::All)
        .permit(PARTNER_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()
}

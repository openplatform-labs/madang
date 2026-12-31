use mui::{Screens, StageIcon};

const BASE: &str = "base";
pub(crate) const PARTNERS: &str = "base.partners";
pub(crate) const PRODUCTS: &str = "base.products";
pub(crate) const PRICES: &str = "base.prices";
/// The stages of the administration.
pub(crate) const COMPANY: &str = "base.company";
/// At both. Used by `app_hr`, which comes later.
const PEOPLE: &str = "base.people";
pub(crate) const CONNECTIONS: &str = "base.connections";
pub(crate) const USERS: &str = "base.users";

/// The whole rail stands here, since the first module would otherwise put its own stage on top. A stage without lists
/// doesn't show, so a program without some of the modules has no empty entries.
pub(crate) fn screens(s: &mut Screens) {
    s.stage("job", "수주 프로젝트", StageIcon::Company);
    s.stage("crm", "기회", StageIcon::Lead);
    s.stage("sale", "판매", StageIcon::Sale);
    s.stage("purchase", "구매", StageIcon::Purchase);
    s.stage("stock", "창고", StageIcon::Stock);
    s.stage("account", "장부", StageIcon::Ledger);
    s.stage(BASE, "기준 정보", StageIcon::Base);
    s.stage_group(BASE, PARTNERS, "거래처와 태그");
    s.stage_group(BASE, PRODUCTS, "상품과 단위");
    s.stage_group(BASE, PRICES, "가격과 환율");
    s.stage_group(BASE, PEOPLE, "사원과 부서");
}

pub(crate) fn admin(s: &mut Screens) {
    s.stage(USERS, "사용자와 권한", StageIcon::Users);
    s.stage(PEOPLE, "사원 계정과 동기화", StageIcon::Sync);
    s.stage(COMPANY, "회사", StageIcon::Company);
    s.stage(CONNECTIONS, "바깥 연결", StageIcon::Sync);
}
